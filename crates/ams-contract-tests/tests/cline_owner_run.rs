//! Owner-run check of the Cline row: write a `cline_mcp_settings.json` planned by the AMS adapter
//! into a sandbox profile, start VS Code with that profile and the installed Cline extension 4.1.30,
//! and expect the extension to name the planned server in a log (AMS-D120). The test is `#[ignore]`:
//! it starts a client program, which can write outside the folders it is pointed at, so each run
//! `needs the owner's yes per run`. Nothing in this file runs in a normal test run.
//!
//! Command (PowerShell, from `RustSlint\`):
//!
//! ```text
//! cargo test -p ams-contract-tests --test cline_owner_run cline_loads_an_ams_planned_config -- --ignored --nocapture
//! ```
//!
//! What a run does, in order:
//! 1. creates a sandbox folder under `%TEMP%` (`ams-owner-run-cline-<pid>-<time>`) with a fake
//!    profile `home\`, a user-data folder, an extensions folder and an empty workspace folder; the
//!    whole sandbox is deleted at the end;
//! 2. copies the folder of the installed extension (`%USERPROFILE%\.vscode\extensions\
//!    saoudrizwan.claude-dev-4.1.30`, about 63 MB, read only) into the sandbox extensions folder, so
//!    VS Code never scans or writes the real extensions folder;
//! 3. plans and applies one AddBinding with the shipped adapter over the fixture
//!    `cline/mcp/cases/unknown-field` and writes the candidate into the sandbox as
//!    `home\.cline\data\settings\cline_mcp_settings.json`;
//! 4. starts `%LOCALAPPDATA%\Programs\Microsoft VS Code\Code.exe` with the arguments
//!    `--user-data-dir <sandbox>\user-data --extensions-dir <sandbox>\extensions --disable-updates
//!    --disable-telemetry --disable-workspace-trust --new-window <sandbox>\workspace` and the
//!    environment `USERPROFILE`, `HOME`, `APPDATA` and `LOCALAPPDATA` set to folders inside the
//!    sandbox and `CLINE_DIR` set to `<sandbox>\home\.cline`. The editor opens a window: that is
//!    why this check is owner-run. A hard timeout of 120 s and a kill-on-drop guard end the
//!    process tree (`taskkill /T /F`);
//! 5. polls the log files below `<sandbox>\user-data\logs` for the planned server name and ends as
//!    soon as it is found (the editor is not driven: no sign-in, no task, no input);
//! 6. prints the names (never contents) of files that appeared or changed under the folders listed
//!    below, relative to the user profile.
//!
//! What the client may change: files inside the sandbox; and, if it ignores the environment
//! overrides of the profile folder, files under `%USERPROFILE%\.cline\`, `%APPDATA%\Code\` and
//! `%USERPROFILE%\.vscode\`; and, if an update starts in spite of `--disable-updates`, the install
//! folder `%LOCALAPPDATA%\Programs\Microsoft VS Code\`. The extension copies settings from the two
//! older locations into the current file when it starts: both are below the sandbox profile and
//! absent, so nothing is copied. The planned fake tool `ams-fake-tool` does not exist, so the
//! extension reports the server as failing to start; the check expects the server to be named in
//! a log, not connected. Assumption not yet proved: that the extension writes the name of a
//! configured server to a log before any provider is set up; if the log stays empty the check
//! times out and the owner decides how to observe the load instead (the MCP panel needs a window
//! and is not driven here).
//!
//! How to check and roll back: step 6 prints the changed names. Take the listing before the run
//! (`Get-ChildItem -Recurse -Force $env:USERPROFILE\.cline, $env:APPDATA\Code | Select FullName,
//! Length, LastWriteTime`) and a copy of `%USERPROFILE%\.cline\data\settings\
//! cline_mcp_settings.json` first, or run `cargo xtask profile-backup <folder outside the
//! profile>` and `cargo xtask profile-diff <folder>` afterwards. A new file is removed by deleting
//! it; a changed file is restored from that copy (AMS makes no snapshot of a client's own state).
//! Stop any leftover process with `Get-Process Code -ErrorAction SilentlyContinue | Stop-Process`.
//! Run this check only after the owner's yes and a backup of the profile.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use ams_adapter_api::model::{Intent, McpArtifactSpec, PlanRequest, Transport};

const TIMEOUT: Duration = Duration::from_secs(120);
const SERVER: &str = "ams-owner-check";
const EXTENSION: &str = "saoudrizwan.claude-dev-4.1.30";

/// A sandbox folder under `%TEMP%` that is removed when the guard drops.
struct Sandbox(PathBuf);

impl Sandbox {
    fn new() -> Self {
        let t = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let p =
            std::env::temp_dir().join(format!("ams-owner-run-cline-{}-{t}", std::process::id()));
        std::fs::create_dir_all(&p).unwrap();
        Self(p)
    }
}

