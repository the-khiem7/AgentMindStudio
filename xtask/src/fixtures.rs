//! Fixtures verifier (AMS-Q59, GT-04): `cargo xtask fixtures [--root <dir>]`.
//!
//! Reads `<root>/clients/<client>/<artefact>/manifest.json` and fails on every condition of
//! the fixture rules (pack document section 5.1), then runs the secret scan over every file.
//!
//! Finding codes (each one is exercised by a test below):
//! - `matrix-missing`: a read-supported row (client by artefact) has no manifest.
//! - `manifest-unreadable`, `manifest-field`, `manifest-identity`: the manifest cannot be used.
//! - `dir-unlisted`: a case directory is not named by any manifest case.
//! - `case-dir-missing`, `case-no-files`, `file-missing`, `file-unlisted`: case and files disagree.
//! - `case-id-duplicate`, `case-tags-missing`, `case-tag-unknown`: scenario tags are unusable.
//! - `expected-missing`, `expected-field`: no usable expected output.
//! - `scenario-missing`: a scenario required for the row has no case.
//! - `no-positive-case`, `no-failure-case`: a manifest lacks a positive or a failure case.
//! - `unparseable-unmarked`: a file does not parse and no expected entry says `malformed`.
//! - `stray-file`, `unknown-row`: files or folders outside the layout.
//! - `secret:<rule>`: a secret scan hit.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::secrets;

/// The client rows of the surface matrix and the artefacts each is read for.
pub const CLIENTS: [&str; 8] = [
    "codex",
    "kiro",
    "kilo",
    "copilot-cli",
    "copilot-vscode",
    "claude-code",
    "cursor",
    "cline",
];
pub const ARTEFACTS: [&str; 3] = ["mcp", "skill", "instruction"];
/// Artefact folders that exist beside the matrix rows (no scenario table applies).
pub const EXTRA_ARTEFACTS: [&str; 1] = ["profile-resolution"];

const PROVENANCE: [&str; 3] = [
    "sanitized local shape plus official example",
    "sanitized synthetic from the official contract",
    "official-example-derived",
];
const PARSE_STATES: [&str; 4] = ["valid", "empty", "malformed", "absent"];
const REQUIRED_FIELDS: [&str; 11] = [
    "manifest_version",
    "client",
    "artefact",
    "surfaces",
    "format",
    "supports_comments",
    "provenance",
    "sanitised_on",
    "docs_reviewed_on",
    "source_client_version",
    "cases",
];

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Finding {
    pub code: String,
    pub location: String,
    pub message: String,
}

#[derive(Debug, Default)]
pub struct Report {
    pub findings: Vec<Finding>,
    pub manifests: usize,
    pub cases: usize,
    pub files: usize,
    pub parsed: usize,
    pub scanned: usize,
}

impl Report {
    fn add(&mut self, code: &str, location: impl Into<String>, message: impl Into<String>) {
        self.findings.push(Finding {
            code: code.to_string(),
            location: location.into(),
            message: message.into(),
        });
    }

    /// Plain-text rendering used by the command and by the snapshot test.
    pub fn render(&self) -> String {
        let mut s = String::new();
        let _ = writeln!(
            s,
            "fixtures: {} manifests, {} cases, {} case files, {} parsed, {} scanned, {} findings",
            self.manifests,
            self.cases,
            self.files,
            self.parsed,
            self.scanned,
            self.findings.len()
        );
        for f in &self.findings {
            let _ = writeln!(s, "  [{}] {}: {}", f.code, f.location, f.message);
        }
        s
    }
}

/// Scenario ids a manifest must cover, by row. `None` when the row has no scenario table.
fn required_tags(client: &str, artefact: &str, supports_comments: bool) -> Vec<String> {
    let ids: Vec<u32> = match artefact {
        "mcp" => {
            let mut v = vec![1, 2, 3, 4, 5, 6, 8, 9, 10, 12];
            if supports_comments {
                v.push(7);
            }
            v
        }
        "skill" => vec![13, 14, 15, 16, 17],
        "instruction" => match client {
            "kiro" => vec![18, 19],
            "codex" => vec![20, 21],
            "copilot-cli" => vec![22, 23],
            "copilot-vscode" => vec![24, 25],
            "kilo" => vec![26, 27],
            // the three clients of Phase 6 have no scenario table of their own: every instruction
            // fixture of theirs reads rules and skills the way TST-18 states it
            "claude-code" | "cursor" | "cline" => vec![18],
            _ => vec![],
        },
        _ => vec![],
    };
    ids.into_iter().map(|n| format!("TST-{n}")).collect()
}

