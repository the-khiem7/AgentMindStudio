//! In-memory fake of the folder port, over the same `FakeDisk` as the other fakes, with the call
//! spy and fault injection of `txfakes`. It models the staged write of the real port step by step:
//! the old files are set aside and only removed after the new tree is read back, so a fault at any
//! named point leaves the old tree in place or puts it back, and a crash leaves the aside copy that
//! `settle` returns.
//!
//! Fault points, in order: `folder.write`, `folder.lock`, `folder.recheck`, `folder.stage`,
//! `folder.stage_verify`, `folder.final_recheck`, `folder.move_aside`, `folder.move_in`,
//! `folder.verify`, `folder.cleanup`.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex, MutexGuard};

use ams_adapter_api::model::{AdapterId, SourceId};
use sha2::{Digest, Sha256};

use crate::folderports::{
    FolderKind, FolderObservation, FolderPort, FolderStage, FolderTarget, FolderWriteError,
    FolderWriteRequest, ResolvedRoot, Settled,
};
use crate::ops::{FileFp, TargetPath};
use crate::tree::{TreeCaps, TreeFp, TreeState};
use crate::txfakes::{FakeDisk, Inject, Spy};
use crate::txports::PortFailure;

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    match m.lock() {
        Ok(g) => g,
        Err(p) => p.into_inner(),
    }
}

type Files = Vec<(TargetPath, Vec<u8>)>;

/// The fake `FolderPort`.
pub struct FakeFolders {
    pub disk: Arc<FakeDisk>,
    pub spy: Arc<Spy>,
    roots: Mutex<BTreeMap<(AdapterId, SourceId), ResolvedRoot>>,
    /// Folders (lower-case path) that are links.
    linked: Mutex<BTreeSet<String>>,
    /// Links inside a folder (lower-case folder path): relative paths.
    links: Mutex<BTreeMap<String, Vec<String>>>,
    /// Old folders set aside by a write that has not finished, by lower-case folder path.
    aside: Mutex<BTreeMap<String, Files>>,
    /// Roots whose existence changed after they were declared (created or removed), lower case.
    root_now: Mutex<BTreeMap<String, bool>>,
    /// Roots whose parent folder exists, lower case.
    parents: Mutex<BTreeSet<String>>,
}

impl std::fmt::Debug for FakeFolders {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("FakeFolders")
    }
}

impl FakeFolders {
    pub fn new(disk: Arc<FakeDisk>, spy: Arc<Spy>) -> Self {
        Self {
            disk,
            spy,
            roots: Mutex::new(BTreeMap::new()),
            linked: Mutex::new(BTreeSet::new()),
            links: Mutex::new(BTreeMap::new()),
            aside: Mutex::new(BTreeMap::new()),
            root_now: Mutex::new(BTreeMap::new()),
            parents: Mutex::new(BTreeSet::new()),
        }
    }

    /// Says that the parent of this root exists, so an install may create the root.
    pub fn declare_parent(&self, root: &str) {
        lock(&self.parents).insert(root.to_lowercase());
    }

    /// Whether the root exists now (declared, created or removed since).
    pub fn root_exists(&self, root: &str) -> Option<bool> {
        lock(&self.root_now).get(&root.to_lowercase()).copied()
    }

    /// Declares the root an adapter source resolves to.
    pub fn declare_root(&self, adapter: &str, root: ResolvedRoot) {
        lock(&self.roots).insert((AdapterId(adapter.to_owned()), root.source.clone()), root);
    }

    /// Marks a folder as a link or reparse point.
    pub fn mark_linked(&self, folder: &str) {
        lock(&self.linked).insert(folder.to_lowercase());
    }

    /// Records a link inside a folder.
    pub fn add_link(&self, folder: &str, rel: &str) {
        lock(&self.links)
            .entry(folder.to_lowercase())
            .or_default()
            .push(rel.to_owned());
    }

    /// Folders set aside and not yet removed or put back.
    pub fn aside_count(&self) -> usize {
        lock(&self.aside).len()
    }

