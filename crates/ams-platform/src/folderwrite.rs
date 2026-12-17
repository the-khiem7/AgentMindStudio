//! `FolderPort` for the real filesystem: resolving a declared skill root, observing one skill
//! folder as a tree, and the staged folder write (AMS-D82 extended, AMS-D35, AMS-D38, AMS-D58).
//!
//! The write builds the new tree in a staging folder next to the skill root (a sibling of the
//! root, so a client that scans the root never sees a half-built skill), reads every staged file
//! back, and only then moves: the old folder is renamed away, the staged folder is renamed into
//! place (a rename of one folder, atomic on the same volume), and the folder in place is read back.
//! The old folder is removed last. A failure at any step leaves the old folder in place or puts it
//! back; a process that dies between the two renames leaves the old folder under an aside name that
//! `settle` renames back. Locks are taken on AMS-owned empty files in a lock folder, never in the
//! client's directory; the tree comparison is the real guard.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use ams_adapter_api::model::{AdapterId, SourceId, SourceShape};
use ams_adapter_api::tokens::{EnvSnapshot, resolve};
use ams_core::folderports::{
    FolderKind, FolderObservation, FolderPort, FolderStage, FolderTarget, FolderWriteError,
    FolderWriteRequest, ResolvedRoot, Settled,
};
use ams_core::ops::TargetPath;
use ams_core::ports::ModeGate;
use ams_core::tree::{CandidateTree, TreeCaps, TreeFp, TreeState, folder_name_ok};
use ams_core::txports::PortFailure;
use ams_registry::Registry;
use sha2::{Digest, Sha256};

use crate::fsx::verbatim;
use crate::replace::{flush_dir, move_file_ex_noclobber};
use crate::treefs::scan_tree;
use crate::txfs::{
    ERROR_INVALID_PARAMETER, ERROR_LOCK_VIOLATION, ERROR_SHARING_VIOLATION, Kind, clean, failure,
    os_code, probe,
};

/// Lock wait before the write reports the folder busy (AMS-D37).
pub const LOCK_WAIT: Duration = Duration::from_secs(5);

/// Prefix of the staging folders `<prefix><tag>-<pid>-<n>`; no skill folder may start with it
/// (`tree::SCRATCH_PREFIX`).
const STAGE_PREFIX: &str = ".ams-stage-";
/// Prefix of the folders the old tree is renamed to.
const ASIDE_PREFIX: &str = ".ams-old-";

const ERROR_INVALID_DATA: i32 = 13;
const ERROR_PROCESS_ABORTED: i32 = 1067;

/// A point of the write where a test can inject a failure, a crash or an outside edit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FolderPoint {
    AfterLock,
    AfterRecheck,
    /// After the staged file with this index (0 based, path order) was written and flushed.
    AfterStageFile(usize),
    StageBuilt,
    StageVerified,
    BeforeFinalRecheck,
    BeforeMoveAside,
    AfterMoveAside,
    BeforeMoveIn,
    AfterMoveIn,
    AfterVerify,
    BeforeCleanup,
}

/// What a test seam asks for at a point.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FolderFault {
    /// The write fails with this os error and undoes what it did.
    Fail(i32),
    /// The process "dies" here: the write returns at once and leaves staging, aside and folder
    /// exactly as they are. `settle` is the recovery.
    Crash,
}

/// Test seam: called at each point with the target folder path. The closure may also change a
/// file to simulate an outside editor.
pub type FolderHook = dyn Fn(FolderPoint, &Path) -> Option<FolderFault> + Send + Sync;

/// The real `FolderPort`.
pub struct FolderAccess {
    registry: Arc<Registry>,
    env: EnvSnapshot,
    lock_dir: PathBuf,
    lock_wait: Duration,
    seq: AtomicU64,
    hook: Option<Arc<FolderHook>>,
}

impl std::fmt::Debug for FolderAccess {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FolderAccess")
            .field("lock_wait", &self.lock_wait)
            .field("hook", &self.hook.is_some())
            .finish_non_exhaustive()
    }
}

/// Removes a folder on every outcome unless it was consumed by a rename.
struct DirGuard {
    path: PathBuf,
    armed: bool,
}

impl Drop for DirGuard {
    fn drop(&mut self) {
        if self.armed {
            let _ = std::fs::remove_dir_all(verbatim(&self.path));
        }
    }
}

