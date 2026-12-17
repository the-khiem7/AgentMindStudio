//! `SnapshotPort` for the real filesystem, file side (AMS-D30, AMS-D54, INV-5, INV-32).
//!
//! One snapshot is one directory under the snapshot root: byte-exact copies with opaque names
//! (`e0001.bin`), a manifest written last (so a folder without a manifest is an orphan), copies and
//! manifest read-only, links recorded and not followed, verbatim paths for long targets. Restore
//! reads and verifies hashes before any write. The database half (the index rows) goes through
//! `ams-store`; `entries` hands it the rows of a snapshot in creation order.

use std::collections::{BTreeMap, BTreeSet};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use ams_core::folderports::{TreeSnapshotInfo, TreeSnapshotRequest};
use ams_core::ops::{FileFp, OperationId, SnapshotId, TargetPath};
use ams_core::ports::ModeGate;
use ams_core::retention::plan_prune;
use ams_core::snapshot::{Entry, EntryKind, hex};
use ams_core::tree::{TreeFp, folder_name_ok};
use ams_core::txports::{
    ClockIds, PortFailure, PrunePlan, RetentionPolicy, SnapshotError, SnapshotInfo, SnapshotPort,
    SnapshotRequest, WriteError, WritePort, WriteRequest,
};
use serde_json::json;
use sha2::{Digest, Sha256};
use thiserror::Error;

use crate::fsx::verbatim;
use crate::replace::move_file_ex_noclobber;
use crate::treefs::scan_tree;
use crate::txfs::{
    BLOCK, ERROR_ACCESS_DENIED, ERROR_ALREADY_EXISTS, Kind, clean, hash_reader, open_read, os_code,
    probe,
};

const MANIFEST: &str = "manifest.json";
const MANIFEST_TMP: &str = "manifest.json.tmp";
const KNOWN_GOOD: &str = "known-good";
/// The Win32 code `ERROR_FILE_TOO_LARGE`, reported when a folder passes the package caps.
const ERROR_FILE_TOO_LARGE: i32 = 223;

/// A point of `create` where a test can inject a failure.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SnapPoint {
    /// After the copy of the entry with this ordinal.
    AfterEntry(u64),
    /// After the last copy, before the manifest is written.
    BeforeManifest,
}

/// Test seam: `Some(os error)` fails `create` at the point.
pub type SnapHook = dyn Fn(SnapPoint) -> Option<i32> + Send + Sync;

#[derive(Debug, Clone)]
struct Manifest {
    id: SnapshotId,
    operation: OperationId,
    created: i64,
    entries: Vec<Entry>,
    /// The tree facts of a snapshot made by `create_tree`.
    tree: Option<TreeSnapshotInfo>,
}

impl Manifest {
    fn bytes(&self) -> u64 {
        self.entries
            .iter()
            .filter(|e| e.kind == EntryKind::File)
            .map(|e| e.len)
            .sum()
    }
}

/// The real `SnapshotPort`.
pub struct FileSnapshots {
    root: PathBuf,
    clock: Arc<dyn ClockIds>,
    policy: RetentionPolicy,
    cache: Mutex<Option<Arc<Manifest>>>,
    in_progress: Mutex<BTreeSet<SnapshotId>>,
    hook: Option<Arc<SnapHook>>,
}

impl std::fmt::Debug for FileSnapshots {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FileSnapshots")
            .field("policy", &self.policy)
            .finish_non_exhaustive()
    }
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    match m.lock() {
        Ok(g) => g,
        Err(p) => p.into_inner(),
    }
}

fn io_err(e: &io::Error) -> SnapshotError {
    SnapshotError::Io(os_code(e))
}

fn dir_name(id: SnapshotId) -> String {
    format!("{:016x}", id.0)
}

fn same_target(a: &str, b: &str) -> bool {
    a == b || a.to_lowercase() == b.to_lowercase()
}

