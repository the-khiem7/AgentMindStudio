//! The write side of the application service: the engine over the real ports, built when the user
//! switches to Standard mode and never before (INV-16). Discovery is rebuilt from the host
//! environment of each scan, the guarded write keeps its lock files in the AMS data folder, the
//! snapshot store keeps its copies there under the retention policy with the 5 GiB cap, and the
//! journal and the snapshot index live in the metadata database with tokenized paths only. Every
//! mutating port sits behind the same mode gate, so a switch back to read-only stops writes at once.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use ams_adapter_api::model::{AdapterId, ArtifactKind as AdapterKind, McpArtifactSpec};
use ams_adapter_api::tokens::EnvSnapshot;
use ams_core::conflict::CarryNote;
use ams_core::engine::{Engine, Ports as EnginePorts};
use ams_core::error::{EngineError, Recovery};
use ams_core::folderports::{
    FolderObservation, FolderPort, FolderStage, FolderTarget, FolderWriteError, FolderWriteRequest,
    ResolvedRoot, Settled, TreeSnapshotInfo, TreeSnapshotRequest,
};
use ams_core::inventory::{ItemId, ItemKind};
use ams_core::mode::ModeSwitch;
use ams_core::ops::{OperationId, SnapshotId, TargetPath};
use ams_core::plan::TargetRef;
use ams_core::ports::ModeGate;
use ams_core::present;
use ams_core::redact::Redactor;
use ams_core::service::{ItemResolver, ResolvedItem, WriteApp};
use ams_core::tree::{TreeCaps, TreeState};
use ams_core::txports::{
    AuditRecord, ClockIds, DiscoverPort, Discovery, JournalError, JournalPort, OperationRecord,
    PathProgress, PortFailure, PrunePlan, RetentionPolicy, SnapshotError, SnapshotInfo,
    SnapshotPort, SnapshotRequest, TreeRecord,
};
use ams_core::versions::DetectedVersions;
use ams_platform::clockids::SystemClockIds;
use ams_platform::filediscover::FileDiscover;
use ams_platform::filesnap::{FileSnapshots, SnapHook};
use ams_platform::filewrite::{FileWrite, GatedWrite, WriteHook};
use ams_platform::folderwrite::{FolderAccess, FolderHook, GatedFolders};
use ams_registry::Registry;
use ams_service_api::{CancelToken, ServiceError, WriteService};
use ams_store::journal::SqliteJournal;
use ams_view::{
    ApplyEvent, ApplyOutcome, ArtifactKind, ClientId, CompareView, CoverageActionsView,
    HistoryView, ItemKey, OpId, PlanId, PlanReview, ReloadGuidanceView, WarningKind,
    WritePlanRequest,
};

use super::model::{Key, Text, adapter_of_client, decode_key};
use super::tokens::Tokenizer;
use super::{Inner, lock};

/// Test seams and overrides of the write side. The product uses the defaults.
#[derive(Clone, Default)]
pub struct WriteHooks {
    /// Called at each step of a guarded write; `Some(os error)` fails the write there.
    pub write: Option<Arc<WriteHook>>,
    /// Called inside a snapshot create; `Some(os error)` fails it.
    pub snapshot: Option<Arc<SnapHook>>,
    /// The retention policy of the snapshots; the default is 30 days, 20 per target, 5 GiB.
    pub policy: Option<RetentionPolicy>,
    /// How long a write waits for the AMS lock of its file.
    pub lock_wait: Option<Duration>,
    /// Time and identifier source; the system clock by default.
    pub clock: Option<Arc<dyn ClockIds>>,
    /// Called at each point of a guarded folder write (a skill install, update or remove); `Some(fault)`
    /// fails or crashes the write there.
    pub folder: Option<Arc<FolderHook>>,
    /// The seams of the skills side (the runner folder, `node`, an offline install, the search endpoint).
    pub skills: super::skills::SkillsOptions,
}

impl std::fmt::Debug for WriteHooks {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("WriteHooks")
    }
}

// ----------------------------------------------------------------------------- discovery

/// Discovery over the host environment of the last scan. The platform discovery is built again
/// for each call, so it holds no state between two plans.
pub(crate) struct LiveDiscover {
    registry: Arc<Registry>,
    env: Mutex<EnvSnapshot>,
}

