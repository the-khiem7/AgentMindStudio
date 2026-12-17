#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::print_stdout
)]
//! One journey per client added in Phase 6 (Claude Code 2.1.341, Cursor 3.34.23, Cline 4.1.30), in
//! the style of journeys B, C, D, F and G, headless and on a sandbox profile under `%TEMP%` built
//! from the client fixtures: detect the install, read the sources, plan an MCP change, apply it,
//! verify the read-back and roll it back from the snapshot. The shipped registry and the real
//! engine, ports and metadata store are used; no client program is started and no real client file
//! is read or written.
//!
//! The three clients have no column on the Clients, Inventory and Coverage screens yet (AMS-D129), so
//! the journeys run at the read-service and engine level, which is the level the screens use.
mod common;

use ams_adapter_api::capability::Reload;
use ams_adapter_api::model::{
    AdapterId, BindingChange, McpArtifactSpec, ParseState, SourceId, SurfaceId, Transport,
};
use ams_adapter_api::tokens::EnvSnapshot;
use ams_app::app::WriteHooks;
use ams_core::engine::{Engine, Review};
use ams_core::inventory::{DiagCode, Inventory, ItemKind};
use ams_core::plan::{ApplyReport, Request, TargetRef, WarningKind};
use ams_core::process::CancelToken;
use ams_core::scan::{FsRoot, Limits, ReadService};
use ams_core::txports::{AuditResult, PathProgress};
use ams_platform::ports::RealFs;
use ams_platform::probe::RealProbe;
use ams_registry::detect::Detection;
use common::Profile;
use common::write::World;
use std::path::PathBuf;
use std::sync::Arc;

// ----------------------------------------------------------------------------------- the sandbox

struct Client {
    adapter: &'static str,
    surface: &'static str,
    source: &'static str,
    version: &'static str,
    file: &'static str,
}

const CLAUDE: Client = Client {
    adapter: "claude-code",
    surface: "claude-code-vscode",
    source: "claude.mcp",
    version: "2.1.341",
    file: ".claude.json",
};
const CURSOR: Client = Client {
    adapter: "cursor",
    surface: "cursor-editor",
    source: "cursor.mcp",
    version: "3.34.23",
    file: ".cursor/mcp.json",
};
const CLINE: Client = Client {
    adapter: "cline",
    surface: "cline-vscode",
    source: "cline.mcp",
    version: "4.1.30",
    file: ".cline/data/settings/cline_mcp_settings.json",
};

const OLDER_CLINE_FILE: &str = "AppData/Roaming/Code/User/globalStorage/saoudrizwan.claude-dev/settings/cline_mcp_settings.json";

/// The install of the client as a scan reads its version: an extension folder name or a package
/// manifest. Nothing here starts a client.
fn install(p: &Profile, c: &Client) {
    match c.adapter {
        "claude-code" => p.write(
            &format!(
                ".vscode/extensions/anthropic.claude-code-{}-win32-x64/package.json",
                c.version
            ),
            format!("{{\"name\":\"claude-code\",\"version\":\"{}\"}}", c.version).as_bytes(),
        ),
        "cline" => p.write(
            &format!(
                ".vscode/extensions/saoudrizwan.claude-dev-{}/package.json",
                c.version
            ),
            format!("{{\"name\":\"claude-dev\",\"version\":\"{}\"}}", c.version).as_bytes(),
        ),
        _ => p.write(
            "AppData/Local/Programs/cursor/resources/app/package.json",
            format!("{{\"name\":\"cursor\",\"version\":\"{}\"}}", c.version).as_bytes(),
        ),
    }
}

fn world(tag: &str, c: &Client) -> World {
    let p = Profile::new(tag);
    p.copy_case(c.adapter, "mcp", "valid-layers");
    install(&p, c);
    let w = World::over_with(
        p,
        WriteHooks::default(),
        ams_app::build_registry().expect("shipped registry"),
    );
    w.standard();
    w
}

