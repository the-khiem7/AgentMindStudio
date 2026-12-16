//! The real `WritePort` (`FileWrite`): the port contract bodies of `ams-core/tests/tx_ports.rs`
//! run against the real filesystem, then failure injection between every step of the write
//! sequence, outside edits, locks, read-only files, links, metadata and awkward paths. Every file
//! is in a sandbox under `%TEMP%`.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::os::windows::fs::OpenOptionsExt;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use ams_core::ops::{FileFp, TargetPath};
use ams_core::ports::ModeGate;
use ams_core::txports::{PortFailure, WriteError, WritePort, WriteRequest, WriteStage};
use ams_platform::aclswap::dacl_sddl;
use ams_platform::filewrite::{FileWrite, GatedWrite, WritePoint};
use ams_platform::fsx::{create_junction, verbatim};
use ams_platform::sandbox::Sandbox;

use common::*;

fn writer(sb: &Sandbox) -> FileWrite {
    FileWrite::new(sb.p("ams-data/locks")).with_lock_wait(Duration::from_millis(100))
}

fn do_write(
    w: &dyn WritePort,
    t: &TargetPath,
    expected: &FileFp,
    bytes: &[u8],
) -> (Result<FileFp, WriteError>, Vec<WriteStage>) {
    let mut stages = Vec::new();
    let r = w.write(
        &WriteRequest {
            target: t,
            expected,
            bytes,
        },
        &mut |s| stages.push(s),
    );
    (r, stages)
}

// ---------------------------------------------------------------- contract bodies

#[test]
fn a_write_reports_its_stages_in_order_and_replaces_the_bytes() {
    let sb = Sandbox::new("w-stages");
    let p = sb.p("client/config.toml");
    put(&p, b"old");
    let (r, stages) = do_write(&writer(&sb), &target(&p), &FileFp::of(b"old"), b"new");
    assert_eq!(r.unwrap(), FileFp::of(b"new"));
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
    assert_eq!(get(&p), b"new");
    assert!(others(&p).is_empty(), "no temporary file remains");
}

#[test]
fn a_changed_fingerprint_at_replace_time_writes_nothing() {
    let sb = Sandbox::new("w-changed");
    let p = sb.p("c.toml");
    put(&p, b"old");
    let (r, stages) = do_write(&writer(&sb), &target(&p), &FileFp::of(b"older"), b"new");
    assert_eq!(r.unwrap_err(), WriteError::Changed);
    assert_eq!(stages, vec![WriteStage::Locked]);
    assert_eq!(get(&p), b"old");
    assert!(others(&p).is_empty());
}

#[test]
fn a_read_only_file_is_reported_and_never_cleared() {
    let sb = Sandbox::new("w-ro");
    let p = sb.p("c.toml");
    put(&p, b"old");
    set_read_only(&p, true);
    let (r, stages) = do_write(&writer(&sb), &target(&p), &FileFp::of(b"old"), b"new");
    assert_eq!(r.unwrap_err(), WriteError::ReadOnly);
    assert!(stages.is_empty());
    assert!(is_read_only(&p), "the attribute is left as the user set it");
    assert_eq!(get(&p), b"old");
    assert!(others(&p).is_empty());
}

#[test]
fn creating_a_missing_client_file_is_refused() {
    let sb = Sandbox::new("w-missing");
    let p = sb.p("dir/missing.toml");
    put(&sb.p("dir/other"), b"x");
    for expected in [FileFp::Absent, FileFp::of(b"x")] {
        let (r, _) = do_write(&writer(&sb), &target(&p), &expected, b"new");
        assert_eq!(r.unwrap_err(), WriteError::Changed);
    }
    assert!(!p.exists());
    assert_eq!(others(&p), vec!["other"], "no temporary and no new file");
}

#[test]
fn fingerprint_and_read_report_absent_missing_and_too_large() {
    let sb = Sandbox::new("w-read");
    let p = sb.p("c.toml");
    let w = writer(&sb);
    assert_eq!(w.fingerprint(&target(&p)).unwrap(), FileFp::Absent);
    assert_eq!(w.read(&target(&p), 10).unwrap_err(), PortFailure::NotFound);
    put(&p, b"0123456789");
    assert_eq!(
        w.fingerprint(&target(&p)).unwrap(),
        FileFp::of(b"0123456789")
    );
    let r = w.read(&target(&p), 10).unwrap();
    assert_eq!(
        (r.bytes.as_slice(), r.fp, r.linked),
        (&b"0123456789"[..], FileFp::of(b"0123456789"), false)
    );
    assert_eq!(w.read(&target(&p), 9).unwrap_err(), PortFailure::TooLarge);
    // a folder is not a file
    assert!(matches!(
        w.fingerprint(&target(&sb.p(""))).unwrap_err(),
        PortFailure::Io(_)
    ));
    // an escape or a stream name is refused before any file call
    for bad in [r"..\x", r"C:rel", r"\\?\", "relative.toml"] {
        assert!(w.fingerprint(&TargetPath(bad.into())).is_err(), "{bad}");
    }
    let stream = TargetPath(format!("{}:ams", p.display()));
    assert!(w.fingerprint(&stream).is_err());
}