impl LiveDiscover {
    pub(crate) fn new(registry: Arc<Registry>, env: EnvSnapshot) -> Self {
        Self {
            registry,
            env: Mutex::new(env),
        }
    }

    /// The environment of the scan that just finished.
    pub(crate) fn set_env(&self, env: EnvSnapshot) {
        *lock(&self.env) = env;
    }
}

impl DiscoverPort for LiveDiscover {
    fn discover(&self, adapter: &AdapterId) -> Result<Discovery, PortFailure> {
        let env = lock(&self.env).clone();
        FileDiscover::new(Arc::clone(&self.registry), env).discover(adapter)
    }
}

/// The detected client versions of the last scan, for the plan-time gate (INV-7): the version a
/// scan read from the install of each surface, never a version typed in or remembered.
struct ScanVersions {
    inner: Arc<Mutex<Inner>>,
}

impl DetectedVersions for ScanVersions {
    fn version(
        &self,
        adapter: &AdapterId,
        surface: &ams_adapter_api::model::SurfaceId,
    ) -> Option<String> {
        let sc = lock(&self.inner).last.clone()?;
        super::phase3::version_of(&sc.detections, adapter, surface).map(str::to_owned)
    }
}

// ----------------------------------------------------------------------------- folders

/// The folder port over the host environment of the last scan, behind the mode gate. The real port
/// is built again when a scan finishes, so a changed environment variable is honoured; a write that
/// is running keeps the port it started with.
struct LiveFolders {
    registry: Arc<Registry>,
    lock_dir: PathBuf,
    gate: ModeGate,
    hook: Option<Arc<FolderHook>>,
    current: Mutex<Arc<GatedFolders<FolderAccess>>>,
}

impl LiveFolders {
    fn new(
        registry: Arc<Registry>,
        env: EnvSnapshot,
        lock_dir: PathBuf,
        gate: ModeGate,
        hook: Option<Arc<FolderHook>>,
    ) -> Self {
        let current = Self::make(&registry, env, &lock_dir, &gate, hook.as_ref());
        Self {
            registry,
            lock_dir,
            gate,
            hook,
            current: Mutex::new(current),
        }
    }

    fn make(
        registry: &Arc<Registry>,
        env: EnvSnapshot,
        lock_dir: &Path,
        gate: &ModeGate,
        hook: Option<&Arc<FolderHook>>,
    ) -> Arc<GatedFolders<FolderAccess>> {
        let mut access = FolderAccess::new(Arc::clone(registry), env, lock_dir);
        if let Some(h) = hook {
            let h = Arc::clone(h);
            access = access.with_hook(move |point, path| h(point, path));
        }
        Arc::new(GatedFolders::new(access, gate.clone()))
    }

    fn set_env(&self, env: EnvSnapshot) {
        *lock(&self.current) = Self::make(
            &self.registry,
            env,
            &self.lock_dir,
            &self.gate,
            self.hook.as_ref(),
        );
    }

    fn port(&self) -> Arc<GatedFolders<FolderAccess>> {
        Arc::clone(&lock(&self.current))
    }
}

impl FolderPort for LiveFolders {
    fn resolve_root(
        &self,
        adapter: &AdapterId,
        source: &ams_adapter_api::model::SourceId,
    ) -> Result<ResolvedRoot, PortFailure> {
        self.port().resolve_root(adapter, source)
    }
    fn observe(
        &self,
        target: &FolderTarget,
        caps: &TreeCaps,
    ) -> Result<FolderObservation, PortFailure> {
        self.port().observe(target, caps)
    }
    fn write(
        &self,
        req: &FolderWriteRequest<'_>,
        stage: &mut dyn FnMut(FolderStage),
    ) -> Result<TreeState, FolderWriteError> {
        self.port().write(req, stage)
    }
    fn settle(&self, target: &FolderTarget) -> Result<Settled, PortFailure> {
        self.port().settle(target)
    }
    fn root_parent_exists(&self, root: &TargetPath) -> bool {
        self.port().root_parent_exists(root)
    }
    fn remove_empty_root(&self, root: &TargetPath) -> Result<bool, PortFailure> {
        self.port().remove_empty_root(root)
    }
}

// ----------------------------------------------------------------------------- journal
/// The journal with path tokens: the engine passes and receives resolved paths, the database
/// stores token paths.
struct TokenJournal {
    inner: Arc<SqliteJournal>,
    tok: Arc<Tokenizer>,
}

