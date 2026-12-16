//! `WritePort` for the real filesystem: the write-time sequence of the mutation pipeline
//! (sourcecode 2): lock where possible, recheck the fingerprint immediately before the replace, a
//! same-directory temporary file, flush, `ReplaceFileW` (keeps ACL, creation time and streams), then
//! a directory flush. A read-only attribute is a conflict and is never cleared, a link is never
//! written through, and a missing client file is never created (AMS-D35, AMS-D38).
//!
//! Locks are taken only on AMS-owned empty files in a lock folder, never in the client's directory;
//! the fingerprint recheck is the real guard.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use ams_core::ops::{FileFp, TargetPath};
use ams_core::ports::{ModeGate, TEMP_PREFIX};
use ams_core::txports::{FileRead, PortFailure, WriteError, WritePort, WriteRequest, WriteStage};
use sha2::{Digest, Sha256};

use crate::fsx::verbatim;
use crate::replace::{flush_dir, move_file_ex_noclobber, replace_file_w};
use crate::txfs::{
    Bounded, ERROR_ACCESS_DENIED, ERROR_LOCK_VIOLATION, ERROR_SHARING_VIOLATION, Kind,
    MAX_FILE_BYTES, clean, failure, is_missing, open_parent, open_read, os_code, probe,
    read_bounded,
};

/// Lock wait before the write reports the file busy (AMS-D37).
pub const LOCK_WAIT: Duration = Duration::from_secs(5);

/// A point of the write sequence where a test can inject a failure or an outside edit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WritePoint {
    AfterLock,
    AfterRecheck,
    TempWritten,
    BeforeFinalRecheck,
    BeforeReplace,
    AfterReplace,
    BeforeDirFlush,
}

/// Test seam: called at each `WritePoint` with the target; `Some(os error)` fails the write there.
/// The closure may also change the file to simulate an outside editor.
pub type WriteHook = dyn Fn(WritePoint, &Path) -> Option<i32> + Send + Sync;

/// The real `WritePort`.
pub struct FileWrite {
    lock_dir: PathBuf,
    lock_wait: Duration,
    max_bytes: usize,
    seq: AtomicU64,
    hook: Option<Arc<WriteHook>>,
}

impl std::fmt::Debug for FileWrite {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FileWrite")
            .field("lock_wait", &self.lock_wait)
            .field("hook", &self.hook.is_some())
            .finish_non_exhaustive()
    }
}

/// Removes the temporary file on every outcome unless it was consumed by the replace.
struct TempGuard {
    path: PathBuf,
    armed: bool,
}

impl Drop for TempGuard {
    fn drop(&mut self) {
        if self.armed {
            let _ = std::fs::remove_file(verbatim(&self.path));
        }
    }
}

fn lock_name(path: &Path) -> String {
    let key = path.to_string_lossy().to_lowercase();
    let d = Sha256::digest(key.as_bytes());
    let hex: String = d[..12].iter().map(|b| format!("{b:02x}")).collect();
    format!("{hex}.lock")
}

impl FileWrite {
    /// `lock_dir` is the AMS-owned folder that holds the empty lock files.
    pub fn new(lock_dir: impl Into<PathBuf>) -> Self {
        Self {
            lock_dir: crate::txfs::win(&lock_dir.into()),
            lock_wait: LOCK_WAIT,
            max_bytes: MAX_FILE_BYTES,
            seq: AtomicU64::new(0),
            hook: None,
        }
    }

    /// Shorter or longer lock wait.
    #[must_use]
    pub fn with_lock_wait(mut self, wait: Duration) -> Self {
        self.lock_wait = wait;
        self
    }

    /// Installs the test seam.
    #[must_use]
    pub fn with_hook(
        mut self,
        hook: impl Fn(WritePoint, &Path) -> Option<i32> + Send + Sync + 'static,
    ) -> Self {
        self.hook = Some(Arc::new(hook));
        self
    }

    fn at(&self, point: WritePoint, target: &Path) -> Result<(), WriteError> {
        match self.hook.as_ref().and_then(|h| h(point, target)) {
            Some(code) => Err(WriteError::Io(code)),
            None => Ok(()),
        }
    }

    /// Takes the AMS-owned lock for `target`. `Ok(None)` when the lock folder cannot be used: the
    /// fingerprint recheck stays the guard.
    fn lock(&self, target: &Path) -> Result<Option<std::fs::File>, WriteError> {
        if std::fs::create_dir_all(verbatim(&self.lock_dir)).is_err() {
            return Ok(None);
        }
        let path = verbatim(&self.lock_dir.join(lock_name(target)));
        let Ok(f) = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(path)
        else {
            return Ok(None);
        };
        let start = Instant::now();
        loop {
            match f.try_lock() {
                Ok(()) => return Ok(Some(f)),
                Err(std::fs::TryLockError::WouldBlock) => {
                    if start.elapsed() >= self.lock_wait {
                        return Err(WriteError::Locked);
                    }
                    std::thread::sleep(Duration::from_millis(20));
                }
                Err(std::fs::TryLockError::Error(_)) => return Ok(None),
            }
        }
    }

