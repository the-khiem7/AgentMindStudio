//! The commands of the skills runner the gateway may start, and the allowlist they are checked against
//! (AMS-D99, AMS-D100, AMS-D61, AMS-D101). A command is built from typed parts and turned into an argument
//! array; the array is checked again against the allowlist before it is handed to the process port, so a
//! request cannot add a flag the decision refused (`--symlink`, `--discover`, `--prune` and the others).

use super::failure::SkillsFailure;

/// The exact runner version AMS supports (AMS-D60).
pub const PIN: &str = "1.11.0";
/// The Node.js version the runner needs: 22.20 or later.
pub const NODE_MIN: (u32, u32) = (22, 20);

/// The variables the 1.11.0 source reads to switch its telemetry off (AMS-D100).
pub const TELEMETRY_OFF_ENV: [(&str, &str); 2] =
    [("DISABLE_TELEMETRY", "1"), ("DO_NOT_TRACK", "1")];

/// Runner arguments the gateway may pass. A flag that is not here is refused.
pub const ALLOWED_COMMANDS: [&str; 9] = [
    "add", "use", "update", "remove", "ls", "list", "find", "check", "init",
];
pub const ALLOWED_FLAGS: [&str; 13] = [
    "-g",
    "-y",
    "--json",
    "--copy",
    "--agent",
    "--skill",
    "--list",
    "--no-telemetry",
    "--no-config",
    "--no-gitignore",
    "-q",
    "--source",
    "--version",
];
/// Named in AMS-D99 as never passed. Kept as data so a test pins the list.
pub const REFUSED_FLAGS: [&str; 11] = [
    "--discover",
    "--prune",
    "--symlink",
    "--all",
    "--rename",
    "--metadata",
    "--subagent",
    "--full-depth",
    "--no-lockfile",
    "--bypass-audit",
    "--force",
];

/// A client the runner can write for, by its runner name.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum RunnerAgent {
    Codex,
    KiroCli,
    Kilo,
    GithubCopilot,
    ClaudeCode,
}

impl RunnerAgent {
    pub const fn id(self) -> &'static str {
        match self {
            Self::Codex => "codex",
            Self::KiroCli => "kiro-cli",
            Self::Kilo => "kilo",
            Self::GithubCopilot => "github-copilot",
            Self::ClaudeCode => "claude-code",
        }
    }
    /// The skill root the runner writes for this agent, relative to its home (the table of AMS-D52).
    pub const fn root(self) -> &'static str {
        match self {
            Self::Codex | Self::Kilo | Self::GithubCopilot => ".agents/skills",
            Self::KiroCli => ".kiro/skills",
            Self::ClaudeCode => ".claude/skills",
        }
    }
}

/// What kind of source a string is. The update rule depends on it (AMS-D68).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SourceKind {
    GitHub,
    Git,
    Local,
    WellKnown,
    Archive,
}

impl SourceKind {
    pub const fn label(self) -> &'static str {
        match self {
            Self::GitHub => "github",
            Self::Git => "git",
            Self::Local => "local",
            Self::WellKnown => "well-known",
            Self::Archive => "archive",
        }
    }
    pub fn from_label(s: &str) -> Option<Self> {
        [
            Self::GitHub,
            Self::Git,
            Self::Local,
            Self::WellKnown,
            Self::Archive,
        ]
        .into_iter()
        .find(|k| k.label() == s)
    }
}

/// How an update runs for a source kind (AMS-D68).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UpdatePlan {
    /// The runner's own `update`: GitHub-tracked skills compare a folder hash.
    RunnerUpdate,
    /// Run `add` again with the stored source: the full gate, a staged result, a diff preview and a
    /// local-edit warning.
    AddAgain,
}

pub fn update_plan(kind: SourceKind) -> UpdatePlan {
    match kind {
        SourceKind::GitHub => UpdatePlan::RunnerUpdate,
        _ => UpdatePlan::AddAgain,
    }
}

fn has_control(s: &str) -> bool {
    s.chars().any(|c| c.is_control())
}