fn env_of(w: &World) -> EnvSnapshot {
    EnvSnapshot::new(
        Some(&w.p.home.to_string_lossy()),
        Some(&w.p.appdata.to_string_lossy()),
        &[],
    )
}

fn detections(w: &World) -> Vec<Detection> {
    let registry = ams_app::build_registry().unwrap();
    ams_registry::detect::detect(&registry, &env_of(w), &RealProbe::with_path(""))
}

/// A scan of the sandbox profile through the read service of the product.
fn read(w: &World) -> Inventory {
    let registry = ams_app::build_registry().unwrap();
    let roots = vec![FsRoot {
        base: w.p.home.to_string_lossy().into_owned(),
        fs: RealFs::open(&w.p.home).unwrap(),
    }];
    ReadService::new(&registry, roots, Limits::default()).scan(
        &env_of(w),
        &[],
        &CancelToken::default(),
    )
}

fn names(inv: &Inventory, adapter: &str) -> Vec<String> {
    let mut v: Vec<String> = inv
        .items_of(ItemKind::Mcp)
        .filter(|i| i.adapters.iter().any(|a| a.0 == adapter))
        .map(|i| i.name.clone())
        .collect();
    v.sort();
    v.dedup();
    v
}

fn target(c: &Client) -> TargetRef {
    TargetRef {
        adapter: AdapterId(c.adapter.into()),
        surface: SurfaceId(c.surface.into()),
        source: SourceId(c.source.into()),
    }
}

fn path(w: &World, c: &Client) -> PathBuf {
    w.p.home.join(c.file)
}

fn text(p: &std::path::Path) -> String {
    std::fs::read_to_string(p).unwrap()
}

fn engine(w: &World) -> Arc<Engine> {
    w.write.engine().unwrap()
}

/// Confirms with every acknowledgement the review asks for and applies.
fn apply(e: &Engine, r: &Review) -> ApplyReport {
    let acks = r.plan.required_acks();
    e.confirm(r.plan.id, r.token, &acks).unwrap();
    e.apply(r.plan.id, &CancelToken::default(), &mut |_| {})
        .unwrap()
}

fn trimmed(t: &str) -> Vec<String> {
    t.lines()
        .map(|l| l.trim().trim_end_matches(',').to_owned())
        .filter(|l| !l.is_empty())
        .collect()
}

/// The steps every journey shares after the plan exists: the plan wrote nothing, the apply
/// verifies every file, one audited and snapshotted operation exists, and the rollback brings the
/// exact earlier bytes back.
fn apply_verify_and_roll_back(w: &World, c: &Client, review: &Review, before: &[u8]) -> String {
    let file = path(w, c);
    assert_eq!(
        std::fs::read(&file).unwrap(),
        before,
        "a plan writes nothing"
    );
    let e = engine(w);
    let report = apply(&e, review);
    assert_eq!(report.result, AuditResult::Succeeded);
    assert_eq!(report.paths.len(), 1);
    assert!(
        report
            .paths
            .iter()
            .all(|(_, p)| *p == PathProgress::Verified),
        "{:?}",
        report.paths
    );
    assert!(report.snapshot.is_some(), "a snapshot was taken first");
    assert_eq!(report.reload, vec![Reload::NewSession]);
    let after = text(&file);
    assert_ne!(after.as_bytes(), before);
    assert!(w.temp_files(&file).is_empty(), "no temporary file is left");
    // the read-back through the read service parses the written file
    let inv = read(w);
    assert!(
        inv.sources
            .iter()
            .filter(|s| s
                .path
                .to_lowercase()
                .ends_with(&c.file.replace('/', "\\").to_lowercase()))
            .all(|s| matches!(
                s.state,
                ParseState::Valid | ParseState::Empty | ParseState::NotFound
            )),
        "the written file parses"
    );
    // audited and restorable
    let h = w.history();
    assert_eq!(h.rows.len(), 1);
    assert_eq!(
        w.count("SELECT count(*) FROM audit_history WHERE result = 'succeeded' AND snapshot_id IS NOT NULL"),
        1
    );
    // rollback: its own snapshotted, audited operation
    let back = e
        .create_plan(Request::RestoreSnapshot {
            operation: report.operation,
        })
        .unwrap();
    assert!(
        back.plan.required_acks().is_empty(),
        "the file is as AMS left it, so no acknowledgement is asked"
    );
    let restored = apply(&e, &back);
    assert_eq!(restored.result, AuditResult::Succeeded);
    assert_eq!(std::fs::read(&file).unwrap(), before, "the exact old bytes");
    assert_eq!(w.history().rows.len(), 2);
    after
}

