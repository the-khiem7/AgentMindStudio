//! Owner-run check of the Claude Code row: write a `.claude.json` planned by the AMS adapter into a
//! sandbox folder, then start the real client's list command against that folder and expect the
//! client to load the planned server (AMS-D120). The test is `#[ignore]`: it starts a client
//! program, which can write outside the folder it is pointed at, so each run
//! `needs the owner's yes per run`. Nothing in this file runs in a normal test run.
//!
//! Command (PowerShell, from `RustSlint\`):
//!
//! ```text
//! cargo test -p ams-contract-tests --test claude_code_owner_run claude_code_loads_an_ams_planned_config -- --ignored --nocapture
//! ```
//!
//! What a run does, in order:
//! 1. creates a sandbox folder under `%TEMP%` (`ams-owner-run-claude-<pid>-<time>`), deleted at the end;
//! 2. plans and applies one AddBinding with the shipped adapter over the fixture
//!    `claude-code/mcp/cases/unknown-field` and writes the candidate into the sandbox as
//!    `claude-home\.claude.json`;
//! 3. runs the client program bundled in the installed VS Code extension 2.1.341
//!    (`%USERPROFILE%\.vscode\extensions\anthropic.claude-code-2.1.341-*\resources\native-binary\claude.exe`)
//!    with the arguments `mcp list`, with `CLAUDE_CONFIG_DIR=<sandbox>\claude-home`, the sandbox as
//!    working folder, a 30 s timeout and a kill-on-drop guard. The rest of the environment is
//!    inherited. The program is the extension's own build, so no other Claude Code is installed;
//! 4. expects exit code 0 and the planned server name in the listing;
//! 5. prints the names (never contents) of files that appeared or changed under the folders listed
//!    below, relative to the user profile.
//!
//! What the client may change: files inside the sandbox (it saves its own state file there);
//! and, because the client resolves some state from the signed-in profile, files under
//! `%USERPROFILE%\.claude\` (sessions, caches, backups, the credential store when a token is
//! refreshed), `%USERPROFILE%\.claude.json` and `%APPDATA%\Claude\`. The planned fake tool
//! `ams-fake-tool` does not exist, so the client reports the server as failing to connect; the
//! check expects the server to be listed, not connected.
//!
//! How to check and roll back: step 5 prints the changed names. Take the listing before the run
//! (`Get-ChildItem -Recurse -Force $env:USERPROFILE\.claude | Select FullName, Length,
//! LastWriteTime`) and a copy of `%USERPROFILE%\.claude.json` first. A new file is removed by
//! deleting it. A changed file is restored from that copy; AMS makes no snapshot of a client's own
//! state. Stop any leftover process with `Get-Process claude -ErrorAction SilentlyContinue |
//! Stop-Process`. Run this check only after the owner's yes and a backup of the profile.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use ams_adapter_api::model::{Intent, McpArtifactSpec, PlanRequest, Transport};

const TIMEOUT: Duration = Duration::from_secs(30);
const SERVER: &str = "ams-owner-check";

/// A sandbox folder under `%TEMP%` that is removed when the guard drops.
struct Sandbox(PathBuf);

impl Sandbox {
    fn new() -> Self {
        let t = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let p =
            std::env::temp_dir().join(format!("ams-owner-run-claude-{}-{t}", std::process::id()));
        std::fs::create_dir_all(&p).unwrap();
        Self(p)
    }
}

impl Drop for Sandbox {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Kills the child when dropped, so a failed assertion never leaves a client running.
struct Guard(Child);

impl Drop for Guard {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// The client program bundled in the installed extension 2.1.341.
fn bundled_client() -> PathBuf {
    let profile = PathBuf::from(std::env::var_os("USERPROFILE").expect("USERPROFILE is not set"));
    let ext = profile.join(".vscode").join("extensions");
    let folder = std::fs::read_dir(&ext)
        .unwrap()
        .filter_map(Result::ok)
        .map(|e| e.path())
        .find(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with("anthropic.claude-code-2.1.341"))
        })
        .expect("the extension 2.1.341 is not installed");
    let exe = folder
        .join("resources")
        .join("native-binary")
        .join("claude.exe");
    assert!(exe.is_file(), "the bundled client program is missing");
    exe
}

