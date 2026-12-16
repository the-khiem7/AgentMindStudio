//! P15 (AMS-Q33): the rename fallback with an ACL copy against the primary `ReplaceFileW`.
//! Run: cargo test --release --test p15_rename_acl -- --nocapture --test-threads=1
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::print_stdout,
    clippy::panic
)] // test code
use std::io::Read;
use std::path::Path;
use std::process::Command;
use std::time::{Duration, SystemTime};

use ams_platform::aclswap::{dacl_sddl, rename_replace_with_acl};
use ams_platform::replace::{move_file_ex_replace, replace_file_w};
use ams_platform::sandbox::Sandbox;
use std::os::windows::fs::FileTimesExt;

fn old_time() -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_secs(1_577_836_800) // 2020-01-01
}

/// Target with content OLD, an explicit ACE for the built-in Users group, creation time 2020-01-01
/// and a named stream; replacement with content NEW and default (inherited) ACL.
fn setup(dir: &Path, name: &str) -> (std::path::PathBuf, std::path::PathBuf) {
    let target = dir.join(format!("{name}.txt"));
    let repl = dir.join(format!("{name}.new"));
    std::fs::write(&target, "OLD").unwrap();
    let o = Command::new("icacls")
        .arg(&target)
        .args(["/grant", "*S-1-5-32-545:(R)"])
        .output()
        .unwrap();
    assert!(
        o.status.success(),
        "icacls: {}",
        String::from_utf8_lossy(&o.stdout)
    );
    std::fs::write(dir.join(format!("{name}.txt:ams")), "stream-data").unwrap();
    std::fs::File::options()
        .write(true)
        .open(&target)
        .unwrap()
        .set_times(std::fs::FileTimes::new().set_created(old_time()))
        .unwrap();
    std::fs::write(&repl, "NEW").unwrap();
    (target, repl)
}

struct Row {
    label: &'static str,
    result: String,
    content: String,
    dacl_kept: bool,
    explicit_ace_kept: bool,
    created_kept: bool,
    stream_kept: bool,
}

fn measure(
    label: &'static str,
    dir: &Path,
    name: &str,
    hold: bool,
    op: impl FnOnce(&Path, &Path) -> String,
) -> Row {
    let (target, repl) = setup(dir, name);
    let before = dacl_sddl(&target).unwrap();
    // a second handle with every share flag stays open across the swap (a client reading the file)
    let mut holder = if hold {
        std::fs::File::open(&target).ok()
    } else {
        None
    };
    let result = op(&target, &repl);
    let after = dacl_sddl(&target).unwrap();
    let mut held = String::new();
    if let Some(h) = holder.as_mut() {
        let _ = h.read_to_string(&mut held);
    }
    Row {
        label,
        result: if hold {
            format!("{result}; open reader still reads {held:?}")
        } else {
            result
        },
        content: std::fs::read_to_string(&target).unwrap_or_default(),
        dacl_kept: before == after,
        explicit_ace_kept: after.contains("(A;;FR;;;BU)"),
        created_kept: std::fs::metadata(&target)
            .and_then(|m| m.created())
            .map(|c| c == old_time())
            .unwrap_or(false),
        stream_kept: std::fs::read_to_string(dir.join(format!("{name}.txt:ams")))
            .map(|s| s == "stream-data")
            .unwrap_or(false),
    }
}

