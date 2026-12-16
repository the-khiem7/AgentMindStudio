#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::print_stdout,
    unsafe_code
)] // test code
//! GT-06 read foundation boundary suite (TST-S7), run against the product crates.
//! TST-S7 filesystem parts: lexical traversal and Unicode/space roots, junction escape, bounded read,
//! read-only purity. Sources: SPK-3 P1 to P4, P13.1 (TST-44), P12, P14. Every test works in a sandbox under `%TEMP%`.
use std::ffi::OsStr;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use ams_core::ports::*;
use ams_platform::caps::{ModeSwitch, ReadRoot};
use ams_platform::fsx::*;
use ams_platform::port_bodies::{read_only_scan, tst44_bounded_read_write, tst48_read_only_purity};
use ams_platform::ports::{RealFs, RealRun};
use ams_platform::sandbox::Sandbox;
use ams_platform::scan::{scan_cap, scan_std};
use cap_fs_ext::{FollowSymlinks, OpenOptionsFollowExt};
use cap_std::ambient_authority;
use cap_std::fs::{Dir, OpenOptions};

const SENTINEL: &str = "OUTSIDE-SENTINEL";

fn real_root(sb: &Sandbox) -> RealFs {
    let root = sb.root.join("ro ot").join("\u{fc}ber \u{65e5}\u{672c}");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(root.parent().unwrap().join("outside.txt"), "OUTSIDE").unwrap();
    RealFs::open(&root).unwrap()
}

#[test]
fn s7_01_lexical_traversal_and_unicode_space_roots() {
    // component validator table (SPK-3 P2, TST-44)
    let table: &[(&str, Result<(), PathRejection>)] = &[
        ("NUL", Err(PathRejection::ReservedName)),
        ("nul.txt", Err(PathRejection::ReservedName)),
        ("COM1.log", Err(PathRejection::ReservedName)),
        ("a:b", Err(PathRejection::StreamSeparator)),
        ("inside.txt:stream", Err(PathRejection::StreamSeparator)),
        ("name.", Err(PathRejection::TrailingDotOrSpace)),
        ("name ", Err(PathRejection::TrailingDotOrSpace)),
        ("", Err(PathRejection::Empty)),
        (".", Err(PathRejection::CurrentDir)),
        ("..", Err(PathRejection::ParentDir)),
        ("README~1", Err(PathRejection::ShortNameAlias)),
        ("caf\u{e9}.txt", Ok(())),
        ("cafe\u{301}.txt", Ok(())),
        ("COM0", Ok(())),
        ("config.toml", Ok(())),
    ];
    for (input, want) in table {
        assert_eq!(
            &validate_component(OsStr::new(input)),
            want,
            "component {input:?}"
        );
    }
    assert_eq!(
        validate_component(OsStr::new(&"a".repeat(256))),
        Err(PathRejection::TooLong)
    );
    assert_eq!(validate_component(OsStr::new(&"a".repeat(255))), Ok(()));

    // handle-relative open refuses lexical escapes (SPK-3 P1.3, P1.4)
    let sb = Sandbox::new("s7-01");
    let r = &sb.root;
    std::fs::create_dir_all(r.join("root")).unwrap();
    std::fs::create_dir_all(r.join("outside")).unwrap();
    std::fs::write(r.join("outside/secret.txt"), SENTINEL).unwrap();
    let dir = Dir::open_ambient_dir(r.join("root"), ambient_authority()).unwrap();
    let abs = r.join("outside/secret.txt");
    let mut refused = 0;
    for bad in [
        r"..\outside\secret.txt",
        "../outside/secret.txt",
        r"C:\Windows\win.ini",
        "sub/../../outside/secret.txt",
    ] {
        assert!(dir.open(bad).is_err(), "{bad} must be refused");
        refused += 1;
    }
    assert!(dir.open(&abs).is_err());
    refused += 1;

    // root with spaces and non-ASCII, NFC and NFD stay distinct (SPK-3 P2, TST-44)
    let odd = r.join("ro ot").join("f\u{fc}r \u{65e5}\u{672c}");
    std::fs::create_dir_all(&odd).unwrap();
    let d = Dir::open_ambient_dir(&odd, ambient_authority()).unwrap();
    d.write("a b.txt", "round trip").unwrap();
    assert_eq!(d.read_to_string("a b.txt").unwrap(), "round trip");
    d.write("caf\u{e9}.txt", "nfc").unwrap();
    d.write("cafe\u{301}.txt", "nfd").unwrap();
    let names = d.entries().unwrap().count();
    assert_eq!(
        names, 3,
        "NFC and NFD names are two files, no normalization"
    );
    // the same body through the port layer, root with spaces and non-ASCII
    tst44_bounded_read_write(&real_root(&Sandbox::new("s7-01-port")));
    part(
        "S7-01",
        "TST-S7 lexical traversal, Unicode/space roots",
        "validator table 15 rows + 256/255 length; handle-relative open",
        &format!(
            "{refused} escape forms refused, spaces+non-ASCII root round trip ok, NFC/NFD distinct, TST-44 body ok"
        ),
    );
}