    fn state_of(&self, target: &FolderTarget) -> TreeState {
        let files = self.disk.files_under(&target.folder().0);
        if files.is_empty() {
            return TreeState::Absent;
        }
        let mut t = TreeFp::new();
        for (p, b) in files {
            if let Some(rel) = target.rel_of(&p) {
                t.insert(rel, FileFp::of(&b));
            }
        }
        TreeState::Present(t)
    }

    fn fault(&self, point: &str) -> bool {
        self.spy.hit(point).is_some()
    }
}

impl FolderPort for FakeFolders {
    fn resolve_root(
        &self,
        adapter: &AdapterId,
        source: &SourceId,
    ) -> Result<ResolvedRoot, PortFailure> {
        if self.fault("folder.resolve") {
            return Err(PortFailure::Io(5));
        }
        let mut r = lock(&self.roots)
            .get(&(adapter.clone(), source.clone()))
            .cloned()
            .ok_or(PortFailure::NotFound)?;
        if let Some(now) = lock(&self.root_now).get(&r.root.0.to_lowercase()) {
            r.exists = *now;
        }
        Ok(r)
    }

    fn root_parent_exists(&self, root: &TargetPath) -> bool {
        lock(&self.parents).contains(&root.0.to_lowercase())
    }

    fn remove_empty_root(&self, root: &TargetPath) -> Result<bool, PortFailure> {
        let key = root.0.to_lowercase();
        let declared = lock(&self.roots)
            .values()
            .any(|r| r.root.0.to_lowercase() == key);
        let exists = lock(&self.root_now).get(&key).copied().unwrap_or(declared);
        if !exists || !self.disk.files_under(&root.0).is_empty() {
            return Ok(false);
        }
        lock(&self.root_now).insert(key, false);
        Ok(true)
    }

    fn observe(
        &self,
        target: &FolderTarget,
        caps: &TreeCaps,
    ) -> Result<FolderObservation, PortFailure> {
        if self.fault("folder.observe") {
            return Err(PortFailure::Io(5));
        }
        let key = target.folder().0.to_lowercase();
        let linked = lock(&self.linked).contains(&key)
            || lock(&self.linked).contains(&target.root.0.to_lowercase());
        let links = lock(&self.links).get(&key).cloned().unwrap_or_default();
        if self.disk.get(&target.folder().0).is_some() {
            return Ok(FolderObservation {
                kind: FolderKind::NotAFolder,
                ..FolderObservation::absent()
            });
        }
        let state = self.state_of(target);
        let (kind, tree) = match state {
            TreeState::Absent => (FolderKind::Absent, TreeFp::new()),
            TreeState::Present(t) => (FolderKind::Folder, t),
        };
        let cap = caps.check(&tree.stats()).err();
        Ok(FolderObservation {
            kind,
            tree,
            links,
            linked,
            cap,
        })
    }

    fn write(
        &self,
        req: &FolderWriteRequest<'_>,
        stage: &mut dyn FnMut(FolderStage),
    ) -> Result<TreeState, FolderWriteError> {
        let root = req.target.root.0.to_lowercase();
        let mut created = false;
        if req.create_root {
            let declared = lock(&self.roots)
                .values()
                .any(|r| r.root.0.to_lowercase() == root);
            let exists = lock(&self.root_now).get(&root).copied().unwrap_or_else(|| {
                lock(&self.roots)
                    .values()
                    .any(|r| r.root.0.to_lowercase() == root && r.exists)
            });
            if !declared || !self.root_parent_exists(&req.target.root) {
                return Err(FolderWriteError::RootMissing);
            }
            if !exists {
                lock(&self.root_now).insert(root.clone(), true);
                created = true;
            }
        } else if lock(&self.root_now).get(&root) == Some(&false) {
            return Err(FolderWriteError::RootMissing);
        }
        let r = self.write_inner(req, stage);
        if r.is_err() && created {
            lock(&self.root_now).insert(root, false);
        }
        r
    }

    fn settle(&self, target: &FolderTarget) -> Result<Settled, PortFailure> {
        self.settle_inner(target)
    }
}

