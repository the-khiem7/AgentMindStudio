//! Write-side view models of Phase 2: the plan review (the final apply review of FLOW-6), apply
//! progress and outcome, the operation history and the restore preview.
//!
//! The same rules as the read side hold. Every text is a [`SafeText`]; a credential value has no
//! text form (a preserved binding carries a name and a [`RedactedValue`]); sizes and counts are
//! numbers. No type here holds a file path as `String`, a secret, or file content that was not
//! redacted before the view was built (INV-3, INV-17, INV-18).

use crate::{ClientId, ConfirmToken, CredentialBinding, ItemKey, OpId, PlanId, SafeText};

/// Which kind of plan a review shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReviewKind {
    /// One of the seven domain operations of the introduction (3.6).
    Operation,
    /// Raw Config: the same pipeline, an advanced edit of one source.
    RawEdit,
    /// Restore of an earlier operation's snapshot (rollback is an audited operation).
    Restore,
}

/// Fidelity of the plan for its target (introduction 3.3).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CompatView {
    Exact,
    Convertible,
    Partial,
    Unsupported,
    Blocked,
}

/// What a warning is about. The review lists each; those marked `needs_ack` must be acknowledged
/// before Apply is possible (FLOW-6).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum WarningKind {
    /// A comment above a removed entry stays in the file (AMS-D28).
    CommentKept,
    /// Fields of the source that the target cannot represent are not carried over.
    FieldsNotCarried,
    /// The new entry has no credential binding; the user adds one in the target client.
    CredentialsNotCopied,
    /// The new snapshot would pass the total size cap; older snapshots are pruned first (AMS-D30).
    SnapshotCap,
    /// The client version is not verified for this source (AMS-D10).
    UnverifiedVersion,
    /// Raw Config bypasses the guided forms.
    RawEdit,
    /// The operation changes every listed target.
    MultiTarget,
    /// The file changed after the plan was made, or the restore would overwrite a newer change.
    ChangedSincePlan,
    /// The file is also read by other surfaces of the client, which stay read-only: the change
    /// reaches them too. The review names them.
    SharedSource,
}

#[derive(Clone, Debug)]
pub struct ReviewWarning {
    pub kind: WarningKind,
    pub text: SafeText,
    pub needs_ack: bool,
}

/// The seven drift types (AMS-D79) a plan can fix between bindings.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum DriftKind {
    MissingBinding,
    StructuralDifference,
    VersionDrift,
    NameCollision,
    AliasDifference,
    CredentialBindingDifference,
    UnsupportedField,
}

impl DriftKind {
    /// The words the Plan screen shows.
    pub const fn label(self) -> &'static str {
        match self {
            DriftKind::MissingBinding => "Missing binding",
            DriftKind::StructuralDifference => "Structural difference",
            DriftKind::VersionDrift => "Version drift",
            DriftKind::NameCollision => "Name collision",
            DriftKind::AliasDifference => "Alias difference",
            DriftKind::CredentialBindingDifference => "Credential binding difference",
            DriftKind::UnsupportedField => "Unsupported field",
        }
    }
}

/// One row of the semantic summary. `before` and `after` are redacted display text.
#[derive(Clone, Debug)]
pub struct ChangeRow {
    pub entry: SafeText,
    pub field: SafeText,
    pub before: SafeText,
    pub after: SafeText,
}