impl TokenJournal {
    fn to_token(&self, t: &TargetPath) -> TargetPath {
        TargetPath(self.tok.token(&t.0))
    }
    fn to_path(&self, t: &TargetPath) -> TargetPath {
        TargetPath(self.tok.path(&t.0))
    }
    fn record_out(&self, mut r: OperationRecord) -> OperationRecord {
        for p in &mut r.paths {
            p.target = self.to_path(&p.target);
        }
        r
    }
    fn audit_out(&self, mut a: AuditRecord) -> AuditRecord {
        for p in &mut a.paths {
            p.target = self.to_path(&p.target);
        }
        a
    }
}

impl JournalPort for TokenJournal {
    fn begin(&self, mut record: OperationRecord) -> Result<(), JournalError> {
        for p in &mut record.paths {
            p.target = self.to_token(&p.target);
        }
        self.inner.begin(record)
    }
    fn transition(
        &self,
        op: OperationId,
        to: ams_core::ops::OpState,
        code: Option<&str>,
    ) -> Result<(), JournalError> {
        self.inner.transition(op, to, code)
    }
    fn set_snapshot(&self, op: OperationId, snapshot: SnapshotId) -> Result<(), JournalError> {
        self.inner.set_snapshot(op, snapshot)
    }
    fn set_after(
        &self,
        op: OperationId,
        index: usize,
        after: ams_core::ops::FileFp,
    ) -> Result<(), JournalError> {
        self.inner.set_after(op, index, after)
    }
    fn set_progress(
        &self,
        op: OperationId,
        index: usize,
        progress: PathProgress,
    ) -> Result<(), JournalError> {
        self.inner.set_progress(op, index, progress)
    }
    fn load(&self, op: OperationId) -> Result<OperationRecord, JournalError> {
        self.inner.load(op).map(|r| self.record_out(r))
    }
    fn set_tree(&self, op: OperationId, mut tree: TreeRecord) -> Result<(), JournalError> {
        tree.folder = self.to_token(&tree.folder);
        self.inner.set_tree(op, tree)
    }
    fn tree(&self, op: OperationId) -> Result<Option<TreeRecord>, JournalError> {
        Ok(self.inner.tree(op)?.map(|mut t| {
            t.folder = self.to_path(&t.folder);
            t
        }))
    }
    fn set_progress_all(
        &self,
        op: OperationId,
        progress: PathProgress,
    ) -> Result<(), JournalError> {
        self.inner.set_progress_all(op, progress)
    }
    fn open_operations(&self) -> Result<Vec<OperationRecord>, JournalError> {
        Ok(self
            .inner
            .open_operations()?
            .into_iter()
            .map(|r| self.record_out(r))
            .collect())
    }
    fn audit(&self, mut record: AuditRecord) -> Result<(), JournalError> {
        for p in &mut record.paths {
            p.target = self.to_token(&p.target);
        }
        self.inner.audit(record)
    }
    fn history(&self) -> Result<Vec<(OperationRecord, Option<AuditRecord>)>, JournalError> {
        Ok(self
            .inner
            .history()?
            .into_iter()
            .map(|(r, a)| (self.record_out(r), a.map(|a| self.audit_out(a))))
            .collect())
    }
}

// ----------------------------------------------------------------------------- snapshots

/// The file snapshot store with its index in the metadata database. A snapshot is indexed with the
/// same token text the journal uses for the path, and a failure to index it removes the copy again.
struct IndexedSnapshots {
    files: FileSnapshots,
    journal: Arc<SqliteJournal>,
    tok: Arc<Tokenizer>,
    gate: ModeGate,
}

impl IndexedSnapshots {
    fn check(&self) -> Result<(), SnapshotError> {
        self.gate
            .check_mutation()
            .map_err(|_| SnapshotError::ReadOnly)
    }
}