fn parse_digest(s: &str) -> Option<[u8; 32]> {
    if s.len() != 64 {
        return None;
    }
    let mut out = [0u8; 32];
    for (i, o) in out.iter_mut().enumerate() {
        *o = u8::from_str_radix(s.get(i * 2..i * 2 + 2)?, 16).ok()?;
    }
    Some(out)
}

impl FileSnapshots {
    /// `root` is the snapshot folder, `$AMS_DATA/snapshots`; it is created on first use.
    pub fn new(
        root: impl Into<PathBuf>,
        clock: Arc<dyn ClockIds>,
        policy: RetentionPolicy,
    ) -> Self {
        Self {
            root: crate::txfs::win(&root.into()),
            clock,
            policy,
            cache: Mutex::new(None),
            in_progress: Mutex::new(BTreeSet::new()),
            hook: None,
        }
    }

    /// Installs the test seam.
    #[must_use]
    pub fn with_hook(
        mut self,
        hook: impl Fn(SnapPoint) -> Option<i32> + Send + Sync + 'static,
    ) -> Self {
        self.hook = Some(Arc::new(hook));
        self
    }

    fn at(&self, point: SnapPoint) -> Result<(), SnapshotError> {
        match self.hook.as_ref().and_then(|h| h(point)) {
            Some(code) => Err(SnapshotError::Io(code)),
            None => Ok(()),
        }
    }

    fn dir_of(&self, id: SnapshotId) -> PathBuf {
        self.root.join(dir_name(id))
    }

    fn manifest(&self, id: SnapshotId) -> Result<Arc<Manifest>, SnapshotError> {
        if let Some(m) = lock(&self.cache).as_ref().filter(|m| m.id == id) {
            return Ok(m.clone());
        }
        let m = Arc::new(self.read_manifest(id)?);
        *lock(&self.cache) = Some(m.clone());
        Ok(m)
    }

    fn read_manifest(&self, id: SnapshotId) -> Result<Manifest, SnapshotError> {
        let dir = self.dir_of(id);
        if std::fs::symlink_metadata(verbatim(&dir)).is_err() {
            return Err(SnapshotError::NotFound);
        }
        let text = std::fs::read_to_string(verbatim(&dir.join(MANIFEST))).map_err(|e| {
            if crate::txfs::is_missing(&e) {
                SnapshotError::Incomplete
            } else {
                io_err(&e)
            }
        })?;
        let v: serde_json::Value =
            serde_json::from_str(&text).map_err(|_| SnapshotError::Corrupt)?;
        let bad = || SnapshotError::Corrupt;
        if v["version"].as_u64() != Some(1) || v["snapshot"].as_u64() != Some(id.0) {
            return Err(bad());
        }
        let mut entries = Vec::new();
        for e in v["entries"].as_array().ok_or_else(bad)? {
            entries.push(Entry {
                key: e["key"].as_str().ok_or_else(bad)?.to_owned(),
                ordinal: e["ordinal"].as_u64().ok_or_else(bad)?,
                token: e["token"].as_str().ok_or_else(bad)?.to_owned(),
                kind: EntryKind::parse(e["kind"].as_str().ok_or_else(bad)?).ok_or_else(bad)?,
                len: e["len"].as_u64().ok_or_else(bad)?,
                digest: parse_digest(e["digest"].as_str().ok_or_else(bad)?).ok_or_else(bad)?,
            });
        }
        // restore order is the ordinal, never the key text (AMS-D54)
        entries.sort_by_key(|e| e.ordinal);
        let tree = match v.get("tree") {
            None | Some(serde_json::Value::Null) => None,
            Some(t) => {
                let strings = |k: &str| -> Result<Vec<String>, SnapshotError> {
                    t[k].as_array()
                        .ok_or_else(bad)?
                        .iter()
                        .map(|s| s.as_str().map(str::to_owned).ok_or_else(bad))
                        .collect()
                };
                Some(TreeSnapshotInfo {
                    folder: TargetPath(t["folder"].as_str().ok_or_else(bad)?.to_owned()),
                    digest: parse_digest(t["digest"].as_str().ok_or_else(bad)?).ok_or_else(bad)?,
                    files: t["files"].as_u64().ok_or_else(bad)?,
                    bytes: t["bytes"].as_u64().ok_or_else(bad)?,
                    links: strings("links")?,
                    rels: strings("rels")?,
                })
            }
        };
        Ok(Manifest {
            id,
            operation: OperationId(v["operation"].as_u64().ok_or_else(bad)?),
            created: v["created"].as_i64().ok_or_else(bad)?,
            entries,
            tree,
        })
    }

