//! The real `SnapshotPort` (`FileSnapshots`): the contract bodies of `ams-core/tests/tx_ports.rs`
//! against the real filesystem, the folder format of AMS-D30, a guarded restore of a 1,000-file
//! snapshot with timing, retention with the 5 GiB-style cap (scaled down), orphans, links, long
//! paths and the read-only gate. Every file is in a sandbox under `%TEMP%`.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::print_stdout
)]

mod common;

use std::sync::Arc;
use std::time::Instant;

use ams_core::ops::{FileFp, OperationId, SnapshotId, TargetPath};
use ams_core::ports::ModeGate;
use ams_core::snapshot::EntryKind;
use ams_core::txports::WriteError;
use ams_core::txports::{
    ClockIds, PrunePlan, RetentionPolicy, SnapshotError, SnapshotPort, SnapshotRequest,
};
use ams_platform::clockids::SystemClockIds;
use ams_platform::filesnap::{FileSnapshots, GatedSnapshots, RestoreError, SnapPoint};
use ams_platform::filewrite::FileWrite;
use ams_platform::fsx::{create_junction, verbatim};
use ams_platform::sandbox::Sandbox;

use common::*;

fn store(sb: &Sandbox, clock: Arc<TestClock>, policy: RetentionPolicy) -> FileSnapshots {
    FileSnapshots::new(sb.p("ams-data/snapshots"), clock, policy)
}

fn req(op: u64, targets: &[&TargetPath]) -> SnapshotRequest {
    SnapshotRequest {
        operation: OperationId(op),
        targets: targets.iter().map(|t| (*t).clone()).collect(),
    }
}

fn snap_dirs(sb: &Sandbox) -> Vec<String> {
    let root = sb.p("ams-data/snapshots");
    if !root.exists() {
        return Vec::new();
    }
    let mut v: Vec<String> = std::fs::read_dir(root)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    v.sort();
    v
}

fn writer(sb: &Sandbox) -> FileWrite {
    FileWrite::new(sb.p("ams-data/locks"))
}

// ---------------------------------------------------------------- contract bodies

#[test]
fn a_snapshot_copies_verifies_and_restores_the_exact_bytes() {
    let sb = Sandbox::new("s-basic");
    let (pa, pb) = (sb.p("c/a.toml"), sb.p("c/b.json"));
    put(&pa, b"alpha");
    put(&pb, b"beta");
    let (ta, tb) = (target(&pa), target(&pb));
    let s = store(
        &sb,
        Arc::new(TestClock::at(1000)),
        RetentionPolicy::default(),
    );
    let info = s.create(&req(1, &[&ta, &tb])).unwrap();
    assert_eq!(info.bytes, 9);
    assert_eq!(info.targets, vec![ta.clone(), tb.clone()]);
    assert_eq!(
        (info.created, info.operation, info.known_good),
        (1000, OperationId(1), false)
    );
    put(&pa, b"changed");
    s.verify(info.id).unwrap();
    assert_eq!(s.open_entry(info.id, &ta).unwrap(), b"alpha");
    assert_eq!(s.open_entry(info.id, &tb).unwrap(), b"beta");
    assert_eq!(
        s.open_entry(info.id, &target(&sb.p("c/zzz"))).unwrap_err(),
        SnapshotError::WrongTarget
    );
    assert_eq!(
        s.open_entry(SnapshotId(99), &ta).unwrap_err(),
        SnapshotError::NotFound
    );
    assert_eq!(
        s.verify(SnapshotId(99)).unwrap_err(),
        SnapshotError::NotFound
    );
    // the source files were only read
    assert_eq!(get(&pb), b"beta");
    assert_eq!(s.location(), "$AMS_DATA/snapshots");
}

