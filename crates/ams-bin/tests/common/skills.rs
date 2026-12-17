#![allow(dead_code, clippy::unwrap_used, clippy::expect_used, clippy::panic)]
//! Fakes and helpers shared by the skills end-to-end tests: a search endpoint and a local git server on
//! 127.0.0.1 that a test starts and stops, git commands with a clean environment, and the sha256 map of a
//! folder. Everything runs under `%TEMP%`; nothing here uses the network.

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use ams_platform::skills::runner;
use sha2::{Digest, Sha256};
// ------------------------------------------------------------------------------------------ fakes

pub struct Guard(Child);

impl Drop for Guard {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// A search endpoint on 127.0.0.1 that a test starts and stops.
pub struct Search {
    pub port: u16,
    stop: Arc<AtomicBool>,
    th: Option<std::thread::JoinHandle<()>>,
}

impl Search {
    pub fn start() -> Self {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        l.set_nonblocking(true).unwrap();
        let port = l.local_addr().unwrap().port();
        let stop = Arc::new(AtomicBool::new(false));
        let s2 = stop.clone();
        let th = std::thread::spawn(move || {
            while !s2.load(Ordering::SeqCst) {
                match l.accept() {
                    Ok((mut c, _)) => {
                        let _ = c.set_nonblocking(false);
                        let _ = c.set_read_timeout(Some(Duration::from_secs(5)));
                        let mut buf = [0u8; 2048];
                        let _ = c.read(&mut buf);
                        let body = br#"{"skills":[{"id":"o/r/notes","source":"o/r","skillId":"notes","name":"notes","installs":1500}]}"#;
                        let head = format!(
                            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                            body.len()
                        );
                        let _ = c.write_all(head.as_bytes());
                        let _ = c.write_all(body);
                    }
                    Err(_) => std::thread::sleep(Duration::from_millis(10)),
                }
            }
        });
        Search {
            port,
            stop,
            th: Some(th),
        }
    }
}

impl Drop for Search {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(t) = self.th.take() {
            let _ = t.join();
        }
    }
}

pub fn node() -> PathBuf {
    runner::find_node().expect("node on PATH")
}

