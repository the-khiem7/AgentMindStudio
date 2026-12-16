#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::print_stdout,
    unsafe_code
)] // test code
//! GT-06 read foundation boundary suite (TST-S7), run against the product crates.
//! TST-S7 process parts: argument preservation, separate streams, non-inherited secret environment,
//! timeout, cancellation, output limit. Source: SPK-3 P9 (TST-46). Children are the two helper
//! binaries of this crate (`echo-args`, `spawner`); no window is created (CREATE_NO_WINDOW).
use std::ffi::OsString;
use std::path::PathBuf;
use std::process::Command;
use std::time::Duration;

use ams_platform::proc::*;

fn echo() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_echo-args"))
}
fn spawner() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_spawner"))
}

fn spec(exe: PathBuf, args: &[&str]) -> RunSpec {
    RunSpec {
        exe,
        args: args.iter().map(OsString::from).collect(),
        cwd: None,
        env: vec![(
            OsString::from("SystemRoot"),
            std::env::var_os("SystemRoot").unwrap(),
        )],
        timeout: Duration::from_secs(20),
        stdout_cap: 1 << 20,
        stderr_cap: 1 << 20,
    }
}

fn text(b: &[u8]) -> String {
    String::from_utf8_lossy(b).into_owned()
}

fn grandchild_pid(o: &Outcome) -> Option<u32> {
    text(&o.stdout)
        .lines()
        .find_map(|l| l.strip_prefix("GRANDCHILD:"))
        .and_then(|s| s.trim().parse().ok())
}

fn tree_gone(o: &Outcome) -> (bool, bool) {
    std::thread::sleep(Duration::from_millis(200));
    (
        !pid_alive(o.pid),
        grandchild_pid(o).map(|g| !pid_alive(g)).unwrap_or(false),
    )
}

#[test]
fn s7_04_argument_preservation() {
    let args = [
        "exit:7",
        "a b",
        "\u{f1}\u{fc}\u{e9}",
        "",
        "x\"y",
        "--flag=1 2",
        "back\\slash\\",
        "tail\\\"q",
        "\u{65e5}\u{672c}\u{8a9e} \u{1f600}",
    ];
    let o = run(&spec(echo(), &args), &CancelToken::default()).unwrap();
    let got: Vec<String> = text(&o.stdout)
        .lines()
        .filter_map(|l| l.strip_prefix("ARG:"))
        .map(String::from)
        .collect();
    let want: Vec<String> = args[1..].iter().map(|s| s.to_string()).collect();
    assert_eq!(got, want, "arguments must round trip");
    assert_eq!(o.code, Some(7), "exit code preserved");
    // batch file with shell metacharacters: the second command must not run (SPK-3 P9.8)
    let sb = ams_platform::sandbox::Sandbox::new("s7-04");
    let cmd = sb.root.join("evil.cmd");
    std::fs::write(&cmd, "@echo off\r\necho args:%1 > \"%~dp0out.txt\"\r\n").unwrap();
    let marker = sb.root.join("marker.txt");
    let hostile = [
        format!("a&echo PWNED>\"{}\"", marker.display()),
        format!("\"&echo PWNED>\"{}\"", marker.display()),
        "%PATH%".to_string(),
        "a^&b".to_string(),
        "hello".to_string(),
    ];
    for arg in &hostile {
        let _ = std::fs::remove_file(&marker);
        let _ = Command::new(&cmd).arg(arg).output();
        assert!(!marker.exists(), "second command ran for {arg:?}");
    }
    part(
        "S7-04",
        "TST-S7 argument preservation",
        "8 awkward arguments (empty, quote, backslashes, CJK, emoji) + exit code 7 + 5 batch-file injection forms",
        &format!(
            "equal={}, exit={:?}, 0 of 5 injections executed",
            got == want,
            o.code
        ),
    );
}

#[test]
fn s7_05_separate_streams() {
    let o = run(&spec(echo(), &["exit:0"]), &CancelToken::default()).unwrap();
    assert!(text(&o.stderr).contains("ERR-MARKER"));
    assert!(!text(&o.stdout).contains("ERR-MARKER"));
    assert!(!text(&o.stderr).contains("ARG:") && !text(&o.stderr).contains("PID:"));
    part(
        "S7-05",
        "TST-S7 separate streams",
        "stderr marker only on stderr, stdout lines only on stdout",
        &format!(
            "stdout {} bytes, stderr {} bytes, no cross-over",
            o.stdout.len(),
            o.stderr.len()
        ),
    );
}