/// A scenario tag is `TST-<1..=52>`, an `AMS-Q<n>` question id or an `ASM-<n>` assumption id.
fn known_tag(tag: &str) -> bool {
    if let Some(n) = tag.strip_prefix("TST-") {
        return n.parse::<u32>().is_ok_and(|n| (1..=52).contains(&n));
    }
    ["AMS-Q", "ASM-"].iter().any(|p| {
        tag.strip_prefix(p)
            .is_some_and(|n| n.parse::<u32>().is_ok())
    })
}

fn is_date(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 10
        && b.iter().enumerate().all(|(i, c)| {
            if i == 4 || i == 7 {
                *c == b'-'
            } else {
                c.is_ascii_digit()
            }
        })
}

fn strip_bom(s: &str) -> &str {
    s.strip_prefix('\u{feff}').unwrap_or(s)
}

/// Does this file parse as the format its name declares? `None` when no parser applies.
fn parses(path: &Path, bytes: &[u8], supports_comments: bool) -> Option<bool> {
    let text = std::str::from_utf8(bytes).map(strip_bom);
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "json" if !supports_comments => Some(
            text.is_ok_and(|t| t.trim().is_empty() || serde_json::from_str::<Value>(t).is_ok()),
        ),
        "json" | "jsonc" => Some(text.is_ok_and(|t| {
            t.trim().is_empty()
                || jsonc_parser::parse_to_value(t, &jsonc_parser::ParseOptions::default()).is_ok()
        })),
        "toml" => Some(text.is_ok_and(|t| t.parse::<toml::Table>().is_ok())),
        "yaml" | "yml" => {
            Some(text.is_ok_and(|t| serde_yaml_ng::from_str::<serde_yaml_ng::Value>(t).is_ok()))
        }
        "md" => {
            let Ok(t) = text else { return Some(false) };
            let t = t.replace("\r\n", "\n");
            let rest = t.strip_prefix("---\n")?;
            match rest.split_once("\n---") {
                Some((front, _)) => {
                    Some(serde_yaml_ng::from_str::<serde_yaml_ng::Value>(front).is_ok())
                }
                None => Some(false),
            }
        }
        _ => None,
    }
}

fn str_field<'a>(v: &'a Value, key: &str) -> Option<&'a str> {
    v.get(key).and_then(Value::as_str)
}

fn list_dir(p: &Path) -> Vec<(String, bool)> {
    let mut v: Vec<(String, bool)> = fs::read_dir(p)
        .map(|rd| {
            rd.flatten()
                .map(|e| {
                    (
                        e.file_name().to_string_lossy().into_owned(),
                        e.file_type().is_ok_and(|t| t.is_dir()),
                    )
                })
                .collect()
        })
        .unwrap_or_default();
    v.sort();
    v
}

fn files_below(dir: &Path) -> Vec<String> {
    secrets::list_files(dir)
        .unwrap_or_default()
        .into_iter()
        .map(|p| p.to_string_lossy().replace('\\', "/"))
        .collect()
}

