//! Safety properties of the engine: no secret in any plan view, journal record or error; Raw Config
//! through the same pipeline; instruction sources unwritable by any path (INV-8); the snapshot cap
//! with its prune plan and warning (AMS-D30).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use ams_adapter_api::model::{McpArtifactSpec, SourceId, Transport};
use ams_core::conflict::CarryNote;
use ams_core::error::EngineError;
use ams_core::ops::{OpState, Operation, OperationId, PlanId, PlanKind, SnapshotId, TargetPath};
use ams_core::plan::{Request, Stage, TargetRef, WarningKind};
use ams_core::present;
use ams_core::redact::Redactor;
use ams_core::txports::{
    AuditResult, ClockIds, JournalPort, OperationRecord, PathProgress, PathRecord, RetentionPolicy,
    SnapshotInfo, SnapshotPort, SnapshotRequest,
};
use ams_view::DiffKind;
use common::engine::*;

const SECRETS: [&str; 6] = [
    "sentinel-secret-1",
    "sentinel-secret-2",
    "hunter2",
    "abc123tok",
    "s3cr3t-arg-value",
    "sentinel-secret-9",
];

fn assert_clean(label: &str, shown: &str) {
    for s in SECRETS {
        assert!(!shown.contains(s), "{label} leaks {s}:\n{shown}");
    }
}

fn view_of(w: &World, r: &ams_core::engine::Review) -> ams_view::PlanReview {
    present::review(
        &r.plan,
        r.token,
        "$AMS_DATA/snapshots",
        5 << 30,
        &Redactor::new(),
    )
    .tap(|_| {
        let _ = w;
    })
}

trait Tap: Sized {
    fn tap(self, f: impl FnOnce(&Self)) -> Self {
        f(&self);
        self
    }
}
impl<T> Tap for T {}

fn secret_add() -> Request {
    Request::AddBinding {
        target: codex_target(),
        artifact: McpArtifactSpec {
            name: "remote".into(),
            transport: Transport::Remote {
                url: "https://user:hunter2@h.example/p?api_key=abc123tok".into(),
            },
            enabled: None,
        },
        on_conflict: None,
        carried: CarryNote::default(),
    }
}

#[test]
fn no_secret_reaches_a_plan_view_a_journal_record_an_audit_record_or_an_error() {
    let w = World::new();
    w.put(CODEX_PATH, CODEX_SAMPLE.as_bytes());
    w.put(KILO_PATH, KILO_SAMPLE.as_bytes());
    let mut shown = String::new();
    for req in [
        secret_add(),
        Request::RemoveBinding {
            target: codex_target(),
            name: "docs".into(),
        },
        Request::RemoveBinding {
            target: kilo_target(),
            name: "docs".into(),
        },
        Request::DisableBinding {
            target: kilo_target(),
            name: "docs".into(),
        },
        Request::RemoveEverywhere {
            targets: vec![
                (codex_target(), "docs".into()),
                (kilo_target(), "docs".into()),
            ],
        },
    ] {
        let r = w.review(req);
        // the plan itself holds client bytes in memory; its Debug form must not print them
        assert_clean("plan debug", &format!("{:?}", r.plan));
        let v = view_of(&w, &r);
        assert_clean("plan view", &format!("{v:?}"));
        w.engine.cancel_plan(r.plan.id).unwrap();
        shown.push_str(&format!("{v:?}"));
    }
    // a full apply, then every record
    let op = w
        .run(
            &w.engine,
            Request::RemoveBinding {
                target: codex_target(),
                name: "docs".into(),
            },
        )
        .unwrap()
        .operation;
    assert_clean("journal", &format!("{:?}", w.rig.journal.records()));
    assert_clean("audit", &format!("{:?}", w.rig.journal.audits()));
    let hist = w.rig.journal.history().unwrap();
    let hv = present::history(&hist, 1, &Redactor::new());
    assert_clean("history view", &format!("{hv:?}"));
    let rep = w.rig.journal.load(op).unwrap();
    assert_clean("record", &format!("{rep:?}"));
    // every error text and its user-facing form
    let errors = [
        w.engine
            .create_plan(Request::UninstallContent {
                content: "x".into(),
            })
            .unwrap_err(),
        EngineError::ExternalChange,
        EngineError::Envelope,
        EngineError::Adapter(ams_adapter_api::error::AdapterError::LossyWriteBlocked {
            field: ams_adapter_api::error::BoundedName::new("mcp_servers"),
        }),
    ];
    for e in &errors {
        assert_clean("error", &format!("{e} {e:?}"));
        let u = present::user_facing(e, ams_core::error::Recovery::NotNeeded);
        assert_clean("user text", &format!("{u:?}"));
    }
    let _ = shown;
}

