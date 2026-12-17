//! Skill folder writes in the mutation engine (AMS-D82 extended, AMS-D58, AMS-D38, INV-7): one
//! skill folder is installed, updated or removed under a declared skill root, through the same
//! pipeline as a file write: gate, discover, plan, confirm, snapshot, recheck, staged write,
//! re-read, audit and recovery.
//!
//! * The target is a folder observed as a tree of files with a fingerprint per file and one for the
//!   tree. A plan lists every file to add, change or remove, and is valid only for the tree
//!   fingerprint it holds (INV-26).
//! * The caps of AMS-D58 refuse an oversized package at planning, before any write. A link in the
//!   folder or above it blocks the write (AMS-D38). A file outside the paths the adapter declares
//!   (`may_create`) blocks it too.
//! * The write is one staged rename per folder (`FolderPort::write`); the whole tree is snapshotted
//!   first, so a failed write or check puts back the exact old tree.
//! * Disabling a skill is not an operation of this module: a skill folder has no disabled field.
//!   `Engine::offered_operations` lists what a target offers, and disable only where the row of the
//!   client declares it.

use std::sync::Arc;

use ams_adapter_api::capability::{Reload, SkillWriteDecl, Support};
use ams_adapter_api::frontmatter::{FrontMatter, parse as parse_front_matter};
use ams_adapter_api::model::{
    AdapterDescriptor, AdapterId, ArtifactKind, ScopeKind, SourceId, SourceShape, SurfaceId,
};
use ams_adapter_api::{AdapterEntry, CONTRACT_VERSION};

use crate::engine::{Engine, lock, lock_snapshot, snapshot_failure};
use crate::error::{ApplyError, EngineError, Recovery};
use crate::folderports::{
    FolderKind, FolderObservation, FolderPort, FolderStage, FolderTarget, FolderWriteError,
    FolderWriteRequest, TreeSnapshotRequest,
};
use crate::ops::{
    ConfirmToken, FileFp, OpState, Operation, OperationId, PlanId, PlanKind, SnapshotId, TargetPath,
};
use crate::plan::{ApplyEvent, PlanWarning, RecoveryReport, Stage, TargetRef, WarningKind};
use crate::process::CancelToken;
use crate::retention::plan_prune;
use crate::tree::{
    CandidateTree, FileChange, TreeCaps, TreeState, TreeStats, diff_trees, folder_name_ok,
};
use crate::txports::{
    AuditPath, AuditRecord, AuditResult, OperationRecord, PathProgress, PathRecord, PrunePlan,
    TreeRecord,
};

/// What the user asks of one skill folder. There is no disable: see the module text.
#[derive(Clone, Debug)]
pub enum FolderRequest {
    /// Install a skill folder that does not exist yet (`AddBinding`).
    Install {
        target: TargetRef,
        name: String,
        tree: CandidateTree,
    },
    /// Replace the content of an installed skill folder (`UpdateBinding`).
    Update {
        target: TargetRef,
        name: String,
        tree: CandidateTree,
    },
    /// Remove an installed skill folder (`RemoveBinding`).
    Remove { target: TargetRef, name: String },
    /// Put back the tree an earlier folder operation replaced (`RestoreSnapshot`).
    Restore { operation: OperationId },
}

/// The plan of one skill folder write: the files it adds, changes and removes, and the tree
/// fingerprints it is valid for. The candidate bytes stay in memory; the `Debug` form prints counts
/// and digests only.
#[derive(Clone)]
pub struct FolderPlan {
    pub id: PlanId,
    pub kind: PlanKind,
    pub adapter: AdapterId,
    /// `id@major.minor`, for the audit record.
    pub adapter_version: String,
    pub surfaces: Vec<SurfaceId>,
    pub source: SourceId,
    pub target: FolderTarget,
    /// Tokenized path for display, such as `$KIRO_HOME/skills/my-skill`.
    pub display: String,
    pub reload: Reload,
    /// The tree the plan is valid for.
    pub before: TreeState,
    /// The tree the plan produces.
    pub after: TreeState,
    /// Every file to add, change or remove, in path order. Unchanged files are not listed.
    pub changes: Vec<FileChange>,
    /// The bytes of the new tree; `None` when the plan removes the folder.
    pub candidate: Option<Arc<CandidateTree>>,
    /// Counts of the tree the folder will hold.
    pub stats: TreeStats,
    /// The package passes a threshold of AMS-D58: the review needs an explicit confirmation of the
    /// package, besides the confirmation of the operation.
    pub needs_package_confirmation: bool,
    /// The skill root does not exist and this install creates it (one level, below an existing
    /// parent). Holds the tokenized root path for display; the review shows it as a new folder.
    pub new_root: Option<String>,
    /// A restore of an install that created the root: the root goes back too when it is empty.
    pub drop_root: bool,
    pub caps: TreeCaps,
    pub warnings: Vec<PlanWarning>,
    pub prune: PrunePlan,
    /// Bytes the new snapshot will hold.
    pub snapshot_bytes: u64,
    /// The operation whose snapshot a restore plan restores.
    pub restores: Option<OperationId>,
    pub created: i64,
}

impl std::fmt::Debug for FolderPlan {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FolderPlan")
            .field("adapter", &self.adapter.0)
            .field("source", &self.source.0)
            .field("display", &self.display)
            .field("before", &self.before)
            .field("after", &self.after)
            .field("changes", &self.changes.len())
            .finish()
    }
}