/// Verifies one manifest and its case directories.
fn verify_manifest(
    report: &mut Report,
    art_dir: &Path,
    client: &str,
    artefact: &str,
    matrix_row: bool,
) {
    let loc = format!("{client}/{artefact}");
    let mpath = art_dir.join("manifest.json");
    let raw = match fs::read_to_string(&mpath) {
        Ok(r) => r,
        Err(e) => {
            report.add(
                "manifest-unreadable",
                &loc,
                format!("manifest.json cannot be read: {}", e.kind()),
            );
            return;
        }
    };
    let m: Value = match serde_json::from_str::<Value>(strip_bom(&raw)) {
        Ok(v) if v.is_object() => v,
        Ok(_) => {
            report.add(
                "manifest-unreadable",
                &loc,
                "manifest.json is not a JSON object",
            );
            return;
        }
        Err(e) => {
            report.add(
                "manifest-unreadable",
                &loc,
                format!("manifest.json does not parse: line {}", e.line()),
            );
            return;
        }
    };
    report.manifests += 1;

    for f in REQUIRED_FIELDS {
        if m.get(f).is_none() {
            report.add("manifest-field", &loc, format!("missing field `{f}`"));
        }
    }
    if m.get("manifest_version")
        .is_some_and(|v| v.as_u64() != Some(1))
    {
        report.add("manifest-field", &loc, "`manifest_version` must be 1");
    }
    if str_field(&m, "client").is_some_and(|c| c != client)
        || str_field(&m, "artefact").is_some_and(|a| a != artefact)
    {
        report.add(
            "manifest-identity",
            &loc,
            "`client` or `artefact` does not match the folder",
        );
    }
    if !m
        .get("surfaces")
        .and_then(Value::as_array)
        .is_some_and(|a| !a.is_empty() && a.iter().all(Value::is_string))
    {
        report.add(
            "manifest-field",
            &loc,
            "`surfaces` must be a non-empty list of names",
        );
    }
    if m.get("supports_comments").is_some_and(|v| !v.is_boolean()) {
        report.add(
            "manifest-field",
            &loc,
            "`supports_comments` must be a boolean",
        );
    }
    match str_field(&m, "provenance") {
        Some(p) if PROVENANCE.iter().any(|c| p.starts_with(c)) => {}
        Some(_) => report.add(
            "manifest-field",
            &loc,
            "`provenance` is not one of the three categories",
        ),
        None => report.add("manifest-field", &loc, "`provenance` is missing or empty"),
    }
    for f in ["sanitised_on", "docs_reviewed_on"] {
        if m.get(f).is_some() && !str_field(&m, f).is_some_and(is_date) {
            report.add(
                "manifest-field",
                &loc,
                format!("`{f}` must be a YYYY-MM-DD date"),
            );
        }
    }
    if m.get("source_client_version").is_some()
        && !str_field(&m, "source_client_version").is_some_and(|s| !s.trim().is_empty())
    {
        report.add("manifest-field", &loc, "`source_client_version` is empty");
    }
    let supports_comments = m
        .get("supports_comments")
        .and_then(Value::as_bool)
        .unwrap_or(false);

    let Some(cases) = m.get("cases").and_then(Value::as_array) else {
        report.add("manifest-field", &loc, "`cases` must be a list");
        return;
    };

    // case directories on disk versus manifest cases
    let cases_dir = art_dir.join("cases");
    let on_disk: BTreeSet<String> = list_dir(&cases_dir)
        .into_iter()
        .filter(|(_, d)| *d)
        .map(|(n, _)| n)
        .collect();
    let mut listed: BTreeSet<String> = BTreeSet::new();
    let mut seen_tags: BTreeSet<String> = BTreeSet::new();
    let (mut positive, mut failure) = (false, false);

    for (idx, case) in cases.iter().enumerate() {
        report.cases += 1;
        let Some(id) = str_field(case, "id").filter(|s| !s.is_empty()) else {
            report.add("manifest-field", &loc, format!("case #{idx} has no `id`"));
            continue;
        };
        let cloc = format!("{loc}/{id}");
        if !listed.insert(id.to_string()) {
            report.add("case-id-duplicate", &cloc, "case id listed twice");
        }
        let tags: Vec<&str> = case
            .get("tst")
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(Value::as_str).collect())
            .unwrap_or_default();
        if tags.is_empty() {
            report.add("case-tags-missing", &cloc, "no scenario tag in `tst`");
        }
        for t in &tags {
            if known_tag(t) {
                seen_tags.insert((*t).to_string());
            } else {
                report.add(
                    "case-tag-unknown",
                    &cloc,
                    format!("unknown scenario tag `{t}`"),
                );
            }
        }

        // expected output
        let expected: Vec<&Value> = case
            .get("expected")
            .and_then(Value::as_array)
            .map(|a| a.iter().collect())
            .unwrap_or_default();
        if expected.is_empty() {
            report.add("expected-missing", &cloc, "no expected output");
        }
        let mut marks_malformed = false;
        // Instruction files are read as text: their failure fixtures carry a warning finding
        // instead of the parse state `malformed`.
        let instruction_warning = artefact == "instruction"
            && expected.iter().any(|e| {
                e.get("findings")
                    .and_then(Value::as_array)
                    .is_some_and(|a| !a.is_empty())
            });
        marks_malformed |= instruction_warning;
        failure |= instruction_warning;
        for e in &expected {
            let state = str_field(e, "parse_state");
            if str_field(e, "target").is_none_or(str::is_empty)
                || !e.get("findings").is_some_and(Value::is_array)
            {
                report.add(
                    "expected-field",
                    &cloc,
                    "an expected entry needs `target`, `parse_state` and a `findings` list",
                );
            }
            match state {
                Some(s) if PARSE_STATES.contains(&s) => {
                    marks_malformed |= s == "malformed";
                    failure |= s == "malformed";
                    positive |= s == "valid" || s == "empty";
                }
                _ => report.add(
                    "expected-field",
                    &cloc,
                    "`parse_state` must be valid, empty, malformed or absent",
                ),
            }
        }

        // files
        let generated = case
            .get("generated_at_run_time")
            .is_some_and(|v| !matches!(v, Value::Bool(false) | Value::Null));
        let files: Vec<String> = case
            .get("files")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(Value::as_str)
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default();
        let case_dir = cases_dir.join(id);
        if !case_dir.is_dir() && !generated {
            report.add("case-dir-missing", &cloc, "manifest case has no directory");
        }
        if files.is_empty() && !generated {
            report.add("case-no-files", &cloc, "manifest case lists no files");
        }
        let on_disk_files: BTreeSet<String> = if case_dir.is_dir() {
            files_below(&case_dir).into_iter().collect()
        } else {
            BTreeSet::new()
        };
        let mut unparseable = false;
        for f in &files {
            let p = case_dir.join(f);
            report.files += 1;
            if !p.is_file() {
                if !generated {
                    report.add(
                        "file-missing",
                        &cloc,
                        format!("listed file `{f}` does not exist"),
                    );
                }
                continue;
            }
            if let Ok(bytes) = fs::read(&p) {
                match parses(Path::new(f), &bytes, supports_comments) {
                    Some(true) => report.parsed += 1,
                    Some(false) => unparseable = true,
                    None => {}
                }
            }
        }
        let listed_files: BTreeSet<&String> = files.iter().collect();
        for extra in on_disk_files.iter().filter(|f| !listed_files.contains(f)) {
            report.add(
                "file-unlisted",
                &cloc,
                format!("file `{extra}` is in the case directory but not in `files`"),
            );
        }
        if unparseable && !marks_malformed {
            report.add(
                "unparseable-unmarked",
                &cloc,
                "a file does not parse but no expected entry has parse_state `malformed`",
            );
        }
    }

    for d in on_disk.difference(&listed) {
        report.add(
            "dir-unlisted",
            format!("{loc}/{d}"),
            "case directory is not listed in the manifest",
        );
    }
    // stray entries beside manifest.json and cases/
    for (name, is_dir) in list_dir(art_dir) {
        if !(name == "manifest.json" || (is_dir && name == "cases")) {
            report.add(
                "stray-file",
                format!("{loc}/{name}"),
                "unexpected entry in the artefact folder",
            );
        }
    }
    for (name, is_dir) in list_dir(&cases_dir) {
        if !is_dir {
            report.add(
                "stray-file",
                format!("{loc}/cases/{name}"),
                "a file where only case directories belong",
            );
        }
    }

    if !positive {
        report.add(
            "no-positive-case",
            &loc,
            "no case expects a valid or empty parse state",
        );
    }
    if !failure {
        report.add(
            "no-failure-case",
            &loc,
            "no failure fixture: no case expects parse_state `malformed`",
        );
    }
    if matrix_row {
        for t in required_tags(client, artefact, supports_comments) {
            if !seen_tags.contains(&t) {
                report.add(
                    "scenario-missing",
                    &loc,
                    format!("no case carries scenario {t}"),
                );
            }
        }
    }
}

