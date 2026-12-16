//! Platform ports as traits (AMS-D48): bounded filesystem, process execution and network, taken by
//! generics in services, with in-memory fakes, the runtime `ModeGate` and the call-counting wrapper.
//! The Windows implementations (`RealFs`, `RealRun`, `RealNet`) live in `ams-platform`; every
//! implementation runs the same test bodies.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicU8, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use sha2::{Digest, Sha256};

use crate::mode::WriteAuthority;
use crate::process::{CancelToken, Outcome, RunSpec, Stop};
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
            return Err(
                if b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':' {
                    PortError::Escape
                } else {
                    PortError::InvalidName
                },
            );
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

// ---------------------------------------------------------------- fake filesystem

/// In-memory fake with the same contract. Case-sensitive names (the real one is not): the
/// shared bodies never depend on case.
#[derive(Debug, Default)]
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
        FakeFs {
            skip_escape_check: true,
            ..Self::default()
        }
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
        let base = if rel.is_empty() {
            String::new()
        } else {
            self.key(rel)?
        };
        let prefix = if base.is_empty() {
            String::new()
        } else {
            format!("{base}/")
        };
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
        Ok(Box::new(FakeLock {
            name,
            set: self.locks.clone(),
        }))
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

/// Fake that emulates the `echo-args` helper program (same stdout and stderr format) from the
/// declared environment. It never starts a process.
#[derive(Debug, Default)]
pub struct FakeRun {
    next_pid: AtomicU32,
}

impl FakeRun {
    pub fn new() -> Self {
        FakeRun {
            next_pid: AtomicU32::new(900_000),
        }
    }
}

