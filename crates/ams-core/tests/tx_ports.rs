//! Contract of the engine ports, run against the fakes. The platform and store implementations run
//! the same bodies in step B (AMS-D48): each test uses only the port traits.

use ams_core::ops::Operation;
use ams_core::ops::{FileFp, OpState, OperationId, PlanId, PlanKind, SnapshotId, TargetPath};
use ams_core::txfakes::{Inject, Rig};
use ams_core::txports::{
    AuditRecord, AuditResult, JournalError, JournalPort, OperationRecord, PathProgress,
    SnapshotError, SnapshotPort, SnapshotRequest, WriteError, WritePort, WriteRequest, WriteStage,
};

fn target(p: &str) -> TargetPath {
    TargetPath(p.to_owned())
}

fn record(id: u64) -> OperationRecord {
    OperationRecord {
        id: OperationId(id),
        plan: PlanId(id),
        kind: PlanKind::Domain(Operation::AddBinding),
        state: OpState::Planned,
        attempts: 0,
        paths: Vec::new(),
        snapshot: None,
        code: None,
        restores: None,
        created: i64::try_from(id).unwrap_or(0),
        updated: 0,
    }
}

// ---- write port

#[test]
fn a_write_reports_its_stages_in_order_and_replaces_the_bytes() {
    let r = Rig::new();
    r.disk.put("a", b"old");
    let t = target("a");
    let expected = FileFp::of(b"old");
    let mut stages = Vec::new();
    let fp = r
        .write
        .write(
            &WriteRequest {
                target: &t,
                expected: &expected,
                bytes: b"new",
            },
            &mut |s| stages.push(s),
        )
        .unwrap();
    assert_eq!(
        stages,
        vec![
            WriteStage::Locked,
            WriteStage::Rechecked,
            WriteStage::TempWritten,
            WriteStage::Flushed,
            WriteStage::Replaced
        ]
    );
    assert_eq!(fp, FileFp::of(b"new"));
    assert_eq!(r.disk.get("a").unwrap(), b"new");
}

#[test]
fn a_changed_fingerprint_at_replace_time_writes_nothing() {
    let r = Rig::new();
    r.disk.put("a", b"old");
    let t = target("a");
    let expected = FileFp::of(b"older");
    let e = r
        .write
        .write(
            &WriteRequest {
                target: &t,
                expected: &expected,
                bytes: b"new",
            },
            &mut |_| {},
        )
        .unwrap_err();
    assert_eq!(e, WriteError::Changed);
    assert_eq!(r.disk.get("a").unwrap(), b"old");
}

#[test]
fn an_edit_between_the_recheck_call_and_the_replace_is_caught_under_the_lock() {
    let r = Rig::new();
    r.disk.put("a", b"old");
    let disk = r.disk.clone();
    r.spy.on("write.recheck", 1, move || {
        disk.put("a", b"edited elsewhere")
    });
    let t = target("a");
    let expected = FileFp::of(b"old");
    let e = r
        .write
        .write(
            &WriteRequest {
                target: &t,
                expected: &expected,
                bytes: b"new",
            },
            &mut |_| {},
        )
        .unwrap_err();
    assert_eq!(e, WriteError::Changed);
    assert_eq!(r.disk.get("a").unwrap(), b"edited elsewhere");
}

#[test]
fn a_read_only_file_is_reported_and_never_cleared() {
    let r = Rig::new();
    r.disk.put("a", b"old");
    r.disk.set_read_only("a");
    let t = target("a");
    let expected = FileFp::of(b"old");
    let e = r
        .write
        .write(
            &WriteRequest {
                target: &t,
                expected: &expected,
                bytes: b"new",
            },
            &mut |_| {},
        )
        .unwrap_err();
    assert_eq!(e, WriteError::ReadOnly);
    assert_eq!(r.disk.get("a").unwrap(), b"old");
}