fn has_warning(r: &Review, kind: WarningKind) -> bool {
    r.plan.warnings.iter().any(|x| x.kind == kind)
}

// ----------------------------------------------------------------------------- Claude Code

#[test]
fn journey_claude_code_a_server_is_added_to_the_user_scope_and_rolled_back() {
    let w = world("p6-claude", &CLAUDE);
    let before = std::fs::read(path(&w, &CLAUDE)).unwrap();

    // detect
    let d = detections(&w)
        .into_iter()
        .find(|d| d.surface.0 == CLAUDE.surface)
        .unwrap();
    assert_eq!(d.version.as_ref().unwrap().text, CLAUDE.version);
    assert_eq!(format!("{:?}", d.status), "Ready");
    let cli = detections(&w)
        .into_iter()
        .find(|d| d.surface.0 == "claude-code-cli")
        .unwrap();
    assert!(cli.version.is_none(), "no CLI install, so no version");

    // read: the user scope and the per-project layer of the same file
    let inv = read(&w);
    assert_eq!(
        names(&inv, "claude-code"),
        [
            "collision",
            "local-tool",
            "primary-alias",
            "secondary-alias"
        ]
    );
    assert!(
        inv.items_of(ItemKind::Mcp)
            .all(|i| i.state == ParseState::Valid)
    );

    // plan
    let e = engine(&w);
    let review = e
        .create_plan(Request::AddBinding {
            target: target(&CLAUDE),
            artifact: McpArtifactSpec {
                name: "journey-docs".into(),
                transport: Transport::Remote {
                    url: "https://journey.example.invalid/mcp".into(),
                },
                enabled: None,
            },
            on_conflict: None,
            carried: Default::default(),
        })
        .unwrap();
    assert!(
        has_warning(&review, WarningKind::FieldsNotCarried),
        "the plan warns that the client overwrites this file (AMS-D117, AMS-D124)"
    );
    assert_eq!(review.plan.targets.len(), 1);
    assert!(
        review.plan.targets[0].display.contains(".claude.json"),
        "{}",
        review.plan.targets[0].display
    );

    // apply, verify, roll back
    let after = apply_verify_and_roll_back(&w, &CLAUDE, &review, &before);
    assert!(after.contains("\"journey-docs\""));
    assert!(after.contains("https://journey.example.invalid/mcp"));
    let b = String::from_utf8(before).unwrap();
    for l in trimmed(&b) {
        assert!(trimmed(&after).contains(&l), "lost `{l}`");
    }
    assert!(
        after.contains("x_ams_unrelated_state"),
        "the client's own state stays"
    );
    assert!(
        after.contains("AMS_FAKE_LOCAL_TOKEN"),
        "credential bindings stay"
    );
}

#[test]
fn journey_claude_code_a_file_edited_after_the_plan_blocks_the_stale_write() {
    let w = world("p6-claude-stale", &CLAUDE);
    let e = engine(&w);
    let review = e
        .create_plan(Request::RemoveBinding {
            target: target(&CLAUDE),
            name: "collision".into(),
        })
        .unwrap();
    let file = path(&w, &CLAUDE);
    // the client rewrites its own file between the plan and the apply
    let edited = text(&file).replace("\"numStartups\": 3", "\"numStartups\": 4");
    std::fs::write(&file, &edited).unwrap();
    let acks = review.plan.required_acks();
    e.confirm(review.plan.id, review.token, &acks).unwrap();
    let r = e.apply(review.plan.id, &CancelToken::default(), &mut |_| {});
    assert!(r.is_err(), "the hash precondition refuses the write");
    assert_eq!(text(&file), edited, "the client's change is untouched");
    assert_eq!(w.history().rows.len(), 1);
    assert_eq!(
        w.count("SELECT count(*) FROM audit_history WHERE result = 'succeeded'"),
        0
    );
}

