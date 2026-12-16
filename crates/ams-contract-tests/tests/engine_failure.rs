//! Failure injection at the logic level (TST-43, TST-S6): a fault at every step of the pipeline and
//! at every path of a multi-file operation leaves the original bytes intact or restored; a crash at
//! any point becomes `recovery_required` and recovers to the original bytes.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::collections::BTreeMap;
use std::panic::{AssertUnwindSafe, catch_unwind};

use ams_core::error::{ApplyError, Recovery};
use ams_core::ops::OpState;
use ams_core::plan::Request;
use ams_core::txfakes::SimulatedCrash;
use ams_core::txports::{AuditResult, JournalPort, PathProgress};
use common::engine::*;

const POINTS: [&str; 17] = [
    "discover",
    "fingerprint",
    "read",
    "write",
    "write.lock",
    "write.recheck",
    "write.temp",
    "write.flush",
    "write.replace",
    "snapshot.create",
    "snapshot.verify",
    "snapshot.open",
    "journal.begin",
    "journal.transition",
    "journal.snapshot",
    "journal.progress",
    "journal.audit",
];

#[derive(Clone, Copy, Debug)]
enum Scenario {
    /// One Codex file.
    Single,
    /// A Codex file and a Kilo file in one operation.
    Multi,
}

fn world(s: Scenario) -> World {
    let w = World::new();
    w.put(CODEX_PATH, CODEX_SAMPLE.as_bytes());
    w.put(KILO_PATH, KILO_SAMPLE.as_bytes());
    let _ = s;
    w
}

fn request(s: Scenario) -> Request {
    match s {
        Scenario::Single => Request::DisableBinding {
            target: codex_target(),
            name: "docs".into(),
        },
        Scenario::Multi => Request::RemoveEverywhere {
            targets: vec![
                (codex_target(), "docs".into()),
                (kilo_target(), "docs".into()),
            ],
        },
    }
}

fn paths(s: Scenario) -> Vec<&'static str> {
    match s {
        Scenario::Single => vec![CODEX_PATH],
        Scenario::Multi => vec![CODEX_PATH, KILO_PATH],
    }
}

fn snapshot_of_disk(w: &World) -> BTreeMap<&'static str, Vec<u8>> {
    [CODEX_PATH, KILO_PATH]
        .into_iter()
        .map(|p| (p, w.get(p)))
        .collect()
}

/// The error of a whole plan, confirm and apply run, if any.
fn run(w: &World, s: Scenario) -> Result<(), ApplyError> {
    w.run(&w.engine, request(s)).map(|_| ())
}

fn clean(s: Scenario) -> (BTreeMap<&'static str, Vec<u8>>, BTreeMap<String, u32>) {
    let w = world(s);
    run(&w, s).expect("clean run");
    let counts = POINTS
        .iter()
        .map(|p| ((*p).to_owned(), w.rig.spy.count(p)))
        .collect();
    (snapshot_of_disk(&w), counts)
}

fn assert_original(w: &World, s: Scenario, ctx: &str) {
    for p in paths(s) {
        let want = if p == CODEX_PATH {
            CODEX_SAMPLE.as_bytes()
        } else {
            KILO_SAMPLE.as_bytes()
        };
        assert_eq!(w.get(p), want, "{ctx}: {p} is not the original");
    }
    assert_eq!(
        w.rig.disk.leftover_temp_files(),
        0,
        "{ctx}: temporary file left"
    );
}

#[test]
fn a_clean_run_reaches_every_injection_point_that_the_matrix_uses() {
    for s in [Scenario::Single, Scenario::Multi] {
        let (_, counts) = clean(s);
        for p in [
            "fingerprint",
            "write",
            "write.replace",
            "snapshot.create",
            "journal.audit",
        ] {
            assert!(counts[p] >= 1, "{s:?} never reached {p}");
        }
        if let Scenario::Multi = s {
            assert_eq!(counts["write.replace"], 2);
            assert!(counts["fingerprint"] >= 2);
        }
    }
}