/// Runs every verifier condition and the secret scan over `root` (the `fixtures` folder).
pub fn verify(root: &Path) -> Report {
    let mut report = Report::default();
    let clients_dir = root.join("clients");
    if !clients_dir.is_dir() {
        report.add(
            "matrix-missing",
            "clients",
            "no `clients` folder under the fixtures root",
        );
        return report;
    }
    for client in CLIENTS {
        for artefact in ARTEFACTS {
            let dir = clients_dir.join(client).join(artefact);
            if dir.join("manifest.json").is_file() {
                verify_manifest(&mut report, &dir, client, artefact, true);
            } else {
                report.add(
                    "matrix-missing",
                    format!("{client}/{artefact}"),
                    "read-supported row has no manifest.json",
                );
            }
        }
    }
    // folders that are not matrix rows
    let known: BTreeMap<&str, Vec<&str>> = CLIENTS
        .iter()
        .map(|c| {
            (
                *c,
                ARTEFACTS
                    .iter()
                    .chain(EXTRA_ARTEFACTS.iter())
                    .copied()
                    .collect(),
            )
        })
        .collect();
    for (client, is_dir) in list_dir(&clients_dir) {
        let Some(arts) = known.get(client.as_str()) else {
            report.add(
                "unknown-row",
                &client,
                "client folder is not a row of the surface matrix",
            );
            continue;
        };
        if !is_dir {
            report.add(
                "stray-file",
                &client,
                "a file where only client folders belong",
            );
            continue;
        }
        for (art, art_is_dir) in list_dir(&clients_dir.join(&client)) {
            if !art_is_dir || !arts.contains(&art.as_str()) {
                report.add(
                    "unknown-row",
                    format!("{client}/{art}"),
                    "artefact folder is not part of the layout",
                );
            } else if EXTRA_ARTEFACTS.contains(&art.as_str()) {
                let dir = clients_dir.join(&client).join(&art);
                if dir.join("manifest.json").is_file() {
                    verify_manifest(&mut report, &dir, &client, &art, false);
                } else {
                    report.add(
                        "matrix-missing",
                        format!("{client}/{art}"),
                        "folder has no manifest.json",
                    );
                }
            }
        }
    }
    // secret scan over every file, manifests included
    match secrets::scan_tree(root) {
        Ok((hits, n)) => {
            report.scanned = n;
            for h in hits {
                report.add(
                    &format!("secret:{}", h.rule),
                    format!("{}:{}", h.file.to_string_lossy().replace('\\', "/"), h.line),
                    "scan hit (value not shown)",
                );
            }
        }
        Err(e) => report.add(
            "secret:scan-failed",
            "fixtures",
            format!("the scan could not read the tree: {}", e.kind()),
        ),
    }
    report.findings.sort();
    report
}