    fn info_of(&self, m: &Manifest) -> SnapshotInfo {
        SnapshotInfo {
            id: m.id,
            operation: m.operation,
            created: m.created,
            targets: m
                .entries
                .iter()
                .map(|e| TargetPath(e.token.clone()))
                .collect(),
            bytes: m.bytes(),
            known_good: std::fs::symlink_metadata(verbatim(&self.dir_of(m.id).join(KNOWN_GOOD)))
                .is_ok(),
        }
    }

    /// The index rows of a snapshot, ordered by `ordinal` (AMS-D54), for the store.
    pub fn entries(&self, id: SnapshotId) -> Result<Vec<Entry>, SnapshotError> {
        Ok(self.manifest(id)?.entries.clone())
    }

    /// What a prune would remove now, given the bytes of the snapshot about to be made.
    pub fn prune_plan(&self, incoming_bytes: u64) -> Result<PrunePlan, SnapshotError> {
        let infos = self.list()?;
        Ok(plan_prune(
            &infos,
            self.clock.now(),
            incoming_bytes,
            &self.policy,
        ))
    }

    /// Snapshot folders that have no manifest and are not being written by this process.
    pub fn orphans(&self) -> io::Result<Vec<PathBuf>> {
        let mut v = Vec::new();
        let rd = match std::fs::read_dir(verbatim(&self.root)) {
            Ok(r) => r,
            Err(e) if crate::txfs::is_missing(&e) => return Ok(v),
            Err(e) => return Err(e),
        };
        let busy = lock(&self.in_progress).clone();
        for e in rd {
            let p = e?.path();
            let Some(id) = p
                .file_name()
                .and_then(|n| n.to_str())
                .and_then(|n| u64::from_str_radix(n, 16).ok())
            else {
                continue;
            };
            if p.is_dir() && !p.join(MANIFEST).exists() && !busy.contains(&SnapshotId(id)) {
                v.push(p);
            }
        }
        Ok(v)
    }

    /// Removes the orphans. Returns how many folders went.
    pub fn sweep_orphans(&self) -> io::Result<usize> {
        let o = self.orphans()?;
        for p in &o {
            remove_snapshot_dir(p)?;
        }
        Ok(o.len())
    }

    fn copy_target(
        &self,
        target: &TargetPath,
        key: &str,
        ordinal: u64,
        dir: &Path,
    ) -> Result<Entry, SnapshotError> {
        let path = clean(target).map_err(|e| io_err(&e))?;
        let p = probe(&path).map_err(|e| io_err(&e))?;
        let token = target.0.clone();
        match p.kind {
            Kind::Missing => return Err(SnapshotError::NotFound),
            Kind::Dir => return Err(SnapshotError::Io(crate::txfs::ERROR_DIRECTORY)),
            Kind::File => {}
        }
        if p.linked {
            // recorded, not followed
            return Ok(Entry {
                key: key.to_owned(),
                ordinal,
                token,
                kind: EntryKind::Link,
                len: 0,
                digest: Sha256::digest(b"").into(),
            });
        }
        let mut src = open_read(&path, false).map_err(|e| {
            if crate::txfs::is_missing(&e) {
                SnapshotError::NotFound
            } else {
                io_err(&e)
            }
        })?;
        let dst_path = dir.join(format!("{key}.bin"));
        let mut dst = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(verbatim(&dst_path))
            .map_err(|e| io_err(&e))?;
        let mut h = Sha256::new();
        let mut buf = vec![0u8; BLOCK];
        let mut total = 0u64;
        loop {
            let n = src.read(&mut buf).map_err(|e| io_err(&e))?;
            if n == 0 {
                break;
            }
            h.update(&buf[..n]);
            dst.write_all(&buf[..n]).map_err(|e| io_err(&e))?;
            total += n as u64;
        }
        dst.sync_all().map_err(|e| io_err(&e))?;
        drop(dst);
        set_read_only(&dst_path, true).map_err(|e| io_err(&e))?;
        Ok(Entry {
            key: key.to_owned(),
            ordinal,
            token,
            kind: EntryKind::File,
            len: total,
            digest: h.finalize().into(),
        })
    }

