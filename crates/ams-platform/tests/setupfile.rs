//! The real setup file port (AMS-D134, AMS-D135, AMS-D137): the file halves of TST-66 (a bounded read),
//! TST-73 (output rules, atomic write, failure injection) and TST-75 (the source file is read only and a
//! reparse point is refused). Every test works in a sandbox under `%TEMP%` that is removed when the
//! test ends; none touches a real profile, starts a client or opens a window.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::print_stdout,
    clippy::panic
)] // test code

use std::path::{Path, PathBuf};

use ams_core::setup::{
    MAX_BYTES, SecretRef, SetupFile, SetupFilePort, SetupServer, Transport, parse,
};
use ams_platform::fsx::{create_junction, set_raw_reparse_ms};
use ams_platform::sandbox::Sandbox;
use ams_platform::setupfile::{RealSetupFile, SetupWritePoint, validate_output};
use sha2::{Digest, Sha256};

const NAME: &str = "ams-setup.amssetup.json";

fn s(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

fn names(dir: &Path) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    v.sort();
    v
}

fn setup_bytes() -> Vec<u8> {
    SetupFile {
        tool_version: "0.2.0".into(),
        servers: vec![SetupServer {
            name: "alpha".into(),
            transport: Transport::Local,
            enabled: true,
            command: Some("npx".into()),
            args: vec!["-y".into(), "pkg".into()],
            url: None,
            secrets: vec![SecretRef {
                field: "env.KEY".into(),
                ref_name: "KEY_VAR".into(),
            }],
        }],
    }
    .to_bytes()
    .unwrap()
}

fn hash(p: &Path) -> String {
    let d = Sha256::digest(std::fs::read(p).unwrap());
    d.iter().map(|b| format!("{b:02x}")).collect()
}

// ---- TST-73 output: create, refuse, replace ----

#[test]
fn tst73_a_new_file_is_written_whole_and_nothing_else_is_left_in_the_folder() {
    let sb = Sandbox::new("setup-new");
    let port = RealSetupFile::new(Vec::new());
    let bytes = setup_bytes();
    port.write_atomic(&s(&sb.p(NAME)), &bytes, false).unwrap();
    assert_eq!(std::fs::read(sb.p(NAME)).unwrap(), bytes);
    assert_eq!(names(&sb.root), [NAME]);
    // the file reads back through the same port and passes the checks of the format
    let back = port.read_bounded(&s(&sb.p(NAME))).unwrap();
    assert_eq!(parse(&back.bytes).unwrap().file.servers.len(), 1);
}

#[test]
fn tst73_an_existing_file_is_refused_unless_the_overwrite_is_confirmed() {
    let sb = Sandbox::new("setup-exists");
    let port = RealSetupFile::new(Vec::new());
    std::fs::write(sb.p(NAME), b"old bytes").unwrap();
    let err = port
        .write_atomic(&s(&sb.p(NAME)), &setup_bytes(), false)
        .unwrap_err();
    assert_eq!(err.code(), "AMS-SET-007");
    assert_eq!(std::fs::read(sb.p(NAME)).unwrap(), b"old bytes");
    assert_eq!(names(&sb.root), [NAME], "no temporary file after a refusal");
    port.write_atomic(&s(&sb.p(NAME)), &setup_bytes(), true)
        .unwrap();
    assert_eq!(std::fs::read(sb.p(NAME)).unwrap(), setup_bytes());
    assert_eq!(names(&sb.root), [NAME], "no temporary file after a replace");
}

#[test]
fn tst73_a_read_only_existing_file_is_not_replaced_and_stays_intact() {
    let sb = Sandbox::new("setup-readonly");
    let port = RealSetupFile::new(Vec::new());
    std::fs::write(sb.p(NAME), b"old bytes").unwrap();
    let mut perm = std::fs::metadata(sb.p(NAME)).unwrap().permissions();
    perm.set_readonly(true);
    std::fs::set_permissions(sb.p(NAME), perm).unwrap();
    let r = port.write_atomic(&s(&sb.p(NAME)), &setup_bytes(), true);
    assert_eq!(r.unwrap_err().code(), "AMS-SET-009");
    assert_eq!(std::fs::read(sb.p(NAME)).unwrap(), b"old bytes");
    assert_eq!(names(&sb.root), [NAME]);
    // let the sandbox remove it
    let mut perm = std::fs::metadata(sb.p(NAME)).unwrap().permissions();
    #[allow(clippy::permissions_set_readonly_false)]
    perm.set_readonly(false);
    std::fs::set_permissions(sb.p(NAME), perm).unwrap();
}

