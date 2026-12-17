//! Text parsers for the `skills` 1.11.0 commands that have no JSON mode:
//! `find`, `check`, `update`, `remove`, `use`.
//!
//! Input is the already redacted text of one run. Every parser strips ANSI and cursor codes,
//! looks for anchor lines and returns `ParseError::Contract` when an anchor is missing, so a
//! changed output shape surfaces as "contract change" (FR-MKT-9) and never as a silent empty result.

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParseError {
    /// Expected anchor line absent: the output shape no longer matches the pinned version.
    Contract(String),
}

type Res<T> = Result<T, ParseError>;

fn contract<T>(what: &str) -> Res<T> {
    Err(ParseError::Contract(what.to_string()))
}

/// Remove CSI sequences (`ESC [ ... final`), other ESC pairs, and carriage returns.
pub fn strip_ansi(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut it = s.chars().peekable();
    while let Some(c) = it.next() {
        match c {
            '\u{1b}' => match it.peek() {
                Some('[') => {
                    it.next();
                    for d in it.by_ref() {
                        if ('@'..='~').contains(&d) {
                            break;
                        }
                    }
                }
                Some(_) => {
                    it.next();
                }
                None => {}
            },
            '\r' => {}
            _ => out.push(c),
        }
    }
    out
}

/// Drop leading status glyphs and box-drawing characters (`✓`, `|`, `o`-bullets, `•`) from a line.
fn lead_trim(line: &str) -> &str {
    let mut t = line.trim_start();
    // ASCII fallback glyphs (`o`, `*`, `-`) are one character followed by two spaces
    let mut cs = t.chars();
    if let (Some(a), Some(' '), Some(' ')) = (cs.next(), cs.next(), cs.next())
        && a.is_ascii()
        && !a.is_whitespace()
    {
        t = &t[1..];
    }
    let t = t.trim_start_matches(|c: char| !c.is_alphanumeric() && c != '[' && c != '<');
    t.trim()
}

fn lines_of(s: &str) -> Vec<String> {
    strip_ansi(s)
        .lines()
        .map(|l| l.trim_end().to_string())
        .collect()
}

/// A path is kept out of parsed results: tokens (`$HOME`) and drive paths are dropped.
fn is_pathish(s: &str) -> bool {
    s.starts_with('$')
        || s.starts_with('%')
        || s.starts_with("<path>")
        || s.starts_with('/')
        || s.starts_with('\\')
        || s.as_bytes().get(1) == Some(&b':')
}