    fn create_inner(
        &self,
        id: SnapshotId,
        dir: &Path,
        req: &SnapshotRequest,
        now: i64,
    ) -> Result<Manifest, SnapshotError> {
        match std::fs::create_dir(verbatim(dir)) {
            Ok(()) => {}
            Err(e) if crate::txfs::is_missing(&e) => {
                std::fs::create_dir_all(verbatim(dir)).map_err(|e| io_err(&e))?;
            }
            Err(e) => return Err(io_err(&e)),
        }
        let mut entries = Vec::new();
        let mut seen = BTreeSet::new();
        for t in &req.targets {
            if !seen.insert(t.0.to_lowercase()) {
                continue;
            }
            let ordinal = entries.len() as u64 + 1;
            let key = format!("e{ordinal:04}");
            entries.push(self.copy_target(t, &key, ordinal, dir)?);
            self.at(SnapPoint::AfterEntry(ordinal))?;
        }
        self.finish(id, dir, req.operation, now, entries, None)
    }

    /// Writes the manifest last and whole: a folder without it is an orphan.
    fn finish(
        &self,
        id: SnapshotId,
        dir: &Path,
        operation: OperationId,
        now: i64,
        entries: Vec<Entry>,
        tree: Option<TreeSnapshotInfo>,
    ) -> Result<Manifest, SnapshotError> {
        self.at(SnapPoint::BeforeManifest)?;
        let m = Manifest {
            id,
            operation,
            created: now,
            entries,
            tree,
        };
        let rows: Vec<_> = m
            .entries
            .iter()
            .map(|e| {
                json!({
                    "key": e.key, "ordinal": e.ordinal, "token": e.token, "kind": e.kind.as_str(),
                    "len": e.len, "algo": "sha256", "digest": hex(&e.digest)
                })
            })
            .collect();
        let mut doc = json!({
            "version": 1, "snapshot": id.0, "operation": operation.0, "created": now,
            "entries": rows
        });
        if let Some(t) = &m.tree {
            doc["tree"] = json!({
                "folder": t.folder.0, "digest": hex(&t.digest), "files": t.files,
                "bytes": t.bytes, "links": t.links, "rels": t.rels
            });
        }
        let text = serde_json::to_string(&doc).map_err(|_| SnapshotError::Corrupt)?;
        let tmp = dir.join(MANIFEST_TMP);
        let mut f = std::fs::File::create(verbatim(&tmp)).map_err(|e| io_err(&e))?;
        f.write_all(text.as_bytes()).map_err(|e| io_err(&e))?;
        f.sync_all().map_err(|e| io_err(&e))?;
        drop(f);
        // the manifest appears last and whole: a folder without it is an orphan
        move_file_ex_noclobber(&verbatim(&tmp), &verbatim(&dir.join(MANIFEST)))
            .map_err(|e| io_err(&e))?;
        set_read_only(&dir.join(MANIFEST), true).map_err(|e| io_err(&e))?;
        Ok(m)
    }