#[test]
fn a_fault_at_every_step_and_every_path_leaves_the_original_bytes() {
    let mut runs = 0;
    let mut failed = 0;
    for s in [Scenario::Single, Scenario::Multi] {
        let (final_disk, counts) = clean(s);
        for point in POINTS {
            for n in 1..=counts[point] {
                for after_effect in [false, true] {
                    if after_effect && point != "write.replace" {
                        continue;
                    }
                    let w = world(s);
                    if after_effect {
                        w.rig.spy.fail_after(point, n);
                    } else {
                        w.rig.spy.fail(point, n);
                    }
                    let ctx = format!("{s:?} fault at {point} #{n} (after effect: {after_effect})");
                    match run(&w, s) {
                        Err(e) => {
                            failed += 1;
                            assert_original(&w, s, &ctx);
                            assert_ne!(e.recovery, Recovery::Partial, "{ctx}: {e}");
                            if let Some(op) = e.operation
                                && let Ok(rec) = w.rig.journal.load(op)
                            {
                                assert!(
                                    matches!(rec.state, OpState::Failed | OpState::Recovered),
                                    "{ctx}: operation left in {:?}",
                                    rec.state
                                );
                            }
                            assert!(
                                w.rig
                                    .journal
                                    .open_operations()
                                    .unwrap()
                                    .iter()
                                    .all(|r| r.state == OpState::Planned
                                        || r.state == OpState::Confirmed),
                                "{ctx}: an operation is left half done"
                            );
                        }
                        Ok(()) => {
                            // the fault hit a best-effort call: the result is the clean result
                            assert_eq!(snapshot_of_disk(&w), final_disk, "{ctx}");
                        }
                    }
                    runs += 1;
                }
            }
        }
    }
    assert!(runs > 60, "the matrix is too small: {runs}");
    assert!(
        failed + 6 >= runs,
        "most faults must fail the run: {failed} of {runs}"
    );
}

#[test]
fn a_failed_second_file_restores_the_first_one_and_reports_per_path() {
    let w = world(Scenario::Multi);
    w.rig.spy.fail("write.replace", 2);
    let e = run(&w, Scenario::Multi).unwrap_err();
    assert_eq!(e.recovery, Recovery::Recovered);
    assert_original(&w, Scenario::Multi, "second replace fails");
    let rec = w.rig.journal.load(e.operation.unwrap()).unwrap();
    assert_eq!(rec.state, OpState::Recovered);
    assert_eq!(rec.attempts, 1);
    let progress: Vec<PathProgress> = rec.paths.iter().map(|p| p.progress).collect();
    assert_eq!(
        progress,
        vec![PathProgress::RolledBack, PathProgress::Snapshotted]
    );
    let audit = w.rig.journal.audits().into_iter().last().unwrap();
    assert_eq!(audit.result, AuditResult::Recovered);
    assert!(
        audit.codes.contains(&"AMS-ENG-011".to_owned()),
        "{:?}",
        audit.codes
    );
}

#[test]
fn a_write_that_took_effect_but_reported_failure_is_still_restored() {
    let w = world(Scenario::Single);
    w.rig.spy.fail_after("write.replace", 1);
    let e = run(&w, Scenario::Single).unwrap_err();
    assert_eq!(e.recovery, Recovery::Recovered);
    assert_original(&w, Scenario::Single, "in-doubt write");
}

#[test]
fn a_failed_check_after_the_write_restores_the_snapshot() {
    let w = world(Scenario::Single);
    // the second discovery of the adapter is the re-read after the write
    w.rig.spy.fail("discover", 2);
    let e = run(&w, Scenario::Single).unwrap_err();
    assert!(
        matches!(e.error, ams_core::error::EngineError::VerifyFailed),
        "{e}"
    );
    assert_eq!(e.recovery, Recovery::Recovered);
    assert_original(&w, Scenario::Single, "reparse fails");
}

// ----------------------------------------------------------------------------- rollback failure

#[test]
fn a_rollback_that_cannot_run_is_reported_as_partial_recovery_with_the_path() {
    let w = world(Scenario::Multi);
    w.rig.spy.fail("write.replace", 2); // the second file fails, so the first must be rolled back
    w.rig.spy.fail("snapshot.open", 3); // the first open of the rollback
    let e = run(&w, Scenario::Multi).unwrap_err();
    assert_eq!(e.recovery, Recovery::Partial);
    let rec = w.rig.journal.load(e.operation.unwrap()).unwrap();
    assert_eq!(rec.state, OpState::PartialRecovery);
    assert_eq!(rec.paths[0].progress, PathProgress::RollbackFailed);
    assert_eq!(
        w.rig.journal.audits().last().unwrap().result,
        AuditResult::PartialRecovery
    );
    // the snapshot is still there for a manual restore
    assert!(rec.snapshot.is_some());
}

#[test]
fn a_rollback_never_overwrites_a_file_someone_else_changed_after_ours() {
    let w = world(Scenario::Multi);
    w.rig.spy.fail("write.replace", 2);
    let disk = w.rig.disk.clone();
    // after our first write, the user edits that file; the rollback must not clobber it
    w.rig.spy.on("write.lock", 2, move || {
        disk.put(CODEX_PATH, b"# the user rewrote this file\n");
    });
    let e = run(&w, Scenario::Multi).unwrap_err();
    assert_eq!(e.recovery, Recovery::Partial);
    assert_eq!(w.get(CODEX_PATH), b"# the user rewrote this file\n");
}

// ------------------------------------------------------------------------------------ crashes

