//! The skills gateway: the staged, allowlisted, job-object-supervised runner behind the `SkillsRunnerPort`.
//! One staging profile per operation under an injected scratch folder; the runner gets the staged home, a
//! cleared environment with the telemetry opt-out, a job object, byte-limited pipes, a timeout and the
//! cancel token. Every string that leaves the gateway passed the redactor. The real profile is never the
//! runner's home and no real skill root is given to it.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use ams_core::process::{CancelToken, Stop};
use ams_core::skills::command::{RunnerAgent, SkillCommand};
use ams_core::skills::failure::SkillsFailure;
use ams_core::skills::gate::{PackageTree, StagedProfile};
use ams_core::skills::port::{
    RunEnd, RunOutput, RunnerIdentity, SkillsRunnerPort, StageId, Telemetry,
};
use ams_core::skills::redact::Redactor;
use ams_core::tree::TreeCaps;

use super::runner::{self, ChildEnv};
use super::treeread::{fingerprint, read_package};
use crate::fsx::verbatim;
use crate::proc;
use crate::sandbox::remove_tree;

/// What the gateway needs from its host. Every folder is injected: nothing here names a real profile folder.
#[derive(Clone, Debug)]
pub struct GatewayConfig {
    /// The AMS-owned runner folder that holds `node_modules/skills` (a sandbox under `%TEMP%` in tests).
    pub runner_dir: PathBuf,
    /// The folder the staging profiles are made in (a sandbox under `%TEMP%` in tests).
    pub scratch: PathBuf,
    /// `node.exe`; `None` searches `PATH`.
    pub node: Option<PathBuf>,
    /// Extra variables for the child environment, for example `SKILLS_API_URL` that points the search at a
    /// fake endpoint on the loopback address.
    pub extra_env: BTreeMap<String, String>,
    pub caps: TreeCaps,
    /// Folders outside the staging profile that must not change during a run (the real skill roots).
    pub watch: Vec<PathBuf>,
    pub timeout: Duration,
}

impl GatewayConfig {
    pub fn new(runner_dir: PathBuf, scratch: PathBuf) -> Self {
        Self {
            runner_dir,
            scratch,
            node: None,
            extra_env: BTreeMap::new(),
            caps: TreeCaps::D58,
            watch: Vec::new(),
            timeout: Duration::from_secs(120),
        }
    }
}

struct StageState {
    root: PathBuf,
    telemetry: Telemetry,
    outside: Vec<(PathBuf, String)>,
    redactor: Redactor,
}

pub struct SkillsGateway {
    cfg: GatewayConfig,
    stages: Mutex<BTreeMap<StageId, StageState>>,
    next: AtomicU64,
}

impl std::fmt::Debug for SkillsGateway {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("SkillsGateway")
    }
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// The 8.3 form of an existing path, when it has one.
#[allow(unsafe_code)] // one Win32 call: GetShortPathNameW
fn short_form(p: &Path) -> Option<String> {
    use std::os::windows::ffi::OsStrExt;
    use windows::Win32::Storage::FileSystem::GetShortPathNameW;
    use windows::core::PCWSTR;
    let wide: Vec<u16> = p.as_os_str().encode_wide().chain(Some(0)).collect();
    let mut buf = vec![0u16; 1024];
    // SAFETY: `wide` is NUL-terminated and `buf` is a valid writable buffer of the length passed.
    let n = unsafe { GetShortPathNameW(PCWSTR(wide.as_ptr()), Some(&mut buf)) } as usize;
    if n == 0 || n > buf.len() {
        return None;
    }
    Some(String::from_utf16_lossy(&buf[..n]))
}

fn add_root(r: &mut Redactor, p: &Path, token: &str) {
    r.add(&p.display().to_string(), token);
    if let Ok(c) = dunce::canonicalize(p) {
        r.add(&c.display().to_string(), token);
    }
    if let Some(s) = short_form(p) {
        r.add(&s, token);
    }
}

/// The redaction roots of a staged run, and the real user locations of this process.
fn redactor_for(root: &Path, home: &Path, runner_dir: &Path, scratch: &Path) -> Redactor {
    let mut r = Redactor::new();
    add_root(&mut r, &root.join("tmp"), "%TEMP%");
    add_root(&mut r, home, "$HOME");
    add_root(&mut r, &root.join("appdata"), "%APPDATA%");
    add_root(&mut r, &root.join("localappdata"), "%LOCALAPPDATA%");
    add_root(&mut r, runner_dir, "$RUNNER");
    add_root(&mut r, &root.join("work"), "$WORK");
    add_root(&mut r, &root.join("src"), "$SRC");
    add_root(&mut r, root, "$STAGING");
    add_root(&mut r, scratch, "$SCRATCH");
    for (var, tok) in [
        ("LOCALAPPDATA", "%LOCALAPPDATA%"),
        ("APPDATA", "%APPDATA%"),
        ("TEMP", "%TEMP%"),
        ("USERPROFILE", "$HOME"),
    ] {
        if let Some(v) = std::env::var_os(var) {
            add_root(&mut r, Path::new(&v), tok);
        }
    }
    r
}

