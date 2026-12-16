//! Runs the built `ams` binary: `--version` prints the version and exits, and no window opens.

use std::process::Command;

fn ams() -> Command {
    Command::new(env!("CARGO_BIN_EXE_ams"))
}

#[test]
fn version_flag_prints_the_package_version_and_exits_zero() {
    let out = ams().arg("--version").output().expect("ams starts");
    assert!(out.status.success());
    let text = String::from_utf8(out.stdout).expect("utf-8 output");
    assert_eq!(
        text.trim_end(),
        format!("ams {}", env!("CARGO_PKG_VERSION"))
    );
    assert!(out.stderr.is_empty());
}

#[test]
fn short_version_flag_is_the_same() {
    let long = ams().arg("--version").output().expect("ams starts");
    let short = ams().arg("-V").output().expect("ams starts");
    assert_eq!(long.stdout, short.stdout);
}

#[test]
fn start_without_arguments_shows_nothing_and_exits_zero() {
    let out = ams().output().expect("ams starts");
    assert!(out.status.success());
    assert!(out.stdout.is_empty());
}