fn lock_name(path: &Path) -> String {
    let key = path.to_string_lossy().to_lowercase();
    let d = Sha256::digest(key.as_bytes());
    let hex: String = d[..12].iter().map(|b| format!("{b:02x}")).collect();
    format!("{hex}.lock")
}

/// Twelve hex digits that name a target in its aside folders.
fn target_tag(folder: &Path) -> String {
    let key = folder.to_string_lossy().to_lowercase();
    let d = Sha256::digest(key.as_bytes());
    d[..6].iter().map(|b| format!("{b:02x}")).collect()
}

fn werr(e: &std::io::Error) -> FolderWriteError {
    match e.raw_os_error() {
        Some(ERROR_SHARING_VIOLATION | ERROR_LOCK_VIOLATION) => FolderWriteError::Locked,
        _ => FolderWriteError::Io(os_code(e)),
    }
}

/// ERROR_DIR_NOT_EMPTY
fn is_not_empty(e: &std::io::Error) -> bool {
    e.raw_os_error() == Some(145)
}

fn rename_dir(from: &Path, to: &Path) -> std::io::Result<()> {
    move_file_ex_noclobber(&verbatim(from), &verbatim(to))
}

impl FolderAccess {
    /// `env` is the session environment captured for this scan (see `hostenv::HostEnv`);
    /// `lock_dir` is the AMS-owned folder that holds the empty lock files.
    pub fn new(registry: Arc<Registry>, env: EnvSnapshot, lock_dir: impl Into<PathBuf>) -> Self {
        Self {
            registry,
            env,
            lock_dir: crate::txfs::win(&lock_dir.into()),
            lock_wait: LOCK_WAIT,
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
        hook: impl Fn(FolderPoint, &Path) -> Option<FolderFault> + Send + Sync + 'static,
    ) -> Self {
        self.hook = Some(Arc::new(hook));
        self
    }

    /// A fault the hook asks for at `point`: `Err(None)` is a crash, `Err(Some(e))` a failure.
    fn at(&self, point: FolderPoint, folder: &Path) -> Result<(), Crash> {
        match self.hook.as_ref().and_then(|h| h(point, folder)) {
            None => Ok(()),
            Some(FolderFault::Fail(code)) => Err(Crash::Fail(FolderWriteError::Io(code))),
            Some(FolderFault::Crash) => Err(Crash::Died),
        }
    }

    fn lock(&self, target: &Path) -> Result<Option<std::fs::File>, FolderWriteError> {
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
                        return Err(FolderWriteError::Locked);
                    }
                    std::thread::sleep(Duration::from_millis(20));
                }
                Err(std::fs::TryLockError::Error(_)) => return Ok(None),
            }
        }
    }

    fn folder_path(target: &FolderTarget) -> std::io::Result<(PathBuf, PathBuf)> {
        if !folder_name_ok(&target.name) {
            return Err(std::io::Error::from_raw_os_error(ERROR_INVALID_PARAMETER));
        }
        let root = clean(&target.root)?;
        let folder = root.join(&target.name);
        Ok((root, folder))
    }

    /// The tree on disk now, as the write rules see it: links and caps are errors of the write.
    fn state_now(&self, folder: &Path, caps: &TreeCaps) -> Result<TreeState, FolderWriteError> {
        let p = probe(folder).map_err(|e| werr(&e))?;
        if p.linked {
            return Err(FolderWriteError::Linked);
        }
        match p.kind {
            Kind::Missing => Ok(TreeState::Absent),
            Kind::File => Err(FolderWriteError::NotAFolder),
            Kind::Dir => {
                let s = scan_tree(folder, caps).map_err(|e| werr(&e))?;
                if !s.links.is_empty() {
                    return Err(FolderWriteError::Linked);
                }
                if let Some(c) = s.cap {
                    return Err(FolderWriteError::Caps(c));
                }
                Ok(TreeState::Present(s.tree))
            }
        }
    }

    /// Builds the staged tree: every file written and flushed.
    fn build_stage(
        &self,
        stage: &Path,
        candidate: &CandidateTree,
        folder: &Path,
    ) -> Result<(), Crash> {
        std::fs::create_dir(verbatim(stage)).map_err(|e| Crash::Fail(werr(&e)))?;
        for (i, (rel, bytes)) in candidate.iter().enumerate() {
            let p = stage.join(rel.replace('/', "\\"));
            if let Some(parent) = p.parent() {
                std::fs::create_dir_all(verbatim(parent)).map_err(|e| Crash::Fail(werr(&e)))?;
            }
            let mut f = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(verbatim(&p))
                .map_err(|e| Crash::Fail(werr(&e)))?;
            f.write_all(bytes).map_err(|e| Crash::Fail(werr(&e)))?;
            f.sync_all().map_err(|e| Crash::Fail(werr(&e)))?;
            self.at(FolderPoint::AfterStageFile(i), folder)?;
        }
        Ok(())
    }

    /// The write after the lock is held. `Err(Crash::Died)` leaves everything as it is.
    fn write_locked(
        &self,
        req: &FolderWriteRequest<'_>,
        at: &Places,
        guard: &mut DirGuard,
        stage: &mut dyn FnMut(FolderStage),
    ) -> Result<TreeState, Crash> {
        let (parent, folder, stage_dir, aside) = (
            at.parent.as_path(),
            at.folder.as_path(),
            at.stage_dir.as_path(),
            at.aside.as_path(),
        );
        let fail = Crash::Fail;
        self.at(FolderPoint::AfterLock, folder)?;
        // 1. recheck under the lock
        if self.state_now(folder, &req.caps).map_err(fail)? != *req.expected {
            return Err(fail(FolderWriteError::Changed));
        }
        stage(FolderStage::Rechecked);
        self.at(FolderPoint::AfterRecheck, folder)?;

        // 2. staging folder next to the root: built, flushed and read back
        if let Some(candidate) = req.candidate {
            guard.armed = true;
            self.build_stage(stage_dir, candidate, folder)?;
            stage(FolderStage::Staged);
            self.at(FolderPoint::StageBuilt, folder)?;
            let scanned = scan_tree(stage_dir, &req.caps).map_err(|e| fail(werr(&e)))?;
            if !scanned.links.is_empty() || scanned.cap.is_some() || scanned.tree != candidate.fp()
            {
                return Err(fail(FolderWriteError::Io(ERROR_INVALID_DATA)));
            }
            stage(FolderStage::StageVerified);
            self.at(FolderPoint::StageVerified, folder)?;
        }

        // 3. the tree again, immediately before the first rename
        self.at(FolderPoint::BeforeFinalRecheck, folder)?;
        if self.state_now(folder, &req.caps).map_err(fail)? != *req.expected {
            return Err(fail(FolderWriteError::Changed));
        }
        self.at(FolderPoint::BeforeMoveAside, folder)?;

        // 4. the old folder is renamed away and kept until the new one is read back
        let had_old = matches!(req.expected, TreeState::Present(_));
        if had_old {
            rename_dir(folder, aside).map_err(|e| fail(werr(&e)))?;
            stage(FolderStage::MovedAside);
            if let Err(c) = self.at(FolderPoint::AfterMoveAside, folder) {
                return Err(match c {
                    Crash::Died => Crash::Died,
                    Crash::Fail(e) => self.put_back(aside, folder, e),
                });
            }
            // an edit that slipped in between the recheck and the rename is caught on the old
            // folder itself, and the folder goes back
            let held = scan_tree(aside, &req.caps);
            let same = held.as_ref().is_ok_and(|s| {
                s.links.is_empty()
                    && s.cap.is_none()
                    && TreeState::Present(s.tree.clone()) == *req.expected
            });
            if !same {
                return Err(self.put_back(aside, folder, FolderWriteError::Changed));
            }
        }

        // 5. the staged folder takes the place
        let moved_in = match req.candidate {
            Some(_) => {
                let r = self
                    .at(FolderPoint::BeforeMoveIn, folder)
                    .and_then(|()| rename_dir(stage_dir, folder).map_err(|e| fail(werr(&e))));
                match r {
                    Ok(()) => {
                        guard.armed = false;
                        true
                    }
                    Err(Crash::Died) => return Err(Crash::Died),
                    Err(Crash::Fail(e)) => {
                        return Err(if had_old {
                            self.put_back(aside, folder, e)
                        } else {
                            Crash::Fail(e)
                        });
                    }
                }
            }
            None => false,
        };
        if moved_in {
            stage(FolderStage::MovedIn);
        }
        if let Err(c) = self.at(FolderPoint::AfterMoveIn, folder) {
            return Err(self.undo_after_move(c, had_old, moved_in, aside, folder));
        }

        // 6. the folder in place is read back
        let after = self.state_now(folder, &req.caps);
        let want = req
            .candidate
            .map_or(TreeState::Absent, |c| TreeState::Present(c.fp()));
        let after = match after {
            Ok(s) if s == want => s,
            Ok(_) => {
                return Err(self.undo_after_move(
                    Crash::Fail(FolderWriteError::Io(ERROR_INVALID_DATA)),
                    had_old,
                    moved_in,
                    aside,
                    folder,
                ));
            }
            Err(e) => {
                return Err(self.undo_after_move(Crash::Fail(e), had_old, moved_in, aside, folder));
            }
        };
        if let Err(c) = self.at(FolderPoint::AfterVerify, folder) {
            return Err(self.undo_after_move(c, had_old, moved_in, aside, folder));
        }
        stage(FolderStage::Verified);

        // 7. the old folder goes last; failing to remove it is not a failure of the write (the
        //    next `settle` removes it)
        // a fault here is a cleanup that did not happen, never a failed write
        let cleaned = match self.at(FolderPoint::BeforeCleanup, folder) {
            Ok(()) => true,
            Err(Crash::Fail(_)) => false,
            Err(Crash::Died) => return Err(Crash::Died),
        };
        if had_old && cleaned {
            let _ = std::fs::remove_dir_all(verbatim(aside));
        }
        // a directory flush is allowed, with no durability claim (AMS-D35)
        let _ = flush_dir(&verbatim(parent));
        Ok(after)
    }

    /// Renames the old folder back. When that cannot be done the aside folder stays, and the
    /// error says so.
    fn put_back(&self, aside: &Path, folder: &Path, cause: FolderWriteError) -> Crash {
        match rename_dir(aside, folder) {
            Ok(()) => Crash::Fail(cause),
            Err(_) => Crash::Fail(FolderWriteError::NotRestored),
        }
    }

    /// Undoes a move that was read back wrong or interrupted by a fault: the new folder is removed
    /// and the old one renamed back.
    fn undo_after_move(
        &self,
        c: Crash,
        had_old: bool,
        moved_in: bool,
        aside: &Path,
        folder: &Path,
    ) -> Crash {
        let cause = match c {
            Crash::Died => return Crash::Died,
            Crash::Fail(e) => e,
        };
        if moved_in && std::fs::remove_dir_all(verbatim(folder)).is_err() {
            return Crash::Fail(FolderWriteError::NotRestored);
        }
        if had_old {
            return self.put_back(aside, folder, cause);
        }
        Crash::Fail(cause)
    }
}

