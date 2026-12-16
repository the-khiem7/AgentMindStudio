//! Platform ports with a fake and a real implementation (SPK-3 P13, AMS-Q9) and the runtime
//! `ModeGate` (P14, AMS-Q41). Proof code, not product code.
//!
//! The ports are the contract that services depend on. Each implementation (the in-memory fakes
//! and the Windows-backed real ones) runs the same test bodies from `port_bodies`.

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, AtomicU8, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use cap_std::ambient_authority;
use cap_std::fs::Dir;
use sha2::{Digest, Sha256};

use crate::caps::WriteAuthority;
use crate::fsx::verbatim;
use crate::proc::{CancelToken, Outcome, RunSpec, Stop};
use crate::replace::{move_file_ex_noclobber, replace_file_w};

/// Stable error codes of the ports (no paths, no message text that could hold a secret).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PortError {
    /// The relative path leaves the declared root (`..`, absolute, drive or UNC prefix).
    Escape,
    /// A component the platform layer refuses (stream separator, reserved prefix, empty).
    InvalidName,
    NotFound,
    /// A file operation named a directory.
    IsDirectory,
    AlreadyExists,
    TooLarge,
    /// Another holder has the exclusive lock.
    Locked,
    /// The mutation was refused because the mode is read-only.
    ReadOnly,
    Io(i32),
    /// `NetPort`: a time limit passed.
    Timeout,
    /// `NetPort`: scheme not allowed (https only unless the loopback flag is set).
    SchemeRefused,
    /// `NetPort`: redirect to another origin without the flag, or an unusable redirect.
    RedirectRefused,
    /// `NetPort`: more redirects than the limit.
    RedirectLimit,
    /// `NetPort`: the server answered with this non-success status.
    Http(u16),
    /// `NetPort`: connection, DNS, TLS or proxy failure.
    Network,
}

pub type PortResult<T> = Result<T, PortError>;

fn io_err(e: io::Error) -> PortError {
    match e.kind() {
        io::ErrorKind::NotFound => PortError::NotFound,
        io::ErrorKind::AlreadyExists => PortError::AlreadyExists,
        _ => PortError::Io(e.raw_os_error().unwrap_or(-1)),
    }
}

/// Prefix of the temporary file written next to a replace target.
pub const TEMP_PREFIX: &str = ".ams-tmp-";
/// Prefix of lock files; they are hidden from `list`.
pub const LOCK_PREFIX: &str = ".ams-lock-";

/// Lexical validation shared by both implementations: returns the normalized components.
pub fn split_rel(rel: &str) -> PortResult<Vec<String>> {
    if rel.starts_with('/') || rel.starts_with('\\') {
        return Err(PortError::Escape);
    }
    let mut out = Vec::new();
    for c in rel.split(['/', '\\']) {
        match c {
            "" | "." => continue,
            ".." => return Err(PortError::Escape),
            _ => {}
        }
        if c.contains(':') {
            // drive prefixes (`C:`), stream separators and `\\?\` forms all contain a colon or a `?`
            let b = c.as_bytes();
            return Err(if b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':' { PortError::Escape } else { PortError::InvalidName });
        }
        if c.contains(['?', '*', '<', '>', '"', '|']) {
            return Err(PortError::InvalidName);
        }
        if c.starts_with(TEMP_PREFIX) || c.starts_with(LOCK_PREFIX) {
            return Err(PortError::InvalidName);
        }
        out.push(c.to_string());
    }
    if out.is_empty() {
        return Err(PortError::InvalidName);
    }
    Ok(out)
}

// ---------------------------------------------------------------- ports

/// Held while a lock is owned; dropping releases it.
pub trait LockGuard: Send {}

/// Bounded filesystem access under one declared root.
pub trait FsPort {
    /// Reads at most `max` bytes; a larger file is refused with `TooLarge`.
    fn read(&self, rel: &str, max: usize) -> PortResult<Vec<u8>>;
    /// Creates a new file (and missing parents); refuses an existing one.
    fn write_new(&self, rel: &str, bytes: &[u8]) -> PortResult<()>;
    /// Same-directory temporary file, flush, atomic replace of the target (created if absent),
    /// temporary file removed on every outcome.
    fn replace(&self, rel: &str, bytes: &[u8]) -> PortResult<()>;
    /// Names directly below `rel` (`""` is the root), sorted; lock files are hidden.
    fn list(&self, rel: &str) -> PortResult<Vec<String>>;
    /// Exclusive advisory lock named after `rel`; a second holder gets `Locked`.
    fn lock_exclusive(&self, rel: &str) -> PortResult<Box<dyn LockGuard>>;
    /// Digest over the tree: every path, size and content hash.
    fn digest(&self) -> PortResult<String>;
}

