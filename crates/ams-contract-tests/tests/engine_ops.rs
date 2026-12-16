//! The seven operations through the real Codex and Kilo adapters over the fake ports: what each
//! operation writes, what it preserves and what the review shows.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use ams_adapter_api::model::{BindingChange, McpArtifactSpec, Transport};
use ams_core::conflict::{CarryNote, ConflictAction};
use ams_core::engine::Review;
use ams_core::error::EngineError;
use ams_core::ops::{OpState, Operation, PlanKind};
use ams_core::plan::{Request, WarningKind};
use ams_core::txports::{AuditResult, JournalPort};
use common::engine::*;

fn add_local(name: &str) -> Request {
    Request::AddBinding {
        target: codex_target(),
        artifact: McpArtifactSpec {
            name: name.into(),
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

fn text(r: &Review) -> String {
    plan_text(&r.plan)
}

// ------------------------------------------------------------------------------------- Codex

#[test]
fn codex_add_appends_one_table_and_changes_nothing_else() {
    let w = World::new();
    w.put(CODEX_PATH, CODEX_SAMPLE.as_bytes());
    let r = w.review(add_local("fetch"));
    let t = text(&r);
    assert!(t.starts_with(CODEX_SAMPLE), "{t}");
    let added = &t[CODEX_SAMPLE.len()..];
    assert_eq!(
        added,
        "\n[mcp_servers.fetch]\ncommand = \"uvx\"\nargs = [\"fetch-mcp\"]\nenabled = true\n"
    );
    assert_eq!(r.plan.kind, PlanKind::Domain(Operation::AddBinding));
}

#[test]
fn codex_add_to_a_file_without_final_newline_keeps_that_state() {
    let w = World::new();
    let src = "model = \"x\"";
    w.put(CODEX_PATH, src.as_bytes());
    let r = w.review(add_local("fetch"));
    let t = text(&r);
    assert!(t.starts_with(src) && !t.ends_with('\n'), "{t:?}");
}

#[test]
fn codex_add_keeps_crlf_and_the_byte_order_mark() {
    let w = World::new();
    let mut b = vec![0xEF, 0xBB, 0xBF];
    b.extend_from_slice(
        b"model = \"x\"\r\n\r\n[mcp_servers.a]\r\nurl = \"https://a.example/\"\r\n",
    );
    w.put(CODEX_PATH, &b);
    let r = w.review(add_local("fetch"));
    let out = r.plan.targets[0].candidate.clone();
    assert!(out.starts_with(&b), "original bytes are a prefix");
    let tail = String::from_utf8(out[b.len()..].to_vec()).unwrap();
    assert!(!tail.replace("\r\n", "").contains('\n'), "{tail:?}");
}

#[test]
fn codex_add_to_an_empty_file_creates_the_table() {
    let w = World::new();
    w.put(CODEX_PATH, b"");
    let r = w.review(add_local("fetch"));
    assert_eq!(
        text(&r),
        "[mcp_servers.fetch]\ncommand = \"uvx\"\nargs = [\"fetch-mcp\"]\nenabled = true\n"
    );
}

#[test]
fn codex_disable_sets_enabled_false_in_place_and_keeps_the_comment_after_it() {
    let w = World::new();
    w.put(CODEX_PATH, CODEX_SAMPLE.as_bytes());
    let r = w.review(Request::DisableBinding {
        target: codex_target(),
        name: "docs".into(),
    });
    let t = text(&r);
    assert_eq!(
        t,
        CODEX_SAMPLE.replace("enabled = true # keep me", "enabled = false # keep me")
    );
}

#[test]
fn codex_update_changes_the_arguments_and_leaves_the_credential_table_alone() {
    let w = World::new();
    w.put(CODEX_PATH, CODEX_SAMPLE.as_bytes());
    let r = w.review(Request::UpdateBinding {
        target: codex_target(),
        name: "docs".into(),
        change: BindingChange {
            set_enabled: None,
            set_transport: Some(Transport::Local {
                command: "npx".into(),
                args: vec!["-y".into(), "docs-mcp@2".into()],
            }),
        },
    });
    let t = text(&r);
    assert_eq!(
        t,
        CODEX_SAMPLE.replace(
            "args = [\"-y\", \"docs-mcp\"]",
            "args = [\"-y\", \"docs-mcp@2\"]"
        )
    );
    // the credential binding is listed by name and the value is nowhere in the plan review
    assert!(
        r.plan.targets[0]
            .preserved
            .iter()
            .any(|c| c.name == "DOCS_TOKEN")
    );
}

#[test]
fn codex_remove_deletes_the_table_and_its_sub_table_and_keeps_the_comment_above_flagged() {
    let w = World::new();
    w.put(CODEX_PATH, CODEX_SAMPLE.as_bytes());
    let r = w.review(Request::RemoveBinding {
        target: codex_target(),
        name: "docs".into(),
    });
    let t = text(&r);
    assert!(t.contains("# docs server: keep this note"), "{t}");
    assert!(!t.contains("[mcp_servers.docs"), "{t}");
    assert!(!t.contains("DOCS_TOKEN"), "{t}");
    assert!(t.contains("# profile note\n[profiles.fast]"), "{t}");
    assert!(
        r.plan
            .warnings
            .iter()
            .any(|w| w.kind == WarningKind::CommentKept && w.needs_ack)
    );
}

#[test]
fn codex_remove_of_an_entry_without_a_comment_has_no_kept_comment_flag() {
    let w = World::new();
    w.put(
        CODEX_PATH,
        b"[mcp_servers.a]\nurl = \"https://a.example/\"\n\n[mcp_servers.b]\nurl = \"https://b.example/\"\n",
    );
    let r = w.review(Request::RemoveBinding {
        target: codex_target(),
        name: "a".into(),
    });
    assert!(
        r.plan
            .warnings
            .iter()
            .all(|w| w.kind != WarningKind::CommentKept)
    );
    assert_eq!(text(&r), "[mcp_servers.b]\nurl = \"https://b.example/\"\n");
}

#[test]
fn codex_mixed_line_endings_block_the_write() {
    let w = World::new();
    w.put(CODEX_PATH, b"a = 1\r\nb = 2\n");
    let e = w.engine.create_plan(add_local("x")).unwrap_err();
    assert_eq!(e.code(), "AMS-ADP-010");
}

#[test]
fn codex_inline_server_blocks_an_edit_in_place() {
    let w = World::new();
    w.put(CODEX_PATH, b"[mcp_servers]\ndocs = { command = \"npx\" }\n");
    let e = w
        .engine
        .create_plan(Request::DisableBinding {
            target: codex_target(),
            name: "docs".into(),
        })
        .unwrap_err();
    assert_eq!(e.code(), "AMS-ADP-010");
}

// -------------------------------------------------------------------------------------- Kilo

fn add_remote_kilo(name: &str) -> Request {
    Request::AddBinding {
        target: kilo_target(),
        artifact: McpArtifactSpec {
            name: name.into(),
            transport: Transport::Remote {
                url: "https://new.example/mcp".into(),
            },
            enabled: None,
        },
        on_conflict: None,
        carried: CarryNote::default(),
    }
}

#[test]
fn kilo_add_appends_one_entry_inside_mcp_and_keeps_every_comment() {
    let w = World::new();
    w.put(KILO_PATH, KILO_SAMPLE.as_bytes());
    let r = w.review(add_remote_kilo("fresh"));
    let t = text(&r);
    assert!(t.contains("// Kilo configuration"), "{t}");
    assert!(t.contains("// docs server note"), "{t}");
    assert!(t.contains("\"fresh\""), "{t}");
    assert!(t.contains("\"instructions\": [\"rules/*.md\"]"), "{t}");
    let before: Vec<&str> = KILO_SAMPLE.lines().collect();
    for l in &before {
        if l.contains("\"other\"") || l.trim() == "}" || l.trim() == "}," {
            continue;
        }
        assert!(t.contains(l.trim_end_matches(',')), "line lost: {l}\n{t}");
    }
}

#[test]
fn kilo_disable_sets_enabled_false_and_keeps_the_trailing_comment() {
    let w = World::new();
    w.put(KILO_PATH, KILO_SAMPLE.as_bytes());
    let r = w.review(Request::DisableBinding {
        target: kilo_target(),
        name: "docs".into(),
    });
    assert_eq!(
        text(&r),
        KILO_SAMPLE.replace(
            "\"enabled\": true, // keep me",
            "\"enabled\": false, // keep me"
        )
    );
}

#[test]
fn kilo_remove_leaves_the_comment_above_and_flags_it() {
    let w = World::new();
    w.put(KILO_PATH, KILO_SAMPLE.as_bytes());
    let r = w.review(Request::RemoveBinding {
        target: kilo_target(),
        name: "docs".into(),
    });
    let t = text(&r);
    assert!(t.contains("// docs server note"), "{t}");
    assert!(!t.contains("DOCS_TOKEN"), "{t}");
    assert!(t.contains("\"other\""), "{t}");
    assert!(
        r.plan
            .warnings
            .iter()
            .any(|w| w.kind == WarningKind::CommentKept && w.needs_ack)
    );
}

#[test]
fn kilo_update_the_endpoint_of_a_remote_entry() {
    let w = World::new();
    w.put(KILO_PATH, KILO_SAMPLE.as_bytes());
    let r = w.review(Request::UpdateBinding {
        target: kilo_target(),
        name: "other".into(),
        change: BindingChange {
            set_enabled: None,
            set_transport: Some(Transport::Remote {
                url: "https://moved.example/mcp".into(),
            }),
        },
    });
    assert_eq!(
        text(&r),
        KILO_SAMPLE.replace("https://other.example/mcp", "https://moved.example/mcp")
    );
}

#[test]
fn kilo_two_config_sources_block_every_write() {
    let w = World::new();
    w.put(KILO_PATH, KILO_SAMPLE.as_bytes());
    w.put(KILO_JSON_PATH, b"{}");
    for req in [
        add_remote_kilo("x"),
        Request::DisableBinding {
            target: kilo_target(),
            name: "docs".into(),
        },
        Request::RawEdit {
            target: kilo_target(),
            bytes: b"{}".to_vec(),
        },
    ] {
        let e = w.engine.create_plan(req).unwrap_err();
        assert!(
            matches!(
                e,
                EngineError::SourceBlocked {
                    reason: "ambiguous"
                }
            ),
            "{e:?}"
        );
    }
    assert_eq!(w.get(KILO_PATH), KILO_SAMPLE.as_bytes(), "nothing written");
}

#[test]
fn kilo_add_to_a_file_without_an_mcp_object_creates_it() {
    let w = World::new();
    w.put(KILO_PATH, b"{\n  \"model\": \"x\"\n}\n");
    let r = w.review(add_remote_kilo("fresh"));
    let t = text(&r);
    assert!(t.contains("\"mcp\""), "{t}");
    assert!(t.contains("\"model\": \"x\""), "{t}");
}

// ------------------------------------------------------------------- name conflicts and idempotence

#[test]
fn a_name_conflict_needs_an_explicit_action_and_an_equal_entry_is_nothing_to_do() {
    let w = World::new();
    w.put(CODEX_PATH, CODEX_SAMPLE.as_bytes());
    let different = Request::AddBinding {
        target: codex_target(),
        artifact: McpArtifactSpec {
            name: "docs".into(),
            transport: Transport::Remote {
                url: "https://docs.example/".into(),
            },
            enabled: None,
        },
        on_conflict: None,
        carried: CarryNote::default(),
    };
    assert!(matches!(
        w.engine.create_plan(different.clone()).unwrap_err(),
        EngineError::Conflict
    ));
    let same = Request::AddBinding {
        target: codex_target(),
        artifact: McpArtifactSpec {
            name: "docs".into(),
            transport: Transport::Local {
                command: "npx".into(),
                args: vec!["-y".into(), "docs-mcp".into()],
            },
            enabled: None,
        },
        on_conflict: None,
        carried: CarryNote::default(),
    };
    assert!(matches!(
        w.engine.create_plan(same).unwrap_err(),
        EngineError::NothingToDo
    ));
    // overwrite switches the transport; the credential table stays
    let mut over = different;
    if let Request::AddBinding { on_conflict, .. } = &mut over {
        *on_conflict = Some(ConflictAction::OverwriteTarget);
    }
    let r = w.engine.create_plan(over).unwrap();
    let t = text(&Review {
        plan: r.plan.clone(),
        token: r.token,
    });
    assert!(t.contains("url = \"https://docs.example/\""), "{t}");
    assert!(!t.contains("command = \"npx\""), "{t}");
    assert!(t.contains("DOCS_TOKEN"), "{t}");
}

#[test]
fn removal_everywhere_lists_every_target_and_needs_the_multi_target_acknowledgement() {
    let w = World::new();
    w.put(CODEX_PATH, CODEX_SAMPLE.as_bytes());
    w.put(KILO_PATH, KILO_SAMPLE.as_bytes());
    let r = w.review(Request::RemoveEverywhere {
        targets: vec![
            (codex_target(), "docs".into()),
            (kilo_target(), "docs".into()),
        ],
    });
    assert_eq!(r.plan.targets.len(), 2);
    assert!(
        r.plan
            .warnings
            .iter()
            .any(|w| w.kind == WarningKind::MultiTarget && w.needs_ack)
    );
    assert!(matches!(
        w.engine
            .create_plan(Request::RemoveEverywhere { targets: vec![] })
            .unwrap_err(),
        EngineError::BadRequest
    ));
}

#[test]
fn uninstall_content_is_typed_and_refused_with_a_stable_code() {
    let w = World::new();
    let e = w
        .engine
        .create_plan(Request::UninstallContent {
            content: "x".into(),
        })
        .unwrap_err();
    assert_eq!(e.code(), "AMS-ENG-014");
}

#[test]
fn a_full_apply_writes_the_candidate_audits_and_marks_the_snapshot_known_good() {
    let w = World::new();
    w.put(CODEX_PATH, CODEX_SAMPLE.as_bytes());
    let rep = w
        .run(
            &w.engine,
            Request::DisableBinding {
                target: codex_target(),
                name: "docs".into(),
            },
        )
        .unwrap();
    assert_eq!(rep.result, AuditResult::Succeeded);
    assert_eq!(
        String::from_utf8(w.get(CODEX_PATH)).unwrap(),
        CODEX_SAMPLE.replace("enabled = true # keep me", "enabled = false # keep me")
    );
    let rec = w.rig.journal.load(rep.operation).unwrap();
    assert_eq!(rec.state, OpState::Succeeded);
    assert_eq!(w.rig.journal.audits().len(), 1);
    let snap = rep.snapshot.unwrap();
    assert!(w.rig.snapshots.info(snap).unwrap().known_good);
}
