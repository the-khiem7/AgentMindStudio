//! Staged, allowlisted, job-object-supervised invocation of the pinned `skills` CLI.

use std::collections::BTreeMap;
use std::io::Read;
use std::os::windows::io::AsRawHandle;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
    JobObjectExtendedLimitInformation, SetInformationJobObject, TerminateJobObject,
};

use crate::redact::Redactor;

pub const PIN: &str = "1.11.0";
pub const OUT_LIMIT: usize = 256 * 1024;
/// A user-path segment that must never survive redaction.
pub const SENTINEL_USER: &str = "SENTINEL_USER_7f3a";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Exit(i32),
    Timeout,
    Cancelled,
    SpawnFailed,
}

/// Raw result of one child run. Never show or log this directly; use `Gateway::run`.
#[derive(Debug)]
pub struct RawRun {
    pub outcome: Outcome,
    pub ms: u128,
    pub out: String,
    pub err: String,
    pub out_truncated: bool,
}

/// What reaches AMS: every string already redacted.
#[derive(Debug, Clone)]
pub struct Run {
    pub outcome: Outcome,
    pub ms: u128,
    pub out: String,
    pub err: String,
    pub out_truncated: bool,
    pub redactions: usize,
}

impl Run {
    pub fn exit(&self) -> Option<i32> {
        if let Outcome::Exit(c) = self.outcome { Some(c) } else { None }
    }
}

/// A per-operation staging profile under the system temp folder.
pub struct Staging {
    pub root: PathBuf,
    pub runner: PathBuf,
    /// Extra environment variables for the child (for example GIT_CONFIG_NOSYSTEM); empty by default.
    pub extra_env: BTreeMap<String, String>,
}

impl Staging {
    /// `runner` is a folder that already holds `node_modules/skills` (pinned install, reused across stagings).
    pub fn new(label: &str, runner: &Path) -> std::io::Result<Self> {
        let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
        let root = std::env::temp_dir().join(format!("ams-gt08-{label}-{stamp}"));
        let s = Self { root, runner: runner.to_path_buf(), extra_env: BTreeMap::new() };
        for d in [s.home(), s.p("appdata"), s.p("localappdata"), s.p("tmp"), s.p("work"), s.p("src")] {
            std::fs::create_dir_all(d)?;
        }
        Ok(s)
    }
    pub fn p(&self, s: &str) -> PathBuf {
        self.root.join(s)
    }
    /// The staged home carries a sentinel user segment, as a real `C:\Users\<name>` would.
    pub fn home(&self) -> PathBuf {
        self.root.join("Users").join(SENTINEL_USER)
    }
    pub fn cli(&self) -> PathBuf {
        self.runner.join("node_modules/skills/bin/cli.mjs")
    }
    pub fn env(&self) -> BTreeMap<String, String> {
        let sysroot = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
        let node_dir = node_exe().parent().map(|p| p.display().to_string()).unwrap_or_default();
        let mut e = BTreeMap::new();
        e.insert("SystemRoot".into(), sysroot.clone());
        e.insert("PATH".into(), format!("{node_dir};{};{sysroot}\\System32", git_dir()));
        e.insert("PATHEXT".into(), ".COM;.EXE;.BAT;.CMD".into());
        for k in ["USERPROFILE", "HOME"] {
            e.insert(k.into(), self.home().display().to_string());
        }
        e.insert("APPDATA".into(), self.p("appdata").display().to_string());
        e.insert("LOCALAPPDATA".into(), self.p("localappdata").display().to_string());
        for k in ["TEMP", "TMP"] {
            e.insert(k.into(), self.p("tmp").display().to_string());
        }
        e.insert("DISABLE_TELEMETRY".into(), "1".into());
        e.insert("NO_COLOR".into(), "1".into());
        e.insert("GIT_TERMINAL_PROMPT".into(), "0".into());
        for (k, v) in &self.extra_env {
            e.insert(k.clone(), v.clone());
        }
        e
    }
    pub fn redactor(&self) -> Redactor {
        let mut r = Redactor::new();
        r.add(&self.p("tmp"), "%TEMP%");
        r.add(&self.home(), "$HOME");
        r.add(&self.p("appdata"), "%APPDATA%");
        r.add(&self.p("localappdata"), "%LOCALAPPDATA%");
        r.add(&self.runner, "$RUNNER");
        r.add(&self.p("work"), "$WORK");
        r.add(&self.p("src"), "$SRC");
        r.add(&self.root, "$STAGING");
        r.add_real_user_roots();
        r
    }
    /// Remove the staging folder; refuses anything that is not a child of the temp folder named `ams-gt08-*`.
    pub fn remove(&self) -> bool {
        let ok = self.root.starts_with(std::env::temp_dir())
            && self.root.file_name().map(|n| n.to_string_lossy().starts_with("ams-gt08-")).unwrap_or(false);
        ok && remove_tree(&self.root)
    }
}