    /// The snapshot of one skill folder: every file one entry named by its full path, every link
    /// recorded and not followed, the manifest last with the tree fingerprint of the copies.
    fn create_tree_inner(
        &self,
        id: SnapshotId,
        dir: &Path,
        req: &TreeSnapshotRequest,
        now: i64,
    ) -> Result<Manifest, SnapshotError> {
        std::fs::create_dir_all(verbatim(dir)).map_err(|e| io_err(&e))?;
        if !folder_name_ok(&req.target.name) {
            return Err(SnapshotError::WrongTarget);
        }
        let folder = clean(&req.target.root)
            .map_err(|e| io_err(&e))?
            .join(&req.target.name);
        let p = probe(&folder).map_err(|e| io_err(&e))?;
        match p.kind {
            Kind::Missing => return Err(SnapshotError::NotFound),
            Kind::File => return Err(SnapshotError::WrongTarget),
            Kind::Dir => {}
        }
        if p.linked {
            // a linked folder is never a source of a snapshot: it is read-only (AMS-D38)
            return Err(SnapshotError::WrongTarget);
        }
        let scan = scan_tree(&folder, &req.caps).map_err(|e| io_err(&e))?;
        if scan.cap.is_some() {
            return Err(SnapshotError::Io(ERROR_FILE_TOO_LARGE));
        }
        let mut entries = Vec::new();
        let mut tree = TreeFp::new();
        let mut rels = Vec::new();
        let mut bytes = 0u64;
        for (rel, _) in scan.tree.iter() {
            let ordinal = entries.len() as u64 + 1;
            let key = format!("e{ordinal:04}");
            let e = self.copy_target(&req.target.file(rel), &key, ordinal, dir)?;
            if e.kind == EntryKind::File {
                tree.insert(
                    rel.clone(),
                    FileFp::Present {
                        len: e.len,
                        sha256: e.digest,
                    },
                );
                bytes += e.len;
                rels.push(rel.clone());
            }
            entries.push(e);
            self.at(SnapPoint::AfterEntry(ordinal))?;
        }
        let mut links = scan.links.clone();
        links.sort();
        for rel in &links {
            let ordinal = entries.len() as u64 + 1;
            entries.push(Entry {
                key: format!("e{ordinal:04}"),
                ordinal,
                token: req.target.file(rel).0,
                kind: EntryKind::Link,
                len: 0,
                digest: Sha256::digest(b"").into(),
            });
        }
        let info = TreeSnapshotInfo {
            folder: req.target.folder(),
            digest: tree.digest(),
            files: tree.len() as u64,
            bytes,
            links,
            rels,
        };
        self.finish(id, dir, req.operation, now, entries, Some(info))
    }

    /// Hashes one entry's copy and compares it with the manifest.
    fn check_entry(&self, id: SnapshotId, e: &Entry) -> Result<(), SnapshotError> {
        let p = self.dir_of(id).join(format!("{}.bin", e.key));
        let f = std::fs::File::open(verbatim(&p)).map_err(|_| SnapshotError::Corrupt)?;
        let (len, d) = hash_reader(f).map_err(|e| io_err(&e))?;
        if len != e.len || d != e.digest {
            return Err(SnapshotError::Corrupt);
        }
        Ok(())
    }

