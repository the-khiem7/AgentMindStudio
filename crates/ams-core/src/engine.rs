//! The mutation engine: the one write path (INV-4). It runs the pipeline of sourcecode section 2 in
//! its binding order: discover, parse, plan, semantic diff, confirm, snapshot, recheck, atomic
//! write, reparse, audit, recover if needed. It owns every effect through the ports of `txports`;
//! adapters only transform bytes (INV-9).
//!
//! * A plan is valid only for the fingerprints it holds. A changed fingerprint aborts the write.
//! * Every affected path is snapshotted and indexed before the first write; a failed write or check
//!   restores the snapshot through the same guarded write path and reports what was and was not
//!   restored.
//! * A write exists only where the capability row of the target is verified (INV-7); instruction
//!   sources are never written (INV-8); linked files are never written through (AMS-D38).
//! * Reapplying an applied plan changes nothing; rollback is fingerprint-checked, re-parsed,
//!   verified and audited like any other write.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard};

use ams_adapter_api::capability::{
    CapabilityRow, Confidence, Maturity, Operation as CapOperation, Support,
};
use ams_adapter_api::error::AdapterError;
use ams_adapter_api::model::{
    AdapterDescriptor, AdapterId, ApplyFlag, ArtifactKind, Compat, Format, Intent, McpArtifact,
    ObservationSet, ObservedSource, ParseState, PlanRequest, ReadOutput, ReadState, ScopeKind,
    SourceId,
};
use ams_adapter_api::{AdapterEntry, CONTRACT_VERSION};
use ams_registry::Registry;
use sha2::{Digest, Sha256};

use crate::conflict::{AddResolution, CarryNote, ConflictAction, resolve_add};
use crate::diff::{raw_diff, semantic};
use crate::envelope;
use crate::error::{ApplyError, CODE_INTERRUPTED, EngineError, Recovery};
use crate::folderports::FolderPort;
use crate::mode::WriteAuthority;
use crate::ops::{
    ConfirmToken, FileFp, OpState, Operation, OperationId, PlanId, PlanKind, SnapshotId, TargetPath,
};
use crate::plan::{
    ApplyEvent, ApplyReport, Plan, PlanTarget, PlanWarning, RecoveryReport, Request, Stage,
    StageObserver, TargetRef, WarningKind,
};
use crate::process::CancelToken;
use crate::redact::Redactor;
use crate::retention::plan_prune;
use crate::tree::TreeCaps;
use crate::txports::{
    AuditPath, AuditRecord, AuditResult, ClockIds, DiscoverPort, Discovery, JournalPort,
    OperationRecord, PathProgress, PathRecord, SnapshotPort, SnapshotRequest, WriteError,
    WritePort, WriteRequest,
};
use crate::versions::{DetectedVersions, NoVersions};

/// Ceiling of one Raw Config text (AMS-D37).
pub const MAX_RAW_BYTES: usize = 16 * 1024 * 1024;
/// Ceiling of one file read for a restore preview (AMS-D37).
const MAX_READ: usize = 16 * 1024 * 1024;

/// The ports of the engine. The product passes the real ones, the tests the fakes.
#[derive(Clone)]
pub struct Ports {
    pub discover: Arc<dyn DiscoverPort>,
    pub write: Arc<dyn WritePort>,
    pub snapshots: Arc<dyn SnapshotPort>,
    pub journal: Arc<dyn JournalPort>,
    pub clock: Arc<dyn ClockIds>,
}

impl std::fmt::Debug for Ports {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Ports")
    }
}

/// A plan with its single-use confirm token, as the review shows it.
#[derive(Clone, Debug)]
pub struct Review {
    pub plan: Arc<Plan>,
    pub token: ConfirmToken,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum EntryState {
    Planned,
    Confirming,
    Confirmed(OperationId),
    Applying(OperationId),
    Applied(OperationId),
    Done,
}

struct Entry {
    plan: Arc<Plan>,
    token: ConfirmToken,
    state: EntryState,
}

pub struct Engine {
    pub(crate) registry: Arc<Registry>,
    pub(crate) ports: Ports,
    observer: Option<Arc<dyn StageObserver>>,
    redactor: Redactor,
    plans: Mutex<BTreeMap<PlanId, Entry>>,
    /// The folder port and its plans: skill folder writes (AMS-D82 extended).
    pub(crate) folders: Option<Arc<dyn FolderPort>>,
    pub(crate) folder_plans: Mutex<BTreeMap<PlanId, crate::folder::FolderEntry>>,
    pub(crate) tree_caps: TreeCaps,
    /// The detected client versions the plan-time gate reads (INV-7).
    pub(crate) versions: Arc<dyn DetectedVersions>,
}

impl std::fmt::Debug for Engine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Engine")
    }
}

pub(crate) fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    match m.lock() {
        Ok(g) => g,
        Err(p) => p.into_inner(),
    }
}

fn sha(bytes: &[u8]) -> [u8; 32] {
    Sha256::digest(bytes).into()
}

/// The observations with one source replaced by `bytes`.
fn with_bytes(obs: &ObservationSet, source: &SourceId, bytes: &[u8]) -> ObservationSet {
    let mut out = obs.clone();
    for s in &mut out.sources {
        if &s.source == source && s.entry.is_empty() {
            let linked = s.linked;
            *s = ObservedSource::present(source.clone(), bytes.to_vec(), sha(bytes));
            s.linked = linked;
        }
    }
    out
}

/// What a read says about instructions: the references and the instruction files it lists.
fn instruction_refs(r: &ReadOutput) -> Vec<(String, String)> {
    let mut v: Vec<(String, String)> = r
        .followups
        .iter()
        .map(|f| (f.source.0.clone(), f.glob.clone()))
        .collect();
    v.extend(
        r.instructions
            .iter()
            .map(|i| (i.source.0.clone(), i.title.clone())),
    );
    v
}

/// A snapshot store failure as the engine reports it: a read-only mode keeps its own error.
pub(crate) fn snapshot_failure(e: crate::txports::SnapshotError) -> EngineError {
    match e {
        crate::txports::SnapshotError::ReadOnly => EngineError::ReadOnly,
        _ => EngineError::SnapshotFailed,
    }
}

fn writable_parse(s: Option<&ParseState>) -> bool {
    matches!(s, Some(ParseState::Valid | ParseState::Empty))
}

impl Engine {
    /// Creates the engine. The write authority proves the mode switch granted writing (INV-16).
    pub fn new(registry: Arc<Registry>, ports: Ports, _authority: &WriteAuthority) -> Self {
        Self {
            registry,
            ports,
            observer: None,
            redactor: Redactor::new(),
            plans: Mutex::new(BTreeMap::new()),
            folders: None,
            folder_plans: Mutex::new(BTreeMap::new()),
            tree_caps: TreeCaps::D58,
            versions: Arc::new(NoVersions),
        }
    }

