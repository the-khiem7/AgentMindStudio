#![allow(dead_code, clippy::unwrap_used, clippy::expect_used, clippy::panic)]
//! The write side on a sandbox profile: a test registry whose Codex and Kilo MCP rows carry a
//! verified write table (the shipped descriptors stay read-only until the per-row proof), the real
//! service over the real ports and the real store, and helpers to plan, apply and hash files.
//! Nothing here touches the real profile: every path is under `%TEMP%`.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use ams_adapter_api::AdapterEntry;
use ams_adapter_api::capability::{
    Confidence, Maturity, Operation as CapOp, Preservation, VersionRange, WriteDecl,
};
use ams_adapter_api::model::{AdapterDescriptor, ArtifactKind as AdapterKind};
use ams_app::app::{AppService, WriteHooks};
use ams_registry::Registry;
use ams_service_api::{CancelToken, Service, WriteService};
use ams_view::{
    ApplyEvent, ApplyOutcome, ArtifactKind, ClientId, InventoryQuery, ItemKey, Mode, NodeKind,
    PlanReview, UserFacingError, WritePlanRequest,
};
use sha2::{Digest, Sha256};

use super::{Counts, Profile, spy_ports};

pub fn write_table() -> WriteDecl {
    WriteDecl {
        operations: vec![
            CapOp::AddBinding,
            CapOp::UpdateBinding,
            CapOp::DisableBinding,
            CapOp::RemoveBinding,
            CapOp::RestoreSnapshot,
        ],
        verified_client_range: Some(VersionRange {
            min: "0.0.0".into(),
            max: "99.0.0".into(),
        }),
        schema_confidence: Confidence::Verified,
        preservation: Preservation {
            unknown_fields: true,
            credential_bindings: true,
            comments: true,
        },
        proof_tests: vec!["TST-41".into()],
    }
}

fn make_writable(d: &mut AdapterDescriptor) {
    // the surfaces the sandbox gives a detected version: the Codex CLI, Kilo in VS Code and the Kiro CLI
    for r in d.rows.iter_mut().filter(|r| {
        r.artifact == AdapterKind::McpServer
            && ["codex-cli", "kilo-vscode", "kiro-cli"].contains(&r.surface.0.as_str())
    }) {
        r.write = Some(write_table());
        r.maturity = Maturity::Verified;
    }
}

fn codex() -> AdapterEntry {
    let mut e = ams_adapter_codex::register();
    make_writable(&mut e.descriptor);
    e
}

fn kilo() -> AdapterEntry {
    let mut e = ams_adapter_kilo::register();
    make_writable(&mut e.descriptor);
    e
}

/// The five adapters of the product, with Codex and Kilo given a verified write table.
pub fn test_registry() -> Registry {
    Registry::new(&[
        ams_adapter_copilot_cli::register,
        ams_adapter_copilot_vscode::register,
        codex,
        ams_adapter_kiro::register,
        kilo,
    ])
    .expect("test registry")
}

/// SHA-256 of a file, lower-case hex; `absent` when there is no file.
pub fn sha(p: &Path) -> String {
    match std::fs::read(p) {
        Ok(b) => Sha256::digest(&b)
            .iter()
            .map(|x| format!("{x:02x}"))
            .collect(),
        Err(_) => "absent".into(),
    }
}

/// Fields drop in order: the service closes its database before the sandbox folder is removed.
pub struct World {
    pub write: Arc<ams_app::app::WriteSide>,
    pub svc: Arc<AppService>,
    pub counts: Arc<Counts>,
    pub p: Profile,
}

impl World {
    /// A sandbox profile from the fixtures (five surfaces), the service over it, one scan.
    /// The service starts read-only, as the product does.
    pub fn new(tag: &str, hooks: WriteHooks) -> Self {
        let p = Profile::new(tag);
        p.five_surfaces();
        Self::over(p, hooks)
    }

    /// The same sandbox over the registry the product ships: three write rows, each only for the
    /// client version its table lists. The installs of those versions are in the sandbox.
    pub fn shipped(tag: &str, hooks: WriteHooks) -> Self {
        let p = Profile::new(tag);
        p.five_surfaces();
        Self::over_with(
            p,
            hooks,
            ams_app::build_registry().expect("shipped registry"),
        )
    }

    pub fn over(p: Profile, hooks: WriteHooks) -> Self {
        Self::over_with(p, hooks, test_registry())
    }

