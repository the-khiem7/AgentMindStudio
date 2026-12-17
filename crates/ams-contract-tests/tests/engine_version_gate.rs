//! The plan-time version gate (INV-7, AMS-D10): a write is planned only when the detected version
//! of the target surface lies inside the verified range of its row. Each write row the release
//! ships is tried with a version inside, outside and unknown; the two sides must agree with
//! `ams_registry::range`. Nothing reaches a port before the gate answers.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::sync::Arc;

use ams_adapter_api::model::{
    ArtifactKind, McpArtifactSpec, ScopeKind, SourceId, SurfaceId, Transport,
};
use ams_core::conflict::CarryNote;
use ams_core::error::EngineError;
use ams_core::ops::TargetPath;
use ams_core::plan::{Request, TargetRef};
use ams_core::txfakes::FakeSource;
use ams_core::versions::StaticVersions;
use ams_registry::Registry;
use common::engine::*;

fn shipped() -> Arc<Registry> {
    Arc::new(
        Registry::new(&[
            ams_adapter_codex::register,
            ams_adapter_kiro::register,
            ams_adapter_kilo::register,
            ams_adapter_copilot_cli::register,
            ams_adapter_copilot_vscode::register,
        ])
        .expect("shipped registry"),
    )
}

fn add(target: TargetRef) -> Request {
    Request::AddBinding {
        target,
        artifact: McpArtifactSpec {
            name: "fetch".into(),
            transport: Transport::Local {
                command: "uvx".into(),
                args: vec!["fetch-mcp".into()],
            },
            enabled: Some(true),
        },
        on_conflict: None,
        carried: CarryNote::default(),
    }
}

/// The write rows of the shipped registry: adapter, surface, source and a lowest verified version.
fn write_rows(r: &Registry) -> Vec<(String, String, String, String, String)> {
    let mut v = Vec::new();
    for e in r.entries() {
        for row in &e.descriptor.rows {
            if row.artifact != ArtifactKind::McpServer {
                continue;
            }
            if let Some(range) = row
                .write
                .as_ref()
                .and_then(|w| w.verified_client_range.as_ref())
            {
                v.push((
                    e.descriptor.id.0.clone(),
                    row.surface.0.clone(),
                    row.source.0.clone(),
                    range.min.clone(),
                    range.max.clone(),
                ));
            }
        }
    }
    v
}

fn world(registry: &Arc<Registry>, versions: StaticVersions) -> World {
    let mut w = World::with_registry(registry.clone());
    w.rig.discover.declare(
        "kiro",
        FakeSource {
            source: SourceId("kiro.mcp".into()),
            path: TargetPath(r"C:\Users\test\.kiro\settings\mcp.json".into()),
            display: "$KIRO_HOME/settings/mcp.json".into(),
            scope: ScopeKind::User,
            surfaces: ["kiro-ide", "kiro-cli"]
                .iter()
                .map(|s| SurfaceId((*s).into()))
                .collect(),
            linked: false,
        },
    );
    w.put(CODEX_PATH, b"");
    w.put(KILO_PATH, b"{}");
    w.put(
        r"C:\Users\test\.kiro\settings\mcp.json",
        b"{\"mcpServers\":{}}",
    );
    w.engine = w.engine.with_versions(Arc::new(versions));
    w
}

fn target(adapter: &str, surface: &str, source: &str) -> TargetRef {
    TargetRef {
        adapter: ams_adapter_api::model::AdapterId(adapter.into()),
        surface: SurfaceId(surface.into()),
        source: SourceId(source.into()),
    }
}

#[test]
fn the_release_ships_three_write_rows() {
    let rows = write_rows(&shipped());
    let names: Vec<_> = rows.iter().map(|r| format!("{}/{}", r.0, r.1)).collect();
    assert_eq!(rows.len(), 3, "{names:?}");
}

#[test]
fn a_version_inside_the_range_is_planned_for_every_write_row() {
    let reg = shipped();
    for (a, s, src, min, max) in write_rows(&reg) {
        for v in [&min, &max] {
            let w = world(&reg, StaticVersions::new().with(&a, &s, v));
            let r = w.engine.create_plan(add(target(&a, &s, &src)));
            assert!(r.is_ok(), "{a}/{s} {v}: {:?}", r.err());
        }
    }
}

#[test]
fn a_version_outside_the_range_is_refused_for_every_write_row() {
    let reg = shipped();
    for (a, s, src, min, _) in write_rows(&reg) {
        let up = format!("{min}.1");
        for v in ["0.0.1", "99.0.0", up.as_str(), "1.0.0-beta"] {
            let w = world(&reg, StaticVersions::new().with(&a, &s, v));
            let e = w
                .engine
                .create_plan(add(target(&a, &s, &src)))
                .expect_err("outside the range");
            assert!(
                matches!(e, EngineError::VersionUnverified),
                "{a}/{s} {v}: {e}"
            );
            assert_eq!(e.code(), "AMS-ADP-002");
        }
    }
}

#[test]
fn an_unknown_version_is_refused_for_every_write_row() {
    let reg = shipped();
    for (a, s, src, _, _) in write_rows(&reg) {
        for versions in [
            StaticVersions::new(),
            StaticVersions::new().with(&a, &s, ""),
            StaticVersions::new().with(&a, &s, "unknown"),
        ] {
            let w = world(&reg, versions);
            let e = w
                .engine
                .create_plan(add(target(&a, &s, &src)))
                .expect_err("unknown version");
            assert!(matches!(e, EngineError::VersionUnverified), "{a}/{s}: {e}");
        }
    }
}