/// A credential binding that stays as it is. Name and form only (AMS-D6, INV-17).
#[derive(Clone, Debug)]
pub struct PreservedBinding {
    pub entry: SafeText,
    pub binding: CredentialBinding,
    pub form: SafeText,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DiffKind {
    Context,
    Added,
    Removed,
    /// A changed line whose difference lies in redacted text: "value differs, redacted".
    Redacted,
    /// A gap between two hunks.
    Gap,
}

/// One row of the raw diff. Text is redacted before the diff exists (AMS-D45).
#[derive(Clone, Debug)]
pub struct DiffRow {
    pub kind: DiffKind,
    pub old_line: Option<u32>,
    pub new_line: Option<u32>,
    pub text: SafeText,
    /// The row is a kept comment whose entry was removed (AMS-D28).
    pub comment_kept: bool,
}

/// One file the plan changes.
#[derive(Clone, Debug)]
pub struct TargetReview {
    /// Every surface that reads this file (INV-12, INV-36).
    pub surfaces: Vec<SafeText>,
    pub layer: SafeText,
    /// Tokenized path such as `$CODEX_HOME/config.toml`.
    pub display_path: SafeText,
    /// The resolved path: the review shows exactly which file is changed (INV-3).
    pub resolved_path: SafeText,
    /// Short digests (12 hex digits) of the file the plan is valid for and of the result.
    pub digest_before: SafeText,
    pub digest_after: SafeText,
    pub diff: Vec<DiffRow>,
    pub diff_truncated: bool,
    pub reload: SafeText,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PruneNote {
    /// Snapshots that would be removed before the new one is written.
    pub snapshots: u32,
    pub freed_bytes: u64,
    /// The cap is still passed after pruning everything allowed.
    pub still_over_cap: bool,
}

#[derive(Clone, Debug)]
pub struct SnapshotNote {
    /// Where snapshots live, in words (a tokenized location).
    pub location: SafeText,
    /// Phase-correct wording: "will be created immediately before change".
    pub wording: SafeText,
    pub bytes: u64,
    pub cap_bytes: u64,
    pub prune: Option<PruneNote>,
}

/// The final apply review (FLOW-6, INV-3). Everything INV-3 lists is a field here.
#[derive(Clone, Debug)]
pub struct PlanReview {
    pub plan: PlanId,
    pub kind: ReviewKind,
    pub operation: SafeText,
    pub targets: Vec<TargetReview>,
    pub changes: Vec<ChangeRow>,
    /// The drift types this plan fixes between bindings (AMS-D79); empty for Raw Config and Restore.
    pub drift: Vec<DriftKind>,
    pub preserved: Vec<PreservedBinding>,
    pub warnings: Vec<ReviewWarning>,
    pub compat: CompatView,
    pub snapshot: SnapshotNote,
    pub rollback: SafeText,
    pub reload: SafeText,
    /// The pipeline steps the user is told about: recheck, snapshot, write, reparse, audit.
    pub steps: Vec<SafeText>,
    /// Minted when the review is shown; Apply without it is rejected (INV-2, INV-3).
    pub confirm_token: ConfirmToken,
}

impl PlanReview {
    /// The warnings the user has to acknowledge before Apply.
    pub fn required_acks(&self) -> Vec<WarningKind> {
        self.warnings
            .iter()
            .filter(|w| w.needs_ack)
            .map(|w| w.kind)
            .collect()
    }
}

/// Steps of the pipeline (sourcecode 2), as the UI shows them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum StageView {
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PathProgressView {
    Pending,
    Snapshotted,
    Written,
    Verified,
    RolledBack,
    RollbackFailed,
}

/// One progress event of an apply. Coalescing is the caller's concern (20 Hz, AMS-D36).
#[derive(Clone, Debug)]
pub enum ApplyEvent {
    Stage {
        plan: PlanId,
        stage: StageView,
    },
    Path {
        plan: PlanId,
        index: u32,
        total: u32,
        path: SafeText,
        progress: PathProgressView,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ApplyResultView {
    Applied,
    /// Reapplying an applied plan: nothing changed (TST-36).
    NoChange,
    /// The write failed and the snapshot was restored.
    Recovered,
    /// Some paths could not be restored; they are listed.
    PartialRecovery,
}

#[derive(Clone, Debug)]
pub struct PathOutcome {
    pub path: SafeText,
    pub progress: PathProgressView,
}

#[derive(Clone, Debug)]
pub struct ApplyOutcome {
    pub operation: OpId,
    pub result: ApplyResultView,
    pub paths: Vec<PathOutcome>,
    /// Post-write verification in words.
    pub verification: SafeText,
    /// Reload guidance per client.
    pub reload: SafeText,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OperationStateView {
    Planned,
    Confirmed,
    Snapshotting,
    Applying,
    Verifying,
    Succeeded,
    Failed,
    RecoveryRequired,
    Recovering,
    Recovered,
    PartialRecovery,
}

/// One row of the Activity list (SCR-10).
#[derive(Clone, Debug)]
pub struct OperationRow {
    pub operation: OpId,
    pub when: SafeText,
    pub what: SafeText,
    pub state: OperationStateView,
    pub targets: Vec<SafeText>,
    /// The stable code of the result or the cause (`AMS-ENG-NNN`), when there is one.
    pub code: Option<&'static str>,
    /// The operation has a verified snapshot that a restore can use.
    pub can_restore: bool,
    pub recovery_attempts: u32,
    /// The operation changed a skill folder (install, update, remove or restore of a skill), so the
    /// row uses skill wording and its restore goes through a reviewed skill plan (AMS-D108).
    pub skill: bool,
}

#[derive(Clone, Debug)]
pub struct HistoryView {
    pub generation: u64,
    pub rows: Vec<OperationRow>,
    /// Operations that need recovery after an interrupted run.
    pub recovery_required: u32,
}

/// How a name conflict on the target is resolved when a sync is planned (introduction 3.6).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ConflictChoice {
    KeepTarget,
    OverwriteTarget,
    CreateRenamedCopy { new_name: String },
    MergeSupportedFields,
    Skip,
}

/// The portable fields of an edit, as the user typed them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BindingEdit {
    pub enabled: Option<bool>,
    pub endpoint: Option<EndpointEdit>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EndpointEdit {
    Remote { url: String },
    Local { command: String, args: Vec<String> },
}

/// What the user asks for. Closed: the seven operations plus Raw Config. Create and duplicate are
/// `AddBinding`, edit and enable are `UpdateBinding`; export is not offered (AMS-Q49).
#[derive(Clone, Debug)]
pub enum WritePlanRequest {
    AddBinding {
        from: ItemKey,
        to: ClientId,
        on_conflict: ConflictChoice,
    },
    UpdateBinding {
        item: ItemKey,
        edit: BindingEdit,
    },
    DisableBinding {
        item: ItemKey,
    },
    RemoveBinding {
        item: ItemKey,
    },
    /// Every target is listed in the review; there is no implicit fan-out.
    RemoveEverywhere {
        items: Vec<ItemKey>,
    },
    UninstallContent {
        item: ItemKey,
    },
    /// The text is user input, not a path. It goes through the same pipeline.
    RawEdit {
        item: ItemKey,
        text: String,
    },
    /// An import of a setup file (AMS-D135): the chosen servers of a file that was read, added to one
    /// target client through the Add plan. One plan holds one file write for one client.
    AddFromSetup {
        read: crate::SetupReadId,
        servers: Vec<crate::SetupPick>,
        to: ClientId,
    },
}