impl SnapshotPort for IndexedSnapshots {
    fn create(&self, req: &SnapshotRequest) -> Result<SnapshotInfo, SnapshotError> {
        self.check()?;
        let info = self.files.create(req)?;
        let index = self.files.entries(info.id).and_then(|mut entries| {
            for e in &mut entries {
                e.token = self.tok.token(&e.token);
            }
            self.journal
                .record_snapshot(req.operation, info.id, &entries)
                .map_err(|_| SnapshotError::Incomplete)
        });
        if let Err(e) = index {
            // a copy that is not indexed is not a restore point: take it away again
            let undo = PrunePlan {
                by_age: vec![info.id],
                ..PrunePlan::default()
            };
            let _ = self.files.prune(&undo);
            return Err(e);
        }
        Ok(info)
    }
    fn create_tree(&self, req: &TreeSnapshotRequest) -> Result<SnapshotInfo, SnapshotError> {
        self.check()?;
        let info = self.files.create_tree(req)?;
        let index = self.files.entries(info.id).and_then(|mut entries| {
            for e in &mut entries {
                e.token = self.tok.token(&e.token);
            }
            let mut tree = self
                .files
                .tree_of(info.id)?
                .ok_or(SnapshotError::Incomplete)?;
            tree.folder = TargetPath(self.tok.token(&tree.folder.0));
            self.journal
                .record_snapshot_tree(req.operation, info.id, &entries, &tree)
                .map_err(|_| SnapshotError::Incomplete)
        });
        if let Err(e) = index {
            // a copy that is not indexed is not a restore point: take it away again
            let undo = PrunePlan {
                by_age: vec![info.id],
                ..PrunePlan::default()
            };
            let _ = self.files.prune(&undo);
            return Err(e);
        }
        Ok(info)
    }
    fn tree_of(&self, id: SnapshotId) -> Result<Option<TreeSnapshotInfo>, SnapshotError> {
        self.files.tree_of(id)
    }
    fn verify(&self, id: SnapshotId) -> Result<(), SnapshotError> {
        self.files.verify(id)
    }
    fn open_entry(&self, id: SnapshotId, target: &TargetPath) -> Result<Vec<u8>, SnapshotError> {
        self.check()?;
        self.files.open_entry(id, target)
    }
    fn list(&self) -> Result<Vec<SnapshotInfo>, SnapshotError> {
        self.files.list()
    }
    fn mark_known_good(&self, id: SnapshotId) -> Result<(), SnapshotError> {
        self.check()?;
        self.files.mark_known_good(id)?;
        self.journal
            .mark_known_good(id)
            .map_err(|_| SnapshotError::Incomplete)
    }
    fn prune(&self, plan: &PrunePlan) -> Result<u64, SnapshotError> {
        self.check()?;
        self.files.prune(plan)
    }
    fn location(&self) -> String {
        self.files.location()
    }
    fn policy(&self) -> RetentionPolicy {
        self.files.policy()
    }
}

// ----------------------------------------------------------------------------- resolver

/// Turns an item key of the last scan into the binding the engine writes through. The portable
/// definition is read again from the file through the adapter, because the inventory holds
/// redacted values only.
#[derive(Clone)]
pub(crate) struct ServiceResolver {
    inner: Arc<Mutex<Inner>>,
    registry: Arc<Registry>,
    discover: Arc<LiveDiscover>,
}

impl ServiceResolver {
    fn candidates(&self, key: ItemKey) -> Vec<(ItemId, Option<ClientId>)> {
        let Some((generation, k)) = decode_key(key) else {
            return Vec::new();
        };
        let Some(sc) = lock(&self.inner).last.clone() else {
            return Vec::new();
        };
        if sc.generation & 0xFFFF != generation {
            return Vec::new();
        }
        match k {
            Key::Item(n, client) => vec![(ItemId(n), client)],
            Key::Group(kind, n) => usize::try_from(n)
                .ok()
                .and_then(|n| sc.groups_of(kind).get(n))
                .map(|g| g.items.iter().map(|i| (*i, None)).collect())
                .unwrap_or_default(),
            _ => Vec::new(),
        }
    }

    fn has_write_row(&self, c: &ams_core::inventory::Consumer) -> bool {
        self.registry.adapter(&c.adapter).is_some_and(|e| {
            e.descriptor.rows.iter().any(|r| {
                r.surface == c.surface
                    && r.source == c.decl
                    && r.artifact == AdapterKind::McpServer
                    && r.write.is_some()
            })
        })
    }