#[test]
fn the_folder_holds_opaque_read_only_copies_and_a_manifest_and_no_target_name() {
    let sb = Sandbox::new("s-format");
    let p = sb.p("c/secret-looking name.toml");
    put(&p, b"alpha");
    let s = store(&sb, Arc::new(TestClock::at(5)), RetentionPolicy::default());
    let info = s.create(&req(7, &[&target(&p)])).unwrap();
    let dirs = snap_dirs(&sb);
    assert_eq!(dirs.len(), 1);
    assert_eq!(dirs[0], format!("{:016x}", info.id.0));
    let dir = sb.p("ams-data/snapshots").join(&dirs[0]);
    let mut names: Vec<String> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    assert_eq!(names, vec!["e0001.bin", "manifest.json"]);
    assert!(is_read_only(&dir.join("e0001.bin")));
    assert!(is_read_only(&dir.join("manifest.json")));
    let m: serde_json::Value =
        serde_json::from_slice(&std::fs::read(dir.join("manifest.json")).unwrap()).unwrap();
    assert_eq!(m["version"], 1);
    assert_eq!(m["entries"][0]["kind"], "file");
    assert_eq!(m["entries"][0]["algo"], "sha256");
    assert_eq!(m["entries"][0]["ordinal"], 1);
    assert_eq!(m["entries"][0]["len"], 5);
    // the bytes of the file are not in the manifest
    assert!(
        !std::fs::read_to_string(dir.join("manifest.json"))
            .unwrap()
            .contains("alpha")
    );
    // the index rows for the store are ordered by ordinal
    let rows = s.entries(info.id).unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(
        (rows[0].ordinal, rows[0].key.as_str(), rows[0].kind),
        (1, "e0001", EntryKind::File)
    );
}

#[test]
fn a_corrupt_copy_fails_verification_and_refuses_to_open_or_restore() {
    let sb = Sandbox::new("s-corrupt");
    let p = sb.p("c/a.toml");
    put(&p, b"alpha");
    let t = target(&p);
    let s = store(&sb, Arc::new(TestClock::at(1)), RetentionPolicy::default());
    let info = s.create(&req(1, &[&t])).unwrap();
    let copy = sb
        .p("ams-data/snapshots")
        .join(format!("{:016x}", info.id.0))
        .join("e0001.bin");
    set_read_only(&copy, false);
    std::fs::write(&copy, b"alphA").unwrap();
    assert_eq!(s.verify(info.id).unwrap_err(), SnapshotError::Corrupt);
    assert_eq!(
        s.open_entry(info.id, &t).unwrap_err(),
        SnapshotError::Corrupt
    );
    put(&p, b"edited");
    let w = writer(&sb);
    let e = s
        .restore(info.id, &w, &[(t.clone(), FileFp::of(b"edited"))])
        .unwrap_err();
    assert_eq!(e, RestoreError::Snapshot(SnapshotError::Corrupt));
    assert_eq!(get(&p), b"edited", "nothing was written");
    // a shortened copy is also refused
    std::fs::write(&copy, b"alp").unwrap();
    assert_eq!(s.verify(info.id).unwrap_err(), SnapshotError::Corrupt);
    // a missing copy too
    std::fs::remove_file(&copy).unwrap();
    assert_eq!(s.verify(info.id).unwrap_err(), SnapshotError::Corrupt);
}

#[test]
fn a_snapshot_of_a_missing_file_is_refused_and_leaves_no_folder() {
    let sb = Sandbox::new("s-missing");
    let p = sb.p("c/a.toml");
    put(&p, b"alpha");
    let s = store(&sb, Arc::new(TestClock::at(1)), RetentionPolicy::default());
    let e = s
        .create(&req(1, &[&target(&p), &target(&sb.p("c/nope"))]))
        .unwrap_err();
    assert_eq!(e, SnapshotError::NotFound);
    assert!(snap_dirs(&sb).is_empty());
    assert!(s.list().unwrap().is_empty());
}

// ---------------------------------------------------------------- manifest last, orphans

