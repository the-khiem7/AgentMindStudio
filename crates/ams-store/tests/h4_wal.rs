//! H4 WAL and busy handling. Run: cargo test --release --test h4_wal -- --nocapture --test-threads=1
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::print_stdout,
    clippy::panic
)] // test code
use std::io::{BufRead, BufReader};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use ams_store::*;
use rusqlite::{Connection, TransactionBehavior};

#[test]
fn h4_1_reader_during_write_and_h4_2_busy() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("ams.db");
    let mut a = open_and_prepare(&p, STEPS, 0).unwrap();
    a.execute("INSERT INTO note_count (n) VALUES (1)", [])
        .unwrap();
    let tx = a
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .unwrap();
    tx.execute("INSERT INTO note_count (n) VALUES (2)", [])
        .unwrap();
    let b = Connection::open(&p).unwrap();
    let t0 = Instant::now();
    let n: i64 = b
        .query_row("SELECT count(*) FROM note_count", [], |r| r.get(0))
        .unwrap();
    println!(
        "RESULT H4.1 reader B while A holds an uncommitted BEGIN IMMEDIATE insert: count={n} (pre-write view = 1), returned in {:?}",
        t0.elapsed()
    );
    assert_eq!(n, 1);
    // busy: B tries BEGIN IMMEDIATE with busy_timeout 500
    let mut b = Connection::open(&p).unwrap();
    b.busy_timeout(Duration::from_millis(500)).unwrap();
    let t0 = Instant::now();
    let r = b.transaction_with_behavior(TransactionBehavior::Immediate);
    let el = t0.elapsed();
    let code = r.err().map(StoreCode::from);
    println!(
        "RESULT H4.2 B BEGIN IMMEDIATE with busy_timeout=500 while A writes: {code:?} after {el:?}"
    );
    assert_eq!(code, Some(StoreCode::Busy));
    assert!(el >= Duration::from_millis(450) && el < Duration::from_millis(900));
    tx.commit().unwrap();
}

struct Lcg(u64);
impl Lcg {
    fn next(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        self.0 >> 33
    }
}

#[test]
fn h4_3_kill_during_commit() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("ams.db");
    drop(open_and_prepare(&p, STEPS, 0).unwrap());
    let mut rng = Lcg(42);
    let mut last_count = 0i64;
    let (mut bad_integrity, mut non_monotonic, mut partial, mut reopen_fail) = (0, 0, 0, 0);
    let t_all = Instant::now();
    let mut max_reopen = Duration::ZERO;
    for _ in 0..200 {
        let mut ch = Command::new(env!("CARGO_BIN_EXE_inserter"))
            .arg(&p)
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut out = BufReader::new(ch.stdout.take().unwrap());
        let mut l = String::new();
        out.read_line(&mut l).unwrap();
        std::thread::sleep(Duration::from_millis(5 + rng.next() % 120));
        ch.kill().unwrap();
        let _ = ch.wait();
        let t0 = Instant::now();
        match open_and_prepare(&p, STEPS, 0) {
            Ok(c) => {
                max_reopen = max_reopen.max(t0.elapsed());
                let ic: String = c
                    .query_row("PRAGMA integrity_check", [], |r| r.get(0))
                    .unwrap();
                let n: i64 = c
                    .query_row("SELECT count(*) FROM note_count", [], |r| r.get(0))
                    .unwrap();
                let mx: i64 = c
                    .query_row("SELECT coalesce(max(n),0) FROM note_count", [], |r| {
                        r.get(0)
                    })
                    .unwrap();
                if ic != "ok" {
                    bad_integrity += 1;
                }
                if n < last_count {
                    non_monotonic += 1;
                }
                if n % 3 != 0 || mx != n {
                    partial += 1;
                }
                last_count = n;
            }
            Err(_) => reopen_fail += 1,
        }
    }
    println!(
        "RESULT H4.3 200 kill-at-random-moment iterations (Stop-Process equivalent TerminateProcess) in {:?}: integrity_check failures={bad_integrity}, row count decreased={non_monotonic}, partial transactions (rows % 3 != 0 or gaps)={partial}, reopen failures={reopen_fail}, final rows={last_count}, slowest reopen={max_reopen:?}",
        t_all.elapsed()
    );
    assert_eq!(
        (bad_integrity, non_monotonic, partial, reopen_fail),
        (0, 0, 0, 0)
    );
}

