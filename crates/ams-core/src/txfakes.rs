//! In-memory fakes of the engine ports, with a call spy and fault injection. They share one
//! `FakeDisk` so a discovery, a write and a snapshot see the same files. Every fake honours the
//! same contract as the real implementation, and the shared test bodies run against both.
//!
//! Fault injection is by named point and call count: `spy.fail("write.replace", 2)` makes the
//! second replace fail; `spy.crash(..)` unwinds with `SimulatedCrash` to model a process that died
//! at that point; `spy.on(..)` runs a closure at that point (an external edit, for example).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicI64, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use ams_adapter_api::model::{
    AdapterId, ObservationSet, ObservedSource, ReadState, ScopeKind, SourceId, SurfaceId,
};
use ams_adapter_api::tokens::EnvSnapshot;
use sha2::{Digest, Sha256};

use crate::folderports::{TreeSnapshotInfo, TreeSnapshotRequest};
use crate::ops::{FileFp, OpState, OperationId, SnapshotId, TargetPath};
use crate::retention::plan_prune;
use crate::txports::{
    AuditRecord, ClockIds, DiscoverPort, DiscoveredFile, Discovery, FileRead, JournalError,
    JournalPort, OperationRecord, PathProgress, PortFailure, PrunePlan, RetentionPolicy,
    SnapshotError, SnapshotInfo, SnapshotPort, SnapshotRequest, TreeRecord, WriteError, WritePort,
    WriteRequest, WriteStage,
};

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    match m.lock() {
        Ok(g) => g,
        Err(p) => p.into_inner(),
    }
}

/// Payload of the unwind that models a process crash.
#[derive(Debug)]
pub struct SimulatedCrash;

/// What an injected fault does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Inject {
    /// The call returns its error.
    Fail,
    /// The call applies its effect and then returns its error (the outcome is in doubt).
    FailAfter,
    /// The process dies at this point: the call unwinds with `SimulatedCrash`.
    Crash,
}

type Hook = Box<dyn FnMut() + Send>;

/// Records every port call in order and injects faults.
#[derive(Default)]
pub struct Spy {
    log: Mutex<Vec<String>>,
    counts: Mutex<BTreeMap<String, u32>>,
    faults: Mutex<Vec<(String, u32, Inject)>>,
    hooks: Mutex<Vec<(String, u32, Hook)>>,
}

impl std::fmt::Debug for Spy {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Spy")
            .field("calls", &lock(&self.log).len())
            .finish()
    }
}

impl Spy {
    pub fn new() -> Arc<Spy> {
        Arc::new(Spy::default())
    }
    /// Fails the `nth` (1-based) call of `point`.
    pub fn fail(&self, point: &str, nth: u32) {
        lock(&self.faults).push((point.to_owned(), nth, Inject::Fail));
    }
    pub fn fail_after(&self, point: &str, nth: u32) {
        lock(&self.faults).push((point.to_owned(), nth, Inject::FailAfter));
    }
    pub fn crash(&self, point: &str, nth: u32) {
        lock(&self.faults).push((point.to_owned(), nth, Inject::Crash));
    }
    /// Runs `f` when the `nth` call of `point` is reached, before the call takes effect.
    pub fn on(&self, point: &str, nth: u32, f: impl FnMut() + Send + 'static) {
        lock(&self.hooks).push((point.to_owned(), nth, Box::new(f)));
    }
    pub fn clear_faults(&self) {
        lock(&self.faults).clear();
        lock(&self.hooks).clear();
    }
    /// The calls so far, in order.
    pub fn calls(&self) -> Vec<String> {
        lock(&self.log).clone()
    }
    pub fn count(&self, point: &str) -> u32 {
        lock(&self.counts).get(point).copied().unwrap_or(0)
    }
    pub fn clear_log(&self) {
        lock(&self.log).clear();
    }
    /// Records the call and returns the injected fault of this call, if any. A crash unwinds here.
    pub fn hit(&self, point: &str) -> Option<Inject> {
        lock(&self.log).push(point.to_owned());
        let n = {
            let mut c = lock(&self.counts);
            let e = c.entry(point.to_owned()).or_insert(0);
            *e += 1;
            *e
        };
        {
            let mut hooks = lock(&self.hooks);
            for (p, nth, f) in hooks.iter_mut() {
                if p == point && *nth == n {
                    f();
                }
            }
        }
        let found = lock(&self.faults)
            .iter()
            .find(|(p, nth, _)| p == point && *nth == n)
            .map(|(_, _, i)| *i);
        if found == Some(Inject::Crash) {
            std::panic::resume_unwind(Box::new(SimulatedCrash));
        }
        found
    }
}