/// The places one write works in.
struct Places {
    /// The folder that holds the skill root: staging and aside folders sit here.
    parent: PathBuf,
    /// The skill folder.
    folder: PathBuf,
    stage_dir: PathBuf,
    aside: PathBuf,
}

/// How a step of the write ended early.
enum Crash {
    Fail(FolderWriteError),
    Died,
}

impl From<Crash> for FolderWriteError {
    fn from(c: Crash) -> Self {
        match c {
            Crash::Fail(e) => e,
            Crash::Died => FolderWriteError::Io(ERROR_PROCESS_ABORTED),
        }
    }
}

impl FolderPort for FolderAccess {
    fn resolve_root(
        &self,
        adapter: &AdapterId,
        source: &SourceId,
    ) -> Result<ResolvedRoot, PortFailure> {
        let entry = self
            .registry
            .adapter(adapter)
            .ok_or(PortFailure::NotFound)?;
        let decl = entry
            .descriptor
            .sources
            .iter()
            .find(|s| &s.id == source && s.shape == SourceShape::SkillRoot)
            .ok_or(PortFailure::NotFound)?;
        let resolved =
            resolve(&decl.template, &self.env, &entry.tokens).map_err(|_| PortFailure::NotFound)?;
        let path = clean(&TargetPath(resolved.path)).map_err(|e| failure(&e))?;
        let p = probe(&path).map_err(|e| failure(&e))?;
        Ok(ResolvedRoot {
            source: decl.id.clone(),
            root: TargetPath(path.to_string_lossy().into_owned()),
            display: decl.template.clone(),
            scope: decl.scope,
            linked: p.linked,
            exists: p.kind == Kind::Dir,
            surfaces: decl.consumers.clone(),
        })
    }