    fn build(&self, id: ItemId, client: Option<ClientId>) -> Option<ResolvedItem> {
        let sc = lock(&self.inner).last.clone()?;
        let item = sc.item(id)?;
        if item.kind != ItemKind::Mcp || item.read_only || item.linked {
            return None;
        }
        let source = sc.inv.sources.get(item.source)?;
        let wanted = client.map(adapter_of_client);
        let mine = |c: &&ams_core::inventory::Consumer| {
            item.adapters.contains(&c.adapter) && wanted.is_none_or(|w| c.adapter.0 == w)
        };
        // the surface that holds the verified write row is the target; the other surfaces that
        // read the same file stay read only and are named in the plan
        let consumer = source
            .consumers
            .iter()
            .filter(mine)
            .find(|c| self.has_write_row(c))
            .or_else(|| source.consumers.iter().find(mine))?;
        let disc = self.discover.discover(&consumer.adapter).ok()?;
        let reader = self.registry.adapter(&consumer.adapter)?.reader.as_ref()?;
        let read = reader.read(&disc.obs).ok()?;
        let art = read
            .mcp
            .iter()
            .find(|m| m.source == consumer.decl && m.name == item.name)?;
        Some(ResolvedItem {
            target: TargetRef {
                adapter: consumer.adapter.clone(),
                surface: consumer.surface.clone(),
                source: consumer.decl.clone(),
            },
            name: item.name.clone(),
            artifact: McpArtifactSpec {
                name: art.name.clone(),
                transport: art.transport.clone(),
                enabled: art.enabled,
            },
            carried: CarryNote::from_artifact(art),
        })
    }
}

/// One server as the client file holds it, for the export of a setup file: the adapter's reading and
/// the bytes of the file it came from. It never leaves the service and is not Debug.
pub(crate) struct RawServer {
    pub artifact: ams_adapter_api::model::McpArtifact,
    pub bytes: Vec<u8>,
    pub toml: bool,
    pub clients: Vec<ClientId>,
}

impl ServiceResolver {
    /// The first binding behind the key that can be read, whatever its write row (an export changes
    /// no client file, so a read-only client is a valid source).
    pub(crate) fn raw_server(&self, key: ItemKey) -> Option<RawServer> {
        self.candidates(key)
            .into_iter()
            .find_map(|(id, c)| self.build_raw(id, c))
    }

    fn build_raw(&self, id: ItemId, client: Option<ClientId>) -> Option<RawServer> {
        let sc = lock(&self.inner).last.clone()?;
        let item = sc.item(id)?;
        if item.kind != ItemKind::Mcp || item.linked {
            return None;
        }
        let source = sc.inv.sources.get(item.source)?;
        let wanted = client.map(adapter_of_client);
        let consumer = source.consumers.iter().find(|c| {
            item.adapters.contains(&c.adapter) && wanted.is_none_or(|w| c.adapter.0 == w)
        })?;
        let disc = self.discover.discover(&consumer.adapter).ok()?;
        let file = disc.file(&consumer.decl)?;
        if file.linked {
            return None;
        }
        let reader = self.registry.adapter(&consumer.adapter)?.reader.as_ref()?;
        let read = reader.read(&disc.obs).ok()?;
        let art = read
            .mcp
            .iter()
            .find(|m| m.source == consumer.decl && m.name == item.name)?
            .clone();
        let bytes = disc.obs.get(&consumer.decl)?.bytes.clone();
        Some(RawServer {
            artifact: art,
            bytes,
            toml: file.path.0.to_ascii_lowercase().ends_with(".toml"),
            clients: super::model::clients_of(item),
        })
    }
}

impl ItemResolver for ServiceResolver {
    fn resolve(&self, item: ItemKey) -> Option<ResolvedItem> {
        self.candidates(item)
            .into_iter()
            .find_map(|(id, c)| self.build(id, c))
    }

    fn resolve_all(&self, item: ItemKey) -> Vec<ResolvedItem> {
        self.candidates(item)
            .into_iter()
            .filter_map(|(id, c)| self.build(id, c))
            .collect()
    }

    fn target_for(&self, client: ClientId) -> Option<TargetRef> {
        let entry = self
            .registry
            .adapter(&AdapterId(adapter_of_client(client).to_owned()))?;
        let rows = || {
            entry
                .descriptor
                .rows
                .iter()
                .filter(|r| r.artifact == AdapterKind::McpServer)
        };
        // the first row with a write table, else the first MCP row (the engine then refuses it)
        let row = rows()
            .find(|r| r.write.is_some())
            .or_else(|| rows().next())?;
        Some(TargetRef {
            adapter: entry.descriptor.id.clone(),
            surface: row.surface.clone(),
            source: row.source.clone(),
        })
    }
}

// ----------------------------------------------------------------------------- the side