/// Finds the fixtures folder: `--root`, else the nearest `fixtures` folder (with a `clients`
/// folder inside) in the current folder or one of its parents.
pub fn default_root() -> Option<PathBuf> {
    let cwd = std::env::current_dir().ok()?;
    cwd.ancestors()
        .map(|a| a.join("fixtures"))
        .find(|p| p.join("clients").is_dir())
}

#[cfg(test)]
mod tests {
    use super::*;
    use assert_fs::TempDir;
    use assert_fs::prelude::*;
    use std::error::Error;

    type R = Result<(), Box<dyn Error>>;

    /// A minimal valid tree: every matrix row has a manifest with the scenarios it needs.
    fn good_tree() -> Result<TempDir, Box<dyn Error>> {
        let t = TempDir::new()?;
        for client in CLIENTS {
            for artefact in ARTEFACTS {
                let tags = required_tags(client, artefact, true);
                let mut cases = Vec::new();
                // one valid and one malformed case, all required tags spread over them
                for (i, (id, state, file, body)) in [
                    ("ok", "valid", "ok.json", "{}"),
                    ("bad", "malformed", "bad.json", "{ not json"),
                ]
                .iter()
                .enumerate()
                {
                    let dir = t.child(format!("clients/{client}/{artefact}/cases/{id}"));
                    dir.child(file).write_str(body)?;
                    let tst: Vec<String> = if i == 0 {
                        tags.clone()
                    } else {
                        vec!["TST-9".into()]
                    };
                    cases.push(serde_json::json!({
                        "id": id, "tst": tst, "files": [file], "notes": "n",
                        "expected": [{"target": "config", "parse_state": state, "findings": []}]
                    }));
                }
                let manifest = serde_json::json!({
                    "manifest_version": 1, "client": client, "artefact": artefact,
                    "surfaces": [client], "format": "json", "supports_comments": true,
                    "provenance": "sanitized local shape plus official example",
                    "sanitised_on": "2026-12-15", "docs_reviewed_on": "2026-12-15",
                    "source_client_version": "v1", "cases": cases
                });
                t.child(format!("clients/{client}/{artefact}/manifest.json"))
                    .write_str(&serde_json::to_string_pretty(&manifest)?)?;
            }
        }
        Ok(t)
    }