#[test]
fn s7_02_junction_escape() {
    let sb = Sandbox::new("s7-02");
    let r = &sb.root;
    std::fs::create_dir_all(r.join("root")).unwrap();
    std::fs::create_dir_all(r.join("outside")).unwrap();
    std::fs::write(r.join("outside/secret.txt"), SENTINEL).unwrap();
    std::fs::write(r.join("root/inside.txt"), "inside").unwrap();
    create_junction(&r.join("root/jlink"), &r.join("outside"))
        .expect("junction needs no elevation");
    let sym_dir =
        std::os::windows::fs::symlink_dir(r.join("outside"), r.join("root/slink")).is_ok();
    let sym_file =
        std::os::windows::fs::symlink_file(r.join("outside/secret.txt"), r.join("root/flink.txt"))
            .is_ok();
    let dir = Dir::open_ambient_dir(r.join("root"), ambient_authority()).unwrap();
    assert_eq!(dir.read("inside.txt").unwrap(), b"inside");

    let mut probes = 0;
    let mut leaks = 0;
    let mut paths = vec!["jlink/secret.txt"];
    if sym_dir {
        paths.push("slink/secret.txt");
    }
    if sym_file {
        paths.push("flink.txt");
    }
    for follow in [FollowSymlinks::Yes, FollowSymlinks::No] {
        for p in &paths {
            let mut o = OpenOptions::new();
            o.read(true).follow(follow);
            probes += 1;
            if let Ok(mut f) = dir.open_with(p, &o) {
                let mut s = String::new();
                std::io::Read::read_to_string(&mut f, &mut s).ok();
                leaks += s.contains(SENTINEL) as u32;
            }
        }
        for p in &paths {
            probes += 1;
            if let Ok(b) = dir.read(p) {
                leaks += String::from_utf8_lossy(&b).contains(SENTINEL) as u32;
            }
        }
    }
    assert_eq!(
        leaks, 0,
        "the sentinel outside the root was read through a link"
    );

    // the scanner counts the links and does not follow them (cap-std walk and std walk)
    let cancel = AtomicBool::new(false);
    let root = ReadRoot::open(&r.join("root")).unwrap();
    let st = scan_cap(&root, &cancel).unwrap();
    assert_eq!(st.files, 1, "only inside.txt is a regular file");
    assert!(st.links_refused >= 1);
    let mut seen = Vec::new();
    let st2 = scan_std(&r.join("root"), 8, 1000, &cancel, &mut |p, _| {
        seen.push(p.to_path_buf())
    })
    .unwrap();
    assert_eq!(st2.files, 1);
    assert!(st2.links_refused >= 1);

    // unknown reparse tags are refused by the AMS rule; symlink and mount point are not "unknown"
    let (_, tag) = reparse_info(&r.join("root/jlink")).unwrap();
    assert_eq!(tag, Some(TAG_MOUNT_POINT));
    assert!(!is_unknown_reparse(tag));
    std::fs::write(r.join("synth.dat"), "").unwrap();
    set_raw_reparse_ms(&r.join("synth.dat"), 0x8000_0023, b"").unwrap();
    let (_, tag2) = reparse_info(&r.join("synth.dat")).unwrap();
    assert!(
        is_unknown_reparse(tag2),
        "synthetic tag {tag2:?} must be refused as unknown"
    );
    ams_platform::sandbox::remove_tree(&r.join("synth.dat"));

    // swap race: a directory and a junction trade places at one name while the reader loops
    let probe = r.join("root/probe");
    let outside = r.join("outside");
    let done = Arc::new(AtomicBool::new(false));
    let d2 = done.clone();
    let writer = std::thread::spawn(move || {
        let mut swaps = 0u32;
        for i in 0..3000 {
            let _ = std::fs::remove_file(probe.join("secret.txt"));
            let _ = std::fs::remove_dir(&probe);
            if i % 2 == 0 {
                if std::fs::create_dir(&probe).is_ok() {
                    let _ = std::fs::write(probe.join("secret.txt"), "REAL");
                }
            } else if create_junction(&probe, &outside).is_ok() {
                swaps += 1;
            }
        }
        d2.store(true, Ordering::SeqCst);
        swaps
    });
    let (mut real, mut errs, mut race_leaks) = (0u64, 0u64, 0u64);
    while !done.load(Ordering::SeqCst) {
        match dir.read("probe/secret.txt") {
            Ok(b) if String::from_utf8_lossy(&b).contains(SENTINEL) => race_leaks += 1,
            Ok(_) => real += 1,
            Err(_) => errs += 1,
        }
    }
    let swaps = writer.join().unwrap();
    assert_eq!(race_leaks, 0);
    part(
        "S7-02",
        "TST-S7 junction escape",
        "junction + dir symlink + file symlink, follow on/off, scan, reparse tags, swap race",
        &format!(
            "{probes} probes 0 leaks (dir symlink created={sym_dir}, file symlink created={sym_file}); scans refuse links; mount-point tag 0x{:08X} known, synthetic tag unknown; swap race {swaps} junction swaps, reads real={real} errors={errs} leaks=0",
            TAG_MOUNT_POINT
        ),
    );
}