#[test]
fn tst73_a_failure_at_every_point_leaves_no_partial_file_and_the_old_file_intact() {
    for point in [
        SetupWritePoint::TempCreated,
        SetupWritePoint::TempWritten,
        SetupWritePoint::BeforeReplace,
    ] {
        // a new file
        let sb = Sandbox::new("setup-fail-new");
        let port = RealSetupFile::new(Vec::new()).with_hook(move |p| (p == point).then_some(1117));
        let err = port
            .write_atomic(&s(&sb.p(NAME)), &setup_bytes(), false)
            .unwrap_err();
        assert_eq!(err.code(), "AMS-SET-009", "{point:?}");
        assert!(
            names(&sb.root).is_empty(),
            "{point:?}: nothing left: {:?}",
            names(&sb.root)
        );
        // an existing file with the overwrite confirmed
        let sb = Sandbox::new("setup-fail-old");
        std::fs::write(sb.p(NAME), b"old bytes").unwrap();
        let port = RealSetupFile::new(Vec::new()).with_hook(move |p| (p == point).then_some(1117));
        let err = port
            .write_atomic(&s(&sb.p(NAME)), &setup_bytes(), true)
            .unwrap_err();
        assert_eq!(err.code(), "AMS-SET-009", "{point:?}");
        assert_eq!(
            std::fs::read(sb.p(NAME)).unwrap(),
            b"old bytes",
            "{point:?}"
        );
        assert_eq!(names(&sb.root), [NAME], "{point:?}");
    }
}

#[test]
fn tst73_a_missing_folder_gives_set_009_and_creates_nothing() {
    let sb = Sandbox::new("setup-nofolder");
    let port = RealSetupFile::new(Vec::new());
    let target = sb.p("missing").join(NAME);
    assert_eq!(
        port.write_atomic(&s(&target), &setup_bytes(), false)
            .unwrap_err()
            .code(),
        "AMS-SET-009"
    );
    assert!(names(&sb.root).is_empty());
}

#[test]
fn tst73_a_folder_or_a_link_at_the_output_path_is_refused() {
    let sb = Sandbox::new("setup-dir");
    let port = RealSetupFile::new(Vec::new());
    std::fs::create_dir(sb.p(NAME)).unwrap();
    assert_eq!(
        port.write_atomic(&s(&sb.p(NAME)), &setup_bytes(), true)
            .unwrap_err()
            .code(),
        "AMS-SET-008"
    );
    // a folder link above the output path
    std::fs::create_dir_all(sb.p("outside")).unwrap();
    create_junction(&sb.p("linked"), &sb.p("outside")).unwrap();
    let r = port.write_atomic(&s(&sb.p("linked").join(NAME)), &setup_bytes(), false);
    assert_eq!(r.unwrap_err().code(), "AMS-SET-008");
    assert!(
        names(&sb.p("outside")).is_empty(),
        "nothing was written through the link"
    );
}

// ---- TST-73 path rules ----