    /// The source of the detected client versions. Without it no version is known and every write
    /// is refused as ersion unverified (AMS-ADP-002).
    #[must_use]
    pub fn with_versions(mut self, versions: Arc<dyn DetectedVersions>) -> Self {
        self.versions = versions;
        self
    }

    /// Adds the folder port: the engine then plans and applies skill folder writes
    /// (`create_folder_plan`). Without it every folder request is refused as unsupported.
    #[must_use]
    pub fn with_folders(mut self, folders: Arc<dyn FolderPort>) -> Self {
        self.folders = Some(folders);
        self
    }

    /// Other package caps than AMS-D58, for the tests.
    #[must_use]
    pub fn with_tree_caps(mut self, caps: TreeCaps) -> Self {
        self.tree_caps = caps;
        self
    }

    /// A spy for the tests (and a progress feed): called as each stage starts.
    #[must_use]
    pub fn with_observer(mut self, o: Arc<dyn StageObserver>) -> Self {
        self.observer = Some(o);
        self
    }

    pub(crate) fn stage(&self, s: Stage) {
        if let Some(o) = &self.observer {
            o.stage(s);
        }
    }

    // ------------------------------------------------------------------ capability gate (INV-7, INV-8)

    pub(crate) fn entry(&self, adapter: &AdapterId) -> Result<&AdapterEntry, EngineError> {
        self.registry
            .adapter(adapter)
            .ok_or(EngineError::TargetNotFound)
    }

