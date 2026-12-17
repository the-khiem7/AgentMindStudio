//! B2: the operation journal, the audit history and the snapshot index queries (AMS-D7, AMS-D30,
//! AMS-D43, AMS-D54; introduction 3.7). Run: cargo test -p ams-store --test b2_journal -- --nocapture
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::print_stdout,
    clippy::panic
)] // test code
use std::io::{BufRead, BufReader};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

use ams_core::ops::{
    FileFp, OpState, Operation, OperationId, PlanId, PlanKind, SnapshotId, TargetPath,
};
use ams_core::snapshot::{Entry, EntryKind};
use ams_core::txports::{
    AdapterId, AuditPath, AuditRecord, AuditResult, ClockIds, JournalError, JournalPort,
    OperationRecord, PathProgress, PathRecord, RetentionPolicy, SourceId,
};
use ams_store::journal::{SqliteJournal, id_bytes};
use ams_store::*;
use rusqlite::{Connection, params};

#[derive(Debug)]
struct Clock(AtomicI64);
impl Clock {
    fn at(n: i64) -> Arc<Clock> {
        Arc::new(Clock(AtomicI64::new(n)))
    }
}
impl ClockIds for Clock {
    fn now(&self) -> i64 {
        self.0.fetch_add(1, Ordering::SeqCst)
    }
    fn next_id(&self) -> u64 {
        0
    }
    fn mint_token(&self) -> u128 {
        0
    }
}

fn open(p: &Path) -> SqliteJournal {
    SqliteJournal::open(p, Clock::at(1_000)).unwrap()
}

fn path(i: usize) -> PathRecord {
    PathRecord {
        target: TargetPath(format!("$HOME/f{i}.toml")),
        adapter: AdapterId("codex".into()),
        source: SourceId("config".into()),
        display: format!("$HOME/f{i}.toml"),
        before: FileFp::of(&[i as u8]),
        after: FileFp::Absent,
        progress: PathProgress::Pending,
    }
}

fn rec(id: u64, paths: usize) -> OperationRecord {
    OperationRecord {
        id: OperationId(id),
        plan: PlanId(id + 5000),
        kind: PlanKind::Domain(Operation::AddBinding),
        state: OpState::Planned,
        attempts: 0,
        paths: (0..paths).map(path).collect(),
        snapshot: None,
        code: None,
        restores: None,
        created: id as i64,
        updated: id as i64,
    }
}

/// The shortest legal route from `Planned` to each state.
fn route(to: OpState) -> Vec<OpState> {
    use OpState::*;
    match to {
        Planned => vec![],
        Confirmed => vec![Confirmed],
        Snapshotting => vec![Confirmed, Snapshotting],
        Applying => vec![Confirmed, Snapshotting, Applying],
        Verifying => vec![Confirmed, Snapshotting, Applying, Verifying],
        Succeeded => vec![Confirmed, Snapshotting, Applying, Verifying, Succeeded],
        Failed => vec![Failed],
        RecoveryRequired => vec![Confirmed, Snapshotting, RecoveryRequired],
        Recovering => vec![Confirmed, Snapshotting, RecoveryRequired, Recovering],
        Recovered => vec![
            Confirmed,
            Snapshotting,
            RecoveryRequired,
            Recovering,
            Recovered,
        ],
        PartialRecovery => vec![
            Confirmed,
            Snapshotting,
            RecoveryRequired,
            Recovering,
            PartialRecovery,
        ],
    }
}

const ALL: [OpState; 11] = [
    OpState::Planned,
    OpState::Confirmed,
    OpState::Snapshotting,
    OpState::Applying,
    OpState::Verifying,
    OpState::Succeeded,
    OpState::Failed,
    OpState::RecoveryRequired,
    OpState::Recovering,
    OpState::Recovered,
    OpState::PartialRecovery,
];

// ------------------------------------------------------------------------------------ transitions

