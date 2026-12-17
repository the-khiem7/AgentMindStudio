//! The pipeline of sourcecode section 2 against the fake ports: its order, the recheck, idempotence
//! (TST-36), rollback to the exact bytes, confirmation, cancellation and the capability gate.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use ams_adapter_api::model::{AdapterId, McpArtifactSpec, SourceId, SurfaceId, Transport};
use ams_core::conflict::CarryNote;
use ams_core::error::{EngineError, Recovery};
use ams_core::ops::{ConfirmToken, FileFp, OpState, TargetPath};
use ams_core::plan::{ApplyEvent, Request, Stage, TargetRef, WarningKind};
use ams_core::process::CancelToken;
use ams_core::txports::{AuditResult, JournalPort, PathProgress};
use common::engine::*;

fn disable_docs() -> Request {
    Request::DisableBinding {
        target: codex_target(),
        name: "docs".into(),
    }
}

fn disabled_sample() -> String {
    CODEX_SAMPLE.replace("enabled = true # keep me", "enabled = false # keep me")
}

fn stage_marks(w: &World) -> Vec<String> {
    w.rig
        .spy
        .calls()
        .into_iter()
        .filter(|c| c.starts_with("stage:"))
        .collect()
}

fn position(calls: &[String], what: &str) -> usize {
    calls
        .iter()
        .position(|c| c == what)
        .unwrap_or_else(|| panic!("{what} was never called: {calls:?}"))
}

// ----------------------------------------------------------------------------------- the order

#[test]
fn the_pipeline_runs_in_the_binding_order() {
    let w = World::new();
    w.put(CODEX_PATH, CODEX_SAMPLE.as_bytes());
    let mut events = Vec::new();
    let r = w.review(disable_docs());
    w.apply_review(&r, &mut events).unwrap();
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
    assert_eq!(stage_marks(&w), expected);

    // the effects inside the stages happen in order too
    let c = w.rig.spy.calls();
    let order = [
        "snapshot.create",
        "snapshot.verify",
        "fingerprint",
        "write",
        "write.lock",
        "write.recheck",
        "write.temp",
        "write.flush",
        "write.replace",
        "journal.audit",
    ];
    let at: Vec<usize> = order.iter().map(|o| position(&c, o)).collect();
    assert!(
        at.windows(2).all(|p| p[0] < p[1]),
        "{order:?} at {at:?}\n{c:?}"
    );
    // the reparse reads the file again through discovery after the write
    let reparse_discover = c
        .iter()
        .enumerate()
        .filter(|(_, x)| *x == "discover")
        .map(|(i, _)| i)
        .next_back()
        .unwrap();
    assert!(reparse_discover > position(&c, "write.replace"));
    // the apply events carry the same stages and one progress event per step of the path
    let stages: Vec<Stage> = events
        .iter()
        .filter_map(|e| match e {
            ApplyEvent::Stage(s) => Some(*s),
            _ => None,
        })
        .collect();
    assert_eq!(
        stages,
        vec![
            Stage::Snapshot,
            Stage::Recheck,
            Stage::AtomicWrite,
            Stage::Reparse,
            Stage::Audit
        ]
    );
    let progress: Vec<PathProgress> = events
        .iter()
        .filter_map(|e| match e {
            ApplyEvent::Path { progress, .. } => Some(*progress),
            _ => None,
        })
        .collect();
    assert_eq!(
        progress,
        vec![
            PathProgress::Snapshotted,
            PathProgress::Written,
            PathProgress::Verified
        ]
    );
}

#[test]
fn no_file_is_written_before_the_snapshot_exists_and_is_verified() {
    let w = World::new();
    w.put(CODEX_PATH, CODEX_SAMPLE.as_bytes());
    w.put(KILO_PATH, KILO_SAMPLE.as_bytes());
    let r = w.review(Request::RemoveEverywhere {
        targets: vec![
            (codex_target(), "docs".into()),
            (kilo_target(), "docs".into()),
        ],
    });
    w.apply_review(&r, &mut Vec::new()).unwrap();
    let c = w.rig.spy.calls();
    let first_write = position(&c, "write.replace");
    assert!(position(&c, "snapshot.create") < first_write);
    assert!(position(&c, "snapshot.verify") < first_write);
    // both paths were rechecked before either was replaced
    let fp: Vec<usize> = c
        .iter()
        .enumerate()
        .filter(|(_, x)| *x == "fingerprint")
        .map(|(i, _)| i)
        .collect();
    assert!(fp.len() >= 2 && fp[1] < first_write, "{c:?}");
    assert_eq!(w.rig.spy.count("write.replace"), 2);
    // one snapshot covers every path of the operation
    let ids = w.rig.snapshots.ids();
    assert_eq!(ids.len(), 1);
    assert_eq!(w.rig.snapshots.info(ids[0]).unwrap().targets.len(), 2);
}