#[test]
fn a_write_larger_than_the_ceiling_is_refused() {
    let sb = Sandbox::new("w-big");
    let p = sb.p("c.toml");
    put(&p, b"old");
    let big = vec![b'x'; 16 * 1024 * 1024 + 1];
    let (r, _) = do_write(&writer(&sb), &target(&p), &FileFp::of(b"old"), &big);
    assert_eq!(r.unwrap_err(), WriteError::TooLarge);
    assert_eq!(get(&p), b"old");
}

// ---------------------------------------------------------------- failure injection

const ALL_POINTS: [WritePoint; 7] = [
    WritePoint::AfterLock,
    WritePoint::AfterRecheck,
    WritePoint::TempWritten,
    WritePoint::BeforeFinalRecheck,
    WritePoint::BeforeReplace,
    WritePoint::AfterReplace,
    WritePoint::BeforeDirFlush,
];

#[test]
fn a_failure_at_every_step_leaves_the_original_bytes_or_a_complete_replace_and_no_temporary_file() {
    for point in ALL_POINTS {
        let sb = Sandbox::new("w-inject");
        let p = sb.p("client/config.toml");
        let old = vec![b'o'; 70_000];
        let new = vec![b'n'; 90_000];
        put(&p, &old);
        let w = FileWrite::new(sb.p("ams-data/locks"))
            .with_hook(move |at, _| (at == point).then_some(1117));
        let (r, _) = do_write(&w, &target(&p), &FileFp::of(&old), &new);
        let now = get(&p);
        assert!(now == old || now == new, "{point:?}: a half file");
        match point {
            WritePoint::AfterReplace => {
                assert_eq!(r.unwrap_err(), WriteError::Io(1117), "{point:?}");
                assert_eq!(now, new, "{point:?}: the replace had completed");
            }
            // a directory flush gives no durability claim, so its failure is not a failure
            WritePoint::BeforeDirFlush => {
                assert_eq!(r.unwrap(), FileFp::of(&new));
                assert_eq!(now, new);
            }
            _ => {
                assert_eq!(r.unwrap_err(), WriteError::Io(1117), "{point:?}");
                assert_eq!(now, old, "{point:?}: the original is intact");
            }
        }
        assert!(others(&p).is_empty(), "{point:?}: a temporary file remains");
        // the lock was released with the failed call: the next write goes through
        let cur = FileFp::of(&now);
        let (again, _) = do_write(&writer(&sb), &target(&p), &cur, b"after");
        assert!(again.is_ok(), "{point:?}: {again:?}");
    }
}

#[test]
fn an_outside_edit_between_the_plan_and_the_write_aborts_without_writing() {
    let sb = Sandbox::new("w-edit");
    let p = sb.p("c.toml");
    put(&p, b"old");
    let planned = FileFp::of(b"old");
    // the edit lands after the plan was made and before the write is called
    put(&p, b"edited by someone else");
    let (r, _) = do_write(&writer(&sb), &target(&p), &planned, b"new");
    assert_eq!(r.unwrap_err(), WriteError::Changed);
    assert_eq!(get(&p), b"edited by someone else");
    assert!(others(&p).is_empty());
}

#[test]
fn an_outside_edit_inside_the_write_sequence_is_caught_by_a_recheck() {
    // after the lock, after the first recheck, and after the temporary file is written
    for (point, expect_early) in [
        (WritePoint::AfterLock, true),
        (WritePoint::AfterRecheck, false),
        (WritePoint::TempWritten, false),
        (WritePoint::BeforeFinalRecheck, false),
    ] {
        let sb = Sandbox::new("w-edit2");
        let p = sb.p("c.toml");
        put(&p, b"old");
        let w = FileWrite::new(sb.p("locks")).with_hook(move |at, path| {
            if at == point {
                put(path, b"edited elsewhere");
            }
            None
        });
        let (r, stages) = do_write(&w, &target(&p), &FileFp::of(b"old"), b"new");
        assert_eq!(r.unwrap_err(), WriteError::Changed, "{point:?}");
        assert_eq!(get(&p), b"edited elsewhere", "{point:?}");
        assert!(others(&p).is_empty(), "{point:?}");
        assert_eq!(
            stages.contains(&WriteStage::Rechecked),
            !expect_early,
            "{point:?}"
        );
        assert!(!stages.contains(&WriteStage::Replaced), "{point:?}");
    }
}