/// Delete a tree, clearing read-only bits (git pack files) and retrying briefly after a kill.
pub fn remove_tree(p: &Path) -> bool {
    fn clear_ro(p: &Path) {
        if let Ok(rd) = std::fs::read_dir(p) {
            for e in rd.flatten() {
                let q = e.path();
                if let Ok(m) = std::fs::symlink_metadata(&q) {
                    if m.is_dir() && !m.file_type().is_symlink() {
                        clear_ro(&q);
                    }
                    let mut perm = m.permissions();
                    if perm.readonly() {
                        #[allow(clippy::permissions_set_readonly_false)]
                        perm.set_readonly(false);
                        let _ = std::fs::set_permissions(&q, perm);
                    }
                }
            }
        }
    }
    for _ in 0..20 {
        clear_ro(p);
        if std::fs::remove_dir_all(p).is_ok() || !p.exists() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    !p.exists()
}

pub fn node_exe() -> PathBuf {
    std::env::var_os("PATH")
        .and_then(|p| std::env::split_paths(&p).map(|d| d.join("node.exe")).find(|c| c.is_file()))
        .unwrap_or_else(|| PathBuf::from("node.exe"))
}

pub fn git_dir() -> String {
    std::env::var_os("PATH")
        .and_then(|p| std::env::split_paths(&p).find(|d| d.join("git.exe").is_file()))
        .map(|d| d.display().to_string())
        .unwrap_or_default()
}

fn read_limited<R: Read + Send + 'static>(mut r: R, limit: usize) -> mpsc::Receiver<(Vec<u8>, bool)> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut buf = Vec::new();
        let mut chunk = [0u8; 8192];
        let mut truncated = false;
        loop {
            match r.read(&mut chunk) {
                Ok(0) | Err(_) => break,
                Ok(n) => {
                    if buf.len() < limit {
                        let take = n.min(limit - buf.len());
                        buf.extend_from_slice(&chunk[..take]);
                        truncated |= take < n;
                    } else {
                        truncated = true;
                    }
                }
            }
        }
        let _ = tx.send((buf, truncated));
    });
    rx
}

/// Run `node` with an argument array, cleared allowlisted environment, job object, cancel flag and timeout.
pub fn run_raw(st: &Staging, args: &[&str], timeout: Duration, cwd: &Path, cancel: Option<&AtomicBool>) -> RawRun {
    let t = Instant::now();
    let mut cmd = Command::new(node_exe());
    cmd.args(args).current_dir(cwd).env_clear().envs(st.env());
    cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => {
            return RawRun { outcome: Outcome::SpawnFailed, ms: 0, out: String::new(), err: format!("spawn failed: {e}"), out_truncated: false };
        }
    };
    let job = unsafe {
        let job = CreateJobObjectW(None, None).expect("job");
        let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        SetInformationJobObject(job, JobObjectExtendedLimitInformation, &info as *const _ as *const _, std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32)
            .expect("set job info");
        AssignProcessToJobObject(job, HANDLE(child.as_raw_handle())).expect("assign");
        job
    };
    let so = read_limited(child.stdout.take().unwrap(), OUT_LIMIT);
    let se = read_limited(child.stderr.take().unwrap(), OUT_LIMIT);
    let outcome = loop {
        match child.try_wait() {
            Ok(Some(s)) => break Outcome::Exit(s.code().unwrap_or(-1)),
            Ok(None) if cancel.map(|c| c.load(Ordering::SeqCst)).unwrap_or(false) => {
                unsafe {
                    let _ = TerminateJobObject(job, 1);
                }
                let _ = child.wait();
                break Outcome::Cancelled;
            }
            Ok(None) if t.elapsed() > timeout => {
                unsafe {
                    let _ = TerminateJobObject(job, 1);
                }
                let _ = child.wait();
                break Outcome::Timeout;
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(5)),
            Err(_) => break Outcome::Exit(-1),
        }
    };
    unsafe {
        let _ = CloseHandle(job);
    }
    let (o, ot) = so.recv_timeout(Duration::from_secs(5)).unwrap_or_default();
    let (e, _) = se.recv_timeout(Duration::from_secs(5)).unwrap_or_default();
    RawRun { outcome, ms: t.elapsed().as_millis(), out: String::from_utf8_lossy(&o).into_owned(), err: String::from_utf8_lossy(&e).into_owned(), out_truncated: ot }
}