#[test]
fn the_raw_diff_of_a_credential_edit_shows_one_redacted_row_and_no_value() {
    let w = World::new();
    w.put(CODEX_PATH, CODEX_SAMPLE.as_bytes());
    let edited = CODEX_SAMPLE.replace("sentinel-secret-1", "sentinel-secret-9");
    let r = w.review(Request::RawEdit {
        target: codex_target(),
        bytes: edited.into_bytes(),
    });
    let v = view_of(&w, &r);
    assert_clean("raw view", &format!("{v:?}"));
    assert!(
        v.targets[0]
            .diff
            .iter()
            .any(|d| d.kind == DiffKind::Redacted),
        "{:?}",
        v.targets[0].diff
    );
}

#[test]
fn a_preserved_credential_binding_shows_its_name_and_a_hidden_value() {
    let w = World::new();
    w.put(CODEX_PATH, CODEX_SAMPLE.as_bytes());
    let r = w.review(Request::DisableBinding {
        target: codex_target(),
        name: "docs".into(),
    });
    let v = view_of(&w, &r);
    assert!(
        v.preserved
            .iter()
            .any(|p| p.binding.name.as_str() == "DOCS_TOKEN")
    );
    assert!(
        v.preserved
            .iter()
            .all(|p| p.binding.value.label() == "Redacted value")
    );
}

#[test]
fn the_review_lists_everything_the_apply_review_must_show() {
    let w = World::new();
    w.put(CODEX_PATH, CODEX_SAMPLE.as_bytes());
    let r = w.review(Request::RemoveBinding {
        target: codex_target(),
        name: "docs".into(),
    });
    let v = view_of(&w, &r);
    // INV-3: operation, surfaces, layers, resolved paths, semantic changes, raw diff, warnings with
    // the kept-comment flag, snapshot location and wording, rollback behaviour, steps
    assert_eq!(v.operation.as_str(), "Remove binding");
    let t = &v.targets[0];
    assert_eq!(t.surfaces.len(), 3);
    assert_eq!(t.layer.as_str(), "User (global)");
    assert_eq!(t.display_path.as_str(), "$CODEX_HOME/config.toml");
    assert_eq!(t.resolved_path.as_str(), CODEX_PATH);
    assert!(!v.changes.is_empty());
    assert!(t.diff.iter().any(|d| d.kind == DiffKind::Removed));
    assert!(
        t.diff.iter().any(|d| d.comment_kept),
        "the kept comment is marked in the diff"
    );
    assert!(v.warnings.iter().any(|w| {
        w.kind == WarningKind::CommentKept
            && w.text
                .as_str()
                .contains("Comment kept, its entry was removed")
    }));
    assert!(v.snapshot.wording.as_str().contains("immediately before"));
    assert_eq!(v.snapshot.location.as_str(), "$AMS_DATA/snapshots");
    assert!(v.rollback.as_str().contains("restored from the snapshot"));
    assert_eq!(v.steps.len(), 5);
    assert_eq!(v.required_acks(), vec![WarningKind::CommentKept]);
    assert_eq!(v.confirm_token.0, r.token.0);
}

// ------------------------------------------------------------------------------------ Raw Config

#[test]
fn raw_config_runs_the_same_pipeline_with_a_snapshot_an_audit_and_the_advanced_warning() {
    let w = World::new();
    w.put(CODEX_PATH, CODEX_SAMPLE.as_bytes());
    let edited = format!("{CODEX_SAMPLE}\n[mcp_servers.extra]\nurl = \"https://x.example/\"\n");
    let r = w.review(Request::RawEdit {
        target: codex_target(),
        bytes: edited.clone().into_bytes(),
    });
    assert_eq!(r.plan.kind, PlanKind::RawEdit);
    assert!(
        r.plan
            .warnings
            .iter()
            .any(|w| w.kind == WarningKind::RawEdit && w.needs_ack)
    );
    assert!(matches!(
        w.engine.confirm(r.plan.id, r.token, &[]).unwrap_err(),
        EngineError::AckMissing
    ));
    let rep = w.apply_review(&r, &mut Vec::new()).unwrap();
    assert_eq!(w.get(CODEX_PATH), edited.as_bytes());
    let stages: Vec<String> = w
        .rig
        .spy
        .calls()
        .into_iter()
        .filter(|c| c.starts_with("stage:"))
        .collect();
    let expected: Vec<String> = [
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
    ]
    .iter()
    .map(|s| format!("stage:{s:?}"))
    .collect();
    assert_eq!(stages, expected);
    assert!(rep.snapshot.is_some());
    let a = w.rig.journal.audits();
    assert_eq!(a.len(), 1);
    assert_eq!(a[0].kind, PlanKind::RawEdit);
    // rolled back through the normal restore
    let r2 = w.review(Request::RestoreSnapshot {
        operation: rep.operation,
    });
    w.apply_review(&r2, &mut Vec::new()).unwrap();
    assert_eq!(w.get(CODEX_PATH), CODEX_SAMPLE.as_bytes());
}