// ------------------------------------------------------------------------------------ recheck

#[test]
fn a_changed_fingerprint_at_recheck_aborts_with_no_write() {
    let w = World::new();
    w.put(CODEX_PATH, CODEX_SAMPLE.as_bytes());
    let r = w.review(disable_docs());
    let edited = format!("{CODEX_SAMPLE}\n# edited elsewhere\n");
    let disk = w.rig.disk.clone();
    let e2 = edited.clone();
    w.rig.spy.on("fingerprint", 1, move || {
        disk.put(CODEX_PATH, e2.as_bytes())
    });
    let err = w.apply_review(&r, &mut Vec::new()).unwrap_err();
    assert!(matches!(err.error, EngineError::ExternalChange), "{err}");
    assert_eq!(err.recovery, Recovery::NotNeeded);
    assert_eq!(
        w.get(CODEX_PATH),
        edited.as_bytes(),
        "the external edit is untouched"
    );
    assert_eq!(w.rig.spy.count("write"), 0, "no write was attempted");
    let rec = w.rig.journal.load(err.operation.unwrap()).unwrap();
    assert_eq!(rec.state, OpState::Failed);
    assert_eq!(rec.code.as_deref(), Some("AMS-ENG-005"));
    assert_eq!(
        w.rig.journal.audits().last().unwrap().result,
        AuditResult::Failed
    );
}

#[test]
fn an_edit_between_the_recheck_and_the_replace_is_caught_by_the_write_port() {
    let w = World::new();
    w.put(CODEX_PATH, CODEX_SAMPLE.as_bytes());
    let r = w.review(disable_docs());
    let edited = format!("{CODEX_SAMPLE}# late edit\n");
    let disk = w.rig.disk.clone();
    let e2 = edited.clone();
    w.rig.spy.on("write.recheck", 1, move || {
        disk.put(CODEX_PATH, e2.as_bytes())
    });
    let err = w.apply_review(&r, &mut Vec::new()).unwrap_err();
    assert!(matches!(err.error, EngineError::ExternalChange));
    assert_eq!(w.get(CODEX_PATH), edited.as_bytes());
    assert_eq!(
        err.recovery,
        Recovery::NotNeeded,
        "nothing of ours to restore"
    );
}

#[test]
fn a_stale_plan_is_never_applied_after_the_file_changed_before_confirmation() {
    let w = World::new();
    w.put(CODEX_PATH, CODEX_SAMPLE.as_bytes());
    let r = w.review(disable_docs());
    let edited = format!("{CODEX_SAMPLE}\nextra = 1\n");
    w.put(CODEX_PATH, edited.as_bytes());
    let err = w.apply_review(&r, &mut Vec::new()).unwrap_err();
    assert!(matches!(err.error, EngineError::ExternalChange));
    assert_eq!(w.get(CODEX_PATH), edited.as_bytes());
}

// ------------------------------------------------------------------------------ confirm token

#[test]
fn apply_needs_the_confirmation_and_the_token_works_once() {
    let w = World::new();
    w.put(CODEX_PATH, CODEX_SAMPLE.as_bytes());
    let r = w.review(disable_docs());
    let id = r.plan.id;
    assert!(matches!(
        w.engine
            .apply(id, &CancelToken::default(), &mut |_| {})
            .unwrap_err()
            .error,
        EngineError::NotConfirmed
    ));
    assert!(matches!(
        w.engine.confirm(id, ConfirmToken(1), &[]).unwrap_err(),
        EngineError::BadToken
    ));
    assert_eq!(w.rig.spy.count("write"), 0);
    w.engine
        .confirm(id, r.token, &r.plan.required_acks())
        .unwrap();
    assert!(matches!(
        w.engine.confirm(id, r.token, &[]).unwrap_err(),
        EngineError::BadToken
    ));
    w.engine
        .apply(id, &CancelToken::default(), &mut |_| {})
        .unwrap();
    // every plan has its own token
    let a = w.review(Request::RemoveBinding {
        target: codex_target(),
        name: "docs".into(),
    });
    assert_ne!(a.token, r.token);
}