    fn codes(t: &TempDir) -> Vec<String> {
        verify(t.path())
            .findings
            .into_iter()
            .map(|f| f.code)
            .collect()
    }

    fn edit_manifest(t: &TempDir, client: &str, artefact: &str, f: impl FnOnce(&mut Value)) -> R {
        let p = t
            .path()
            .join(format!("clients/{client}/{artefact}/manifest.json"));
        let mut v: Value = serde_json::from_str(&fs::read_to_string(&p)?)?;
        f(&mut v);
        fs::write(p, serde_json::to_string_pretty(&v)?)?;
        Ok(())
    }

    #[test]
    fn good_tree_has_no_findings() -> R {
        let t = good_tree()?;
        let r = verify(t.path());
        assert_eq!(r.findings, vec![], "{}", r.render());
        assert_eq!(r.manifests, 24);
        Ok(())
    }

    #[test]
    fn missing_manifest_for_a_row() -> R {
        let t = good_tree()?;
        fs::remove_file(t.path().join("clients/kilo/skill/manifest.json"))?;
        assert!(codes(&t).contains(&"matrix-missing".to_string()));
        Ok(())
    }

    #[test]
    fn case_directory_not_in_manifest() -> R {
        let t = good_tree()?;
        t.child("clients/codex/mcp/cases/extra/a.json")
            .write_str("{}")?;
        assert!(codes(&t).contains(&"dir-unlisted".to_string()));
        Ok(())
    }

    #[test]
    fn manifest_case_without_directory_or_files() -> R {
        let t = good_tree()?;
        edit_manifest(&t, "codex", "mcp", |v| {
            v["cases"][0]["id"] = "renamed".into();
        })?;
        let c = codes(&t);
        assert!(c.contains(&"case-dir-missing".to_string()), "{c:?}");
        edit_manifest(&t, "kiro", "mcp", |v| {
            v["cases"][0]["files"] = serde_json::json!([])
        })?;
        assert!(codes(&t).contains(&"case-no-files".to_string()));
        Ok(())
    }

    #[test]
    fn listed_file_missing_and_file_unlisted() -> R {
        let t = good_tree()?;
        fs::remove_file(t.path().join("clients/kiro/skill/cases/ok/ok.json"))?;
        t.child("clients/kiro/instruction/cases/ok/loose.md")
            .write_str("x")?;
        let c = codes(&t);
        assert!(c.contains(&"file-missing".to_string()));
        assert!(c.contains(&"file-unlisted".to_string()));
        Ok(())
    }

    #[test]
    fn missing_scenario_for_a_row() -> R {
        let t = good_tree()?;
        edit_manifest(&t, "kilo", "instruction", |v| {
            v["cases"][0]["tst"] = serde_json::json!(["TST-26"])
        })?;
        let r = verify(t.path());
        assert!(
            r.findings
                .iter()
                .any(|f| f.code == "scenario-missing" && f.message.contains("TST-27")),
            "{}",
            r.render()
        );
        Ok(())
    }

    #[test]
    fn comment_scenario_required_only_when_comments_supported() -> R {
        let t = good_tree()?;
        edit_manifest(&t, "kiro", "mcp", |v| {
            v["supports_comments"] = false.into();
            v["cases"][0]["tst"] = serde_json::json!(required_tags("kiro", "mcp", false));
        })?;
        assert_eq!(codes(&t), Vec::<String>::new());
        Ok(())
    }

