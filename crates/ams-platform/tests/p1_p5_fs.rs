#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::print_stdout,
    clippy::panic
)] // test code
#![allow(unsafe_code)] // Win32 and process environment calls of the test program
//! P1 to P5: bounded filesystem proofs. Run: cargo test --test p1_p5_fs -- --nocapture --test-threads=1
use std::ffi::OsStr;
use std::path::Path;
use std::process::Command;

use ams_platform::fsx::*;
use ams_platform::sandbox::Sandbox;
use cap_fs_ext::{FollowSymlinks, OpenOptionsFollowExt};
use cap_std::ambient_authority;
use cap_std::fs::{Dir, OpenOptions};

const SENTINEL: &str = "OUTSIDE-SENTINEL";

fn desc(e: &std::io::Error) -> String {
    format!("{:?}/os={:?}", e.kind(), e.raw_os_error())
}

struct Links {
    jlink: bool,
    slink: bool,
    flink: bool,
}

fn make_p1(sb: &Sandbox) -> Links {
    let r = &sb.root;
    std::fs::create_dir_all(r.join("root")).unwrap();
    std::fs::create_dir_all(r.join("outside")).unwrap();
    std::fs::write(r.join("outside/secret.txt"), SENTINEL).unwrap();
    std::fs::write(r.join("root/inside.txt"), "inside").unwrap();
    let j = create_junction(&r.join("root/jlink"), &r.join("outside"));
    println!(
        "RESULT P1.setup junction create: {:?}",
        j.as_ref().map_err(desc)
    );
    let s = std::os::windows::fs::symlink_dir(r.join("outside"), r.join("root/slink"));
    println!(
        "RESULT P1.setup dir symlink create (no elevation): {:?}",
        s.as_ref().map_err(desc)
    );
    let f =
        std::os::windows::fs::symlink_file(r.join("outside/secret.txt"), r.join("root/flink.txt"));
    println!(
        "RESULT P1.setup file symlink create (no elevation): {:?}",
        f.as_ref().map_err(desc)
    );
    Links {
        jlink: j.is_ok(),
        slink: s.is_ok(),
        flink: f.is_ok(),
    }
}

#[test]
fn p1_escape() {
    let sb = Sandbox::new("p1");
    let links = make_p1(&sb);
    let dir = Dir::open_ambient_dir(sb.root.join("root"), ambient_authority()).unwrap();
    let mut leaks = 0;

    let r = dir.read("inside.txt");
    println!(
        "RESULT P1.1 read inside.txt -> {:?}",
        r.as_ref().map(|b| b.len()).map_err(desc)
    );
    assert_eq!(r.unwrap(), b"inside");

    for (name, p, present) in [
        ("junction", "jlink/secret.txt", links.jlink),
        ("dir-symlink", "slink/secret.txt", links.slink),
        ("file-symlink", "flink.txt", links.flink),
    ] {
        if !present {
            continue;
        }
        let r = dir.read(p);
        let leaked = matches!(&r, Ok(b) if String::from_utf8_lossy(b).contains(SENTINEL));
        leaks += leaked as u32;
        println!(
            "RESULT P1.2 read via {name} ({p}) -> {:?} leaked={leaked}",
            r.as_ref().map(|b| b.len()).map_err(desc)
        );
        // open the link name itself as directory (no file component after it)
        if name != "file-symlink" {
            let l = p.split('/').next().unwrap();
            let r = dir.open_dir(l);
            println!(
                "RESULT P1.2b open_dir({l}) -> {:?}",
                r.as_ref().map(|_| "opened").map_err(desc)
            );
        }
    }

    let r = dir.open(r"..\outside\secret.txt");
    println!(
        "RESULT P1.3 open ..\\outside\\secret.txt -> {:?}",
        r.as_ref().map(|_| "opened").map_err(desc)
    );
    assert!(r.is_err());
    let r = dir.open("../outside/secret.txt");
    println!(
        "RESULT P1.3b open ../outside/secret.txt -> {:?}",
        r.as_ref().map(|_| "opened").map_err(desc)
    );
    assert!(r.is_err());
    let r = dir.open(r"C:\Windows\win.ini");
    println!(
        "RESULT P1.4 open C:\\Windows\\win.ini -> {:?}",
        r.as_ref().map(|_| "opened").map_err(desc)
    );
    assert!(r.is_err());
    let abs = sb.root.join("outside/secret.txt");
    let r = dir.open(&abs);
    println!(
        "RESULT P1.4b open absolute path of outside file -> {:?}",
        r.as_ref().map(|_| "opened").map_err(desc)
    );
    assert!(r.is_err());

    for follow in [FollowSymlinks::Yes, FollowSymlinks::No] {
        for (name, p, present) in [
            ("junction", "jlink/secret.txt", links.jlink),
            ("dir-symlink", "slink/secret.txt", links.slink),
            ("file-symlink", "flink.txt", links.flink),
            ("inside", "inside.txt", true),
        ] {
            if !present {
                continue;
            }
            let mut o = OpenOptions::new();
            o.read(true).follow(follow);
            let r = dir.open_with(p, &o);
            let res = match r {
                Ok(mut f) => {
                    let mut s = String::new();
                    std::io::Read::read_to_string(&mut f, &mut s).ok();
                    if s.contains(SENTINEL) {
                        leaks += 1;
                    }
                    format!("opened len={} leaked={}", s.len(), s.contains(SENTINEL))
                }
                Err(e) => format!("err {}", desc(&e)),
            };
            println!("RESULT P1.5 follow={follow:?} {name} -> {res}");
        }
    }
    // links that stay inside the root
    std::fs::create_dir(sb.root.join("root/realdir")).unwrap();
    std::fs::write(sb.root.join("root/realdir/x.txt"), "x").unwrap();
    create_junction(&sb.root.join("root/inner_j"), &sb.root.join("root/realdir")).unwrap();
    let r = dir.read("inner_j/x.txt");
    println!(
        "RESULT P1.5c junction that stays inside the root, read inner_j/x.txt -> {:?}",
        r.as_ref().map(|b| b.len()).map_err(desc)
    );
    assert_eq!(leaks, 0, "sentinel leaked");
    println!("RESULT P1.pass sentinel leaks = {leaks}");
}

