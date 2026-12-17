//! The identity of the pinned runner and its install into an AMS-owned runner folder (FR-MKT-1): Node 22.20 or
//! later, the exact `skills` version in its `package.json` and in `--version`, and the absolute path of its
//! `cli.mjs`. The runner is started as `node <absolute cli.mjs>` with an argument array, never through a shell
//! or `npx`. The install uses `--ignore-scripts` from an injected folder (a sandbox under `%TEMP%` in tests,
//! the AMS data folder in the product after the owner's yes).

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::Duration;

use ams_core::process::{CancelToken, RunSpec, Stop};
use ams_core::skills::command::{NODE_MIN, PIN, check_node_version};
use ams_core::skills::failure::SkillsFailure;
use ams_core::skills::port::RunnerIdentity;

use crate::proc;

/// Per-stream byte limit of a runner run (the output is read through bounded pipes).
pub const OUT_LIMIT: usize = 256 * 1024;

/// The first `node.exe` on `PATH`.
pub fn find_node() -> Option<PathBuf> {
    find_on_path("node.exe")
}

fn find_on_path(exe: &str) -> Option<PathBuf> {
    std::env::var_os("PATH").and_then(|p| {
        std::env::split_paths(&p)
            .map(|d| d.join(exe))
            .find(|c| c.is_file())
    })
}

/// The folder of `git.exe` on `PATH`, for the runner's `PATH`.
pub fn git_dir() -> Option<PathBuf> {
    find_on_path("git.exe").and_then(|p| p.parent().map(Path::to_path_buf))
}

/// The absolute path of the runner's `cli.mjs` below a runner folder.
pub fn cli_path(runner_dir: &Path) -> PathBuf {
    runner_dir
        .join("node_modules")
        .join("skills")
        .join("bin")
        .join("cli.mjs")
}

fn system_root() -> String {
    std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".to_owned())
}

/// A minimal environment for `node` itself (version and npm install): no inherited variable except what
/// Windows needs to start a process.
fn base_env(node: &Path) -> BTreeMap<String, String> {
    let sys = system_root();
    let node_dir = node
        .parent()
        .map(|p| p.display().to_string())
        .unwrap_or_default();
    let mut e = BTreeMap::new();
    e.insert("SystemRoot".to_owned(), sys.clone());
    e.insert("PATH".to_owned(), format!("{node_dir};{sys}\\System32"));
    e.insert("PATHEXT".to_owned(), ".COM;.EXE;.BAT;.CMD".to_owned());
    e
}

fn spec(
    node: &Path,
    args: Vec<OsString>,
    env: BTreeMap<String, String>,
    cwd: Option<PathBuf>,
    timeout: Duration,
) -> RunSpec {
    RunSpec {
        exe: node.to_path_buf(),
        args,
        cwd,
        env: env.into_iter().map(|(k, v)| (k.into(), v.into())).collect(),
        timeout,
        stdout_cap: OUT_LIMIT,
        stderr_cap: OUT_LIMIT,
    }
}

/// `node --version`, checked against Node 22.20.
pub fn node_version(node: &Path) -> Result<(u32, u32, u32), SkillsFailure> {
    let s = spec(
        node,
        vec!["--version".into()],
        base_env(node),
        None,
        Duration::from_secs(20),
    );
    let o = proc::run(&s, &CancelToken::default()).map_err(|_| SkillsFailure::NodeMissing)?;
    if o.stop != Stop::Exited || o.code != Some(0) {
        return Err(SkillsFailure::NodeMissing);
    }
    check_node_version(&String::from_utf8_lossy(&o.stdout))
}

/// The version in the runner's `package.json`, or `None` when the runner is not installed.
fn package_version(runner_dir: &Path) -> Option<String> {
    let p = runner_dir
        .join("node_modules")
        .join("skills")
        .join("package.json");
    let t = std::fs::read_to_string(p).ok()?;
    let v: serde_json::Value = serde_json::from_str(&t).ok()?;
    v.get("version").and_then(|x| x.as_str()).map(str::to_owned)
}

/// The identity of node and the runner: both versions must be exact and `--version` must print the pin.
pub fn identity(runner_dir: &Path, node: Option<&Path>) -> Result<RunnerIdentity, SkillsFailure> {
    let node = node
        .map(Path::to_path_buf)
        .or_else(find_node)
        .ok_or(SkillsFailure::NodeMissing)?;
    let n = node_version(&node)?;
    let Some(ver) = package_version(runner_dir) else {
        return Err(SkillsFailure::RunnerMissing);
    };
    if ver != PIN {
        return Err(SkillsFailure::RunnerVersionMismatch);
    }
    let cli = cli_path(runner_dir);
    if !cli.is_file() {
        return Err(SkillsFailure::RunnerMissing);
    }
    let s = spec(
        &node,
        vec![cli.into_os_string(), "--version".into()],
        base_env(&node),
        None,
        Duration::from_secs(30),
    );
    let o = proc::run(&s, &CancelToken::default()).map_err(|_| SkillsFailure::SpawnFailed)?;
    if o.stop != Stop::Exited || o.code != Some(0) {
        return Err(SkillsFailure::RunnerMissing);
    }
    if String::from_utf8_lossy(&o.stdout).trim() != PIN {
        return Err(SkillsFailure::RunnerVersionMismatch);
    }
    Ok(RunnerIdentity {
        node: n,
        runner_version: ver,
    })
}

