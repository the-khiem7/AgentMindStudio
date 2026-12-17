//! Ports of the mutation engine (AMS-D48): discovery of the files an adapter reads, the guarded
//! write, the snapshot store and the operation journal with its audit trail. The traits and their
//! in-memory fakes (`txfakes`) live here; the Windows file implementations come from `ams-platform`
//! and the database implementations from `ams-store`. A port never sees a secret value as such: the
//! bytes it carries are client files, and no error, record or log line of a port holds them.
//!
//! Every error is a closed enum with a stable `AMS-<LAYER>-<NNN>` code and no free text (INV-13).

/// Adapter and source identifiers used in journal records, re-exported so the store can name
/// them without depending on the adapter contract crate.
pub use ams_adapter_api::model::{AdapterId, SourceId};
use ams_adapter_api::model::{ObservationSet, ScopeKind, SurfaceId};
use thiserror::Error;

use crate::folderports::{TreeSnapshotInfo, TreeSnapshotRequest};
use crate::ops::{FileFp, OpState, OperationId, PlanId, PlanKind, SnapshotId, TargetPath};

// ------------------------------------------------------------------------------------ clock, ids

/// Time and identifiers are injected: the core reads no clock and draws no random number.
pub trait ClockIds: Send + Sync {
    /// Seconds since the Unix epoch.
    fn now(&self) -> i64;
    /// A fresh identifier, never reused.
    fn next_id(&self) -> u64;
    /// A fresh confirm token. The real implementation draws from the operating system.
    fn mint_token(&self) -> u128;
}

// -------------------------------------------------------------------------------------- discover

/// One plain file that an adapter source resolved to.
#[derive(Clone, Debug)]
pub struct DiscoveredFile {
    pub source: SourceId,
    pub path: TargetPath,
    /// Tokenized path for display, such as `$CODEX_HOME/config.toml`.
    pub display: String,
    pub scope: ScopeKind,
    /// The file or a folder above it is a link or reparse point: never written (AMS-D38).
    pub linked: bool,
    /// Every surface that reads the file (INV-12, INV-36).
    pub surfaces: Vec<SurfaceId>,
}

/// What discovery found for one adapter: the observations the adapter reads, with fingerprints
/// computed by core, and the file each plain-file source resolved to.
#[derive(Clone, Debug)]
pub struct Discovery {
    pub obs: ObservationSet,
    pub files: Vec<DiscoveredFile>,
}

impl Discovery {
    pub fn file(&self, source: &SourceId) -> Option<&DiscoveredFile> {
        self.files.iter().find(|f| &f.source == source)
    }
}

/// Step 1 of the pipeline: resolve the adapter's sources and read them under the bounded-read
/// rules (INV-23 to INV-25). Read-only.
pub trait DiscoverPort: Send + Sync {
    fn discover(&self, adapter: &AdapterId) -> Result<Discovery, PortFailure>;
}

/// A port failure with no payload: a code, not a message.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
pub enum PortFailure {
    #[error("AMS-PRT-001 the path is not available")]
    NotFound,
    #[error("AMS-PRT-002 access to the path was refused")]
    Denied,
    #[error("AMS-PRT-003 another holder has the file locked")]
    Locked,
    #[error("AMS-PRT-004 the input or output failed (os error {0})")]
    Io(i32),
    #[error("AMS-PRT-005 the file is too large")]
    TooLarge,
}

// ----------------------------------------------------------------------------------- write port

/// The result of reading one file for rollback and verification.
#[derive(Clone, Debug)]
pub struct FileRead {
    pub bytes: Vec<u8>,
    pub fp: FileFp,
    pub linked: bool,
}

/// One guarded replace.
#[derive(Debug)]
pub struct WriteRequest<'a> {
    pub target: &'a TargetPath,
    /// The fingerprint the file must still have; the port rechecks it under the lock immediately
    /// before the replace (INV-26). `Absent` is not accepted: AMS creates no client file.
    pub expected: &'a FileFp,
    pub bytes: &'a [u8],
}

/// Per-path progress inside one write, in order (sourcecode 2, INV-26).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum WriteStage {
    Locked,
    Rechecked,
    TempWritten,
    Flushed,
    Replaced,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
