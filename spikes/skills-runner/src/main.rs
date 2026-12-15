//! SPK-8 probe: Rust-side invocation of the skills runner.
#![allow(clippy::print_stdout)]

use std::collections::BTreeMap;
use std::io::Read;
use std::os::windows::io::AsRawHandle;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
    SetInformationJobObject, TerminateJobObject,
};

const PIN: &str = "1.11.0";
const OUT_LIMIT: usize = 256 * 1024;

#[derive(Debug)]
struct Run {
    exit: Option<i32>, // None = timeout
    ms: u128,
    out: String,
    err: String,
    out_truncated: bool,
}

struct Staging {
    root: PathBuf,
}

impl Staging {
    fn new() -> std::io::Result<Self> {
        let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
        let root = std::env::temp_dir().join(format!("ams-spk8-rs-{stamp}"));
        for d in ["home", "appdata", "localappdata", "tmp", "work", "cache", "runner", "src"] {
            std::fs::create_dir_all(root.join(d))?;
        }
        Ok(Self { root })
    }
    fn p(&self, s: &str) -> PathBuf {
        self.root.join(s)
    }
    /// Allowlisted environment: nothing is inherited (the host sets HERMES_HOME and other agent homes).
    fn env(&self) -> BTreeMap<String, String> {
        let sysroot = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
        let node_dir = node_exe().parent().map(|p| p.display().to_string()).unwrap_or_default();
        let git_dir = git_dir();
        let mut e = BTreeMap::new();
        e.insert("SystemRoot".into(), sysroot.clone());
        e.insert("PATH".into(), format!("{node_dir};{git_dir};{sysroot}\\System32"));
        e.insert("PATHEXT".into(), ".COM;.EXE;.BAT;.CMD".into());
        for k in ["USERPROFILE", "HOME"] {
            e.insert(k.into(), self.p("home").display().to_string());
        }
        e.insert("APPDATA".into(), self.p("appdata").display().to_string());
        e.insert("LOCALAPPDATA".into(), self.p("localappdata").display().to_string());
        for k in ["TEMP", "TMP"] {
            e.insert(k.into(), self.p("tmp").display().to_string());
        }
        e.insert("npm_config_cache".into(), self.p("cache").display().to_string());
        e.insert("DISABLE_TELEMETRY".into(), "1".into());
        e.insert("NO_COLOR".into(), "1".into());
        e.insert("GIT_TERMINAL_PROMPT".into(), "0".into());
        e
    }
}

fn node_exe() -> PathBuf {
    // PATH search with PATHEXT-free exact name: node.exe only (never a .cmd shim).
    std::env::var_os("PATH")
        .and_then(|p| std::env::split_paths(&p).map(|d| d.join("node.exe")).find(|c| c.is_file()))
        .unwrap_or_else(|| PathBuf::from("node.exe"))
}

fn git_dir() -> String {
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
                        truncated = true; // keep draining so the child never blocks
                    }
                }
            }
        }
        let _ = tx.send((buf, truncated));
    });
    rx
}

/// Run `node` with an argument array in a cleared environment; kill the job object on timeout.
fn run(st: &Staging, args: &[&str], timeout: Duration, cwd: &Path) -> Run {
    let t = Instant::now();
    let mut cmd = Command::new(node_exe());
    cmd.args(args).current_dir(cwd).env_clear().envs(st.env());
    cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => return Run { exit: Some(-1), ms: 0, out: String::new(), err: format!("spawn failed: {e}"), out_truncated: false },
    };
    // Job object: the whole tree dies with the job (git children, grandchildren).
    let job = unsafe {
        let job = CreateJobObjectW(None, None).expect("job");
        let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        SetInformationJobObject(
            job,
            JobObjectExtendedLimitInformation,
            &info as *const _ as *const _,
            std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
        )
        .expect("set job info");
        AssignProcessToJobObject(job, HANDLE(child.as_raw_handle())).expect("assign");
        job
    };
    let so = read_limited(child.stdout.take().unwrap(), OUT_LIMIT);
    let se = read_limited(child.stderr.take().unwrap(), OUT_LIMIT);
    let exit = loop {
        match child.try_wait() {
            Ok(Some(s)) => break s.code(),
            Ok(None) if t.elapsed() > timeout => {
                unsafe {
                    let _ = TerminateJobObject(job, 1);
                }
                let _ = child.wait();
                break None;
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(10)),
            Err(_) => break Some(-1),
        }
    };
    unsafe {
        let _ = CloseHandle(job);
    }
    let (o, ot) = so.recv_timeout(Duration::from_secs(5)).unwrap_or_default();
    let (e, _) = se.recv_timeout(Duration::from_secs(5)).unwrap_or_default();
    Run {
        exit,
        ms: t.elapsed().as_millis(),
        out: String::from_utf8_lossy(&o).into_owned(),
        err: String::from_utf8_lossy(&e).into_owned(),
        out_truncated: ot,
    }
}