impl FolderPlan {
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

/// A folder plan with its single-use confirm token.
#[derive(Clone, Debug)]
pub struct FolderReview {
    pub plan: Arc<FolderPlan>,
    pub token: ConfirmToken,
}

/// What an apply of a folder plan did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FolderApplyReport {
    pub operation: OperationId,
    /// `Succeeded`, or `NoChange` when the plan was already applied.
    pub result: AuditResult,
    /// Files added, changed or removed, with the progress each reached.
    pub files: u64,
    pub snapshot: Option<SnapshotId>,
    /// What the user does so the client sees the change (restart, reload, new session).
    pub reload: Vec<Reload>,
    pub warnings: Vec<WarningKind>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FState {
    Planned,
    Confirming,
    Confirmed(OperationId),
    Applying(OperationId),
    Applied(OperationId),
    Done,
}

pub(crate) struct FolderEntry {
    plan: Arc<FolderPlan>,
    token: ConfirmToken,
    package_confirmed: bool,
    state: FState,
}

/// Whether the pattern (`<name>/SKILL.md`, `<name>/**`, `*`) allows the path (`name/rel`).
fn pattern_allows(pattern: &str, name: &str, path: &str) -> bool {
    let pat: Vec<&str> = pattern.split('/').collect();
    let seg: Vec<&str> = path.split('/').collect();
    let mut i = 0;
    for p in &pat {
        match *p {
            "**" => return true,
            "*" => {
                if i >= seg.len() {
                    return false;
                }
            }
            "<name>" => {
                if i >= seg.len() || !seg[i].eq_ignore_ascii_case(name) {
                    return false;
                }
            }
            lit => {
                if i >= seg.len() || !seg[i].eq_ignore_ascii_case(lit) {
                    return false;
                }
            }
        }
        i += 1;
    }
    i == seg.len()
}

fn cap_reason(c: crate::tree::CapViolation) -> EngineError {
    EngineError::SourceBlocked { reason: c.reason() }
}

fn write_cause(e: FolderWriteError) -> EngineError {
    match e {
        FolderWriteError::Changed => EngineError::ExternalChange,
        FolderWriteError::Linked => EngineError::LinkedSource,
        FolderWriteError::Caps(c) => cap_reason(c),
        FolderWriteError::RootMissing => EngineError::SourceBlocked {
            reason: "root-missing",
        },
        FolderWriteError::NotAFolder => EngineError::SourceBlocked {
            reason: "not-a-folder",
        },
        _ => EngineError::WriteFailed,
    }
}

/// A display line of at most 400 characters (the journal column).
fn short_display(root: &str, rel: &str) -> String {
    let s = format!("{root}/{rel}");
    if s.chars().count() <= 400 {
        s
    } else {
        s.chars().take(400).collect()
    }
}

/// True when the operation created the skill root: its journal holds the path row of the root
/// itself, which only an install into a missing root writes.
fn root_created(rec: &OperationRecord, tr: &TreeRecord) -> bool {
    let root = root_of(&tr.folder, &tr.name);
    rec.paths
        .iter()
        .any(|p| p.target.0.eq_ignore_ascii_case(&root.0))
}

/// The root of a folder path: everything before the last separator.
fn root_of(folder: &TargetPath, name: &str) -> TargetPath {
    let s = &folder.0;
    let cut = s.len().saturating_sub(name.len());
    TargetPath(s[..cut].trim_end_matches('\\').to_owned())
}

enum FolderOutcome {
    Untouched,
    Restored,
    Failed,
}

impl Engine {
    fn folder_port(&self) -> Result<&Arc<dyn FolderPort>, EngineError> {
        self.folders.as_ref().ok_or(EngineError::Unsupported)
    }

    // ------------------------------------------------------------------ capability gate (INV-7)

    /// The gate of a skill folder write: the skill write declaration of the surface is verified
    /// (verified range, proof tests, folder layout), the source is a user skill root, the client
    /// reads it, and the adapter did not declare it as an instruction source (INV-8). Returns the
    /// declaration and the reload the client needs.
    fn skill_gate<'r>(
        &self,
        desc: &'r AdapterDescriptor,
        surface: Option<&SurfaceId>,
        source: &SourceId,
    ) -> Result<(&'r SkillWriteDecl, Reload), EngineError> {
        if desc
            .rows
            .iter()
            .any(|r| &r.source == source && r.artifact == ArtifactKind::Instruction)
        {
            return Err(EngineError::InstructionSource);
        }
        if !CONTRACT_VERSION.accepts(desc.contract) {
            return Err(EngineError::NotWritable { rule: "contract" });
        }
        let decl = desc
            .skill_writes
            .iter()
            .find(|d| &d.source == source && surface.is_none_or(|s| &d.surface == s))
            .ok_or(EngineError::NotWritable {
                rule: "no-skill-write",
            })?;
        if !decl.verified {
            return Err(EngineError::NotWritable { rule: "unverified" });
        }
        if decl.verified_client_range.is_none() {
            return Err(EngineError::NotWritable {
                rule: "client-range",
            });
        }
        let detected = self.versions.version(&desc.id, &decl.surface);
        if ams_registry::range::range_status(
            decl.verified_client_range.as_ref(),
            detected.as_deref(),
        )
        .blocks_write()
        {
            return Err(EngineError::VersionUnverified);
        }
        if decl.proof_tests.is_empty() {
            return Err(EngineError::NotWritable {
                rule: "proof-tests",
            });
        }
        let src = desc
            .sources
            .iter()
            .find(|s| &s.id == source)
            .ok_or(EngineError::NotWritable { rule: "no-source" })?;
        if src.shape != SourceShape::SkillRoot {
            return Err(EngineError::NotWritable { rule: "shape" });
        }
        if src.scope != ScopeKind::User {
            return Err(EngineError::NotWritable { rule: "scope" });
        }
        let row = desc
            .rows
            .iter()
            .find(|r| {
                &r.source == source
                    && r.artifact == ArtifactKind::Skill
                    && r.surface == decl.surface
            })
            .ok_or(EngineError::NotWritable { rule: "no-row" })?;
        if row.read != Support::Supported {
            return Err(EngineError::NotWritable { rule: "read-only" });
        }
        Ok((decl, row.reload))
    }