pub enum WriteError {
    #[error("AMS-PRT-010 the file is locked by another holder")]
    Locked,
    /// The fingerprint at replace time differs from the one the plan holds. Nothing was written.
    #[error("AMS-PRT-011 the file changed after the plan was made")]
    Changed,
    #[error("AMS-PRT-012 the file is a link or reparse point")]
    Linked,
    #[error("AMS-PRT-013 the file is read-only")]
    ReadOnly,
    #[error("AMS-PRT-014 the file is too large")]
    TooLarge,
    #[error("AMS-PRT-015 the write failed (os error {0})")]
    Io(i32),
}

/// Step "atomic write" of the pipeline. Same-root, same-directory temporary file, flush, atomic
/// replace, temporary file removed on every outcome (AMS-D35).
pub trait WritePort: Send + Sync {
    /// Current fingerprint of the file (`Absent` when it does not exist).
    fn fingerprint(&self, target: &TargetPath) -> Result<FileFp, PortFailure>;
    /// Bytes and fingerprint of the file, at most `max` bytes.
    fn read(&self, target: &TargetPath, max: usize) -> Result<FileRead, PortFailure>;
    /// Locks, rechecks `expected`, writes a same-directory temporary file, flushes, replaces
    /// atomically and returns the new fingerprint. `stage` is called as each step completes.
    fn write(
        &self,
        req: &WriteRequest<'_>,
        stage: &mut dyn FnMut(WriteStage),
    ) -> Result<FileFp, WriteError>;
}

// -------------------------------------------------------------------------------- snapshot port

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SnapshotRequest {
    pub operation: OperationId,
    /// Existing files only; the engine never snapshots an absent file.
    pub targets: Vec<TargetPath>,
}

/// One snapshot as the index knows it. No bytes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SnapshotInfo {
    pub id: SnapshotId,
    pub operation: OperationId,
    pub created: i64,
    pub targets: Vec<TargetPath>,
    /// Total bytes of the copies.
    pub bytes: u64,
    /// Set after the operation was verified: a restore point that is known to be good (AMS-D30).
    pub known_good: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum SnapshotError {
    #[error("AMS-SNP-001 the snapshot is incomplete")]
    Incomplete,
    #[error("AMS-SNP-002 the snapshot failed verification")]
    Corrupt,
    #[error("AMS-SNP-003 the snapshot belongs to another target")]
    WrongTarget,
    #[error("AMS-SNP-004 the snapshot does not exist")]
    NotFound,
    #[error("AMS-SNP-005 the snapshot store failed (os error {0})")]
    Io(i32),
    /// The mode is read-only: the store refused the call before touching anything.
    #[error("AMS-SNP-006 the mode is read-only")]
    ReadOnly,
}

/// Retention numbers (AMS-D30, amended with the total cap).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RetentionPolicy {
    /// Every snapshot younger than this stays.
    pub keep_days: u32,
    /// At least this many snapshots stay per target.
    pub keep_last: u32,
    /// Total bytes of all snapshots.
    pub cap_bytes: u64,
    /// When the cap would be passed, this many per target stay (the oldest beyond them go).
    pub cap_keep_last: u32,
}

impl Default for RetentionPolicy {
    fn default() -> Self {
        Self {
            keep_days: 30,
            keep_last: 20,
            cap_bytes: 5 * 1024 * 1024 * 1024,
            cap_keep_last: 3,
        }
    }
}

/// What a prune would remove. Computed before apply and shown in the review.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PrunePlan {
    /// Removed by the age and count rule (older than `keep_days` and beyond `keep_last`).
    pub by_age: Vec<SnapshotId>,
    /// Removed by the cap rule (oldest beyond `cap_keep_last` per target).
    pub by_cap: Vec<SnapshotId>,
    pub freed_bytes: u64,
    /// Bytes held now.
    pub total_bytes: u64,
    /// Bytes of the snapshot about to be made.
    pub incoming_bytes: u64,
    /// Without any prune, the new snapshot would pass the cap.
    pub would_pass_cap: bool,
    /// Even after the prune, the total including the new snapshot passes the cap.
    pub still_over_cap: bool,
}

