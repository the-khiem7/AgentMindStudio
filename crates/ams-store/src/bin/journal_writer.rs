//! journal_writer <db> hold|loop: drives the journal until the test kills it (B2 recovery tests).
//! `hold` begins one four-path operation, writes two paths and then waits, so the kill lands in the
//! middle of a multi-path operation. `loop` runs three-path operations through the state machine
//! without end, so a kill lands at a random point of any step.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::print_stdout,
    clippy::panic
)] // test code
use std::sync::Arc;
use std::sync::atomic::{AtomicI64, Ordering};
use std::time::Duration;

use ams_core::ops::{FileFp, OpState, OperationId, PlanId, PlanKind, TargetPath};
use ams_core::txports::{
    AdapterId, ClockIds, JournalPort, OperationRecord, PathProgress, PathRecord, SourceId,
};
use ams_store::journal::SqliteJournal;

#[derive(Debug)]
struct Clock(AtomicI64);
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

fn record(id: u64, paths: usize) -> OperationRecord {
    OperationRecord {
        id: OperationId(id),
        plan: PlanId(id),
        kind: PlanKind::RawEdit,
        state: OpState::Planned,
        attempts: 0,
        paths: (0..paths)
            .map(|i| PathRecord {
                target: TargetPath(format!("$HOME/f{i}.toml")),
                adapter: AdapterId("codex".into()),
                source: SourceId("config".into()),
                display: format!("$HOME/f{i}.toml"),
                before: FileFp::of(&[i as u8]),
                after: FileFp::Absent,
                progress: PathProgress::Pending,
            })
            .collect(),
        snapshot: None,
        code: None,
        restores: None,
        created: 1,
        updated: 1,
    }
}

fn main() {
    let mut a = std::env::args().skip(1);
    let p = a.next().unwrap();
    let mode = a.next().unwrap();
    let j = SqliteJournal::open(
        std::path::Path::new(&p),
        Arc::new(Clock(AtomicI64::new(100))),
    )
    .unwrap();
    let start = j.operation_count().unwrap();
    if mode == "hold" {
        let op = OperationId(start + 1);
        j.begin(record(op.0, 4)).unwrap();
        for s in [OpState::Confirmed, OpState::Snapshotting, OpState::Applying] {
            j.transition(op, s, None).unwrap();
        }
        for i in 0..2 {
            j.set_progress(op, i, PathProgress::Written).unwrap();
        }
        println!("MID {}", op.0);
        loop {
            std::thread::sleep(Duration::from_secs(1));
        }
    }
    println!("READY");
    let mut n = start;
    loop {
        n += 1;
        let op = OperationId(n);
        j.begin(record(n, 3)).unwrap();
        for s in [OpState::Confirmed, OpState::Snapshotting, OpState::Applying] {
            j.transition(op, s, None).unwrap();
        }
        for i in 0..3 {
            j.set_progress(op, i, PathProgress::Written).unwrap();
        }
        j.transition(op, OpState::Verifying, None).unwrap();
        j.transition(op, OpState::Succeeded, None).unwrap();
    }
}