/// Argument-array process execution with an environment allowlist, timeout and cancellation.
pub trait RunPort {
    fn run(&self, spec: &RunSpec, cancel: &CancelToken) -> PortResult<Outcome>;
    fn is_alive(&self, pid: u32) -> bool;
}

pub trait NetPort {
    fn get(&self, url: &str) -> PortResult<Vec<u8>>;
}


// Ports are shared by reference or by `Arc` in services and tests.
macro_rules! forward_ports {
    ($($t:ty),*) => {$(
        impl<P: FsPort + ?Sized> FsPort for $t {
            fn read(&self, rel: &str, max: usize) -> PortResult<Vec<u8>> { (**self).read(rel, max) }
            fn write_new(&self, rel: &str, bytes: &[u8]) -> PortResult<()> { (**self).write_new(rel, bytes) }
            fn replace(&self, rel: &str, bytes: &[u8]) -> PortResult<()> { (**self).replace(rel, bytes) }
            fn list(&self, rel: &str) -> PortResult<Vec<String>> { (**self).list(rel) }
            fn lock_exclusive(&self, rel: &str) -> PortResult<Box<dyn LockGuard>> { (**self).lock_exclusive(rel) }
            fn digest(&self) -> PortResult<String> { (**self).digest() }
        }
    )*};
}
forward_ports!(&P, Arc<P>);

macro_rules! forward_run_net {
    ($($t:ty),*) => {$(
        impl<P: RunPort + ?Sized> RunPort for $t {
            fn run(&self, spec: &RunSpec, cancel: &CancelToken) -> PortResult<Outcome> { (**self).run(spec, cancel) }
            fn is_alive(&self, pid: u32) -> bool { (**self).is_alive(pid) }
        }
        impl<P: NetPort + ?Sized> NetPort for $t {
            fn get(&self, url: &str) -> PortResult<Vec<u8>> { (**self).get(url) }
        }
    )*};
}
forward_run_net!(&P, Arc<P>);
// ---------------------------------------------------------------- real filesystem

/// Real implementation: cap-std `Dir` plus `ReplaceFileW` and `File::try_lock`.
pub struct RealFs {
    dir: Dir,
    root: PathBuf,
    seq: AtomicU32,
    /// Fault injection for the negative control: skip the lexical escape check.
    skip_escape_check: bool,
}