    /// Restores a snapshot through the guarded write path (AMS-D30, INV-32). Every copy is hashed
    /// first and nothing is written if one fails. `current` holds, for each target, the fingerprint
    /// the user was shown; a file that has changed since is not overwritten. A target whose bytes
    /// already equal the copy is left alone. After each write the file is read again and compared
    /// with the manifest.
    pub fn restore(
        &self,
        id: SnapshotId,
        writer: &dyn WritePort,
        current: &[(TargetPath, FileFp)],
    ) -> Result<RestoreReport, RestoreError> {
        let m = self.manifest(id)?;
        for e in m.entries.iter().filter(|e| e.kind == EntryKind::File) {
            self.check_entry(id, e)?;
        }
        let cur: BTreeMap<String, FileFp> = current
            .iter()
            .map(|(t, f)| (t.0.to_lowercase(), *f))
            .collect();
        // every file target must be part of the reviewed restore before the first write
        if m.entries
            .iter()
            .any(|e| e.kind == EntryKind::File && !cur.contains_key(&e.token.to_lowercase()))
        {
            return Err(RestoreError::NotInReview);
        }
        let mut report = RestoreReport::default();
        for e in &m.entries {
            let target = TargetPath(e.token.clone());
            if e.kind == EntryKind::Link {
                report.skipped_links.push(target);
                continue;
            }
            let want = FileFp::Present {
                len: e.len,
                sha256: e.digest,
            };
            let shown = cur
                .get(&e.token.to_lowercase())
                .copied()
                .ok_or(RestoreError::NotInReview)?;
            if shown == want {
                let now = writer.fingerprint(&target).map_err(|f| {
                    RestoreError::Write(match f {
                        PortFailure::NotFound => WriteError::Changed,
                        PortFailure::Locked => WriteError::Locked,
                        PortFailure::Io(c) => WriteError::Io(c),
                        PortFailure::Denied | PortFailure::TooLarge => {
                            WriteError::Io(ERROR_ACCESS_DENIED)
                        }
                    })
                })?;
                if now == want {
                    report.unchanged.push(target);
                    continue;
                }
                return Err(RestoreError::Write(WriteError::Changed));
            }
            let bytes = self.open_entry(id, &target)?;
            let after = writer
                .write(
                    &WriteRequest {
                        target: &target,
                        expected: &shown,
                        bytes: &bytes,
                    },
                    &mut |_| {},
                )
                .map_err(RestoreError::Write)?;
            if after != want {
                return Err(RestoreError::Mismatch);
            }
            report.restored.push(target);
        }
        Ok(report)
    }
}

/// What a restore did.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RestoreReport {
    pub restored: Vec<TargetPath>,
    /// Files that already held the snapshot's bytes.
    pub unchanged: Vec<TargetPath>,
    /// Links recorded in the snapshot, not written.
    pub skipped_links: Vec<TargetPath>,
}

#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum RestoreError {
    #[error("AMS-SNP-010 the snapshot could not be used: {0}")]
    Snapshot(SnapshotError),
    #[error("AMS-SNP-011 a restore write was refused: {0}")]
    Write(WriteError),
    #[error("AMS-SNP-012 a restored file does not match the snapshot")]
    Mismatch,
    #[error("AMS-SNP-013 a target of the snapshot is not part of the reviewed restore")]
    NotInReview,
}

impl From<SnapshotError> for RestoreError {
    fn from(e: SnapshotError) -> Self {
        RestoreError::Snapshot(e)
    }
}

fn set_read_only(p: &Path, ro: bool) -> io::Result<()> {
    let v = verbatim(p);
    let mut perm = std::fs::metadata(&v)?.permissions();
    #[allow(clippy::permissions_set_readonly_false)]
    perm.set_readonly(ro);
    std::fs::set_permissions(&v, perm)
}

/// Removes one snapshot folder: the copies are read-only, so the attribute goes first.
fn remove_snapshot_dir(dir: &Path) -> io::Result<()> {
    let v = verbatim(dir);
    for e in std::fs::read_dir(&v)? {
        let p = e?.path();
        let _ = set_read_only(&p, false);
        std::fs::remove_file(verbatim(&p))?;
    }
    std::fs::remove_dir(&v)
}

/// The newest known-good snapshot of every target: never removed.
fn last_known_good(infos: &[SnapshotInfo]) -> BTreeSet<SnapshotId> {
    let mut best: BTreeMap<String, &SnapshotInfo> = BTreeMap::new();
    for i in infos.iter().filter(|i| i.known_good) {
        for t in &i.targets {
            let k = t.0.to_lowercase();
            if best
                .get(&k)
                .is_none_or(|b| (i.created, i.id) > (b.created, b.id))
            {
                best.insert(k, i);
            }
        }
    }
    best.values().map(|i| i.id).collect()
}