fn crash_at(s: Scenario, point: &str, n: u32) -> World {
    let w = world(s);
    w.rig.spy.crash(point, n);
    let r = catch_unwind(AssertUnwindSafe(|| {
        let _ = run(&w, s);
    }));
    if let Err(p) = r {
        assert!(
            p.downcast_ref::<SimulatedCrash>().is_some(),
            "an unexpected panic at {point} #{n}"
        );
    }
    w.rig.spy.clear_faults();
    w
}

#[test]
fn a_crash_at_any_point_is_classified_and_recovers_to_the_original_bytes() {
    let mut crashed = 0;
    let mut recovered = 0;
    for s in [Scenario::Single, Scenario::Multi] {
        let (_, counts) = clean(s);
        for point in POINTS {
            for n in 1..=counts[point] {
                let ctx = format!("{s:?} crash at {point} #{n}");
                let w = crash_at(s, point, n);
                crashed += 1;
                // restart: a new engine over the same disk, journal and snapshots
                let engine = w.restart();
                let flagged = engine.startup().unwrap();
                for op in &flagged {
                    let rec = w.rig.journal.load(*op).unwrap();
                    assert_eq!(rec.state, OpState::RecoveryRequired, "{ctx}");
                    assert_eq!(rec.code.as_deref(), Some("AMS-ENG-016"), "{ctx}");
                    let rep = engine.recover(*op).unwrap();
                    assert_eq!(rep.result, AuditResult::Recovered, "{ctx}: {rep:?}");
                    assert_eq!(
                        w.rig.journal.load(*op).unwrap().state,
                        OpState::Recovered,
                        "{ctx}"
                    );
                    recovered += 1;
                }
                assert_original(&w, s, &ctx);
                // nothing is left half done; planned and confirmed operations had no side effect
                for r in w.rig.journal.open_operations().unwrap() {
                    assert!(
                        matches!(r.state, OpState::Planned | OpState::Confirmed),
                        "{ctx}: {:?}",
                        r.state
                    );
                }
            }
        }
    }
    assert!(
        crashed > 50 && recovered > 20,
        "crashed {crashed}, recovered {recovered}"
    );
}

#[test]
fn a_crash_between_the_two_files_of_an_operation_is_recovery_required_with_per_path_progress() {
    let w = crash_at(Scenario::Multi, "write.replace", 2);
    // the first file was written, the second was not
    assert_ne!(w.get(CODEX_PATH), CODEX_SAMPLE.as_bytes());
    assert_eq!(w.get(KILO_PATH), KILO_SAMPLE.as_bytes());
    let engine = w.restart();
    let flagged = engine.startup().unwrap();
    assert_eq!(flagged.len(), 1);
    let rec = w.rig.journal.load(flagged[0]).unwrap();
    assert_eq!(rec.state, OpState::RecoveryRequired);
    assert_eq!(rec.paths[0].progress, PathProgress::Written);
    assert_eq!(rec.paths[1].progress, PathProgress::Snapshotted);
    // recovery restores the first file and leaves the second
    let rep = engine.recover(flagged[0]).unwrap();
    assert_eq!(rep.result, AuditResult::Recovered);
    assert_original(&w, Scenario::Multi, "recovered");
    let rec = w.rig.journal.load(flagged[0]).unwrap();
    assert_eq!(rec.attempts, 1);
}

#[test]
fn recovery_cannot_run_twice_and_a_finished_operation_is_not_recoverable() {
    let w = crash_at(Scenario::Single, "write.replace", 1);
    let engine = w.restart();
    let flagged = engine.startup().unwrap();
    engine.recover(flagged[0]).unwrap();
    assert!(matches!(
        engine.recover(flagged[0]).unwrap_err(),
        ams_core::error::EngineError::NotRecoverable
    ));
    // a start-up after the recovery finds nothing to flag
    assert!(engine.startup().unwrap().is_empty());
}

#[test]
fn a_crash_during_recovery_is_flagged_again_and_the_second_attempt_succeeds() {
    let w = world(Scenario::Single);
    // the forward write succeeds, the audit fails so recovery starts, and the restore crashes
    w.rig.spy.fail("journal.audit", 1);
    w.rig.spy.crash("write.replace", 2);
    let r = catch_unwind(AssertUnwindSafe(|| {
        let _ = run(&w, Scenario::Single);
    }));
    assert!(r.is_err());
    w.rig.spy.clear_faults();
    let engine = w.restart();
    let flagged = engine.startup().unwrap();
    assert_eq!(flagged.len(), 1);
    assert_eq!(w.rig.journal.load(flagged[0]).unwrap().attempts, 1);
    engine.recover(flagged[0]).unwrap();
    let rec = w.rig.journal.load(flagged[0]).unwrap();
    assert_eq!((rec.state, rec.attempts), (OpState::Recovered, 2));
    assert_original(&w, Scenario::Single, "second attempt");
}