    /// The operations a target offers for one kind of artifact: the ones whose gate passes now.
    /// Disabling is offered only where the row of the client declares it (MCP rows). A skill
    /// folder has no disabled field, so a skill target never offers it, and a client whose row
    /// does not declare it is never given a removal in its place.
    pub fn offered_operations(&self, target: &TargetRef, artifact: ArtifactKind) -> Vec<Operation> {
        let Ok(entry) = self.entry(&target.adapter) else {
            return Vec::new();
        };
        let desc = &entry.descriptor;
        match artifact {
            ArtifactKind::McpServer => {
                let Ok(row) = desc
                    .rows
                    .iter()
                    .find(|r| {
                        r.surface == target.surface
                            && r.source == target.source
                            && r.artifact == ArtifactKind::McpServer
                    })
                    .ok_or(EngineError::TargetNotFound)
                else {
                    return Vec::new();
                };
                [
                    Operation::AddBinding,
                    Operation::UpdateBinding,
                    Operation::DisableBinding,
                    Operation::RemoveBinding,
                    Operation::RestoreSnapshot,
                ]
                .into_iter()
                .filter(|op| self.gate(desc, row, op.capability()).is_ok())
                .collect()
            }
            ArtifactKind::Skill => {
                if self
                    .skill_gate(desc, Some(&target.surface), &target.source)
                    .is_ok()
                {
                    vec![
                        Operation::AddBinding,
                        Operation::UpdateBinding,
                        Operation::RemoveBinding,
                        Operation::RestoreSnapshot,
                    ]
                } else {
                    Vec::new()
                }
            }
            ArtifactKind::Instruction => Vec::new(),
        }
    }

    // ------------------------------------------------------------------------------------ planning

    /// Builds the plan of one folder request: discover, parse, plan, diff. Nothing is written.
    pub fn create_folder_plan(&self, request: FolderRequest) -> Result<FolderReview, EngineError> {
        let folders = self.folder_port()?.clone();
        let (op, plan) = match request {
            FolderRequest::Install { target, name, tree } => (
                Operation::AddBinding,
                self.plan_folder_write(
                    &folders,
                    Operation::AddBinding,
                    &target,
                    &name,
                    Some(tree),
                )?,
            ),
            FolderRequest::Update { target, name, tree } => (
                Operation::UpdateBinding,
                self.plan_folder_write(
                    &folders,
                    Operation::UpdateBinding,
                    &target,
                    &name,
                    Some(tree),
                )?,
            ),
            FolderRequest::Remove { target, name } => (
                Operation::RemoveBinding,
                self.plan_folder_write(&folders, Operation::RemoveBinding, &target, &name, None)?,
            ),
            FolderRequest::Restore { operation } => (
                Operation::RestoreSnapshot,
                self.plan_folder_restore(&folders, operation)?,
            ),
        };
        let mut plan = plan;
        plan.kind = PlanKind::Domain(op);
        // snapshot size and the prune plan, computed before apply (retention with the total cap)
        let infos = self.ports.snapshots.list().map_err(snapshot_failure)?;
        plan.prune = plan_prune(
            &infos,
            self.ports.clock.now(),
            plan.snapshot_bytes,
            &self.ports.snapshots.policy(),
        );
        if plan.prune.would_pass_cap {
            plan.warnings.push(PlanWarning {
                kind: WarningKind::SnapshotCap,
                needs_ack: true,
                subject: String::new(),
            });
        }
        plan.id = PlanId(self.ports.clock.next_id());
        plan.created = self.ports.clock.now();
        let plan = Arc::new(plan);
        let token = ConfirmToken(self.ports.clock.mint_token());
        lock(&self.folder_plans).insert(
            plan.id,
            FolderEntry {
                plan: plan.clone(),
                token,
                package_confirmed: false,
                state: FState::Planned,
            },
        );
        Ok(FolderReview { plan, token })
    }

    fn base_plan(
        &self,
        entry: &AdapterEntry,
        target: FolderTarget,
        source: &SourceId,
        surfaces: Vec<SurfaceId>,
        display: String,
        reload: Reload,
    ) -> FolderPlan {
        let desc = &entry.descriptor;
        FolderPlan {
            id: PlanId(0),
            kind: PlanKind::Domain(Operation::AddBinding),
            adapter: desc.id.clone(),
            adapter_version: format!(
                "{}@{}.{}",
                desc.id.0, desc.contract.major, desc.contract.minor
            ),
            surfaces,
            source: source.clone(),
            target,
            display,
            reload,
            before: TreeState::Absent,
            after: TreeState::Absent,
            changes: Vec::new(),
            candidate: None,
            stats: TreeStats::default(),
            needs_package_confirmation: false,
            new_root: None,
            drop_root: false,
            caps: self.tree_caps,
            warnings: Vec::new(),
            prune: PrunePlan::default(),
            snapshot_bytes: 0,
            restores: None,
            created: 0,
        }
    }

    /// Resolves the root and observes the folder, with every block of the write rules applied.
    fn observe_for_write(
        &self,
        folders: &Arc<dyn FolderPort>,
        adapter: &AdapterId,
        source: &SourceId,
        name: &str,
        may_create_root: bool,
    ) -> Result<
        (
            crate::folderports::ResolvedRoot,
            FolderTarget,
            FolderObservation,
        ),
        EngineError,
    > {
        if !folder_name_ok(name) {
            return Err(EngineError::SourceBlocked { reason: "bad-name" });
        }
        let root = folders.resolve_root(adapter, source)?;
        if root.linked {
            return Err(EngineError::LinkedSource);
        }
        if root.scope != ScopeKind::User {
            return Err(EngineError::NotWritable { rule: "scope" });
        }
        let target = FolderTarget {
            root: root.root.clone(),
            name: name.to_owned(),
        };
        if !root.exists {
            // an install creates a missing skill root, one folder, only below an existing parent
            if !(may_create_root && folders.root_parent_exists(&root.root)) {
                return Err(EngineError::SourceBlocked {
                    reason: "root-missing",
                });
            }
            return Ok((root, target, FolderObservation::absent()));
        }
        let obs = folders.observe(&target, &self.tree_caps)?;
        check_observation(&obs)?;
        Ok((root, target, obs))
    }