impl SnapshotPort for FileSnapshots {
    fn create(&self, req: &SnapshotRequest) -> Result<SnapshotInfo, SnapshotError> {
        std::fs::create_dir_all(verbatim(&self.root)).map_err(|e| io_err(&e))?;
        let id = SnapshotId(self.clock.next_id());
        let dir = self.dir_of(id);
        lock(&self.in_progress).insert(id);
        let res = self.create_inner(id, &dir, req, self.clock.now());
        lock(&self.in_progress).remove(&id);
        match res {
            Ok(m) => {
                let info = self.info_of(&m);
                *lock(&self.cache) = Some(Arc::new(m));
                Ok(info)
            }
            Err(e) => {
                // a failed copy leaves no folder behind
                let _ = remove_snapshot_dir(&dir);
                Err(e)
            }
        }
    }

    fn verify(&self, id: SnapshotId) -> Result<(), SnapshotError> {
        let m = self.manifest(id)?;
        for e in m.entries.iter().filter(|e| e.kind == EntryKind::File) {
            self.check_entry(id, e)?;
        }
        // a tree snapshot also holds the fingerprint of its files: it must match the copies
        if let Some(t) = &m.tree {
            let mut fp = TreeFp::new();
            let prefix = format!("{}\\", t.folder.0);
            for e in m.entries.iter().filter(|e| e.kind == EntryKind::File) {
                let rel = e
                    .token
                    .get(prefix.len()..)
                    .filter(|_| e.token.to_lowercase().starts_with(&prefix.to_lowercase()))
                    .ok_or(SnapshotError::Corrupt)?;
                fp.insert(
                    rel.replace('\\', "/"),
                    FileFp::Present {
                        len: e.len,
                        sha256: e.digest,
                    },
                );
            }
            if fp.digest() != t.digest || fp.len() as u64 != t.files {
                return Err(SnapshotError::Corrupt);
            }
        }
        Ok(())
    }

    fn create_tree(&self, req: &TreeSnapshotRequest) -> Result<SnapshotInfo, SnapshotError> {
        std::fs::create_dir_all(verbatim(&self.root)).map_err(|e| io_err(&e))?;
        let id = SnapshotId(self.clock.next_id());
        let dir = self.dir_of(id);
        lock(&self.in_progress).insert(id);
        let res = self.create_tree_inner(id, &dir, req, self.clock.now());
        lock(&self.in_progress).remove(&id);
        match res {
            Ok(m) => {
                let info = self.info_of(&m);
                *lock(&self.cache) = Some(Arc::new(m));
                Ok(info)
            }
            Err(e) => {
                // a failed copy leaves no folder behind
                let _ = remove_snapshot_dir(&dir);
                Err(e)
            }
        }
    }

    fn tree_of(&self, id: SnapshotId) -> Result<Option<TreeSnapshotInfo>, SnapshotError> {
        Ok(self.manifest(id)?.tree.clone())
    }

    fn open_entry(&self, id: SnapshotId, target: &TargetPath) -> Result<Vec<u8>, SnapshotError> {
        let m = self.manifest(id)?;
        let e = m
            .entries
            .iter()
            .find(|e| same_target(&e.token, &target.0))
            .ok_or(SnapshotError::WrongTarget)?;
        if e.kind == EntryKind::Link {
            // a link has no copy
            return Err(SnapshotError::Incomplete);
        }
        let p = self.dir_of(id).join(format!("{}.bin", e.key));
        let mut f = std::fs::File::open(verbatim(&p)).map_err(|_| SnapshotError::Corrupt)?;
        let mut v = Vec::with_capacity(usize::try_from(e.len).unwrap_or(0));
        f.read_to_end(&mut v).map_err(|e| io_err(&e))?;
        if v.len() as u64 != e.len || Sha256::digest(&v).as_slice() != e.digest {
            return Err(SnapshotError::Corrupt);
        }
        Ok(v)
    }

    fn list(&self) -> Result<Vec<SnapshotInfo>, SnapshotError> {
        let rd = match std::fs::read_dir(verbatim(&self.root)) {
            Ok(r) => r,
            Err(e) if crate::txfs::is_missing(&e) => return Ok(Vec::new()),
            Err(e) => return Err(io_err(&e)),
        };
        let mut out = Vec::new();
        for e in rd {
            let e = e.map_err(|e| io_err(&e))?;
            let Some(id) = e
                .file_name()
                .to_str()
                .filter(|n| n.len() == 16)
                .and_then(|n| u64::from_str_radix(n, 16).ok())
            else {
                continue;
            };
            // an orphan or a damaged manifest is not a restore point
            if let Ok(m) = self.read_manifest(SnapshotId(id)) {
                out.push(self.info_of(&m));
            }
        }
        out.sort_by_key(|i| (i.created, i.id));
        Ok(out)
    }