#[test]
fn raw_text_the_adapter_cannot_read_is_refused_before_anything_is_made() {
    let w = World::new();
    w.put(CODEX_PATH, CODEX_SAMPLE.as_bytes());
    let e = w
        .engine
        .create_plan(Request::RawEdit {
            target: codex_target(),
            bytes: b"[mcp_servers.a\nbroken".to_vec(),
        })
        .unwrap_err();
    assert!(matches!(e, EngineError::RawInvalid));
    let e = w
        .engine
        .create_plan(Request::RawEdit {
            target: codex_target(),
            bytes: vec![0xFF, 0xFE, 0x00],
        })
        .unwrap_err();
    assert!(matches!(e, EngineError::RawInvalid));
    assert!(w.rig.snapshots.ids().is_empty());
    assert_eq!(w.rig.spy.count("write"), 0);
}

#[test]
fn a_raw_edit_with_the_same_text_has_nothing_to_do() {
    let w = World::new();
    w.put(KILO_PATH, KILO_SAMPLE.as_bytes());
    let e = w
        .engine
        .create_plan(Request::RawEdit {
            target: kilo_target(),
            bytes: KILO_SAMPLE.as_bytes().to_vec(),
        })
        .unwrap_err();
    assert!(matches!(e, EngineError::NothingToDo));
}

#[test]
fn a_raw_edit_that_changes_the_instruction_references_of_the_file_is_refused() {
    let w = World::new();
    w.put(KILO_PATH, KILO_SAMPLE.as_bytes());
    let changed = KILO_SAMPLE.replace("rules/*.md", "other/*.md");
    let e = w
        .engine
        .create_plan(Request::RawEdit {
            target: kilo_target(),
            bytes: changed.into_bytes(),
        })
        .unwrap_err();
    assert!(matches!(e, EngineError::InstructionSource), "{e:?}");
    // an edit of the MCP part of the same file is allowed
    let ok = KILO_SAMPLE.replace("https://other.example/mcp", "https://moved.example/mcp");
    w.engine
        .create_plan(Request::RawEdit {
            target: kilo_target(),
            bytes: ok.into_bytes(),
        })
        .unwrap();
}

#[test]
fn a_raw_edit_is_a_pipeline_write_so_an_injected_failure_restores_the_file() {
    let w = World::new();
    w.put(CODEX_PATH, CODEX_SAMPLE.as_bytes());
    w.rig.spy.fail_after("write.replace", 1);
    let e = w
        .run(
            &w.engine,
            Request::RawEdit {
                target: codex_target(),
                bytes: format!("{CODEX_SAMPLE}# more\n").into_bytes(),
            },
        )
        .unwrap_err();
    assert_eq!(e.recovery, ams_core::error::Recovery::Recovered);
    assert_eq!(w.get(CODEX_PATH), CODEX_SAMPLE.as_bytes());
}

// ---------------------------------------------------------------------- instruction sources (INV-8)

fn instruction_target(source: &str) -> TargetRef {
    TargetRef {
        adapter: ams_adapter_api::model::AdapterId("codex".into()),
        surface: ams_adapter_api::model::SurfaceId("codex-cli".into()),
        source: SourceId(source.into()),
    }
}

#[test]
fn an_instruction_source_cannot_be_written_by_any_request() {
    let w = World::new();
    w.put(r"C:\Users\test\.codex\AGENTS.md", b"# rules\n");
    for source in ["codex.agents", "codex.agents.override"] {
        let t = instruction_target(source);
        let requests = vec![
            Request::AddBinding {
                target: t.clone(),
                artifact: McpArtifactSpec {
                    name: "x".into(),
                    transport: Transport::Remote {
                        url: "https://x/".into(),
                    },
                    enabled: None,
                },
                on_conflict: None,
                carried: CarryNote::default(),
            },
            Request::UpdateBinding {
                target: t.clone(),
                name: "x".into(),
                change: Default::default(),
            },
            Request::DisableBinding {
                target: t.clone(),
                name: "x".into(),
            },
            Request::RemoveBinding {
                target: t.clone(),
                name: "x".into(),
            },
            Request::RemoveEverywhere {
                targets: vec![(t.clone(), "x".into())],
            },
            Request::RawEdit {
                target: t.clone(),
                bytes: b"# new rules\n".to_vec(),
            },
        ];
        for req in requests {
            let e = w.engine.create_plan(req).unwrap_err();
            assert!(
                matches!(
                    e,
                    EngineError::InstructionSource | EngineError::NotWritable { rule: "no-row" }
                ),
                "{source}: {e:?}"
            );
        }
    }
    assert_eq!(w.rig.spy.count("write"), 0);
}