#[test]
fn a_failure_before_the_replace_leaves_the_file_and_no_temporary_file() {
    for point in ["write.lock", "write.temp", "write.flush", "write.replace"] {
        let r = Rig::new();
        r.disk.put("a", b"old");
        r.spy.fail(point, 1);
        let t = target("a");
        let expected = FileFp::of(b"old");
        let e = r.write.write(
            &WriteRequest {
                target: &t,
                expected: &expected,
                bytes: b"new",
            },
            &mut |_| {},
        );
        assert!(e.is_err(), "{point}");
        assert_eq!(r.disk.get("a").unwrap(), b"old", "{point}");
        assert_eq!(r.disk.leftover_temp_files(), 0, "{point}");
    }
}

#[test]
fn creating_a_missing_client_file_is_refused() {
    let r = Rig::new();
    let t = target("missing");
    let e = r
        .write
        .write(
            &WriteRequest {
                target: &t,
                expected: &FileFp::Absent,
                bytes: b"x",
            },
            &mut |_| {},
        )
        .unwrap_err();
    assert_eq!(e, WriteError::Changed);
    assert!(r.disk.get("missing").is_none());
}

// ---- snapshot port

#[test]
fn a_snapshot_copies_verifies_and_restores_the_exact_bytes() {
    let r = Rig::new();
    r.disk.put("a", b"alpha");
    r.disk.put("b", b"beta");
    let info = r
        .snapshots
        .create(&SnapshotRequest {
            operation: OperationId(1),
            targets: vec![target("a"), target("b")],
        })
        .unwrap();
    assert_eq!(info.bytes, 9);
    r.disk.put("a", b"changed");
    r.snapshots.verify(info.id).unwrap();
    assert_eq!(
        r.snapshots.open_entry(info.id, &target("a")).unwrap(),
        b"alpha"
    );
    assert_eq!(
        r.snapshots.open_entry(info.id, &target("zzz")).unwrap_err(),
        SnapshotError::WrongTarget
    );
}

#[test]
fn a_corrupt_snapshot_fails_verification_and_refuses_to_open() {
    let r = Rig::new();
    r.disk.put("a", b"alpha");
    let info = r
        .snapshots
        .create(&SnapshotRequest {
            operation: OperationId(1),
            targets: vec![target("a")],
        })
        .unwrap();
    r.snapshots.corrupt(info.id);
    assert_eq!(
        r.snapshots.verify(info.id).unwrap_err(),
        SnapshotError::Corrupt
    );
    assert_eq!(
        r.snapshots.open_entry(info.id, &target("a")).unwrap_err(),
        SnapshotError::Corrupt
    );
}

#[test]
fn a_snapshot_of_a_missing_file_is_refused() {
    let r = Rig::new();
    let e = r
        .snapshots
        .create(&SnapshotRequest {
            operation: OperationId(1),
            targets: vec![target("nope")],
        })
        .unwrap_err();
    assert_eq!(e, SnapshotError::NotFound);
}

#[test]
fn prune_removes_exactly_the_planned_snapshots_and_reports_the_bytes() {
    let r = Rig::new();
    r.disk.put("a", b"alpha");
    let mut ids = Vec::new();
    for i in 1..=3 {
        let s = r
            .snapshots
            .create(&SnapshotRequest {
                operation: OperationId(i),
                targets: vec![target("a")],
            })
            .unwrap();
        ids.push(s.id);
    }
    let plan = ams_core::txports::PrunePlan {
        by_cap: vec![ids[0], ids[1]],
        ..Default::default()
    };
    assert_eq!(r.snapshots.prune(&plan).unwrap(), 10);
    assert_eq!(r.snapshots.ids(), vec![ids[2]]);
    let _ = SnapshotId(0);
}

// ---- journal port