// ---------------------------------------------------------------------------------------- disk

/// Files by resolved path.
#[derive(Debug, Default)]
pub struct FakeDisk {
    files: Mutex<BTreeMap<TargetPath, Vec<u8>>>,
    read_only: Mutex<BTreeSet<TargetPath>>,
    temp_leftovers: AtomicU64,
}

impl FakeDisk {
    pub fn new() -> Arc<FakeDisk> {
        Arc::new(FakeDisk::default())
    }
    pub fn put(&self, path: &str, bytes: &[u8]) {
        lock(&self.files).insert(TargetPath(path.to_owned()), bytes.to_vec());
    }
    pub fn get(&self, path: &str) -> Option<Vec<u8>> {
        lock(&self.files).get(&TargetPath(path.to_owned())).cloned()
    }
    pub fn remove(&self, path: &str) -> Option<Vec<u8>> {
        lock(&self.files).remove(&TargetPath(path.to_owned()))
    }
    /// Every file below `folder` (a path with `\` separators), in path order.
    pub fn files_under(&self, folder: &str) -> Vec<(TargetPath, Vec<u8>)> {
        let prefix = format!("{}\\", folder.trim_end_matches('\\')).to_lowercase();
        lock(&self.files)
            .iter()
            .filter(|(p, _)| p.0.to_lowercase().starts_with(&prefix))
            .map(|(p, b)| (p.clone(), b.clone()))
            .collect()
    }
    pub fn set_read_only(&self, path: &str) {
        lock(&self.read_only).insert(TargetPath(path.to_owned()));
    }
    /// Temporary files left behind by a failed write (must stay zero).
    pub fn leftover_temp_files(&self) -> u64 {
        self.temp_leftovers.load(Ordering::SeqCst)
    }
    /// Digest of every file: equal digests mean equal trees.
    pub fn digest(&self) -> String {
        let g = lock(&self.files);
        let mut h = Sha256::new();
        for (p, b) in g.iter() {
            h.update(p.0.as_bytes());
            h.update((b.len() as u64).to_le_bytes());
            h.update(Sha256::digest(b));
        }
        crate::snapshot::hex(&h.finalize())
    }
}

// ------------------------------------------------------------------------------------ discover

/// One adapter's sources as the fake resolves them.
#[derive(Clone, Debug)]
pub struct FakeSource {
    pub source: SourceId,
    pub path: TargetPath,
    pub display: String,
    pub scope: ScopeKind,
    pub surfaces: Vec<SurfaceId>,
    pub linked: bool,
}

pub struct FakeDiscover {
    pub disk: Arc<FakeDisk>,
    pub spy: Arc<Spy>,
    sources: Mutex<BTreeMap<AdapterId, Vec<FakeSource>>>,
    pub env: EnvSnapshot,
}

impl std::fmt::Debug for FakeDiscover {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("FakeDiscover")
    }
}

impl FakeDiscover {
    pub fn new(disk: Arc<FakeDisk>, spy: Arc<Spy>) -> Self {
        Self {
            disk,
            spy,
            sources: Mutex::new(BTreeMap::new()),
            env: EnvSnapshot::new(
                Some(r"C:\Users\test"),
                Some(r"C:\Users\test\AppData\Roaming"),
                &[],
            ),
        }
    }
    /// Replaces the declaration of the same source id (or adds it).
    pub fn redeclare(&self, adapter: &str, s: FakeSource) {
        let mut g = lock(&self.sources);
        let list = g.entry(AdapterId(adapter.to_owned())).or_default();
        list.retain(|x| x.source != s.source);
        list.push(s);
    }
    pub fn declare(&self, adapter: &str, s: FakeSource) {
        lock(&self.sources)
            .entry(AdapterId(adapter.to_owned()))
            .or_default()
            .push(s);
    }
}