    fn observe(
        &self,
        target: &FolderTarget,
        caps: &TreeCaps,
    ) -> Result<FolderObservation, PortFailure> {
        let (_, folder) = Self::folder_path(target).map_err(|e| failure(&e))?;
        let p = probe(&folder).map_err(|e| failure(&e))?;
        let mut obs = FolderObservation::absent();
        obs.linked = p.linked;
        match p.kind {
            Kind::Missing => {}
            Kind::File => obs.kind = FolderKind::NotAFolder,
            Kind::Dir => {
                obs.kind = FolderKind::Folder;
                // a linked folder is reported and not read (AMS-D38)
                if !p.linked {
                    let s = scan_tree(&folder, caps).map_err(|e| failure(&e))?;
                    obs.tree = s.tree;
                    obs.links = s.links;
                    obs.cap = s.cap;
                }
            }
        }
        Ok(obs)
    }

    fn write(
        &self,
        req: &FolderWriteRequest<'_>,
        stage: &mut dyn FnMut(FolderStage),
    ) -> Result<TreeState, FolderWriteError> {
        let (root, folder) = Self::folder_path(req.target).map_err(|e| werr(&e))?;
        if let Some(c) = req.candidate {
            req.caps.check(&c.stats()).map_err(FolderWriteError::Caps)?;
        }
        // AMS writes through no link. A skill root is created only by an install that asks for it
        // (create_root), as one folder below a parent that exists; the guard takes that folder
        // away again when the write does not finish.
        let rp = probe(&root).map_err(|e| werr(&e))?;
        if rp.linked {
            return Err(FolderWriteError::Linked);
        }
        let mut root_guard = RootGuard {
            path: root.clone(),
            armed: false,
        };
        if rp.kind != Kind::Dir {
            if !(req.create_root && rp.kind == Kind::Missing && req.candidate.is_some()) {
                return Err(FolderWriteError::RootMissing);
            }
            if !parent_is_folder(&root) {
                return Err(FolderWriteError::RootMissing);
            }
            std::fs::create_dir(verbatim(&root)).map_err(|e| werr(&e))?;
            root_guard.armed = true;
        }
        if req.candidate.is_none() && *req.expected == TreeState::Absent {
            return Err(FolderWriteError::Changed);
        }
        let held = self.lock(&folder)?;
        if held.is_some() {
            stage(FolderStage::Locked);
        }
        let parent = root.parent().ok_or(FolderWriteError::RootMissing)?;
        let n = self.seq.fetch_add(1, Ordering::SeqCst);
        let pid = std::process::id();
        let tag = target_tag(&folder);
        let stage_dir = parent.join(format!("{STAGE_PREFIX}{tag}-{pid}-{n}"));
        let aside = parent.join(format!("{ASIDE_PREFIX}{tag}-{pid}-{n}"));
        let mut guard = DirGuard {
            path: stage_dir.clone(),
            armed: false,
        };
        let places = Places {
            parent: parent.to_path_buf(),
            folder,
            stage_dir,
            aside,
        };
        let r = self.write_locked(req, &places, &mut guard, stage);
        if matches!(r, Err(Crash::Died)) {
            // a process that died cleans nothing up
            guard.armed = false;
            root_guard.armed = false;
        }
        if r.is_ok() {
            root_guard.armed = false;
        }
        drop(root_guard);
        drop(guard);
        drop(held);
        r.map_err(FolderWriteError::from)
    }