impl FakeFolders {
    fn write_inner(
        &self,
        req: &FolderWriteRequest<'_>,
        stage: &mut dyn FnMut(FolderStage),
    ) -> Result<TreeState, FolderWriteError> {
        let target = req.target;
        let folder = target.folder();
        let key = folder.0.to_lowercase();
        if self.fault("folder.write") {
            return Err(FolderWriteError::Io(5));
        }
        if self.fault("folder.lock") {
            return Err(FolderWriteError::Locked);
        }
        stage(FolderStage::Locked);
        if self.fault("folder.recheck") {
            return Err(FolderWriteError::Io(5));
        }
        if lock(&self.linked).contains(&key)
            || lock(&self.links).get(&key).is_some_and(|l| !l.is_empty())
        {
            return Err(FolderWriteError::Linked);
        }
        if self.state_of(target) != *req.expected {
            return Err(FolderWriteError::Changed);
        }
        stage(FolderStage::Rechecked);
        if let Some(c) = req.candidate
            && let Err(v) = req.caps.check(&c.stats())
        {
            return Err(FolderWriteError::Caps(v));
        }
        if self.fault("folder.stage") {
            return Err(FolderWriteError::Io(112));
        }
        stage(FolderStage::Staged);
        if self.fault("folder.stage_verify") {
            return Err(FolderWriteError::Io(5));
        }
        stage(FolderStage::StageVerified);
        if self.fault("folder.final_recheck") {
            return Err(FolderWriteError::Io(5));
        }
        if self.state_of(target) != *req.expected {
            return Err(FolderWriteError::Changed);
        }
        // move the old folder aside
        let old = self.disk.files_under(&folder.0);
        if self.fault("folder.move_aside") {
            return Err(FolderWriteError::Io(5));
        }
        for (p, _) in &old {
            self.disk.remove(&p.0);
        }
        if !old.is_empty() {
            lock(&self.aside).insert(key.clone(), old.clone());
        }
        stage(FolderStage::MovedAside);
        let put_back = |this: &Self| {
            for (p, _) in this.disk.files_under(&folder.0) {
                this.disk.remove(&p.0);
            }
            if let Some(files) = lock(&this.aside).remove(&key) {
                for (p, b) in files {
                    this.disk.put(&p.0, &b);
                }
            }
        };
        // the staged folder is renamed into place
        if self.fault("folder.move_in") {
            put_back(self);
            return Err(FolderWriteError::Io(5));
        }
        if let Some(c) = req.candidate {
            for (rel, b) in c.iter() {
                self.disk.put(&target.file(rel).0, b);
            }
        }
        stage(FolderStage::MovedIn);
        // the folder in place is read back
        let after = self.state_of(target);
        let want = req
            .candidate
            .map_or(TreeState::Absent, |c| TreeState::Present(c.fp()));
        if self.fault("folder.verify") || after != want {
            put_back(self);
            return Err(FolderWriteError::Io(5));
        }
        stage(FolderStage::Verified);
        // removing the old folder is not an error when it fails: the new tree is in place
        if !self.fault("folder.cleanup") {
            lock(&self.aside).remove(&key);
        }
        Ok(after)
    }

    fn settle_inner(&self, target: &FolderTarget) -> Result<Settled, PortFailure> {
        let key = target.folder().0.to_lowercase();
        let mut out = Settled::default();
        let Some(files) = lock(&self.aside).remove(&key) else {
            return Ok(out);
        };
        if self.state_of(target) == TreeState::Absent {
            for (p, b) in files {
                self.disk.put(&p.0, &b);
            }
            out.restored = true;
        } else {
            out.removed = 1;
        }
        Ok(out)
    }
}

/// A digest of every file under a folder: equal digests mean equal trees, bytes included.
pub fn folder_digest(disk: &FakeDisk, folder: &str) -> String {
    let mut h = Sha256::new();
    for (p, b) in disk.files_under(folder) {
        h.update(p.0.as_bytes());
        h.update((b.len() as u64).to_le_bytes());
        h.update(Sha256::digest(&b));
    }
    crate::snapshot::hex(&h.finalize())
}

/// Injects a crash at a point of the folder write: the call unwinds and leaves the state as it was
/// at that point.
pub fn crash_at(spy: &Spy, point: &str) {
    spy.crash(point, 1);
}

/// Injects a failure at a point of the folder write.
pub fn fail_at(spy: &Spy, point: &str) {
    spy.fail(point, 1);
}

const _: Option<Inject> = None;