/// The gateway: runs the pinned CLI and hands out redacted text only.
pub struct Gateway<'a> {
    pub st: &'a Staging,
    pub red: Redactor,
}

impl<'a> Gateway<'a> {
    pub fn new(st: &'a Staging) -> Self {
        Self { st, red: st.redactor() }
    }
    pub fn redact_raw(&self, r: RawRun) -> Run {
        let (out, a) = self.red.apply(&r.out);
        let (err, b) = self.red.apply(&r.err);
        Run { outcome: r.outcome, ms: r.ms, out, err, out_truncated: r.out_truncated, redactions: a + b }
    }
    pub fn skills(&self, args: &[&str], timeout_s: u64) -> Run {
        self.skills_cancel(args, timeout_s, None, &self.st.p("work"))
    }
    pub fn skills_in(&self, args: &[&str], timeout_s: u64, cwd: &Path) -> Run {
        self.skills_cancel(args, timeout_s, None, cwd)
    }
    pub fn skills_cancel(&self, args: &[&str], timeout_s: u64, cancel: Option<&AtomicBool>, cwd: &Path) -> Run {
        let cli = self.st.cli();
        let mut v = vec![cli.to_str().unwrap()];
        v.extend_from_slice(args);
        self.redact_raw(run_raw(self.st, &v, Duration::from_secs(timeout_s), cwd, cancel))
    }
}

/// Entries below a root, relative, sorted; links are marked.
pub fn list_rel(root: &Path) -> Vec<String> {
    fn walk(base: &Path, dir: &Path, out: &mut Vec<String>) {
        if let Ok(rd) = std::fs::read_dir(dir) {
            for e in rd.flatten() {
                let p = e.path();
                let rel = p.strip_prefix(base).unwrap_or(&p).display().to_string();
                let is_link = std::fs::symlink_metadata(&p)
                    .map(|m| {
                        use std::os::windows::fs::MetadataExt;
                        m.file_attributes() & 0x400 != 0
                    })
                    .unwrap_or(false);
                out.push(if is_link { format!("{rel} [link]") } else { rel });
                if p.is_dir() && !is_link {
                    walk(base, &p, out);
                }
            }
        }
    }
    let mut v = Vec::new();
    walk(root, root, &mut v);
    v.sort();
    v
}

/// Total bytes of regular files below a root.
pub fn dir_bytes(root: &Path) -> u64 {
    let mut total = 0;
    if let Ok(rd) = std::fs::read_dir(root) {
        for e in rd.flatten() {
            if let Ok(m) = e.metadata() {
                if m.is_dir() { total += dir_bytes(&e.path()) } else { total += m.len() }
            }
        }
    }
    total
}

/// First `[SKILLS_*]` code in a text.
pub fn code_of(s: &str) -> Option<String> {
    let i = s.find("[SKILLS_")?;
    let j = s[i..].find(']')?;
    Some(s[i + 1..i + j].to_string())
}

/// Number of live processes with the given image name.
pub fn count_procs(image: &str) -> usize {
    Command::new("tasklist")
        .args(["/FI", &format!("IMAGENAME eq {image}"), "/NH"])
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).lines().filter(|l| l.to_ascii_lowercase().starts_with(&image.to_ascii_lowercase())).count())
        .unwrap_or(0)
}