/// What the service needs to build the write side.
pub(crate) struct WriteParts {
    pub registry: Arc<Registry>,
    pub inner: Arc<Mutex<Inner>>,
    pub env: EnvSnapshot,
    pub data_dir: PathBuf,
    pub tokenizer: Tokenizer,
    pub hooks: WriteHooks,
}

/// The write side. It exists from the start of the service and answers every call, but holds no
/// engine until the first switch to Standard mode; before that, and after a switch back, every
/// call that could change a file is refused with the read-only text.
pub struct WriteSide {
    gate: ModeGate,
    journal: Arc<SqliteJournal>,
    tok: Arc<Tokenizer>,
    discover: Arc<LiveDiscover>,
    folders: Arc<LiveFolders>,
    parts: WriteParts,
    clock: Arc<dyn ClockIds>,
    app: Mutex<Option<Arc<WriteApp<ServiceResolver>>>>,
    redactor: Redactor,
    /// The setup file side, for an import plan (WritePlanRequest::AddFromSetup).
    setup: Mutex<std::sync::Weak<super::setup::SetupSide>>,
}

impl std::fmt::Debug for WriteSide {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("WriteSide")
    }
}

pub(crate) fn read_only_error() -> ServiceError {
    present::user_facing(&EngineError::ReadOnly, Recovery::NotNeeded)
}

fn store_error() -> ServiceError {
    present::user_facing(&EngineError::Journal, Recovery::NotNeeded)
}

impl WriteSide {
    /// Opens the journal in the metadata database. Operations a crash left half done become
    /// `recovery_required` here, so the Activity screen shows them in either mode.
    pub(crate) fn open(parts: WriteParts, db_path: &Path) -> Result<Self, ServiceError> {
        let clock: Arc<dyn ClockIds> = parts
            .hooks
            .clock
            .clone()
            .unwrap_or_else(|| Arc::new(SystemClockIds::new()));
        let journal =
            Arc::new(SqliteJournal::open(db_path, Arc::clone(&clock)).map_err(|_| store_error())?);
        let discover = Arc::new(LiveDiscover::new(
            Arc::clone(&parts.registry),
            parts.env.clone(),
        ));
        let gate = ModeGate::new_read_only();
        let folders = Arc::new(LiveFolders::new(
            Arc::clone(&parts.registry),
            parts.env.clone(),
            parts.data_dir.join("locks"),
            gate.clone(),
            parts.hooks.folder.clone(),
        ));
        Ok(Self {
            gate,
            journal,
            tok: Arc::new(parts.tokenizer.clone()),
            discover,
            folders,
            parts,
            clock,
            app: Mutex::new(None),
            redactor: Redactor::new(),
            setup: Mutex::new(std::sync::Weak::new()),
        })
    }

    /// True while no write can happen.
    pub fn is_read_only(&self) -> bool {
        self.gate.is_read_only()
    }

    /// Operations that need recovery after an interrupted run, as the journal found them at start.
    pub fn interrupted_at_start(&self) -> usize {
        self.journal.interrupted_at_open().len()
    }

    /// The scan that just finished has this environment: later plans resolve sources with it.
    pub(crate) fn scan_finished(&self, env: EnvSnapshot) {
        self.folders.set_env(env.clone());
        self.discover.set_env(env);
    }

    /// Switches to Standard mode: builds the engine on the first call and opens the gate.
    pub(crate) fn enable(&self) -> Result<(), ServiceError> {
        let mut app = lock(&self.app);
        if app.is_none() {
            let engine = self.build_engine();
            let resolver = self.resolver();
            *app = Some(Arc::new(WriteApp::new(Arc::new(engine), resolver)));
        }
        self.gate
            .allow_writes(&ModeSwitch::grant_write_after_confirmation());
        Ok(())
    }

    /// Switches back to read-only: every mutating port refuses from the next call on.
    pub(crate) fn disable(&self) {
        self.gate.deny_writes();
    }

