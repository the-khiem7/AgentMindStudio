//! The declarative plan (introduction 3.1, sourcecode 2): what one chosen operation will change, the
//! fingerprints it is valid for, the candidate bytes, the diffs and the warnings. A plan holds client
//! bytes in memory only; its `Debug` form prints sizes and digests, never content.

use ams_adapter_api::capability::Reload;
use ams_adapter_api::model::ScopeKind;
use ams_adapter_api::model::{
    AdapterId, ApplyFlag, BindingChange, Compat, CredentialRef, FieldChange, McpArtifactSpec,
    PlanOutput, SourceId, SurfaceId,
};
pub use ams_view::WarningKind;

use crate::conflict::{CarryNote, ConflictAction};
use crate::diff::{RawDiff, SemanticChange};
use crate::ops::{FileFp, OperationId, PlanId, PlanKind, TargetPath};
use crate::txports::PrunePlan;

/// One target of a request: an adapter's source, reached through one of its surfaces.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TargetRef {
    pub adapter: AdapterId,
    pub surface: SurfaceId,
    pub source: SourceId,
}

/// What the user asks for. Closed: the seven operations of the introduction plus Raw Config.
#[derive(Clone, Debug)]
pub enum Request {
    AddBinding {
        target: TargetRef,
        artifact: McpArtifactSpec,
        /// None is allowed only while no entry of that name exists with other fields.
        on_conflict: Option<ConflictAction>,
        carried: CarryNote,
    },
    UpdateBinding {
        target: TargetRef,
        name: String,
        change: BindingChange,
    },
    DisableBinding {
        target: TargetRef,
        name: String,
    },
    RemoveBinding {
        target: TargetRef,
        name: String,
    },
    /// Every target is named; there is no implicit fan-out.
    RemoveEverywhere {
        targets: Vec<(TargetRef, String)>,
    },
    /// Refused until the content-reference store exists (Phase 4).
    UninstallContent {
        content: String,
    },
    /// The preview and the plan of a restore of one earlier operation's snapshot.
    RestoreSnapshot {
        operation: OperationId,
    },
    /// Raw Config: the new bytes of one source, user input, through the same pipeline.
    RawEdit {
        target: TargetRef,
        bytes: Vec<u8>,
    },
}

impl Request {
    pub fn kind(&self) -> PlanKind {
        use crate::ops::Operation as O;
        match self {
            Request::AddBinding { .. } => PlanKind::Domain(O::AddBinding),
            Request::UpdateBinding { .. } => PlanKind::Domain(O::UpdateBinding),
            Request::DisableBinding { .. } => PlanKind::Domain(O::DisableBinding),
            Request::RemoveBinding { .. } => PlanKind::Domain(O::RemoveBinding),
            Request::RemoveEverywhere { .. } => PlanKind::Domain(O::RemoveEverywhere),
            Request::UninstallContent { .. } => PlanKind::Domain(O::UninstallContent),
            Request::RestoreSnapshot { .. } => PlanKind::Domain(O::RestoreSnapshot),
            Request::RawEdit { .. } => PlanKind::RawEdit,
        }
    }
}