/// The local git server of the platform tests: bare repositories below `repos`, served over HTTP on 127.0.0.1.
pub fn start_git_server(repos: &Path, dir: &Path) -> (Guard, u16) {
    let tool = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .join("ams-platform")
        .join("tests")
        .join("tools")
        .join("gitsrv.mjs");
    let port_file = dir.join("gitsrv.port");
    let log = dir.join("gitsrv.log");
    let child = Command::new(node())
        .args([
            tool.display().to_string(),
            repos.display().to_string(),
            port_file.display().to_string(),
            log.display().to_string(),
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("start the git server");
    let g = Guard(child);
    let t = Instant::now();
    while t.elapsed() < Duration::from_secs(30) {
        if let Ok(s) = std::fs::read_to_string(&port_file)
            && let Ok(p) = s.trim().parse::<u16>()
        {
            return (g, p);
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    panic!("the git server did not start");
}

/// A git command with a clean environment: no user or system configuration is read.
pub fn git(cwd: &Path, home: &Path, args: &[&str]) {
    let out = Command::new("git")
        .args([
            "-c",
            "user.name=ams-test",
            "-c",
            "user.email=ams-test@127.0.0.1",
            "-c",
            "init.defaultBranch=main",
            "-c",
            "core.autocrlf=false",
        ])
        .args(args)
        .current_dir(cwd)
        .env_clear()
        .env("SystemRoot", std::env::var("SystemRoot").unwrap())
        .env("PATH", std::env::var("PATH").unwrap())
        .env("HOME", home)
        .env("USERPROFILE", home)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "NUL")
        .stdin(Stdio::null())
        .output()
        .expect("git");
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

/// Makes the bare repository `<repos>/<name>.git` from the files of `work`; a second call commits the
/// changes and replaces the repository.
pub fn make_bare_repo(work: &Path, repos: &Path, name: &str) {
    let home = repos.join("githome");
    std::fs::create_dir_all(&home).unwrap();
    git(work, &home, &["init", "-q"]);
    git(work, &home, &["add", "-A"]);
    git(
        work,
        &home,
        &["commit", "-q", "--allow-empty", "-m", "change"],
    );
    let bare = repos.join(format!("{name}.git"));
    if bare.exists() {
        std::fs::remove_dir_all(&bare).unwrap();
    }
    git(
        repos,
        &home,
        &[
            "clone",
            "-q",
            "--bare",
            &work.display().to_string(),
            &format!("{name}.git"),
        ],
    );
}

pub fn write(p: &Path, text: &str) {
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, text).unwrap();
}

/// Relative path to the sha256 of every file below a folder.
pub fn on_disk(folder: &Path) -> BTreeMap<String, String> {
    fn walk(dir: &Path, prefix: &str, out: &mut BTreeMap<String, String>) {
        let Ok(rd) = std::fs::read_dir(dir) else {
            return;
        };
        for e in rd.flatten() {
            let n = e.file_name().to_string_lossy().into_owned();
            let rel = if prefix.is_empty() {
                n
            } else {
                format!("{prefix}/{n}")
            };
            if e.file_type().unwrap().is_dir() {
                out.insert(format!("{rel}/"), String::new());
                walk(&e.path(), &rel, out);
            } else {
                let b = std::fs::read(e.path()).unwrap();
                let hex: String = Sha256::digest(&b)
                    .iter()
                    .map(|x| format!("{x:02x}"))
                    .collect();
                out.insert(rel, hex);
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(folder, "", &mut out);
    out
}

// ------------------------------------------------------------------------------------------ the lab

use std::sync::Mutex;

use ams_app::app::{SkillsOptions, WriteHooks};
use ams_platform::folderwrite::{FolderFault, FolderPoint};
use ams_service_api::{CancelToken, SkillsService};
use ams_view::{
    InstallModeView, SkillApplyView, SkillPlanView, SkillPreviewView, SkillScopeView,
    SkillSourceRequest, SkillTargetId, TelemetryStateView,
};

use super::Profile;
use super::write::World;

/// A node preload (`NODE_OPTIONS=--require`) that records every child process the runner starts, and the
/// runner's own start, one JSON line each. It wraps the whole `child_process` family, so a skill script
/// started through any of its functions would show up here.
const SPY_JS: &str = r#"
const cp = require('child_process');
const fs = require('fs');
const log = process.env.AMS_SPY_LOG;
const rec = (kind, file, args) => {
  try { fs.appendFileSync(log, JSON.stringify({ kind, file: String(file), args: Array.isArray(args) ? args.map(String) : [] }) + '\n'); } catch (e) {}
};
rec('start', process.argv[0], process.argv.slice(1));
rec('env', 'telemetry', [process.env.DISABLE_TELEMETRY, process.env.DO_NOT_TRACK]);
for (const k of ['spawn', 'spawnSync', 'execFile', 'execFileSync', 'fork', 'exec', 'execSync']) {
  const orig = cp[k];
  cp[k] = function (file, ...rest) { rec(k, file, Array.isArray(rest[0]) ? rest[0] : []); return orig.call(this, file, ...rest); };
}
"#;

/// One process the spy saw.
#[derive(Clone, Debug)]
pub struct Started {
    pub kind: String,
    pub file: String,
    pub args: Vec<String>,
}

/// The step of a guarded folder write at which the next write fails (a test seam).
pub type Armed = Arc<Mutex<Option<FolderPoint>>>;

/// A sandbox profile, the real application service over it with the skills side pointed at a sandbox
/// runner folder, a fake search endpoint and a local git server on 127.0.0.1, and a spy on every process
/// the runner starts. Nothing here touches the real profile.
pub struct Lab {
    pub w: World,
    pub runner_dir: PathBuf,
    pub repos: PathBuf,
    pub git_port: u16,
    pub armed: Armed,
    spy_log: PathBuf,
    _search: Search,
    _git: Guard,
}

impl Lab {
    pub fn new(tag: &str) -> Self {
        let p = Profile::new(tag);
        p.five_surfaces();
        let runner_dir = p.sandbox.p("runner");
        let repos = p.sandbox.p("repos");
        std::fs::create_dir_all(&repos).unwrap();
        let spy_js = p.sandbox.p("spy.js");
        std::fs::write(&spy_js, SPY_JS).unwrap();
        let spy_log = p.sandbox.p("spy.log");
        let search = Search::start();
        let (git, git_port) = start_git_server(&repos, &p.sandbox.root);
        let armed: Armed = Arc::new(Mutex::new(None));
        let a2 = armed.clone();
        let mut extra = BTreeMap::new();
        extra.insert(
            "SKILLS_API_URL".to_owned(),
            format!("http://127.0.0.1:{}", search.port),
        );
        extra.insert(
            "NODE_OPTIONS".to_owned(),
            format!(
                "--require \"{}\"",
                spy_js.display().to_string().replace('\\', "/")
            ),
        );
        extra.insert("AMS_SPY_LOG".to_owned(), spy_log.display().to_string());
        let hooks = WriteHooks {
            folder: Some(Arc::new(move |point, _| {
                let at = *a2.lock().unwrap();
                (at == Some(point)).then_some(FolderFault::Fail(5))
            })),
            skills: SkillsOptions {
                runner_dir: Some(runner_dir.clone()),
                offline_install: true,
                extra_env: extra,
                ..Default::default()
            },
            ..Default::default()
        };
        let w = World::over_with(
            p,
            hooks,
            ams_app::build_registry().expect("shipped registry"),
        );
        Lab {
            w,
            runner_dir,
            repos,
            git_port,
            armed,
            spy_log,
            _search: search,
            _git: git,
        }
    }

    /// The Codex CLI skill root of the sandbox profile (the shared agents folder).
    pub fn root(&self) -> PathBuf {
        self.w.p.home.join(".agents").join("skills")
    }

    pub fn sandbox(&self, rel: &str) -> PathBuf {
        self.w.p.sandbox.p(rel)
    }

    pub fn url(&self, repo: &str) -> String {
        format!("http://127.0.0.1:{}/{repo}.git", self.git_port)
    }

    /// Every process the spy recorded so far, in order.
    pub fn started(&self) -> Vec<Started> {
        let Ok(text) = std::fs::read_to_string(&self.spy_log) else {
            return Vec::new();
        };
        text.lines()
            .filter_map(|l| serde_json::from_str::<serde_json::Value>(l).ok())
            .map(|v| Started {
                kind: v["kind"].as_str().unwrap_or("").to_owned(),
                file: v["file"].as_str().unwrap_or("").to_owned(),
                args: v["args"]
                    .as_array()
                    .map(|a| {
                        a.iter()
                            .map(|x| x.as_str().unwrap_or("").to_owned())
                            .collect()
                    })
                    .unwrap_or_default(),
            })
            .collect()
    }

    pub fn svc(&self) -> Arc<dyn SkillsService> {
        self.w.svc.skills_service()
    }

    /// Standard mode, the runner installed offline into the sandbox and the telemetry choice made (off).
    pub fn ready(&self) -> Arc<dyn SkillsService> {
        self.w.standard();
        let s = self.svc();
        s.install_runner(&mut |_| {})
            .expect("offline runner install");
        s.confirm_telemetry(TelemetryStateView::Off).unwrap();
        s
    }

    /// The id of the Codex CLI target.
    pub fn codex(&self, s: &dyn SkillsService) -> SkillTargetId {
        s.skill_targets()
            .unwrap()
            .iter()
            .find(|t| t.label.as_str() == "Codex CLI")
            .expect("the Codex CLI target")
            .id
    }

    pub fn request(&self, source: &str, target: SkillTargetId) -> SkillSourceRequest {
        SkillSourceRequest {
            source: source.to_owned(),
            skill: None,
            targets: vec![target],
            scope: SkillScopeView::User,
            mode: InstallModeView::Copy,
            allow_insecure_source: true,
        }
    }

    pub fn preview(
        &self,
        s: &dyn SkillsService,
        source: &str,
        target: SkillTargetId,
    ) -> Result<SkillPreviewView, ams_service_api::ServiceError> {
        s.preview(
            &self.request(source, target),
            &CancelToken::default(),
            &mut |_| {},
        )
    }

    /// Plans the preview, gives every confirmation the plan asks for and applies it.
    pub fn install(
        &self,
        s: &dyn SkillsService,
        preview: &SkillPreviewView,
    ) -> Result<SkillApplyView, ams_service_api::ServiceError> {
        let plans = s.plan_install(preview.id)?;
        let p = plans.into_iter().next().expect("a plan");
        self.apply(s, &p)
    }

    pub fn apply(
        &self,
        s: &dyn SkillsService,
        p: &SkillPlanView,
    ) -> Result<SkillApplyView, ams_service_api::ServiceError> {
        s.confirm_skill_plan(
            p.plan,
            p.token,
            &p.required_acks,
            p.needs_package_confirmation,
            p.needs_hook_confirmation,
        )?;
        s.apply_skill_plan(p.plan, &CancelToken::default())
    }

    /// Folders and files the staging area holds right now (the scratch folder of the runner stages).
    pub fn staging_entries(&self) -> usize {
        std::fs::read_dir(self.w.p.data.join("skills").join("scratch"))
            .map(|r| r.flatten().count())
            .unwrap_or(0)
    }

    /// Names in the skill root (folders and files), sorted.
    pub fn names(&self) -> Vec<String> {
        let mut v: Vec<String> = std::fs::read_dir(self.root())
            .map(|rd| {
                rd.flatten()
                    .map(|e| e.file_name().to_string_lossy().into_owned())
                    .collect()
            })
            .unwrap_or_default();
        v.sort();
        v
    }
}