/// Plans and applies one AddBinding over the fixture and returns the candidate bytes.
fn planned_config() -> Vec<u8> {
    let entry = ams_adapter_claude_code::register();
    let bytes = common::fixture_bytes("claude-code/mcp/cases/unknown-field/home/.claude.json");
    assert!(!bytes.is_empty(), "fixture");
    let obs = common::obs("claude.mcp", &bytes);
    let plan = entry
        .planner
        .as_ref()
        .unwrap()
        .plan(&PlanRequest {
            intent: Intent::AddBinding {
                artifact: McpArtifactSpec {
                    name: SERVER.into(),
                    transport: Transport::Local {
                        command: "ams-fake-tool".into(),
                        args: vec!["--check".into()],
                    },
                    enabled: None,
                },
            },
            base: &obs,
        })
        .unwrap();
    let cand = entry.applier.as_ref().unwrap().apply(&plan, &obs).unwrap();
    cand.files[0].bytes.clone()
}

type Listing = BTreeMap<PathBuf, (u64, std::time::SystemTime)>;

/// Names, sizes and times of the files below `dir` (depth 4, at most 4000 files), or of the file.
fn listing(p: &Path) -> Listing {
    fn walk(d: &Path, depth: u32, out: &mut Listing) {
        if depth > 4 || out.len() > 4000 {
            return;
        }
        let Ok(rd) = std::fs::read_dir(d) else { return };
        for e in rd.filter_map(Result::ok) {
            let p = e.path();
            match e.metadata() {
                Ok(m) if m.is_dir() => walk(&p, depth + 1, out),
                Ok(m) => {
                    out.insert(p, (m.len(), m.modified().unwrap_or(std::time::UNIX_EPOCH)));
                }
                Err(_) => {}
            }
        }
    }
    let mut out = Listing::new();
    match std::fs::metadata(p) {
        Ok(m) if m.is_file() => {
            out.insert(
                p.to_path_buf(),
                (m.len(), m.modified().unwrap_or(std::time::UNIX_EPOCH)),
            );
        }
        Ok(_) => walk(p, 0, &mut out),
        Err(_) => {}
    }
    out
}

fn outside_paths() -> Vec<PathBuf> {
    let profile = PathBuf::from(std::env::var_os("USERPROFILE").unwrap_or_default());
    let appdata = PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default());
    vec![
        profile.join(".claude"),
        profile.join(".claude.json"),
        appdata.join("Claude"),
    ]
}

/// Runs `program mcp list` with `CLAUDE_CONFIG_DIR` added, output to files in the sandbox, 30 s timeout.
fn run_client(sb: &Sandbox, program: &Path, config_dir: &Path) -> (i32, String) {
    let out = std::fs::File::create(sb.0.join("client.out")).unwrap();
    let err = std::fs::File::create(sb.0.join("client.err")).unwrap();
    let child = Command::new(program)
        .args(["mcp", "list"])
        .env("CLAUDE_CONFIG_DIR", config_dir)
        .current_dir(&sb.0)
        .stdin(Stdio::null())
        .stdout(Stdio::from(out))
        .stderr(Stdio::from(err))
        .spawn()
        .unwrap();
    let mut g = Guard(child);
    let start = Instant::now();
    let code = loop {
        if let Some(s) = g.0.try_wait().unwrap() {
            break s.code().unwrap_or(-1);
        }
        assert!(
            start.elapsed() < TIMEOUT,
            "the client did not finish within 30 s"
        );
        std::thread::sleep(Duration::from_millis(100));
    };
    let text = std::fs::read_to_string(sb.0.join("client.out")).unwrap_or_default();
    (code, text)
}

fn report_outside_changes(before: &Listing, after: &Listing) {
    let profile = std::env::var_os("USERPROFILE")
        .map(PathBuf::from)
        .unwrap_or_default();
    let rel = |p: &Path| p.strip_prefix(&profile).unwrap_or(p).display().to_string();
    let mut changed: Vec<String> = after
        .iter()
        .filter(|(p, v)| before.get(*p) != Some(v))
        .map(|(p, _)| rel(p))
        .collect();
    changed.extend(
        before
            .keys()
            .filter(|p| !after.contains_key(*p))
            .map(|p| format!("removed: {}", rel(p))),
    );
    eprintln!("outside-sandbox changes (names only, relative to the profile): {changed:?}");
}

// needs the owner's yes per run
#[test]
#[ignore = "starts the real Claude Code client; needs the owner's yes per run"]
fn claude_code_loads_an_ams_planned_config() {
    let exe = bundled_client();
    let sb = Sandbox::new();
    let home = sb.0.join("claude-home");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::write(home.join(".claude.json"), planned_config()).unwrap();

    let paths = outside_paths();
    let before: Listing = paths.iter().flat_map(|p| listing(p)).collect();
    let (code, out) = run_client(&sb, &exe, &home);
    let after: Listing = paths.iter().flat_map(|p| listing(p)).collect();
    report_outside_changes(&before, &after);

    assert_eq!(code, 0, "claude mcp list failed");
    assert!(out.contains(SERVER), "the planned server is not listed");
}