    #[test]
    fn missing_expected_output_and_bad_state() -> R {
        let t = good_tree()?;
        edit_manifest(&t, "codex", "skill", |v| {
            v["cases"][0]["expected"] = serde_json::json!([])
        })?;
        edit_manifest(&t, "codex", "instruction", |v| {
            v["cases"][1]["expected"][0]["parse_state"] = "broken".into()
        })?;
        let c = codes(&t);
        assert!(c.contains(&"expected-missing".to_string()));
        assert!(c.contains(&"expected-field".to_string()));
        Ok(())
    }

    #[test]
    fn unparseable_file_not_marked_as_failure() -> R {
        let t = good_tree()?;
        edit_manifest(&t, "copilot-cli", "mcp", |v| {
            v["cases"][1]["expected"][0]["parse_state"] = "valid".into()
        })?;
        let c = codes(&t);
        assert!(c.contains(&"unparseable-unmarked".to_string()), "{c:?}");
        assert!(c.contains(&"no-failure-case".to_string()), "{c:?}");
        Ok(())
    }

    #[test]
    fn instruction_failure_fixture_is_marked_by_a_warning() -> R {
        let t = good_tree()?;
        edit_manifest(&t, "codex", "instruction", |v| {
            v["cases"][1]["expected"][0]["parse_state"] = "valid".into();
            v["cases"][1]["expected"][0]["findings"] =
                serde_json::json!(["warning: invalid front matter"]);
        })?;
        assert_eq!(codes(&t), Vec::<String>::new());
        edit_manifest(&t, "codex", "instruction", |v| {
            v["cases"][1]["expected"][0]["findings"] = serde_json::json!([])
        })?;
        let c = codes(&t);
        assert!(
            c.contains(&"unparseable-unmarked".to_string())
                && c.contains(&"no-failure-case".to_string()),
            "{c:?}"
        );
        Ok(())
    }

    #[test]
    fn toml_yaml_front_matter_and_jsonc_parse_rules() {
        assert_eq!(parses(Path::new("a.toml"), b"a = 1", false), Some(true));
        assert_eq!(
            parses(Path::new("a.toml"), b"a = 1\na = 2", false),
            Some(false)
        );
        assert_eq!(
            parses(Path::new("a.toml"), b"\xEF\xBB\xBFa = 1", false),
            Some(true)
        );
        assert_eq!(
            parses(Path::new("a.json"), b"{\"a\": 1,}", false),
            Some(false)
        );
        assert_eq!(
            parses(Path::new("a.jsonc"), b"{\"a\": 1, // c\n}", true),
            Some(true)
        );
        assert_eq!(
            parses(Path::new("a.json"), b"{\"a\": 1 // c\n}", true),
            Some(true)
        );
        assert_eq!(
            parses(Path::new("SKILL.md"), b"---\nname: a\n---\nbody", false),
            Some(true)
        );
        assert_eq!(
            parses(
                Path::new("SKILL.md"),
                b"---\ndescription: a: b\n---\nbody",
                false
            ),
            Some(false)
        );
        assert_eq!(
            parses(Path::new("SKILL.md"), b"no front matter", false),
            None
        );
    }

    #[test]
    fn manifest_fields_are_checked() -> R {
        let t = good_tree()?;
        edit_manifest(&t, "codex", "mcp", |v| {
            v["provenance"] = "".into();
            v["sanitised_on"] = "yesterday".into();
            v["surfaces"] = serde_json::json!([]);
            v.as_object_mut().map(|o| o.remove("format"));
        })?;
        edit_manifest(&t, "kiro", "mcp", |v| v["artefact"] = "skill".into())?;
        let r = verify(t.path());
        let n = r
            .findings
            .iter()
            .filter(|f| f.code == "manifest-field")
            .count();
        assert_eq!(n, 4, "{}", r.render());
        assert!(r.findings.iter().any(|f| f.code == "manifest-identity"));
        Ok(())
    }

    #[test]
    fn duplicate_ids_and_unknown_tags() -> R {
        let t = good_tree()?;
        edit_manifest(&t, "kilo", "mcp", |v| {
            v["cases"][1]["id"] = "ok".into();
            v["cases"][0]["tst"] = serde_json::json!(["TST-99"]);
        })?;
        let c = codes(&t);
        assert!(c.contains(&"case-id-duplicate".to_string()));
        assert!(c.contains(&"case-tag-unknown".to_string()));
        Ok(())
    }