    fn root_parent_exists(&self, root: &TargetPath) -> bool {
        clean(root).is_ok_and(|r| parent_is_folder(&r))
    }

    fn remove_empty_root(&self, root: &TargetPath) -> Result<bool, PortFailure> {
        let path = clean(root).map_err(|e| failure(&e))?;
        let p = probe(&path).map_err(|e| failure(&e))?;
        if p.kind != Kind::Dir || p.linked {
            return Ok(false);
        }
        match std::fs::remove_dir(verbatim(&path)) {
            Ok(()) => Ok(true),
            // a folder that holds anything is not an empty root: it stays
            Err(e) if is_not_empty(&e) => Ok(false),
            Err(e) => Err(failure(&e)),
        }
    }

    fn settle(&self, target: &FolderTarget) -> Result<Settled, PortFailure> {
        let (root, folder) = Self::folder_path(target).map_err(|e| failure(&e))?;
        let Some(parent) = root.parent() else {
            return Ok(Settled::default());
        };
        let held = self.lock(&folder).map_err(|_| PortFailure::Locked)?;
        let tag = target_tag(&folder);
        let mut out = Settled::default();
        let rd = match std::fs::read_dir(verbatim(parent)) {
            Ok(r) => r,
            Err(e) => return Err(failure(&e)),
        };
        let me = std::process::id();
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            let path = e.path();
            if let Some(rest) = name.strip_prefix(ASIDE_PREFIX) {
                // `<tag>-<pid>-<n>`
                let mut it = rest.splitn(3, '-');
                let (t, pid) = (
                    it.next().unwrap_or(""),
                    it.next().and_then(|p| p.parse::<u32>().ok()),
                );
                if t != tag || pid.is_none() {
                    continue;
                }
                if !matches!(probe(&folder).map(|p| p.kind), Ok(Kind::Missing)) {
                    // the target is in place: the aside folder is the leftover of a finished write
                    if std::fs::remove_dir_all(verbatim(&path)).is_ok() {
                        out.removed += 1;
                    }
                } else if rename_dir(&path, &folder).is_ok() {
                    out.restored = true;
                }
            } else if let Some(rest) = name.strip_prefix(STAGE_PREFIX) {
                // `<tag>-<pid>-<n>`: ours (the lock is held, so no writer of this target is
                // running) or left by a process that is gone
                let mut it = rest.splitn(3, '-');
                let (t, pid) = (
                    it.next().unwrap_or(""),
                    it.next().and_then(|p| p.parse::<u32>().ok()),
                );
                let dead = pid.is_some_and(|p| {
                    use ams_core::ports::RunPort;
                    p != me && !crate::ports::RealRun.is_alive(p)
                });
                if (t == tag || dead) && std::fs::remove_dir_all(verbatim(&path)).is_ok() {
                    out.removed += 1;
                }
            }
        }
        drop(held);
        Ok(out)
    }
}

