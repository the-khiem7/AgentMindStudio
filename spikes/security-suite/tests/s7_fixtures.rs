//! TST-S7 fixture secret scan as an automated step. Source: SPK-2 P9, AMS-D49 (`cargo xtask fixtures`
//! in `spikes/toolchain-skeleton/`). The step is called as a child process exactly as a developer or CI would.
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::Instant;

use security_suite::part;

fn skeleton() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("toolchain-skeleton")
}

fn xtask_target() -> PathBuf {
    // a target directory of its own: the xtask build must not wait on the lock of this test run
    let base = std::env::var_os("CARGO_TARGET_DIR").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    base.join("xtask-target")
}

fn xtask(args: &[&str]) -> Output {
    Command::new("cargo")
        .arg("xtask")
        .args(args)
        .current_dir(skeleton())
        .env("CARGO_TARGET_DIR", xtask_target())
        .env_remove("CARGO_MANIFEST_DIR")
        .output()
        .expect("cargo is on PATH")
}

fn copy_tree(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap() {
        let e = e.unwrap();
        let (src, dst) = (e.path(), to.join(e.file_name()));
        if e.file_type().unwrap().is_dir() {
            copy_tree(&src, &dst);
        } else {
            std::fs::copy(&src, &dst).unwrap();
        }
    }
}

#[test]
fn s7_17_fixture_secret_scan() {
    let t0 = Instant::now();
    // the real fixtures pass (exit 0)
    let clean = xtask(&["fixtures"]);
    let clean_out = String::from_utf8_lossy(&clean.stdout).into_owned() + &String::from_utf8_lossy(&clean.stderr);
    assert!(clean.status.success(), "cargo xtask fixtures failed on the repository fixtures:\n{clean_out}");

    // a temporary copy with planted secrets fails and the report never prints the planted values
    let tmp = tempfile::tempdir().unwrap();
    let fixtures = skeleton().join("..").join("..").join("fixtures");
    let copy = tmp.path().join("fixtures");
    copy_tree(&fixtures, &copy);
    let codex = copy.join("clients/codex/mcp/cases/empty/codex-home/config.toml");
    // samples are assembled at run time so this file holds no scannable secret
    let hunter = format!("hunter{}", 22);
    let bearer_val = "9f8e7d6c".repeat(3);
    let ghp = format!("gh{}_0123456789abcdefghijklmnopqrstuvwxyz", "p");
    let planted = [
        format!("Authorization = \"Bearer {bearer_val}\""),
        format!("-----BEGIN RSA {}-----", "PRIVATE KEY"),
        format!("url = \"postgres://admin:{hunter}@db.internal/app\""),
        format!("token = \"{ghp}\""),
    ];
    let mut text = std::fs::read_to_string(&codex).unwrap();
    text.push('\n');
    text.push_str(&planted.join("\n"));
    std::fs::write(&codex, text).unwrap();
    let bad = xtask(&["fixtures", "--root", copy.to_str().unwrap()]);
    let bad_out = String::from_utf8_lossy(&bad.stdout).into_owned() + &String::from_utf8_lossy(&bad.stderr);
    assert!(!bad.status.success(), "planted secrets must fail the scan:\n{bad_out}");
    for v in [&hunter, &bearer_val, &ghp] {
        assert!(!bad_out.contains(v.as_str()), "the report printed a planted value");
    }
    let clean_summary = String::from_utf8_lossy(&clean.stdout).lines().filter(|l| !l.trim().is_empty()).last().unwrap_or("").to_string();
    let hits = bad_out.lines().filter(|l| l.contains("secret") || l.contains("SECRET")).count();
    part("S7-17", "TST-S7 fixture secret scan", "`cargo xtask fixtures` on the repository fixtures (expect exit 0); on a temporary copy with 4 planted secret forms (expect failure, no value printed)", &format!("clean exit={:?} last line {:?}; planted exit={:?}, {hits} report lines mention a secret rule, 0 planted values printed; step time {:?}", clean.status.code(), clean_summary, bad.status.code(), t0.elapsed()));
}