/// Every top-level entry the runner may create for these agents.
fn allowed_top(agents: &[RunnerAgent]) -> Vec<String> {
    let mut v: Vec<String> = vec![".agents".to_owned()];
    for a in agents {
        let top = a.root().split('/').next().unwrap_or("").to_owned();
        if !top.is_empty() && !v.contains(&top) {
            v.push(top);
        }
    }
    v
}

const ALL_ROOTS: [RunnerAgent; 3] = [
    RunnerAgent::Codex,
    RunnerAgent::KiroCli,
    RunnerAgent::ClaudeCode,
];

impl SkillsGateway {
    pub fn new(cfg: GatewayConfig) -> Self {
        Self {
            cfg,
            stages: Mutex::new(BTreeMap::new()),
            next: AtomicU64::new(1),
        }
    }

    pub fn config(&self) -> &GatewayConfig {
        &self.cfg
    }

    /// The staged home of a live stage, for tests that look at the staged profile.
    pub fn staged_home(&self, stage: StageId) -> Option<PathBuf> {
        lock(&self.stages).get(&stage).map(|s| s.root.join("home"))
    }

    /// The staging root of a live stage.
    pub fn staged_root(&self, stage: StageId) -> Option<PathBuf> {
        lock(&self.stages).get(&stage).map(|s| s.root.clone())
    }

    /// Number of staging folders that still exist below the scratch folder.
    pub fn staging_folders(&self) -> usize {
        std::fs::read_dir(&self.cfg.scratch)
            .map(|rd| {
                rd.flatten()
                    .filter(|e| e.file_name().to_string_lossy().starts_with("ams-skills-"))
                    .count()
            })
            .unwrap_or(0)
    }

    fn node(&self) -> Result<PathBuf, SkillsFailure> {
        self.cfg
            .node
            .clone()
            .or_else(runner::find_node)
            .ok_or(SkillsFailure::NodeMissing)
    }

    fn root_of(&self, stage: StageId) -> Result<(PathBuf, Telemetry), SkillsFailure> {
        lock(&self.stages)
            .get(&stage)
            .map(|s| (s.root.clone(), s.telemetry))
            .ok_or(SkillsFailure::StagingFailed)
    }

    fn redact_with(&self, stage: Option<StageId>, text: &str) -> String {
        if let Some(id) = stage
            && let Some(s) = lock(&self.stages).get(&id)
        {
            return s.redactor.text(text);
        }
        self.redactor_global().text(text)
    }

    fn redactor_global(&self) -> Redactor {
        let mut r = Redactor::new();
        add_root(&mut r, &self.cfg.runner_dir, "$RUNNER");
        add_root(&mut r, &self.cfg.scratch, "$SCRATCH");
        for (var, tok) in [
            ("LOCALAPPDATA", "%LOCALAPPDATA%"),
            ("APPDATA", "%APPDATA%"),
            ("TEMP", "%TEMP%"),
            ("USERPROFILE", "$HOME"),
        ] {
            if let Some(v) = std::env::var_os(var) {
                add_root(&mut r, Path::new(&v), tok);
            }
        }
        r
    }
}

impl SkillsRunnerPort for SkillsGateway {
    fn check_runner(&self) -> Result<RunnerIdentity, SkillsFailure> {
        runner::identity(&self.cfg.runner_dir, self.cfg.node.as_deref())
    }

    fn redact(&self, text: &str) -> String {
        self.redact_with(None, text)
    }

    fn begin(&self, label: &str, telemetry: Telemetry) -> Result<StageId, SkillsFailure> {
        let id = StageId(self.next.fetch_add(1, Ordering::SeqCst));
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let safe: String = label
            .chars()
            .filter(char::is_ascii_alphanumeric)
            .take(16)
            .collect();
        let root = self
            .cfg
            .scratch
            .join(format!("ams-skills-{safe}-{stamp:x}-{}", id.0));
        for d in ["home", "appdata", "localappdata", "tmp", "work", "src"] {
            std::fs::create_dir_all(verbatim(&root.join(d)))
                .map_err(|_| SkillsFailure::StagingFailed)?;
        }
        let root = dunce::canonicalize(&root).unwrap_or(root);
        let home = root.join("home");
        let redactor = redactor_for(&root, &home, &self.cfg.runner_dir, &self.cfg.scratch);
        let outside = self
            .cfg
            .watch
            .iter()
            .map(|p| (p.clone(), fingerprint(p)))
            .collect();
        lock(&self.stages).insert(
            id,
            StageState {
                root,
                telemetry,
                outside,
                redactor,
            },
        );
        Ok(id)
    }