/// The folder above `root` exists as a folder and is not a link or reparse point.
fn parent_is_folder(root: &Path) -> bool {
    let Some(parent) = root.parent() else {
        return false;
    };
    probe(parent).is_ok_and(|p| p.kind == Kind::Dir && !p.linked)
}

/// Removes the skill root this write created when the write does not finish. `remove_dir` fails
/// on a folder that holds anything, so a root somebody filled in the meantime stays.
struct RootGuard {
    path: PathBuf,
    armed: bool,
}

impl Drop for RootGuard {
    fn drop(&mut self) {
        if self.armed {
            let _ = std::fs::remove_dir(verbatim(&self.path));
        }
    }
}

/// A tree fingerprint of a folder on disk, for tests and diagnostics: every file with its length
/// and SHA-256, links listed apart.
pub fn read_tree(folder: &Path, caps: &TreeCaps) -> std::io::Result<(TreeFp, Vec<String>)> {
    let s = scan_tree(folder, caps)?;
    Ok((s.tree, s.links))
}

// ------------------------------------------------------------------------------------ ModeGate

/// Wraps a `FolderPort` and refuses every call that writes while the gate is read-only (AMS-D36):
/// a write with `FolderWriteError::ReadOnly`, a settle with `PortFailure::Denied`. Resolving and
/// observing are reads and pass.
#[derive(Debug, Clone)]
pub struct GatedFolders<P> {
    inner: P,
    gate: ModeGate,
}

impl<P> GatedFolders<P> {
    pub fn new(inner: P, gate: ModeGate) -> Self {
        Self { inner, gate }
    }
}

impl<P: FolderPort> FolderPort for GatedFolders<P> {
    fn resolve_root(
        &self,
        adapter: &AdapterId,
        source: &SourceId,
    ) -> Result<ResolvedRoot, PortFailure> {
        self.inner.resolve_root(adapter, source)
    }

    fn observe(
        &self,
        target: &FolderTarget,
        caps: &TreeCaps,
    ) -> Result<FolderObservation, PortFailure> {
        self.inner.observe(target, caps)
    }

    fn write(
        &self,
        req: &FolderWriteRequest<'_>,
        stage: &mut dyn FnMut(FolderStage),
    ) -> Result<TreeState, FolderWriteError> {
        self.gate
            .check_mutation()
            .map_err(|_| FolderWriteError::ReadOnly)?;
        self.inner.write(req, stage)
    }

    fn settle(&self, target: &FolderTarget) -> Result<Settled, PortFailure> {
        self.gate
            .check_mutation()
            .map_err(|_| PortFailure::Denied)?;
        self.inner.settle(target)
    }

    fn root_parent_exists(&self, root: &TargetPath) -> bool {
        self.inner.root_parent_exists(root)
    }

    fn remove_empty_root(&self, root: &TargetPath) -> Result<bool, PortFailure> {
        self.gate
            .check_mutation()
            .map_err(|_| PortFailure::Denied)?;
        self.inner.remove_empty_root(root)
    }
}