/// The stable code of a warning kind, as the audit record stores it (`AMS-WRN-NNN`).
pub const fn warning_code(kind: WarningKind) -> &'static str {
    match kind {
        WarningKind::CommentKept => "AMS-WRN-001",
        WarningKind::FieldsNotCarried => "AMS-WRN-002",
        WarningKind::CredentialsNotCopied => "AMS-WRN-003",
        WarningKind::SnapshotCap => "AMS-WRN-004",
        WarningKind::UnverifiedVersion => "AMS-WRN-005",
        WarningKind::RawEdit => "AMS-WRN-006",
        WarningKind::MultiTarget => "AMS-WRN-007",
        WarningKind::ChangedSincePlan => "AMS-WRN-008",
        WarningKind::SharedSource => "AMS-WRN-009",
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlanWarning {
    pub kind: WarningKind,
    /// The user must acknowledge it before Apply (FLOW-6).
    pub needs_ack: bool,
    /// Entry or file the warning is about, as redacted display text (may be empty).
    pub subject: String,
}

/// One file the plan changes.
#[derive(Clone)]
pub struct PlanTarget {
    pub adapter: AdapterId,
    /// `id@major.minor`, for the audit record.
    pub adapter_version: String,
    pub surfaces: Vec<SurfaceId>,
    pub source: SourceId,
    pub path: TargetPath,
    /// Tokenized path for display.
    pub display: String,
    pub layer: ScopeKind,
    pub reload: Reload,
    /// The fingerprint the plan is valid for (INV-26).
    pub before: FileFp,
    pub after: FileFp,
    pub original: Vec<u8>,
    pub candidate: Vec<u8>,
    /// The adapter's plan, kept so the post-write check can be run (domain operations only).
    pub output: Option<PlanOutput>,
    pub changes: Vec<FieldChange>,
    pub semantic: Vec<SemanticChange>,
    pub preserved: Vec<CredentialRef>,
    pub flags: Vec<ApplyFlag>,
    pub diff: RawDiff,
}

impl std::fmt::Debug for PlanTarget {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PlanTarget")
            .field("adapter", &self.adapter.0)
            .field("source", &self.source.0)
            .field("display", &self.display)
            .field("before", &self.before)
            .field("after", &self.after)
            .field("changes", &self.changes.len())
            .finish()
    }
}

#[derive(Clone, Debug)]
pub struct Plan {
    pub id: PlanId,
    pub kind: PlanKind,
    pub targets: Vec<PlanTarget>,
    pub warnings: Vec<PlanWarning>,
    /// The drift types the plan fixes (AMS-D79), in type order.
    pub drift: Vec<crate::drift::DriftType>,
    pub compat: Compat,
    /// What the snapshot store would prune before the new snapshot, computed when the plan was made.
    pub prune: PrunePlan,
    /// Bytes the new snapshot will hold.
    pub snapshot_bytes: u64,
    /// The operation whose snapshot a restore plan restores.
    pub restores: Option<OperationId>,
    pub created: i64,
}

impl Plan {
    /// The warnings the user has to acknowledge.
    pub fn required_acks(&self) -> Vec<WarningKind> {
        let mut v: Vec<WarningKind> = self
            .warnings
            .iter()
            .filter(|w| w.needs_ack)
            .map(|w| w.kind)
            .collect();
        v.sort();
        v.dedup();
        v
    }
}

/// The steps of the pipeline (sourcecode 2), in order. A spy sees them through `StageObserver`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Stage {
    Discover,
    Parse,
    Plan,
    SemanticDiff,
    Confirm,
    Snapshot,
    Recheck,
    AtomicWrite,
    Reparse,
    Audit,
    Recover,
}

impl Stage {
    pub const PIPELINE: [Stage; 11] = [
        Stage::Discover,
        Stage::Parse,
        Stage::Plan,
        Stage::SemanticDiff,
        Stage::Confirm,
        Stage::Snapshot,
        Stage::Recheck,
        Stage::AtomicWrite,
        Stage::Reparse,
        Stage::Audit,
        Stage::Recover,
    ];
}

/// Receives each stage as the engine enters it.
pub trait StageObserver: Send + Sync {
    fn stage(&self, stage: Stage);
}

/// Progress of an apply, in pipeline order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ApplyEvent {
    Stage(Stage),
    Path {
        index: usize,
        total: usize,
        display: String,
        progress: crate::txports::PathProgress,
    },
}

/// What an apply did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ApplyReport {
    pub operation: OperationId,
    /// `Succeeded`, or `NoChange` when the plan was already applied.
    pub result: crate::txports::AuditResult,
    pub paths: Vec<(String, crate::txports::PathProgress)>,
    pub snapshot: Option<crate::ops::SnapshotId>,
    pub reload: Vec<Reload>,
    pub warnings: Vec<WarningKind>,
}

/// The outcome of a recovery.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecoveryReport {
    pub operation: OperationId,
    pub result: crate::txports::AuditResult,
    pub paths: Vec<(String, crate::txports::PathProgress)>,
}