#[test]
fn b2_1_every_allowed_and_every_forbidden_transition() {
    let dir = tempfile::tempdir().unwrap();
    let j = open(&dir.path().join("ams.db"));
    let (mut allowed, mut forbidden) = (0, 0);
    let mut n = 0u64;
    for from in ALL {
        for to in ALL {
            n += 1;
            let op = OperationId(n);
            j.begin(rec(n, 2)).unwrap();
            for s in route(from) {
                j.transition(op, s, None).unwrap();
            }
            assert_eq!(j.load(op).unwrap().state, from);
            let r = j.transition(op, to, Some("AMS-ENG-005"));
            let after = j.load(op).unwrap();
            if from.can_go(to) {
                assert_eq!(r, Ok(()), "{from:?} -> {to:?}");
                assert_eq!(after.state, to);
                assert_eq!(after.code.as_deref(), Some("AMS-ENG-005"));
                allowed += 1;
            } else {
                assert_eq!(
                    r,
                    Err(JournalError::IllegalTransition { from, to }),
                    "{from:?} -> {to:?}"
                );
                assert_eq!(after.state, from, "a refused transition changes nothing");
                assert_eq!(after.code, j.load(op).unwrap().code);
                assert_ne!(after.code.as_deref(), Some("AMS-ENG-005"));
                forbidden += 1;
            }
        }
    }
    assert_eq!((allowed, forbidden), (23, 98));
    println!("RESULT B2.1 11x11 grid through the journal: {allowed} allowed, {forbidden} refused");
}

#[test]
fn b2_2_the_database_trigger_table_equals_can_go() {
    let dir = tempfile::tempdir().unwrap();
    let c = open_and_prepare(&dir.path().join("ams.db"), STEPS, 0).unwrap();
    let mut db: Vec<(String, String)> = c
        .prepare("SELECT from_state, to_state FROM operation_transition")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap()
        .map(|x| x.unwrap())
        .collect();
    let mut code: Vec<(String, String)> = ALL
        .iter()
        .flat_map(|f| ALL.iter().map(move |t| (*f, *t)))
        .filter(|(f, t)| f.can_go(*t))
        .map(|(f, t)| {
            (
                ams_store::journal::state_str(f).to_owned(),
                ams_store::journal::state_str(t).to_owned(),
            )
        })
        .collect();
    db.sort();
    code.sort();
    assert_eq!(db, code);
}

#[test]
fn b2_3_transition_bookkeeping() {
    let dir = tempfile::tempdir().unwrap();
    let j = open(&dir.path().join("ams.db"));
    assert_eq!(
        j.transition(OperationId(99), OpState::Confirmed, None),
        Err(JournalError::Unknown)
    );
    j.begin(rec(1, 1)).unwrap();
    for s in route(OpState::RecoveryRequired) {
        j.transition(OperationId(1), s, Some("AMS-ENG-016"))
            .unwrap();
    }
    // a transition without a code keeps the cause; recovery counts its attempts
    j.transition(OperationId(1), OpState::Recovering, None)
        .unwrap();
    let r = j.load(OperationId(1)).unwrap();
    assert_eq!((r.attempts, r.code.as_deref()), (1, Some("AMS-ENG-016")));
    j.transition(OperationId(1), OpState::RecoveryRequired, None)
        .unwrap();
    j.transition(OperationId(1), OpState::Recovering, None)
        .unwrap();
    assert_eq!(j.load(OperationId(1)).unwrap().attempts, 2);
    assert!(j.load(OperationId(1)).unwrap().updated > r.updated - 1);
    // a duplicate id and a value that is not a code are refused
    assert!(j.begin(rec(1, 1)).is_err());
    assert!(
        j.transition(OperationId(1), OpState::Failed, Some("free text"))
            .is_err()
    );
    assert_eq!(j.load(OperationId(1)).unwrap().state, OpState::Recovering);
    let mut bad = rec(2, 1);
    bad.paths[0].adapter = AdapterId("co dex; drop".into());
    assert!(j.begin(bad).is_err());
    assert_eq!(
        j.load(OperationId(2)),
        Err(JournalError::Unknown),
        "a refused begin leaves no row"
    );
}

// ----------------------------------------------------------------------------- records and paths