    /// Current fingerprint of the file as a write error maps it.
    fn current(&self, path: &Path, max: usize) -> Result<FileFp, WriteError> {
        let p = probe(path).map_err(|e| write_err(&e))?;
        match p.kind {
            Kind::Missing => Ok(FileFp::Absent),
            Kind::Dir => Err(WriteError::Io(crate::txfs::ERROR_DIRECTORY)),
            Kind::File => {
                if p.linked {
                    return Err(WriteError::Linked);
                }
                let f = open_read(path, false).map_err(|e| write_err(&e))?;
                match read_bounded(f, max).map_err(|e| write_err(&e))? {
                    Bounded::Bytes(b) => Ok(FileFp::of(&b)),
                    Bounded::TooLarge => Err(WriteError::TooLarge),
                }
            }
        }
    }
}

fn write_err(e: &std::io::Error) -> WriteError {
    if is_missing(e) {
        return WriteError::Changed;
    }
    match e.raw_os_error() {
        Some(ERROR_SHARING_VIOLATION | ERROR_LOCK_VIOLATION) => WriteError::Locked,
        _ => WriteError::Io(os_code(e)),
    }
}

impl WritePort for FileWrite {
    fn fingerprint(&self, target: &TargetPath) -> Result<FileFp, PortFailure> {
        let path = clean(target).map_err(|e| failure(&e))?;
        let p = probe(&path).map_err(|e| failure(&e))?;
        match p.kind {
            Kind::Missing => Ok(FileFp::Absent),
            Kind::Dir => Err(PortFailure::Io(crate::txfs::ERROR_DIRECTORY)),
            Kind::File => {
                let f = open_read(&path, p.linked).map_err(|e| failure(&e))?;
                match read_bounded(f, self.max_bytes).map_err(|e| failure(&e))? {
                    Bounded::Bytes(b) => Ok(FileFp::of(&b)),
                    Bounded::TooLarge => Err(PortFailure::TooLarge),
                }
            }
        }
    }

    fn read(&self, target: &TargetPath, max: usize) -> Result<FileRead, PortFailure> {
        let path = clean(target).map_err(|e| failure(&e))?;
        let p = probe(&path).map_err(|e| failure(&e))?;
        if p.kind != Kind::File {
            return Err(PortFailure::NotFound);
        }
        let f = open_read(&path, p.linked).map_err(|e| failure(&e))?;
        match read_bounded(f, max.min(self.max_bytes)).map_err(|e| failure(&e))? {
            Bounded::Bytes(bytes) => Ok(FileRead {
                fp: FileFp::of(&bytes),
                bytes,
                linked: p.linked,
            }),
            Bounded::TooLarge => Err(PortFailure::TooLarge),
        }
    }

    fn write(
        &self,
        req: &WriteRequest<'_>,
        stage: &mut dyn FnMut(WriteStage),
    ) -> Result<FileFp, WriteError> {
        let path = clean(req.target).map_err(|e| write_err(&e))?;
        if req.bytes.len() > self.max_bytes {
            return Err(WriteError::TooLarge);
        }
        // AMS creates no client file: an absent expectation is never accepted
        if *req.expected == FileFp::Absent {
            return Err(WriteError::Changed);
        }
        let p = probe(&path).map_err(|e| write_err(&e))?;
        if p.linked {
            return Err(WriteError::Linked);
        }
        match p.kind {
            Kind::Missing => return Err(WriteError::Changed),
            Kind::Dir => return Err(WriteError::Io(crate::txfs::ERROR_DIRECTORY)),
            Kind::File => {}
        }
        if p.read_only {
            return Err(WriteError::ReadOnly);
        }

        // 1. lock
        let held = self.lock(&path)?;
        if held.is_some() {
            stage(WriteStage::Locked);
            // under the lock no other AMS write to this file is running: a temporary file of
            // AMS's own pattern left by a process that died is removed first
            sweep_stray_temps(&path);
        }
        self.at(WritePoint::AfterLock, &path)?;

        // 2. recheck under the lock
        if self.current(&path, self.max_bytes)? != *req.expected {
            return Err(WriteError::Changed);
        }
        stage(WriteStage::Rechecked);
        self.at(WritePoint::AfterRecheck, &path)?;

        // 3. same-directory temporary file
        let (dir, _) = open_parent(&path).map_err(|e| write_err(&e))?;
        let name = format!(
            "{TEMP_PREFIX}{}-{}",
            std::process::id(),
            self.seq.fetch_add(1, Ordering::SeqCst)
        );
        let tmp = path.with_file_name(&name);
        let mut guard = TempGuard {
            path: tmp.clone(),
            armed: false,
        };
        let mut f = dir
            .open_with(
                &name,
                cap_std::fs::OpenOptions::new().write(true).create_new(true),
            )
            .map_err(|e| write_err(&e))?
            .into_std();
        guard.armed = true;
        f.write_all(req.bytes).map_err(|e| write_err(&e))?;
        stage(WriteStage::TempWritten);
        self.at(WritePoint::TempWritten, &path)?;

        // 4. flush
        f.sync_all().map_err(|e| write_err(&e))?;
        drop(f);
        stage(WriteStage::Flushed);

        // 5. the fingerprint again, immediately before the replace
        self.at(WritePoint::BeforeFinalRecheck, &path)?;
        if self.current(&path, self.max_bytes)? != *req.expected {
            return Err(WriteError::Changed);
        }
        self.at(WritePoint::BeforeReplace, &path)?;

        // 6. atomic replace
        match replace_file_w(&verbatim(&path), &verbatim(&tmp)) {
            Ok(()) => guard.armed = false,
            Err(e) => {
                // a half-finished replace: when the target is gone and the new bytes still sit in
                // the temporary file, finish the move so the folder holds one of the two files
                let gone = std::fs::symlink_metadata(verbatim(&path)).is_err();
                if gone && move_file_ex_noclobber(&verbatim(&tmp), &verbatim(&path)).is_ok() {
                    guard.armed = false;
                } else {
                    return Err(replace_err(&e, &path));
                }
            }
        }
        drop(dir);
        drop(held);
        stage(WriteStage::Replaced);
        self.at(WritePoint::AfterReplace, &path)?;

        // 7. directory flush: allowed, no durability claim (AMS-D35); a failure is not an error
        if self.at(WritePoint::BeforeDirFlush, &path).is_ok()
            && let Some(parent) = path.parent()
        {
            let _ = flush_dir(&verbatim(parent));
        }
        Ok(FileFp::of(req.bytes))
    }
}