    fn plan_folder_write(
        &self,
        folders: &Arc<dyn FolderPort>,
        op: Operation,
        target: &TargetRef,
        name: &str,
        tree: Option<CandidateTree>,
    ) -> Result<FolderPlan, EngineError> {
        self.stage(Stage::Discover);
        let entry = self.entry(&target.adapter)?;
        let (decl, reload) =
            self.skill_gate(&entry.descriptor, Some(&target.surface), &target.source)?;
        let (root, ft, obs) = self.observe_for_write(
            folders,
            &target.adapter,
            &target.source,
            name,
            op == Operation::AddBinding,
        )?;
        let before = obs.state();

        self.stage(Stage::Parse);
        match (op, obs.kind) {
            (Operation::AddBinding, FolderKind::Folder) => return Err(EngineError::Conflict),
            (Operation::UpdateBinding | Operation::RemoveBinding, FolderKind::Absent) => {
                return Err(EngineError::TargetNotFound);
            }
            _ => {}
        }
        let mut plan = self.base_plan(
            entry,
            ft.clone(),
            &target.source,
            root.surfaces.clone(),
            format!("{}/{}", root.display, name),
            reload,
        );
        plan.before = before.clone();
        if !root.exists {
            plan.new_root = Some(root.display.clone());
        }
        if let Some(tree) = tree {
            // the caps refuse an oversized package before anything is written (AMS-D58)
            let stats = tree.stats();
            self.tree_caps.check(&stats).map_err(cap_reason)?;
            if !tree.has_manifest(&decl.manifest) {
                return Err(EngineError::SourceBlocked {
                    reason: "no-skill-file",
                });
            }
            for (rel, _) in tree.iter() {
                let path = format!("{name}/{rel}");
                if !decl
                    .may_create
                    .iter()
                    .any(|p| pattern_allows(p, name, &path))
                {
                    return Err(EngineError::SourceBlocked {
                        reason: "path-not-declared",
                    });
                }
            }
            if let Some(bytes) = tree.get(&decl.manifest)
                && let FrontMatter::Valid { entries, .. } = parse_front_matter(bytes)
                && let Some(n) = entries
                    .iter()
                    .find(|(k, _)| k == "name")
                    .and_then(|(_, v)| v.as_text())
                && n != name
            {
                return Err(EngineError::SourceBlocked {
                    reason: "name-mismatch",
                });
            }
            plan.after = TreeState::Present(tree.fp());
            plan.needs_package_confirmation = self.tree_caps.needs_confirmation(&stats);
            plan.stats = stats;
            plan.candidate = Some(Arc::new(tree));
        } else {
            plan.stats = TreeStats::default();
        }
        self.stage(Stage::Plan);
        plan.changes = diff_trees(&plan.before, &plan.after);
        if plan.changes.is_empty() {
            return Err(EngineError::NothingToDo);
        }
        plan.snapshot_bytes = plan.before.tree().map_or(0, |t| t.stats().bytes);
        self.stage(Stage::SemanticDiff);
        Ok(plan)
    }

    fn plan_folder_restore(
        &self,
        folders: &Arc<dyn FolderPort>,
        operation: OperationId,
    ) -> Result<FolderPlan, EngineError> {
        let rec = self
            .ports
            .journal
            .load(operation)
            .map_err(|_| EngineError::RestoreUnavailable)?;
        let tr = self
            .ports
            .journal
            .tree(operation)
            .map_err(|_| EngineError::RestoreUnavailable)?
            .ok_or(EngineError::RestoreUnavailable)?;
        if !matches!(
            rec.state,
            OpState::Succeeded | OpState::Recovered | OpState::PartialRecovery
        ) {
            return Err(EngineError::RestoreUnavailable);
        }
        self.stage(Stage::Discover);
        let entry = self.entry(&tr.adapter)?;
        let (_, reload) = self.skill_gate(&entry.descriptor, None, &tr.source)?;
        let (root, ft, obs) =
            self.observe_for_write(folders, &tr.adapter, &tr.source, &tr.name, false)?;
        let current = obs.state();

        self.stage(Stage::Parse);
        let (after, candidate) = match (tr.before, rec.snapshot) {
            (None, _) => (TreeState::Absent, None),
            (Some(want), Some(snap)) => {
                self.ports
                    .snapshots
                    .verify(snap)
                    .map_err(|_| EngineError::RestoreUnavailable)?;
                let tree = self
                    .tree_from_snapshot(snap)
                    .map_err(|_| EngineError::RestoreUnavailable)?;
                if tree.fp().digest() != want {
                    return Err(EngineError::RestoreUnavailable);
                }
                (TreeState::Present(tree.fp()), Some(Arc::new(tree)))
            }
            (Some(_), None) => return Err(EngineError::RestoreUnavailable),
        };
        let mut plan = self.base_plan(
            entry,
            ft,
            &tr.source,
            root.surfaces.clone(),
            format!("{}/{}", root.display, tr.name),
            reload,
        );
        if current.digest() != tr.after {
            // the folder changed after the operation wrote it: the restore overwrites a newer edit
            plan.warnings.push(PlanWarning {
                kind: WarningKind::ChangedSincePlan,
                needs_ack: true,
                subject: plan.display.clone(),
            });
        }
        plan.before = current;
        plan.after = after;
        // an install that created the skill root: putting the folder back gives the root back too
        plan.drop_root = tr.before.is_none() && root_created(&rec, &tr);
        plan.stats = candidate
            .as_ref()
            .map_or(TreeStats::default(), |c| c.stats());
        plan.candidate = candidate;
        plan.restores = Some(operation);
        self.stage(Stage::Plan);
        plan.changes = diff_trees(&plan.before, &plan.after);
        if plan.changes.is_empty() {
            return Err(EngineError::NothingToDo);
        }
        plan.snapshot_bytes = plan.before.tree().map_or(0, |t| t.stats().bytes);
        self.stage(Stage::SemanticDiff);
        Ok(plan)
    }