#[test]
fn a_failure_before_the_manifest_leaves_no_snapshot_and_an_abandoned_folder_is_an_orphan() {
    let sb = Sandbox::new("s-orphan");
    let p = sb.p("c/a.toml");
    put(&p, b"alpha");
    let t = target(&p);
    let failing = FileSnapshots::new(
        sb.p("ams-data/snapshots"),
        Arc::new(TestClock::at(1)),
        RetentionPolicy::default(),
    )
    .with_hook(|at| (at == SnapPoint::BeforeManifest).then_some(112));
    assert_eq!(
        failing.create(&req(1, &[&t])).unwrap_err(),
        SnapshotError::Io(112)
    );
    assert!(snap_dirs(&sb).is_empty(), "the failed copy is removed");

    // a process that died after the copies and before the manifest leaves a folder behind
    let dead = sb.p("ams-data/snapshots/00000000000000ff");
    put(&dead.join("e0001.bin"), b"half");
    let s = store(&sb, Arc::new(TestClock::at(2)), RetentionPolicy::default());
    let ok = s.create(&req(2, &[&t])).unwrap();
    assert_eq!(
        s.list().unwrap().iter().map(|i| i.id).collect::<Vec<_>>(),
        vec![ok.id]
    );
    assert_eq!(s.orphans().unwrap().len(), 1);
    assert_eq!(
        s.verify(SnapshotId(0xff)).unwrap_err(),
        SnapshotError::Incomplete
    );
    assert_eq!(s.sweep_orphans().unwrap(), 1);
    assert!(s.orphans().unwrap().is_empty());
    s.verify(ok.id).unwrap();
}

// ---------------------------------------------------------------- links

#[test]
fn a_link_is_recorded_and_not_followed() {
    let sb = Sandbox::new("s-link");
    put(&sb.p("real/cfg.toml"), b"outside");
    create_junction(&win(&sb.p("view")), &win(&sb.p("real"))).unwrap();
    let plain = sb.p("c/a.toml");
    put(&plain, b"alpha");
    let linked = target(&sb.p("view/cfg.toml"));
    let s = store(&sb, Arc::new(TestClock::at(1)), RetentionPolicy::default());
    let info = s.create(&req(1, &[&target(&plain), &linked])).unwrap();
    assert_eq!(info.bytes, 5, "the linked file has no copy");
    let rows = s.entries(info.id).unwrap();
    assert_eq!(rows[1].kind, EntryKind::Link);
    assert_eq!(rows[1].len, 0);
    assert_eq!(
        s.open_entry(info.id, &linked).unwrap_err(),
        SnapshotError::Incomplete
    );
    s.verify(info.id).unwrap();
    let dir = sb
        .p("ams-data/snapshots")
        .join(format!("{:016x}", info.id.0));
    assert!(!dir.join("e0002.bin").exists());

    // a restore writes the plain file and reports the link as skipped, never writing through it
    put(&plain, b"changed");
    let w = writer(&sb);
    let rep = s
        .restore(
            info.id,
            &w,
            &[
                (target(&plain), FileFp::of(b"changed")),
                (linked.clone(), FileFp::of(b"outside")),
            ],
        )
        .unwrap();
    assert_eq!(rep.restored, vec![target(&plain)]);
    assert_eq!(rep.skipped_links, vec![linked]);
    assert_eq!(get(&plain), b"alpha");
    assert_eq!(get(&sb.p("real/cfg.toml")), b"outside");
    std::fs::remove_dir(sb.p("view")).unwrap();
}

// ---------------------------------------------------------------- restore