fn list_rel(root: &Path) -> Vec<String> {
    fn walk(base: &Path, dir: &Path, out: &mut Vec<String>) {
        if let Ok(rd) = std::fs::read_dir(dir) {
            for e in rd.flatten() {
                let p = e.path();
                let rel = p.strip_prefix(base).unwrap_or(&p).display().to_string();
                let is_link = e.file_type().map(|t| t.is_symlink()).unwrap_or(false)
                    || std::fs::symlink_metadata(&p)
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

fn code_of(s: &str) -> Option<String> {
    let i = s.find("[SKILLS_")?;
    let j = s[i..].find(']')?;
    Some(s[i + 1..i + j].to_string())
}

fn line(id: &str, ok: bool, detail: String) {
    println!("{} {id}: {detail}", if ok { "PASS" } else { "FAIL" });
}

fn real_roots_count() -> (usize, usize) {
    let home = std::env::var("USERPROFILE").unwrap_or_default();
    let n = |rel: &str| std::fs::read_dir(Path::new(&home).join(rel)).map(|r| r.count()).unwrap_or(0);
    (n(".agents/skills"), n(".kiro/skills"))
}

fn main() {
    let network = std::env::args().any(|a| a == "--network");
    let before = real_roots_count();
    let st = Staging::new().expect("staging");
    let node = node_exe();
    println!("node: {}", Command::new(&node).arg("--version").output().map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default());

    // 1. install the pin into the staging runner folder
    let npm_cli = node.parent().unwrap().join("node_modules/npm/bin/npm-cli.js");
    let runner = st.p("runner");
    let r = run(&st, &[npm_cli.to_str().unwrap(), "install", "--prefix", runner.to_str().unwrap(), &format!("skills@{PIN}"), "--ignore-scripts", "--no-audit", "--no-fund"], Duration::from_secs(120), &st.p("work"));
    line("install-pin", r.exit == Some(0), format!("exit={:?} {} ms, {}", r.exit, r.ms, r.out.trim().lines().last().unwrap_or("")));
    let cli = runner.join("node_modules/skills/bin/cli.mjs");
    let cli_s = cli.to_str().unwrap().to_string();
    let sk = |a: &[&str], to: u64| {
        let mut v = vec![cli_s.as_str()];
        v.extend_from_slice(a);
        run(&st, &v, Duration::from_secs(to), &st.p("work"))
    };

    // canary: the parent has agent-home variables; they must not reach the child
    unsafe { std::env::set_var("HERMES_HOME", "canary-not-a-real-dir"); }

    let r = sk(&["--version"], 10);
    line("version", r.exit == Some(0) && r.out.trim() == PIN, format!("exit={:?} {} ms out={}", r.exit, r.ms, r.out.trim()));
    let r = sk(&["update", "--help"], 10);
    line("update-help-no-write", r.exit == Some(0) && list_rel(&st.p("home")).is_empty(), format!("exit={:?} {} ms, home entries={}", r.exit, r.ms, list_rel(&st.p("home")).len()));
    let r = sk(&["init", "--help"], 10);
    line("init-help-no-write", r.exit == Some(0) && list_rel(&st.p("work")).is_empty(), format!("exit={:?} {} ms, work entries={}", r.exit, r.ms, list_rel(&st.p("work")).len()));
    let r = sk(&["frobnicate"], 10);
    let c = code_of(&r.out).or(code_of(&r.err));
    line("unknown-command", r.exit == Some(1) && c.as_deref() == Some("SKILLS_UNKNOWN_COMMAND"), format!("exit={:?} {} ms code={:?} channel={}", r.exit, r.ms, c, if r.out.contains("[SKILLS_") { "stdout" } else { "stderr" }));
    let r = sk(&["ls", "-g", "--json"], 30);
    line("ls-empty-env-isolated", r.exit == Some(0) && r.out.trim() == "[]", format!("exit={:?} {} ms out={}", r.exit, r.ms, r.out.trim()));

    // local source
    let demo = st.p("src/demo-skill");
    std::fs::create_dir_all(&demo).unwrap();
    std::fs::write(demo.join("SKILL.md"), "---\nname: demo-skill\ndescription: Synthetic skill for runner checks.\n---\nDo nothing.\n").unwrap();
    let src = st.p("src");
    let src_s = src.to_str().unwrap();
    let r = sk(&["add", src_s, "-g", "-y", "--json", "--copy", "--agent", "codex", "--skill", "demo-skill"], 120);
    let j: Result<serde_json::Value, _> = serde_json::from_str(r.out.trim());
    let (st_ok, keys) = match &j {
        Ok(v) => (v[0]["status"] == "installed", v[0].as_object().map(|o| o.keys().cloned().collect::<Vec<_>>().join(",")).unwrap_or_default()),
        Err(_) => (false, String::new()),
    };
    line("add-local-json", r.exit == Some(0) && st_ok, format!("exit={:?} {} ms keys=[{keys}]", r.exit, r.ms));
    let files = list_rel(&st.p("home"));
    println!("     staged files: {}", files.join(" | "));
    line("staged-file-present", files.iter().any(|f| f.ends_with("demo-skill\\SKILL.md")), format!("{} entries", files.len()));
    let r = sk(&["ls", "-g", "--json"], 30);
    let j: serde_json::Value = serde_json::from_str(r.out.trim()).unwrap_or_default();
    line("ls-tracked", r.exit == Some(0) && j[0]["status"] == "tracked", format!("exit={:?} {} ms keys=[{}]", r.exit, r.ms, j[0].as_object().map(|o| o.keys().cloned().collect::<Vec<_>>().join(",")).unwrap_or_default()));
    let r = sk(&["use", src_s, "--skill", "demo-skill"], 30);
    line("use-no-install", r.exit == Some(0) && list_rel(&st.p("home")).len() == files.len(), format!("exit={:?} {} ms out_bytes={}", r.exit, r.ms, r.out.len()));
    let r = sk(&["check"], 60);
    line("check", r.exit == Some(0), format!("exit={:?} {} ms first line={:?}", r.exit, r.ms, r.out.lines().find(|l| !l.trim().is_empty()).unwrap_or("")));
    let r = sk(&["remove", "demo-skill", "-g", "-y"], 30);
    let r2 = sk(&["ls", "-g", "--json"], 30);
    line("remove-then-empty", r.exit == Some(0) && r2.out.trim() == "[]", format!("remove exit={:?} {} ms; ls out={}", r.exit, r.ms, r2.out.trim()));
    let missing = st.p("nope");
    let r = sk(&["add", missing.to_str().unwrap(), "-g", "-y", "--json"], 30);
    let j: serde_json::Value = serde_json::from_str(r.out.trim()).unwrap_or_default();
    line("add-missing", r.exit == Some(1) && j[0]["status"] == "failed" && code_of(&r.err).as_deref() == Some("SKILLS_LOCAL_PATH_NOT_FOUND"), format!("exit={:?} json status={} stderr code={:?}", r.exit, j[0]["status"], code_of(&r.err)));
    let r = sk(&["add", src_s, "--json"], 30);
    line("add-json-needs-yes", r.exit == Some(1) && r.out.contains("--yes"), format!("exit={:?} out={}", r.exit, r.out.trim().chars().take(100).collect::<String>()));

    // process layer: timeout kills the tree; output limit
    let spawner = "const {spawn}=require('child_process');const c=spawn(process.execPath,['-e','setInterval(()=>{},1000)'],{stdio:'ignore'});console.log('CHILD='+c.pid);setInterval(()=>{},1000)";
    let r = run(&st, &["-e", spawner], Duration::from_secs(2), &st.p("work"));
    std::thread::sleep(Duration::from_millis(500));
    let pid: String = r.out.trim().trim_start_matches("CHILD=").to_string();
    let alive = Command::new("tasklist").args(["/FI", &format!("PID eq {pid}"), "/NH"]).output().map(|o| String::from_utf8_lossy(&o.stdout).contains("node.exe")).unwrap_or(true);
    line("timeout-kills-tree", r.exit.is_none() && !alive, format!("exit={:?} elapsed={} ms grandchild alive={alive}", r.exit, r.ms));
    let r = run(&st, &["-e", "process.stdout.write('x'.repeat(5*1024*1024))"], Duration::from_secs(20), &st.p("work"));
    line("output-limit", r.exit == Some(0) && r.out_truncated && r.out.len() == OUT_LIMIT, format!("exit={:?} kept={} bytes truncated={}", r.exit, r.out.len(), r.out_truncated));

    if network {
        let r = sk(&["add", "vercel-labs/agent-skills", "--skill", "web-design-guidelines", "-g", "-y", "--json", "--copy", "--agent", "codex", "kiro-cli", "kilo", "github-copilot"], 180);
        let j: serde_json::Value = serde_json::from_str(r.out.trim()).unwrap_or_default();
        line("add-network-json", r.exit == Some(0) && j[0]["status"] == "installed", format!("exit={:?} {} ms mode={} agents={}", r.exit, r.ms, j[0]["mode"], j[0]["agents"]));
        println!("     staged: {}", list_rel(&st.p("home")).iter().filter(|f| f.contains("SKILL.md") || f.contains("lock")).cloned().collect::<Vec<_>>().join(" | "));
        let r = sk(&["remove", "--all", "-g", "-y"], 60);
        line("remove-all", r.exit == Some(0), format!("exit={:?} {} ms", r.exit, r.ms));
    }

    let after = real_roots_count();
    line("real-profile-untouched", before == after, format!("shared agents root entries {} -> {}, Kiro skills root entries {} -> {}", before.0, after.0, before.1, after.1));
    if st.root.starts_with(std::env::temp_dir()) && st.root.file_name().map(|n| n.to_string_lossy().starts_with("ams-spk8-rs-")).unwrap_or(false) {
        let _ = std::fs::remove_dir_all(&st.root);
        println!("staging removed: {}", !st.root.exists());
    }
}