    pub fn over_with(p: Profile, hooks: WriteHooks, registry: Registry) -> Self {
        let counts = Arc::new(Counts::default());
        // the clients the write rows are verified for, at a version inside the test ranges
        // (a test that planted its own versions keeps them)
        if !p
            .home
            .join("AppData/Roaming/npm/node_modules/@openai/codex/package.json")
            .exists()
        {
            p.install_client_versions("0.125.0", "7.8.40");
        }
        counts
            .fake_kiro_cli
            .store(true, std::sync::atomic::Ordering::SeqCst);
        let svc = Arc::new(
            AppService::open_with(registry, p.config(), spy_ports(&counts), hooks).unwrap(),
        );
        svc.scan(&CancelToken::default()).unwrap();
        let write = svc.write_service();
        World {
            write,
            svc,
            counts,
            p,
        }
    }

    /// Switches to Standard mode, as the Settings action does.
    pub fn standard(&self) {
        self.svc.set_mode(Mode::Standard).unwrap();
    }

    pub fn rescan(&self) {
        self.svc.scan(&CancelToken::default()).unwrap();
    }

    pub fn codex_path(&self) -> PathBuf {
        self.p.home.join(".codex").join("config.toml")
    }

    pub fn kilo_path(&self) -> PathBuf {
        self.p.home.join(".config").join("kilo").join("kilo.jsonc")
    }

    pub fn db_path(&self) -> PathBuf {
        self.p.data.join("ams.db")
    }

    /// The key of the binding `name` shown for `client` in the inventory.
    pub fn binding(&self, client: ClientId, name: &str) -> ItemKey {
        let tree = self
            .svc
            .inventory(ArtifactKind::Mcp, &InventoryQuery::default())
            .unwrap();
        let mut current = String::new();
        for n in &tree.nodes {
            match n.kind {
                NodeKind::Logical => current = n.label.as_str().to_owned(),
                NodeKind::Binding if current == name && n.client == Some(client) => return n.key,
                _ => {}
            }
        }
        panic!("no binding {name} for {client:?}")
    }

    /// Plans, confirms with every acknowledgement and applies; the events are returned too.
    pub fn run(
        &self,
        request: WritePlanRequest,
    ) -> (Result<ApplyOutcome, UserFacingError>, Vec<ApplyEvent>) {
        let review = self.write.create_plan(request).unwrap();
        self.apply_review(&review)
    }

    pub fn apply_review(
        &self,
        review: &PlanReview,
    ) -> (Result<ApplyOutcome, UserFacingError>, Vec<ApplyEvent>) {
        self.write
            .confirm(review.plan, review.confirm_token, &review.required_acks())
            .unwrap();
        let mut events = Vec::new();
        let r = self
            .write
            .apply(review.plan, &CancelToken::default(), &mut |e| {
                events.push(e)
            });
        (r, events)
    }

    /// The history rows, newest first.
    pub fn history(&self) -> ams_view::HistoryView {
        self.write.history().unwrap()
    }

    /// The metadata database, opened for the checks of a test.
    pub fn db(&self) -> ams_store::Connection {
        ams_store::open_and_prepare(&self.db_path(), ams_store::STEPS, 0).unwrap()
    }

    pub fn count(&self, sql: &str) -> i64 {
        self.db().query_row(sql, [], |r| r.get(0)).unwrap()
    }

    /// Snapshot folders on disk that hold a manifest.
    pub fn snapshot_dirs(&self) -> usize {
        let root = self.p.data.join("snapshots");
        std::fs::read_dir(root)
            .map(|rd| {
                rd.filter_map(Result::ok)
                    .filter(|e| e.path().join("manifest.json").exists())
                    .count()
            })
            .unwrap_or(0)
    }

    /// The files next to a client file that are neither the file nor a known sibling.
    pub fn temp_files(&self, p: &Path) -> Vec<String> {
        std::fs::read_dir(p.parent().unwrap())
            .unwrap()
            .filter_map(Result::ok)
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.starts_with(".ams-tmp-"))
            .collect()
    }
}

pub fn disable(item: ItemKey) -> WritePlanRequest {
    WritePlanRequest::DisableBinding { item }
}

pub fn remove_everywhere(items: Vec<ItemKey>) -> WritePlanRequest {
    WritePlanRequest::RemoveEverywhere { items }
}

pub fn dyn_write(w: &World) -> &dyn WriteService {
    &*w.write
}