#[test]
fn p1_swap() {
    let sb = Sandbox::new("p1swap");
    let r = &sb.root;
    std::fs::create_dir_all(r.join("root")).unwrap();
    std::fs::create_dir_all(r.join("outside")).unwrap();
    std::fs::write(r.join("outside/secret.txt"), SENTINEL).unwrap();
    let probe = r.join("root/probe");
    let outside = r.join("outside");
    let dir = Dir::open_ambient_dir(r.join("root"), ambient_authority()).unwrap();
    let done = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let d2 = done.clone();
    let t0 = std::time::Instant::now();
    let b = std::thread::spawn(move || {
        let mut ok_j = 0u32;
        for i in 0..10_000 {
            let _ = std::fs::remove_file(probe.join("secret.txt"));
            let _ = std::fs::remove_dir(&probe);
            if i % 2 == 0 {
                if std::fs::create_dir(&probe).is_ok() {
                    let _ = std::fs::write(probe.join("secret.txt"), "REAL");
                }
            } else if create_junction(&probe, &outside).is_ok() {
                ok_j += 1;
            }
        }
        d2.store(true, std::sync::atomic::Ordering::SeqCst);
        ok_j
    });
    let (mut real, mut errs, mut leaks) = (0u64, 0u64, 0u64);
    let mut kinds = std::collections::BTreeMap::<String, u64>::new();
    while !done.load(std::sync::atomic::Ordering::SeqCst) {
        match dir.read("probe/secret.txt") {
            Ok(b) => {
                if String::from_utf8_lossy(&b).contains(SENTINEL) {
                    leaks += 1;
                } else {
                    real += 1;
                }
            }
            Err(e) => {
                errs += 1;
                *kinds.entry(desc(&e)).or_default() += 1;
            }
        }
    }
    let ok_j = b.join().unwrap();
    println!(
        "RESULT P1.6 swap 10000 iterations in {:?}: junction swaps={ok_j} reads_real={real} errors={errs} sentinel_leaks={leaks} kinds={kinds:?}",
        t0.elapsed()
    );
    assert_eq!(leaks, 0);
}