#[test]
fn a_restore_is_fingerprint_checked_and_verified() {
    let sb = Sandbox::new("s-restore");
    let (pa, pb) = (sb.p("c/a.toml"), sb.p("c/b.toml"));
    put(&pa, b"alpha");
    put(&pb, b"beta");
    let (ta, tb) = (target(&pa), target(&pb));
    let s = store(&sb, Arc::new(TestClock::at(1)), RetentionPolicy::default());
    let info = s.create(&req(1, &[&ta, &tb])).unwrap();
    put(&pa, b"after the operation");
    // b already holds the snapshot's bytes
    let w = writer(&sb);
    // the review showed an older fingerprint of a.toml: the file changed since, nothing is written
    let stale = [
        (ta.clone(), FileFp::of(b"something else")),
        (tb.clone(), FileFp::of(b"beta")),
    ];
    assert_eq!(
        s.restore(info.id, &w, &stale).unwrap_err(),
        RestoreError::Write(WriteError::Changed)
    );
    assert_eq!(get(&pa), b"after the operation");
    // a target the review did not show is refused
    assert_eq!(
        s.restore(
            info.id,
            &w,
            &[(ta.clone(), FileFp::of(b"after the operation"))]
        )
        .unwrap_err(),
        RestoreError::NotInReview
    );
    let fresh = [
        (ta.clone(), FileFp::of(b"after the operation")),
        (tb.clone(), FileFp::of(b"beta")),
    ];
    let rep = s.restore(info.id, &w, &fresh).unwrap();
    assert_eq!((rep.restored, rep.unchanged), (vec![ta], vec![tb]));
    assert_eq!(get(&pa), b"alpha");
    assert_eq!(get(&pb), b"beta");
    // restoring never creates a deleted client file
    std::fs::remove_file(&pb).unwrap();
    let r = s.restore(
        info.id,
        &w,
        &[
            (target(&pa), FileFp::of(b"alpha")),
            (target(&pb), FileFp::of(b"beta")),
        ],
    );
    assert!(r.is_err());
    assert!(!pb.exists());
}

#[test]
fn restoring_a_thousand_files_is_byte_exact() {
    let sb = Sandbox::new("s-1000");
    let n = 1000usize;
    let mut originals: Vec<(std::path::PathBuf, Vec<u8>)> = Vec::new();
    let mut x: u64 = 0x9E37_79B9_7F4A_7C15;
    for i in 0..n {
        let len = 512 + (i * 37) % 4096;
        let mut bytes = Vec::with_capacity(len);
        while bytes.len() < len {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            bytes.extend_from_slice(&x.to_le_bytes());
        }
        bytes.truncate(len);
        let p = sb.p(&format!("skills/s{:02}/f{i}.md", i % 40));
        put(&p, &bytes);
        originals.push((p, bytes));
    }
    let targets: Vec<TargetPath> = originals.iter().map(|(p, _)| target(p)).collect();
    let s = store(&sb, Arc::new(TestClock::at(1)), RetentionPolicy::default());
    let t0 = Instant::now();
    let info = s
        .create(&SnapshotRequest {
            operation: OperationId(1),
            targets: targets.clone(),
        })
        .unwrap();
    let t_create = t0.elapsed();
    let t1 = Instant::now();
    s.verify(info.id).unwrap();
    let t_verify = t1.elapsed();
    // the operation changed every file
    let mut review = Vec::new();
    for (p, _) in &originals {
        put(p, b"changed by an operation");
        review.push((target(p), FileFp::of(b"changed by an operation")));
    }
    let w = writer(&sb);
    let t2 = Instant::now();
    let rep = s.restore(info.id, &w, &review).unwrap();
    let t_restore = t2.elapsed();
    assert_eq!(rep.restored.len(), n);
    for (p, bytes) in &originals {
        assert_eq!(&get(p), bytes, "{}", p.display());
    }
    // creation order, not key text, orders the rows (AMS-D54)
    let rows = s.entries(info.id).unwrap();
    assert!(
        rows.iter()
            .enumerate()
            .all(|(i, r)| r.ordinal == i as u64 + 1)
    );
    println!(
        "RESULT 1000-file snapshot: create {t_create:?}, verify {t_verify:?}, guarded restore {t_restore:?}; byte exact, {} bytes",
        info.bytes
    );
}