fn loopback_or_private(host: &str) -> bool {
    let h = host
        .trim_matches(|c| c == '[' || c == ']')
        .to_ascii_lowercase();
    if h == "localhost" || h == "::1" || h.ends_with(".local") || h.ends_with(".internal") {
        return true;
    }
    let p: Vec<u32> = h.split('.').filter_map(|x| x.parse().ok()).collect();
    if p.len() == 4 && h.split('.').count() == 4 {
        return p[0] == 10
            || p[0] == 127
            || (p[0] == 192 && p[1] == 168)
            || (p[0] == 172 && (16..=31).contains(&p[1]))
            || (p[0] == 169 && p[1] == 254)
            || p[0] == 0;
    }
    false
}

/// Checks a source string typed by the user and classifies it. `allow_insecure` is the confirmation of
/// an `http` source or a private address (AMS-D62). Refuses: a value that starts with `-`, a control
/// character, user info in a URL (AMS-D61), an SSH form and a Notion source (AMS-D101).
pub fn classify_source(source: &str, allow_insecure: bool) -> Result<SourceKind, SkillsFailure> {
    let s = source.trim();
    if s.is_empty() || s.len() > 2048 || has_control(s) || s.starts_with('-') {
        return Err(SkillsFailure::SourceRefused);
    }
    let lower = s.to_ascii_lowercase();
    if lower == "notion" || lower.starts_with("notion:") {
        return Err(SkillsFailure::SourceRefused);
    }
    if lower.starts_with("ssh://")
        || lower.starts_with("git+ssh://")
        || lower.starts_with("git@")
        || lower.starts_with("git://")
    {
        return Err(SkillsFailure::SourceRefused);
    }
    if let Some((scheme, rest)) = s.split_once("://") {
        let scheme = scheme.to_ascii_lowercase();
        if scheme != "http" && scheme != "https" {
            return Err(SkillsFailure::SourceRefused);
        }
        let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
        if authority.contains('@') || authority.is_empty() {
            return Err(SkillsFailure::SourceRefused);
        }
        let host = if authority.starts_with('[') {
            authority
                .split(']')
                .next()
                .unwrap_or("")
                .trim_start_matches('[')
        } else {
            authority.split(':').next().unwrap_or("")
        };
        let host_l = host.to_ascii_lowercase();
        if host_l == "notion.so"
            || host_l.ends_with(".notion.so")
            || host_l.ends_with(".notion.site")
            || host_l == "www.notion.so"
        {
            return Err(SkillsFailure::SourceRefused);
        }
        if (scheme == "http" || loopback_or_private(host)) && !allow_insecure {
            return Err(SkillsFailure::SourceRefused);
        }
        let path = rest[authority.len()..].to_ascii_lowercase();
        let path = path.split(['?', '#']).next().unwrap_or("").to_owned();
        let archive_host = matches!(
            host_l.as_str(),
            "raw.githubusercontent.com" | "codeload.github.com" | "objects.githubusercontent.com"
        );
        let archive_path = (host_l == "github.com"
            && (path.contains("/archive/")
                || path.contains("/raw/")
                || path.contains("/releases/download/")))
            || (host_l == "gitlab.com"
                && (path.contains("/-/archive/") || path.contains("/-/raw/")));
        if archive_host || archive_path {
            return Ok(SourceKind::Archive);
        }
        if host_l == "github.com" {
            return Ok(SourceKind::GitHub);
        }
        if path.trim_end_matches('/').ends_with(".git") {
            return Ok(SourceKind::Git);
        }
        return Ok(SourceKind::WellKnown);
    }
    // a Windows path, a UNC path, a relative folder
    let b = s.as_bytes();
    let drive = b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':';
    if drive || s.starts_with('\\') || s.starts_with('/') || s.starts_with('.') {
        return Ok(SourceKind::Local);
    }
    // `owner/repo` or `owner/repo@skill`
    let core = s.split('@').next().unwrap_or(s);
    let parts: Vec<&str> = core.split('/').collect();
    let slug_ok = |p: &str| {
        !p.is_empty()
            && p.chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
    };
    if parts.len() == 2 && parts.iter().all(|p| slug_ok(p)) {
        return Ok(SourceKind::GitHub);
    }
    // a bare domain is a well-known source
    if !s.contains(['/', '\\', ' ']) && s.contains('.') {
        return Ok(SourceKind::WellKnown);
    }
    Ok(SourceKind::Local)
}