impl DiscoverPort for FakeDiscover {
    fn discover(&self, adapter: &AdapterId) -> Result<Discovery, PortFailure> {
        if self.spy.hit("discover") == Some(Inject::Fail) {
            return Err(PortFailure::Io(5));
        }
        let sources = lock(&self.sources)
            .get(adapter)
            .cloned()
            .unwrap_or_default();
        let mut obs = Vec::new();
        let mut files = Vec::new();
        for s in sources {
            match self.disk.get(&s.path.0) {
                Some(b) => {
                    let sha: [u8; 32] = Sha256::digest(&b).into();
                    let mut o = ObservedSource::present(s.source.clone(), b, sha);
                    o.linked = s.linked;
                    obs.push(o);
                }
                None => obs.push(ObservedSource::absent(
                    s.source.clone(),
                    ReadState::NotFound,
                )),
            }
            files.push(DiscoveredFile {
                source: s.source,
                path: s.path,
                display: s.display,
                scope: s.scope,
                linked: s.linked,
                surfaces: s.surfaces,
            });
        }
        Ok(Discovery {
            obs: ObservationSet {
                sources: obs,
                env: self.env.clone(),
            },
            files,
        })
    }
}

// ------------------------------------------------------------------------------------- writing

#[derive(Debug)]
pub struct FakeWrite {
    pub disk: Arc<FakeDisk>,
    pub spy: Arc<Spy>,
}

impl FakeWrite {
    pub fn new(disk: Arc<FakeDisk>, spy: Arc<Spy>) -> Self {
        Self { disk, spy }
    }
}

impl WritePort for FakeWrite {
    fn fingerprint(&self, target: &TargetPath) -> Result<FileFp, PortFailure> {
        if self.spy.hit("fingerprint") == Some(Inject::Fail) {
            return Err(PortFailure::Io(5));
        }
        Ok(self
            .disk
            .get(&target.0)
            .map_or(FileFp::Absent, |b| FileFp::of(&b)))
    }

    fn read(&self, target: &TargetPath, max: usize) -> Result<FileRead, PortFailure> {
        if self.spy.hit("read") == Some(Inject::Fail) {
            return Err(PortFailure::Io(5));
        }
        let b = self.disk.get(&target.0).ok_or(PortFailure::NotFound)?;
        if b.len() > max {
            return Err(PortFailure::TooLarge);
        }
        Ok(FileRead {
            fp: FileFp::of(&b),
            bytes: b,
            linked: false,
        })
    }

    fn write(
        &self,
        req: &WriteRequest<'_>,
        stage: &mut dyn FnMut(WriteStage),
    ) -> Result<FileFp, WriteError> {
        let fail = |p: &str, spy: &Spy| spy.hit(p).is_some_and(|i| i != Inject::FailAfter);
        if self.spy.hit("write") == Some(Inject::Fail) {
            return Err(WriteError::Io(5));
        }
        if lock(&self.disk.read_only).contains(req.target) {
            return Err(WriteError::ReadOnly);
        }
        if fail("write.lock", &self.spy) {
            return Err(WriteError::Locked);
        }
        stage(WriteStage::Locked);
        // the recheck under the lock, immediately before the replace (a hook may edit the file here)
        if self.spy.hit("write.recheck").is_some() {
            return Err(WriteError::Io(5));
        }
        let current = self
            .disk
            .get(&req.target.0)
            .map_or(FileFp::Absent, |b| FileFp::of(&b));
        if &current != req.expected || *req.expected == FileFp::Absent {
            return Err(WriteError::Changed);
        }
        stage(WriteStage::Rechecked);
        if fail("write.temp", &self.spy) {
            return Err(WriteError::Io(112));
        }
        stage(WriteStage::TempWritten);
        if fail("write.flush", &self.spy) {
            // the temporary file is removed on every outcome
            return Err(WriteError::Io(5));
        }
        stage(WriteStage::Flushed);
        let replace = self.spy.hit("write.replace");
        if replace == Some(Inject::Fail) {
            return Err(WriteError::Io(5));
        }
        lock(&self.disk.files).insert(req.target.clone(), req.bytes.to_vec());
        stage(WriteStage::Replaced);
        if replace == Some(Inject::FailAfter) {
            // the replace happened and the caller was told it failed
            return Err(WriteError::Io(1117));
        }
        Ok(FileFp::of(req.bytes))
    }
}