    /// The MCP row of one surface and source.
    fn mcp_row<'r>(
        &self,
        desc: &'r AdapterDescriptor,
        t: &TargetRef,
    ) -> Result<&'r CapabilityRow, EngineError> {
        desc.rows
            .iter()
            .find(|r| {
                r.surface == t.surface
                    && r.source == t.source
                    && r.artifact == ArtifactKind::McpServer
            })
            .ok_or_else(|| {
                // a source that only holds instructions is never writable (INV-8)
                if desc
                    .rows
                    .iter()
                    .any(|r| r.source == t.source && r.artifact == ArtifactKind::Instruction)
                {
                    EngineError::InstructionSource
                } else {
                    EngineError::NotWritable { rule: "no-row" }
                }
            })
    }

    /// Checks that the row's write declaration is verified and names `op` (INV-7).
    pub(crate) fn gate(
        &self,
        desc: &AdapterDescriptor,
        row: &CapabilityRow,
        op: Option<CapOperation>,
    ) -> Result<(), EngineError> {
        if row.artifact == ArtifactKind::Instruction {
            return Err(EngineError::InstructionSource);
        }
        if row.scope != ScopeKind::User {
            return Err(EngineError::NotWritable { rule: "scope" });
        }
        if !CONTRACT_VERSION.accepts(desc.contract) {
            return Err(EngineError::NotWritable { rule: "contract" });
        }
        let Some(w) = &row.write else {
            return Err(EngineError::NotWritable { rule: "no-write" });
        };
        if row.read == Support::ReadOnly || row.read == Support::Unsupported {
            return Err(EngineError::NotWritable { rule: "read-only" });
        }
        if let Some(op) = op
            && !w.operations.contains(&op)
        {
            return Err(EngineError::NotWritable { rule: "operation" });
        }
        if w.verified_client_range.is_none() {
            return Err(EngineError::NotWritable {
                rule: "client-range",
            });
        }
        // the detected version of the target surface must lie inside the verified range; a client
        // whose version nobody could read is blocked too (AMS-D10)
        let detected = self.versions.version(&desc.id, &row.surface);
        if ams_registry::range::client_range_status(row, detected.as_deref()).blocks_write() {
            return Err(EngineError::VersionUnverified);
        }
        if w.schema_confidence != Confidence::Verified {
            return Err(EngineError::NotWritable { rule: "schema" });
        }
        if !w.preservation.unknown_fields {
            return Err(EngineError::NotWritable {
                rule: "unknown-fields",
            });
        }
        if !w.preservation.credential_bindings {
            return Err(EngineError::NotWritable {
                rule: "credentials",
            });
        }
        let comment_format = desc
            .sources
            .iter()
            .find(|s| s.id == row.source)
            .is_some_and(|s| matches!(s.format, Format::Jsonc | Format::Toml));
        if comment_format && !w.preservation.comments {
            return Err(EngineError::NotWritable { rule: "comments" });
        }
        if row.maturity < Maturity::Verified {
            return Err(EngineError::NotWritable { rule: "maturity" });
        }
        Ok(())
    }

    /// The row used for a restore: any non-instruction row of the source that declares the restore.
    fn restore_row<'r>(
        &self,
        desc: &'r AdapterDescriptor,
        source: &SourceId,
    ) -> Result<&'r CapabilityRow, EngineError> {
        let row = desc
            .rows
            .iter()
            .find(|r| {
                &r.source == source
                    && r.write
                        .as_ref()
                        .is_some_and(|w| w.operations.contains(&CapOperation::RestoreSnapshot))
            })
            .ok_or_else(|| {
                if desc
                    .rows
                    .iter()
                    .any(|r| &r.source == source && r.artifact == ArtifactKind::Instruction)
                {
                    EngineError::InstructionSource
                } else {
                    EngineError::NotWritable { rule: "operation" }
                }
            })?;
        self.gate(desc, row, Some(CapOperation::RestoreSnapshot))?;
        Ok(row)
    }

    // ------------------------------------------------------------------------------------ planning

    /// Builds the plan of one request: discover, parse, plan, semantic diff. Nothing is written.
    /// Returns the review with a single-use confirm token.
    pub fn create_plan(&self, request: Request) -> Result<Review, EngineError> {
        let kind = request.kind();
        let (targets, warnings, compat, restores) = match request {
            Request::UninstallContent { .. } => return Err(EngineError::Unsupported),
            Request::RestoreSnapshot { operation } => {
                let (t, w) = self.plan_restore(operation)?;
                (t, w, Compat::Exact, Some(operation))
            }
            Request::RawEdit { target, bytes } => {
                let (t, w) = self.plan_raw(&target, bytes)?;
                (vec![t], w, Compat::Exact, None)
            }
            Request::AddBinding {
                target,
                artifact,
                on_conflict,
                carried,
            } => {
                let item = Item::Add {
                    artifact,
                    on_conflict,
                    carried,
                };
                let (t, w, c) = self.plan_items(kind, vec![(target, item)])?;
                (t, w, c, None)
            }
            Request::UpdateBinding {
                target,
                name,
                change,
            } => {
                let (t, w, c) =
                    self.plan_items(kind, vec![(target, Item::Update { name, change })])?;
                (t, w, c, None)
            }
            Request::DisableBinding { target, name } => {
                let (t, w, c) = self.plan_items(kind, vec![(target, Item::Disable { name })])?;
                (t, w, c, None)
            }
            Request::RemoveBinding { target, name } => {
                let (t, w, c) = self.plan_items(kind, vec![(target, Item::Remove { name })])?;
                (t, w, c, None)
            }
            Request::RemoveEverywhere { targets } => {
                if targets.is_empty() {
                    return Err(EngineError::BadRequest);
                }
                let mut seen = std::collections::BTreeSet::new();
                for (t, _) in &targets {
                    if !seen.insert((t.adapter.clone(), t.source.clone())) {
                        return Err(EngineError::BadRequest);
                    }
                }
                let items = targets
                    .into_iter()
                    .map(|(t, name)| (t, Item::Remove { name }))
                    .collect();
                let (t, mut w, c) = self.plan_items(kind, items)?;
                // `plan_items` already warns when the plan has several targets: one warning, one box
                if !w.iter().any(|x| x.kind == WarningKind::MultiTarget) {
                    w.push(PlanWarning {
                        kind: WarningKind::MultiTarget,
                        needs_ack: true,
                        subject: String::new(),
                    });
                }
                (t, w, c, None)
            }
        };

        // snapshot size and the prune plan, computed before apply (retention with the total cap)
        let snapshot_bytes: u64 = targets.iter().map(|t| t.original.len() as u64).sum();
        let infos = self.ports.snapshots.list().map_err(snapshot_failure)?;
        let prune = plan_prune(
            &infos,
            self.ports.clock.now(),
            snapshot_bytes,
            &self.ports.snapshots.policy(),
        );
        let mut warnings = warnings;
        if prune.would_pass_cap {
            warnings.push(PlanWarning {
                kind: WarningKind::SnapshotCap,
                needs_ack: true,
                subject: String::new(),
            });
        }
        let id = PlanId(self.ports.clock.next_id());
        let drift = crate::drift::fixed_by_plan(kind, &targets);
        let plan = Arc::new(Plan {
            id,
            kind,
            targets,
            warnings,
            drift,
            compat,
            prune,
            snapshot_bytes,
            restores,
            created: self.ports.clock.now(),
        });
        let token = ConfirmToken(self.ports.clock.mint_token());
        lock(&self.plans).insert(
            id,
            Entry {
                plan: plan.clone(),
                token,
                state: EntryState::Planned,
            },
        );
        Ok(Review { plan, token })
    }

    fn plan_items(
        &self,
        kind: PlanKind,
        items: Vec<(TargetRef, Item)>,
    ) -> Result<(Vec<PlanTarget>, Vec<PlanWarning>, Compat), EngineError> {
        let PlanKind::Domain(op) = kind else {
            return Err(EngineError::BadRequest);
        };
        // 1. discover
        self.stage(Stage::Discover);
        let mut prepared: Vec<Prepared<'_>> = Vec::new();
        let mut cache: BTreeMap<AdapterId, Discovery> = BTreeMap::new();
        for (target, item) in items {
            let entry = self.entry(&target.adapter)?;
            let row = self.mcp_row(&entry.descriptor, &target)?;
            self.gate(&entry.descriptor, row, op.capability())?;
            if let Some(next) = item.second_operation() {
                self.gate(&entry.descriptor, row, Some(next))?;
            }
            if !cache.contains_key(&target.adapter) {
                let d = self.ports.discover.discover(&target.adapter)?;
                cache.insert(target.adapter.clone(), d);
            }
            let disc = cache
                .get(&target.adapter)
                .cloned()
                .ok_or(EngineError::Discovery)?;
            let file = disc
                .file(&target.source)
                .cloned()
                .ok_or(EngineError::TargetNotFound)?;
            if file.linked || disc.obs.get(&target.source).is_some_and(|o| o.linked) {
                return Err(EngineError::LinkedSource);
            }
            if file.scope != ScopeKind::User {
                return Err(EngineError::NotWritable { rule: "scope" });
            }
            prepared.push(Prepared {
                target,
                item,
                entry,
                reload: row.reload,
                disc,
                file,
                read: ReadOutput::default(),
            });
        }
        // 2. parse
        self.stage(Stage::Parse);
        for p in &mut prepared {
            let reader = p
                .entry
                .reader
                .as_ref()
                .ok_or(EngineError::NotWritable { rule: "reader" })?;
            p.read = reader.read(&p.disc.obs)?;
            self.check_source_state(p)?;
        }
        // 3. plan
        self.stage(Stage::Plan);
        let mut targets = Vec::new();
        let mut warnings = Vec::new();
        let mut compat = Compat::Exact;
        for p in &prepared {
            let (t, w, c) = self.plan_one(p)?;
            if (c as u8) > (compat as u8) {
                compat = c;
            }
            targets.push(t);
            warnings.extend(w);
        }
        if targets.len() > 1 && !warnings.iter().any(|w| w.kind == WarningKind::MultiTarget) {
            warnings.push(PlanWarning {
                kind: WarningKind::MultiTarget,
                needs_ack: true,
                subject: String::new(),
            });
        }
        // 4. semantic diff
        self.stage(Stage::SemanticDiff);
        let kept = |t: &PlanTarget| {
            t.flags
                .iter()
                .any(|f| matches!(f, ApplyFlag::CommentKept { .. }))
        };
        for t in &mut targets {
            t.semantic = semantic(&self.redactor, &t.changes);
            t.diff = raw_diff(&self.redactor, &t.original, &t.candidate, kept(t));
        }
        Ok((targets, warnings, compat))
    }

    fn check_source_state(&self, p: &Prepared<'_>) -> Result<(), EngineError> {
        let src = p
            .disc
            .obs
            .get(&p.target.source)
            .ok_or(EngineError::TargetNotFound)?;
        if src.state != ReadState::Present {
            return Err(EngineError::SourceBlocked {
                reason: "source-missing",
            });
        }
        match p.read.parse_states.get(&p.target.source) {
            Some(ParseState::Valid | ParseState::Empty) => {}
            Some(ParseState::Ambiguous) => {
                return Err(EngineError::SourceBlocked {
                    reason: "ambiguous",
                });
            }
            Some(ParseState::Malformed) => {
                return Err(EngineError::SourceBlocked {
                    reason: "malformed",
                });
            }
            _ => {
                return Err(EngineError::SourceBlocked {
                    reason: "unreadable",
                });
            }
        }
        if p.read.notes.iter().any(|n| {
            n.source == p.target.source
                && n.note == ams_adapter_api::model::ArtifactNote::DuplicateKey
        }) {
            return Err(EngineError::SourceBlocked {
                reason: "duplicate-key",
            });
        }
        Ok(())
    }

    fn plan_one(
        &self,
        p: &Prepared<'_>,
    ) -> Result<(PlanTarget, Vec<PlanWarning>, Compat), EngineError> {
        let source = &p.target.source;
        let obs = &p.disc.obs;
        let src = obs.get(source).ok_or(EngineError::TargetNotFound)?;
        let named = |n: &str| -> Option<&McpArtifact> {
            p.read
                .mcp
                .iter()
                .find(|m| &m.source == source && m.name == n)
        };
        let mut warnings = Vec::new();
        let intent = match &p.item {
            Item::Add {
                artifact,
                on_conflict,
                carried,
            } => {
                let taken = |n: &str| named(n).is_some();
                match resolve_add(
                    named(&artifact.name),
                    artifact,
                    on_conflict.as_ref(),
                    &taken,
                )? {
                    AddResolution::Nothing => return Err(EngineError::NothingToDo),
                    AddResolution::Add(spec) => {
                        if !carried.dropped_fields.is_empty() {
                            warnings.push(PlanWarning {
                                kind: WarningKind::FieldsNotCarried,
                                needs_ack: true,
                                subject: carried.dropped_fields.join(", "),
                            });
                        }
                        if !carried.credentials_not_copied.is_empty() {
                            warnings.push(PlanWarning {
                                kind: WarningKind::CredentialsNotCopied,
                                needs_ack: false,
                                subject: String::new(),
                            });
                        }
                        Intent::AddBinding { artifact: spec }
                    }
                    AddResolution::Update(change) => {
                        let ex = named(&artifact.name).ok_or(EngineError::TargetNotFound)?;
                        Intent::UpdateBinding {
                            pointer: ex.pointer.clone(),
                            change,
                        }
                    }
                }
            }
            Item::Update { name, change } => {
                let ex = named(name).ok_or(EngineError::TargetNotFound)?;
                Intent::UpdateBinding {
                    pointer: ex.pointer.clone(),
                    change: change.clone(),
                }
            }
            Item::Disable { name } => Intent::DisableBinding {
                pointer: named(name)
                    .ok_or(EngineError::TargetNotFound)?
                    .pointer
                    .clone(),
            },
            Item::Remove { name } => Intent::RemoveBinding {
                pointer: named(name)
                    .ok_or(EngineError::TargetNotFound)?
                    .pointer
                    .clone(),
            },
        };
        let planner = p
            .entry
            .planner
            .as_ref()
            .ok_or(EngineError::NotWritable { rule: "planner" })?;
        let applier = p
            .entry
            .applier
            .as_ref()
            .ok_or(EngineError::NotWritable { rule: "applier" })?;
        let out = planner.plan(&PlanRequest { intent, base: obs })?;
        // a plan is valid only for the hashes it holds
        let pre = out
            .preconditions
            .iter()
            .find(|c| &c.source == source)
            .ok_or(EngineError::ExternalChange)?;
        if pre.sha256 != src.sha256 || sha(&src.bytes) != src.sha256 {
            return Err(EngineError::ExternalChange);
        }
        if matches!(
            out.compat,
            Compat::Partial | Compat::Unsupported | Compat::Blocked
        ) {
            return Err(EngineError::CompatBlocked);
        }
        if !out.loss.is_empty() {
            warnings.push(PlanWarning {
                kind: WarningKind::FieldsNotCarried,
                needs_ack: true,
                subject: String::new(),
            });
        }
        if out.changes.is_empty() {
            return Err(EngineError::NothingToDo);
        }
        let cand = applier.apply(&out, obs)?;
        if cand.files.len() != 1 {
            return Err(EngineError::Envelope);
        }
        let file = &cand.files[0];
        if &file.source != source {
            return Err(EngineError::Envelope);
        }
        if !envelope::within(&src.bytes, &file.bytes, &file.envelope) {
            return Err(EngineError::Envelope);
        }
        if file.bytes == src.bytes {
            return Err(EngineError::NothingToDo);
        }
        // dry-run check of the candidate: it parses and shows the planned change
        let obs2 = with_bytes(obs, source, &file.bytes);
        let reader = p
            .entry
            .reader
            .as_ref()
            .ok_or(EngineError::NotWritable { rule: "reader" })?;
        let read2 = reader.read(&obs2)?;
        // INV-8: a guided edit never changes what the same file says about instructions
        if instruction_refs(&p.read) != instruction_refs(&read2) {
            return Err(EngineError::InstructionSource);
        }
        if !writable_parse(read2.parse_states.get(source)) {
            return Err(EngineError::Adapter(AdapterError::ValidationFailed {
                rule: "candidate reparse",
            }));
        }
        let v = applier.verify(&out, &obs2)?;
        if !v.reread_matches_plan {
            return Err(EngineError::Adapter(AdapterError::ValidationFailed {
                rule: "candidate misses the planned change",
            }));
        }
        for f in &cand.flags {
            let ApplyFlag::CommentKept { pointer } = f;
            warnings.push(PlanWarning {
                kind: WarningKind::CommentKept,
                needs_ack: true,
                subject: self.redactor.redact_text(&pointer.0).as_str().to_owned(),
            });
        }
        let desc = &p.entry.descriptor;
        // the sibling surfaces of a shared source stay read-only and are named in the plan
        if let Some(note) = ams_registry::compat::shared_source_note(
            &self.registry,
            &desc.id,
            source,
            &p.target.surface,
        ) {
            warnings.push(PlanWarning {
                kind: WarningKind::SharedSource,
                needs_ack: false,
                subject: note,
            });
        }
        let target = PlanTarget {
            adapter: desc.id.clone(),
            adapter_version: format!(
                "{}@{}.{}",
                desc.id.0, desc.contract.major, desc.contract.minor
            ),
            surfaces: p.file.surfaces.clone(),
            source: source.clone(),
            path: p.file.path.clone(),
            display: p.file.display.clone(),
            layer: p.file.scope,
            reload: p.reload,
            before: FileFp::of(&src.bytes),
            after: FileFp::of(&file.bytes),
            original: src.bytes.clone(),
            candidate: file.bytes.clone(),
            changes: out.changes.clone(),
            preserved: out.preserved.clone(),
            output: Some(out.clone()),
            semantic: Vec::new(),
            flags: cand.flags.clone(),
            diff: Default::default(),
        };
        Ok((target, warnings, out.compat))
    }

    fn plan_raw(
        &self,
        target: &TargetRef,
        bytes: Vec<u8>,
    ) -> Result<(PlanTarget, Vec<PlanWarning>), EngineError> {
        if bytes.len() > MAX_RAW_BYTES {
            return Err(EngineError::RawInvalid);
        }
        self.stage(Stage::Discover);
        let entry = self.entry(&target.adapter)?;
        // INV-8: no path, Raw Config included, writes an instruction source
        let row = self.mcp_row(&entry.descriptor, target)?;
        self.gate(&entry.descriptor, row, None)?;
        let disc = self.ports.discover.discover(&target.adapter)?;
        let file = disc
            .file(&target.source)
            .cloned()
            .ok_or(EngineError::TargetNotFound)?;
        if file.linked || disc.obs.get(&target.source).is_some_and(|o| o.linked) {
            return Err(EngineError::LinkedSource);
        }
        if file.scope != ScopeKind::User {
            return Err(EngineError::NotWritable { rule: "scope" });
        }
        let src = disc
            .obs
            .get(&target.source)
            .filter(|s| s.state == ReadState::Present)
            .ok_or(EngineError::SourceBlocked {
                reason: "source-missing",
            })?;
        // the text started from the redacted view: put back the value of every untouched
        // redacted line, and refuse a marker that cannot be put back (the Raw Config rule)
        let bytes = crate::rawedit::restore_redacted(&src.bytes, &bytes)?;

        self.stage(Stage::Parse);
        let reader = entry
            .reader
            .as_ref()
            .ok_or(EngineError::NotWritable { rule: "reader" })?;
        // the two-source rule first (AMS-D29): with two sources nothing about either is writable
        let read_old = reader.read(&disc.obs)?;
        if read_old.parse_states.get(&target.source) == Some(&ParseState::Ambiguous) {
            return Err(EngineError::SourceBlocked {
                reason: "ambiguous",
            });
        }
        let read_new = reader.read(&with_bytes(&disc.obs, &target.source, &bytes))?;
        if !writable_parse(read_new.parse_states.get(&target.source)) {
            return Err(EngineError::RawInvalid);
        }
        if bytes == src.bytes {
            return Err(EngineError::NothingToDo);
        }
        // INV-8: Raw Config never changes the instruction references of the file
        if instruction_refs(&read_old) != instruction_refs(&read_new) {
            return Err(EngineError::InstructionSource);
        }
        self.stage(Stage::Plan);
        let desc = &entry.descriptor;
        let mut t = PlanTarget {
            adapter: desc.id.clone(),
            adapter_version: format!(
                "{}@{}.{}",
                desc.id.0, desc.contract.major, desc.contract.minor
            ),
            surfaces: file.surfaces.clone(),
            source: target.source.clone(),
            path: file.path.clone(),
            display: file.display.clone(),
            layer: file.scope,
            reload: row.reload,
            before: FileFp::of(&src.bytes),
            after: FileFp::of(&bytes),
            original: src.bytes.clone(),
            candidate: bytes,
            output: None,
            changes: Vec::new(),
            semantic: Vec::new(),
            preserved: Vec::new(),
            flags: Vec::new(),
            diff: Default::default(),
        };
        self.stage(Stage::SemanticDiff);
        t.diff = raw_diff(&self.redactor, &t.original, &t.candidate, false);
        let warnings = vec![PlanWarning {
            kind: WarningKind::RawEdit,
            needs_ack: true,
            subject: String::new(),
        }];
        Ok((t, warnings))
    }

    fn plan_restore(
        &self,
        operation: OperationId,
    ) -> Result<(Vec<PlanTarget>, Vec<PlanWarning>), EngineError> {
        let rec = self
            .ports
            .journal
            .load(operation)
            .map_err(|_| EngineError::RestoreUnavailable)?;
        let snapshot = match (rec.state, rec.snapshot) {
            (OpState::Succeeded | OpState::Recovered | OpState::PartialRecovery, Some(s)) => s,
            _ => return Err(EngineError::RestoreUnavailable),
        };
        self.ports
            .snapshots
            .verify(snapshot)
            .map_err(|_| EngineError::RestoreUnavailable)?;

        self.stage(Stage::Discover);
        let mut targets = Vec::new();
        let mut warnings = Vec::new();
        let mut discs: BTreeMap<AdapterId, Discovery> = BTreeMap::new();
        let mut work = Vec::new();
        for p in &rec.paths {
            let entry = self.entry(&p.adapter)?;
            let row = self.restore_row(&entry.descriptor, &p.source)?;
            if !discs.contains_key(&p.adapter) {
                discs.insert(p.adapter.clone(), self.ports.discover.discover(&p.adapter)?);
            }
            let disc = discs.get(&p.adapter).ok_or(EngineError::Discovery)?;
            let file = disc
                .file(&p.source)
                .cloned()
                .ok_or(EngineError::TargetNotFound)?;
            if file.linked {
                return Err(EngineError::LinkedSource);
            }
            work.push((p.clone(), entry, row.reload, file));
        }
        self.stage(Stage::Parse);
        for (p, entry, reload, file) in work {
            let disc = discs.get(&p.adapter).ok_or(EngineError::Discovery)?;
            let cur = self
                .ports
                .write
                .read(&file.path, MAX_READ)
                .map_err(|_| EngineError::Discovery)?;
            let want = self
                .ports
                .snapshots
                .open_entry(snapshot, &p.target)
                .map_err(|_| EngineError::RestoreUnavailable)?;
            if FileFp::of(&want) != p.before {
                return Err(EngineError::RestoreUnavailable);
            }
            if cur.fp == p.before {
                continue; // already the snapshot's bytes
            }
            let reader = entry
                .reader
                .as_ref()
                .ok_or(EngineError::NotWritable { rule: "reader" })?;
            let restored = reader.read(&with_bytes(&disc.obs, &p.source, &want))?;
            if !writable_parse(restored.parse_states.get(&p.source)) {
                return Err(EngineError::RestoreUnavailable);
            }
            if cur.fp != p.after {
                // the file changed after the operation wrote it: the restore overwrites a newer edit
                warnings.push(PlanWarning {
                    kind: WarningKind::ChangedSincePlan,
                    needs_ack: true,
                    subject: p.display.clone(),
                });
            }
            let desc = &entry.descriptor;
            targets.push(PlanTarget {
                adapter: desc.id.clone(),
                adapter_version: format!(
                    "{}@{}.{}",
                    desc.id.0, desc.contract.major, desc.contract.minor
                ),
                surfaces: file.surfaces.clone(),
                source: p.source.clone(),
                path: file.path.clone(),
                display: file.display.clone(),
                layer: file.scope,
                reload,
                before: cur.fp,
                after: FileFp::of(&want),
                original: cur.bytes,
                candidate: want,
                output: None,
                changes: Vec::new(),
                semantic: Vec::new(),
                preserved: Vec::new(),
                flags: Vec::new(),
                diff: Default::default(),
            });
        }
        if targets.is_empty() {
            return Err(EngineError::NothingToDo);
        }
        self.stage(Stage::Plan);
        self.stage(Stage::SemanticDiff);
        for t in &mut targets {
            t.diff = raw_diff(&self.redactor, &t.original, &t.candidate, false);
        }
        Ok((targets, warnings))
    }

    // ------------------------------------------------------------------------------------- confirm

    /// Consumes the confirm token of the review the user saw and opens the operation in the
    /// journal (`planned`, then `confirmed`). The token works once. A wrong token or a missing
    /// acknowledgement changes nothing.
    pub fn confirm(
        &self,
        id: PlanId,
        token: ConfirmToken,
        acknowledged: &[WarningKind],
    ) -> Result<OperationId, EngineError> {
        let plan = {
            let mut g = lock(&self.plans);
            let e = g.get_mut(&id).ok_or(EngineError::UnknownPlan)?;
            if e.state != EntryState::Planned || e.token != token {
                return Err(EngineError::BadToken);
            }
            if !e
                .plan
                .required_acks()
                .iter()
                .all(|k| acknowledged.contains(k))
            {
                return Err(EngineError::AckMissing);
            }
            e.state = EntryState::Confirming;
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
                .targets
                .iter()
                .map(|t| PathRecord {
                    target: t.path.clone(),
                    adapter: t.adapter.clone(),
                    source: t.source.clone(),
                    display: t.display.clone(),
                    before: t.before,
                    after: t.after,
                    progress: PathProgress::Pending,
                })
                .collect(),
            snapshot: None,
            code: None,
            restores: plan.restores,
            created: now,
            updated: now,
        };
        let begun = self
            .ports
            .journal
            .begin(rec)
            .and_then(|()| self.ports.journal.transition(op, OpState::Confirmed, None));
        let mut g = lock(&self.plans);
        match (begun, g.get_mut(&id)) {
            (Ok(()), Some(e)) => {
                e.state = EntryState::Confirmed(op);
                Ok(op)
            }
            (Err(_), Some(e)) => {
                e.state = EntryState::Planned;
                Err(EngineError::Journal)
            }
            _ => Err(EngineError::UnknownPlan),
        }
    }

    /// Drops a plan that was not applied. Before confirmation nothing was recorded; after it the
    /// operation ends as failed with the cancelled code. Nothing was written either way.
    pub fn cancel_plan(&self, id: PlanId) -> Result<(), EngineError> {
        let state = {
            let mut g = lock(&self.plans);
            let e = g.get_mut(&id).ok_or(EngineError::UnknownPlan)?;
            match e.state {
                EntryState::Planned | EntryState::Confirmed(_) | EntryState::Done => {}
                EntryState::Applied(_) => {}
                EntryState::Confirming | EntryState::Applying(_) => {
                    return Err(EngineError::BadRequest);
                }
            }
            let s = e.state;
            g.remove(&id);
            s
        };
        if let EntryState::Confirmed(op) = state {
            let _ = self
                .ports
                .journal
                .transition(op, OpState::Failed, Some("AMS-ENG-013"));
        }
        Ok(())
    }

    /// The audit list: operation records with their audit record, newest first.
    pub fn history(
        &self,
    ) -> Result<Vec<(OperationRecord, Option<crate::txports::AuditRecord>)>, EngineError> {
        Ok(self.ports.journal.history()?)
    }

    /// Whether an operation changed a skill folder: a folder operation carries a tree record.
    pub fn is_folder_operation(&self, op: OperationId) -> bool {
        matches!(self.ports.journal.tree(op), Ok(Some(_)))
    }

    /// Where snapshots live, as display text.
    pub fn snapshot_location(&self) -> String {
        self.ports.snapshots.location()
    }

    /// The total snapshot cap in bytes.
    pub fn snapshot_cap_bytes(&self) -> u64 {
        self.ports.snapshots.policy().cap_bytes
    }

    /// The plan the engine holds, for the review and the apply.
    pub fn plan(&self, id: PlanId) -> Option<Arc<Plan>> {
        lock(&self.plans).get(&id).map(|e| e.plan.clone())
    }

    // --------------------------------------------------------------------------------------- apply

    fn fail_pre(&self, op: OperationId, plan: &Plan, err: EngineError) -> ApplyError {
        let _ = self
            .ports
            .journal
            .transition(op, OpState::Failed, Some(err.code()));
        let _ = self.ports.journal.audit(self.audit_of(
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

    fn audit_of(
        &self,
        op: OperationId,
        plan: &Plan,
        result: AuditResult,
        snapshot: Option<SnapshotId>,
        codes: Vec<String>,
    ) -> AuditRecord {
        let mut adapters: Vec<String> = plan
            .targets
            .iter()
            .map(|t| t.adapter_version.clone())
            .collect();
        adapters.sort();
        adapters.dedup();
        AuditRecord {
            operation: op,
            plan: plan.id,
            kind: plan.kind,
            adapters,
            paths: plan
                .targets
                .iter()
                .map(|t| AuditPath {
                    target: t.path.clone(),
                    before: t.before,
                    after: if result == AuditResult::Succeeded {
                        t.after
                    } else {
                        t.before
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

    /// Runs a confirmed plan: snapshot, recheck, atomic write, reparse, audit, and recovery when a
    /// step fails after a file may have changed. `cancel` is honoured until the first write.
    pub fn apply(
        &self,
        id: PlanId,
        cancel: &CancelToken,
        sink: &mut dyn FnMut(ApplyEvent),
    ) -> Result<ApplyReport, ApplyError> {
        let (plan, op) = {
            let mut g = lock(&self.plans);
            let e = g.get_mut(&id).ok_or(EngineError::UnknownPlan)?;
            match e.state {
                EntryState::Confirmed(op) => {
                    e.state = EntryState::Applying(op);
                    (e.plan.clone(), op)
                }
                EntryState::Applied(op) => {
                    // reapplying an applied plan changes nothing and writes nothing (TST-36)
                    let plan = e.plan.clone();
                    drop(g);
                    return Ok(ApplyReport {
                        operation: op,
                        result: AuditResult::NoChange,
                        paths: plan
                            .targets
                            .iter()
                            .map(|t| (t.display.clone(), PathProgress::Verified))
                            .collect(),
                        snapshot: None,
                        reload: Vec::new(),
                        warnings: Vec::new(),
                    });
                }
                _ => return Err(EngineError::NotConfirmed.into()),
            }
        };
        let r = self.run(&plan, op, cancel, sink);
        let mut g = lock(&self.plans);
        if let Some(e) = g.get_mut(&id) {
            e.state = match &r {
                Ok(rep) if rep.result == AuditResult::Succeeded => EntryState::Applied(op),
                _ => EntryState::Done,
            };
        }
        r
    }

    fn emit(sink: &mut dyn FnMut(ApplyEvent), e: ApplyEvent) {
        sink(e);
    }

    fn progress(
        &self,
        sink: &mut dyn FnMut(ApplyEvent),
        op: OperationId,
        plan: &Plan,
        idx: usize,
        p: PathProgress,
    ) -> Result<(), EngineError> {
        self.ports
            .journal
            .set_progress(op, idx, p)
            .map_err(|_| EngineError::Journal)?;
        Self::emit(
            sink,
            ApplyEvent::Path {
                index: idx,
                total: plan.targets.len(),
                display: plan.targets[idx].display.clone(),
                progress: p,
            },
        );
        Ok(())
    }

    fn run(
        &self,
        plan: &Plan,
        op: OperationId,
        cancel: &CancelToken,
        sink: &mut dyn FnMut(ApplyEvent),
    ) -> Result<ApplyReport, ApplyError> {
        let j = &self.ports.journal;
        let stage = |s: Stage, sink: &mut dyn FnMut(ApplyEvent)| {
            self.stage(s);
            sink(ApplyEvent::Stage(s));
        };

        // ---- snapshot
        stage(Stage::Snapshot, sink);
        j.transition(op, OpState::Snapshotting, None)
            .map_err(|_| EngineError::Journal)?;
        if cancel.is_cancelled() {
            return Err(self.fail_pre(op, plan, EngineError::Cancelled));
        }
        let policy = self.ports.snapshots.policy();
        let infos = match self.ports.snapshots.list() {
            Ok(i) => i,
            Err(e) => return Err(self.fail_pre(op, plan, snapshot_failure(e))),
        };
        let prune = plan_prune(&infos, self.ports.clock.now(), plan.snapshot_bytes, &policy);
        if prune.would_pass_cap
            && prune.snapshot_count() > 0
            && self.ports.snapshots.prune(&prune).is_err()
        {
            return Err(self.fail_pre(op, plan, EngineError::SnapshotFailed));
        }
        let req = SnapshotRequest {
            operation: op,
            targets: plan.targets.iter().map(|t| t.path.clone()).collect(),
        };
        let info = match self.ports.snapshots.create(&req) {
            Ok(i) => i,
            Err(e) => return Err(self.fail_pre(op, plan, snapshot_failure(e))),
        };
        if j.set_snapshot(op, info.id).is_err() {
            return Err(self.fail_pre(op, plan, EngineError::Journal));
        }
        if self.ports.snapshots.verify(info.id).is_err() {
            return Err(self.fail_pre(op, plan, EngineError::SnapshotFailed));
        }
        for t in &plan.targets {
            // the copy must hold the bytes the plan was made from
            match self.ports.snapshots.open_entry(info.id, &t.path) {
                // a file that already holds the planned result is an applied plan (idempotence)
                Ok(b) if matches!(FileFp::of(&b), f if f == t.before || f == t.after) => {}
                Ok(_) => return Err(self.fail_pre(op, plan, EngineError::ExternalChange)),
                Err(_) => return Err(self.fail_pre(op, plan, EngineError::SnapshotFailed)),
            }
        }
        for idx in 0..plan.targets.len() {
            if let Err(e) = self.progress(sink, op, plan, idx, PathProgress::Snapshotted) {
                return Err(self.fail_pre(op, plan, e));
            }
        }
        if j.transition(op, OpState::Applying, None).is_err() {
            return Err(self.fail_pre(op, plan, EngineError::Journal));
        }

        // ---- recheck: nothing is written while any fingerprint differs
        stage(Stage::Recheck, sink);
        let mut todo = Vec::new();
        for (idx, t) in plan.targets.iter().enumerate() {
            let cur = match self.ports.write.fingerprint(&t.path) {
                Ok(c) => c,
                Err(_) => return Err(self.fail_pre(op, plan, EngineError::Discovery)),
            };
            if cur == t.before {
                todo.push(idx);
            } else if cur != t.after {
                return Err(self.fail_pre(op, plan, EngineError::ExternalChange));
            }
        }
        if cancel.is_cancelled() {
            return Err(self.fail_pre(op, plan, EngineError::Cancelled));
        }

        // ---- atomic write, one path at a time, with per-path progress
        stage(Stage::AtomicWrite, sink);
        let all_applied = todo.is_empty();
        for idx in &todo {
            let t = &plan.targets[*idx];
            let r = self.ports.write.write(
                &WriteRequest {
                    target: &t.path,
                    expected: &t.before,
                    bytes: &t.candidate,
                },
                &mut |_| {},
            );
            if let Err(e) = r {
                // the file may or may not have been replaced: recovery looks at the fingerprint
                let cause = match e {
                    WriteError::Changed => EngineError::ExternalChange,
                    WriteError::Linked => EngineError::LinkedSource,
                    _ => EngineError::WriteFailed,
                };
                return Err(self.fail_after_write(op, plan, cause, sink));
            }
            if let Err(e) = self.progress(sink, op, plan, *idx, PathProgress::Written) {
                return Err(self.fail_after_write(op, plan, e, sink));
            }
        }

        // ---- reparse: re-read through the adapter and check the planned change is there
        if j.transition(op, OpState::Verifying, None).is_err() {
            return Err(self.fail_after_write(op, plan, EngineError::Journal, sink));
        }
        stage(Stage::Reparse, sink);
        if let Err(e) = self.reparse(plan) {
            return Err(self.fail_after_write(op, plan, e, sink));
        }
        for idx in 0..plan.targets.len() {
            if let Err(e) = self.progress(sink, op, plan, idx, PathProgress::Verified) {
                return Err(self.fail_after_write(op, plan, e, sink));
            }
        }

        // ---- audit
        stage(Stage::Audit, sink);
        let result = if all_applied {
            AuditResult::NoChange
        } else {
            AuditResult::Succeeded
        };
        // the warnings the user acknowledged, as stable codes (the journal stores codes only)
        let mut codes: Vec<String> = plan
            .warnings
            .iter()
            .map(|w| crate::plan::warning_code(w.kind).to_owned())
            .collect();
        codes.sort();
        codes.dedup();
        if j.audit(self.audit_of(op, plan, result, Some(info.id), codes))
            .is_err()
        {
            return Err(self.fail_after_write(op, plan, EngineError::Journal, sink));
        }
        if j.transition(op, OpState::Succeeded, None).is_err() {
            return Err(self.fail_after_write(op, plan, EngineError::Journal, sink));
        }
        let _ = self.ports.snapshots.mark_known_good(info.id);
        // retention after success: the age rule only
        if let Ok(infos) = self.ports.snapshots.list() {
            let p = plan_prune(&infos, self.ports.clock.now(), 0, &policy).age_only(&infos);
            if !p.by_age.is_empty() {
                let _ = self.ports.snapshots.prune(&p);
            }
        }
        let mut reload: Vec<_> = plan.targets.iter().map(|t| t.reload).collect();
        reload.dedup();
        Ok(ApplyReport {
            operation: op,
            result,
            paths: plan
                .targets
                .iter()
                .map(|t| (t.display.clone(), PathProgress::Verified))
                .collect(),
            snapshot: Some(info.id),
            reload,
            warnings: plan.warnings.iter().map(|w| w.kind).collect(),
        })
    }

    /// Re-reads every target through its adapter and checks the bytes and the planned change.
    fn reparse(&self, plan: &Plan) -> Result<(), EngineError> {
        let mut discs: BTreeMap<AdapterId, Discovery> = BTreeMap::new();
        for t in &plan.targets {
            if !discs.contains_key(&t.adapter) {
                let d = self
                    .ports
                    .discover
                    .discover(&t.adapter)
                    .map_err(|_| EngineError::VerifyFailed)?;
                discs.insert(t.adapter.clone(), d);
            }
            let disc = discs.get(&t.adapter).ok_or(EngineError::VerifyFailed)?;
            let src = disc.obs.get(&t.source).ok_or(EngineError::VerifyFailed)?;
            if src.state != ReadState::Present || FileFp::of(&src.bytes) != t.after {
                return Err(EngineError::VerifyFailed);
            }
            let entry = self.entry(&t.adapter)?;
            let reader = entry.reader.as_ref().ok_or(EngineError::VerifyFailed)?;
            let read = reader
                .read(&disc.obs)
                .map_err(|_| EngineError::VerifyFailed)?;
            if !writable_parse(read.parse_states.get(&t.source)) {
                return Err(EngineError::VerifyFailed);
            }
            if let Some(out) = &t.output {
                let applier = entry.applier.as_ref().ok_or(EngineError::VerifyFailed)?;
                let v = applier
                    .verify(out, &disc.obs)
                    .map_err(|_| EngineError::VerifyFailed)?;
                if !v.reread_matches_plan {
                    return Err(EngineError::VerifyFailed);
                }
            }
        }
        Ok(())
    }

    fn fail_after_write(
        &self,
        op: OperationId,
        plan: &Plan,
        cause: EngineError,
        sink: &mut dyn FnMut(ApplyEvent),
    ) -> ApplyError {
        sink(ApplyEvent::Stage(Stage::Recover));
        let recovery = match self.run_recovery(op, Some(cause.code())) {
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
        let _ = plan;
        ApplyError {
            error: cause,
            recovery,
            operation: Some(op),
        }
    }

    // ---------------------------------------------------------------------------------- recovery

    /// Start-up: operations a crash left in snapshotting, applying, verifying or recovering become
    /// `recovery_required` (introduction 3.7). It changes no client file.
    pub fn startup(&self) -> Result<Vec<OperationId>, EngineError> {
        Ok(self.ports.journal.classify_interrupted()?)
    }

    /// Recovers one operation that is in `recovery_required`: restores every path that still holds
    /// the written bytes from the verified snapshot, through the guarded write path, re-parses and
    /// verifies it, and audits the result. A path that holds neither the old nor the new bytes
    /// changed externally and is reported, not overwritten.
    pub fn recover(&self, op: OperationId) -> Result<RecoveryReport, EngineError> {
        let rec = self.ports.journal.load(op)?;
        if rec.state != OpState::RecoveryRequired {
            return Err(EngineError::NotRecoverable);
        }
        self.stage(Stage::Recover);
        // a folder operation carries a tree record: its recovery restores the whole tree
        if self.ports.journal.tree(op)?.is_some() {
            return self.run_folder_recovery(op, None);
        }
        self.run_recovery(op, None)
    }

    fn run_recovery(
        &self,
        op: OperationId,
        cause: Option<&'static str>,
    ) -> Result<RecoveryReport, EngineError> {
        let j = &self.ports.journal;
        let rec = j.load(op)?;
        j.transition(op, OpState::Recovering, cause)?;
        let mut failed = false;
        let mut report = Vec::new();
        for idx in (0..rec.paths.len()).rev() {
            let p = &rec.paths[idx];
            let outcome = self.restore_path(&rec, p);
            let progress = match outcome {
                RestoreOutcome::Untouched => p.progress,
                RestoreOutcome::Restored => PathProgress::RolledBack,
                RestoreOutcome::Failed => {
                    failed = true;
                    PathProgress::RollbackFailed
                }
            };
            if progress != p.progress {
                j.set_progress(op, idx, progress)?;
            }
            report.push((p.display.clone(), progress));
        }
        report.reverse();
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
        j.audit(AuditRecord {
            operation: op,
            plan: rec.plan,
            kind: rec.kind,
            adapters: {
                let mut a: Vec<String> = rec
                    .paths
                    .iter()
                    .filter_map(|p| self.entry(&p.adapter).ok())
                    .map(|e| {
                        format!(
                            "{}@{}.{}",
                            e.descriptor.id.0,
                            e.descriptor.contract.major,
                            e.descriptor.contract.minor
                        )
                    })
                    .collect();
                a.sort();
                a.dedup();
                a
            },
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

    fn restore_path(&self, rec: &OperationRecord, p: &PathRecord) -> RestoreOutcome {
        let Ok(cur) = self.ports.write.fingerprint(&p.target) else {
            return RestoreOutcome::Failed;
        };
        if cur == p.before {
            return RestoreOutcome::Untouched;
        }
        if cur != p.after {
            // neither the old nor the new bytes: changed by someone else, never overwritten. When
            // AMS had not written the path yet, the change is not AMS's to report as a failure.
            return if p.progress >= PathProgress::Written {
                RestoreOutcome::Failed
            } else {
                RestoreOutcome::Untouched
            };
        }
        let Some(snap) = rec.snapshot else {
            return RestoreOutcome::Failed;
        };
        let Ok(bytes) = self.ports.snapshots.open_entry(snap, &p.target) else {
            return RestoreOutcome::Failed;
        };
        if FileFp::of(&bytes) != p.before {
            return RestoreOutcome::Failed;
        }
        let written = self.ports.write.write(
            &WriteRequest {
                target: &p.target,
                expected: &cur,
                bytes: &bytes,
            },
            &mut |_| {},
        );
        if written.is_err() {
            return RestoreOutcome::Failed;
        }
        // verify: the exact bytes are back and the adapter reads them as it reads the snapshot
        if self.ports.write.fingerprint(&p.target) != Ok(p.before) {
            return RestoreOutcome::Failed;
        }
        if self.reparse_matches(p, &bytes) {
            RestoreOutcome::Restored
        } else {
            RestoreOutcome::Failed
        }
    }

    fn reparse_matches(&self, p: &PathRecord, snapshot_bytes: &[u8]) -> bool {
        let Ok(entry) = self.entry(&p.adapter) else {
            return false;
        };
        let Some(reader) = entry.reader.as_ref() else {
            return false;
        };
        let Ok(disc) = self.ports.discover.discover(&p.adapter) else {
            return false;
        };
        let Ok(now) = reader.read(&disc.obs) else {
            return false;
        };
        let Ok(then) = reader.read(&with_bytes(&disc.obs, &p.source, snapshot_bytes)) else {
            return false;
        };
        now.parse_states.get(&p.source) == then.parse_states.get(&p.source)
    }
}

enum RestoreOutcome {
    Untouched,
    Restored,
    Failed,
}

pub(crate) fn lock_snapshot(ports: &Ports, op: OperationId) -> Option<SnapshotId> {
    ports.journal.load(op).ok().and_then(|r| r.snapshot)
}

/// A domain request after its target is known.
#[derive(Clone, Debug)]
enum Item {
    Add {
        artifact: ams_adapter_api::model::McpArtifactSpec,
        on_conflict: Option<ConflictAction>,
        carried: CarryNote,
    },
    Update {
        name: String,
        change: ams_adapter_api::model::BindingChange,
    },
    Disable {
        name: String,
    },
    Remove {
        name: String,
    },
}

impl Item {
    /// An add that becomes an update on a name conflict also needs the update operation declared.
    fn second_operation(&self) -> Option<CapOperation> {
        match self {
            Item::Add {
                on_conflict:
                    Some(ConflictAction::OverwriteTarget | ConflictAction::MergeSupportedFields),
                ..
            } => Operation::UpdateBinding.capability(),
            _ => None,
        }
    }
}

struct Prepared<'e> {
    target: TargetRef,
    item: Item,
    entry: &'e AdapterEntry,
    reload: ams_adapter_api::capability::Reload,
    disc: Discovery,
    file: crate::txports::DiscoveredFile,
    read: ReadOutput,
}

/// Referenced here so the interrupted code stays one constant in one place.
const _: &str = CODE_INTERRUPTED;
const _: fn(&TargetPath) = |_| {};