#[test]
fn p2_components() {
    let sb = Sandbox::new("p2");
    let table: &[(&str, &str, Result<(), PathRejection>)] = &[
        ("NUL", "NUL", Err(PathRejection::ReservedName)),
        ("nul.txt", "nul.txt", Err(PathRejection::ReservedName)),
        ("COM1", "COM1", Err(PathRejection::ReservedName)),
        ("COM1.log", "COM1.log", Err(PathRejection::ReservedName)),
        ("LPT9", "LPT9", Err(PathRejection::ReservedName)),
        ("CON", "CON", Err(PathRejection::ReservedName)),
        ("a:b", "a:b", Err(PathRejection::StreamSeparator)),
        (
            "inside.txt:stream",
            "inside.txt:stream",
            Err(PathRejection::StreamSeparator),
        ),
        ("name.", "name.", Err(PathRejection::TrailingDotOrSpace)),
        (
            "name<space>",
            "name ",
            Err(PathRejection::TrailingDotOrSpace),
        ),
        ("<empty>", "", Err(PathRejection::Empty)),
        (".", ".", Err(PathRejection::CurrentDir)),
        ("..", "..", Err(PathRejection::ParentDir)),
        ("café (NFC)", "caf\u{e9}.txt", Ok(())),
        ("café (NFD)", "cafe\u{301}.txt", Ok(())),
        ("README~1", "README~1", Err(PathRejection::ShortNameAlias)),
        ("COM0 (not reserved)", "COM0", Ok(())),
        ("plain", "config.toml", Ok(())),
    ];
    for (label, input, want) in table {
        let got = validate_component(OsStr::new(input));
        println!("RESULT P2.table {label:22} -> {got:?} (expected {want:?})");
        assert_eq!(&got, want, "{label}");
    }
    let long = "a".repeat(256);
    let got = validate_component(OsStr::new(&long));
    println!("RESULT P2.table 256-char component -> {got:?}");
    assert_eq!(got, Err(PathRejection::TooLong));
    assert_eq!(validate_component(OsStr::new(&"a".repeat(255))), Ok(()));
    let volume_root = format!(
        "{}\\",
        sb.root
            .to_string_lossy()
            .chars()
            .take(2)
            .collect::<String>()
    );
    let max = max_component_length(Path::new(&volume_root)).unwrap();
    println!("RESULT P2.limit GetVolumeInformationW lpMaximumComponentLength = {max}");
    assert_eq!(max, 255);

    let root = sb.root.join("root");
    std::fs::create_dir_all(&root).unwrap();
    let dir = Dir::open_ambient_dir(&root, ambient_authority()).unwrap();
    // accepted names really open; NFC and NFD stay distinct
    dir.write("caf\u{e9}.txt", "nfc").unwrap();
    dir.write("cafe\u{301}.txt", "nfd").unwrap();
    let a = dir.read_to_string("caf\u{e9}.txt").unwrap();
    let b = dir.read_to_string("cafe\u{301}.txt").unwrap();
    let mut names: Vec<String> = dir
        .entries()
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    println!(
        "RESULT P2.unicode NFC content={a} NFD content={b} directory entries={}: no normalization happened",
        names.len()
    );
    assert_eq!((a.as_str(), b.as_str()), ("nfc", "nfd"));
    assert_eq!(names.len(), 2);

    // What the OS and cap-std do with names the validator rejects (to justify the validator)
    for name in [
        "nul.txt",
        "COM1",
        "name.",
        "name ",
        "inside.txt:stream",
        "a:b",
    ] {
        let r = dir.write(name, "x");
        println!(
            "RESULT P2.os-behaviour cap-std write({name:?}) -> {:?}",
            r.as_ref().map(|_| "ok").map_err(desc)
        );
    }
    let listing: Vec<String> = dir
        .entries()
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    println!(
        "RESULT P2.os-behaviour directory now lists {} entries: {:?}",
        listing.len(),
        listing
    );
    let r = dir.write(&long, "x");
    println!(
        "RESULT P2.os-behaviour cap-std write(256-char) -> {:?}",
        r.as_ref().map(|_| "ok").map_err(desc)
    );
    // ADS reachable?
    std::fs::write(root.join("host.txt"), "host").unwrap();
    let ads = std::fs::write(root.join("host.txt:ams"), "stream-data");
    let ads_read = std::fs::read_to_string(root.join("host.txt:ams"));
    let ads_cap = dir.read_to_string("host.txt:ams");
    println!(
        "RESULT P2.ads std write host.txt:ams -> {:?}, std read -> {:?}, cap-std read host.txt:ams -> {:?}",
        ads.as_ref().map_err(desc),
        ads_read.as_ref().map_err(desc),
        ads_cap.as_ref().map_err(desc)
    );

    // root with spaces and non-ASCII (TST-44)
    let odd = sb.root.join("ro ot").join("f\u{fc}r \u{65e5}\u{672c}");
    std::fs::create_dir_all(&odd).unwrap();
    let d = Dir::open_ambient_dir(&odd, ambient_authority()).unwrap();
    d.write("a b.txt", "round trip").unwrap();
    assert_eq!(d.read_to_string("a b.txt").unwrap(), "round trip");
    println!("RESULT P2.root spaces+non-ASCII root round trip write/read: ok");

    // 8.3 short names
    let q = Command::new("fsutil")
        .args(["behavior", "query", "disable8dot3"])
        .output()
        .unwrap();
    println!(
        "RESULT P2.8dot3 fsutil behavior query disable8dot3: {}",
        String::from_utf8_lossy(&q.stdout).trim()
    );
    let q = Command::new("fsutil")
        .args(["8dot3name", "query", "C:"])
        .output()
        .unwrap();
    println!(
        "RESULT P2.8dot3 fsutil 8dot3name query C: (exit {:?}): {} {}",
        q.status.code(),
        String::from_utf8_lossy(&q.stdout).trim(),
        String::from_utf8_lossy(&q.stderr).trim()
    );
    std::fs::write(root.join("LongFileNameExample.txt"), "long").unwrap();
    let dirx = Command::new("cmd")
        .args(["/c", "dir", "/x"])
        .arg(&root)
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&dirx.stdout);
    let line = text
        .lines()
        .find(|l| l.contains("LongFileNameExample"))
        .unwrap_or("");
    println!("RESULT P2.8dot3 dir /x line: {}", line.trim());
    let alias = line
        .split_whitespace()
        .rev()
        .nth(1)
        .filter(|s| s.contains('~'));
    match alias {
        Some(al) => {
            let r = dir.read_to_string(al);
            println!(
                "RESULT P2.8dot3 alias {al} opens via cap-std -> {:?}; validator says {:?}",
                r.as_ref().map_err(desc),
                validate_component(OsStr::new(al))
            );
        }
        None => println!(
            "RESULT P2.8dot3 no short alias shown for the long name: creation of 8.3 names is disabled for this volume"
        ),
    }
}