#[test]
fn b2_4_records_paths_and_progress_round_trip() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("ams.db");
    let j = open(&p);
    let mut r = rec(7, 3);
    r.kind = PlanKind::Domain(Operation::RestoreSnapshot);
    r.restores = Some(OperationId(3));
    j.begin(r.clone()).unwrap();
    assert_eq!(j.load(OperationId(7)).unwrap(), r);
    j.set_snapshot(OperationId(7), SnapshotId(42)).unwrap();
    let after = FileFp::of(b"after");
    j.set_after(OperationId(7), 1, after).unwrap();
    j.set_after(OperationId(7), 2, FileFp::Absent).unwrap();
    for (i, pr) in [
        PathProgress::Snapshotted,
        PathProgress::Written,
        PathProgress::RollbackFailed,
    ]
    .into_iter()
    .enumerate()
    {
        j.set_progress(OperationId(7), i, pr).unwrap();
    }
    assert_eq!(
        j.set_progress(OperationId(7), 3, PathProgress::Written),
        Err(JournalError::Unknown)
    );
    assert_eq!(
        j.set_after(OperationId(8), 0, after),
        Err(JournalError::Unknown)
    );
    assert_eq!(
        j.set_snapshot(OperationId(8), SnapshotId(1)),
        Err(JournalError::Unknown)
    );
    drop(j);
    // everything survives a reopen
    let got = open(&p).load(OperationId(7)).unwrap();
    assert_eq!(got.snapshot, Some(SnapshotId(42)));
    assert_eq!(got.paths[1].after, after);
    assert_eq!(got.paths[0].after, FileFp::Absent);
    assert_eq!(
        got.paths.iter().map(|x| x.progress).collect::<Vec<_>>(),
        [
            PathProgress::Snapshotted,
            PathProgress::Written,
            PathProgress::RollbackFailed
        ]
    );
    // every operation kind round-trips
    let j = open(&p);
    let kinds = Operation::ALL
        .iter()
        .map(|o| PlanKind::Domain(*o))
        .chain([PlanKind::RawEdit]);
    for (i, k) in kinds.enumerate() {
        let mut r = rec(100 + i as u64, 1);
        r.kind = k;
        j.begin(r).unwrap();
        assert_eq!(j.load(OperationId(100 + i as u64)).unwrap().kind, k);
    }
}

#[test]
fn b2_5_audit_history_and_open_operations() {
    let dir = tempfile::tempdir().unwrap();
    let j = open(&dir.path().join("ams.db"));
    for n in 1..=4u64 {
        j.begin(rec(n, 2)).unwrap();
    }
    for s in route(OpState::Succeeded) {
        j.transition(OperationId(1), s, None).unwrap();
    }
    j.transition(OperationId(2), OpState::Failed, Some("AMS-ENG-005"))
        .unwrap();
    j.transition(OperationId(3), OpState::Confirmed, None)
        .unwrap();
    let open_ids: Vec<u64> = j
        .open_operations()
        .unwrap()
        .iter()
        .map(|r| r.id.0)
        .collect();
    assert_eq!(open_ids, [3, 4]);

    let a = |op: u64, result, codes: &[&str], at| AuditRecord {
        operation: OperationId(op),
        plan: PlanId(op + 5000),
        kind: PlanKind::Domain(Operation::AddBinding),
        adapters: vec!["codex@1.0".into(), "kiro@1.0".into()],
        paths: vec![
            AuditPath {
                target: TargetPath("$HOME/f0.toml".into()),
                before: FileFp::of(b"a"),
                after: FileFp::of(b"b"),
            },
            AuditPath {
                target: TargetPath("$HOME/f1.toml".into()),
                before: FileFp::Absent,
                after: FileFp::of(b"c"),
            },
        ],
        snapshot: Some(SnapshotId(9)),
        result,
        codes: codes.iter().map(|c| (*c).to_owned()).collect(),
        restores: None,
        at,
    };
    j.audit(a(1, AuditResult::Succeeded, &[], 10)).unwrap();
    j.audit(a(
        2,
        AuditResult::Failed,
        &["AMS-ENG-005", "AMS-ENG-009"],
        11,
    ))
    .unwrap();
    // a second audit of the same operation replaces the first in the history
    j.audit(a(2, AuditResult::Recovered, &["AMS-ENG-016"], 12))
        .unwrap();
    assert!(
        j.audit(a(9, AuditResult::Failed, &[], 1)).is_err(),
        "unknown operation"
    );
    assert!(
        j.audit(a(1, AuditResult::Failed, &["boom: secret"], 1))
            .is_err()
    );
    let h = j.history().unwrap();
    assert_eq!(
        h.iter().map(|(r, _)| r.id.0).collect::<Vec<_>>(),
        [4, 3, 2, 1]
    );
    assert!(h[0].1.is_none() && h[1].1.is_none());
    assert_eq!(
        h[2].1.as_ref().unwrap(),
        &a(2, AuditResult::Recovered, &["AMS-ENG-016"], 12)
    );
    assert_eq!(
        h[3].1.as_ref().unwrap(),
        &a(1, AuditResult::Succeeded, &[], 10)
    );
    assert_eq!(h[2].0.paths.len(), 2);
    // paging agrees with the full list
    assert_eq!(j.history_page(2, 1).unwrap().len(), 2);
    assert_eq!(j.history_page(2, 1).unwrap()[0].0.id.0, 3);
    assert_eq!(j.history_page(10, 4).unwrap().len(), 0);
}

// ------------------------------------------------------------------------------------- recovery