    #[test]
    fn unknown_rows_and_stray_files() -> R {
        let t = good_tree()?;
        t.child("clients/other-client/mcp/manifest.json")
            .write_str("{}")?;
        t.child("clients/codex/mcp/readme.txt").write_str("x")?;
        let c = codes(&t);
        assert!(c.contains(&"unknown-row".to_string()));
        assert!(c.contains(&"stray-file".to_string()));
        Ok(())
    }

    #[test]
    fn planted_secret_fails_the_run() -> R {
        let t = good_tree()?;
        let planted = [
            "{\"token\": \"gh",
            "p_0123456789abcdefghijklmnopqrstuvwxyz\"}",
        ]
        .concat();
        t.child("clients/codex/mcp/cases/ok/ok.json")
            .write_str(&planted)?;
        let r = verify(t.path());
        assert!(
            r.findings.iter().any(|f| f.code.starts_with("secret:")),
            "{}",
            r.render()
        );
        assert!(
            !r.render().contains("0123456789"),
            "the report must not echo the value"
        );
        Ok(())
    }

    #[test]
    fn report_snapshot() -> R {
        let t = good_tree()?;
        fs::remove_file(t.path().join("clients/kilo/skill/manifest.json"))?;
        t.child("clients/codex/mcp/cases/extra/a.json")
            .write_str("{}")?;
        edit_manifest(&t, "kilo", "instruction", |v| {
            v["cases"][0]["tst"] = serde_json::json!(["TST-26"])
        })?;
        insta::assert_snapshot!(verify(t.path()).render());
        Ok(())
    }

    fn copy_tree(from: &Path, to: &Path) -> Result<(), Box<dyn Error>> {
        fs::create_dir_all(to)?;
        for e in fs::read_dir(from)? {
            let e = e?;
            let (src, dst) = (e.path(), to.join(e.file_name()));
            if e.file_type()?.is_dir() {
                copy_tree(&src, &dst)?;
            } else {
                fs::copy(&src, &dst)?;
            }
        }
        Ok(())
    }

    /// GT-06 part S7-17 (TST-S7 fixture secret scan): the step of `cargo xtask check` passes on the
    /// repository fixtures, and a copy with four planted secret forms fails without printing a value.
    #[test]
    fn s7_17_fixture_secret_scan_on_the_repository_fixtures() -> R {
        let root = default_root().ok_or("no fixtures folder")?;
        let clean = verify(&root);
        assert!(clean.findings.is_empty(), "{}", clean.render());
        let t = TempDir::new()?;
        let copy = t.path().join("fixtures");
        copy_tree(&root, &copy)?;
        let codex = copy.join("clients/codex/mcp/cases/empty/codex-home/config.toml");
        // the samples are assembled at run time so this file holds no scannable secret
        let hunter = format!("hunter{}", 22);
        let bearer = "9f8e7d6c".repeat(3);
        let ghp = format!("gh{}_0123456789abcdefghijklmnopqrstuvwxyz", "p");
        let planted = [
            format!("Authorization = \"Bearer {bearer}\""),
            format!("-----BEGIN RSA {}-----", "PRIVATE KEY"),
            format!("url = \"postgres://admin:{hunter}@db.internal/app\""),
            format!("token = \"{ghp}\""),
        ];
        let mut text = fs::read_to_string(&codex)?;
        text.push('\n');
        text.push_str(&planted.join("\n"));
        fs::write(&codex, text)?;
        let bad = verify(&copy);
        let out = bad.render();
        let secret_findings = bad
            .findings
            .iter()
            .filter(|f| f.code.starts_with("secret:"))
            .count();
        assert!(secret_findings >= 3, "{out}");
        for v in [&hunter, &bearer, &ghp] {
            assert!(
                !out.contains(v.as_str()),
                "the report printed a planted value"
            );
        }
        println!(
            "PART S7-17 | TST-S7 fixture secret scan | repository fixtures and a copy with 4 planted forms | clean: 0 findings; planted: {secret_findings} secret findings, 0 values printed"
        );
        Ok(())
    }
}