    fn build_engine(&self) -> Engine {
        let hooks = &self.parts.hooks;
        let data = &self.parts.data_dir;
        let mut fw = FileWrite::new(data.join("locks"));
        if let Some(w) = hooks.lock_wait {
            fw = fw.with_lock_wait(w);
        }
        if let Some(h) = hooks.write.clone() {
            fw = fw.with_hook(move |point, path| h(point, path));
        }
        let mut snaps = FileSnapshots::new(
            data.join("snapshots"),
            Arc::clone(&self.clock),
            hooks.policy.unwrap_or_default(),
        );
        if let Some(h) = hooks.snapshot.clone() {
            snaps = snaps.with_hook(move |point| h(point));
        }
        // a snapshot folder without a manifest is what a crash during a copy leaves: not a
        // restore point, removed before the first new one (one AMS instance runs at a time)
        match snaps.sweep_orphans() {
            Ok(0) => {}
            Ok(n) => tracing::info!(code = "snapshot_orphans_removed", count = n),
            Err(_) => tracing::warn!(code = "snapshot_orphan_sweep_failed"),
        }
        let ports = EnginePorts {
            discover: Arc::clone(&self.discover) as Arc<dyn DiscoverPort>,
            write: Arc::new(GatedWrite::new(fw, self.gate.clone())),
            snapshots: Arc::new(IndexedSnapshots {
                files: snaps,
                journal: Arc::clone(&self.journal),
                tok: Arc::clone(&self.tok),
                gate: self.gate.clone(),
            }),
            journal: Arc::new(TokenJournal {
                inner: Arc::clone(&self.journal),
                tok: Arc::clone(&self.tok),
            }),
            clock: Arc::clone(&self.clock),
        };
        Engine::new(
            Arc::clone(&self.parts.registry),
            ports,
            &ModeSwitch::grant_write_after_confirmation(),
        )
        .with_versions(Arc::new(ScanVersions {
            inner: Arc::clone(&self.parts.inner),
        }))
        .with_folders(Arc::clone(&self.folders) as Arc<dyn FolderPort>)
    }

    /// The engine behind the service, when Standard mode was switched on at least once. It is the
    /// one engine of the product: the skill folder writes use it until a later phase gives them a
    /// request on the service. Every port in it is behind the same mode gate.
    pub fn engine(&self) -> Result<Arc<Engine>, ServiceError> {
        Ok(Arc::clone(self.app()?.engine()))
    }

    /// The folder port of the write side: the real folder writer over the host environment of the last
    /// scan, behind the same mode gate. The skills engine installs through it.
    pub(crate) fn folder_port(&self) -> Arc<dyn FolderPort> {
        Arc::clone(&self.folders) as Arc<dyn FolderPort>
    }

    /// The write application, when Standard mode is on.
    fn app(&self) -> Result<Arc<WriteApp<ServiceResolver>>, ServiceError> {
        if self.gate.is_read_only() {
            return Err(read_only_error());
        }
        lock(&self.app).clone().ok_or_else(read_only_error)
    }
}

impl WriteSide {
    /// Raw Config starts from the redacted view of the file. Every line the user left exactly as
    /// the view showed it gets its original line back, so a hidden value is kept; a marker on any
    /// other line is refused before a plan exists. The engine checks again that no marker remains.
    fn unredact(&self, item: ItemKey, text: String) -> Result<String, ServiceError> {
        if !text.contains(ams_core::redact::MARKER) {
            return Ok(text);
        }
        let refused = || present::user_facing(&EngineError::RedactionMarker, Recovery::NotNeeded);
        let resolver = self.resolver();
        let target = resolver.resolve(item).map(|r| r.target).ok_or_else(|| {
            present::user_facing(&EngineError::TargetNotFound, Recovery::NotNeeded)
        })?;
        let disc = self
            .discover
            .discover(&target.adapter)
            .map_err(|_| present::user_facing(&EngineError::Discovery, Recovery::NotNeeded))?;
        let original = disc
            .obs
            .get(&target.source)
            .map(|s| s.bytes.clone())
            .ok_or_else(refused)?;
        let shown = super::raw::redact_raw(&self.redactor, &String::from_utf8_lossy(&original));
        ams_core::rawedit::restore_from_view(&original, &shown, &text).map_err(|_| refused())
    }

    /// The setup file side that plans an import; set once by SetupSide::new.
    pub(crate) fn attach_setup(&self, side: &Arc<super::setup::SetupSide>) {
        *lock(&self.setup) = Arc::downgrade(side);
    }

    /// The write application, for the import plan of the setup side.
    pub(crate) fn write_app(&self) -> Result<Arc<WriteApp<ServiceResolver>>, ServiceError> {
        self.app()
    }

    pub(crate) fn parts(&self) -> &WriteParts {
        &self.parts
    }