#[test]
fn b2_6_open_classifies_every_interrupted_state_and_only_those() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("ams.db");
    {
        let j = open(&p);
        for (i, s) in ALL.iter().enumerate() {
            let id = i as u64 + 1;
            j.begin(rec(id, 2)).unwrap();
            for t in route(*s) {
                j.transition(OperationId(id), t, None).unwrap();
            }
        }
        assert!(j.interrupted_at_open().is_empty());
    }
    // `Recovering` is only reachable through `RecoveryRequired` in the route above; the other
    // interrupted states are Snapshotting, Applying and Verifying
    let j = open(&p);
    let mut found: Vec<u64> = j.interrupted_at_open().iter().map(|o| o.0).collect();
    found.sort_unstable();
    // ids: 3 snapshotting, 4 applying, 5 verifying, 9 recovering
    assert_eq!(found, [3, 4, 5, 9]);
    for (i, s) in ALL.iter().enumerate() {
        let r = j.load(OperationId(i as u64 + 1)).unwrap();
        if s.is_interrupted_when_found() {
            assert_eq!(r.state, OpState::RecoveryRequired);
            assert_eq!(r.code.as_deref(), Some("AMS-ENG-016"));
        } else {
            assert_eq!(r.state, *s);
            assert_eq!(r.code, None);
        }
    }
    drop(j);
    assert!(
        open(&p).interrupted_at_open().is_empty(),
        "a second open finds nothing new"
    );
}

struct KillOnDrop(Child);
impl Drop for KillOnDrop {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Starts `journal_writer`, waits for its first output line (60 s timeout) and returns the guard
/// and the line. The child is killed when the guard drops, also when an assertion fails.
fn start_writer(p: &Path, mode: &str) -> (KillOnDrop, String) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_journal_writer"))
        .arg(p)
        .arg(mode)
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let out = child.stdout.take().unwrap();
    let guard = KillOnDrop(child);
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut l = String::new();
        let _ = BufReader::new(out).read_line(&mut l);
        let _ = tx.send(l);
    });
    let line = rx
        .recv_timeout(Duration::from_secs(60))
        .expect("the writer did not report within 60 s");
    (guard, line)
}

#[test]
fn b2_7_recovery_required_after_a_kill_in_the_middle_of_a_multi_path_operation() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("ams.db");
    drop(open(&p));
    let (guard, line) = start_writer(&p, "hold");
    assert!(line.starts_with("MID "), "{line}");
    let id = OperationId(line.trim().strip_prefix("MID ").unwrap().parse().unwrap());
    drop(guard); // TerminateProcess while the operation is in `applying`
    let t0 = Instant::now();
    let j = open(&p);
    let reopen = t0.elapsed();
    assert_eq!(j.interrupted_at_open(), [id]);
    let r = j.load(id).unwrap();
    assert_eq!(
        (r.state, r.code.as_deref()),
        (OpState::RecoveryRequired, Some("AMS-ENG-016"))
    );
    // the per-path progress that reached the disk before the kill is intact: two written, two pending
    assert_eq!(
        r.paths.iter().map(|x| x.progress).collect::<Vec<_>>(),
        [
            PathProgress::Written,
            PathProgress::Written,
            PathProgress::Pending,
            PathProgress::Pending
        ]
    );
    assert_eq!(j.open_operations().unwrap().len(), 1);
    // recovery may now start and finish
    j.transition(id, OpState::Recovering, None).unwrap();
    j.transition(id, OpState::PartialRecovery, None).unwrap();
    println!(
        "RESULT B2.7 kill in the middle of a four-path operation: recovery_required with AMS-ENG-016, progress kept, reopen {reopen:?}"
    );
}

#[test]
fn b2_8_random_kills_leave_whole_operations_and_only_recoverable_states() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("ams.db");
    drop(open(&p));
    let mut x = 42u64;
    let mut next = move || {
        x = x
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        x >> 33
    };
    let (mut flagged, mut last_count) = (0usize, 0u64);
    for _ in 0..30 {
        let (guard, line) = start_writer(&p, "loop");
        assert_eq!(line.trim(), "READY");
        std::thread::sleep(Duration::from_millis(5 + next() % 120));
        drop(guard);
        let j = open(&p);
        flagged += j.interrupted_at_open().len();
        let count = j.operation_count().unwrap();
        assert!(count >= last_count);
        last_count = count;
        for (r, _) in j.history().unwrap() {
            assert_eq!(
                r.paths.len(),
                3,
                "an operation is never half written: begin is atomic"
            );
            assert!(
                matches!(
                    r.state,
                    OpState::Succeeded
                        | OpState::RecoveryRequired
                        | OpState::Planned
                        | OpState::Confirmed
                ),
                "{:?}",
                r.state
            );
        }
        let c = Connection::open(&p).unwrap();
        let ic: String = c
            .query_row("PRAGMA integrity_check", [], |r| r.get(0))
            .unwrap();
        assert_eq!(ic, "ok");
    }
    println!(
        "RESULT B2.8 30 random kills: {last_count} operations, {flagged} found interrupted and flagged"
    );
}