    /// The tree a snapshot of a folder holds, read through verified entries.
    fn tree_from_snapshot(&self, snap: SnapshotId) -> Result<CandidateTree, EngineError> {
        let info = self
            .ports
            .snapshots
            .tree_of(snap)
            .map_err(snapshot_failure)?
            .ok_or(EngineError::RestoreUnavailable)?;
        let mut files = Vec::with_capacity(info.rels.len());
        for rel in &info.rels {
            let path = TargetPath(format!("{}\\{}", info.folder.0, rel.replace('/', "\\")));
            let bytes = self
                .ports
                .snapshots
                .open_entry(snap, &path)
                .map_err(snapshot_failure)?;
            files.push((rel.clone(), bytes));
        }
        CandidateTree::restoring(files).map_err(|_| EngineError::RestoreUnavailable)
    }

    // ------------------------------------------------------------------------------------- confirm

    /// The plan the engine holds, for the review and the apply.
    pub fn folder_plan(&self, id: PlanId) -> Option<Arc<FolderPlan>> {
        lock(&self.folder_plans).get(&id).map(|e| e.plan.clone())
    }

    /// Consumes the confirm token of the review the user saw and opens the operation in the
    /// journal (`planned`, then `confirmed`) with one path row per file and the tree record.
    /// `package_confirmed` is the separate confirmation a package above the AMS-D58 thresholds needs.
    pub fn confirm_folder(
        &self,
        id: PlanId,
        token: ConfirmToken,
        acknowledged: &[WarningKind],
        package_confirmed: bool,
    ) -> Result<OperationId, EngineError> {
        let plan = {
            let mut g = lock(&self.folder_plans);
            let e = g.get_mut(&id).ok_or(EngineError::UnknownPlan)?;
            if e.state != FState::Planned || e.token != token {
                return Err(EngineError::BadToken);
            }
            if !e
                .plan
                .required_acks()
                .iter()
                .all(|k| acknowledged.contains(k))
                || (e.plan.needs_package_confirmation && !package_confirmed)
            {
                return Err(EngineError::AckMissing);
            }
            e.state = FState::Confirming;
            e.package_confirmed = package_confirmed;
            e.plan.clone()
        };
        self.stage(Stage::Confirm);
        let op = OperationId(self.ports.clock.next_id());
        let now = self.ports.clock.now();
        let rec = OperationRecord {
            id: op,
            plan: plan.id,
            kind: plan.kind,
            state: OpState::Planned,
            attempts: 0,
            paths: plan
                .new_root
                .iter()
                .map(|display| PathRecord {
                    // the root this install creates: a row with no content, so recovery knows it
                    // made the folder and may take it away again
                    target: plan.target.root.clone(),
                    adapter: plan.adapter.clone(),
                    source: plan.source.clone(),
                    display: format!("{display} (new folder)")
                        .chars()
                        .take(400)
                        .collect(),
                    before: FileFp::Absent,
                    after: FileFp::Absent,
                    progress: PathProgress::Pending,
                })
                .chain(plan.changes.iter().map(|c| PathRecord {
                    target: plan.target.file(&c.rel),
                    adapter: plan.adapter.clone(),
                    source: plan.source.clone(),
                    display: short_display(&plan.display, &c.rel),
                    before: c.before,
                    after: c.after,
                    progress: PathProgress::Pending,
                }))
                .collect(),
            snapshot: None,
            code: None,
            restores: plan.restores,
            created: now,
            updated: now,
        };
        let tree = TreeRecord {
            folder: plan.target.folder(),
            name: plan.target.name.clone(),
            adapter: plan.adapter.clone(),
            source: plan.source.clone(),
            before: plan.before.digest(),
            after: plan.after.digest(),
            before_files: plan.before.file_count(),
            after_files: plan.after.file_count(),
        };
        let j = &self.ports.journal;
        let begun = j.begin(rec).and_then(|()| {
            j.set_tree(op, tree)
                .and_then(|()| j.transition(op, OpState::Confirmed, None))
        });
        let mut g = lock(&self.folder_plans);
        match (begun, g.get_mut(&id)) {
            (Ok(()), Some(e)) => {
                e.state = FState::Confirmed(op);
                Ok(op)
            }
            (Err(_), Some(e)) => {
                e.state = FState::Planned;
                drop(g);
                // an operation that was begun but cannot be confirmed ends as failed
                let _ = j.transition(op, OpState::Failed, Some("AMS-ENG-015"));
                Err(EngineError::Journal)
            }
            _ => Err(EngineError::UnknownPlan),
        }
    }

    /// Drops a folder plan that was not applied. Nothing was written.
    pub fn cancel_folder_plan(&self, id: PlanId) -> Result<(), EngineError> {
        let state = {
            let mut g = lock(&self.folder_plans);
            let e = g.get_mut(&id).ok_or(EngineError::UnknownPlan)?;
            if matches!(e.state, FState::Confirming | FState::Applying(_)) {
                return Err(EngineError::BadRequest);
            }
            let s = e.state;
            g.remove(&id);
            s
        };
        if let FState::Confirmed(op) = state {
            let _ = self
                .ports
                .journal
                .transition(op, OpState::Failed, Some("AMS-ENG-013"));
        }
        Ok(())
    }