    fn mark_known_good(&self, id: SnapshotId) -> Result<(), SnapshotError> {
        self.manifest(id)?;
        let p = self.dir_of(id).join(KNOWN_GOOD);
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(verbatim(&p))
        {
            Ok(_) => Ok(()),
            Err(e) if e.raw_os_error() == Some(ERROR_ALREADY_EXISTS) => Ok(()),
            Err(e) => Err(io_err(&e)),
        }
    }

    fn prune(&self, plan: &PrunePlan) -> Result<u64, SnapshotError> {
        let infos = self.list()?;
        let keep = last_known_good(&infos);
        let by_id: BTreeMap<SnapshotId, &SnapshotInfo> = infos.iter().map(|i| (i.id, i)).collect();
        let mut freed = 0;
        let mut done = BTreeSet::new();
        for id in plan.all() {
            if keep.contains(&id) || !done.insert(id) {
                continue;
            }
            let Some(info) = by_id.get(&id) else {
                continue;
            };
            remove_snapshot_dir(&self.dir_of(id)).map_err(|e| io_err(&e))?;
            freed += info.bytes;
        }
        *lock(&self.cache) = None;
        Ok(freed)
    }

    fn location(&self) -> String {
        "$AMS_DATA/snapshots".to_owned()
    }

    fn policy(&self) -> RetentionPolicy {
        self.policy
    }
}

/// Wraps a `SnapshotPort` and refuses every call that creates, changes, removes or reads a copy
/// while the gate is read-only (AMS-D36). Listing, verifying, the location and the policy pass.
/// The refusal is `SnapshotError::ReadOnly`.
#[derive(Debug, Clone)]
pub struct GatedSnapshots<P> {
    inner: P,
    gate: ModeGate,
}

impl<P> GatedSnapshots<P> {
    pub fn new(inner: P, gate: ModeGate) -> Self {
        Self { inner, gate }
    }

    fn check(&self) -> Result<(), SnapshotError> {
        self.gate
            .check_mutation()
            .map_err(|_| SnapshotError::ReadOnly)
    }
}

impl<P: SnapshotPort> SnapshotPort for GatedSnapshots<P> {
    fn create(&self, req: &SnapshotRequest) -> Result<SnapshotInfo, SnapshotError> {
        self.check()?;
        self.inner.create(req)
    }
    fn verify(&self, id: SnapshotId) -> Result<(), SnapshotError> {
        self.inner.verify(id)
    }
    fn create_tree(&self, req: &TreeSnapshotRequest) -> Result<SnapshotInfo, SnapshotError> {
        self.check()?;
        self.inner.create_tree(req)
    }
    fn tree_of(&self, id: SnapshotId) -> Result<Option<TreeSnapshotInfo>, SnapshotError> {
        self.inner.tree_of(id)
    }
    fn open_entry(&self, id: SnapshotId, target: &TargetPath) -> Result<Vec<u8>, SnapshotError> {
        self.check()?;
        self.inner.open_entry(id, target)
    }
    fn list(&self) -> Result<Vec<SnapshotInfo>, SnapshotError> {
        self.inner.list()
    }
    fn mark_known_good(&self, id: SnapshotId) -> Result<(), SnapshotError> {
        self.check()?;
        self.inner.mark_known_good(id)
    }
    fn prune(&self, plan: &PrunePlan) -> Result<u64, SnapshotError> {
        self.check()?;
        self.inner.prune(plan)
    }
    fn location(&self) -> String {
        self.inner.location()
    }
    fn policy(&self) -> RetentionPolicy {
        self.inner.policy()
    }
}