// ------------------------------------------------------------------------------ upgrade, schema

fn applied(c: &Connection) -> Vec<(u32, i64, Vec<u8>)> {
    c.prepare("SELECT step, applied_at, checksum FROM ams_schema_steps ORDER BY step")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .unwrap()
        .map(|x| x.unwrap())
        .collect()
}

#[test]
fn b2_9_upgrade_from_step_7_with_data_and_idempotence() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("ams.db");
    let id = |n: u64| id_bytes(n).to_vec();
    {
        let c = open_and_prepare(&p, &STEPS[..7], 10).unwrap();
        for (n, st) in [(1u64, "succeeded"), (2, "applying"), (3, "planned")] {
            c.execute(
                "INSERT INTO operation (id, plan_id, state, created_at, updated_at)
                 VALUES (?1, ?1, ?2, ?3, ?3)",
                params![id(n), st, n as i64],
            )
            .unwrap();
        }
        c.execute(
            "INSERT INTO snapshot (id, operation_id, created_at, verified) VALUES (?1,?2,5,1)",
            [id(50), id(1)],
        )
        .unwrap();
        c.execute(
            "INSERT INTO snapshot_entry VALUES (?1,'e0001','$HOME/f0.toml','file',5,'sha256',zeroblob(32),1)",
            [id(50)],
        )
        .unwrap();
        c.execute("INSERT INTO setting VALUES ('ui.theme','enum','dark')", [])
            .unwrap();
    }
    let before = {
        let c = Connection::open(&p).unwrap();
        applied(&c)
    };
    assert_eq!(before.len(), 7);
    let t0 = Instant::now();
    let j = open(&p);
    let upgrade = t0.elapsed();
    // the interrupted step-7 operation is classified, the rest is untouched and readable
    assert_eq!(j.interrupted_at_open(), [OperationId(2)]);
    assert_eq!(j.load(OperationId(1)).unwrap().state, OpState::Succeeded);
    assert_eq!(j.load(OperationId(1)).unwrap().kind, PlanKind::RawEdit);
    assert_eq!(j.load(OperationId(3)).unwrap().state, OpState::Planned);
    let snaps = j.list_snapshots().unwrap();
    assert_eq!(
        (snaps.len(), snaps[0].bytes, snaps[0].known_good),
        (1, 5, false)
    );
    assert_eq!(j.total_snapshot_bytes().unwrap(), 5);
    // steps 1 to 7 keep their rows, steps 8 and 9 are new
    drop(j);
    let c = Connection::open(&p).unwrap();
    let a1 = applied(&c);
    assert_eq!(&a1[..7], &before[..]);
    assert_eq!(a1.len(), 9);
    let theme: String = c
        .query_row("SELECT value FROM setting WHERE key='ui.theme'", [], |r| {
            r.get(0)
        })
        .unwrap();
    assert_eq!(theme, "dark");
    drop(c);
    // reopening changes nothing; the step text is pinned by its checksum
    let j = open(&p);
    assert!(j.interrupted_at_open().is_empty());
    drop(j);
    let c = Connection::open(&p).unwrap();
    assert_eq!(applied(&c), a1);
    assert_eq!(a1[7].2.as_slice(), step_checksum(STEPS[7].sql));
    let fk = c
        .prepare("PRAGMA foreign_key_check")
        .unwrap()
        .query_map([], |_| Ok(()))
        .unwrap()
        .count();
    assert_eq!(fk, 0);
    // the only data statement of the step is idempotent on its own
    let n0: i64 = c
        .query_row("SELECT count(*) FROM operation_transition", [], |r| {
            r.get(0)
        })
        .unwrap();
    c.execute_batch(
        "INSERT OR IGNORE INTO operation_transition VALUES
         ('confirmed','succeeded'),('snapshotting','recovering'),('applying','recovering'),
         ('verifying','recovering'),('recovery_required','failed');",
    )
    .unwrap();
    let n1: i64 = c
        .query_row("SELECT count(*) FROM operation_transition", [], |r| {
            r.get(0)
        })
        .unwrap();
    assert_eq!((n0, n1), (23, 23));
    // an edited step 8 is refused
    let edited: Vec<Step> = STEPS
        .iter()
        .map(|s| Step {
            n: s.n,
            name: s.name,
            sql: if s.n == 8 {
                "-- edited\nSELECT 1;"
            } else {
                s.sql
            },
        })
        .collect();
    assert_eq!(
        open_and_prepare(&p, &edited, 1).err(),
        Some(StoreCode::SchemaChecksumMismatch(8))
    );
    println!(
        "RESULT B2.9 upgrade of a step-7 database with data to step 8 in {upgrade:?}; data kept, reopen idempotent"
    );
}

