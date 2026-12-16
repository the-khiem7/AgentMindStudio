//! Windows implementations of the ports of `ams-core`: `RealFs` (cap-std `Dir`, `ReplaceFileW`,
//! `File::try_lock`), `RealRun` (job-object runner) and `RealNet` (`ureq` with rustls).

use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use ams_core::ports::{
    FsPort, LOCK_PREFIX, LockGuard, NetConfig, NetPort, PortError, PortResult, ProxyMode, RunPort,
    TEMP_PREFIX, check_scheme, parse_origin, resolve_location, split_rel,
};
use ams_core::process::{CancelToken, Outcome, RunSpec};
use cap_std::ambient_authority;
use cap_std::fs::Dir;
use sha2::{Digest, Sha256};

use crate::fsx::verbatim;
use crate::replace::{move_file_ex_noclobber, replace_file_w};
fn io_err(e: io::Error) -> PortError {
    match e.kind() {
        io::ErrorKind::NotFound => PortError::NotFound,
        io::ErrorKind::AlreadyExists => PortError::AlreadyExists,
        _ => PortError::Io(e.raw_os_error().unwrap_or(-1)),
    }
}

// ---------------------------------------------------------------- real filesystem

/// Real implementation: cap-std `Dir` plus `ReplaceFileW` and `File::try_lock`.
#[derive(Debug)]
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
        Ok(RealFs {
            dir: Dir::open_ambient_dir(&root, ambient_authority())?,
            root,
            seq: AtomicU32::new(0),
            skip_escape_check: false,
        })
    }

    /// The canonical root folder this filesystem is bounded to.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Negative control: the same type without its lexical check (cap-std alone still refuses).
    pub fn without_lexical_check(root: &Path) -> io::Result<Self> {
        let mut r = Self::open(root)?;
        r.skip_escape_check = true;
        Ok(r)
    }

    pub(crate) fn comps(&self, rel: &str) -> PortResult<Vec<String>> {
        if self.skip_escape_check {
            Ok(rel
                .split(['/', '\\'])
                .filter(|c| !c.is_empty())
                .map(String::from)
                .collect())
        } else {
            split_rel(rel)
        }
    }

    fn joined(c: &[String]) -> PathBuf {
        c.iter().collect()
    }

    fn walk(&self, rel: &Path, out: &mut Vec<(String, u64, [u8; 32])>) -> io::Result<()> {
        let d = if rel.as_os_str().is_empty() {
            self.dir.try_clone()?
        } else {
            self.dir.open_dir(rel)?
        };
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
                out.push((
                    p.to_string_lossy().replace('\\', "/"),
                    n,
                    h.finalize().into(),
                ));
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
        let mut f = self
            .dir
            .open_with(
                &p,
                cap_std::fs::OpenOptions::new().write(true).create_new(true),
            )
            .map_err(io_err)?;
        f.write_all(bytes).map_err(io_err)?;
        f.sync_all().map_err(io_err)
    }

    fn replace(&self, rel: &str, bytes: &[u8]) -> PortResult<()> {
        let comps = self.comps(rel)?;
        let target = Self::joined(&comps);
        let parent = target.parent().map(Path::to_path_buf).unwrap_or_default();
        let tmp_name = format!(
            "{TEMP_PREFIX}{}-{}",
            std::process::id(),
            self.seq.fetch_add(1, Ordering::SeqCst)
        );
        let tmp_rel = parent.join(&tmp_name);
        let result = (|| -> PortResult<()> {
            let mut f = self
                .dir
                .open_with(
                    &tmp_rel,
                    cap_std::fs::OpenOptions::new().write(true).create_new(true),
                )
                .map_err(io_err)?;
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
        let comps = if rel.is_empty() {
            vec![]
        } else {
            self.comps(rel)?
        };
        let p = Self::joined(&comps);
        let d = if p.as_os_str().is_empty() {
            self.dir.try_clone().map_err(io_err)?
        } else {
            self.dir.open_dir(&p).map_err(io_err)?
        };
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
        let f = self
            .dir
            .open_with(
                &name,
                cap_std::fs::OpenOptions::new()
                    .read(true)
                    .write(true)
                    .create(true),
            )
            .map_err(io_err)?;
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

// ---------------------------------------------------------------- process ports

/// Real implementation over the job-object runner.
#[derive(Debug)]
pub struct RealRun;

impl RunPort for RealRun {
    fn run(&self, spec: &RunSpec, cancel: &CancelToken) -> PortResult<Outcome> {
        crate::proc::run(spec, cancel).map_err(io_err)
    }
    fn is_alive(&self, pid: u32) -> bool {
        crate::proc::pid_alive(pid)
    }
}

/// Real `NetPort`: blocking HTTPS GET with timeouts, a body size cap, an `https`-only default and
/// manual redirect handling so an origin change can be refused. Built on `ureq` 3 (rustls).
#[derive(Debug)]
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
        ureq::Error::Io(ref io)
            if matches!(
                io.kind(),
                io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock
            ) =>
        {
            PortError::Timeout
        }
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
                let loc = resp
                    .headers()
                    .get("location")
                    .and_then(|v| v.to_str().ok())
                    .ok_or(PortError::RedirectRefused)?;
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
            let declared = resp
                .headers()
                .get("content-length")
                .and_then(|v| v.to_str().ok())
                .and_then(|v| v.parse::<u64>().ok());
            if declared
                .map(|n| n > self.cfg.max_bytes as u64)
                .unwrap_or(false)
            {
                return Err(PortError::TooLarge);
            }
            return resp
                .body_mut()
                .with_config()
                .limit(self.cfg.max_bytes as u64)
                .read_to_vec()
                .map_err(map_ureq);
        }
        Err(PortError::RedirectLimit)
    }
}