#[test]
fn a_raw_edit_and_the_offered_operations_follow_the_same_gate() {
    let reg = shipped();
    for (a, s, src, min, _) in write_rows(&reg) {
        let t = target(&a, &s, &src);
        let inside = world(&reg, StaticVersions::new().with(&a, &s, &min));
        assert!(
            !inside
                .engine
                .offered_operations(&t, ArtifactKind::McpServer)
                .is_empty(),
            "{a}/{s}"
        );
        let out = world(&reg, StaticVersions::new().with(&a, &s, "0.0.1"));
        assert!(
            out.engine
                .offered_operations(&t, ArtifactKind::McpServer)
                .is_empty(),
            "{a}/{s}"
        );
        let e = out
            .engine
            .create_plan(Request::RawEdit {
                target: t,
                bytes: b"x".to_vec(),
            })
            .expect_err("raw edit outside the range");
        assert!(matches!(e, EngineError::VersionUnverified), "{e}");
    }
}

#[test]
fn the_version_of_a_sibling_surface_does_not_unlock_the_target() {
    let reg = shipped();
    // codex-cli holds the row; a detected codex-desktop version says nothing about it
    let rows = write_rows(&reg);
    let (a, s, src, min, _) = rows
        .iter()
        .find(|r| r.0 == "codex")
        .expect("codex row")
        .clone();
    let w = world(&reg, StaticVersions::new().with(&a, "codex-desktop", &min));
    let e = w
        .engine
        .create_plan(add(target(&a, &s, &src)))
        .expect_err("version of another surface");
    assert!(matches!(e, EngineError::VersionUnverified));
}

// ------------------------------------------------------------------------------ skill folder plans

fn skill_tree(name: &str) -> ams_core::tree::CandidateTree {
    ams_core::tree::CandidateTree::new([(
        "SKILL.md".to_owned(),
        format!("---\nname: {name}\ndescription: gate test\n---\nbody\n").into_bytes(),
    )])
    .expect("tree")
}

/// Every verified skill declaration of the shipped registry: adapter, surface, source, min, max.
fn skill_rows(r: &Registry) -> Vec<(String, String, String, String, String)> {
    let mut v = Vec::new();
    for e in r.entries() {
        for d in &e.descriptor.skill_writes {
            if let (true, Some(range)) = (d.verified, &d.verified_client_range) {
                v.push((
                    e.descriptor.id.0.clone(),
                    d.surface.0.clone(),
                    d.source.0.clone(),
                    range.min.clone(),
                    range.max.clone(),
                ));
            }
        }
    }
    v
}

fn folder_engine(
    reg: &Arc<Registry>,
    adapter: &str,
    source: &str,
    versions: StaticVersions,
) -> ams_core::engine::Engine {
    use ams_core::folderfakes::FakeFolders;
    use ams_core::folderports::ResolvedRoot;
    let rig = ams_core::txfakes::Rig::new();
    let folders = Arc::new(FakeFolders::new(rig.disk.clone(), rig.spy.clone()));
    folders.declare_root(
        adapter,
        ResolvedRoot {
            source: SourceId(source.into()),
            root: TargetPath(r"C:\Users\test\.client\skills".into()),
            display: "$HOME/.client/skills".into(),
            scope: ScopeKind::User,
            linked: false,
            exists: true,
            surfaces: Vec::new(),
        },
    );
    let auth = ams_core::mode::ModeSwitch::grant_write_after_confirmation();
    ams_core::engine::Engine::new(reg.clone(), rig.ports(), &auth)
        .with_versions(Arc::new(versions))
        .with_folders(folders)
}

#[test]
fn the_release_ships_two_skill_rows_and_each_follows_the_version_gate() {
    use ams_core::folder::FolderRequest;
    let reg = shipped();
    let rows = skill_rows(&reg);
    assert_eq!(rows.len(), 2, "{rows:?}");
    for (a, s, src, min, max) in rows {
        let t = target(&a, &s, &src);
        let try_plan = |v: StaticVersions| {
            folder_engine(&reg, &a, &src, v).create_folder_plan(FolderRequest::Install {
                target: t.clone(),
                name: "gate-skill".into(),
                tree: skill_tree("gate-skill"),
            })
        };
        for v in [&min, &max] {
            let r = try_plan(StaticVersions::new().with(&a, &s, v));
            assert!(r.is_ok(), "{a}/{s} {v}: {:?}", r.err());
        }
        for v in ["0.0.1", "99.0.0", "x"] {
            let e = try_plan(StaticVersions::new().with(&a, &s, v)).expect_err("outside");
            assert!(
                matches!(e, EngineError::VersionUnverified),
                "{a}/{s} {v}: {e}"
            );
        }
        let e = try_plan(StaticVersions::new()).expect_err("unknown");
        assert!(matches!(e, EngineError::VersionUnverified), "{a}/{s}: {e}");
    }
}

#[test]
fn a_skill_declaration_without_proof_is_refused_whatever_the_version() {
    use ams_core::folder::FolderRequest;
    let reg = shipped();
    for e in reg.entries() {
        for d in e.descriptor.skill_writes.iter().filter(|d| !d.verified) {
            let a = &e.descriptor.id.0;
            let eng = folder_engine(
                &reg,
                a,
                &d.source.0,
                StaticVersions::new().with(a, &d.surface.0, "9.9.9"),
            );
            let r = eng.create_folder_plan(FolderRequest::Install {
                target: target(a, &d.surface.0, &d.source.0),
                name: "gate-skill".into(),
                tree: skill_tree("gate-skill"),
            });
            assert!(
                matches!(r, Err(EngineError::NotWritable { .. })),
                "{a}/{}: {:?}",
                d.surface.0,
                r.err()
            );
        }
    }
}