    // --------------------------------------------------------------------------------------- apply

    /// Runs a confirmed folder plan: snapshot of the whole tree, recheck, staged write, re-read,
    /// audit, and recovery when a step fails after the folder may have changed.
    pub fn apply_folder(
        &self,
        id: PlanId,
        cancel: &CancelToken,
        sink: &mut dyn FnMut(ApplyEvent),
    ) -> Result<FolderApplyReport, ApplyError> {
        let (plan, op) = {
            let mut g = lock(&self.folder_plans);
            let e = g.get_mut(&id).ok_or(EngineError::UnknownPlan)?;
            match e.state {
                FState::Confirmed(op) => {
                    e.state = FState::Applying(op);
                    (e.plan.clone(), op)
                }
                FState::Applied(op) => {
                    // reapplying an applied plan changes nothing and writes nothing (TST-36)
                    let plan = e.plan.clone();
                    drop(g);
                    return Ok(FolderApplyReport {
                        operation: op,
                        result: AuditResult::NoChange,
                        files: plan.changes.len() as u64,
                        snapshot: None,
                        reload: Vec::new(),
                        warnings: Vec::new(),
                    });
                }
                _ => return Err(EngineError::NotConfirmed.into()),
            }
        };
        let r = self.run_folder(&plan, op, cancel, sink);
        let mut g = lock(&self.folder_plans);
        if let Some(e) = g.get_mut(&id) {
            e.state = match &r {
                Ok(rep) if rep.result == AuditResult::Succeeded => FState::Applied(op),
                _ => FState::Done,
            };
        }
        r
    }

    fn folder_audit(
        &self,
        op: OperationId,
        plan: &FolderPlan,
        result: AuditResult,
        snapshot: Option<SnapshotId>,
        codes: Vec<String>,
    ) -> AuditRecord {
        AuditRecord {
            operation: op,
            plan: plan.id,
            kind: plan.kind,
            adapters: vec![plan.adapter_version.clone()],
            paths: plan
                .changes
                .iter()
                .map(|c| AuditPath {
                    target: plan.target.file(&c.rel),
                    before: c.before,
                    after: if result == AuditResult::Succeeded {
                        c.after
                    } else {
                        c.before
                    },
                })
                .collect(),
            snapshot,
            result,
            codes,
            restores: plan.restores,
            at: self.ports.clock.now(),
        }
    }

    fn fail_pre_folder(&self, op: OperationId, plan: &FolderPlan, err: EngineError) -> ApplyError {
        let j = &self.ports.journal;
        let _ = j.transition(op, OpState::Failed, Some(err.code()));
        let _ = j.audit(self.folder_audit(
            op,
            plan,
            AuditResult::Failed,
            lock_snapshot(&self.ports, op),
            vec![err.code().to_owned()],
        ));
        ApplyError {
            error: err,
            recovery: Recovery::NotNeeded,
            operation: Some(op),
        }
    }

    fn fail_after_write_folder(
        &self,
        op: OperationId,
        cause: EngineError,
        sink: &mut dyn FnMut(ApplyEvent),
    ) -> ApplyError {
        sink(ApplyEvent::Stage(Stage::Recover));
        let recovery = match self.run_folder_recovery(op, Some(cause.code())) {
            Ok(r)
                if r.paths
                    .iter()
                    .any(|(_, p)| *p == PathProgress::RollbackFailed) =>
            {
                Recovery::Partial
            }
            Ok(r) if r.paths.iter().any(|(_, p)| *p == PathProgress::RolledBack) => {
                Recovery::Recovered
            }
            Ok(_) => Recovery::NotNeeded,
            Err(_) => Recovery::Partial,
        };
        ApplyError {
            error: cause,
            recovery,
            operation: Some(op),
        }
    }

    fn all_paths(
        &self,
        sink: &mut dyn FnMut(ApplyEvent),
        op: OperationId,
        plan: &FolderPlan,
        p: PathProgress,
    ) -> Result<(), EngineError> {
        self.ports
            .journal
            .set_progress_all(op, p)
            .map_err(|_| EngineError::Journal)?;
        for (i, c) in plan.changes.iter().enumerate() {
            sink(ApplyEvent::Path {
                index: i,
                total: plan.changes.len(),
                display: short_display(&plan.display, &c.rel),
                progress: p,
            });
        }
        Ok(())
    }