#[test]
fn a_missing_acknowledgement_refuses_the_confirmation_and_keeps_the_token() {
    let w = World::new();
    w.put(CODEX_PATH, CODEX_SAMPLE.as_bytes());
    let r = w.review(Request::RemoveBinding {
        target: codex_target(),
        name: "docs".into(),
    });
    assert!(r.plan.required_acks().contains(&WarningKind::CommentKept));
    assert!(matches!(
        w.engine.confirm(r.plan.id, r.token, &[]).unwrap_err(),
        EngineError::AckMissing
    ));
    w.engine
        .confirm(r.plan.id, r.token, &r.plan.required_acks())
        .unwrap();
}

#[test]
fn cancelling_a_plan_forgets_it_and_writes_nothing() {
    let w = World::new();
    w.put(CODEX_PATH, CODEX_SAMPLE.as_bytes());
    let r = w.review(disable_docs());
    w.engine.cancel_plan(r.plan.id).unwrap();
    assert!(matches!(
        w.engine.confirm(r.plan.id, r.token, &[]).unwrap_err(),
        EngineError::UnknownPlan
    ));
    // after confirmation the operation ends as failed with the cancelled code
    let r = w.review(disable_docs());
    let op = w.engine.confirm(r.plan.id, r.token, &[]).unwrap();
    w.engine.cancel_plan(r.plan.id).unwrap();
    let rec = w.rig.journal.load(op).unwrap();
    assert_eq!(
        (rec.state, rec.code.as_deref()),
        (OpState::Failed, Some("AMS-ENG-013"))
    );
    assert_eq!(w.get(CODEX_PATH), CODEX_SAMPLE.as_bytes());
}

#[test]
fn a_cancel_before_the_first_write_stops_the_apply_with_the_file_intact() {
    let w = World::new();
    w.put(CODEX_PATH, CODEX_SAMPLE.as_bytes());
    let r = w.review(disable_docs());
    w.engine.confirm(r.plan.id, r.token, &[]).unwrap();
    let cancel = CancelToken::default();
    cancel.cancel();
    let err = w.engine.apply(r.plan.id, &cancel, &mut |_| {}).unwrap_err();
    assert!(matches!(err.error, EngineError::Cancelled));
    assert_eq!(w.get(CODEX_PATH), CODEX_SAMPLE.as_bytes());
    assert_eq!(w.rig.spy.count("write"), 0);
    assert_eq!(
        w.rig.snapshots.ids().len(),
        0,
        "cancelled before the snapshot"
    );
}

// -------------------------------------------------------------------------------- idempotence

#[test]
fn reapplying_an_applied_plan_changes_nothing_and_touches_no_port() {
    let w = World::new();
    w.put(CODEX_PATH, CODEX_SAMPLE.as_bytes());
    let r = w.review(disable_docs());
    let first = w.apply_review(&r, &mut Vec::new()).unwrap();
    assert_eq!(first.result, AuditResult::Succeeded);
    let after = w.get(CODEX_PATH);
    let calls = w.rig.spy.calls().len();
    let snapshots = w.rig.snapshots.ids().len();
    let again = w
        .engine
        .apply(r.plan.id, &CancelToken::default(), &mut |_| {})
        .unwrap();
    assert_eq!(again.result, AuditResult::NoChange);
    assert_eq!(w.get(CODEX_PATH), after);
    assert_eq!(w.rig.spy.calls().len(), calls, "no port call");
    assert_eq!(w.rig.snapshots.ids().len(), snapshots);
}

#[test]
fn the_same_request_after_it_was_applied_has_nothing_to_do() {
    let w = World::new();
    w.put(CODEX_PATH, CODEX_SAMPLE.as_bytes());
    w.run(&w.engine, disable_docs()).unwrap();
    let after = w.get(CODEX_PATH);
    assert!(matches!(
        w.engine.create_plan(disable_docs()).unwrap_err(),
        EngineError::NothingToDo
    ));
    assert_eq!(w.get(CODEX_PATH), after);
    // the same holds for an add that already happened
    let add = Request::AddBinding {
        target: codex_target(),
        artifact: McpArtifactSpec {
            name: "fetch".into(),
            transport: Transport::Remote {
                url: "https://f.example/".into(),
            },
            enabled: None,
        },
        on_conflict: None,
        carried: CarryNote::default(),
    };
    w.run(&w.engine, add.clone()).unwrap();
    let after = w.get(CODEX_PATH);
    assert!(matches!(
        w.engine.create_plan(add).unwrap_err(),
        EngineError::NothingToDo
    ));
    assert_eq!(w.get(CODEX_PATH), after);
}

#[test]
fn a_plan_whose_files_already_hold_the_result_applies_as_no_change() {
    let w = World::new();
    w.put(CODEX_PATH, CODEX_SAMPLE.as_bytes());
    let r = w.review(disable_docs());
    // someone made exactly the planned change by hand
    w.put(CODEX_PATH, disabled_sample().as_bytes());
    let rep = w.apply_review(&r, &mut Vec::new()).unwrap();
    assert_eq!(rep.result, AuditResult::NoChange);
    assert_eq!(w.rig.spy.count("write"), 0);
    assert_eq!(w.get(CODEX_PATH), disabled_sample().as_bytes());
}

