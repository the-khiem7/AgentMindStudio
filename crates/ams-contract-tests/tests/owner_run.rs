//! Owner-run checks: write a config planned by an AMS adapter into a sandbox home, then start the
//! real client's list command against that home and expect the client to load the planned server.
//! Every test here is `#[ignore]`: it starts a client program, which can write outside the folder it
//! is pointed at, so each run `needs the owner's yes per run`.
//!
//! Run one check (PowerShell, from `RustSlint\`):
//!
//! ```text
//! cargo test -p ams-contract-tests --test owner_run codex_loads_an_ams_planned_config -- --ignored --nocapture
//! cargo test -p ams-contract-tests --test owner_run kiro_loads_an_ams_planned_config -- --ignored --nocapture
//! ```
//!
//! What a run does, in order:
//! 1. creates a sandbox folder under `%TEMP%` (`ams-owner-run-<pid>-<time>`), and deletes it at the end;
//! 2. plans and applies one AddBinding with the shipped adapter over a fixture file, and writes
//!    the candidate bytes into the sandbox (`config.toml` for Codex, `settings\mcp.json` for Kiro);
//! 3. runs the client with the sandbox as its home and the list command, with a 30 s timeout and a
//!    kill-on-drop guard: `codex mcp list` with `CODEX_HOME=<sandbox>`, `kiro-cli mcp list` with
//!    `KIRO_HOME=<sandbox>`. The rest of the environment is inherited, because Kiro CLI fails with
//!    `home directory not found` in a minimal environment (SPK-7);
//! 4. expects exit code 0 and the planned server name in the listing;
//! 5. prints the names (never contents) of files that appeared or changed outside the sandbox in
//!    the folders listed below, relative to the user profile.
//!
//! What the client may change outside the sandbox: Codex CLI resolves its profile folder from the
//! Windows known-folder API, so it may still create or touch files in `%USERPROFILE%\.codex\`
//! (logs, state, caches). Kiro CLI may create or touch files in `%USERPROFILE%\.kiro\`,
//! `%LOCALAPPDATA%\kiro-cli\` and `%APPDATA%\kiro-cli\` (settings, local database, telemetry
//! state) and may start a background helper that outlives the test; the kill guard ends only the
//! direct child.
//!
//! How to check and roll back: step 5 prints the changed names. Compare them with the folder
//! listing taken before the run (`Get-ChildItem -Recurse -Force <folder> | Select FullName, Length,
//! LastWriteTime`). A new file is removed by deleting it. A changed file is restored from the
//! user's own backup of the profile; AMS makes no snapshot of a client's own state. Run these
//! checks only after a profile backup, and stop any leftover client process with
//! `Get-Process codex, kiro-cli -ErrorAction SilentlyContinue | Stop-Process`.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use ams_adapter_api::AdapterEntry;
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
        let p = std::env::temp_dir().join(format!("ams-owner-run-{}-{t}", std::process::id()));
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

fn find_on_path(names: &[&str]) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .flat_map(|d| names.iter().map(move |n| d.join(n)))
        .find(|p| p.is_file())
}

/// Plans and applies one AddBinding over `fixture` and returns the candidate bytes.
fn planned_config(entry: &AdapterEntry, source: &str, fixture: &str) -> Vec<u8> {
    let bytes = common::fixture_bytes(fixture);
    assert!(!bytes.is_empty(), "fixture {fixture}");
    let obs = common::obs(source, &bytes);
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

/// Names, sizes and times of the files below `dir` (depth 4, at most 4000 files).
fn listing(dir: &Path) -> BTreeMap<PathBuf, (u64, std::time::SystemTime)> {
    fn walk(d: &Path, depth: u32, out: &mut BTreeMap<PathBuf, (u64, std::time::SystemTime)>) {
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
    let mut out = BTreeMap::new();
    walk(dir, 0, &mut out);
    out
}

fn outside_folders() -> Vec<PathBuf> {
    ["USERPROFILE", "LOCALAPPDATA", "APPDATA"]
        .iter()
        .filter_map(|v| std::env::var_os(v).map(|p| (*v, PathBuf::from(p))))
        .flat_map(|(v, base)| match v {
            "USERPROFILE" => vec![base.join(".codex"), base.join(".kiro")],
            _ => vec![base.join("kiro-cli")],
        })
        .collect()
}

/// Runs `program args` with `env` added, output to files in the sandbox, 30 s timeout.
fn run_client(sb: &Sandbox, program: &Path, args: &[&str], env: (&str, &Path)) -> (i32, String) {
    let out = std::fs::File::create(sb.0.join("client.out")).unwrap();
    let err = std::fs::File::create(sb.0.join("client.err")).unwrap();
    let child = Command::new(program)
        .args(args)
        .env(env.0, env.1)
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

fn report_outside_changes(
    before: &BTreeMap<PathBuf, (u64, std::time::SystemTime)>,
    after: &BTreeMap<PathBuf, (u64, std::time::SystemTime)>,
) {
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
#[ignore = "starts the real Codex CLI; needs the owner's yes per run"]
fn codex_loads_an_ams_planned_config() {
    let exe = find_on_path(&["codex.exe", "codex.cmd", "codex"]).expect("codex is not on PATH");
    let sb = Sandbox::new();
    let home = sb.0.join("codex-home");
    std::fs::create_dir_all(&home).unwrap();
    let bytes = planned_config(
        &ams_adapter_codex::register(),
        "codex.config",
        "codex/mcp/cases/comments/codex-home/config.toml",
    );
    std::fs::write(home.join("config.toml"), bytes).unwrap();

    let folders = outside_folders();
    let before: BTreeMap<_, _> = folders.iter().flat_map(|d| listing(d)).collect();
    let (code, out) = run_client(&sb, &exe, &["mcp", "list"], ("CODEX_HOME", &home));
    let after: BTreeMap<_, _> = folders.iter().flat_map(|d| listing(d)).collect();
    report_outside_changes(&before, &after);

    assert_eq!(code, 0, "codex mcp list failed");
    assert!(out.contains(SERVER), "the planned server is not listed");
}

// needs the owner's yes per run
#[test]
#[ignore = "starts the real Kiro CLI; needs the owner's yes per run"]
fn kiro_loads_an_ams_planned_config() {
    let exe = find_on_path(&["kiro-cli.exe", "kiro-cli.cmd", "kiro-cli"])
        .expect("kiro-cli is not on PATH");
    let sb = Sandbox::new();
    let home = sb.0.join("kiro-home");
    std::fs::create_dir_all(home.join("settings")).unwrap();
    let bytes = planned_config(
        &ams_adapter_kiro::register(),
        "kiro.mcp",
        "kiro/mcp/cases/unknown-field/kiro-home/settings/mcp.json",
    );
    std::fs::write(home.join("settings").join("mcp.json"), bytes).unwrap();

    let folders = outside_folders();
    let before: BTreeMap<_, _> = folders.iter().flat_map(|d| listing(d)).collect();
    let (code, out) = run_client(&sb, &exe, &["mcp", "list"], ("KIRO_HOME", &home));
    let after: BTreeMap<_, _> = folders.iter().flat_map(|d| listing(d)).collect();
    report_outside_changes(&before, &after);

    assert_eq!(code, 0, "kiro-cli mcp list failed");
    assert!(out.contains(SERVER), "the planned server is not listed");
}