impl Drop for Sandbox {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Ends the whole process tree when dropped, so a failed assertion never leaves an editor running.
struct Guard(Child);

impl Drop for Guard {
    fn drop(&mut self) {
        let _ = Command::new("taskkill")
            .args(["/PID", &self.0.id().to_string(), "/T", "/F"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// The installed editor program: the per-user install, or the program named by `AMS_VSCODE_EXE`
/// when VS Code is installed elsewhere.
fn installed_editor() -> PathBuf {
    if let Some(custom) = std::env::var_os("AMS_VSCODE_EXE") {
        let exe = PathBuf::from(custom);
        assert!(exe.is_file(), "AMS_VSCODE_EXE is not a file");
        return exe;
    }
    let local = PathBuf::from(std::env::var_os("LOCALAPPDATA").expect("LOCALAPPDATA is not set"));
    let exe = local
        .join("Programs")
        .join("Microsoft VS Code")
        .join("Code.exe");
    assert!(exe.is_file(), "VS Code is not installed");
    exe
}

/// The folder of the installed extension 4.1.30.
fn installed_extension() -> PathBuf {
    let profile = PathBuf::from(std::env::var_os("USERPROFILE").expect("USERPROFILE is not set"));
    let dir = profile.join(".vscode").join("extensions").join(EXTENSION);
    assert!(dir.is_dir(), "the extension 4.1.30 is not installed");
    dir
}

/// Copies a folder tree (files only, no link is followed).
fn copy_tree(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap().filter_map(Result::ok) {
        let (src, dst) = (e.path(), to.join(e.file_name()));
        let Ok(ft) = e.file_type() else { continue };
        if ft.is_dir() {
            copy_tree(&src, &dst);
        } else if ft.is_file() {
            std::fs::copy(&src, &dst).unwrap();
        }
    }
}

/// Plans and applies one AddBinding over the fixture and returns the candidate bytes.
fn planned_config() -> Vec<u8> {
    let entry = ams_adapter_cline::register();
    let bytes = common::fixture_bytes(
        "cline/mcp/cases/unknown-field/home/.cline/data/settings/cline_mcp_settings.json",
    );
    assert!(!bytes.is_empty(), "fixture");
    let obs = common::obs("cline.mcp", &bytes);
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
    let local = PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default());
    vec![
        profile.join(".cline"),
        profile.join(".vscode").join("argv.json"),
        appdata.join("Code").join("User").join("globalStorage"),
        local
            .join("Programs")
            .join("Microsoft VS Code")
            .join("resources"),
    ]
}

/// True when a log file below `dir` names the server (file contents are never printed).
fn logs_name_the_server(dir: &Path) -> bool {
    fn walk(d: &Path, depth: u32) -> bool {
        if depth > 8 {
            return false;
        }
        let Ok(rd) = std::fs::read_dir(d) else {
            return false;
        };
        for e in rd.filter_map(Result::ok) {
            let p = e.path();
            if p.is_dir() {
                if walk(&p, depth + 1) {
                    return true;
                }
            } else if std::fs::read(&p)
                .is_ok_and(|b| b.windows(SERVER.len()).any(|w| w == SERVER.as_bytes()))
            {
                return true;
            }
        }
        false
    }
    walk(dir, 0)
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
#[ignore = "starts VS Code with the real Cline extension and opens a window; needs the owner's yes per run"]
fn cline_loads_an_ams_planned_config() {
    let exe = installed_editor();
    let extension = installed_extension();
    let sb = Sandbox::new();
    let home = sb.0.join("home");
    for d in [
        home.join(".cline").join("data").join("settings"),
        home.join("AppData").join("Roaming"),
        home.join("AppData").join("Local"),
        sb.0.join("user-data"),
        sb.0.join("extensions"),
        sb.0.join("workspace"),
    ] {
        std::fs::create_dir_all(d).unwrap();
    }
    copy_tree(&extension, &sb.0.join("extensions").join(EXTENSION));
    std::fs::write(
        home.join(".cline")
            .join("data")
            .join("settings")
            .join("cline_mcp_settings.json"),
        planned_config(),
    )
    .unwrap();

    let paths = outside_paths();
    let before: Listing = paths.iter().flat_map(|p| listing(p)).collect();
    let child = Command::new(&exe)
        .arg("--user-data-dir")
        .arg(sb.0.join("user-data"))
        .arg("--extensions-dir")
        .arg(sb.0.join("extensions"))
        .args([
            "--disable-updates",
            "--disable-telemetry",
            "--disable-workspace-trust",
            "--new-window",
        ])
        .arg(sb.0.join("workspace"))
        .env("USERPROFILE", &home)
        .env("HOME", &home)
        .env("APPDATA", home.join("AppData").join("Roaming"))
        .env("LOCALAPPDATA", home.join("AppData").join("Local"))
        .env("CLINE_DIR", home.join(".cline"))
        .current_dir(&sb.0)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let _guard = Guard(child);
    let start = Instant::now();
    let mut loaded = false;
    while start.elapsed() < TIMEOUT {
        if logs_name_the_server(&sb.0.join("user-data").join("logs")) {
            loaded = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(500));
    }
    drop(_guard);
    let after: Listing = paths.iter().flat_map(|p| listing(p)).collect();
    report_outside_changes(&before, &after);
    assert!(
        loaded,
        "the planned server is not named in the extension log"
    );
}