impl PrunePlan {
    pub fn snapshot_count(&self) -> usize {
        self.by_age.len() + self.by_cap.len()
    }
    pub fn all(&self) -> impl Iterator<Item = SnapshotId> + '_ {
        self.by_age.iter().chain(self.by_cap.iter()).copied()
    }
}

/// Snapshot store (INV-5, INV-32). Copies are byte exact and read-only; restore reads verified
/// bytes through `open_entry` and the engine writes them through the `WritePort`, so rollback has
/// the same guarded write path as every other write.
pub trait SnapshotPort: Send + Sync {
    /// Copies every target, writes the manifest last and indexes it.
    fn create(&self, req: &SnapshotRequest) -> Result<SnapshotInfo, SnapshotError>;
    /// Re-reads every copy and compares it with the manifest and the index.
    fn verify(&self, id: SnapshotId) -> Result<(), SnapshotError>;
    /// The verified bytes of one target in a snapshot.
    fn open_entry(&self, id: SnapshotId, target: &TargetPath) -> Result<Vec<u8>, SnapshotError>;
    fn list(&self) -> Result<Vec<SnapshotInfo>, SnapshotError>;
    fn mark_known_good(&self, id: SnapshotId) -> Result<(), SnapshotError>;
    /// Removes the snapshots of the plan. Returns the bytes freed.
    fn prune(&self, plan: &PrunePlan) -> Result<u64, SnapshotError>;
    /// Where snapshots live, as display text (`$AMS_DATA/snapshots`); no resolved user path.
    fn location(&self) -> String;
    /// The retention numbers this store applies.
    fn policy(&self) -> RetentionPolicy {
        RetentionPolicy::default()
    }

    /// Snapshot of one skill folder: every file is one entry named by its full path (so
    /// `open_entry` reads it back), a link inside is recorded and never followed, the manifest is
    /// written last and carries the tree fingerprint. A store without folder support refuses with
    /// `SnapshotError::Io(50)` (not supported).
    fn create_tree(&self, _req: &TreeSnapshotRequest) -> Result<SnapshotInfo, SnapshotError> {
        Err(SnapshotError::Io(ERROR_NOT_SUPPORTED))
    }

    /// The tree facts of a snapshot made by `create_tree`; `None` for a file snapshot.
    fn tree_of(&self, _id: SnapshotId) -> Result<Option<TreeSnapshotInfo>, SnapshotError> {
        Ok(None)
    }
}

/// The Win32 code `ERROR_NOT_SUPPORTED`, reported by a port that lacks a folder method.
pub const ERROR_NOT_SUPPORTED: i32 = 50;

// ---------------------------------------------------------------------------------------- journal

/// Per-path progress of a multi-file operation (INV-5, sourcecode 2).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum PathProgress {
    Pending,
    Snapshotted,
    Written,
    Verified,
    RolledBack,
    RollbackFailed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PathRecord {
    pub target: TargetPath,
    pub adapter: AdapterId,
    pub source: SourceId,
    pub display: String,
    pub before: FileFp,
    pub after: FileFp,
    pub progress: PathProgress,
}

/// The tree fingerprints of a folder operation: one record per operation, next to one path row per
/// file. Hashes and counts only: no file name beyond the folder path, no content.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TreeRecord {
    /// The folder, as `FolderTarget::folder` names it.
    pub folder: TargetPath,
    /// The folder name below the skill root.
    pub name: String,
    pub adapter: AdapterId,
    pub source: SourceId,
    /// Tree fingerprint before; `None` when the folder did not exist.
    pub before: Option<[u8; 32]>,
    /// Tree fingerprint planned; `None` when the plan removes the folder.
    pub after: Option<[u8; 32]>,
    pub before_files: u64,
    pub after_files: u64,
}