// ---------------------------------------------------------------- locks and read-only

#[test]
fn a_file_held_without_delete_sharing_gives_the_locked_code_and_stays_intact() {
    let sb = Sandbox::new("w-locked");
    let p = sb.p("c.toml");
    put(&p, b"old");
    let held = std::fs::OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(&p)
        .unwrap();
    let (r, _) = do_write(&writer(&sb), &target(&p), &FileFp::of(b"old"), b"new");
    assert_eq!(r.unwrap_err(), WriteError::Locked);
    assert_eq!(
        writer(&sb).fingerprint(&target(&p)).unwrap_err(),
        PortFailure::Locked
    );
    drop(held);
    assert_eq!(get(&p), b"old");
    assert!(others(&p).is_empty());
    let (r, _) = do_write(&writer(&sb), &target(&p), &FileFp::of(b"old"), b"new");
    assert!(r.is_ok(), "released: {r:?}");
}

#[test]
fn a_replace_refused_by_a_holder_gives_the_locked_code_and_removes_the_temporary_file() {
    // the holder appears after the recheck read the file, so the refusal comes from the replace
    let sb = Sandbox::new("w-locked2");
    let p = sb.p("c.toml");
    put(&p, b"old");
    let slot: Arc<Mutex<Option<std::fs::File>>> = Arc::new(Mutex::new(None));
    let s2 = slot.clone();
    let w = FileWrite::new(sb.p("locks")).with_hook(move |at, path| {
        if at == WritePoint::BeforeReplace {
            *s2.lock().unwrap() = Some(
                std::fs::OpenOptions::new()
                    .read(true)
                    .share_mode(3) // read and write, no delete
                    .open(path)
                    .unwrap(),
            );
        }
        None
    });
    let (r, _) = do_write(&w, &target(&p), &FileFp::of(b"old"), b"new");
    assert_eq!(r.unwrap_err(), WriteError::Locked);
    slot.lock().unwrap().take();
    assert_eq!(get(&p), b"old");
    assert!(others(&p).is_empty());
}

#[test]
fn a_second_writer_on_the_same_file_waits_then_reports_locked() {
    let sb = Sandbox::new("w-lock-ams");
    let p = sb.p("c.toml");
    put(&p, b"old");
    let second = FileWrite::new(sb.p("ams-data/locks")).with_lock_wait(Duration::from_millis(60));
    let t = target(&p);
    let inner: Arc<Mutex<Option<Result<FileFp, WriteError>>>> = Arc::new(Mutex::new(None));
    let i2 = inner.clone();
    let first = FileWrite::new(sb.p("ams-data/locks")).with_hook(move |at, _| {
        if at == WritePoint::AfterLock {
            let (r, _) = do_write(&second, &t, &FileFp::of(b"old"), b"intruder");
            *i2.lock().unwrap() = Some(r);
        }
        None
    });
    let (r, _) = do_write(&first, &target(&p), &FileFp::of(b"old"), b"new");
    assert!(r.is_ok());
    assert_eq!(
        inner.lock().unwrap().take().unwrap().unwrap_err(),
        WriteError::Locked
    );
    assert_eq!(get(&p), b"new");
}

// ---------------------------------------------------------------- links and metadata

#[test]
fn a_file_behind_a_link_is_never_written_through() {
    let sb = Sandbox::new("w-link");
    let real = sb.p("real/cfg.toml");
    put(&real, b"outside the root");
    create_junction(&win(&sb.p("view")), &win(&sb.p("real"))).unwrap();
    let through = sb.p("view/cfg.toml");
    let w = writer(&sb);
    let (r, _) = do_write(
        &w,
        &target(&through),
        &FileFp::of(b"outside the root"),
        b"new",
    );
    assert_eq!(r.unwrap_err(), WriteError::Linked);
    assert_eq!(get(&real), b"outside the root");
    // the display read works and says it is linked
    let rd = w.read(&target(&through), 1024).unwrap();
    assert!(rd.linked);
    assert_eq!(rd.bytes, b"outside the root");
    assert!(others(&real).is_empty());
    // the link itself is removed as an object
    std::fs::remove_dir(sb.p("view")).unwrap();
}

