#![allow(dead_code, clippy::unwrap_used, clippy::expect_used, clippy::panic)]
//! A world for the engine tests: the real Codex and Kilo adapters, test registries whose MCP rows
//! carry a verified write table (the shipped descriptors stay read-only until the per-row proof),
//! the in-memory fakes of every port and one engine over them.

use std::sync::Arc;

use ams_adapter_api::AdapterEntry;
use ams_adapter_api::capability::{
    Confidence, Maturity, Operation as CapOp, Preservation, VersionRange, WriteDecl,
};
use ams_adapter_api::model::{
    AdapterDescriptor, AdapterId, ArtifactKind, ScopeKind, SourceId, SurfaceId,
};
use ams_core::engine::{Engine, Review};
use ams_core::mode::ModeSwitch;
use ams_core::ops::{OperationId, TargetPath};
use ams_core::plan::{ApplyEvent, Plan, Request, TargetRef, WarningKind};
use ams_core::process::CancelToken;
use ams_core::txfakes::{FakeSource, Rig};
use ams_core::txports::JournalPort;
use ams_core::versions::StaticVersions;
use ams_registry::Registry;

pub const CODEX_PATH: &str = r"C:\Users\test\.codex\config.toml";
pub const KILO_PATH: &str = r"C:\Users\test\.config\kilo\kilo.jsonc";
pub const KILO_JSON_PATH: &str = r"C:\Users\test\.config\kilo\kilo.json";