fn name_ok(n: &str) -> bool {
    !n.is_empty()
        && n.len() <= 255
        && !n.starts_with('-')
        && !has_control(n)
        && !n.contains(['"', '\'', '`'])
}

/// One runner command with its typed parts. The shape of every variant is pinned by the contract test.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SkillCommand {
    Version,
    Find {
        query: String,
    },
    List,
    Check,
    /// `add <source> --list`: names the skills of a source without installing.
    AddList {
        source: String,
    },
    Add {
        source: String,
        skills: Vec<String>,
        agents: Vec<RunnerAgent>,
    },
    /// `use <source> --skill <name>`: the prompt of one skill without installing it.
    Use {
        source: String,
        skill: String,
    },
    Update {
        names: Vec<String>,
    },
    Remove {
        names: Vec<String>,
        agents: Vec<RunnerAgent>,
    },
    Init {
        name: String,
    },
}

impl SkillCommand {
    /// The command changes files in the staging profile (it never changes a real root).
    pub fn mutates_staging(&self) -> bool {
        matches!(
            self,
            Self::Add { .. }
                | Self::Use { .. }
                | Self::Update { .. }
                | Self::Remove { .. }
                | Self::Init { .. }
        )
    }

    /// The runner reads the network for this command.
    pub fn may_use_network(&self) -> bool {
        matches!(
            self,
            Self::Find { .. }
                | Self::Add { .. }
                | Self::AddList { .. }
                | Self::Use { .. }
                | Self::Update { .. }
                | Self::Check
        )
    }

    /// The argument array after `node <cli.mjs>`. Telemetry flags are included where the command
    /// accepts them; the environment carries the rest (AMS-D100).
    pub fn args(&self) -> Result<Vec<String>, SkillsFailure> {
        let mut a: Vec<String> = Vec::new();
        let push = |a: &mut Vec<String>, xs: &[&str]| a.extend(xs.iter().map(|s| (*s).to_owned()));
        match self {
            Self::Version => push(&mut a, &["--version"]),
            Self::Find { query } => {
                let q = query.trim();
                if !name_ok(q) || q.len() > 200 {
                    return Err(SkillsFailure::ArgumentRefused);
                }
                push(&mut a, &["find"]);
                a.push(q.to_owned());
            }
            Self::List => push(&mut a, &["ls", "-g", "--json"]),
            Self::Check => push(&mut a, &["check"]),
            Self::AddList { source } => {
                classify_source(source, true)?;
                push(&mut a, &["add"]);
                a.push(source.trim().to_owned());
                push(
                    &mut a,
                    &[
                        "-g",
                        "-y",
                        "--list",
                        "--no-telemetry",
                        "--no-config",
                        "--no-gitignore",
                    ],
                );
            }
            Self::Add {
                source,
                skills,
                agents,
            } => {
                let kind = classify_source(source, true)?;
                if agents.is_empty() {
                    return Err(SkillsFailure::ArgumentRefused);
                }
                push(&mut a, &["add"]);
                a.push(source.trim().to_owned());
                push(&mut a, &["-g", "-y"]);
                // the runner refuses `--json` for a well-known source (AMS-D62)
                if kind != SourceKind::WellKnown {
                    push(&mut a, &["--json"]);
                }
                push(&mut a, &["--copy"]);
                push(&mut a, &["--agent"]);
                let mut ids: Vec<&str> = agents.iter().map(|g| g.id()).collect();
                ids.dedup();
                a.extend(ids.into_iter().map(str::to_owned));
                if !skills.is_empty() {
                    push(&mut a, &["--skill"]);
                    for s in skills {
                        if !name_ok(s) {
                            return Err(SkillsFailure::ArgumentRefused);
                        }
                        a.push(s.clone());
                    }
                }
                push(&mut a, &["--no-telemetry", "--no-config", "--no-gitignore"]);
            }
            Self::Use { source, skill } => {
                classify_source(source, true)?;
                if !name_ok(skill) {
                    return Err(SkillsFailure::ArgumentRefused);
                }
                push(&mut a, &["use"]);
                a.push(source.trim().to_owned());
                push(&mut a, &["--skill"]);
                a.push(skill.clone());
            }
            Self::Update { names } => {
                push(&mut a, &["update"]);
                for n in names {
                    if !name_ok(n) {
                        return Err(SkillsFailure::ArgumentRefused);
                    }
                    a.push(n.clone());
                }
                push(&mut a, &["-g", "-y"]);
            }
            Self::Remove { names, agents } => {
                if names.is_empty() {
                    return Err(SkillsFailure::ArgumentRefused);
                }
                push(&mut a, &["remove"]);
                for n in names {
                    if !name_ok(n) {
                        return Err(SkillsFailure::ArgumentRefused);
                    }
                    a.push(n.clone());
                }
                push(&mut a, &["-g", "-y"]);
                if !agents.is_empty() {
                    push(&mut a, &["--agent"]);
                    a.extend(agents.iter().map(|g| g.id().to_owned()));
                }
            }
            Self::Init { name } => {
                if !name_ok(name) || name.contains(['/', '\\', ':']) || name.contains("..") {
                    return Err(SkillsFailure::ArgumentRefused);
                }
                push(&mut a, &["init"]);
                a.push(name.clone());
            }
        }
        check_allowlist(&a)?;
        Ok(a)
    }