#[test]
fn a_restore_of_a_record_that_names_an_instruction_source_is_refused() {
    let w = World::new();
    // a journal that was edited by hand: a path of an instruction source with a snapshot
    w.put(r"C:\Users\test\.codex\AGENTS.md", b"# rules\n");
    let snap = w
        .rig
        .snapshots
        .create(&SnapshotRequest {
            operation: OperationId(50),
            targets: vec![TargetPath(r"C:\Users\test\.codex\AGENTS.md".into())],
        })
        .unwrap()
        .id;
    w.rig
        .journal
        .begin(OperationRecord {
            id: OperationId(50),
            plan: PlanId(50),
            kind: PlanKind::Domain(Operation::RemoveBinding),
            state: OpState::Planned,
            attempts: 0,
            paths: vec![PathRecord {
                target: TargetPath(r"C:\Users\test\.codex\AGENTS.md".into()),
                adapter: ams_adapter_api::model::AdapterId("codex".into()),
                source: SourceId("codex.agents".into()),
                display: "$CODEX_HOME/AGENTS.md".into(),
                before: ams_core::ops::FileFp::of(b"# old\n"),
                after: ams_core::ops::FileFp::of(b"# rules\n"),
                progress: PathProgress::Verified,
            }],
            snapshot: Some(snap),
            code: None,
            restores: None,
            created: 1,
            updated: 1,
        })
        .unwrap();
    for s in [
        OpState::Confirmed,
        OpState::Snapshotting,
        OpState::Applying,
        OpState::Verifying,
        OpState::Succeeded,
    ] {
        w.rig.journal.transition(OperationId(50), s, None).unwrap();
    }
    let e = w
        .engine
        .create_plan(Request::RestoreSnapshot {
            operation: OperationId(50),
        })
        .unwrap_err();
    assert!(matches!(e, EngineError::InstructionSource), "{e:?}");
}

#[test]
fn a_registry_row_that_declares_an_instruction_write_is_rejected_at_start_up() {
    fn bad() -> ams_adapter_api::AdapterEntry {
        let mut e = ams_adapter_codex::register();
        for r in e
            .descriptor
            .rows
            .iter_mut()
            .filter(|r| r.artifact == ams_adapter_api::model::ArtifactKind::Instruction)
        {
            r.write = Some(write_table(("1", "2")));
        }
        e
    }
    let f = ams_registry::Registry::new(&[bad]).unwrap_err();
    assert!(
        f.iter()
            .any(|x| x.rule == ams_registry::Rule::V08InstructionCannotWrite)
    );
}

// --------------------------------------------------------------------------------- the snapshot cap

fn old_snapshot(id: u64, days: i64, now: i64, bytes: u64, good: bool) -> SnapshotInfo {
    SnapshotInfo {
        id: SnapshotId(id),
        operation: OperationId(id),
        created: now - days * 86_400,
        targets: vec![TargetPath(CODEX_PATH.into())],
        bytes,
        known_good: good,
    }
}