#[test]
fn journey_claude_code_the_other_layers_and_the_unverified_version_offer_no_write() {
    let w = world("p6-claude-ro", &CLAUDE);
    let e = engine(&w);
    for source in [
        "claude.mcp.local",
        "claude.mcp.managed",
        "claude.mcp.project",
    ] {
        let r = e.create_plan(Request::RemoveBinding {
            target: TargetRef {
                adapter: AdapterId("claude-code".into()),
                surface: SurfaceId(CLAUDE.surface.into()),
                source: SourceId(source.into()),
            },
            name: "secondary-alias".into(),
        });
        assert!(r.is_err(), "{source} is not a write target");
    }
    // another extension version reports a version problem and blocks the write
    let w2 = {
        let p = Profile::new("p6-claude-ver");
        p.copy_case("claude-code", "mcp", "valid-layers");
        install(
            &p,
            &Client {
                version: "2.1.400",
                ..CLAUDE
            },
        );
        let w = World::over_with(p, WriteHooks::default(), ams_app::build_registry().unwrap());
        w.standard();
        w
    };
    let r = engine(&w2).create_plan(Request::RemoveBinding {
        target: target(&CLAUDE),
        name: "collision".into(),
    });
    assert!(
        r.is_err(),
        "a version outside the verified range blocks writes"
    );
    assert_eq!(w2.history().rows.len(), 0);
}

// -------------------------------------------------------------------------------------- Cursor

#[test]
fn journey_cursor_a_server_is_updated_in_the_user_file_and_rolled_back() {
    let w = world("p6-cursor", &CURSOR);
    let before = std::fs::read(path(&w, &CURSOR)).unwrap();

    // detect
    let d = detections(&w)
        .into_iter()
        .find(|d| d.surface.0 == CURSOR.surface)
        .unwrap();
    assert_eq!(d.version.as_ref().unwrap().text, CURSOR.version);
    assert_eq!(format!("{:?}", d.status), "Ready");

    // read
    let inv = read(&w);
    assert_eq!(
        names(&inv, "cursor"),
        ["collision", "local-tool", "primary-alias"]
    );

    // plan: change the command of a local server
    let e = engine(&w);
    let review = e
        .create_plan(Request::UpdateBinding {
            target: target(&CURSOR),
            name: "local-tool".into(),
            change: BindingChange {
                set_enabled: None,
                set_transport: Some(Transport::Local {
                    command: "ams-other-tool".into(),
                    args: vec!["--mode".into(), "write".into()],
                }),
            },
        })
        .unwrap();
    assert!(
        !has_warning(&review, WarningKind::FieldsNotCarried),
        "no source says Cursor rewrites its file, so there is no overwrite warning (AMS-D124)"
    );

    // apply, verify, roll back
    let after = apply_verify_and_roll_back(&w, &CURSOR, &review, &before);
    assert!(after.contains("\"ams-other-tool\""));
    assert!(!after.contains("\"command\": \"ams-fake-tool\""));
    assert!(
        after.contains("${env:AMS_FAKE_LOCAL_TOKEN}"),
        "the credential binding is kept as it was"
    );
}