#[test]
fn s7_06_environment_allowlist() {
    unsafe { std::env::set_var("AMS_SENTINEL", "SECRET") };
    let o = run(&spec(echo(), &["exit:0"]), &CancelToken::default()).unwrap();
    let line = text(&o.stdout)
        .lines()
        .find(|l| l.starts_with("ENV:"))
        .unwrap()
        .to_string();
    let control = Command::new(echo()).arg("exit:0").output().unwrap();
    let cline = text(&control.stdout)
        .lines()
        .find(|l| l.starts_with("ENV:"))
        .unwrap()
        .to_string();
    unsafe { std::env::remove_var("AMS_SENTINEL") };
    assert_eq!(
        line, "ENV:AMS_SENTINEL=ABSENT",
        "runner child must not inherit the secret"
    );
    assert_eq!(
        cline, "ENV:AMS_SENTINEL=SECRET",
        "control: default inheritance would pass it"
    );
    // a variable on the allowlist is passed
    let mut s = spec(echo(), &["exit:0"]);
    s.env
        .push((OsString::from("AMS_SENTINEL"), OsString::from("allowed")));
    let o = run(&s, &CancelToken::default()).unwrap();
    assert!(text(&o.stdout).contains("ENV:AMS_SENTINEL=allowed"));
    part(
        "S7-06",
        "TST-S7 non-inherited secret environment",
        "parent holds AMS_SENTINEL; runner child vs default-inheritance control vs allowlisted pass",
        "runner child ABSENT, control SECRET, allowlisted value passed",
    );
}

#[test]
fn s7_07_timeout() {
    let mut s = spec(
        spawner(),
        &["grandchild", env!("CARGO_BIN_EXE_echo-args"), "sleep:60000"],
    );
    s.timeout = Duration::from_millis(500);
    let o = run(&s, &CancelToken::default()).unwrap();
    let (child_gone, grand_gone) = tree_gone(&o);
    assert_eq!(o.stop, Stop::Timeout);
    assert!(child_gone && grand_gone, "process tree must be gone");
    assert!(o.elapsed < Duration::from_secs(5));
    part(
        "S7-07",
        "TST-S7 timeout",
        "500 ms timeout against a spawner with a sleeping grandchild",
        &format!(
            "stop={:?} elapsed={:?} kill->wait={:?} tree gone (child and grandchild)",
            o.stop, o.elapsed, o.kill_latency
        ),
    );
}

#[test]
fn s7_08_cancellation() {
    let tok = CancelToken::default();
    let t2 = tok.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(200));
        t2.cancel();
    });
    let o = run(
        &spec(
            spawner(),
            &["grandchild", env!("CARGO_BIN_EXE_echo-args"), "sleep:60000"],
        ),
        &tok,
    )
    .unwrap();
    let (child_gone, grand_gone) = tree_gone(&o);
    assert_eq!(o.stop, Stop::Cancelled);
    assert!(child_gone && grand_gone);
    assert!(
        o.kill_latency.unwrap() < Duration::from_millis(250),
        "cancel target 250 ms, got {:?}",
        o.kill_latency
    );
    part(
        "S7-08",
        "TST-S7 cancellation",
        "cancel token set at 200 ms against a spawner with a sleeping grandchild",
        &format!(
            "stop={:?} elapsed={:?} kill->wait={:?} (target 250 ms) tree gone",
            o.stop, o.elapsed, o.kill_latency
        ),
    );
}

#[test]
fn s7_09_output_limit() {
    let mut s = spec(echo(), &["flood:10485760"]);
    s.stdout_cap = 1 << 20;
    let o = run(&s, &CancelToken::default()).unwrap();
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(o.stop, Stop::OutputLimit);
    assert!(o.stdout.len() <= 1 << 20);
    assert!(o.elapsed < Duration::from_secs(10));
    assert!(!pid_alive(o.pid), "child must be killed after the limit");
    part(
        "S7-09",
        "TST-S7 output limit",
        "10 MiB flood against a 1 MiB stdout cap",
        &format!(
            "stop={:?} captured={} bytes elapsed={:?} kill->wait={:?} child gone",
            o.stop,
            o.stdout.len(),
            o.elapsed,
            o.kill_latency
        ),
    );
}

/// One evidence line in a fixed shape so a run can be searched: `PART <id> | <item> | <what> | <detail>`.
fn part(id: &str, item: &str, what: &str, detail: &str) {
    println!("PART {id} | {item} | {what} | {detail}");
}