#[test]
fn b2_10_new_tables_hold_no_secret_and_no_content() {
    let dir = tempfile::tempdir().unwrap();
    let c = open_and_prepare(&dir.path().join("ams.db"), STEPS, 0).unwrap();
    let cols = |t: &str| -> Vec<(String, String)> {
        c.prepare(&format!("SELECT name, type FROM pragma_table_info('{t}')"))
            .unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .map(|x| x.unwrap())
            .collect()
    };
    let deny = [
        "password",
        "token",
        "secret",
        "header",
        "env",
        "content",
        "bytes",
        "value",
        "credential",
        "key_material",
        "body",
        "text",
        "message",
        "payload",
        "raw",
        "data",
        "excerpt",
    ];
    let allowed = [
        ("operation_path", "path_token"),
        ("audit_path", "path_token"),
        ("snapshot_entry", "target_token"),
    ];
    let mut blobs = vec![];
    for t in [
        "operation",
        "operation_path",
        "audit_history",
        "audit_path",
        "snapshot",
        "snapshot_entry",
    ] {
        for (name, ty) in cols(t) {
            if name.split('_').any(|w| deny.contains(&w)) {
                assert!(
                    allowed.contains(&(t, name.as_str())),
                    "deny-list hit {t}.{name}"
                );
            }
            if ty == "BLOB" {
                blobs.push(format!("{t}.{name}"));
            }
        }
    }
    // every blob is an id or a SHA-256 digest, and the CHECK refuses any other length
    for b in &blobs {
        let n = b.split('.').nth(1).unwrap();
        assert!(
            [
                "id",
                "plan_id",
                "operation_id",
                "snapshot_id",
                "restores_id",
                "before_digest",
                "after_digest",
                "digest"
            ]
            .contains(&n),
            "{b}"
        );
    }
    let names = |t: &str| cols(t).into_iter().map(|x| x.0).collect::<Vec<_>>();
    assert_eq!(
        names("operation_path"),
        [
            "operation_id",
            "idx",
            "path_token",
            "adapter_id",
            "source_id",
            "display",
            "before_length",
            "before_digest",
            "after_length",
            "after_digest",
            "progress"
        ]
    );
    assert_eq!(
        names("audit_history"),
        [
            "seq",
            "operation_id",
            "plan_id",
            "kind",
            "adapters",
            "snapshot_id",
            "restores_id",
            "result",
            "codes",
            "recorded_at"
        ]
    );
    let id = |n: u64| id_bytes(n).to_vec();
    c.execute("INSERT INTO operation (id, plan_id, state, created_at, updated_at) VALUES (?1,?1,'planned',1,1)", [id(1)]).unwrap();
    let bad = |sql: &str, p: &[&dyn rusqlite::ToSql]| c.execute(sql, p).is_err();
    let ins = "INSERT INTO operation_path (operation_id, idx, path_token, adapter_id, source_id, display, before_length, before_digest, progress) VALUES (?1,0,'t','a','s','d',?2,?3,'pending')";
    assert!(!bad(ins, &[&id(1), &Some(1i64), &Some(vec![0u8; 32])]));
    c.execute("DELETE FROM operation_path", []).unwrap();
    assert!(
        bad(ins, &[&id(1), &Some(1i64), &Some(vec![0u8; 31])]),
        "short digest"
    );
    assert!(
        bad(ins, &[&id(1), &Some(1i64), &None::<Vec<u8>>]),
        "length without digest"
    );
    assert!(
        bad(ins, &[&id(1), &None::<i64>, &Some(vec![0u8; 32])]),
        "digest without length"
    );
    assert!(
        bad(ins, &[&id(2), &None::<i64>, &None::<Vec<u8>>]),
        "unknown operation (foreign key)"
    );
    assert!(
        bad(
            "INSERT INTO operation_path (operation_id, idx, path_token, adapter_id, source_id, display, progress) VALUES (?1,0,'t','a','s',?2,'pending')",
            &[&id(1), &"x".repeat(401)]
        ),
        "display is bounded"
    );
    assert!(
        bad(
            "INSERT INTO operation_path (operation_id, idx, path_token, adapter_id, source_id, display, progress) VALUES (?1,0,'t','a','s','d','half')",
            &[&id(1)]
        ),
        "progress is a closed set"
    );
}