#[test]
fn journey_cursor_skills_and_rules_are_read_and_offer_no_write() {
    let p = Profile::new("p6-cursor-ro");
    p.copy_case("cursor", "skill", "valid");
    p.copy_case("cursor", "instruction", "mdc-activation-set");
    install(&p, &CURSOR);
    let w = World::over_with(p, WriteHooks::default(), ams_app::build_registry().unwrap());
    w.standard();
    let inv = read(&w);
    assert!(
        inv.items_of(ItemKind::Skill)
            .any(|i| i.name == "ams-valid-skill")
    );
    assert!(inv.items_of(ItemKind::Instruction).count() >= 4);
    assert!(
        inv.items_of(ItemKind::Instruction)
            .filter(|i| i.adapters.iter().any(|a| a.0 == "cursor"))
            .all(|i| i.read_only),
        "instructions are never written (INV-8)"
    );
    let r = engine(&w).create_plan(Request::RawEdit {
        target: TargetRef {
            adapter: AdapterId("cursor".into()),
            surface: SurfaceId(CURSOR.surface.into()),
            source: SourceId("cursor.rules".into()),
        },
        bytes: b"x".to_vec(),
    });
    assert!(r.is_err(), "Raw Config is refused for a rule source");
}

// --------------------------------------------------------------------------------------- Cline

#[test]
fn journey_cline_a_server_is_disabled_in_the_current_file_and_rolled_back() {
    let w = world("p6-cline", &CLINE);
    let older = w.p.home.join(OLDER_CLINE_FILE);
    assert!(
        older.exists(),
        "the fixture holds a file at a deprecated location"
    );
    let older_before = std::fs::read(&older).unwrap();
    let before = std::fs::read(path(&w, &CLINE)).unwrap();

    // detect
    let d = detections(&w)
        .into_iter()
        .find(|d| d.surface.0 == CLINE.surface)
        .unwrap();
    assert_eq!(d.version.as_ref().unwrap().text, CLINE.version);
    assert_eq!(format!("{:?}", d.status), "Ready");

    // read: both files are read, and the deprecated location gives its warning (AMS-D118, AMS-D121)
    let inv = read(&w);
    assert!(names(&inv, "cline").contains(&"secondary-alias".to_owned()));
    assert!(names(&inv, "cline").contains(&"local-tool".to_owned()));
    assert!(
        inv.diagnostics.iter().any(|x| {
            x.adapter.as_ref().is_some_and(|a| a.0 == "cline")
                && matches!(
                    x.code,
                    DiagCode::Adapter(ams_adapter_api::error::ErrorCode::WriteUnsupported)
                )
        }),
        "a deprecated location is reported: {:?}",
        inv.diagnostics
    );

    // plan: the entry has a disabled flag
    let e = engine(&w);
    let review = e
        .create_plan(Request::DisableBinding {
            target: target(&CLINE),
            name: "local-tool".into(),
        })
        .unwrap();
    assert!(
        has_warning(&review, WarningKind::FieldsNotCarried),
        "the plan warns that the client overwrites this file (AMS-D124)"
    );
    assert_eq!(
        review.plan.targets.len(),
        1,
        "only the current file is a target"
    );

    // apply, verify, roll back
    let after = apply_verify_and_roll_back(&w, &CLINE, &review, &before);
    assert!(after.contains("\"disabled\": true"));
    assert!(
        after.contains("AMS_FAKE_LOCAL_TOKEN"),
        "the credential binding stays"
    );
    assert_eq!(
        std::fs::read(&older).unwrap(),
        older_before,
        "the deprecated file is never written or moved"
    );
}

#[test]
fn journey_cline_the_deprecated_locations_and_the_state_view_offer_no_write() {
    let w = world("p6-cline-ro", &CLINE);
    let e = engine(&w);
    for source in [
        "cline.mcp.older.vscode",
        "cline.mcp.older.documents",
        "cline.mcp.state",
    ] {
        let r = e.create_plan(Request::RemoveBinding {
            target: TargetRef {
                adapter: AdapterId("cline".into()),
                surface: SurfaceId(CLINE.surface.into()),
                source: SourceId(source.into()),
            },
            name: "secondary-alias".into(),
        });
        assert!(r.is_err(), "{source} is not a write target");
    }
    assert_eq!(w.history().rows.len(), 0);
}