// -------------------------------------------------------------------------------------- snapshot

#[derive(Debug, Clone)]
struct StoredSnapshot {
    info: SnapshotInfo,
    entries: BTreeMap<TargetPath, (Vec<u8>, [u8; 32])>,
    tree: Option<TreeSnapshotInfo>,
}

#[derive(Debug)]
pub struct FakeSnapshots {
    disk: Arc<FakeDisk>,
    spy: Arc<Spy>,
    clock: Arc<FakeClock>,
    store: Mutex<BTreeMap<SnapshotId, StoredSnapshot>>,
    policy: RetentionPolicy,
    /// Added to the size of every snapshot (to exercise the cap without large buffers).
    size_bias: AtomicU64,
}

impl FakeSnapshots {
    pub fn new(disk: Arc<FakeDisk>, spy: Arc<Spy>, clock: Arc<FakeClock>) -> Self {
        Self {
            disk,
            spy,
            clock,
            store: Mutex::new(BTreeMap::new()),
            policy: RetentionPolicy::default(),
            size_bias: AtomicU64::new(0),
        }
    }
    #[must_use]
    pub fn with_policy(mut self, policy: RetentionPolicy) -> Self {
        self.policy = policy;
        self
    }
    /// Makes every new snapshot count `bytes` more than its content.
    pub fn set_size_bias(&self, bytes: u64) {
        self.size_bias.store(bytes, Ordering::SeqCst);
    }
    /// Inserts an index entry for a snapshot made earlier (retention tests).
    pub fn insert_old(&self, info: SnapshotInfo, entries: &[(&str, &[u8])]) {
        let entries = entries
            .iter()
            .map(|(p, b)| {
                (
                    TargetPath((*p).to_owned()),
                    (b.to_vec(), Sha256::digest(b).into()),
                )
            })
            .collect();
        lock(&self.store).insert(
            info.id,
            StoredSnapshot {
                info,
                entries,
                tree: None,
            },
        );
    }
    /// Alters the stored copy so `verify` fails (integrity test).
    pub fn corrupt(&self, id: SnapshotId) {
        if let Some(s) = lock(&self.store).get_mut(&id) {
            for (b, _) in s.entries.values_mut() {
                b.push(b'!');
            }
        }
    }
    pub fn ids(&self) -> Vec<SnapshotId> {
        lock(&self.store).keys().copied().collect()
    }
    pub fn info(&self, id: SnapshotId) -> Option<SnapshotInfo> {
        lock(&self.store).get(&id).map(|s| s.info.clone())
    }
}

impl SnapshotPort for FakeSnapshots {
    fn create(&self, req: &SnapshotRequest) -> Result<SnapshotInfo, SnapshotError> {
        if self.spy.hit("snapshot.create").is_some() {
            return Err(SnapshotError::Io(5));
        }
        let mut entries = BTreeMap::new();
        let mut bytes = self.size_bias.load(Ordering::SeqCst);
        for t in &req.targets {
            let b = self.disk.get(&t.0).ok_or(SnapshotError::NotFound)?;
            bytes += b.len() as u64;
            let d: [u8; 32] = Sha256::digest(&b).into();
            entries.insert(t.clone(), (b, d));
        }
        let id = SnapshotId(self.clock.next_id());
        let info = SnapshotInfo {
            id,
            operation: req.operation,
            created: self.clock.now(),
            targets: req.targets.clone(),
            bytes,
            known_good: false,
        };
        lock(&self.store).insert(
            id,
            StoredSnapshot {
                info: info.clone(),
                entries,
                tree: None,
            },
        );
        Ok(info)
    }