struct FileLock(#[allow(dead_code)] std::fs::File);
impl LockGuard for FileLock {}

impl RealFs {
    pub fn open(root: &Path) -> io::Result<Self> {
        let root = dunce::canonicalize(root)?;
        Ok(RealFs { dir: Dir::open_ambient_dir(&root, ambient_authority())?, root, seq: AtomicU32::new(0), skip_escape_check: false })
    }

    /// Negative control: the same type without its lexical check (cap-std alone still refuses).
    pub fn without_lexical_check(root: &Path) -> io::Result<Self> {
        let mut r = Self::open(root)?;
        r.skip_escape_check = true;
        Ok(r)
    }

    fn comps(&self, rel: &str) -> PortResult<Vec<String>> {
        if self.skip_escape_check {
            Ok(rel.split(['/', '\\']).filter(|c| !c.is_empty()).map(String::from).collect())
        } else {
            split_rel(rel)
        }
    }

    fn joined(c: &[String]) -> PathBuf {
        c.iter().collect()
    }

    fn walk(&self, rel: &Path, out: &mut Vec<(String, u64, [u8; 32])>) -> io::Result<()> {
        let d = if rel.as_os_str().is_empty() { self.dir.try_clone()? } else { self.dir.open_dir(rel)? };
        let mut names: Vec<_> = d.entries()?.collect::<Result<Vec<_>, _>>()?;
        names.sort_by_key(|e| e.file_name());
        for e in names {
            let p = rel.join(e.file_name());
            if e.file_type()?.is_dir() {
                self.walk(&p, out)?;
            } else {
                let mut f = e.open()?;
                let mut h = Sha256::new();
                let mut buf = vec![0u8; 64 * 1024];
                let mut n = 0u64;
                loop {
                    let k = f.read(&mut buf)?;
                    if k == 0 {
                        break;
                    }
                    h.update(&buf[..k]);
                    n += k as u64;
                }
                out.push((p.to_string_lossy().replace('\\', "/"), n, h.finalize().into()));
            }
        }
        Ok(())
    }
}

impl FsPort for RealFs {
    fn read(&self, rel: &str, max: usize) -> PortResult<Vec<u8>> {
        let p = Self::joined(&self.comps(rel)?);
        if self.dir.metadata(&p).map_err(io_err)?.is_dir() {
            return Err(PortError::IsDirectory);
        }
        let f = self.dir.open(&p).map_err(io_err)?;
        let len = f.metadata().map_err(io_err)?.len();
        if len > max as u64 {
            return Err(PortError::TooLarge);
        }
        let mut v = Vec::with_capacity(len as usize);
        f.take(max as u64 + 1).read_to_end(&mut v).map_err(io_err)?;
        Ok(v)
    }

    fn write_new(&self, rel: &str, bytes: &[u8]) -> PortResult<()> {
        let p = Self::joined(&self.comps(rel)?);
        if let Some(parent) = p.parent().filter(|x| !x.as_os_str().is_empty()) {
            self.dir.create_dir_all(parent).map_err(io_err)?;
        }
        let mut f = self.dir.open_with(&p, cap_std::fs::OpenOptions::new().write(true).create_new(true)).map_err(io_err)?;
        f.write_all(bytes).map_err(io_err)?;
        f.sync_all().map_err(io_err)
    }

    fn replace(&self, rel: &str, bytes: &[u8]) -> PortResult<()> {
        let comps = self.comps(rel)?;
        let target = Self::joined(&comps);
        let parent = target.parent().map(Path::to_path_buf).unwrap_or_default();
        let tmp_name = format!("{TEMP_PREFIX}{}-{}", std::process::id(), self.seq.fetch_add(1, Ordering::SeqCst));
        let tmp_rel = parent.join(&tmp_name);
        let result = (|| -> PortResult<()> {
            let mut f = self.dir.open_with(&tmp_rel, cap_std::fs::OpenOptions::new().write(true).create_new(true)).map_err(io_err)?;
            f.write_all(bytes).map_err(io_err)?;
            f.sync_all().map_err(io_err)?;
            drop(f);
            let tmp_abs = verbatim(&self.root.join(&tmp_rel));
            let tgt_abs = verbatim(&self.root.join(&target));
            if self.dir.symlink_metadata(&target).is_ok() {
                replace_file_w(&tgt_abs, &tmp_abs).map_err(io_err)
            } else {
                move_file_ex_noclobber(&tmp_abs, &tgt_abs).map_err(io_err)
            }
        })();
        if result.is_err() {
            let _ = self.dir.remove_file(&tmp_rel);
        }
        result
    }

    fn list(&self, rel: &str) -> PortResult<Vec<String>> {
        let comps = if rel.is_empty() { vec![] } else { self.comps(rel)? };
        let p = Self::joined(&comps);
        let d = if p.as_os_str().is_empty() { self.dir.try_clone().map_err(io_err)? } else { self.dir.open_dir(&p).map_err(io_err)? };
        let mut v: Vec<String> = d
            .entries()
            .map_err(io_err)?
            .filter_map(Result::ok)
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| !n.starts_with(LOCK_PREFIX))
            .collect();
        v.sort();
        Ok(v)
    }

    fn lock_exclusive(&self, rel: &str) -> PortResult<Box<dyn LockGuard>> {
        let comps = self.comps(rel)?;
        let name = format!("{LOCK_PREFIX}{}", comps.join("_"));
        let f = self.dir.open_with(&name, cap_std::fs::OpenOptions::new().read(true).write(true).create(true)).map_err(io_err)?;
        let f = f.into_std();
        match f.try_lock() {
            Ok(()) => Ok(Box::new(FileLock(f))),
            Err(std::fs::TryLockError::WouldBlock) => Err(PortError::Locked),
            Err(std::fs::TryLockError::Error(e)) => Err(io_err(e)),
        }
    }

    fn digest(&self) -> PortResult<String> {
        let mut rows = Vec::new();
        self.walk(Path::new(""), &mut rows).map_err(io_err)?;
        let mut h = Sha256::new();
        for (p, n, d) in rows {
            h.update(p.as_bytes());
            h.update(n.to_le_bytes());
            h.update(d);
        }
        Ok(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
    }
}

// ---------------------------------------------------------------- fake filesystem

/// In-memory fake with the same contract. Case-sensitive names (the real one is not): the
/// shared bodies never depend on case.
#[derive(Default)]
pub struct FakeFs {
    files: Mutex<BTreeMap<String, Vec<u8>>>,
    locks: Arc<Mutex<BTreeSet<String>>>,
    /// Fault injection for the negative control: accept `..`.
    skip_escape_check: bool,
}

struct FakeLock {
    name: String,
    set: Arc<Mutex<BTreeSet<String>>>,
}
impl LockGuard for FakeLock {}
impl Drop for FakeLock {
    fn drop(&mut self) {
        if let Ok(mut s) = self.set.lock() {
            s.remove(&self.name);
        }
    }
}

impl FakeFs {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn without_lexical_check() -> Self {
        FakeFs { skip_escape_check: true, ..Self::default() }
    }
    fn key(&self, rel: &str) -> PortResult<String> {
        if self.skip_escape_check {
            return Ok(rel.replace('\\', "/"));
        }
        Ok(split_rel(rel)?.join("/"))
    }
}

impl FsPort for FakeFs {
    fn read(&self, rel: &str, max: usize) -> PortResult<Vec<u8>> {
        let k = self.key(rel)?;
        let g = self.files.lock().map_err(|_| PortError::Io(-1))?;
        let prefix = format!("{k}/");
        if g.keys().any(|x| x.starts_with(&prefix)) {
            return Err(PortError::IsDirectory);
        }
        let b = g.get(&k).ok_or(PortError::NotFound)?;
        if b.len() > max {
            return Err(PortError::TooLarge);
        }
        Ok(b.clone())
    }
    fn write_new(&self, rel: &str, bytes: &[u8]) -> PortResult<()> {
        let k = self.key(rel)?;
        let mut g = self.files.lock().map_err(|_| PortError::Io(-1))?;
        if g.contains_key(&k) {
            return Err(PortError::AlreadyExists);
        }
        g.insert(k, bytes.to_vec());
        Ok(())
    }
    fn replace(&self, rel: &str, bytes: &[u8]) -> PortResult<()> {
        let k = self.key(rel)?;
        let mut g = self.files.lock().map_err(|_| PortError::Io(-1))?;
        // a directory (a key with children) cannot be replaced by a file, as on NTFS
        let prefix = format!("{k}/");
        if g.keys().any(|x| x.starts_with(&prefix)) {
            return Err(PortError::Io(5));
        }
        g.insert(k, bytes.to_vec());
        Ok(())
    }
    fn list(&self, rel: &str) -> PortResult<Vec<String>> {
        let base = if rel.is_empty() { String::new() } else { self.key(rel)? };
        let prefix = if base.is_empty() { String::new() } else { format!("{base}/") };
        let g = self.files.lock().map_err(|_| PortError::Io(-1))?;
        let names: BTreeSet<String> = g
            .keys()
            .filter_map(|k| k.strip_prefix(&prefix))
            .map(|rest| rest.split('/').next().unwrap_or(rest).to_string())
            .collect();
        if names.is_empty() && !base.is_empty() {
            return Err(PortError::NotFound);
        }
        Ok(names.into_iter().collect())
    }
    fn lock_exclusive(&self, rel: &str) -> PortResult<Box<dyn LockGuard>> {
        let name = self.key(rel)?;
        let mut s = self.locks.lock().map_err(|_| PortError::Io(-1))?;
        if !s.insert(name.clone()) {
            return Err(PortError::Locked);
        }
        Ok(Box::new(FakeLock { name, set: self.locks.clone() }))
    }
    fn digest(&self) -> PortResult<String> {
        let g = self.files.lock().map_err(|_| PortError::Io(-1))?;
        let mut h = Sha256::new();
        for (p, b) in g.iter() {
            h.update(p.as_bytes());
            h.update((b.len() as u64).to_le_bytes());
            h.update(Sha256::digest(b));
        }
        Ok(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
    }
}

// ---------------------------------------------------------------- process ports

/// Real implementation over the job-object runner.
pub struct RealRun;

impl RunPort for RealRun {
    fn run(&self, spec: &RunSpec, cancel: &CancelToken) -> PortResult<Outcome> {
        crate::proc::run(spec, cancel).map_err(io_err)
    }
    fn is_alive(&self, pid: u32) -> bool {
        crate::proc::pid_alive(pid)
    }
}

/// Fake that emulates the `echo-args` helper program (same stdout and stderr format) from the
/// declared environment. It never starts a process.
#[derive(Default)]
pub struct FakeRun {
    next_pid: AtomicU32,
}

impl FakeRun {
    pub fn new() -> Self {
        FakeRun { next_pid: AtomicU32::new(900_000) }
    }
}

impl RunPort for FakeRun {
    fn run(&self, spec: &RunSpec, cancel: &CancelToken) -> PortResult<Outcome> {
        let started = Instant::now();
        let pid = self.next_pid.fetch_add(1, Ordering::SeqCst);
        let stem = spec.exe.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        if stem != "echo-args" {
            return Err(PortError::NotFound);
        }
        let mode = spec.args.first().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        let mut stdout = String::new();
        for a in spec.args.iter().skip(1) {
            stdout.push_str(&format!("ARG:{}\n", a.to_string_lossy()));
        }
        let sentinel = spec.env.iter().find(|(k, _)| k.to_string_lossy().eq_ignore_ascii_case("AMS_SENTINEL")).map(|(_, v)| v.to_string_lossy().into_owned());
        stdout.push_str(&format!("ENV:AMS_SENTINEL={}\n", sentinel.unwrap_or_else(|| "ABSENT".into())));
        stdout.push_str(&format!("PID:{pid}\n"));
        let mut out = Outcome { pid, code: Some(0), stdout: stdout.into_bytes(), stderr: b"ERR-MARKER\n".to_vec(), stop: Stop::Exited, elapsed: Duration::ZERO, kill_latency: None };
        if let Some(c) = mode.strip_prefix("exit:") {
            out.code = c.parse().ok();
        } else if let Some(ms) = mode.strip_prefix("sleep:") {
            let want = Duration::from_millis(ms.parse().unwrap_or(0));
            loop {
                if cancel.is_cancelled() {
                    (out.stop, out.code) = (Stop::Cancelled, None);
                    break;
                }
                if started.elapsed() >= spec.timeout {
                    (out.stop, out.code) = (Stop::Timeout, None);
                    break;
                }
                if started.elapsed() >= want {
                    break;
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            if out.stop != Stop::Exited {
                out.kill_latency = Some(Duration::from_millis(1));
            }
        }
        out.elapsed = started.elapsed();
        Ok(out)
    }
    fn is_alive(&self, _pid: u32) -> bool {
        false
    }
}

/// Trivial fake `NetPort` for the read-only purity body: every call returns an empty body.
#[derive(Default)]
pub struct FakeNet;
impl NetPort for FakeNet {
    fn get(&self, _url: &str) -> PortResult<Vec<u8>> {
        Ok(Vec::new())
    }
}

// ---------------------------------------------------------------- network

/// How the real network implementation picks a proxy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProxyMode {
    /// `ALL_PROXY`, `HTTPS_PROXY` and `HTTP_PROXY`, minus `NO_PROXY`, read when the RealNet is built.
    /// The Windows per-user proxy setting is not read.
    FromEnv,
    /// Direct connections.
    Direct,
    /// A fixed proxy URL, for example `http://127.0.0.1:3128`.
    Explicit(String),
}

/// Policy of a network NetPort. The defaults are the product defaults.
#[derive(Debug, Clone)]
pub struct NetConfig {
    pub connect_timeout: Duration,
    /// Limit for the whole call (resolve, connect, send, headers, body), redirects included.
    pub total_timeout: Duration,
    /// Largest response body in bytes; a larger body is `PortError::TooLarge`.
    pub max_bytes: usize,
    /// Test flag: also allow plain `http` when the host is a loopback address (`127.0.0.0/8`, `::1`, `localhost`).
    pub allow_loopback_http: bool,
    /// Flag: follow a redirect to another origin (scheme, host name or the number after the colon differs). Off by default.
    pub follow_cross_origin: bool,
    pub max_redirects: u32,
    pub proxy: ProxyMode,
    pub user_agent: String,
}

impl Default for NetConfig {
    fn default() -> Self {
        NetConfig {
            connect_timeout: Duration::from_secs(5),
            total_timeout: Duration::from_secs(15),
            max_bytes: 1024 * 1024,
            allow_loopback_http: false,
            follow_cross_origin: false,
            max_redirects: 3,
            proxy: ProxyMode::FromEnv,
            user_agent: "AgentMindStudio-spike".to_string(),
        }
    }
}

/// An origin: scheme, lower-case host and effective TCP number.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Origin {
    pub scheme: String,
    pub host: String,
    pub tcp_port: u16,
}

/// Parses an absolute URL into its origin, rejecting user info and anything but `http`/`https`.
pub fn parse_origin(url: &str) -> PortResult<Origin> {
    let uri: ureq::http::Uri = url.parse().map_err(|_| PortError::SchemeRefused)?;
    let scheme = uri.scheme_str().ok_or(PortError::SchemeRefused)?.to_ascii_lowercase();
    let default_port = match scheme.as_str() {
        "https" => 443,
        "http" => 80,
        _ => return Err(PortError::SchemeRefused),
    };
    let authority = uri.authority().ok_or(PortError::SchemeRefused)?;
    if authority.as_str().contains('@') {
        return Err(PortError::SchemeRefused);
    }
    let host = authority.host().trim_matches(|c| c == '[' || c == ']').to_ascii_lowercase();
    Ok(Origin { scheme, host, tcp_port: authority.port_u16().unwrap_or(default_port) })
}

fn is_loopback_host(host: &str) -> bool {
    host == "localhost" || host.parse::<std::net::IpAddr>().map(|ip| ip.is_loopback()).unwrap_or(false)
}

/// The scheme rule shared by the real implementation and the scripted fake; applies to every redirect hop.
pub fn check_scheme(cfg: &NetConfig, o: &Origin) -> PortResult<()> {
    match o.scheme.as_str() {
        "https" => Ok(()),
        "http" if cfg.allow_loopback_http && is_loopback_host(&o.host) => Ok(()),
        _ => Err(PortError::SchemeRefused),
    }
}

/// Resolves a `Location` value against the URL that returned it (absolute, `/path` or relative).
pub fn resolve_location(current: &str, location: &str) -> PortResult<String> {
    if location.contains("://") {
        return Ok(location.to_string());
    }
    let (scheme, rest) = current.split_once("://").ok_or(PortError::RedirectRefused)?;
    let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
    if location.starts_with('/') {
        Ok(format!("{scheme}://{host}{location}"))
    } else {
        let dir = path.rsplit_once('/').map(|(d, _)| format!("{d}/")).unwrap_or_default();
        Ok(format!("{scheme}://{host}/{dir}{location}"))
    }
}

/// Real `NetPort`: blocking HTTPS GET with timeouts, a body size cap, an `https`-only default and
/// manual redirect handling so an origin change can be refused. Built on `ureq` 3 (rustls).
pub struct RealNet {
    agent: ureq::Agent,
    cfg: NetConfig,
}

impl RealNet {
    pub fn new(cfg: NetConfig) -> PortResult<Self> {
        let proxy = match &cfg.proxy {
            ProxyMode::FromEnv => ureq::Proxy::try_from_env(),
            ProxyMode::Direct => None,
            ProxyMode::Explicit(u) => Some(ureq::Proxy::new(u).map_err(|_| PortError::Network)?),
        };
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .timeout_connect(Some(cfg.connect_timeout))
            .timeout_global(Some(cfg.total_timeout))
            .max_redirects(0)
            .http_status_as_error(false)
            .proxy(proxy)
            .user_agent(cfg.user_agent.clone())
            .build()
            .into();
        Ok(RealNet { agent, cfg })
    }
    pub fn config(&self) -> &NetConfig {
        &self.cfg
    }
}

fn map_ureq(e: ureq::Error) -> PortError {
    match e {
        ureq::Error::Timeout(_) => PortError::Timeout,
        ureq::Error::BodyExceedsLimit(_) => PortError::TooLarge,
        ureq::Error::Io(ref io) if matches!(io.kind(), io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock) => PortError::Timeout,
        ureq::Error::RequireHttpsOnly(_) | ureq::Error::BadUri(_) => PortError::SchemeRefused,
        _ => PortError::Network,
    }
}

impl NetPort for RealNet {
    fn get(&self, url: &str) -> PortResult<Vec<u8>> {
        let start = parse_origin(url)?;
        check_scheme(&self.cfg, &start)?;
        let mut current = url.to_string();
        let mut origin = start;
        for _hop in 0..=self.cfg.max_redirects {
            let mut resp = self.agent.get(&current).call().map_err(map_ureq)?;
            let status = resp.status().as_u16();
            if (300..400).contains(&status) && status != 304 {
                let loc = resp.headers().get("location").and_then(|v| v.to_str().ok()).ok_or(PortError::RedirectRefused)?;
                let next = resolve_location(&current, loc)?;
                let next_origin = parse_origin(&next)?;
                check_scheme(&self.cfg, &next_origin)?;
                if next_origin != origin && !self.cfg.follow_cross_origin {
                    return Err(PortError::RedirectRefused);
                }
                current = next;
                origin = next_origin;
                continue;
            }
            if !(200..300).contains(&status) {
                return Err(PortError::Http(status));
            }
            let declared = resp.headers().get("content-length").and_then(|v| v.to_str().ok()).and_then(|v| v.parse::<u64>().ok());
            if declared.map(|n| n > self.cfg.max_bytes as u64).unwrap_or(false) {
                return Err(PortError::TooLarge);
            }
            return resp.body_mut().with_config().limit(self.cfg.max_bytes as u64).read_to_vec().map_err(map_ureq);
        }
        Err(PortError::RedirectLimit)
    }
}

/// One scripted reply of `ScriptedNet`.
#[derive(Debug, Clone)]
pub enum Reply {
    Body(Vec<u8>),
    Redirect(String),
    Status(u16),
    /// The server never answers within the time limit.
    Hang,
}

/// Fake `NetPort` with a route table keyed by path. It applies the same scheme, size, redirect,
/// origin and limit rules as `RealNet` (through the shared helpers), so the shared bodies see one contract.
pub struct ScriptedNet {
    cfg: NetConfig,
    routes: BTreeMap<String, Reply>,
}

impl ScriptedNet {
    pub fn new(cfg: NetConfig, routes: BTreeMap<String, Reply>) -> Self {
        ScriptedNet { cfg, routes }
    }
}

impl NetPort for ScriptedNet {
    fn get(&self, url: &str) -> PortResult<Vec<u8>> {
        let start = parse_origin(url)?;
        check_scheme(&self.cfg, &start)?;
        let mut current = url.to_string();
        let mut origin = start;
        for _hop in 0..=self.cfg.max_redirects {
            let path = current.split("://").nth(1).and_then(|r| r.split_once('/')).map(|(_, p)| format!("/{p}")).unwrap_or_else(|| "/".into());
            match self.routes.get(&path).cloned().unwrap_or(Reply::Status(404)) {
                Reply::Body(b) => return if b.len() > self.cfg.max_bytes { Err(PortError::TooLarge) } else { Ok(b) },
                Reply::Status(s) => return Err(PortError::Http(s)),
                Reply::Hang => return Err(PortError::Timeout),
                Reply::Redirect(loc) => {
                    let next = resolve_location(&current, &loc)?;
                    let o = parse_origin(&next)?;
                    check_scheme(&self.cfg, &o)?;
                    if o != origin && !self.cfg.follow_cross_origin {
                        return Err(PortError::RedirectRefused);
                    }
                    current = next;
                    origin = o;
                }
            }
        }
        Err(PortError::RedirectLimit)
    }
}

/// Counts every call that reaches the wrapped implementation.
#[derive(Clone, Default)]
pub struct Counting<P> {
    pub inner: P,
    pub calls: Arc<AtomicU32>,
}
impl<P> Counting<P> {
    pub fn new(inner: P) -> Self {
        Counting { inner, calls: Arc::new(AtomicU32::new(0)) }
    }
    pub fn count(&self) -> u32 {
        self.calls.load(Ordering::SeqCst)
    }
}
impl<P: RunPort> RunPort for Counting<P> {
    fn run(&self, spec: &RunSpec, cancel: &CancelToken) -> PortResult<Outcome> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        self.inner.run(spec, cancel)
    }
    fn is_alive(&self, pid: u32) -> bool {
        self.inner.is_alive(pid)
    }
}
impl<P: NetPort> NetPort for Counting<P> {
    fn get(&self, url: &str) -> PortResult<Vec<u8>> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        self.inner.get(url)
    }
}
impl<P: FsPort> FsPort for Counting<P> {
    fn read(&self, rel: &str, max: usize) -> PortResult<Vec<u8>> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        self.inner.read(rel, max)
    }
    fn write_new(&self, rel: &str, bytes: &[u8]) -> PortResult<()> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        self.inner.write_new(rel, bytes)
    }
    fn replace(&self, rel: &str, bytes: &[u8]) -> PortResult<()> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        self.inner.replace(rel, bytes)
    }
    fn list(&self, rel: &str) -> PortResult<Vec<String>> {
        self.inner.list(rel)
    }
    fn lock_exclusive(&self, rel: &str) -> PortResult<Box<dyn LockGuard>> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        self.inner.lock_exclusive(rel)
    }
    fn digest(&self) -> PortResult<String> {
        self.inner.digest()
    }
}