#[test]
fn the_journal_enforces_the_state_machine_and_counts_recovery_attempts() {
    let r = Rig::new();
    r.journal.begin(record(1)).unwrap();
    r.journal
        .transition(OperationId(1), OpState::Confirmed, None)
        .unwrap();
    assert_eq!(
        r.journal
            .transition(OperationId(1), OpState::Applying, None)
            .unwrap_err(),
        JournalError::IllegalTransition {
            from: OpState::Confirmed,
            to: OpState::Applying
        }
    );
    for s in [
        OpState::Snapshotting,
        OpState::Applying,
        OpState::Recovering,
    ] {
        r.journal.transition(OperationId(1), s, None).unwrap();
    }
    r.journal
        .transition(
            OperationId(1),
            OpState::RecoveryRequired,
            Some("AMS-ENG-016"),
        )
        .unwrap();
    r.journal
        .transition(OperationId(1), OpState::Recovering, None)
        .unwrap();
    r.journal
        .transition(OperationId(1), OpState::Recovered, None)
        .unwrap();
    let rec = r.journal.load(OperationId(1)).unwrap();
    assert_eq!(rec.attempts, 2);
    assert!(
        r.journal
            .transition(OperationId(1), OpState::Failed, None)
            .is_err(),
        "terminal states cannot transition"
    );
}

#[test]
fn start_up_marks_only_the_states_with_side_effects_as_recovery_required() {
    let r = Rig::new();
    for (id, path) in [
        (1, vec![]),
        (2, vec![OpState::Confirmed]),
        (3, vec![OpState::Confirmed, OpState::Snapshotting]),
        (
            4,
            vec![OpState::Confirmed, OpState::Snapshotting, OpState::Applying],
        ),
        (
            5,
            vec![
                OpState::Confirmed,
                OpState::Snapshotting,
                OpState::Applying,
                OpState::Verifying,
            ],
        ),
    ] {
        r.journal.begin(record(id)).unwrap();
        for s in path {
            r.journal.transition(OperationId(id), s, None).unwrap();
        }
    }
    let flagged = r.journal.classify_interrupted().unwrap();
    assert_eq!(
        flagged,
        vec![OperationId(3), OperationId(4), OperationId(5)]
    );
    assert_eq!(
        r.journal.load(OperationId(1)).unwrap().state,
        OpState::Planned
    );
    assert_eq!(
        r.journal.load(OperationId(2)).unwrap().state,
        OpState::Confirmed
    );
    let rec = r.journal.load(OperationId(4)).unwrap();
    assert_eq!(rec.state, OpState::RecoveryRequired);
    assert_eq!(rec.code.as_deref(), Some("AMS-ENG-016"));
}

#[test]
fn per_path_progress_and_audit_records_round_trip_without_content() {
    let r = Rig::new();
    let mut rec = record(7);
    rec.paths.push(ams_core::txports::PathRecord {
        target: target("a"),
        adapter: ams_adapter_api::model::AdapterId("x".into()),
        source: ams_adapter_api::model::SourceId("x.config".into()),
        display: "$HOME/a".into(),
        before: FileFp::of(b"1"),
        after: FileFp::of(b"2"),
        progress: PathProgress::Pending,
    });
    r.journal.begin(rec).unwrap();
    r.journal
        .set_progress(OperationId(7), 0, PathProgress::Written)
        .unwrap();
    assert_eq!(
        r.journal.load(OperationId(7)).unwrap().paths[0].progress,
        PathProgress::Written
    );
    r.journal
        .audit(AuditRecord {
            operation: OperationId(7),
            plan: PlanId(7),
            kind: PlanKind::RawEdit,
            adapters: vec!["x@1.0".into()],
            paths: vec![],
            snapshot: None,
            result: AuditResult::Succeeded,
            codes: vec![],
            restores: None,
            at: 1,
        })
        .unwrap();
    assert_eq!(r.journal.audits().len(), 1);
}

#[test]
fn the_spy_records_calls_in_order_and_a_crash_unwinds_with_the_marker() {
    let r = Rig::new();
    r.disk.put("a", b"x");
    let _ = r.write.fingerprint(&target("a"));
    let _ = r.write.read(&target("a"), 10);
    assert_eq!(r.spy.calls(), vec!["fingerprint", "read"]);
    r.spy.crash("fingerprint", 2);
    let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let _ = r.write.fingerprint(&target("a"));
    }));
    let payload = res.unwrap_err();
    assert!(
        payload
            .downcast_ref::<ams_core::txfakes::SimulatedCrash>()
            .is_some()
    );
    let _ = Inject::Crash;
}