    fn create_tree(&self, req: &TreeSnapshotRequest) -> Result<SnapshotInfo, SnapshotError> {
        if self.spy.hit("snapshot.create_tree").is_some() {
            return Err(SnapshotError::Io(5));
        }
        let folder = req.target.folder();
        let mut entries = BTreeMap::new();
        let mut tree = crate::tree::TreeFp::new();
        let mut rels = Vec::new();
        let mut bytes = self.size_bias.load(Ordering::SeqCst);
        for (p, b) in self.disk.files_under(&folder.0) {
            let Some(rel) = req.target.rel_of(&p) else {
                continue;
            };
            bytes += b.len() as u64;
            tree.insert(rel.clone(), FileFp::of(&b));
            rels.push(rel);
            let d: [u8; 32] = Sha256::digest(&b).into();
            entries.insert(p, (b, d));
        }
        let id = SnapshotId(self.clock.next_id());
        let info = SnapshotInfo {
            id,
            operation: req.operation,
            created: self.clock.now(),
            targets: entries.keys().cloned().collect(),
            bytes,
            known_good: false,
        };
        lock(&self.store).insert(
            id,
            StoredSnapshot {
                info: info.clone(),
                entries,
                tree: Some(TreeSnapshotInfo {
                    folder,
                    digest: tree.digest(),
                    files: tree.len() as u64,
                    bytes,
                    links: Vec::new(),
                    rels,
                }),
            },
        );
        Ok(info)
    }

    fn tree_of(&self, id: SnapshotId) -> Result<Option<TreeSnapshotInfo>, SnapshotError> {
        Ok(lock(&self.store)
            .get(&id)
            .ok_or(SnapshotError::NotFound)?
            .tree
            .clone())
    }

    fn verify(&self, id: SnapshotId) -> Result<(), SnapshotError> {
        if self.spy.hit("snapshot.verify").is_some() {
            return Err(SnapshotError::Corrupt);
        }
        let g = lock(&self.store);
        let s = g.get(&id).ok_or(SnapshotError::NotFound)?;
        for (b, d) in s.entries.values() {
            let now: [u8; 32] = Sha256::digest(b).into();
            if &now != d {
                return Err(SnapshotError::Corrupt);
            }
        }
        Ok(())
    }

    fn open_entry(&self, id: SnapshotId, target: &TargetPath) -> Result<Vec<u8>, SnapshotError> {
        if self.spy.hit("snapshot.open").is_some() {
            return Err(SnapshotError::Io(5));
        }
        let g = lock(&self.store);
        let s = g.get(&id).ok_or(SnapshotError::NotFound)?;
        let (b, d) = s.entries.get(target).ok_or(SnapshotError::WrongTarget)?;
        let now: [u8; 32] = Sha256::digest(b).into();
        if &now != d {
            return Err(SnapshotError::Corrupt);
        }
        Ok(b.clone())
    }

    fn list(&self) -> Result<Vec<SnapshotInfo>, SnapshotError> {
        Ok(lock(&self.store).values().map(|s| s.info.clone()).collect())
    }

    fn mark_known_good(&self, id: SnapshotId) -> Result<(), SnapshotError> {
        let mut g = lock(&self.store);
        let s = g.get_mut(&id).ok_or(SnapshotError::NotFound)?;
        s.info.known_good = true;
        Ok(())
    }

    fn prune(&self, plan: &PrunePlan) -> Result<u64, SnapshotError> {
        if self.spy.hit("snapshot.prune").is_some() {
            return Err(SnapshotError::Io(5));
        }
        let mut g = lock(&self.store);
        let mut freed = 0;
        for id in plan.all() {
            if let Some(s) = g.remove(&id) {
                freed += s.info.bytes;
            }
        }
        Ok(freed)
    }

    fn location(&self) -> String {
        "$AMS_DATA/snapshots".to_owned()
    }

    fn policy(&self) -> RetentionPolicy {
        self.policy
    }
}

impl FakeSnapshots {
    /// The prune plan the engine would compute now.
    pub fn plan(&self, incoming: u64) -> PrunePlan {
        let infos = self.list().unwrap_or_default();
        plan_prune(&infos, self.clock.now(), incoming, &self.policy)
    }
}

// -------------------------------------------------------------------------------------- journal

#[derive(Debug, Default)]
pub struct FakeJournal {
    ops: Mutex<BTreeMap<OperationId, OperationRecord>>,
    audits: Mutex<Vec<AuditRecord>>,
    trees: Mutex<BTreeMap<OperationId, TreeRecord>>,
    pub spy: Option<Arc<Spy>>,
}

