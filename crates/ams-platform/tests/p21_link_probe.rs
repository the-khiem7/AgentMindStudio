//! P21: the real `LinkPort` (AMS-D38, TST-40), the real `MetadataProbe` and the long-path
//! resolver (rule T9), against sandboxes under `%TEMP%`. Nothing here touches a real profile.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)] // test code
use ams_core::link::{LinkPort, NodeKind};
use ams_core::ports::{FsPort, PortError};
use ams_platform::fsx::create_junction;
use ams_platform::ports::RealFs;
use ams_platform::probe::{RealProbe, file_version_of, long_path, long_path_prefix};
use ams_platform::sandbox::Sandbox;
use ams_registry::detect::MetadataProbe;

/// A folder link (junction) to a folder with a file, and the real file system opened on the root.
fn with_junction(tag: &str) -> (Sandbox, RealFs) {
    let sb = Sandbox::new(tag);
    std::fs::create_dir_all(sb.p("root/plain")).unwrap();
    std::fs::write(sb.p("root/plain/a.txt"), "plain").unwrap();
    std::fs::create_dir_all(sb.p("outside/skill-a")).unwrap();
    std::fs::write(sb.p("outside/skill-a/SKILL.md"), "linked skill").unwrap();
    std::fs::write(sb.p("outside/file.txt"), "linked file").unwrap();
    create_junction(&sb.p("root/linked"), &sb.p("outside")).unwrap();
    let fs = RealFs::open(&sb.p("root")).unwrap();
    (sb, fs)
}

#[test]
fn node_kinds_are_decided_without_following() {
    let (_sb, fs) = with_junction("p21-kinds");
    assert_eq!(fs.node_kind("").unwrap(), NodeKind::Dir);
    assert_eq!(fs.node_kind("plain").unwrap(), NodeKind::Dir);
    assert_eq!(fs.node_kind("plain/a.txt").unwrap(), NodeKind::File);
    assert_eq!(
        fs.node_kind("plain/missing.txt").unwrap(),
        NodeKind::Missing
    );
    assert_eq!(fs.node_kind("missing/deeper/x").unwrap(), NodeKind::Missing);
    // a file used as a folder is a missing path, not an error
    assert_eq!(fs.node_kind("plain/a.txt/x").unwrap(), NodeKind::Missing);
    // the link itself and everything below it is a link
    assert_eq!(fs.node_kind("linked").unwrap(), NodeKind::Link);
    assert_eq!(fs.node_kind("linked/skill-a").unwrap(), NodeKind::Link);
    assert_eq!(
        fs.node_kind("linked/skill-a/SKILL.md").unwrap(),
        NodeKind::Link
    );
}

#[test]
fn a_linked_file_symlink_is_a_link_when_the_host_allows_creating_one() {
    let sb = Sandbox::new("p21-symlink");
    std::fs::create_dir_all(sb.p("root")).unwrap();
    std::fs::write(sb.p("target.md"), "target text").unwrap();
    if std::os::windows::fs::symlink_file(sb.p("target.md"), sb.p("root/AGENTS.md")).is_err() {
        // creating a file link needs Developer Mode or an elevated session; the junction tests cover the rule
        return;
    }
    let fs = RealFs::open(&sb.p("root")).unwrap();
    assert_eq!(fs.node_kind("AGENTS.md").unwrap(), NodeKind::Link);
    assert_eq!(fs.read_linked("AGENTS.md", 1024).unwrap(), b"target text");
    assert!(matches!(
        fs.read("AGENTS.md", 1024),
        Err(PortError::Escape | PortError::Io(_))
    ));
}

#[test]
fn the_plain_port_refuses_a_link_and_the_dedicated_read_reaches_it() {
    let (_sb, fs) = with_junction("p21-read");
    assert!(
        fs.read("linked/file.txt", 1024).is_err(),
        "the bounded read refuses a link"
    );
    assert!(
        fs.list("linked").is_err(),
        "the bounded list refuses a link"
    );
    assert_eq!(
        fs.read_linked("linked/file.txt", 1024).unwrap(),
        b"linked file"
    );
    assert_eq!(
        fs.read_linked("linked/skill-a/SKILL.md", 1024).unwrap(),
        b"linked skill"
    );
    assert_eq!(fs.list_linked("linked").unwrap(), ["file.txt", "skill-a"]);
    // bounds still hold on the display read
    assert_eq!(
        fs.read_linked("linked/file.txt", 3),
        Err(PortError::TooLarge)
    );
    assert_eq!(
        fs.read_linked("linked/skill-a", 1024),
        Err(PortError::IsDirectory)
    );
    assert_eq!(
        fs.read_linked("linked/none.txt", 1024),
        Err(PortError::NotFound)
    );
}

#[test]
fn the_display_reads_keep_the_lexical_rules() {
    let (_sb, fs) = with_junction("p21-lex");
    for bad in [
        "../outside/file.txt",
        "linked/../../outside/file.txt",
        "C:/Windows/win.ini",
        "\\\\?\\C:\\x",
    ] {
        assert!(fs.read_linked(bad, 1024).is_err(), "{bad}");
        assert!(fs.list_linked(bad).is_err(), "{bad}");
        assert!(fs.node_kind(bad).is_err(), "{bad}");
    }
}