// ----------------------------------------------------------------------- history at 10,000 scale

#[test]
fn b2_11_history_queries_with_10000_operations() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("ams.db");
    let mut c = open_and_prepare(&p, STEPS, 0).unwrap();
    const N: u64 = 10_000;
    let t0 = Instant::now();
    {
        let tx = c.transaction().unwrap();
        let states = ["succeeded", "failed", "recovered", "succeeded"];
        for n in 1..=N {
            let st = states[(n % 4) as usize];
            tx.execute(
                "INSERT INTO operation (id, plan_id, state, created_at, updated_at, kind)
                 VALUES (?1,?1,?2,?3,?3,'update_binding')",
                params![id_bytes(n).to_vec(), st, n as i64],
            )
            .unwrap();
            for i in 0..2i64 {
                tx.execute(
                    "INSERT INTO operation_path (operation_id, idx, path_token, adapter_id, source_id, display, before_length, before_digest, after_length, after_digest, progress)
                     VALUES (?1,?2,'$HOME/a.toml','codex','config','$HOME/a.toml',1,zeroblob(32),2,zeroblob(32),'verified')",
                    params![id_bytes(n).to_vec(), i],
                )
                .unwrap();
            }
            tx.execute(
                "INSERT INTO audit_history (operation_id, plan_id, kind, adapters, result, codes, recorded_at)
                 VALUES (?1,?1,'update_binding','codex@1.0','succeeded','',?2)",
                params![id_bytes(n).to_vec(), n as i64],
            )
            .unwrap();
            let seq = tx.last_insert_rowid();
            tx.execute(
                "INSERT INTO audit_path (audit_seq, idx, path_token, before_length, before_digest)
                 VALUES (?1,0,'$HOME/a.toml',1,zeroblob(32))",
                [seq],
            )
            .unwrap();
        }
        tx.commit().unwrap();
    }
    let load = t0.elapsed();
    let j = SqliteJournal::new(c, Clock::at(1_000_000)).unwrap();
    assert_eq!(j.operation_count().unwrap(), N);

    let t = Instant::now();
    let first = j.history_page(50, 0).unwrap();
    let page_first = t.elapsed();
    assert_eq!(first.len(), 50);
    assert_eq!(first[0].0.id.0, N);
    assert!(first.iter().all(|(r, a)| r.paths.len() == 2 && a.is_some()));
    let t = Instant::now();
    let deep = j.history_page(50, 9_950).unwrap();
    let page_deep = t.elapsed();
    assert_eq!((deep.len(), deep[49].0.id.0), (50, 1));

    let t = Instant::now();
    let all = j.history().unwrap();
    let full = t.elapsed();
    assert_eq!(all.len(), N as usize);
    assert!(
        all.windows(2).all(|w| w[0].0.id.0 > w[1].0.id.0),
        "newest first"
    );
    assert!(
        all.iter()
            .all(|(r, a)| r.paths.len() == 2 && a.as_ref().unwrap().paths.len() == 1)
    );

    let t = Instant::now();
    let one = j.load(OperationId(4_321)).unwrap();
    let load_one = t.elapsed();
    assert_eq!(one.paths.len(), 2);
    let t = Instant::now();
    assert!(j.open_operations().unwrap().is_empty());
    let open_ops = t.elapsed();

    assert!(
        page_first < Duration::from_millis(250),
        "first page {page_first:?}"
    );
    assert!(
        page_deep < Duration::from_millis(250),
        "deepest page {page_deep:?}"
    );
    assert!(full < Duration::from_secs(5), "full history {full:?}");
    assert!(
        load_one < Duration::from_millis(50),
        "one operation {load_one:?}"
    );
    assert!(
        open_ops < Duration::from_millis(100),
        "open operations {open_ops:?}"
    );
    println!(
        "RESULT B2.11 10,000 operations (20,000 paths, 10,000 audits; seeded in {load:?}): first page of 50 {page_first:?}, deepest page {page_deep:?}, full history {full:?}, one operation {load_one:?}, open operations {open_ops:?}"
    );
}

// ------------------------------------------------------------------------------- snapshot queries

fn entry(key: &str, ordinal: u64, token: &str, len: u64) -> Entry {
    Entry {
        key: key.into(),
        ordinal,
        token: token.into(),
        kind: EntryKind::File,
        len,
        digest: [ordinal as u8; 32],
    }
}