#[test]
fn tst73_the_path_rules_refuse_with_set_008_and_write_no_file() {
    let sb = Sandbox::new("setup-paths");
    let client = sb.p("clientdata");
    std::fs::create_dir_all(&client).unwrap();
    let port = RealSetupFile::new(vec![client.clone()]);
    let root = s(&sb.root);
    let cases: Vec<(&str, String)> = vec![
        ("relative", NAME.to_owned()),
        ("relative with a folder", format!(r"sub\{NAME}")),
        ("empty", String::new()),
        ("blank", "   ".to_owned()),
        ("wrong extension", format!(r"{root}\ams-setup.json")),
        ("half extension", format!(r"{root}\ams-setup.amssetup")),
        (
            "extension then more",
            format!(r"{root}\ams-setup.amssetup.json.txt"),
        ),
        ("only the extension", format!(r"{root}\.amssetup.json")),
        ("parent component", format!(r"{root}\sub\..\{NAME}")),
        ("stream separator", format!(r"{root}\{NAME}:stream")),
        ("reserved character", format!(r"{root}\a?b.amssetup.json")),
        ("reserved name", format!(r"{root}\CON.amssetup.json")),
        ("reserved name lower", format!(r"{root}\nul.amssetup.json")),
        ("reserved folder", format!(r"{root}\AUX\{NAME}")),
        ("trailing dot in a folder", format!(r"{root}\dir.\{NAME}")),
        (
            "short name alias as the file",
            format!(r"{root}\SETUP~1.amssetup.json"),
        ),
        ("drive only", r"C:\".to_owned()),
        ("client folder", s(&client.join(NAME))),
        (
            "below the client folder",
            s(&client.join("deeper").join(NAME)),
        ),
        (
            "client folder in other case",
            s(&PathBuf::from(s(&client).to_uppercase()).join(NAME)),
        ),
        (
            "client folder with forward slashes",
            format!("{}/{NAME}", s(&client).replace('\\', "/")),
        ),
    ];
    for (what, path) in cases {
        let r = port.write_atomic(&path, &setup_bytes(), false);
        assert_eq!(r.unwrap_err().code(), "AMS-SET-008", "{what}");
    }
    assert_eq!(names(&sb.root), ["clientdata"]);
    assert!(names(&client).is_empty());
}

#[test]
fn tst73_ordinary_paths_pass_the_validator() {
    let forbidden = vec![PathBuf::from(r"C:\Users\x\.kiro")];
    for ok in [
        r"C:\work\ams-setup.amssetup.json",
        "C:/work/ams-setup.amssetup.json",
        r"d:\a b\c d\Setup.AMSSETUP.JSON",
        r"C:\Users\SAMPLE~1\Documents\x.amssetup.json",
        r"\\?\C:\work\x.amssetup.json",
        r"C:\Users\x\.kiro-other\x.amssetup.json",
    ] {
        assert!(validate_output(ok, &forbidden).is_ok(), "{ok}");
    }
    let cleaned = validate_output("c:/work//sub/./x.amssetup.json", &forbidden).unwrap();
    assert_eq!(cleaned, PathBuf::from(r"C:\work\sub\x.amssetup.json"));
    // the same folder is refused as the forbidden one and as a child, not as a sibling that shares a prefix
    assert!(validate_output(r"C:\Users\x\.kiro\x.amssetup.json", &forbidden).is_err());
    assert!(validate_output(r"C:\USERS\X\.KIRO\a\b\x.amssetup.json", &forbidden).is_err());
}

// ---- TST-66 and TST-75: the read ----

#[test]
fn tst66_the_read_hands_out_at_most_one_byte_past_the_limit() {
    let sb = Sandbox::new("setup-bound");
    let port = RealSetupFile::new(Vec::new());
    std::fs::write(sb.p("exact.amssetup.json"), vec![b'x'; MAX_BYTES]).unwrap();
    std::fs::write(sb.p("over.amssetup.json"), vec![b'x'; MAX_BYTES + 1]).unwrap();
    std::fs::write(sb.p("huge.amssetup.json"), vec![b'x'; 3_000_000]).unwrap();
    assert_eq!(
        port.read_bounded(&s(&sb.p("exact.amssetup.json")))
            .unwrap()
            .bytes
            .len(),
        MAX_BYTES
    );
    assert_eq!(
        port.read_bounded(&s(&sb.p("over.amssetup.json")))
            .unwrap()
            .bytes
            .len(),
        MAX_BYTES + 1
    );
    let huge = port.read_bounded(&s(&sb.p("huge.amssetup.json"))).unwrap();
    assert_eq!(
        huge.bytes.len(),
        MAX_BYTES + 1,
        "read to the limit and no further"
    );
    assert_eq!(parse(&huge.bytes).unwrap_err().code(), "AMS-SET-003");
}

#[test]
fn tst75_a_read_changes_nothing_and_writes_nothing_beside_the_file() {
    let sb = Sandbox::new("setup-readonly-source");
    let port = RealSetupFile::new(Vec::new());
    let p = sb.p(NAME);
    std::fs::write(&p, setup_bytes()).unwrap();
    let before_hash = hash(&p);
    let before_time = std::fs::metadata(&p).unwrap().modified().unwrap();
    for _ in 0..3 {
        let r = port.read_bounded(&s(&p)).unwrap();
        assert_eq!(r.bytes, setup_bytes());
    }
    assert_eq!(hash(&p), before_hash);
    assert_eq!(
        std::fs::metadata(&p).unwrap().modified().unwrap(),
        before_time
    );
    assert_eq!(names(&sb.root), [NAME]);
}

#[test]
fn tst75_a_missing_file_a_folder_and_a_relative_path_give_set_010() {
    let sb = Sandbox::new("setup-read-bad");
    let port = RealSetupFile::new(Vec::new());
    std::fs::create_dir(sb.p("folder.amssetup.json")).unwrap();
    for path in [
        s(&sb.p("missing.amssetup.json")),
        s(&sb.p("folder.amssetup.json")),
        NAME.to_owned(),
        String::new(),
        s(&sb.p("a\\..\\x")),
    ] {
        assert_eq!(
            port.read_bounded(&path).unwrap_err().code(),
            "AMS-SET-010",
            "{path}"
        );
    }
}

#[test]
fn tst75_a_reparse_point_is_refused_with_set_010() {
    let sb = Sandbox::new("setup-reparse");
    let port = RealSetupFile::new(Vec::new());
    // a file under a folder link: the file itself is plain, the way to it is a link
    std::fs::create_dir_all(sb.p("outside")).unwrap();
    std::fs::write(sb.p("outside").join(NAME), setup_bytes()).unwrap();
    create_junction(&sb.p("linked"), &sb.p("outside")).unwrap();
    assert!(
        port.read_bounded(&s(&sb.p("outside").join(NAME))).is_ok(),
        "positive control: the real path reads"
    );
    assert_eq!(
        port.read_bounded(&s(&sb.p("linked").join(NAME)))
            .unwrap_err()
            .code(),
        "AMS-SET-010"
    );
    // a file that is itself a reparse point (a cloud-style tag on an empty file)
    std::fs::write(sb.p("tagged.amssetup.json"), b"").unwrap();
    if set_raw_reparse_ms(&sb.p("tagged.amssetup.json"), 0x9000_001A, &[0u8; 4]).is_ok() {
        assert_eq!(
            port.read_bounded(&s(&sb.p("tagged.amssetup.json")))
                .unwrap_err()
                .code(),
            "AMS-SET-010"
        );
    }
    // a file symlink, when the host lets a test create one
    if std::os::windows::fs::symlink_file(sb.p("outside").join(NAME), sb.p("sym.amssetup.json"))
        .is_ok()
    {
        assert_eq!(
            port.read_bounded(&s(&sb.p("sym.amssetup.json")))
                .unwrap_err()
                .code(),
            "AMS-SET-010"
        );
    }
}

#[test]
fn the_export_to_file_to_import_path_keeps_the_bytes() {
    let sb = Sandbox::new("setup-roundtrip");
    let port = RealSetupFile::new(Vec::new());
    let bytes = setup_bytes();
    port.write_atomic(&s(&sb.p(NAME)), &bytes, false).unwrap();
    let parsed = parse(&port.read_bounded(&s(&sb.p(NAME))).unwrap().bytes).unwrap();
    assert_eq!(parsed.source_hash, {
        let d = Sha256::digest(&bytes);
        d.iter().map(|b| format!("{b:02x}")).collect::<String>()
    });
    assert_eq!(parsed.file.servers[0].secrets[0].ref_name, "KEY_VAR");
    // a file changed on disk after the read is seen by a second read (the service compares the hashes)
    std::fs::write(sb.p(NAME), b"changed").unwrap();
    let again = port.read_bounded(&s(&sb.p(NAME))).unwrap();
    assert_ne!(again.bytes, bytes);
}