// ------------------------------------------------------------------------- rollback and restore

#[test]
fn a_restore_puts_back_the_exact_bytes_and_keeps_the_record_it_restores_from() {
    let w = World::new();
    w.put(CODEX_PATH, CODEX_SAMPLE.as_bytes());
    let rep = w.run(&w.engine, disable_docs()).unwrap();
    let original_op = rep.operation;
    assert_eq!(w.get(CODEX_PATH), disabled_sample().as_bytes());

    let r = w.review(Request::RestoreSnapshot {
        operation: original_op,
    });
    // the preview: the diff from the current file back to the snapshot
    let t = &r.plan.targets[0];
    assert_eq!(t.before, FileFp::of(disabled_sample().as_bytes()));
    assert_eq!(t.after, FileFp::of(CODEX_SAMPLE.as_bytes()));
    assert!(t.diff.changed());
    assert!(
        r.plan
            .warnings
            .iter()
            .all(|w| w.kind != WarningKind::ChangedSincePlan)
    );
    let rep2 = w.apply_review(&r, &mut Vec::new()).unwrap();

    assert_eq!(
        w.get(CODEX_PATH),
        CODEX_SAMPLE.as_bytes(),
        "the exact pre-operation bytes"
    );
    let old = w.rig.journal.load(original_op).unwrap();
    assert_eq!(
        old.state,
        OpState::Succeeded,
        "the record restored from stays"
    );
    let new = w.rig.journal.load(rep2.operation).unwrap();
    assert_eq!(new.restores, Some(original_op));
    assert_eq!(new.state, OpState::Succeeded);
    let audit = w.rig.journal.audits().into_iter().last().unwrap();
    assert_eq!(audit.restores, Some(original_op));
    assert_eq!(audit.result, AuditResult::Succeeded);
}

#[test]
fn a_restore_overwriting_a_newer_edit_needs_an_acknowledgement() {
    let w = World::new();
    w.put(CODEX_PATH, CODEX_SAMPLE.as_bytes());
    let op = w.run(&w.engine, disable_docs()).unwrap().operation;
    let newer = format!("{}# user edit\n", disabled_sample());
    w.put(CODEX_PATH, newer.as_bytes());
    let r = w.review(Request::RestoreSnapshot { operation: op });
    assert!(
        r.plan
            .warnings
            .iter()
            .any(|w| w.kind == WarningKind::ChangedSincePlan && w.needs_ack)
    );
    assert!(matches!(
        w.engine.confirm(r.plan.id, r.token, &[]).unwrap_err(),
        EngineError::AckMissing
    ));
}

#[test]
fn a_restore_is_itself_fingerprint_checked() {
    let w = World::new();
    w.put(CODEX_PATH, CODEX_SAMPLE.as_bytes());
    let op = w.run(&w.engine, disable_docs()).unwrap().operation;
    let r = w.review(Request::RestoreSnapshot { operation: op });
    let edited = format!("{}# after the preview\n", disabled_sample());
    w.put(CODEX_PATH, edited.as_bytes());
    let err = w.apply_review(&r, &mut Vec::new()).unwrap_err();
    assert!(matches!(err.error, EngineError::ExternalChange));
    assert_eq!(w.get(CODEX_PATH), edited.as_bytes());
}

#[test]
fn a_restore_is_refused_for_an_operation_without_a_verified_snapshot() {
    let w = World::new();
    w.put(CODEX_PATH, CODEX_SAMPLE.as_bytes());
    let op = w.run(&w.engine, disable_docs()).unwrap().operation;
    let id = w.rig.snapshots.ids()[0];
    w.rig.snapshots.corrupt(id);
    let e = w
        .engine
        .create_plan(Request::RestoreSnapshot { operation: op })
        .unwrap_err();
    assert!(matches!(e, EngineError::RestoreUnavailable));
    let none = w.engine.create_plan(Request::RestoreSnapshot {
        operation: ams_core::ops::OperationId(9999),
    });
    assert!(matches!(none.unwrap_err(), EngineError::RestoreUnavailable));
}