#[test]
fn spaces_non_ascii_and_long_paths_snapshot_and_restore() {
    let sb = Sandbox::new("s-paths");
    let dirs = [
        sb.p("dir with spaces/f\u{fc}r \u{65e5}\u{672c}"),
        long_dir(&sb.p("long")),
    ];
    let s = store(&sb, Arc::new(TestClock::at(1)), RetentionPolicy::default());
    for dir in dirs {
        let p = dir.join("note \u{e9}.toml");
        put(&p, "old \u{65e5}".as_bytes());
        let t = target(&p);
        let info = s.create(&req(1, &[&t])).unwrap();
        s.verify(info.id).unwrap();
        put(&p, b"x");
        let rep = s
            .restore(info.id, &writer(&sb), &[(t.clone(), FileFp::of(b"x"))])
            .unwrap();
        assert_eq!(rep.restored, vec![t]);
        assert_eq!(get(&p), "old \u{65e5}".as_bytes());
    }
}

// ---------------------------------------------------------------- retention and the cap

fn policy(cap: u64) -> RetentionPolicy {
    RetentionPolicy {
        keep_days: 30,
        keep_last: 20,
        cap_bytes: cap,
        cap_keep_last: 1,
    }
}

#[test]
fn prune_honours_the_cap_and_never_removes_the_last_known_good_snapshot() {
    let sb = Sandbox::new("s-prune");
    let p = sb.p("c/a.toml");
    put(&p, &[b'a'; 300]);
    let t = target(&p);
    let clock = Arc::new(TestClock::at(1_000));
    let s = store(&sb, clock.clone(), policy(1000));
    let mut ids = Vec::new();
    for i in 0..4u64 {
        clock.set(1_000 + i as i64 * 10);
        ids.push(s.create(&req(i + 1, &[&t])).unwrap().id);
    }
    // the oldest is the last known-good restore point
    s.mark_known_good(ids[0]).unwrap();
    assert!(s.list().unwrap()[0].known_good);
    assert_eq!(s.list().unwrap().iter().filter(|i| i.known_good).count(), 1);

    let plan = s.prune_plan(300).unwrap();
    assert!(plan.would_pass_cap && !plan.still_over_cap, "{plan:?}");
    assert_eq!(
        plan.by_cap,
        vec![ids[1], ids[2]],
        "oldest first, not the known-good one"
    );
    assert_eq!(plan.freed_bytes, 600);
    let freed = s.prune(&plan).unwrap();
    assert_eq!(freed, 600);
    let left: Vec<_> = s.list().unwrap().iter().map(|i| i.id).collect();
    assert_eq!(left, vec![ids[0], ids[3]]);
    assert_eq!(
        snap_dirs(&sb).len(),
        2,
        "the folders are gone, not only the index"
    );
    // 600 held + 300 incoming fits the cap now
    let again = s.prune_plan(300).unwrap();
    assert!(!again.would_pass_cap && again.snapshot_count() == 0);

    // a plan that names the last known-good snapshot is not obeyed
    let forced = PrunePlan {
        by_cap: vec![ids[0], ids[3]],
        ..PrunePlan::default()
    };
    let freed = s.prune(&forced).unwrap();
    assert_eq!(freed, 300, "only the newer, not-known-good one went");
    assert_eq!(
        s.list().unwrap().iter().map(|i| i.id).collect::<Vec<_>>(),
        vec![ids[0]]
    );
    s.verify(ids[0]).unwrap();
    assert_eq!(s.open_entry(ids[0], &t).unwrap(), vec![b'a'; 300]);
}

#[test]
fn a_cap_that_cannot_be_met_keeps_the_newest_per_target_and_says_so() {
    let sb = Sandbox::new("s-prune2");
    let p = sb.p("c/a.toml");
    put(&p, &[b'a'; 300]);
    let t = target(&p);
    let clock = Arc::new(TestClock::at(1));
    let s = store(&sb, clock.clone(), policy(500));
    let first = s.create(&req(1, &[&t])).unwrap().id;
    clock.set(2);
    let second = s.create(&req(2, &[&t])).unwrap().id;
    let plan = s.prune_plan(300).unwrap();
    // 600 held, cap 500: one goes, one stays (cap_keep_last = 1), and the new one still passes
    assert_eq!(plan.by_cap, vec![first]);
    assert!(plan.still_over_cap);
    s.prune(&plan).unwrap();
    assert_eq!(
        s.list().unwrap().iter().map(|i| i.id).collect::<Vec<_>>(),
        vec![second]
    );
}