impl RunPort for FakeRun {
    fn run(&self, spec: &RunSpec, cancel: &CancelToken) -> PortResult<Outcome> {
        let started = Instant::now();
        let pid = self.next_pid.fetch_add(1, Ordering::SeqCst);
        let stem = spec
            .exe
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        if stem != "echo-args" {
            return Err(PortError::NotFound);
        }
        let mode = spec
            .args
            .first()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        let mut stdout = String::new();
        for a in spec.args.iter().skip(1) {
            stdout.push_str(&format!("ARG:{}\n", a.to_string_lossy()));
        }
        let sentinel = spec
            .env
            .iter()
            .find(|(k, _)| k.to_string_lossy().eq_ignore_ascii_case("AMS_SENTINEL"))
            .map(|(_, v)| v.to_string_lossy().into_owned());
        stdout.push_str(&format!(
            "ENV:AMS_SENTINEL={}\n",
            sentinel.unwrap_or_else(|| "ABSENT".into())
        ));
        stdout.push_str(&format!("PID:{pid}\n"));
        let mut out = Outcome {
            pid,
            code: Some(0),
            stdout: stdout.into_bytes(),
            stderr: b"ERR-MARKER\n".to_vec(),
            stop: Stop::Exited,
            elapsed: Duration::ZERO,
            kill_latency: None,
        };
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
#[derive(Debug, Default)]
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
            user_agent: "AgentMindStudio".to_string(),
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
    let uri: http::Uri = url.parse().map_err(|_| PortError::SchemeRefused)?;
    let scheme = uri
        .scheme_str()
        .ok_or(PortError::SchemeRefused)?
        .to_ascii_lowercase();
    let default_port = match scheme.as_str() {
        "https" => 443,
        "http" => 80,
        _ => return Err(PortError::SchemeRefused),
    };
    let authority = uri.authority().ok_or(PortError::SchemeRefused)?;
    if authority.as_str().contains('@') {
        return Err(PortError::SchemeRefused);
    }
    let host = authority
        .host()
        .trim_matches(|c| c == '[' || c == ']')
        .to_ascii_lowercase();
    Ok(Origin {
        scheme,
        host,
        tcp_port: authority.port_u16().unwrap_or(default_port),
    })
}

fn is_loopback_host(host: &str) -> bool {
    host == "localhost"
        || host
            .parse::<std::net::IpAddr>()
            .map(|ip| ip.is_loopback())
            .unwrap_or(false)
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
    let (scheme, rest) = current
        .split_once("://")
        .ok_or(PortError::RedirectRefused)?;
    let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
    if location.starts_with('/') {
        Ok(format!("{scheme}://{host}{location}"))
    } else {
        let dir = path
            .rsplit_once('/')
            .map(|(d, _)| format!("{d}/"))
            .unwrap_or_default();
        Ok(format!("{scheme}://{host}/{dir}{location}"))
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
#[derive(Debug)]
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
            let path = current
                .split("://")
                .nth(1)
                .and_then(|r| r.split_once('/'))
                .map(|(_, p)| format!("/{p}"))
                .unwrap_or_else(|| "/".into());
            match self
                .routes
                .get(&path)
                .cloned()
                .unwrap_or(Reply::Status(404))
            {
                Reply::Body(b) => {
                    return if b.len() > self.cfg.max_bytes {
                        Err(PortError::TooLarge)
                    } else {
                        Ok(b)
                    };
                }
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
#[derive(Debug, Clone, Default)]
pub struct Counting<P> {
    pub inner: P,
    pub calls: Arc<AtomicU32>,
}
impl<P> Counting<P> {
    pub fn new(inner: P) -> Self {
        Counting {
            inner,
            calls: Arc::new(AtomicU32::new(0)),
        }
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
#[derive(Debug, Clone)]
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
        if self.is_read_only() {
            Err(PortError::ReadOnly)
        } else {
            Ok(())
        }
    }
}

/// Wraps any implementation and checks the gate before every mutating call; reads pass through.
#[derive(Debug, Clone)]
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_rel_normalizes_and_rejects_escapes() {
        assert_eq!(split_rel("a/./b\\c").unwrap(), vec!["a", "b", "c"]);
        for escape in ["../x", "a/../x", "/abs", "\\abs", "C:x", "C:\\x"] {
            assert_eq!(split_rel(escape), Err(PortError::Escape), "{escape}");
        }
        for bad in ["file:stream", "a?b", ".ams-tmp-1", ".ams-lock-x", ""] {
            assert_eq!(split_rel(bad), Err(PortError::InvalidName), "{bad}");
        }
    }

    #[test]
    fn fake_fs_round_trip_and_limits() {
        let fs = FakeFs::new();
        fs.write_new("dir/a.txt", b"one").unwrap();
        assert_eq!(
            fs.write_new("dir/a.txt", b"two"),
            Err(PortError::AlreadyExists)
        );
        fs.replace("dir/a.txt", b"three").unwrap();
        assert_eq!(fs.read("dir/a.txt", 16).unwrap(), b"three");
        assert_eq!(fs.read("dir/a.txt", 2), Err(PortError::TooLarge));
        assert_eq!(fs.read("dir", 16), Err(PortError::IsDirectory));
        assert_eq!(fs.list("").unwrap(), vec!["dir"]);
        let held = fs.lock_exclusive("dir/a.txt").unwrap();
        assert!(matches!(
            fs.lock_exclusive("dir/a.txt"),
            Err(PortError::Locked)
        ));
        drop(held);
        assert!(fs.lock_exclusive("dir/a.txt").is_ok());
    }

    #[test]
    fn mode_gate_starts_read_only_and_follows_the_authority() {
        let gate = ModeGate::new_read_only();
        let fs = Counting::new(Gated::new(FakeFs::new(), gate.clone()));
        assert_eq!(fs.write_new("a", b"x"), Err(PortError::ReadOnly));
        assert_eq!(fs.replace("a", b"x"), Err(PortError::ReadOnly));
        assert!(matches!(fs.lock_exclusive("a"), Err(PortError::ReadOnly)));
        assert_eq!(fs.read("a", 1), Err(PortError::NotFound));
        gate.allow_writes(&crate::mode::ModeSwitch::grant_write_after_confirmation());
        fs.write_new("a", b"x").unwrap();
        gate.deny_writes();
        assert_eq!(fs.replace("a", b"y"), Err(PortError::ReadOnly));
        assert_eq!(fs.read("a", 1).unwrap(), b"x");
    }

    #[test]
    fn scheme_and_redirect_rules_are_shared_helpers() {
        let cfg = NetConfig::default();
        let https = parse_origin("https://example.invalid/x").unwrap();
        assert_eq!((https.scheme.as_str(), https.tcp_port), ("https", 443));
        assert_eq!(check_scheme(&cfg, &https), Ok(()));
        let http = parse_origin("http://127.0.0.1:8080/x").unwrap();
        assert_eq!(check_scheme(&cfg, &http), Err(PortError::SchemeRefused));
        let loopback = NetConfig {
            allow_loopback_http: true,
            ..NetConfig::default()
        };
        assert_eq!(check_scheme(&loopback, &http), Ok(()));
        assert_eq!(
            parse_origin("https://user:pw@example.invalid/"),
            Err(PortError::SchemeRefused)
        );
        assert_eq!(
            resolve_location("https://h.invalid/a/b", "c").unwrap(),
            "https://h.invalid/a/c"
        );
        assert_eq!(
            resolve_location("https://h.invalid/a/b", "/z").unwrap(),
            "https://h.invalid/z"
        );
    }
}