#[test]
fn a_new_snapshot_that_would_pass_the_cap_shows_a_warning_with_the_bytes_and_prunes_before_it() {
    let policy = RetentionPolicy {
        keep_days: 30,
        keep_last: 20,
        cap_bytes: 5_000,
        cap_keep_last: 3,
    };
    let w = World::with_policy(policy);
    w.put(CODEX_PATH, CODEX_SAMPLE.as_bytes());
    let now = w.rig.clock.now();
    // seven snapshots of 1000 bytes: the oldest one is the last known-good
    for i in 0..7u64 {
        w.rig.snapshots.insert_old(
            old_snapshot(100 + i, 20 - i as i64, now, 1000, i == 0),
            &[(CODEX_PATH, b"x")],
        );
    }
    let r = w.review(Request::DisableBinding {
        target: codex_target(),
        name: "docs".into(),
    });
    assert!(r.plan.prune.would_pass_cap);
    let warn = r
        .plan
        .warnings
        .iter()
        .find(|w| w.kind == WarningKind::SnapshotCap)
        .unwrap();
    assert!(warn.needs_ack);
    // 7000 held + the new snapshot, cap 5000: the oldest beyond the last three go, never id 100
    assert!(!r.plan.prune.by_cap.contains(&SnapshotId(100)));
    assert!(r.plan.prune.freed_bytes >= 3000, "{:?}", r.plan.prune);
    let v = view_of(&w, &r);
    let text = v
        .warnings
        .iter()
        .find(|w| w.kind == WarningKind::SnapshotCap)
        .unwrap()
        .text
        .as_str()
        .to_owned();
    assert!(text.contains("older snapshot(s)"), "{text}");
    assert_eq!(
        v.snapshot.prune.unwrap().snapshots as usize,
        r.plan.prune.snapshot_count()
    );
    assert_eq!(v.snapshot.cap_bytes, 5 << 30);

    // the warning must be acknowledged, and the prune happens before the new snapshot
    assert!(matches!(
        w.engine.confirm(r.plan.id, r.token, &[]).unwrap_err(),
        EngineError::AckMissing
    ));
    let before = w.rig.snapshots.ids().len();
    let rep = w.apply_review(&r, &mut Vec::new()).unwrap();
    assert_eq!(rep.result, AuditResult::Succeeded);
    let ids = w.rig.snapshots.ids();
    assert!(
        ids.contains(&SnapshotId(100)),
        "the last known-good snapshot stays"
    );
    for kept in [104, 105, 106] {
        assert!(
            ids.contains(&SnapshotId(kept)),
            "the last three stay: {ids:?}"
        );
    }
    assert!(
        ids.len() < before + 1,
        "older snapshots were removed: {ids:?}"
    );
    let total: u64 = ids
        .iter()
        .map(|i| w.rig.snapshots.info(*i).unwrap().bytes)
        .sum();
    assert!(total <= 5_000 + 500, "total after: {total}");
}

#[test]
fn under_the_cap_there_is_no_cap_warning() {
    let w = World::new();
    w.put(CODEX_PATH, CODEX_SAMPLE.as_bytes());
    let r = w.review(Request::DisableBinding {
        target: codex_target(),
        name: "docs".into(),
    });
    assert!(
        r.plan
            .warnings
            .iter()
            .all(|w| w.kind != WarningKind::SnapshotCap)
    );
    assert!(view_of(&w, &r).snapshot.prune.is_none());
}

#[test]
fn the_age_rule_runs_after_a_successful_operation_and_keeps_the_last_twenty() {
    let w = World::new();
    w.put(CODEX_PATH, CODEX_SAMPLE.as_bytes());
    let now = w.rig.clock.now();
    for i in 0..22u64 {
        w.rig.snapshots.insert_old(
            old_snapshot(200 + i, 100 + i as i64, now, 10, i == 21),
            &[(CODEX_PATH, b"x")],
        );
    }
    w.run(
        &w.engine,
        Request::DisableBinding {
            target: codex_target(),
            name: "docs".into(),
        },
    )
    .unwrap();
    let ids = w.rig.snapshots.ids();
    // 22 old + 1 new: the new one is the last known-good snapshot now; the three oldest are older
    // than 30 days and beyond the last 20, so they go
    assert_eq!(ids.len(), 20, "{ids:?}");
    assert!(!ids.contains(&SnapshotId(221)));
    assert!(ids.contains(&SnapshotId(218)));
}

// ------------------------------------------------------------------------------------- history

#[test]
fn the_history_view_lists_operations_with_state_code_and_recovery_flag() {
    let w = World::new();
    w.put(CODEX_PATH, CODEX_SAMPLE.as_bytes());
    w.rig.spy.fail("write.replace", 1);
    let _ = w.run(
        &w.engine,
        Request::DisableBinding {
            target: codex_target(),
            name: "docs".into(),
        },
    );
    w.rig.spy.clear_faults();
    w.run(
        &w.engine,
        Request::DisableBinding {
            target: codex_target(),
            name: "docs".into(),
        },
    )
    .unwrap();
    let h = present::history(&w.rig.journal.history().unwrap(), 3, &Redactor::new());
    assert_eq!(h.rows.len(), 2);
    assert_eq!(h.rows[0].state, ams_view::OperationStateView::Succeeded);
    assert!(h.rows[0].can_restore);
    assert_eq!(h.rows[1].state, ams_view::OperationStateView::Recovered);
    assert_eq!(h.rows[1].code, Some("AMS-ENG-011"));
    assert_eq!(h.recovery_required, 0);
}