    pub(crate) fn resolver(&self) -> ServiceResolver {
        ServiceResolver {
            inner: Arc::clone(&self.parts.inner),
            registry: Arc::clone(&self.parts.registry),
            discover: Arc::clone(&self.discover),
        }
    }
}

impl WriteService for WriteSide {
    fn create_plan(&self, request: WritePlanRequest) -> Result<PlanReview, ServiceError> {
        let app = self.app()?;
        let request = match request {
            WritePlanRequest::RawEdit { item, text } => WritePlanRequest::RawEdit {
                item,
                text: self.unredact(item, text)?,
            },
            WritePlanRequest::AddFromSetup { read, servers, to } => {
                let side = lock(&self.setup).upgrade().ok_or_else(|| {
                    present::user_facing(&EngineError::Unsupported, Recovery::NotNeeded)
                })?;
                return side.create_import_plan(read, &servers, to);
            }
            other => other,
        };
        app.create_plan(request)
    }

    fn confirm(
        &self,
        plan: PlanId,
        token: ams_view::ConfirmToken,
        acknowledged: &[WarningKind],
    ) -> Result<(), ServiceError> {
        self.app()?.confirm(plan, token, acknowledged)
    }

    fn apply(
        &self,
        plan: PlanId,
        cancel: &CancelToken,
        progress: &mut dyn FnMut(ApplyEvent),
    ) -> Result<ApplyOutcome, ServiceError> {
        self.app()?.apply(plan, cancel, progress)
    }

    fn cancel_plan(&self, plan: PlanId) -> Result<(), ServiceError> {
        self.app()?.cancel_plan(plan)
    }

    /// The history reads the journal, so Activity works in read-only mode too.
    fn history(&self) -> Result<HistoryView, ServiceError> {
        if let Ok(app) = self.app() {
            return app.history();
        }
        let journal = TokenJournal {
            inner: Arc::clone(&self.journal),
            tok: Arc::clone(&self.tok),
        };
        let rows = journal.history().map_err(|_| store_error())?;
        Ok(present::history_with(&rows, 1, &self.redactor, &|op| {
            matches!(journal.tree(op), Ok(Some(_)))
        }))
    }

    fn restore_preview(&self, operation: OpId) -> Result<PlanReview, ServiceError> {
        self.app()?.restore_preview(operation)
    }

    fn restore(
        &self,
        plan: PlanId,
        cancel: &CancelToken,
        progress: &mut dyn FnMut(ApplyEvent),
    ) -> Result<ApplyOutcome, ServiceError> {
        self.app()?.restore(plan, cancel, progress)
    }

    fn recover(&self, operation: OpId) -> Result<ApplyOutcome, ServiceError> {
        self.app()?.recover(operation)
    }

    /// What each cell of the Coverage matrix may offer. It answers in read-only mode too: the
    /// capability of a client does not depend on the mode, the mode only keeps the action inert.
    fn coverage_actions(&self, kind: ArtifactKind) -> Result<CoverageActionsView, ServiceError> {
        let sc = lock(&self.parts.inner).last.clone();
        let t = Text::default();
        Ok(match sc {
            Some(sc) => super::phase3::coverage_actions(&t, &self.parts.registry, &sc, kind),
            None => CoverageActionsView {
                generation: 0,
                kind,
                capabilities: super::phase3::capabilities(&t, &self.parts.registry, &[]),
                rows: Vec::new(),
            },
        })
    }

    fn compare_view(&self, item: ItemKey) -> Result<CompareView, ServiceError> {
        let stale = || present::user_facing(&EngineError::TargetNotFound, Recovery::NotNeeded);
        let (generation, key) = decode_key(item).ok_or_else(stale)?;
        let sc = lock(&self.parts.inner).last.clone().ok_or_else(stale)?;
        if sc.generation & 0xFFFF != generation {
            return Err(stale());
        }
        super::phase3::compare_view(&Text::default(), &self.parts.registry, &sc, item, key)
            .ok_or_else(stale)
    }

    fn reload_guidance(&self, operation: OpId) -> Result<ReloadGuidanceView, ServiceError> {
        let record = self
            .journal
            .load(OperationId(operation.0))
            .map_err(|_| present::user_facing(&EngineError::TargetNotFound, Recovery::NotNeeded))?;
        Ok(super::phase3::reload_guidance(
            &Text::default(),
            &self.parts.registry,
            &record,
        ))
    }
}