    /// The command as shown to the user before the run: `skills <arguments>`. The runner path is not
    /// shown; a path inside an argument is redacted by the caller (FR-MKT-6).
    pub fn display(&self) -> Result<String, SkillsFailure> {
        let args = self.args()?;
        let quoted: Vec<String> = args
            .iter()
            .map(|a| {
                if a.contains(' ') {
                    format!("\"{a}\"")
                } else {
                    a.clone()
                }
            })
            .collect();
        Ok(format!("skills {}", quoted.join(" ")))
    }
}

/// Checks an argument array against the allowlist: the first element is an allowed command or
/// `--version`, every argument that starts with `-` is an allowed flag, and a refused flag is named.
pub fn check_allowlist(args: &[String]) -> Result<(), SkillsFailure> {
    let Some(first) = args.first() else {
        return Err(SkillsFailure::ArgumentRefused);
    };
    if !ALLOWED_COMMANDS.contains(&first.as_str()) && first != "--version" {
        return Err(SkillsFailure::ArgumentRefused);
    }
    for a in args.iter().skip(1) {
        if a.starts_with('-') && !ALLOWED_FLAGS.contains(&a.as_str()) {
            return Err(SkillsFailure::ArgumentRefused);
        }
        if a.contains('\0') {
            return Err(SkillsFailure::ArgumentRefused);
        }
    }
    Ok(())
}