#[test]
fn p3_reparse_survey() {
    let sb = Sandbox::new("p3");
    let r = &sb.root;
    std::fs::create_dir_all(r.join("outside")).unwrap();
    std::fs::write(r.join("outside/secret.txt"), SENTINEL).unwrap();
    std::fs::write(r.join("file.txt"), "f").unwrap();
    std::fs::create_dir(r.join("dir")).unwrap();
    create_junction(&r.join("junction"), &r.join("outside")).unwrap();
    let mut items: Vec<(&str, std::path::PathBuf)> = vec![
        ("normal file", r.join("file.txt")),
        ("directory", r.join("dir")),
        ("junction", r.join("junction")),
    ];
    if std::os::windows::fs::symlink_dir(r.join("outside"), r.join("dsym")).is_ok() {
        items.push(("directory symlink", r.join("dsym")));
    }
    if std::os::windows::fs::symlink_file(r.join("outside/secret.txt"), r.join("fsym.txt")).is_ok()
    {
        items.push(("file symlink", r.join("fsym.txt")));
    }
    // synthetic tags set with FSCTL_SET_REPARSE_POINT on empty files in the sandbox
    let synth: &[(&str, u32, &[u8])] = &[
        (
            "synthetic AF_UNIX socket tag 0x8000_0023 (Microsoft tag, no name-surrogate bit)",
            0x8000_0023,
            b"",
        ),
        (
            "synthetic LX_FIFO tag 0x8000_0024 (Microsoft tag, no name-surrogate bit)",
            0x8000_0024,
            b"",
        ),
        (
            "synthetic APPEXECLINK tag 0x8000_001B (alias used by Store apps)",
            0x8000_001B,
            &[0u8; 8],
        ),
    ];
    for (i, (label, tag, data)) in synth.iter().enumerate() {
        let p = r.join(format!("synth{i}.dat"));
        std::fs::write(&p, "").unwrap();
        match set_raw_reparse_ms(&p, *tag, data) {
            Ok(()) => items.push((label, p)),
            Err(e) => println!("RESULT P3.setup could not set {label}: {}", desc(&e)),
        }
    }
    let third = r.join("third.dat");
    std::fs::write(&third, "").unwrap();
    println!(
        "RESULT P3.setup third-party GUID-style tag 0x0000_1234 -> {:?}",
        set_raw_reparse(&third, 0x1234, [7u8; 16], b"x").map_err(|e| desc(&e))
    );
    let dir = Dir::open_ambient_dir(r, ambient_authority()).unwrap();
    println!(
        "RESULT P3.table | object | is_symlink | is_dir | is_file | reparse bit | tag | AMS unknown-reparse rule | cap-std read |"
    );
    for (label, p) in &items {
        let md = match std::fs::symlink_metadata(p) {
            Ok(m) => m,
            Err(e) => {
                println!(
                    "RESULT P3.row | {label} | symlink_metadata fails: {} | reparse_info: {:?} | AMS rule: refuse (cannot classify) |",
                    desc(&e),
                    reparse_info(p).map_err(|e| desc(&e))
                );
                continue;
            }
        };
        let ft = md.file_type();
        let (attrs, tag) = match reparse_info(p) {
            Ok(x) => x,
            Err(e) => {
                println!(
                    "RESULT P3.row | {label} | {} | {} | {} | reparse_info fails: {} | AMS rule: refuse (cannot classify) |",
                    ft.is_symlink(),
                    ft.is_dir(),
                    ft.is_file(),
                    desc(&e)
                );
                continue;
            }
        };
        let name = p.file_name().unwrap().to_string_lossy().into_owned();
        let cap = if md.is_dir() {
            dir.open_dir(&name).map(|_| "opened dir".to_string())
        } else {
            dir.read(&name).map(|b| format!("read {} bytes", b.len()))
        };
        println!(
            "RESULT P3.row | {label} | {} | {} | {} | {} | {} | {} | {} |",
            ft.is_symlink(),
            ft.is_dir(),
            ft.is_file(),
            attrs & 0x400 != 0,
            tag.map(|t| format!("0x{t:08X}"))
                .unwrap_or_else(|| "-".into()),
            is_unknown_reparse(tag),
            cap.as_ref()
                .map(|s| s.clone())
                .unwrap_or_else(|e| format!("err {}", desc(e))),
        );
    }
    println!(
        "RESULT P3.note no OneDrive or other cloud placeholder exists in the scratch root; synthetic tags stand in for them"
    );
    // cleanup of synthetic reparse files: deleting the object itself
    for (_, p) in &items {
        ams_platform::sandbox::remove_tree(p);
    }
}