    fn run(&self, stage: StageId, cmd: &SkillCommand, cancel: &CancelToken) -> RunOutput {
        let spawn_failed = || RunOutput {
            end: RunEnd::SpawnFailed,
            out: String::new(),
            err: String::new(),
        };
        let Ok((root, telemetry)) = self.root_of(stage) else {
            return spawn_failed();
        };
        let (Ok(args), Ok(node)) = (cmd.args(), self.node()) else {
            return spawn_failed();
        };
        let home = root.join("home");
        let env = ChildEnv {
            node: &node,
            home: &home,
            appdata: &root.join("appdata"),
            localappdata: &root.join("localappdata"),
            tmp: &root.join("tmp"),
            telemetry_off: telemetry == Telemetry::Off,
            caps: &self.cfg.caps,
            extra: &self.cfg.extra_env,
        }
        .build();
        let cli = runner::cli_path(&self.cfg.runner_dir);
        let spec = runner::run_spec(
            &node,
            &cli,
            &args,
            env,
            &root.join("work"),
            self.cfg.timeout,
        );
        let Ok(o) = proc::run(&spec, cancel) else {
            return spawn_failed();
        };
        let end = match o.stop {
            Stop::Exited => RunEnd::Exit(o.code.unwrap_or(-1)),
            Stop::Timeout => RunEnd::Timeout,
            Stop::Cancelled => RunEnd::Cancelled,
            Stop::OutputLimit => RunEnd::OutputLimit,
        };
        RunOutput {
            end,
            out: self.redact_with(Some(stage), &String::from_utf8_lossy(&o.stdout)),
            err: self.redact_with(Some(stage), &String::from_utf8_lossy(&o.stderr)),
        }
    }

    fn inspect(
        &self,
        stage: StageId,
        agents: &[RunnerAgent],
        lock_required: bool,
    ) -> Result<StagedProfile, SkillsFailure> {
        let (root, _) = self.root_of(stage)?;
        let home = root.join("home");
        let top_level: Vec<String> = std::fs::read_dir(verbatim(&home))
            .map_err(|_| SkillsFailure::StagingFailed)?
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        let mut requested: Vec<String> = Vec::new();
        for a in agents {
            let r = a.root().to_owned();
            if !requested.contains(&r) {
                requested.push(r);
            }
        }
        let mut requested_roots = Vec::new();
        for rel in &requested {
            let tree = read_package(&home.join(rel.replace('/', "\\")), &self.cfg.caps)
                .map_err(|_| SkillsFailure::StagingFailed)?;
            requested_roots.push((rel.clone(), tree));
        }
        let mut others = Vec::new();
        for a in ALL_ROOTS {
            let rel = a.root().to_owned();
            if requested.contains(&rel) || others.contains(&rel) {
                continue;
            }
            let p = home.join(rel.replace('/', "\\"));
            if std::fs::read_dir(verbatim(&p))
                .map(|mut r| r.next().is_some())
                .unwrap_or(false)
            {
                others.push(rel);
            }
        }
        let lock =
            std::fs::read_to_string(verbatim(&home.join(".agents").join(".skill-lock.json"))).ok();
        let outside_changed: Vec<String> = lock_stages(&self.stages, stage, |s| {
            s.outside
                .iter()
                .enumerate()
                .filter(|(_, (p, before))| fingerprint(p) != *before)
                .map(|(i, _)| format!("watched folder {}", i + 1))
                .collect()
        });
        Ok(StagedProfile {
            top_level,
            allowed_top: allowed_top(agents),
            requested_roots,
            other_roots_with_content: others,
            lock,
            lock_required,
            outside_changed,
        })
    }

    fn read_source(&self, source: &str) -> Result<Option<PackageTree>, SkillsFailure> {
        // the verbatim form does not accept a forward slash, so the separators are made Windows ones first
        let normal = PathBuf::from(source.trim().replace('/', "\\"));
        let p = normal.as_path();
        if !p.is_absolute() || !verbatim(p).is_dir() {
            return Ok(None);
        }
        read_package(p, &self.cfg.caps)
            .map(Some)
            .map_err(|_| SkillsFailure::StagingFailed)
    }

    fn work_tree(&self, stage: StageId) -> Result<PackageTree, SkillsFailure> {
        let (root, _) = self.root_of(stage)?;
        read_package(&root.join("work"), &self.cfg.caps).map_err(|_| SkillsFailure::StagingFailed)
    }

    fn end(&self, stage: StageId) {
        let st = lock(&self.stages).remove(&stage);
        if let Some(s) = st {
            // a git pack file is read-only and a killed process may still hold a handle for a moment
            for _ in 0..20 {
                remove_tree(&s.root);
                if !verbatim(&s.root).exists() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
        }
    }
}

fn lock_stages<T: Default>(
    m: &Mutex<BTreeMap<StageId, StageState>>,
    id: StageId,
    f: impl FnOnce(&StageState) -> T,
) -> T {
    lock(m).get(&id).map(f).unwrap_or_default()
}