#[test]
fn b2_12_snapshot_queries_and_the_cap_total() {
    let dir = tempfile::tempdir().unwrap();
    let j = open(&dir.path().join("ams.db"));
    let mut expected_total = 0u64;
    let mut per_snapshot = Vec::new();
    // 60 snapshots, each with 1 to 3 entries; the targets rotate over four files
    for n in 1..=60u64 {
        j.begin(rec(n, 1)).unwrap();
        let entries: Vec<Entry> = (0..(1 + n % 3))
            .map(|i| {
                let len = n * 1_000 + i * 7;
                expected_total += len;
                // keys sort the opposite way to the ordinals: the order must come from `ordinal`
                entry(
                    &format!("e{:04}", 9_999 - i),
                    i + 1,
                    &format!("$HOME/f{}.toml", (n + i) % 4),
                    len,
                )
            })
            .collect();
        per_snapshot.push((
            n,
            entries.iter().map(|e| e.len).sum::<u64>(),
            entries.clone(),
        ));
        j.record_snapshot(OperationId(n), SnapshotId(n), &entries)
            .unwrap();
    }
    assert_eq!(j.total_snapshot_bytes().unwrap(), expected_total);
    let all = j.list_snapshots().unwrap();
    assert_eq!(all.len(), 60);
    assert_eq!(all.iter().map(|s| s.bytes).sum::<u64>(), expected_total);
    for (n, bytes, entries) in &per_snapshot {
        let s = all.iter().find(|s| s.id.0 == *n).unwrap();
        assert_eq!(s.bytes, *bytes);
        assert_eq!(s.operation, OperationId(*n));
        // targets come back in ordinal order
        assert_eq!(
            s.targets,
            entries
                .iter()
                .map(|e| TargetPath(e.token.clone()))
                .collect::<Vec<_>>()
        );
    }
    assert!(
        all.windows(2).all(|w| w[0].created >= w[1].created),
        "newest first"
    );

    // per target
    let t0 = TargetPath("$HOME/f0.toml".into());
    let of_t0: Vec<u64> = j
        .snapshots_for_target(&t0)
        .unwrap()
        .iter()
        .map(|s| s.id.0)
        .collect();
    let want: Vec<u64> = per_snapshot
        .iter()
        .filter(|(_, _, e)| e.iter().any(|x| x.token == t0.0))
        .map(|(n, _, _)| *n)
        .rev()
        .collect();
    assert_eq!(of_t0, want);
    assert!(!want.is_empty());
    assert!(
        j.snapshots_for_target(&TargetPath("$HOME/none".into()))
            .unwrap()
            .is_empty()
    );

    // last known good: none until one is marked; the newest marked one wins, not the newest one
    assert_eq!(j.last_known_good(&t0).unwrap(), None);
    let (old, new) = (want[want.len() - 1], want[want.len() / 2]);
    j.mark_known_good(SnapshotId(old)).unwrap();
    assert_eq!(j.last_known_good(&t0).unwrap().unwrap().id.0, old);
    j.mark_known_good(SnapshotId(new)).unwrap();
    let g = j.last_known_good(&t0).unwrap().unwrap();
    assert_eq!((g.id.0, g.known_good), (new, true));
    assert_eq!(
        j.mark_known_good(SnapshotId(999)),
        Err(JournalError::Unknown)
    );
    assert_eq!(
        j.last_known_good(&TargetPath("$HOME/none".into())).unwrap(),
        None
    );

    // pruning lowers the total by exactly the bytes freed
    let freed = per_snapshot[0].1;
    j.with_connection(|c| {
        c.execute(
            "DELETE FROM snapshot_entry WHERE snapshot_id = ?1",
            [&id_bytes(1)[..]],
        )
        .unwrap();
        c.execute("DELETE FROM snapshot WHERE id = ?1", [&id_bytes(1)[..]])
            .unwrap();
    });
    assert_eq!(j.total_snapshot_bytes().unwrap(), expected_total - freed);

    // totals past the 5 GiB cap are exact (no 32-bit or float rounding)
    let big = 3 * 1024 * 1024 * 1024u64;
    j.begin(rec(500, 1)).unwrap();
    j.record_snapshot(
        OperationId(500),
        SnapshotId(500),
        &[
            entry("e0001", 1, "$HOME/big", big),
            entry("e0002", 2, "$HOME/big2", big),
        ],
    )
    .unwrap();
    let total = j.total_snapshot_bytes().unwrap();
    assert_eq!(total, expected_total - freed + 2 * big);
    assert!(total > RetentionPolicy::default().cap_bytes);
    println!(
        "RESULT B2.12 60 snapshots: total {expected_total} bytes equals the computed sum; per target, known good, prune and a total over 5 GiB ({total}) are exact"
    );
}