    fn run_folder(
        &self,
        plan: &FolderPlan,
        op: OperationId,
        cancel: &CancelToken,
        sink: &mut dyn FnMut(ApplyEvent),
    ) -> Result<FolderApplyReport, ApplyError> {
        let j = &self.ports.journal;
        let folders = self.folder_port().map_err(ApplyError::from)?.clone();
        let stage = |s: Stage, sink: &mut dyn FnMut(ApplyEvent)| {
            self.stage(s);
            sink(ApplyEvent::Stage(s));
        };
        let existing = plan.before.tree().is_some();

        // ---- snapshot of the whole old tree (an install has nothing to keep)
        stage(Stage::Snapshot, sink);
        j.transition(op, OpState::Snapshotting, None)
            .map_err(|_| EngineError::Journal)?;
        if cancel.is_cancelled() {
            return Err(self.fail_pre_folder(op, plan, EngineError::Cancelled));
        }
        let mut snapshot = None;
        if existing {
            let policy = self.ports.snapshots.policy();
            let infos = match self.ports.snapshots.list() {
                Ok(i) => i,
                Err(e) => return Err(self.fail_pre_folder(op, plan, snapshot_failure(e))),
            };
            let prune = plan_prune(&infos, self.ports.clock.now(), plan.snapshot_bytes, &policy);
            if prune.would_pass_cap
                && prune.snapshot_count() > 0
                && self.ports.snapshots.prune(&prune).is_err()
            {
                return Err(self.fail_pre_folder(op, plan, EngineError::SnapshotFailed));
            }
            let info = match self.ports.snapshots.create_tree(&TreeSnapshotRequest {
                operation: op,
                target: plan.target.clone(),
                caps: plan.caps,
            }) {
                Ok(i) => i,
                Err(e) => return Err(self.fail_pre_folder(op, plan, snapshot_failure(e))),
            };
            if j.set_snapshot(op, info.id).is_err() {
                return Err(self.fail_pre_folder(op, plan, EngineError::Journal));
            }
            if self.ports.snapshots.verify(info.id).is_err() {
                return Err(self.fail_pre_folder(op, plan, EngineError::SnapshotFailed));
            }
            // the copy must hold the tree the plan was made from (or the tree it produces)
            match self.ports.snapshots.tree_of(info.id) {
                Ok(Some(t)) if Some(t.digest) == plan.before.digest() => {}
                Ok(Some(t)) if Some(t.digest) == plan.after.digest() => {}
                Ok(Some(_)) => {
                    return Err(self.fail_pre_folder(op, plan, EngineError::ExternalChange));
                }
                _ => return Err(self.fail_pre_folder(op, plan, EngineError::SnapshotFailed)),
            }
            snapshot = Some(info.id);
        }
        if let Err(e) = self.all_paths(sink, op, plan, PathProgress::Snapshotted) {
            return Err(self.fail_pre_folder(op, plan, e));
        }
        if j.transition(op, OpState::Applying, None).is_err() {
            return Err(self.fail_pre_folder(op, plan, EngineError::Journal));
        }

        // ---- recheck: nothing is written while the tree differs from the plan
        stage(Stage::Recheck, sink);
        let obs = match folders.observe(&plan.target, &plan.caps) {
            Ok(o) => o,
            Err(_) => return Err(self.fail_pre_folder(op, plan, EngineError::Discovery)),
        };
        if let Err(e) = check_observation(&obs) {
            return Err(self.fail_pre_folder(op, plan, e));
        }
        let cur = obs.state();
        let todo = if cur == plan.before {
            true
        } else if cur == plan.after {
            false
        } else {
            return Err(self.fail_pre_folder(op, plan, EngineError::ExternalChange));
        };
        if cancel.is_cancelled() {
            return Err(self.fail_pre_folder(op, plan, EngineError::Cancelled));
        }

        // ---- staged write: one folder, one rename
        stage(Stage::AtomicWrite, sink);
        if todo {
            let r = folders.write(
                &FolderWriteRequest {
                    target: &plan.target,
                    expected: &plan.before,
                    candidate: plan.candidate.as_deref(),
                    caps: plan.caps,
                    create_root: plan.new_root.is_some(),
                },
                &mut |_: FolderStage| {},
            );
            if let Err(e) = r {
                // a refusal before anything moved (changed, linked, caps, root, not a folder)
                // leaves the old folder untouched: the operation fails with no recovery to run
                if matches!(
                    e,
                    FolderWriteError::Changed
                        | FolderWriteError::Linked
                        | FolderWriteError::Caps(_)
                        | FolderWriteError::RootMissing
                        | FolderWriteError::NotAFolder
                ) {
                    return Err(self.fail_pre_folder(op, plan, write_cause(e)));
                }
                return Err(self.fail_after_write_folder(op, write_cause(e), sink));
            }
            if let Err(e) = self.all_paths(sink, op, plan, PathProgress::Written) {
                return Err(self.fail_after_write_folder(op, e, sink));
            }
        }

        // ---- re-read: the tree on disk is exactly the planned tree
        if j.transition(op, OpState::Verifying, None).is_err() {
            return Err(self.fail_after_write_folder(op, EngineError::Journal, sink));
        }
        stage(Stage::Reparse, sink);
        let verified = folders
            .observe(&plan.target, &plan.caps)
            .map_err(|_| EngineError::VerifyFailed)
            .and_then(|o| {
                check_observation(&o).map_err(|_| EngineError::VerifyFailed)?;
                if o.state() == plan.after {
                    Ok(())
                } else {
                    Err(EngineError::VerifyFailed)
                }
            });
        if let Err(e) = verified {
            return Err(self.fail_after_write_folder(op, e, sink));
        }
        if let Err(e) = self.all_paths(sink, op, plan, PathProgress::Verified) {
            return Err(self.fail_after_write_folder(op, e, sink));
        }
        // a restore of an install that made the skill root gives the empty root back (best effort:
        // a root that holds anything stays)
        if todo && plan.drop_root {
            let _ = folders.remove_empty_root(&plan.target.root);
        }

        // ---- audit
        stage(Stage::Audit, sink);
        let result = if todo {
            AuditResult::Succeeded
        } else {
            AuditResult::NoChange
        };
        let mut codes: Vec<String> = plan
            .warnings
            .iter()
            .map(|w| crate::plan::warning_code(w.kind).to_owned())
            .collect();
        codes.sort();
        codes.dedup();
        if j.audit(self.folder_audit(op, plan, result, snapshot, codes))
            .is_err()
        {
            return Err(self.fail_after_write_folder(op, EngineError::Journal, sink));
        }
        if j.transition(op, OpState::Succeeded, None).is_err() {
            return Err(self.fail_after_write_folder(op, EngineError::Journal, sink));
        }
        if let Some(id) = snapshot {
            let _ = self.ports.snapshots.mark_known_good(id);
        }
        // an old folder that could not be removed is swept now (best effort)
        let _ = folders.settle(&plan.target);
        if let Ok(infos) = self.ports.snapshots.list() {
            let policy = self.ports.snapshots.policy();
            let p = plan_prune(&infos, self.ports.clock.now(), 0, &policy).age_only(&infos);
            if !p.by_age.is_empty() {
                let _ = self.ports.snapshots.prune(&p);
            }
        }
        Ok(FolderApplyReport {
            operation: op,
            result,
            files: plan.changes.len() as u64,
            snapshot,
            reload: vec![plan.reload],
            warnings: plan.warnings.iter().map(|w| w.kind).collect(),
        })
    }