/// The process id of a temporary file name of AMS's own pattern (`.ams-tmp-<pid>-<number>`).
fn temp_owner(name: &str) -> Option<u32> {
    let rest = name.strip_prefix(TEMP_PREFIX)?;
    let (pid, seq) = rest.split_once('-')?;
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    (digits(pid) && digits(seq)).then(|| pid.parse().ok())?
}

/// Removes the temporary files next to `target` that an earlier AMS process left behind (a crash
/// between the temporary write and the replace). Only plain files named like AMS's own temporary
/// files, whose process is no longer running, are touched; anything else stays. Returns how many went.
fn sweep_stray_temps(target: &Path) -> usize {
    use ams_core::ports::RunPort;
    let Some(dir) = target.parent() else {
        return 0;
    };
    let Ok(rd) = std::fs::read_dir(verbatim(dir)) else {
        return 0;
    };
    let mut removed = 0;
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        let Some(pid) = temp_owner(&name) else {
            continue;
        };
        if pid == std::process::id() || crate::ports::RealRun.is_alive(pid) {
            continue;
        }
        let p = e.path();
        let plain = std::fs::symlink_metadata(&p).is_ok_and(|m| m.is_file());
        if plain && std::fs::remove_file(&p).is_ok() {
            removed += 1;
        }
    }
    removed
}

fn replace_err(e: &std::io::Error, path: &Path) -> WriteError {
    match e.raw_os_error() {
        Some(ERROR_SHARING_VIOLATION | ERROR_LOCK_VIOLATION) => WriteError::Locked,
        Some(ERROR_ACCESS_DENIED) => {
            // the attribute may have been set after the first look
            let ro = probe(path).is_ok_and(|p| p.read_only);
            if ro {
                WriteError::ReadOnly
            } else {
                WriteError::Io(ERROR_ACCESS_DENIED)
            }
        }
        _ => write_err(e),
    }
}

// ------------------------------------------------------------------------------------ ModeGate

/// Wraps a `WritePort` and refuses every call while the gate is read-only (AMS-D36): reads and
/// fingerprints with `PortFailure::Denied`, a write with `WriteError::ReadOnly`. Nothing reaches
/// the wrapped port.
#[derive(Debug, Clone)]
pub struct GatedWrite<P> {
    inner: P,
    gate: ModeGate,
}

impl<P> GatedWrite<P> {
    pub fn new(inner: P, gate: ModeGate) -> Self {
        Self { inner, gate }
    }
}

impl<P: WritePort> WritePort for GatedWrite<P> {
    fn fingerprint(&self, target: &TargetPath) -> Result<FileFp, PortFailure> {
        self.gate
            .check_mutation()
            .map_err(|_| PortFailure::Denied)?;
        self.inner.fingerprint(target)
    }

    fn read(&self, target: &TargetPath, max: usize) -> Result<FileRead, PortFailure> {
        self.gate
            .check_mutation()
            .map_err(|_| PortFailure::Denied)?;
        self.inner.read(target, max)
    }

    fn write(
        &self,
        req: &WriteRequest<'_>,
        stage: &mut dyn FnMut(WriteStage),
    ) -> Result<FileFp, WriteError> {
        self.gate
            .check_mutation()
            .map_err(|_| WriteError::ReadOnly)?;
        self.inner.write(req, stage)
    }
}