/// One operation as the journal holds it. Hashes, states and codes only: no file content, no
/// exception text (INV-31).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OperationRecord {
    pub id: OperationId,
    pub plan: PlanId,
    pub kind: PlanKind,
    pub state: OpState,
    /// Increments each time recovery starts.
    pub attempts: u32,
    pub paths: Vec<PathRecord>,
    pub snapshot: Option<SnapshotId>,
    /// Stable code of the cause, such as `AMS-ENG-005`.
    pub code: Option<String>,
    /// The operation whose snapshot this one restores. Both records stay.
    pub restores: Option<OperationId>,
    pub created: i64,
    pub updated: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum AuditResult {
    Succeeded,
    /// Reapplied plan: nothing changed.
    NoChange,
    Failed,
    Recovered,
    PartialRecovery,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AuditPath {
    pub target: TargetPath,
    pub before: FileFp,
    pub after: FileFp,
}

/// Audit record (introduction 3.1): enough to drive a rollback, no secret and no content.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AuditRecord {
    pub operation: OperationId,
    pub plan: PlanId,
    pub kind: PlanKind,
    /// Adapter id and contract version, for example `codex@1.0`.
    pub adapters: Vec<String>,
    pub paths: Vec<AuditPath>,
    pub snapshot: Option<SnapshotId>,
    pub result: AuditResult,
    /// Stable warning and cause codes.
    pub codes: Vec<String>,
    pub restores: Option<OperationId>,
    pub at: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum JournalError {
    #[error("AMS-JRN-001 the operation is unknown")]
    Unknown,
    #[error("AMS-JRN-002 the state change is not allowed")]
    IllegalTransition { from: OpState, to: OpState },
    #[error("AMS-JRN-003 the journal failed (os error {0})")]
    Io(i32),
}

/// Operation journal and audit trail. The state machine of introduction 3.7 is enforced by
/// every implementation through `OpState::can_go`.
pub trait JournalPort: Send + Sync {
    /// Creates the record in state `Planned`.
    fn begin(&self, record: OperationRecord) -> Result<(), JournalError>;
    fn transition(
        &self,
        op: OperationId,
        to: OpState,
        code: Option<&str>,
    ) -> Result<(), JournalError>;
    fn set_snapshot(&self, op: OperationId, snapshot: SnapshotId) -> Result<(), JournalError>;
    fn set_after(&self, op: OperationId, index: usize, after: FileFp) -> Result<(), JournalError>;
    fn set_progress(
        &self,
        op: OperationId,
        index: usize,
        progress: PathProgress,
    ) -> Result<(), JournalError>;
    fn load(&self, op: OperationId) -> Result<OperationRecord, JournalError>;

    /// Records the tree fingerprints of a folder operation next to its per-file path rows. A
    /// journal without folder support refuses with `JournalError::Io(50)`, so no folder operation
    /// runs without its tree record.
    fn set_tree(&self, _op: OperationId, _tree: TreeRecord) -> Result<(), JournalError> {
        Err(JournalError::Io(ERROR_NOT_SUPPORTED))
    }
    /// The tree record of a folder operation; `None` for a file operation.
    fn tree(&self, _op: OperationId) -> Result<Option<TreeRecord>, JournalError> {
        Ok(None)
    }
    /// Sets the progress of every path of the operation, in order.
    fn set_progress_all(
        &self,
        op: OperationId,
        progress: PathProgress,
    ) -> Result<(), JournalError> {
        let n = self.load(op)?.paths.len();
        for i in 0..n {
            self.set_progress(op, i, progress)?;
        }
        Ok(())
    }
    /// Operations that are not in a terminal state.
    fn open_operations(&self) -> Result<Vec<OperationRecord>, JournalError>;
    fn audit(&self, record: AuditRecord) -> Result<(), JournalError>;
    /// Audit records and operation records, newest first.
    fn history(&self) -> Result<Vec<(OperationRecord, Option<AuditRecord>)>, JournalError>;

    /// Start-up classification (introduction 3.7): operations found in snapshotting, applying,
    /// verifying or recovering become `RecoveryRequired` with the code `AMS-ENG-016`
    /// (process interrupted). `Planned` and `Confirmed` are left alone: no side effect began.
    fn classify_interrupted(&self) -> Result<Vec<OperationId>, JournalError> {
        let mut out = Vec::new();
        for r in self.open_operations()? {
            if r.state.is_interrupted_when_found() {
                self.transition(r.id, OpState::RecoveryRequired, Some("AMS-ENG-016"))?;
                out.push(r.id);
            }
        }
        Ok(out)
    }
}

/// A shared map of every call a fake received, in order, for the spy tests.
pub type CallLog = std::sync::Arc<std::sync::Mutex<Vec<String>>>;