#[test]
fn a_replace_keeps_the_acl_and_the_creation_time() {
    let sb = Sandbox::new("w-meta");
    let p = sb.p("c.toml");
    put(&p, b"old");
    // an explicit read ACE for the built-in Users group, as in proof P15
    let ok = std::process::Command::new("icacls")
        .arg(&p)
        .args(["/grant", "*S-1-5-32-545:(R)"])
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false);
    let created = std::fs::metadata(&p).unwrap().created().unwrap();
    let dacl = dacl_sddl(&verbatim(&win(&p))).unwrap();
    std::thread::sleep(Duration::from_millis(50));
    let (r, _) = do_write(&writer(&sb), &target(&p), &FileFp::of(b"old"), b"new");
    assert!(r.is_ok());
    assert_eq!(std::fs::metadata(&p).unwrap().created().unwrap(), created);
    assert_eq!(dacl_sddl(&verbatim(&win(&p))).unwrap(), dacl);
    println!("RESULT acl grant applied={ok}; creation time and DACL equal after the replace");
}

// ---------------------------------------------------------------- awkward paths

#[test]
fn spaces_non_ascii_and_long_paths_write_and_read_back() {
    let sb = Sandbox::new("w-paths");
    let long = long_dir(&sb.p("long"));
    for dir in [
        sb.p("dir with spaces/f\u{fc}r \u{65e5}\u{672c}"),
        sb.p("\u{43f}\u{440}\u{438}\u{432}\u{435}\u{442} \u{1f600}"),
        long,
    ] {
        let p = dir.join("note \u{e9}.toml");
        put(&p, b"old");
        let t = target(&p);
        let w = writer(&sb);
        assert_eq!(
            w.fingerprint(&t).unwrap(),
            FileFp::of(b"old"),
            "{}",
            p.display()
        );
        let (r, _) = do_write(&w, &t, &FileFp::of(b"old"), "new \u{65e5}".as_bytes());
        assert!(r.is_ok(), "{}: {r:?}", p.display());
        assert_eq!(get(&p), "new \u{65e5}".as_bytes());
        assert!(others(&p).is_empty());
    }
}

// ---------------------------------------------------------------- stray temporary files

#[test]
fn a_write_removes_only_the_stray_temporary_files_of_a_dead_ams_process() {
    let sb = Sandbox::new("w-stray");
    let p = sb.p("client/config.toml");
    put(&p, b"old");
    let dir = sb.p("client");
    let own = std::process::id();
    // a temporary file of AMS's own pattern, left by a process that is gone
    put(&dir.join(".ams-tmp-2000001-3"), b"half a write");
    put(&dir.join(".ams-tmp-2000002-0"), b"another");
    // everything else stays: a live process (this one), other shapes, other folders
    let keep = [
        format!(".ams-tmp-{own}-999"),
        ".ams-tmp-abc-def".to_owned(),
        ".ams-tmp-12".to_owned(),
        ".ams-tmpfoo".to_owned(),
        "notes.ams-tmp-2000001-3".to_owned(),
        "config.toml.bak".to_owned(),
    ];
    for k in &keep {
        put(&dir.join(k), b"keep");
    }
    put(&sb.p("elsewhere/.ams-tmp-2000001-3"), b"other folder");
    let (r, _) = do_write(&writer(&sb), &target(&p), &FileFp::of(b"old"), b"new");
    assert_eq!(r.unwrap(), FileFp::of(b"new"));
    let mut left = others(&p);
    left.sort();
    let mut want = keep.to_vec();
    want.sort();
    assert_eq!(left, want, "only the dead process's two files went");
    assert!(sb.p("elsewhere/.ams-tmp-2000001-3").exists());
}

// ---------------------------------------------------------------- the read-only gate

#[test]
fn the_read_only_gate_refuses_every_call_and_nothing_reaches_the_file() {
    let sb = Sandbox::new("w-gate");
    let p = sb.p("c.toml");
    put(&p, b"old");
    let gate = ModeGate::new_read_only();
    let g = GatedWrite::new(writer(&sb), gate.clone());
    let t = target(&p);
    assert_eq!(g.fingerprint(&t).unwrap_err(), PortFailure::Denied);
    assert_eq!(g.read(&t, 10).unwrap_err(), PortFailure::Denied);
    let (r, stages) = do_write(&g, &t, &FileFp::of(b"old"), b"new");
    assert_eq!(r.unwrap_err(), WriteError::ReadOnly);
    assert!(stages.is_empty());
    assert_eq!(get(&p), b"old");
    assert!(
        !sb.p("ams-data").exists(),
        "not even the lock folder was created"
    );
    gate.allow_writes(&ams_core::mode::ModeSwitch::grant_write_after_confirmation());
    let (r, _) = do_write(&g, &t, &FileFp::of(b"old"), b"new");
    assert!(r.is_ok());
    gate.deny_writes();
    assert_eq!(g.fingerprint(&t).unwrap_err(), PortFailure::Denied);
}

#[allow(dead_code)]
fn _paths(_: &Path) {}