impl FakeJournal {
    pub fn new(spy: Arc<Spy>) -> Self {
        Self {
            ops: Mutex::new(BTreeMap::new()),
            audits: Mutex::new(Vec::new()),
            trees: Mutex::new(BTreeMap::new()),
            spy: Some(spy),
        }
    }
    fn hit(&self, p: &str) -> Result<(), JournalError> {
        match self.spy.as_ref().and_then(|s| s.hit(p)) {
            Some(_) => Err(JournalError::Io(5)),
            None => Ok(()),
        }
    }
    pub fn audits(&self) -> Vec<AuditRecord> {
        lock(&self.audits).clone()
    }
    pub fn records(&self) -> Vec<OperationRecord> {
        lock(&self.ops).values().cloned().collect()
    }
}

impl JournalPort for FakeJournal {
    fn begin(&self, record: OperationRecord) -> Result<(), JournalError> {
        self.hit("journal.begin")?;
        lock(&self.ops).insert(record.id, record);
        Ok(())
    }

    fn transition(
        &self,
        op: OperationId,
        to: OpState,
        code: Option<&str>,
    ) -> Result<(), JournalError> {
        self.hit("journal.transition")?;
        let mut g = lock(&self.ops);
        let r = g.get_mut(&op).ok_or(JournalError::Unknown)?;
        if !r.state.can_go(to) {
            return Err(JournalError::IllegalTransition { from: r.state, to });
        }
        if to == OpState::Recovering {
            r.attempts += 1;
        }
        r.state = to;
        if let Some(c) = code {
            r.code = Some(c.to_owned());
        }
        Ok(())
    }

    fn set_snapshot(&self, op: OperationId, snapshot: SnapshotId) -> Result<(), JournalError> {
        self.hit("journal.snapshot")?;
        lock(&self.ops)
            .get_mut(&op)
            .ok_or(JournalError::Unknown)?
            .snapshot = Some(snapshot);
        Ok(())
    }

    fn set_after(&self, op: OperationId, index: usize, after: FileFp) -> Result<(), JournalError> {
        let mut g = lock(&self.ops);
        let r = g.get_mut(&op).ok_or(JournalError::Unknown)?;
        r.paths.get_mut(index).ok_or(JournalError::Unknown)?.after = after;
        Ok(())
    }

    fn set_progress(
        &self,
        op: OperationId,
        index: usize,
        progress: PathProgress,
    ) -> Result<(), JournalError> {
        self.hit("journal.progress")?;
        let mut g = lock(&self.ops);
        let r = g.get_mut(&op).ok_or(JournalError::Unknown)?;
        r.paths
            .get_mut(index)
            .ok_or(JournalError::Unknown)?
            .progress = progress;
        Ok(())
    }

    fn set_tree(&self, op: OperationId, tree: TreeRecord) -> Result<(), JournalError> {
        self.hit("journal.tree")?;
        if !lock(&self.ops).contains_key(&op) {
            return Err(JournalError::Unknown);
        }
        lock(&self.trees).insert(op, tree);
        Ok(())
    }

    fn tree(&self, op: OperationId) -> Result<Option<TreeRecord>, JournalError> {
        Ok(lock(&self.trees).get(&op).cloned())
    }

    fn load(&self, op: OperationId) -> Result<OperationRecord, JournalError> {
        lock(&self.ops)
            .get(&op)
            .cloned()
            .ok_or(JournalError::Unknown)
    }

    fn open_operations(&self) -> Result<Vec<OperationRecord>, JournalError> {
        Ok(lock(&self.ops)
            .values()
            .filter(|r| !r.state.is_terminal())
            .cloned()
            .collect())
    }

    fn audit(&self, record: AuditRecord) -> Result<(), JournalError> {
        self.hit("journal.audit")?;
        // the same rule as the database journal: a stored code has the `AMS-XXX-NNN` shape
        let code_shape = |c: &str| {
            let b = c.as_bytes();
            b.len() == 11
                && b.starts_with(b"AMS-")
                && b[4..7].iter().all(u8::is_ascii_uppercase)
                && b[7] == b'-'
                && b[8..].iter().all(u8::is_ascii_digit)
        };
        if !record.codes.iter().all(|c| code_shape(c)) {
            return Err(JournalError::Io(22));
        }
        lock(&self.audits).push(record);
        Ok(())
    }