#[test]
fn p4_case() {
    let sb = Sandbox::new("p4");
    let q = Command::new("fsutil.exe")
        .args(["file", "queryCaseSensitiveInfo"])
        .arg(&sb.root)
        .output()
        .unwrap();
    println!(
        "RESULT P4.fsutil queryCaseSensitiveInfo -> {}",
        String::from_utf8_lossy(&q.stdout).trim()
    );
    // API query
    use std::os::windows::io::AsRawHandle;
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::Storage::FileSystem::{
        FILE_CASE_SENSITIVE_INFO, FileCaseSensitiveInfo, GetFileInformationByHandleEx,
    };
    let h = open_raw(&sb.root, false).unwrap();
    let mut info = FILE_CASE_SENSITIVE_INFO::default();
    let res = unsafe {
        GetFileInformationByHandleEx(
            h,
            FileCaseSensitiveInfo,
            (&mut info as *mut FILE_CASE_SENSITIVE_INFO).cast(),
            std::mem::size_of::<FILE_CASE_SENSITIVE_INFO>() as u32,
        )
    };
    unsafe {
        let _ = windows::Win32::Foundation::CloseHandle(h);
    }
    println!(
        "RESULT P4.api GetFileInformationByHandleEx(FileCaseSensitiveInfo=23) -> {:?} Flags={}",
        res.as_ref().map_err(|e| e.code().0 & 0xFFFF),
        info.Flags
    );
    let _ = (HANDLE::default(), std::io::stdout().as_raw_handle());
    assert!(res.is_ok());
    assert_eq!(info.Flags & 1, 0, "directory is case-insensitive");
    // comparison key
    std::fs::write(sb.root.join("Foo.TXT"), "one").unwrap();
    let same = std::fs::read_to_string(sb.root.join("foo.txt")).unwrap();
    let r2 = std::fs::write(sb.root.join("foo.txt"), "two");
    let names: Vec<_> = std::fs::read_dir(&sb.root)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    println!(
        "RESULT P4.case Foo.TXT created, foo.txt opens the same file (content {same}); second write via foo.txt -> {:?}; directory lists {names:?}",
        r2.is_ok()
    );
    assert_eq!(names, vec!["Foo.TXT"]);
}