#[test]
fn the_probe_reads_metadata_and_small_files_only() {
    let sb = Sandbox::new("p21-probe");
    std::fs::create_dir_all(sb.p("bin")).unwrap();
    std::fs::create_dir_all(sb.p("ext/vendor.tool-1.2.3-win32-x64")).unwrap();
    std::fs::create_dir_all(sb.p("ext/vendor.tool-1.10.0")).unwrap();
    std::fs::write(sb.p("manifest.json"), r#"{"version":"4.5.6"}"#).unwrap();
    std::fs::write(sb.p("big.txt"), vec![b'x'; 5000]).unwrap();
    std::fs::write(sb.p("binary.bin"), [0xFF, 0xFE, 0x00]).unwrap();
    std::fs::write(sb.p("bin/mytool.cmd"), "@echo off\r\n").unwrap();
    std::fs::write(sb.p("bin/plain.exe"), "MZ not a real executable").unwrap();
    let probe = RealProbe::with_path(sb.p("bin"));
    let abs = |r: &str| sb.p(r).to_string_lossy().into_owned();

    assert!(probe.exists(&abs("manifest.json")));
    assert!(probe.exists(&abs("ext")));
    assert!(!probe.exists(&abs("nothing")));
    assert_eq!(
        probe.read_text(&abs("manifest.json"), 1024).as_deref(),
        Some(r#"{"version":"4.5.6"}"#)
    );
    assert_eq!(
        probe.read_text(&abs("big.txt"), 1024),
        None,
        "over the limit"
    );
    assert_eq!(probe.read_text(&abs("binary.bin"), 1024), None, "not text");
    assert_eq!(probe.read_text(&abs("ext"), 1024), None, "a folder");
    assert_eq!(probe.read_text(&abs("nothing"), 1024), None);
    assert_eq!(
        probe.list_dir(&abs("ext")),
        ["vendor.tool-1.10.0", "vendor.tool-1.2.3-win32-x64"]
    );
    assert!(probe.list_dir(&abs("nothing")).is_empty());

    // PATH lookup with PATHEXT, a name with an extension, and a miss; nothing is run
    // Windows names are case-insensitive; the extension comes from PATHEXT
    let same = |got: Option<String>, want: &str| {
        got.is_some_and(|g| g.eq_ignore_ascii_case(&abs(want).replace('/', "\\")))
    };
    assert!(same(probe.find_executable("mytool"), "bin/mytool.cmd"));
    assert!(same(probe.find_executable("plain"), "bin/plain.exe"));
    assert!(same(probe.find_executable("plain.exe"), "bin/plain.exe"));
    assert_eq!(probe.find_executable("absent"), None);
    assert_eq!(RealProbe::with_path("").find_executable("mytool"), None);
}

#[test]
fn the_file_version_resource_is_read_from_a_system_executable_and_missing_elsewhere() {
    let sb = Sandbox::new("p21-version");
    std::fs::write(sb.p("script.cmd"), "@echo off\r\n").unwrap();
    std::fs::write(sb.p("fake.exe"), "MZ").unwrap();
    assert_eq!(file_version_of(&sb.p("script.cmd")), None);
    assert_eq!(file_version_of(&sb.p("fake.exe")), None);
    assert_eq!(file_version_of(&sb.p("none.exe")), None);
    // an executable that ships with every Windows install carries a version resource
    let root = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into());
    let notepad = std::path::Path::new(&root)
        .join("System32")
        .join("notepad.exe");
    if notepad.is_file() {
        let v = file_version_of(&notepad).expect("notepad.exe has a version resource");
        let parts: Vec<&str> = v.split('.').collect();
        assert!((3..=4).contains(&parts.len()), "{v}");
        assert!(parts.iter().all(|p| p.parse::<u32>().is_ok()), "{v}");
    }
}

#[test]
fn a_short_name_is_expanded_before_the_dedupe_key_is_built() {
    // the temporary folder of this host is a short-name path when the user name is longer than 8 characters
    let tmp = std::env::temp_dir();
    let tmp = tmp.to_string_lossy().into_owned();
    let long = long_path(&tmp).expect("the temporary folder exists");
    assert!(!long.contains('~') || !has_short_segment(&long), "{long}");
    assert_eq!(
        long_path(&long).as_deref(),
        Some(long.as_str()),
        "idempotent"
    );
    assert!(long_path(&format!("{tmp}\\ams-no-such-folder")).is_none());
    // a missing tail is kept as written, the existing head is expanded
    let with_tail = long_path_prefix(&format!("{tmp}\\ams-no-such\\deeper")).unwrap();
    assert!(with_tail.ends_with("\\ams-no-such\\deeper"));
    assert!(!has_short_segment(
        with_tail.trim_end_matches("\\ams-no-such\\deeper")
    ));
}

fn has_short_segment(p: &str) -> bool {
    p.split('\\').any(|s| {
        let b = s.as_bytes();
        b.windows(2).any(|w| w[0] == b'~' && w[1].is_ascii_digit())
    })
}