#[test]
fn p15_rename_with_acl_copy() {
    let sb = Sandbox::new("p15");
    let rows = vec![
        measure(
            "ReplaceFileW (primary), reader open",
            &sb.root,
            "a",
            true,
            |t, r| format!("{:?}", replace_file_w(t, r).map_err(|e| e.raw_os_error())),
        ),
        measure(
            "MoveFileExW replace, reader open",
            &sb.root,
            "b",
            true,
            |t, r| {
                format!(
                    "{:?}",
                    move_file_ex_replace(r, t).map_err(|e| e.raw_os_error())
                )
            },
        ),
        measure(
            "std::fs::rename only, reader open",
            &sb.root,
            "c",
            true,
            |t, r| format!("{:?}", std::fs::rename(r, t).map_err(|e| e.raw_os_error())),
        ),
        measure(
            "rename + DACL and creation-time copy, reader open",
            &sb.root,
            "d",
            true,
            |t, r| {
                format!(
                    "{:?}",
                    rename_replace_with_acl(t, r).map_err(|e| e.raw_os_error())
                )
            },
        ),
        measure(
            "ReplaceFileW (primary), no reader",
            &sb.root,
            "f",
            false,
            |t, r| format!("{:?}", replace_file_w(t, r).map_err(|e| e.raw_os_error())),
        ),
        measure(
            "MoveFileExW replace, no reader",
            &sb.root,
            "g",
            false,
            |t, r| {
                format!(
                    "{:?}",
                    move_file_ex_replace(r, t).map_err(|e| e.raw_os_error())
                )
            },
        ),
        measure(
            "std::fs::rename only, no reader",
            &sb.root,
            "h",
            false,
            |t, r| format!("{:?}", std::fs::rename(r, t).map_err(|e| e.raw_os_error())),
        ),
        measure(
            "rename + DACL and creation-time copy, no reader",
            &sb.root,
            "i",
            false,
            |t, r| {
                format!(
                    "{:?}",
                    rename_replace_with_acl(t, r).map_err(|e| e.raw_os_error())
                )
            },
        ),
    ];
    println!(
        "RESULT P15 table: op | result | content | DACL identical | explicit ACE kept | creation time kept | named stream kept"
    );
    for r in &rows {
        println!(
            "RESULT P15 | {} | {} | {} | {} | {} | {} | {}",
            r.label,
            r.result,
            r.content,
            r.dacl_kept,
            r.explicit_ace_kept,
            r.created_kept,
            r.stream_kept
        );
    }
    // pass conditions
    let (primary, mv, plain, fallback) = (&rows[0], &rows[1], &rows[2], &rows[3]);
    assert_eq!(
        mv.content, "OLD",
        "MoveFileExW fails while another handle is open"
    );
    assert!(
        rows[6].content == "NEW" && !rows[6].explicit_ace_kept,
        "without a reader MoveFileExW replaces but loses the explicit ACE"
    );
    assert_eq!(primary.content, "NEW");
    assert!(
        primary.explicit_ace_kept
            && primary.dacl_kept
            && primary.created_kept
            && primary.stream_kept,
        "ReplaceFileW keeps DACL, creation time, stream"
    );
    assert_eq!(plain.content, "NEW");
    assert!(
        !plain.dacl_kept && !plain.explicit_ace_kept,
        "plain rename loses the explicit ACE (control)"
    );
    assert_eq!(fallback.content, "NEW");
    assert!(
        fallback.dacl_kept && fallback.explicit_ace_kept,
        "the ACL copy restores the DACL byte for byte (SDDL)"
    );
    assert!(fallback.created_kept, "the creation time is restored");
    println!(
        "RESULT P15 the named stream after the fallback: kept={} (not copied by this fallback)",
        fallback.stream_kept
    );
}

/// The fallback must not change anything when the rename itself fails.
#[test]
fn p15_failed_rename_changes_nothing() {
    let sb = Sandbox::new("p15f");
    let (target, _repl) = setup(&sb.root, "e");
    let before = dacl_sddl(&target).unwrap();
    let missing = sb.root.join("does-not-exist.new");
    let r = rename_replace_with_acl(&target, &missing);
    println!(
        "RESULT P15.f rename of a missing replacement -> {:?}; target content {:?}; DACL identical={}",
        r.as_ref().map_err(|e| e.raw_os_error()),
        std::fs::read_to_string(&target).unwrap(),
        before == dacl_sddl(&target).unwrap()
    );
    assert!(r.is_err());
    assert_eq!(std::fs::read_to_string(&target).unwrap(), "OLD");
    assert_eq!(before, dacl_sddl(&target).unwrap());
}