#[test]
fn a_restore_re_parses_and_the_adapter_reads_the_result_as_the_original() {
    let w = World::new();
    w.put(KILO_PATH, KILO_SAMPLE.as_bytes());
    let op = w
        .run(
            &w.engine,
            Request::RemoveBinding {
                target: kilo_target(),
                name: "docs".into(),
            },
        )
        .unwrap()
        .operation;
    assert_ne!(w.get(KILO_PATH), KILO_SAMPLE.as_bytes());
    let r = w.review(Request::RestoreSnapshot { operation: op });
    w.apply_review(&r, &mut Vec::new()).unwrap();
    assert_eq!(w.get(KILO_PATH), KILO_SAMPLE.as_bytes());
}

// ------------------------------------------------------------------------- the capability gate

#[test]
fn the_shipped_read_only_rows_allow_no_write_at_all() {
    // the sibling surface of a shared source has no write table (only codex-cli has one)
    let registry = std::sync::Arc::new(
        ams_registry::Registry::new(&[ams_adapter_codex::register, ams_adapter_kilo::register])
            .unwrap(),
    );
    let w = World::with_registry(registry);
    w.put(CODEX_PATH, CODEX_SAMPLE.as_bytes());
    let sibling = || TargetRef {
        adapter: AdapterId("codex".into()),
        surface: SurfaceId("codex-desktop".into()),
        source: SourceId("codex.config".into()),
    };
    for req in [
        Request::DisableBinding {
            target: sibling(),
            name: "docs".into(),
        },
        Request::RawEdit {
            target: sibling(),
            bytes: b"x = 1\n".to_vec(),
        },
    ] {
        let e = w.engine.create_plan(req).unwrap_err();
        assert!(
            matches!(e, EngineError::NotWritable { rule: "no-write" }),
            "{e:?}"
        );
    }
    assert_eq!(w.rig.spy.count("write"), 0);
}
#[test]
fn an_operation_the_row_does_not_declare_is_refused() {
    fn only_add() -> ams_adapter_api::AdapterEntry {
        let mut e = ams_adapter_codex::register();
        make_writable(&mut e.descriptor);
        for r in e.descriptor.rows.iter_mut() {
            if let Some(w) = &mut r.write {
                w.operations = vec![
                    ams_adapter_api::capability::Operation::AddBinding,
                    ams_adapter_api::capability::Operation::RestoreSnapshot,
                ];
            }
        }
        e
    }
    let registry = std::sync::Arc::new(ams_registry::Registry::new(&[only_add]).unwrap());
    let w = World::with_registry(registry);
    w.put(CODEX_PATH, CODEX_SAMPLE.as_bytes());
    let e = w.engine.create_plan(disable_docs()).unwrap_err();
    assert!(
        matches!(e, EngineError::NotWritable { rule: "operation" }),
        "{e:?}"
    );
}

#[test]
fn a_linked_source_and_a_managed_source_are_never_written() {
    let w = World::new();
    w.put(CODEX_PATH, CODEX_SAMPLE.as_bytes());
    for (linked, scope) in [
        (true, ams_adapter_api::model::ScopeKind::User),
        (false, ams_adapter_api::model::ScopeKind::Managed),
    ] {
        let w2 = World::new();
        w2.put(CODEX_PATH, CODEX_SAMPLE.as_bytes());
        w2.rig.discover.redeclare(
            "codex",
            ams_core::txfakes::FakeSource {
                source: ams_adapter_api::model::SourceId("codex.config".into()),
                path: TargetPath(CODEX_PATH.into()),
                display: "$CODEX_HOME/config.toml".into(),
                scope,
                surfaces: vec![],
                linked,
            },
        );
        let e = w2.engine.create_plan(disable_docs()).unwrap_err();
        assert!(
            matches!(
                e,
                EngineError::LinkedSource | EngineError::NotWritable { rule: "scope" }
            ),
            "{e:?}"
        );
    }
    let _ = w;
}

#[test]
fn a_read_only_file_attribute_is_reported_and_never_cleared() {
    let w = World::new();
    w.put(CODEX_PATH, CODEX_SAMPLE.as_bytes());
    w.rig.disk.set_read_only(CODEX_PATH);
    let err = w.run(&w.engine, disable_docs()).unwrap_err();
    assert!(matches!(err.error, EngineError::WriteFailed));
    assert_eq!(w.get(CODEX_PATH), CODEX_SAMPLE.as_bytes());
    assert_eq!(err.recovery, Recovery::NotNeeded);
}

#[test]
fn nothing_is_written_when_the_source_is_malformed() {
    let w = World::new();
    w.put(CODEX_PATH, b"[mcp_servers.a\nurl = 1\n");
    let e = w.engine.create_plan(disable_docs()).unwrap_err();
    assert!(
        matches!(
            e,
            EngineError::SourceBlocked {
                reason: "malformed"
            }
        ),
        "{e:?}"
    );
}