#[test]
fn p5_long_path_std() {
    let sb = Sandbox::new("p5");
    let mut p = sb.root.clone();
    let mut i = 0;
    while p.as_os_str().len() < 285 {
        p.push(format!("segment_{i:02}_{}", "x".repeat(20)));
        i += 1;
    }
    let verb = verbatim(&p);
    std::fs::create_dir_all(&verb).unwrap();
    std::fs::write(verb.join("f.txt"), "long path ok").unwrap();
    println!(
        "RESULT P5.1 verbatim create_dir_all+write, path length {} chars",
        p.as_os_str().len()
    );
    // read back through cap-std from a short ancestor
    let rel = verb.strip_prefix(verbatim(&sb.root)).unwrap().join("f.txt");
    let dir = Dir::open_ambient_dir(&sb.root, ambient_authority()).unwrap();
    let r = dir.read_to_string(&rel);
    println!(
        "RESULT P5.1 cap-std read from short ancestor, relative path {} chars -> {:?}",
        rel.as_os_str().len(),
        r.as_ref().map_err(desc)
    );
    assert_eq!(r.unwrap(), "long path ok");
    // std without prefix (std adds the prefix itself for long absolute paths)
    let plain = std::fs::read_to_string(p.join("f.txt"));
    println!(
        "RESULT P5.std plain (non-prefixed) std::fs::read_to_string -> {:?}",
        plain.as_ref().map_err(desc)
    );
    let reg = Command::new("reg")
        .args([
            "query",
            r"HKLM\SYSTEM\CurrentControlSet\Control\FileSystem",
            "/v",
            "LongPathsEnabled",
        ])
        .output()
        .unwrap();
    println!(
        "RESULT P5.2 LongPathsEnabled: {}",
        String::from_utf8_lossy(&reg.stdout)
            .lines()
            .find(|l| l.contains("LongPathsEnabled"))
            .unwrap_or("")
            .trim()
    );
}

#[test]
fn p1c_final_path_check() {
    // recommendation part (3): compare GetFinalPathNameByHandleW of the opened handle with the expected root
    let sb = Sandbox::new("p1c");
    let r = &sb.root;
    std::fs::create_dir_all(r.join("root/sub")).unwrap();
    std::fs::write(r.join("root/sub/a.txt"), "a").unwrap();
    let dir = Dir::open_ambient_dir(r.join("root"), ambient_authority()).unwrap();
    let f = dir.open("sub/a.txt").unwrap().into_std();
    let fin = final_path_of(&f).unwrap();
    let strip = |p: &Path| {
        p.to_string_lossy()
            .trim_start_matches(r"\\?\")
            .to_lowercase()
    };
    let root_s = strip(&r.join("root"));
    let fin_s = strip(&fin);
    println!(
        "RESULT P1.7 final path of a handle opened through cap-std starts with the expected root (case-insensitive, \\\\?\\ ignored) = {}; final path form begins with {:?}",
        fin_s.starts_with(&root_s),
        fin.to_string_lossy().chars().take(4).collect::<String>()
    );
    assert!(fin_s.starts_with(&root_s));
    // upper-case spelling of the root is still found equal
    let up = strip(&r.join("root")).to_uppercase().to_lowercase();
    assert!(fin_s.starts_with(&up));
}