/// Parses `node --version` text (`v22.20.0`) and checks it against [`NODE_MIN`].
pub fn check_node_version(text: &str) -> Result<(u32, u32, u32), SkillsFailure> {
    let t = text.trim().trim_start_matches('v');
    let mut it = t.split('.').map(|p| p.trim().parse::<u32>());
    let (Some(Ok(maj)), Some(Ok(min)), Some(Ok(pat))) = (it.next(), it.next(), it.next()) else {
        return Err(SkillsFailure::NodeMissing);
    };
    if (maj, min) < NODE_MIN {
        return Err(SkillsFailure::NodeTooOld);
    }
    Ok((maj, min, pat))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn add(source: &str) -> SkillCommand {
        SkillCommand::Add {
            source: source.into(),
            skills: vec!["demo".into()],
            agents: vec![RunnerAgent::Codex],
        }
    }

    #[test]
    fn an_add_is_copy_mode_with_telemetry_off_and_never_a_link() {
        let a = add("C:\\src\\pkg").args().unwrap();
        for f in [
            "-g",
            "-y",
            "--json",
            "--copy",
            "--no-telemetry",
            "--no-config",
            "--no-gitignore",
        ] {
            assert!(a.iter().any(|x| x == f), "{f} missing in {a:?}");
        }
        assert!(!a.iter().any(|x| x == "--symlink"));
        assert_eq!(
            &a[a.iter().position(|x| x == "--agent").unwrap() + 1],
            "codex"
        );
    }

    #[test]
    fn every_refused_flag_fails_the_allowlist_and_no_allowed_flag_is_refused() {
        for f in REFUSED_FLAGS {
            let args = vec!["add".to_owned(), "x".to_owned(), f.to_owned()];
            assert_eq!(
                check_allowlist(&args),
                Err(SkillsFailure::ArgumentRefused),
                "{f}"
            );
            assert!(!ALLOWED_FLAGS.contains(&f));
        }
        for f in ALLOWED_FLAGS {
            assert!(!REFUSED_FLAGS.contains(&f));
        }
        assert!(check_allowlist(&["bogus".to_owned()]).is_err());
        assert!(check_allowlist(&[]).is_err());
    }

    #[test]
    fn a_name_that_looks_like_a_flag_is_refused_before_it_reaches_the_runner() {
        let bad = SkillCommand::Add {
            source: "C:\\src".into(),
            skills: vec!["--discover".into()],
            agents: vec![RunnerAgent::Codex],
        };
        assert_eq!(bad.args(), Err(SkillsFailure::ArgumentRefused));
        assert!(
            SkillCommand::Find {
                query: "--prune".into()
            }
            .args()
            .is_err()
        );
        assert!(
            SkillCommand::Remove {
                names: vec!["-x".into()],
                agents: vec![]
            }
            .args()
            .is_err()
        );
        assert!(
            SkillCommand::Init {
                name: "../x".into()
            }
            .args()
            .is_err()
        );
        assert!(add("--symlink").args().is_err());
    }

    #[test]
    fn sources_are_classified_and_the_deferred_ones_are_refused() {
        use SourceKind::*;
        assert_eq!(
            classify_source("vercel-labs/agent-skills", false),
            Ok(GitHub)
        );
        assert_eq!(classify_source("https://github.com/o/r", false), Ok(GitHub));
        assert_eq!(classify_source("C:\\x\\pkg", false), Ok(Local));
        assert_eq!(classify_source("https://example.com/r.git", false), Ok(Git));
        assert_eq!(classify_source("https://example.com", false), Ok(WellKnown));
        assert_eq!(
            classify_source("https://github.com/o/r/archive/main.zip", false),
            Ok(Archive)
        );
        // AMS-D101: private, SSH and Notion are not offered; AMS-D61: no user info
        for bad in [
            "https://user:pw@example.com/r.git",
            "https://token@example.com/r.git",
            "git@github.com:o/r.git",
            "ssh://git@example.com/r.git",
            "notion",
            "https://www.notion.so/page",
            "-g",
            "",
        ] {
            assert_eq!(
                classify_source(bad, true),
                Err(SkillsFailure::SourceRefused),
                "{bad}"
            );
        }
        // AMS-D62: http and a private address need the confirmation
        assert!(classify_source("http://example.com/r.git", false).is_err());
        assert!(classify_source("https://192.168.1.4/r.git", false).is_err());
        assert_eq!(classify_source("http://127.0.0.1:9/r.git", true), Ok(Git));
    }

    #[test]
    fn update_is_add_again_except_for_github() {
        assert_eq!(update_plan(SourceKind::GitHub), UpdatePlan::RunnerUpdate);
        for k in [
            SourceKind::Git,
            SourceKind::Local,
            SourceKind::WellKnown,
            SourceKind::Archive,
        ] {
            assert_eq!(update_plan(k), UpdatePlan::AddAgain);
        }
    }

    #[test]
    fn node_version_gate() {
        assert_eq!(check_node_version("v22.20.0\n"), Ok((22, 20, 0)));
        assert_eq!(check_node_version("v24.13.1"), Ok((24, 13, 1)));
        assert_eq!(
            check_node_version("v22.19.9"),
            Err(SkillsFailure::NodeTooOld)
        );
        assert_eq!(
            check_node_version("v20.0.0"),
            Err(SkillsFailure::NodeTooOld)
        );
        assert_eq!(
            check_node_version("garbage"),
            Err(SkillsFailure::NodeMissing)
        );
    }

    #[test]
    fn the_display_text_names_the_runner_arguments_only() {
        let d = add("https://example.com/r.git").display().unwrap();
        assert!(
            d.starts_with("skills add https://example.com/r.git -g -y --json --copy --agent codex")
        );
        assert!(d.ends_with("--no-gitignore"));
    }
}
