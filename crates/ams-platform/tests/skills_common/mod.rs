//! Shared helpers of the skills gateway tests: the pinned runner installed once into a sandbox (offline, from
//! the local package cache), fake sources on the loopback address that each test starts and stops (a local git
//! server, an archive and well-known server, a search endpoint), package builders and a fixture gateway.
//! Nothing here touches the real profile, a real skill root or the network.
#![allow(dead_code, clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant};

use ams_platform::sandbox::Sandbox;
use ams_platform::skills::runner;
use ams_platform::skills::{GatewayConfig, SkillsGateway};

/// The runner folder installed once per test process and removed when the last test using it ends.
pub struct SharedRunner {
    pub sb: Sandbox,
    pub dir: PathBuf,
}

static SHARED: Mutex<Weak<SharedRunner>> = Mutex::new(Weak::new());

pub fn shared_runner() -> Arc<SharedRunner> {
    let mut g = SHARED
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some(s) = g.upgrade() {
        return s;
    }
    let sb = Sandbox::new("skills-runner");
    let dir = sb.p("runner");
    runner::install(&dir, None, true)
        .expect("the pinned runner installs offline from the local package cache");
    let s = Arc::new(SharedRunner { sb, dir });
    *g = Arc::downgrade(&s);
    s
}

/// A child process that is killed when the guard drops.
pub struct Guard(pub Child);