#[test]
fn age_and_count_rules_remove_old_snapshots_beyond_the_last_n() {
    let sb = Sandbox::new("s-age");
    let p = sb.p("c/a.toml");
    put(&p, b"alpha");
    let t = target(&p);
    let clock = Arc::new(TestClock::at(0));
    let s = store(
        &sb,
        clock.clone(),
        RetentionPolicy {
            keep_days: 30,
            keep_last: 2,
            cap_bytes: 1 << 30,
            cap_keep_last: 1,
        },
    );
    let mut ids = Vec::new();
    for i in 0..4i64 {
        clock.set(i * 86_400);
        ids.push(s.create(&req(i as u64 + 1, &[&t])).unwrap().id);
    }
    clock.set(100 * 86_400);
    let plan = s.prune_plan(0).unwrap();
    assert_eq!(
        plan.by_age,
        vec![ids[0], ids[1]],
        "older than 30 days and beyond the last two"
    );
    assert_eq!(s.prune(&plan).unwrap(), 10);
    assert_eq!(
        s.list().unwrap().iter().map(|i| i.id).collect::<Vec<_>>(),
        vec![ids[2], ids[3]]
    );
}

// ---------------------------------------------------------------- gate and real clock

#[test]
fn the_read_only_gate_refuses_every_snapshot_change_and_read_of_a_copy() {
    let sb = Sandbox::new("s-gate");
    let p = sb.p("c/a.toml");
    put(&p, b"alpha");
    let t = target(&p);
    let clock = Arc::new(TestClock::at(1));
    let inner = store(&sb, clock, RetentionPolicy::default());
    let made = inner.create(&req(1, &[&t])).unwrap();
    let gate = ModeGate::new_read_only();
    let g = GatedSnapshots::new(inner, gate.clone());
    assert_eq!(
        g.create(&req(2, &[&t])).unwrap_err(),
        SnapshotError::ReadOnly
    );
    assert_eq!(
        g.open_entry(made.id, &t).unwrap_err(),
        SnapshotError::ReadOnly
    );
    assert_eq!(
        g.mark_known_good(made.id).unwrap_err(),
        SnapshotError::ReadOnly
    );
    let plan = PrunePlan {
        by_age: vec![made.id],
        ..PrunePlan::default()
    };
    assert_eq!(g.prune(&plan).unwrap_err(), SnapshotError::ReadOnly);
    // inspection stays available
    assert_eq!(g.list().unwrap().len(), 1);
    g.verify(made.id).unwrap();
    assert_eq!(g.location(), "$AMS_DATA/snapshots");
    assert_eq!(snap_dirs(&sb).len(), 1);
    gate.allow_writes(&ams_core::mode::ModeSwitch::grant_write_after_confirmation());
    assert_eq!(g.open_entry(made.id, &t).unwrap(), b"alpha");
}

#[test]
fn the_real_clock_makes_unique_ordered_snapshot_ids() {
    let sb = Sandbox::new("s-clock");
    let p = sb.p("c/a.toml");
    put(&p, b"alpha");
    let t = target(&p);
    let clock = Arc::new(SystemClockIds::new());
    let s = FileSnapshots::new(
        sb.p("ams-data/snapshots"),
        clock.clone(),
        RetentionPolicy::default(),
    );
    let a = s.create(&req(1, &[&t])).unwrap();
    let b = s.create(&req(2, &[&t])).unwrap();
    assert!(b.id > a.id);
    assert!((clock.now() - a.created).abs() < 60);
    assert_eq!(s.list().unwrap().len(), 2);
    let _ = verbatim(&p);
}