/// Installs `skills@1.11.0` into `runner_dir` with `--ignore-scripts`. `offline` adds `--offline` (the tests
/// use the local npm cache and never the network). Runs `node npm-cli.js`, found beside `node.exe`.
pub fn install(runner_dir: &Path, node: Option<&Path>, offline: bool) -> Result<(), SkillsFailure> {
    let node = node
        .map(Path::to_path_buf)
        .or_else(find_node)
        .ok_or(SkillsFailure::NodeMissing)?;
    let npm_cli = node
        .parent()
        .map(|d| {
            d.join("node_modules")
                .join("npm")
                .join("bin")
                .join("npm-cli.js")
        })
        .filter(|p| p.is_file())
        .ok_or(SkillsFailure::NodeMissing)?;
    std::fs::create_dir_all(runner_dir).map_err(|_| SkillsFailure::StagingFailed)?;
    let mut env = base_env(&node);
    // npm reads its cache and its user config from the user's folders; it is not the skills runner
    for k in [
        "USERPROFILE",
        "HOME",
        "APPDATA",
        "LOCALAPPDATA",
        "TEMP",
        "TMP",
    ] {
        if let Some(v) = std::env::var_os(k) {
            env.insert(k.to_owned(), v.to_string_lossy().into_owned());
        }
    }
    let mut args: Vec<OsString> = vec![
        npm_cli.into_os_string(),
        "install".into(),
        "--prefix".into(),
        runner_dir.as_os_str().to_owned(),
        format!("skills@{PIN}").into(),
        "--ignore-scripts".into(),
        "--no-audit".into(),
        "--no-fund".into(),
    ];
    if offline {
        args.push("--offline".into());
    }
    let s = spec(
        &node,
        args,
        env,
        Some(runner_dir.to_path_buf()),
        Duration::from_secs(300),
    );
    let o = proc::run(&s, &CancelToken::default()).map_err(|_| SkillsFailure::SpawnFailed)?;
    if o.stop != Stop::Exited || o.code != Some(0) {
        return Err(SkillsFailure::FetchFailed);
    }
    identity(runner_dir, Some(&node)).map(|_| ())
}

/// The environment of a run of the skills runner inside a staging profile: cleared, then only these
/// variables. The staged home is the runner's home, never the real profile.
#[derive(Debug)]
pub struct ChildEnv<'a> {
    pub node: &'a Path,
    pub home: &'a Path,
    pub appdata: &'a Path,
    pub localappdata: &'a Path,
    pub tmp: &'a Path,
    pub telemetry_off: bool,
    pub caps: &'a ams_core::tree::TreeCaps,
    pub extra: &'a BTreeMap<String, String>,
}

impl ChildEnv<'_> {
    pub fn build(&self) -> BTreeMap<String, String> {
        let sys = system_root();
        let node_dir = self
            .node
            .parent()
            .map(|p| p.display().to_string())
            .unwrap_or_default();
        let git = git_dir()
            .map(|d| d.display().to_string())
            .unwrap_or_default();
        let mut e = BTreeMap::new();
        e.insert("SystemRoot".to_owned(), sys.clone());
        e.insert(
            "PATH".to_owned(),
            format!("{node_dir};{git};{sys}\\System32"),
        );
        e.insert("PATHEXT".to_owned(), ".COM;.EXE;.BAT;.CMD".to_owned());
        for k in ["USERPROFILE", "HOME"] {
            e.insert(k.to_owned(), self.home.display().to_string());
        }
        e.insert("APPDATA".to_owned(), self.appdata.display().to_string());
        e.insert(
            "LOCALAPPDATA".to_owned(),
            self.localappdata.display().to_string(),
        );
        for k in ["TEMP", "TMP"] {
            e.insert(k.to_owned(), self.tmp.display().to_string());
        }
        e.insert("NO_COLOR".to_owned(), "1".to_owned());
        // git never asks for a credential and never reads the system or user configuration (AMS-D61)
        e.insert("GIT_TERMINAL_PROMPT".to_owned(), "0".to_owned());
        e.insert("GIT_CONFIG_NOSYSTEM".to_owned(), "1".to_owned());
        e.insert("GCM_INTERACTIVE".to_owned(), "never".to_owned());
        // the download and extraction limits of the runner come from the package caps (AMS-D62)
        e.insert(
            "SKILLS_DOWNLOAD_MAX_BYTES".to_owned(),
            self.caps.max_total_bytes.to_string(),
        );
        e.insert(
            "SKILLS_EXTRACT_MAX_BYTES".to_owned(),
            self.caps.max_total_bytes.to_string(),
        );
        e.insert(
            "SKILLS_EXTRACT_MAX_FILES".to_owned(),
            self.caps.max_files.to_string(),
        );
        if self.telemetry_off {
            for (k, v) in ams_core::skills::command::TELEMETRY_OFF_ENV {
                e.insert(k.to_owned(), v.to_owned());
            }
        }
        for (k, v) in self.extra {
            e.insert(k.clone(), v.clone());
        }
        e
    }
}

/// Builds the run spec of one runner command.
pub fn run_spec(
    node: &Path,
    cli: &Path,
    args: &[String],
    env: BTreeMap<String, String>,
    cwd: &Path,
    timeout: Duration,
) -> RunSpec {
    let mut a: Vec<OsString> = vec![cli.as_os_str().to_owned()];
    a.extend(args.iter().map(OsString::from));
    spec(node, a, env, Some(cwd.to_path_buf()), timeout)
}

/// The Node version floor, for messages.
pub const fn node_floor() -> (u32, u32) {
    NODE_MIN
}