    fn history(&self) -> Result<Vec<(OperationRecord, Option<AuditRecord>)>, JournalError> {
        let audits = lock(&self.audits).clone();
        let mut out: Vec<_> = lock(&self.ops)
            .values()
            .map(|r| {
                let a = audits.iter().rev().find(|a| a.operation == r.id).cloned();
                (r.clone(), a)
            })
            .collect();
        out.sort_by_key(|(r, _)| std::cmp::Reverse((r.created, r.id)));
        Ok(out)
    }
}

// ----------------------------------------------------------------------------------- clock, ids

/// A clock that moves one second per read and ids that count up.
#[derive(Debug)]
pub struct FakeClock {
    now: AtomicI64,
    next: AtomicU64,
    seed: AtomicU64,
}

impl FakeClock {
    pub fn new(start: i64) -> Arc<FakeClock> {
        Arc::new(FakeClock {
            now: AtomicI64::new(start),
            next: AtomicU64::new(1),
            seed: AtomicU64::new(0x9E37_79B9_7F4A_7C15),
        })
    }
    pub fn advance(&self, secs: i64) {
        self.now.fetch_add(secs, Ordering::SeqCst);
    }
}

impl ClockIds for FakeClock {
    fn now(&self) -> i64 {
        self.now.fetch_add(1, Ordering::SeqCst)
    }
    fn next_id(&self) -> u64 {
        self.next.fetch_add(1, Ordering::SeqCst)
    }
    fn mint_token(&self) -> u128 {
        // splitmix64 twice: distinct, never 0, no pattern a test could guess by counting
        let next = || {
            let z = self
                .seed
                .fetch_add(0x9E37_79B9_7F4A_7C15, Ordering::SeqCst)
                .wrapping_add(0x9E37_79B9_7F4A_7C15);
            let z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            let z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
            z ^ (z >> 31)
        };
        let hi = u128::from(next());
        let lo = u128::from(next());
        ((hi << 64) | lo) | 1
    }
}

impl ClockIds for Arc<FakeClock> {
    fn now(&self) -> i64 {
        (**self).now()
    }
    fn next_id(&self) -> u64 {
        (**self).next_id()
    }
    fn mint_token(&self) -> u128 {
        (**self).mint_token()
    }
}

/// Everything the engine tests need, wired together.
#[derive(Debug)]
pub struct Rig {
    pub disk: Arc<FakeDisk>,
    pub spy: Arc<Spy>,
    pub clock: Arc<FakeClock>,
    pub discover: Arc<FakeDiscover>,
    pub write: Arc<FakeWrite>,
    pub snapshots: Arc<FakeSnapshots>,
    pub journal: Arc<FakeJournal>,
}

impl Rig {
    pub fn new() -> Self {
        Self::with_policy(RetentionPolicy::default())
    }

    pub fn with_policy(policy: RetentionPolicy) -> Self {
        let disk = FakeDisk::new();
        let spy = Spy::new();
        let clock = FakeClock::new(1_800_000_000);
        Rig {
            discover: Arc::new(FakeDiscover::new(disk.clone(), spy.clone())),
            write: Arc::new(FakeWrite::new(disk.clone(), spy.clone())),
            snapshots: Arc::new(
                FakeSnapshots::new(disk.clone(), spy.clone(), clock.clone()).with_policy(policy),
            ),
            journal: Arc::new(FakeJournal::new(spy.clone())),
            disk,
            spy,
            clock,
        }
    }

    /// The engine ports over these fakes. A rig made again from the same disk, journal and
    /// snapshots models a restart after a crash.
    pub fn ports(&self) -> crate::engine::Ports {
        crate::engine::Ports {
            discover: self.discover.clone(),
            write: self.write.clone(),
            snapshots: self.snapshots.clone(),
            journal: self.journal.clone(),
            clock: self.clock.clone(),
        }
    }
}

impl Default for Rig {
    fn default() -> Self {
        Self::new()
    }
}

impl crate::plan::StageObserver for Spy {
    fn stage(&self, stage: crate::plan::Stage) {
        lock(&self.log).push(format!("stage:{stage:?}"));
    }
}
