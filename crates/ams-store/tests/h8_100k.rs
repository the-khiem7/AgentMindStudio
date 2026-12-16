//! H8 at 100,000 files, measured (not extrapolated). Slow; run explicitly:
//! cargo test --release --test h8_100k -- --ignored --nocapture --test-threads=1
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::print_stdout,
    clippy::panic
)] // test code
use std::time::Instant;

mod common;

use ams_platform::metrics;
use ams_platform::sandbox::Sandbox;
use ams_platform::snapshot::{SourceRoot, create};
use ams_store::snapshot::*;
use ams_store::*;
use common::restore;

#[test]
#[ignore]
fn h8_snapshot_of_100000_files() {
    let sb = Sandbox::new("h8-100k");
    let tree = sb.root.join("tree");
    std::fs::create_dir(&tree).unwrap();
    let (bytes, gen_t) = ams_platform::scan::make_tree(&tree, 100_000);
    println!(
        "RESULT H8.100k.0 fixture: 100,000 files, {:.1} MiB ({:.2} GiB), depth 6, generated in {gen_t:?}",
        bytes as f64 / 1048576.0,
        bytes as f64 / (1u64 << 30) as f64
    );
    let dir = SourceRoot::open(&tree).unwrap();
    let snap = sb.root.join("snap");
    let cpu0 = metrics::cpu_seconds();
    let t0 = Instant::now();
    let entries = create(&dir, "token:tree", &snap, "h8-100k", false).unwrap();
    let el = t0.elapsed();
    let cpu = metrics::cpu_seconds() - cpu0;
    let total: u64 = entries.iter().map(|x| x.len).sum();
    let ms_per_file = el.as_secs_f64() * 1000.0 / 100_000.0;
    println!(
        "RESULT H8.100k.1 plain-copy snapshot of 100,000 files (copy + sync_all + re-read hash + manifest): {el:?} ({:.1} min), {:.1} MiB copied, {:.1} MiB/s, {ms_per_file:.2} ms per file, process CPU {cpu:.0} s, peak working set {:.0} MiB",
        el.as_secs_f64() / 60.0,
        total as f64 / 1048576.0,
        total as f64 / 1048576.0 / el.as_secs_f64(),
        metrics::peak_ws_mib()
    );
    println!(
        "RESULT H8.100k.2 against the 10,000-file run (5.98 ms per file): measured per-file cost is {:.2}x; the linear extrapolation said about 598 s",
        ms_per_file / 5.98
    );
    let manifest = std::fs::metadata(snap.join("manifest.json")).unwrap().len();
    println!(
        "RESULT H8.100k.3 manifest.json {:.1} MiB for {} entries",
        manifest as f64 / 1048576.0,
        entries.len()
    );

    // index the 100,000 entries in the database and verify the snapshot against it
    let mut c = open_and_prepare(&sb.root.join("ams.db"), STEPS, 1).unwrap();
    let (op, sid) = ([1u8; 16], [2u8; 16]);
    c.execute("INSERT INTO operation (id, plan_id, state, created_at, updated_at) VALUES (?1, ?1, 'planned', 1, 1)", [&op[..]]).unwrap();
    let t1 = Instant::now();
    record(&mut c, op, sid, &entries, 1).unwrap();
    let rec = t1.elapsed();
    let db = std::fs::metadata(sb.root.join("ams.db")).unwrap().len()
        + std::fs::metadata(sb.root.join("ams.db-wal"))
            .map(|m| m.len())
            .unwrap_or(0);
    println!(
        "RESULT H8.100k.4 recording 100,000 snapshot_entry rows in one transaction: {rec:?}; database + WAL {:.1} MiB",
        db as f64 / 1048576.0
    );

    let dest = sb.root.join("restore");
    let t2 = Instant::now();
    let n = restore(&snap, &c, sid, "token:tree", &dest).unwrap();
    let rs = t2.elapsed();
    println!(
        "RESULT H8.100k.5 verified restore of {n} files into an empty folder (manifest and index cross-check, every entry hash, copy, re-hash): {rs:?} ({:.1} min)",
        rs.as_secs_f64() / 60.0
    );
    assert_eq!(n, 100_000);
    println!(
        "RESULT H8.100k.6 retention arithmetic from the measured size: 50 retained operations x {:.2} GiB = {:.0} GiB for a 100,000-file folder",
        total as f64 / (1u64 << 30) as f64,
        total as f64 * 50.0 / (1u64 << 30) as f64
    );
}