pub fn write_table(range: (&str, &str)) -> WriteDecl {
    WriteDecl {
        operations: vec![
            CapOp::AddBinding,
            CapOp::UpdateBinding,
            CapOp::DisableBinding,
            CapOp::RemoveBinding,
            CapOp::RestoreSnapshot,
        ],
        verified_client_range: Some(VersionRange {
            min: range.0.into(),
            max: range.1.into(),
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

/// Gives every MCP row of the descriptor a verified write table.
pub fn make_writable(d: &mut AdapterDescriptor) {
    for r in d
        .rows
        .iter_mut()
        .filter(|r| r.artifact == ArtifactKind::McpServer)
    {
        r.write = Some(write_table(("0.125.0", "0.125.99")));
        r.maturity = Maturity::Verified;
    }
}

pub fn codex_entry() -> AdapterEntry {
    let mut e = ams_adapter_codex::register();
    make_writable(&mut e.descriptor);
    e
}

pub fn kilo_entry() -> AdapterEntry {
    let mut e = ams_adapter_kilo::register();
    make_writable(&mut e.descriptor);
    e
}

pub fn registry() -> Arc<Registry> {
    Arc::new(Registry::new(&[codex_entry, kilo_entry]).expect("test registry"))
}

pub fn codex_target() -> TargetRef {
    TargetRef {
        adapter: AdapterId("codex".into()),
        surface: SurfaceId("codex-cli".into()),
        source: SourceId("codex.config".into()),
    }
}

pub fn kilo_target() -> TargetRef {
    TargetRef {
        adapter: AdapterId("kilo".into()),
        surface: SurfaceId("kilo-cli".into()),
        source: SourceId("kilo.config".into()),
    }
}

pub struct World {
    pub rig: Rig,
    pub engine: Engine,
    pub registry: Arc<Registry>,
}

impl World {
    pub fn new() -> Self {
        Self::with_registry(registry())
    }

    pub fn with_registry(registry: Arc<Registry>) -> Self {
        Self::build(registry, Rig::new())
    }

    pub fn with_policy(policy: ams_core::txports::RetentionPolicy) -> Self {
        Self::build(registry(), Rig::with_policy(policy))
    }

    fn build(registry: Arc<Registry>, rig: Rig) -> Self {
        rig.discover.declare(
            "codex",
            FakeSource {
                source: SourceId("codex.config".into()),
                path: TargetPath(CODEX_PATH.into()),
                display: "$CODEX_HOME/config.toml".into(),
                scope: ScopeKind::User,
                surfaces: ["codex-cli", "codex-desktop", "codex-ide"]
                    .iter()
                    .map(|s| SurfaceId((*s).into()))
                    .collect(),
                linked: false,
            },
        );
        for (id, path, display) in [
            ("kilo.config", KILO_PATH, "$HOME/.config/kilo/kilo.jsonc"),
            (
                "kilo.config.json",
                KILO_JSON_PATH,
                "$HOME/.config/kilo/kilo.json",
            ),
        ] {
            rig.discover.declare(
                "kilo",
                FakeSource {
                    source: SourceId(id.into()),
                    path: TargetPath(path.into()),
                    display: display.into(),
                    scope: ScopeKind::User,
                    surfaces: ["kilo-cli", "kilo-vscode", "kilo-jetbrains"]
                        .iter()
                        .map(|s| SurfaceId((*s).into()))
                        .collect(),
                    linked: false,
                },
            );
        }
        let authority = ModeSwitch::grant_write_after_confirmation();
        let engine = Engine::new(registry.clone(), rig.ports(), &authority)
            .with_versions(Arc::new(StaticVersions::inside(&registry)))
            .with_observer(rig.spy.clone());
        World {
            rig,
            engine,
            registry,
        }
    }

    /// A new engine over the same ports: the process restarted.
    pub fn restart(&self) -> Engine {
        let authority = ModeSwitch::grant_write_after_confirmation();
        Engine::new(self.registry.clone(), self.rig.ports(), &authority)
            .with_versions(Arc::new(StaticVersions::inside(&self.registry)))
            .with_observer(self.rig.spy.clone())
    }

    pub fn put(&self, path: &str, bytes: &[u8]) {
        self.rig.disk.put(path, bytes);
    }

    pub fn get(&self, path: &str) -> Vec<u8> {
        self.rig.disk.get(path).unwrap_or_default()
    }

    /// Plans, confirms with every required acknowledgement and applies; returns the report.
    pub fn run(
        &self,
        engine: &Engine,
        request: Request,
    ) -> Result<ams_core::plan::ApplyReport, ams_core::error::ApplyError> {
        let review = engine.create_plan(request)?;
        let acks: Vec<WarningKind> = review.plan.required_acks();
        engine.confirm(review.plan.id, review.token, &acks)?;
        engine.apply(review.plan.id, &CancelToken::default(), &mut |_| {})
    }

    pub fn review(&self, request: Request) -> Review {
        self.engine.create_plan(request).expect("plan")
    }

    pub fn apply_review(
        &self,
        review: &Review,
        events: &mut Vec<ApplyEvent>,
    ) -> Result<ams_core::plan::ApplyReport, ams_core::error::ApplyError> {
        let acks = review.plan.required_acks();
        self.engine.confirm(review.plan.id, review.token, &acks)?;
        self.engine
            .apply(review.plan.id, &CancelToken::default(), &mut |e| {
                events.push(e)
            })
    }

    pub fn last_operation(&self) -> OperationId {
        self.rig
            .journal
            .history()
            .expect("history")
            .first()
            .map(|(r, _)| r.id)
            .expect("an operation")
    }
}

impl Default for World {
    fn default() -> Self {
        Self::new()
    }
}

pub fn plan_text(p: &Plan) -> String {
    p.targets
        .iter()
        .map(|t| String::from_utf8_lossy(&t.candidate).into_owned())
        .collect::<Vec<_>>()
        .join("\n----\n")
}

pub const CODEX_SAMPLE: &str = "# Codex configuration\nmodel = \"gpt-5\"\n\n# docs server: keep this note\n[mcp_servers.docs]\ncommand = \"npx\"\nargs = [\"-y\", \"docs-mcp\"]\nenabled = true # keep me\nstartup_timeout_sec = 20\n\n[mcp_servers.docs.env]\nDOCS_TOKEN = \"sentinel-secret-1\"\n\n# profile note\n[profiles.fast]\nmodel = \"mini\"\n";

pub const KILO_SAMPLE: &str = "{\n  // Kilo configuration\n  \"model\": \"x\",\n  \"mcp\": {\n    // docs server note\n    \"docs\": {\n      \"type\": \"local\",\n      \"command\": [\"npx\", \"-y\", \"docs-mcp\"],\n      \"environment\": { \"DOCS_TOKEN\": \"sentinel-secret-2\" },\n      \"enabled\": true, // keep me\n      \"timeout\": 5000\n    },\n    \"other\": {\n      \"type\": \"remote\",\n      \"url\": \"https://other.example/mcp\"\n    }\n  },\n  \"instructions\": [\"rules/*.md\"]\n}\n";