    // ---------------------------------------------------------------------------------- recovery

    /// Recovers one folder operation: puts the exact tree of the verified snapshot back (or removes
    /// the folder an install made), through the staged write, and reads it again. A folder that
    /// holds neither the old nor the new tree changed externally and is reported, not overwritten.
    pub(crate) fn run_folder_recovery(
        &self,
        op: OperationId,
        cause: Option<&'static str>,
    ) -> Result<RecoveryReport, EngineError> {
        let j = &self.ports.journal;
        let rec = j.load(op)?;
        let tr = j.tree(op)?.ok_or(EngineError::NotRecoverable)?;
        j.transition(op, OpState::Recovering, cause)?;
        let outcome = self.restore_folder(&rec, &tr);
        let (progress, failed) = match outcome {
            FolderOutcome::Untouched => (None, false),
            FolderOutcome::Restored => (Some(PathProgress::RolledBack), false),
            FolderOutcome::Failed => (Some(PathProgress::RollbackFailed), true),
        };
        if let Some(p) = progress {
            j.set_progress_all(op, p)?;
        }
        let shown = progress;
        let report: Vec<(String, PathProgress)> = rec
            .paths
            .iter()
            .map(|p| (p.display.clone(), shown.unwrap_or(p.progress)))
            .collect();
        let (state, result) = if failed {
            (OpState::PartialRecovery, AuditResult::PartialRecovery)
        } else {
            (OpState::Recovered, AuditResult::Recovered)
        };
        j.transition(op, state, None)?;
        let mut codes: Vec<String> = Vec::new();
        if let Some(c) = cause.map(str::to_owned).or(rec.code.clone()) {
            codes.push(c);
        }
        let adapters = self
            .entry(&tr.adapter)
            .map(|e| {
                vec![format!(
                    "{}@{}.{}",
                    e.descriptor.id.0, e.descriptor.contract.major, e.descriptor.contract.minor
                )]
            })
            .unwrap_or_default();
        j.audit(AuditRecord {
            operation: op,
            plan: rec.plan,
            kind: rec.kind,
            adapters,
            paths: rec
                .paths
                .iter()
                .map(|p| AuditPath {
                    target: p.target.clone(),
                    before: p.before,
                    after: p.before,
                })
                .collect(),
            snapshot: rec.snapshot,
            result,
            codes,
            restores: rec.restores,
            at: self.ports.clock.now(),
        })?;
        Ok(RecoveryReport {
            operation: op,
            result,
            paths: report,
        })
    }

    fn restore_folder(&self, rec: &OperationRecord, tr: &TreeRecord) -> FolderOutcome {
        let Ok(folders) = self.folder_port() else {
            return FolderOutcome::Failed;
        };
        let target = FolderTarget {
            root: root_of(&tr.folder, &tr.name),
            name: tr.name.clone(),
        };
        // an interrupted write may have left the old folder renamed away
        if folders.settle(&target).is_err() {
            return FolderOutcome::Failed;
        }
        let Ok(obs) = folders.observe(&target, &self.tree_caps) else {
            return FolderOutcome::Failed;
        };
        if obs.kind == FolderKind::NotAFolder || obs.linked || !obs.links.is_empty() {
            return FolderOutcome::Failed;
        }
        let cur = obs.state();
        let digest = cur.digest();
        // the root an install created goes back with the folder, only when it is empty
        let give_back_root = |out: FolderOutcome| {
            if tr.before.is_none()
                && root_created(rec, tr)
                && folders.remove_empty_root(&target.root).is_err()
            {
                return FolderOutcome::Failed;
            }
            out
        };
        if digest == tr.before {
            return give_back_root(FolderOutcome::Untouched);
        }
        if digest != tr.after {
            // neither the old nor the new tree: changed by someone else, or a write that stopped
            // half way. It is never overwritten, and it is reported as not restored.
            return FolderOutcome::Failed;
        }
        let candidate = match (tr.before, rec.snapshot) {
            (None, _) => None,
            (Some(want), Some(snap)) => match self.tree_from_snapshot(snap) {
                Ok(t) if t.fp().digest() == want => Some(t),
                _ => return FolderOutcome::Failed,
            },
            (Some(_), None) => return FolderOutcome::Failed,
        };
        let written = folders.write(
            &FolderWriteRequest {
                target: &target,
                expected: &cur,
                candidate: candidate.as_ref(),
                caps: self.tree_caps,
                create_root: false,
            },
            &mut |_: FolderStage| {},
        );
        if written.is_err() {
            return FolderOutcome::Failed;
        }
        // verify: the exact old tree is back
        match folders.observe(&target, &self.tree_caps) {
            Ok(o) if o.links.is_empty() && !o.linked && o.state().digest() == tr.before => {
                give_back_root(FolderOutcome::Restored)
            }
            _ => FolderOutcome::Failed,
        }
    }
}

/// The blocks every folder write shares: a link in or above the folder, something that is not a
/// folder, and a tree already past the caps (it cannot be snapshotted whole).
fn check_observation(obs: &FolderObservation) -> Result<(), EngineError> {
    if obs.linked || !obs.links.is_empty() {
        return Err(EngineError::LinkedSource);
    }
    if obs.kind == FolderKind::NotAFolder {
        return Err(EngineError::SourceBlocked {
            reason: "not-a-folder",
        });
    }
    if let Some(c) = obs.cap {
        return Err(cap_reason(c));
    }
    Ok(())
}

// the file fingerprint type is part of the path records this module builds
const _: fn(FileFp) = |_| {};
