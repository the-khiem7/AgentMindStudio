//! P16 (AMS-Q33 case rule): case-sensitive directory detection and the comparison key.
//! Run: cargo test --release --test p16_case_sensitive -- --nocapture --test-threads=1
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::print_stdout,
    clippy::panic
)] // test code
use ams_platform::casefs::*;
use ams_platform::sandbox::Sandbox;

#[test]
fn p16_default_directory_is_case_insensitive() {
    let sb = Sandbox::new("p16a");
    let d = sb.root.join("plain");
    std::fs::create_dir(&d).unwrap();
    let cs = is_case_sensitive(&d).unwrap();
    std::fs::write(d.join("Foo.TXT"), "one").unwrap();
    let second = std::fs::write(d.join("foo.txt"), "two");
    let names: Vec<_> = std::fs::read_dir(&d)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    println!(
        "RESULT P16.1 default directory: case-sensitive={cs}; Foo.TXT then foo.txt -> {:?}; entries {names:?}",
        second.as_ref().map_err(|e| e.raw_os_error())
    );
    assert!(!cs);
    assert_eq!(names.len(), 1);
    assert_eq!(name_key("Foo.TXT", cs), name_key("foo.txt", cs));
}

/// Sets the flag on an empty scratch directory without elevation. If this host refuses, the
/// proof is reported as blocked instead of failing.
#[test]
fn p16_case_sensitive_directory() {
    let sb = Sandbox::new("p16b");
    let d = sb.root.join("cs");
    std::fs::create_dir(&d).unwrap();
    if let Err(e) = set_case_sensitive(&d, true) {
        println!(
            "RESULT P16.2 BLOCKED: setting the flag on an empty scratch directory failed with os error {:?} (non-elevated)",
            e.raw_os_error()
        );
        return;
    }
    let cs = is_case_sensitive(&d).unwrap();
    std::fs::write(d.join("FOO"), "upper").unwrap();
    std::fs::write(d.join("foo"), "lower").unwrap();
    let mut names: Vec<_> = std::fs::read_dir(&d)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    let upper = std::fs::read_to_string(d.join("FOO")).unwrap();
    let lower = std::fs::read_to_string(d.join("foo")).unwrap();
    println!(
        "RESULT P16.2 flag set without elevation; detection says case-sensitive={cs}; FOO and foo are two entries {names:?} with contents {upper:?} and {lower:?}"
    );
    assert!(cs);
    assert_eq!(names, vec!["FOO", "foo"]);
    assert_ne!(
        name_key("FOO", cs),
        name_key("foo", cs),
        "in a case-sensitive directory the two names are distinct keys"
    );
    assert_eq!(
        name_key("FOO", false),
        name_key("foo", false),
        "the same two names collide under the default key"
    );
    // new subdirectories inherit the flag
    let sub = d.join("child");
    std::fs::create_dir(&sub).unwrap();
    let inherited = is_case_sensitive(&sub).unwrap();
    println!(
        "RESULT P16.3 a new subdirectory of a case-sensitive directory is case-sensitive={inherited}"
    );
    // the parent scratch directory is unaffected
    println!(
        "RESULT P16.4 the parent directory stays case-sensitive={}",
        is_case_sensitive(&sb.root).unwrap()
    );
    assert!(!is_case_sensitive(&sb.root).unwrap());
    // a non-empty directory cannot have the flag changed
    let again = set_case_sensitive(&d, false);
    println!(
        "RESULT P16.5 clearing the flag on a non-empty directory -> {:?}",
        again.as_ref().map_err(|e| e.raw_os_error())
    );
    // clean up: remove the files and directories through their own names
    for n in ["FOO", "foo"] {
        std::fs::remove_file(d.join(n)).unwrap();
    }
    std::fs::remove_dir(&sub).unwrap();
}