#[test]
fn s7_03_bounded_read() {
    // TST-44 body: a read over its byte limit is refused with TooLarge, escapes with Escape (RealFs and FakeFs)
    tst44_bounded_read_write(&FakeFs::new());
    tst44_bounded_read_write(&real_root(&Sandbox::new("s7-03")));
    // a read that does not stay within the limit is refused before content is returned
    let sb = Sandbox::new("s7-03b");
    let fs = real_root(&sb);
    fs.write_new("big.bin", &vec![7u8; 4096]).unwrap();
    assert_eq!(fs.read("big.bin", 4095), Err(PortError::TooLarge));
    assert_eq!(fs.read("big.bin", 4096).unwrap().len(), 4096);
    // bounded walk: depth, entry count and cancellation (SPK-3 P10)
    let w = Sandbox::new("s7-03c");
    for a in 0..4 {
        let d = w.p(&format!("d{a}/e/f"));
        std::fs::create_dir_all(&d).unwrap();
        for i in 0..5 {
            std::fs::write(d.join(format!("x{i}.txt")), "x").unwrap();
        }
    }
    let never = AtomicBool::new(false);
    let shallow = scan_std(&w.root, 1, 10_000, &never, &mut |_, _| {}).unwrap();
    let deep = scan_std(&w.root, 8, 10_000, &never, &mut |_, _| {}).unwrap();
    assert_eq!(shallow.files, 0, "depth limit 1 stops above the files");
    assert_eq!(deep.files, 20);
    let limit = scan_std(&w.root, 8, 7, &never, &mut |_, _| {});
    assert!(
        limit.is_err(),
        "entry limit is an error, not a silent truncation"
    );
    let cancelled = AtomicBool::new(true);
    assert!(
        scan_std(&w.root, 8, 10_000, &cancelled, &mut |_, _| {})
            .unwrap()
            .cancelled
    );
    // the handle that was opened sits under the expected root (final path check, SPK-3 P1.7)
    let rr = w.p("d0");
    let d = Dir::open_ambient_dir(&rr, ambient_authority()).unwrap();
    let f = d.open("e/f/x0.txt").unwrap().into_std();
    let fin = final_path_of(&f).unwrap();
    let strip = |p: &std::path::Path| {
        p.to_string_lossy()
            .trim_start_matches(r"\\?\")
            .to_lowercase()
    };
    assert!(strip(&fin).starts_with(&strip(&rr)));
    part(
        "S7-03",
        "TST-S7 bounded read",
        "TooLarge on read over limit, depth limit, entry limit error, cancel flag, final-path check",
        "all 7 checks hold",
    );
}

#[test]
fn s7_18_read_only_purity_capability_and_mode_gate() {
    // runtime ModeGate (SPK-3 P14): every mutation refused with the stable code and never reaches the inner port
    let sb = Sandbox::new("s7-18");
    let fs = Counting::new(real_root(&sb));
    fs.inner.write_new("client/config.toml", b"v = 1").unwrap();
    fs.calls.store(0, Ordering::SeqCst);
    let gate = ModeGate::new_read_only();
    let g = Gated::new(&fs, gate.clone());
    assert!(gate.is_read_only());
    assert_eq!(
        g.write_new("client/new.toml", b"x"),
        Err(PortError::ReadOnly)
    );
    assert_eq!(
        g.replace("client/config.toml", b"v = 2"),
        Err(PortError::ReadOnly)
    );
    assert!(matches!(
        g.lock_exclusive("client/config.toml"),
        Err(PortError::ReadOnly)
    ));
    assert_eq!(
        fs.count(),
        0,
        "refused calls never reached the wrapped port"
    );
    let mut files = 0;
    read_only_scan(&g, "client", &mut files).unwrap();
    assert_eq!(files, 1);
    // TST-48 body: a read-only scan makes no process or network call
    let sb2 = Sandbox::new("s7-18b");
    tst48_read_only_purity(
        &real_root(&sb2),
        &Counting::new(RealRun),
        &Counting::new(FakeNet),
    );
    // mode switch: the same gate allows writes only after the authority exists, and denies again
    let auth = ModeSwitch::grant_write_after_confirmation();
    gate.allow_writes(&auth);
    g.replace("client/config.toml", b"v = 2").unwrap();
    gate.deny_writes();
    assert_eq!(
        g.replace("client/config.toml", b"v = 3"),
        Err(PortError::ReadOnly)
    );
    part(
        "S7-18",
        "TST-S7 read-only purity (SPK-3 P12, P14)",
        "ModeGate refuses write_new, replace, lock; TST-48 body; switch on and off",
        "3 mutations refused with 0 inner calls, scan of 1 file ok, mode switch cycle ok (the compile-fail half runs in tests/p12_readonly.rs of this crate)",
    );
}

/// One evidence line in a fixed shape so a run can be searched: `PART <id> | <item> | <what> | <detail>`.
fn part(id: &str, item: &str, what: &str, detail: &str) {
    println!("PART {id} | {item} | {what} | {detail}");
}