// ---------------------------------------------------------------- find

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FindHit {
    /// `owner/repo`, or a host such as `skills.volces.com` for well-known sources.
    pub source: String,
    /// May contain spaces (`Agent Browser`).
    pub skill: String,
    /// Text as printed (`2M`, `218.1K`).
    pub installs_text: String,
    /// Approximate count decoded from the text.
    pub installs: u64,
    pub url: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FindResult {
    Hits(Vec<FindHit>),
    NoResults { query: String },
}

fn installs_from(t: &str) -> Option<u64> {
    let t = t.trim().replace(',', "");
    let (num, mul) = match t.chars().last()? {
        'K' | 'k' => (&t[..t.len() - 1], 1_000.0),
        'M' | 'm' => (&t[..t.len() - 1], 1_000_000.0),
        'B' | 'b' => (&t[..t.len() - 1], 1_000_000_000.0),
        _ => (t.as_str(), 1.0),
    };
    num.parse::<f64>().ok().map(|n| (n * mul).round() as u64)
}

pub fn parse_find(out: &str) -> Res<FindResult> {
    let lines = lines_of(out);
    if !lines
        .iter()
        .any(|l| l.contains("Install with npx skills add"))
        && !lines.iter().any(|l| l.starts_with("No skills found for"))
    {
        return contract("find: neither the install hint nor the no-result line");
    }
    if let Some(l) = lines.iter().find(|l| l.starts_with("No skills found for")) {
        let q = l
            .trim_start_matches("No skills found for")
            .trim()
            .trim_matches('"')
            .to_string();
        return Ok(FindResult::NoResults { query: q });
    }
    let mut hits: Vec<FindHit> = Vec::new();
    for l in &lines {
        let t = l.trim();
        if let Some(url) = t.strip_prefix('└') {
            if let Some(last) = hits.last_mut() {
                last.url = Some(url.trim().to_string());
            }
            continue;
        }
        // source@skill 2M installs   (source: owner/repo or a host; skill may contain spaces)
        if let (Some(at), true) = (t.find('@'), t.ends_with(" installs")) {
            let src = &t[..at];
            let body = t[at + 1..].trim_end_matches(" installs");
            let Some((skill, txt)) = body.rsplit_once(' ') else {
                continue;
            };
            let Some(n) = installs_from(txt) else {
                return contract("find: install count");
            };
            hits.push(FindHit {
                source: src.into(),
                skill: skill.into(),
                installs_text: txt.into(),
                installs: n,
                url: None,
            });
        }
    }
    if hits.is_empty() {
        return contract("find: install hint present but no hit line parsed");
    }
    Ok(FindResult::Hits(hits))
}

// ---------------------------------------------------------------- search endpoint (JSON, the source of `find`)

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchHit {
    pub id: String,
    pub source: String,
    pub skill_id: String,
    pub name: String,
    pub installs: u64,
}

/// `https://skills.sh/api/search?q=<query>`: require the keys AMS uses, tolerate extra keys.
pub fn parse_search_json(body: &str) -> Res<Vec<SearchHit>> {
    let v: serde_json::Value =
        serde_json::from_str(body).map_err(|_| ParseError::Contract("search: not JSON".into()))?;
    let Some(arr) = v.get("skills").and_then(|s| s.as_array()) else {
        return contract("search: `skills` array missing");
    };
    let mut out = Vec::new();
    for s in arr {
        let get = |k: &str| s.get(k).and_then(|x| x.as_str()).map(str::to_string);
        let (Some(id), Some(source), Some(skill_id), Some(name), Some(installs)) = (
            get("id"),
            get("source"),
            get("skillId"),
            get("name"),
            s.get("installs").and_then(|x| x.as_u64()),
        ) else {
            return contract("search: a skill entry lacks id, source, skillId, name or installs");
        };
        out.push(SearchHit {
            id,
            source,
            skill_id,
            name,
            installs,
        });
    }
    Ok(out)
}

// ---------------------------------------------------------------- check / update

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewSkills {
    pub source: String,
    pub count: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Uncheckable {
    pub names: Vec<String>,
    /// `Local path`, `Git URL`, `Well-known skill`, `Private or deleted repo` ...
    pub reason: String,
    /// The suggested re-add source; `None` when it is a filesystem path.
    pub source_hint: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CheckState {
    UpToDate,
    UpdatesAvailable,
    NothingTracked,
    /// Only uncheckable entries (and no updates).
    OnlyUncheckable,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckReport {
    pub state: CheckState,
    pub updatable: Vec<String>,
    pub new_skills: Vec<NewSkills>,
    pub uncheckable: Vec<Uncheckable>,
    pub sources_checked: Vec<String>,
}

fn parse_common(lines: &[String]) -> (Vec<NewSkills>, Vec<Uncheckable>, Vec<String>) {
    let mut news = Vec::new();
    let mut unc: Vec<Uncheckable> = Vec::new();
    let mut sources = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        let t = lead_trim(&lines[i]);
        if let Some(s) = t.strip_prefix("Checking skills from source:") {
            sources.push(s.trim().to_string());
        } else if let Some(rest) = t.strip_prefix(|c: char| c.is_ascii_digit()).map(|_| t) {
            // "8 new skills available from owner/repo: a, b"
            if let Some((n, tail)) = rest.split_once(" new skills available from ")
                && let Ok(count) = n.parse()
            {
                let source = tail.split(':').next().unwrap_or("").trim().to_string();
                news.push(NewSkills { source, count });
            }
        }
        if t.contains("cannot be checked automatically") {
            // entries: "  • names (reason)" then "    To update: npx skills add <src> -g -y"
            let mut j = i + 1;
            while j < lines.len() {
                let e = lines[j].trim();
                if e.is_empty() {
                    j += 1;
                    continue;
                }
                if e.starts_with("To update:") {
                    j += 1;
                    continue;
                }
                let body = lead_trim(e);
                if let (Some(open), true) = (body.rfind(" ("), body.ends_with(')')) {
                    let names = body[..open]
                        .split(", ")
                        .map(|s| s.trim().to_string())
                        .collect();
                    let reason = body[open + 2..body.len() - 1].to_string();
                    let mut hint = None;
                    if let Some(next) = lines.get(j + 1)
                        && let Some(cmd) = next.trim().strip_prefix("To update: npx skills add ")
                    {
                        let src = cmd.trim_end_matches(" -g -y").trim().to_string();
                        if !is_pathish(&src) {
                            hint = Some(src);
                        }
                    }
                    unc.push(Uncheckable {
                        names,
                        reason,
                        source_hint: hint,
                    });
                    j += 1;
                } else {
                    break;
                }
            }
            i = j;
            continue;
        }
        i += 1;
    }
    (news, unc, sources)
}

pub fn parse_check(exit: i32, out: &str) -> Res<CheckReport> {
    let lines = lines_of(out);
    if !lines
        .iter()
        .any(|l| l.starts_with("Checking for skill updates"))
    {
        return contract("check: header line `Checking for skill updates`");
    }
    let (new_skills, uncheckable, sources_checked) = parse_common(&lines);
    let updatable: Vec<String> = lines
        .iter()
        .filter_map(|l| {
            lead_trim(l)
                .strip_suffix(" has an update")
                .map(|n| n.trim().to_string())
        })
        .collect();
    let nothing = lines.iter().any(|l| {
        l.contains("No global skills tracked in lock file")
            || l.contains("No project skills tracked")
    });
    let uptodate = lines.iter().any(|l| {
        lead_trim(l).starts_with("All global skills are up to date")
            || lead_trim(l).starts_with("All skills are up to date")
    });
    let state = if !updatable.is_empty() {
        if exit == 0 {
            return contract("check: updates listed with exit 0 (documented as exit 1)");
        }
        CheckState::UpdatesAvailable
    } else if nothing {
        CheckState::NothingTracked
    } else if uptodate {
        CheckState::UpToDate
    } else if !uncheckable.is_empty() {
        CheckState::OnlyUncheckable
    } else {
        return contract("check: no verdict line");
    };
    Ok(CheckReport {
        state,
        updatable,
        new_skills,
        uncheckable,
        sources_checked,
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateReport {
    pub check: CheckReport,
    /// `Found N global update(s)`.
    pub found: usize,
    pub updated: Vec<String>,
    /// Count printed by `Updated N skill(s)`.
    pub updated_count: usize,
    /// Lines that start with a failure marker.
    pub failed: Vec<String>,
}

pub fn parse_update(exit: i32, out: &str) -> Res<UpdateReport> {
    let lines = lines_of(out);
    if !lines
        .iter()
        .any(|l| l.starts_with("Checking for skill updates"))
    {
        return contract("update: header line `Checking for skill updates`");
    }
    let (new_skills, uncheckable, sources_checked) = parse_common(&lines);
    let mut found = 0;
    let mut updated = Vec::new();
    let mut updated_count = 0;
    let mut failed = Vec::new();
    for l in &lines {
        let t = lead_trim(l);
        if let Some(rest) = t.strip_prefix("Found ") {
            if let Some((n, tail)) = rest.split_once(' ')
                && tail.contains("update(s)")
            {
                found = n.parse().unwrap_or(0);
            }
        } else if let Some(n) = t
            .strip_prefix("Updated ")
            .and_then(|r| r.strip_suffix(" skill(s)"))
        {
            updated_count = n.parse().unwrap_or(0);
        } else if let Some(n) = t.strip_prefix("Updated ") {
            if !n.is_empty() && l.trim_start().starts_with(|c: char| !c.is_alphanumeric()) {
                updated.push(n.trim().to_string());
            }
        } else if t.starts_with("Failed") || t.contains("Failed to update") {
            failed.push(t.to_string());
        }
    }
    let nothing = lines
        .iter()
        .any(|l| l.contains("No global skills tracked in lock file"));
    let uptodate = lines.iter().any(|l| {
        lead_trim(l).starts_with("All global skills are up to date") || l.contains("up to date")
    });
    let state = if found > 0 || updated_count > 0 {
        CheckState::UpdatesAvailable
    } else if nothing {
        CheckState::NothingTracked
    } else if uptodate {
        CheckState::UpToDate
    } else if !uncheckable.is_empty() {
        CheckState::OnlyUncheckable
    } else {
        return contract("update: no verdict line");
    };
    if exit != 0 && failed.is_empty() {
        return contract("update: non-zero exit without a failure line");
    }
    Ok(UpdateReport {
        check: CheckReport {
            state,
            updatable: Vec::new(),
            new_skills,
            uncheckable,
            sources_checked,
        },
        found,
        updated,
        updated_count,
        failed,
    })
}

// ---------------------------------------------------------------- remove

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoveReport {
    pub found: usize,
    pub removed: usize,
    pub nothing_to_remove: bool,
}

pub fn parse_remove(out: &str) -> Res<RemoveReport> {
    let lines = lines_of(out);
    let mut found = None;
    let mut removed = 0;
    let mut none = false;
    for l in &lines {
        let t = lead_trim(l);
        if let Some(r) = t
            .strip_prefix("Found ")
            .and_then(|r| r.strip_suffix(" unique installed skill(s)"))
        {
            found = r.parse().ok();
        } else if let Some(r) = t
            .strip_prefix("Successfully removed ")
            .and_then(|r| r.strip_suffix(" skill(s)"))
        {
            removed = r.parse().unwrap_or(0);
        } else if t.starts_with("No skills found to remove") {
            none = true;
        }
    }
    match found {
        Some(f) if none && f == 0 => Ok(RemoveReport {
            found: 0,
            removed: 0,
            nothing_to_remove: true,
        }),
        Some(f) if removed > 0 => Ok(RemoveReport {
            found: f,
            removed,
            nothing_to_remove: false,
        }),
        _ => contract(
            "remove: neither `Successfully removed N skill(s)` nor `No skills found to remove`",
        ),
    }
}

// ---------------------------------------------------------------- use

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UseResult {
    Prompt {
        skill_md: String,
        skill_name: Option<String>,
    },
    NoMatchingSkill {
        requested: String,
        available: Vec<String>,
    },
}

pub fn parse_use(exit: i32, out: &str, err: &str) -> Res<UseResult> {
    let o = strip_ansi(out);
    if exit == 0 {
        let a = o.find("<SKILL.md>");
        let b = o.rfind("</SKILL.md>");
        return match (a, b) {
            (Some(a), Some(b)) if a < b => {
                let body = o[a + "<SKILL.md>".len()..b].trim_matches('\n').to_string();
                let skill_name = body
                    .lines()
                    .find_map(|l| l.strip_prefix("name:"))
                    .map(|n| n.trim().to_string());
                Ok(UseResult::Prompt {
                    skill_md: body,
                    skill_name,
                })
            }
            _ => contract("use: <SKILL.md> wrapper missing"),
        };
    }
    let e = strip_ansi(err);
    if let Some(l) = e
        .lines()
        .find(|l| l.contains("[SKILLS_USE_NO_MATCHING_SKILL]"))
    {
        let requested = l
            .split("No matching skill found for:")
            .nth(1)
            .unwrap_or("")
            .trim()
            .to_string();
        let mut available = Vec::new();
        let mut on = false;
        for l in e.lines() {
            if l.contains("Available skills:") {
                on = true;
            } else if on && let Some(n) = l.trim().strip_prefix("- ") {
                available.push(n.trim().to_string());
            }
        }
        return Ok(UseResult::NoMatchingSkill {
            requested,
            available,
        });
    }
    contract("use: non-zero exit with an unknown error code")
}

// ---------------------------------------------------------------- add --json

/// One entry of `add --json`. The key set is pinned by the contract test.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AddEntry {
    pub name: String,
    /// `installed` or `failed`.
    pub status: String,
    pub mode: String,
    pub hash: Option<String>,
    pub error: Option<String>,
}

const ADD_KEYS: [&str; 10] = [
    "name", "status", "source", "ref", "hash", "path", "scope", "agents", "mode", "security",
];

/// `add <source> -g -y --json`: an array with one entry per skill. Every key of the pinned shape must be
/// present; extra keys are tolerated. A failed entry may carry `error` instead of the install keys.
pub fn parse_add_json(out: &str) -> Res<Vec<AddEntry>> {
    let v: serde_json::Value = serde_json::from_str(strip_ansi(out).trim())
        .map_err(|_| ParseError::Contract("add: not JSON".into()))?;
    let Some(arr) = v.as_array() else {
        return contract("add: not an array");
    };
    let mut res = Vec::new();
    for e in arr {
        let Some(o) = e.as_object() else {
            return contract("add: entry is not an object");
        };
        let get = |k: &str| o.get(k).and_then(|x| x.as_str()).map(str::to_owned);
        let (Some(name), Some(status)) = (get("name"), get("status")) else {
            return contract("add: an entry lacks name or status");
        };
        if status == "installed" {
            if let Some(k) = ADD_KEYS.iter().find(|k| !o.contains_key(**k)) {
                return Err(ParseError::Contract(format!("add: key `{k}` missing")));
            }
            let Some(mode) = get("mode") else {
                return contract("add: mode is not text");
            };
            res.push(AddEntry {
                name,
                status,
                mode,
                hash: get("hash"),
                error: None,
            });
        } else if status == "failed" {
            res.push(AddEntry {
                name,
                status,
                mode: String::new(),
                hash: None,
                error: get("error"),
            });
        } else {
            return contract("add: unknown status");
        }
    }
    Ok(res)
}

impl From<ParseError> for super::failure::SkillsFailure {
    fn from(_: ParseError) -> Self {
        super::failure::SkillsFailure::ContractChange
    }
}

#[cfg(test)]
mod add_tests {
    use super::*;

    const OK: &str = r#"[{"name":"demo","status":"installed","source":"x","ref":null,"hash":"abc","path":"p","scope":"global","agents":["codex"],"mode":"copy","security":null,"extra":1}]"#;

    #[test]
    fn the_pinned_add_shape_parses_and_extra_keys_are_tolerated() {
        let r = parse_add_json(OK).unwrap();
        assert_eq!(r.len(), 1);
        assert_eq!((r[0].name.as_str(), r[0].mode.as_str()), ("demo", "copy"));
    }

    #[test]
    fn a_changed_shape_is_a_contract_change_even_when_it_is_valid_json() {
        for bad in [
            "{}",
            "[1]",
            r#"[{"name":"d"}]"#,
            r#"[{"name":"d","status":"installed"}]"#,
            r#"[{"name":"d","status":"weird"}]"#,
            "not json",
            &OK.replace("\"mode\":\"copy\",", ""),
        ] {
            assert!(
                matches!(parse_add_json(bad), Err(ParseError::Contract(_))),
                "{bad}"
            );
        }
        let failed = parse_add_json(
            r#"[{"name":"d","status":"failed","error":"Local path does not exist"}]"#,
        )
        .unwrap();
        assert_eq!(
            failed[0].error.as_deref(),
            Some("Local path does not exist")
        );
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ansi_is_stripped() {
        assert_eq!(strip_ansi("\u{1b}[?25lA\u{1b}[1G\u{1b}[Jb\r"), "Ab");
    }

    #[test]
    fn installs_decode() {
        assert_eq!(installs_from("2M"), Some(2_000_000));
        assert_eq!(installs_from("218.1K"), Some(218_100));
        assert_eq!(installs_from("950"), Some(950));
    }

    #[test]
    fn find_rejects_unknown_shape() {
        assert!(matches!(parse_find("hello"), Err(ParseError::Contract(_))));
    }

    #[test]
    fn check_rejects_unknown_shape() {
        assert!(matches!(
            parse_check(0, "nothing"),
            Err(ParseError::Contract(_))
        ));
    }
}