impl Drop for Guard {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn wait_for_port(file: &Path) -> u16 {
    let t = Instant::now();
    while t.elapsed() < Duration::from_secs(30) {
        if let Ok(s) = std::fs::read_to_string(file)
            && let Ok(p) = s.trim().parse::<u16>()
        {
            return p;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    panic!("a fake server did not start");
}

fn tool(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("tools")
        .join(name)
}

fn node() -> PathBuf {
    runner::find_node().expect("node on PATH")
}

/// The system git folder, for a CGI backend.
pub fn start_node_tool(script: &str, args: &[&str], dir: &Path) -> (Guard, u16) {
    let port_file = dir.join(format!("{script}.port"));
    let log = dir.join(format!("{script}.log"));
    let mut a: Vec<String> = vec![tool(script).display().to_string()];
    a.extend(args.iter().map(|s| (*s).to_owned()));
    a.push(port_file.display().to_string());
    a.push(log.display().to_string());
    let child = Command::new(node())
        .args(&a)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("start the fake server");
    let g = Guard(child);
    let port = wait_for_port(&port_file);
    (g, port)
}

/// A local git server over HTTP on 127.0.0.1 serving the bare repositories below `repos`.
pub fn start_git_server(repos: &Path, dir: &Path) -> (Guard, u16) {
    let r = repos.display().to_string();
    // gitsrv.mjs takes <repo-root> <addr-file> <log-file>
    let port_file = dir.join("gitsrv.port");
    let log = dir.join("gitsrv.log");
    let child = Command::new(node())
        .args([
            tool("gitsrv.mjs").display().to_string(),
            r,
            port_file.display().to_string(),
            log.display().to_string(),
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("start the git server");
    let g = Guard(child);
    let port = wait_for_port(&port_file);
    (g, port)
}

/// The archive and well-known server of the SPK-8 scenarios.
pub fn start_archive_server(dir: &Path) -> (Guard, u16) {
    let port_file = dir.join("archsrv.port");
    let log = dir.join("archsrv.log");
    let child = Command::new(node())
        .args([
            tool("archsrv.mjs").display().to_string(),
            port_file.display().to_string(),
            log.display().to_string(),
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("start the archive server");
    let g = Guard(child);
    let port = wait_for_port(&port_file);
    (g, port)
}

/// One request handler of the small Rust HTTP server: path with query to (status, content type, body, delay).
pub type Handler = Arc<dyn Fn(&str) -> (u16, String, Vec<u8>, Duration) + Send + Sync>;

/// A tiny HTTP server on 127.0.0.1 that a test starts and stops (the search endpoint, a slow source).
pub struct FakeHttp {
    pub port: u16,
    stop: Arc<AtomicBool>,
    pub requests: Arc<AtomicUsize>,
    th: Option<std::thread::JoinHandle<()>>,
}

impl FakeHttp {
    pub fn start(h: Handler) -> Self {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        l.set_nonblocking(true).unwrap();
        let port = l.local_addr().unwrap().port();
        let stop = Arc::new(AtomicBool::new(false));
        let requests = Arc::new(AtomicUsize::new(0));
        let (s2, r2) = (stop.clone(), requests.clone());
        let th = std::thread::spawn(move || {
            while !s2.load(Ordering::SeqCst) {
                match l.accept() {
                    Ok((c, _)) => {
                        let (h, s3, r3) = (h.clone(), s2.clone(), r2.clone());
                        std::thread::spawn(move || serve(c, &h, &s3, &r3));
                    }
                    Err(_) => std::thread::sleep(Duration::from_millis(10)),
                }
            }
        });
        Self {
            port,
            stop,
            requests,
            th: Some(th),
        }
    }
    pub fn url(&self) -> String {
        format!("http://127.0.0.1:{}", self.port)
    }
}

impl Drop for FakeHttp {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(t) = self.th.take() {
            let _ = t.join();
        }
    }
}

fn serve(mut c: TcpStream, h: &Handler, stop: &AtomicBool, count: &AtomicUsize) {
    // a socket accepted from a non-blocking listener can be non-blocking too on Windows: a request that
    // is not in yet would be read as an error and the connection dropped
    let _ = c.set_nonblocking(false);
    let _ = c.set_read_timeout(Some(Duration::from_secs(5)));
    let mut buf = Vec::new();
    let mut chunk = [0u8; 2048];
    while !buf.windows(4).any(|w| w == b"\r\n\r\n") {
        match c.read(&mut chunk) {
            Ok(0) | Err(_) => return,
            Ok(n) => buf.extend_from_slice(&chunk[..n]),
        }
    }
    count.fetch_add(1, Ordering::SeqCst);
    let line = String::from_utf8_lossy(&buf);
    let path = line.split_whitespace().nth(1).unwrap_or("/").to_owned();
    let (code, ctype, body, delay) = h(&path);
    let t = Instant::now();
    while t.elapsed() < delay && !stop.load(Ordering::SeqCst) {
        std::thread::sleep(Duration::from_millis(20));
    }
    let head = format!(
        "HTTP/1.1 {code} X\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let _ = c.write_all(head.as_bytes());
    let _ = c.write_all(&body);
}

pub fn write(p: &Path, text: &str) {
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, text).unwrap();
}

pub fn skill(dir: &Path, name: &str, extra_fm: &str, body: &str) {
    write(
        &dir.join("SKILL.md"),
        &format!(
            "---\nname: {name}\ndescription: Synthetic skill for gateway checks.\n{extra_fm}---\n{body}\n"
        ),
    );
}

/// A benign package: one skill, a reference file and a notes file.
pub fn benign(dir: &Path, name: &str) {
    skill(dir, name, "", "Use this skill to summarize meeting notes.");
    write(
        &dir.join("references/style.md"),
        "# Style\nShort sentences.\n",
    );
    write(&dir.join("notes.txt"), "plain notes\n");
}

/// A git command with a clean environment: no user or system configuration is read.
pub fn git(cwd: &Path, home: &Path, args: &[&str]) {
    let st = Command::new("git")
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
        st.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&st.stderr)
    );
}

/// Makes a bare repository `<repos>/<name>.git` from the files of `work`.
pub fn make_bare_repo(work: &Path, repos: &Path, name: &str) {
    let home = repos.join("githome");
    std::fs::create_dir_all(&home).unwrap();
    git(work, &home, &["init", "-q"]);
    git(work, &home, &["add", "-A"]);
    git(work, &home, &["commit", "-q", "-m", "init"]);
    std::fs::create_dir_all(repos).unwrap();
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

pub fn gateway(runner_dir: &Path, scratch: &Path, extra: &[(&str, &str)]) -> SkillsGateway {
    let mut cfg = GatewayConfig::new(runner_dir.to_path_buf(), scratch.to_path_buf());
    cfg.extra_env = extra
        .iter()
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect::<BTreeMap<_, _>>();
    SkillsGateway::new(cfg)
}

/// `node <cli> <args>` in a staged profile of a gateway, with the child environment of the gateway and no
/// command allowlist: the contract tests need commands the product never sends.
pub fn raw_run(
    gw: &SkillsGateway,
    stage: ams_core::skills::port::StageId,
    args: &[&str],
    timeout_s: u64,
) -> ams_core::process::Outcome {
    use ams_platform::skills::runner::{ChildEnv, cli_path, run_spec};
    let root = gw.staged_root(stage).unwrap();
    let node = node();
    let env = ChildEnv {
        node: &node,
        home: &root.join("home"),
        appdata: &root.join("appdata"),
        localappdata: &root.join("localappdata"),
        tmp: &root.join("tmp"),
        telemetry_off: true,
        caps: &gw.config().caps,
        extra: &gw.config().extra_env,
    }
    .build();
    let a: Vec<String> = args.iter().map(|s| (*s).to_owned()).collect();
    let spec = run_spec(
        &node,
        &cli_path(&gw.config().runner_dir),
        &a,
        env,
        &root.join("work"),
        Duration::from_secs(timeout_s),
    );
    ams_platform::proc::run(&spec, &ams_core::process::CancelToken::default()).unwrap()
}

pub fn text(o: &[u8]) -> String {
    String::from_utf8_lossy(o).into_owned()
}