fn size(p: &std::path::Path, suffix: &str) -> u64 {
    let mut s = p.as_os_str().to_owned();
    s.push(suffix);
    std::fs::metadata(std::path::PathBuf::from(s))
        .map(|m| m.len())
        .unwrap_or(0)
}

#[test]
fn h4_4_checkpoint_and_h4_5_synchronous() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("ams.db");
    let mut c = open_and_prepare(&p, STEPS, 0).unwrap();
    c.execute_batch("CREATE TABLE blobs (id INTEGER PRIMARY KEY, b BLOB NOT NULL) STRICT;")
        .unwrap();
    // 100 MiB in one transaction (a reader holds the WAL so that it cannot be reset)
    let t0 = Instant::now();
    {
        let tx = c
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .unwrap();
        let payload = vec![7u8; 1024];
        for _ in 0..(100 * 1024) {
            tx.execute("INSERT INTO blobs (b) VALUES (?1)", [&payload])
                .unwrap();
        }
        tx.commit().unwrap();
    }
    println!(
        "RESULT H4.4a 100 MiB inserted as 102,400 rows of 1 KiB in one transaction: {:?}; sizes after commit: db={} MiB wal={} MiB",
        t0.elapsed(),
        size(&p, "") >> 20,
        size(&p, "-wal") >> 20
    );
    let r: (i64, i64, i64) = c
        .query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?))
        })
        .unwrap();
    println!(
        "RESULT H4.4b PRAGMA wal_checkpoint(TRUNCATE) -> (busy={}, log_frames={}, checkpointed={}); sizes after: db={} MiB wal={} bytes",
        r.0,
        r.1,
        r.2,
        size(&p, "") >> 20,
        size(&p, "-wal")
    );
    // many small transactions keep the WAL near the autocheckpoint size
    let t0 = Instant::now();
    let mut max_wal = 0;
    for i in 0..20_000 {
        c.execute("INSERT INTO blobs (b) VALUES (?1)", [vec![i as u8; 1024]])
            .unwrap();
        if i % 500 == 0 {
            max_wal = max_wal.max(size(&p, "-wal"));
        }
    }
    println!(
        "RESULT H4.4c 20,000 single-row autocommit inserts of 1 KiB: {:?} ({:.2} ms each, synchronous=FULL); largest WAL sampled={} MiB (wal_autocheckpoint default 1000 pages)",
        t0.elapsed(),
        t0.elapsed().as_secs_f64() * 1000.0 / 20000.0,
        max_wal >> 20
    );
    // H4.5 FULL vs NORMAL, 1,000 single-row transactions
    for mode in ["FULL", "NORMAL"] {
        let p2 = dir.path().join(format!("sync_{mode}.db"));
        let c2 = open_and_prepare(&p2, STEPS, 0).unwrap();
        c2.pragma_update(None, "synchronous", mode).unwrap();
        let mut lat = Vec::new();
        for i in 0..1000 {
            let t0 = Instant::now();
            c2.execute("INSERT INTO note_count (n) VALUES (?1)", [i])
                .unwrap();
            lat.push(t0.elapsed().as_secs_f64() * 1000.0);
        }
        let total: f64 = lat.iter().sum();
        lat.sort_by(|a, b| a.partial_cmp(b).unwrap());
        println!(
            "RESULT H4.5 synchronous={mode}: 1,000 single-row transactions total {total:.0} ms, median {:.3} ms, p95 {:.3} ms, max {:.3} ms",
            lat[500], lat[950], lat[999]
        );
    }
}