// ---------------------------------------------------------------- ModeGate

const READ_ONLY: u8 = 0;
const READ_WRITE: u8 = 1;

/// Shared runtime mode. Starts read-only; only a `WriteAuthority` (created by the mode switch
/// after the user's confirmation) moves it to read-write.
#[derive(Clone)]
pub struct ModeGate(Arc<AtomicU8>);

impl Default for ModeGate {
    fn default() -> Self {
        ModeGate(Arc::new(AtomicU8::new(READ_ONLY)))
    }
}

impl ModeGate {
    pub fn new_read_only() -> Self {
        Self::default()
    }
    pub fn allow_writes(&self, _auth: &WriteAuthority) {
        self.0.store(READ_WRITE, Ordering::SeqCst);
    }
    pub fn deny_writes(&self) {
        self.0.store(READ_ONLY, Ordering::SeqCst);
    }
    pub fn is_read_only(&self) -> bool {
        self.0.load(Ordering::SeqCst) == READ_ONLY
    }
    pub fn check_mutation(&self) -> PortResult<()> {
        if self.is_read_only() { Err(PortError::ReadOnly) } else { Ok(()) }
    }
}

/// Wraps any implementation and checks the gate before every mutating call; reads pass through.
#[derive(Clone)]
pub struct Gated<P> {
    pub inner: P,
    pub gate: ModeGate,
}
impl<P> Gated<P> {
    pub fn new(inner: P, gate: ModeGate) -> Self {
        Gated { inner, gate }
    }
}
impl<P: FsPort> FsPort for Gated<P> {
    fn read(&self, rel: &str, max: usize) -> PortResult<Vec<u8>> {
        self.inner.read(rel, max)
    }
    fn write_new(&self, rel: &str, bytes: &[u8]) -> PortResult<()> {
        self.gate.check_mutation()?;
        self.inner.write_new(rel, bytes)
    }
    fn replace(&self, rel: &str, bytes: &[u8]) -> PortResult<()> {
        self.gate.check_mutation()?;
        self.inner.replace(rel, bytes)
    }
    fn list(&self, rel: &str) -> PortResult<Vec<String>> {
        self.inner.list(rel)
    }
    fn lock_exclusive(&self, rel: &str) -> PortResult<Box<dyn LockGuard>> {
        self.gate.check_mutation()?;
        self.inner.lock_exclusive(rel)
    }
    fn digest(&self) -> PortResult<String> {
        self.inner.digest()
    }
}
impl<P: RunPort> RunPort for Gated<P> {
    fn run(&self, spec: &RunSpec, cancel: &CancelToken) -> PortResult<Outcome> {
        self.gate.check_mutation()?;
        self.inner.run(spec, cancel)
    }
    fn is_alive(&self, pid: u32) -> bool {
        self.inner.is_alive(pid)
    }
}
impl<P: NetPort> NetPort for Gated<P> {
    fn get(&self, url: &str) -> PortResult<Vec<u8>> {
        self.gate.check_mutation()?;
        self.inner.get(url)
    }
}

/// Convenience for the bodies: the environment allowlist for the helper program.
pub fn base_env() -> Vec<(OsString, OsString)> {
    std::env::var_os("SystemRoot").map(|v| vec![(OsString::from("SystemRoot"), v)]).unwrap_or_default()
}
