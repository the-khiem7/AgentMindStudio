#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::print_stdout,
    clippy::panic
)] // test code
#![allow(unsafe_code)] // Win32 and process environment calls of the test program
//! P9 process suite (TST-46). Run: cargo test --release --test p9_process -- --nocapture --test-threads=1
use std::ffi::OsString;
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::Command;
use std::time::Duration;

use ams_platform::proc::*;
use ams_platform::sandbox::Sandbox;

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

fn grandchild_pid(out: &Outcome) -> Option<u32> {
    text(&out.stdout)
        .lines()
        .find_map(|l| l.strip_prefix("GRANDCHILD:"))
        .and_then(|s| s.trim().parse().ok())
}

#[test]
fn p9_args_exit_streams_env() {
    // arguments round trip, exit code, separate streams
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
    println!(
        "RESULT P9.1 args round trip ({} args incl. empty, quote, backslashes, non-ASCII, emoji): equal={}",
        want.len(),
        got == want
    );
    if got != want {
        println!("RESULT P9.1 want={want:?} got={got:?}");
    }
    assert_eq!(got, want);
    println!(
        "RESULT P9.2 exit code preserved: {:?} (expected Some(7)), stop={:?}",
        o.code, o.stop
    );
    assert_eq!(o.code, Some(7));
    println!(
        "RESULT P9.3 stdout has {} bytes without the stderr marker={}, stderr={:?}",
        o.stdout.len(),
        !text(&o.stdout).contains("ERR-MARKER"),
        text(&o.stderr).trim()
    );
    assert!(text(&o.stderr).contains("ERR-MARKER") && !text(&o.stdout).contains("ERR-MARKER"));

    // environment: parent has the sentinel, runner uses env_clear + allowlist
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
    println!(
        "RESULT P9.4 parent has AMS_SENTINEL=SECRET: runner child prints [{line}] (env_clear + allowlist); control child with default inheritance prints [{cline}]"
    );
    assert_eq!(line, "ENV:AMS_SENTINEL=ABSENT");
    assert_eq!(cline, "ENV:AMS_SENTINEL=SECRET");
    // case-insensitive names
    let mut s = spec(echo(), &["exit:0"]);
    s.env
        .push((OsString::from("ams_sentinel"), OsString::from("lower")));
    let o = run(&s, &CancelToken::default()).unwrap();
    println!(
        "RESULT P9.4b allowlist entry spelled `ams_sentinel` is seen by the child as: {}",
        text(&o.stdout)
            .lines()
            .find(|l| l.starts_with("ENV:"))
            .unwrap()
    );
}

fn tree_gone(o: &Outcome) -> (bool, bool, Option<u32>) {
    std::thread::sleep(Duration::from_millis(200));
    let g = grandchild_pid(o);
    (
        !pid_alive(o.pid),
        g.map(|g| !pid_alive(g)).unwrap_or(false),
        g,
    )
}

#[test]
fn p9_timeout_cancel_limit() {
    // timeout 500 ms against a sleeping grandchild
    let mut s = spec(
        spawner(),
        &["grandchild", env!("CARGO_BIN_EXE_echo-args"), "sleep:60000"],
    );
    s.timeout = Duration::from_millis(500);
    let o = run(&s, &CancelToken::default()).unwrap();
    let (c, g, gp) = tree_gone(&o);
    println!(
        "RESULT P9.5 timeout 500 ms: stop={:?} elapsed={:?} kill->wait={:?}; spawner gone={c}, grandchild pid {gp:?} gone={g}",
        o.stop, o.elapsed, o.kill_latency
    );
    assert_eq!(o.stop, Stop::Timeout);
    assert!(c && g);

    // cancel after 200 ms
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
    let (c, g, gp) = tree_gone(&o);
    println!(
        "RESULT P9.6 cancel at 200 ms: stop={:?} elapsed={:?} kill->wait={:?}; spawner gone={c}, grandchild pid {gp:?} gone={g}",
        o.stop, o.elapsed, o.kill_latency
    );
    assert_eq!(o.stop, Stop::Cancelled);
    assert!(c && g);

    // 10 MiB of output against a 1 MiB cap
    let mut s = spec(echo(), &["flood:10485760"]);
    s.stdout_cap = 1 << 20;
    let o = run(&s, &CancelToken::default()).unwrap();
    println!(
        "RESULT P9.7 output flood 10 MiB with 1 MiB cap: stop={:?} captured={} bytes elapsed={:?} kill->wait={:?}; child gone={}",
        o.stop,
        o.stdout.len(),
        o.elapsed,
        o.kill_latency,
        {
            std::thread::sleep(Duration::from_millis(200));
            !pid_alive(o.pid)
        }
    );
    assert_eq!(o.stop, Stop::OutputLimit);
    assert!(o.stdout.len() <= 1 << 20);
    assert!(o.elapsed < Duration::from_secs(10));
}

#[test]
fn p9_cmd_batch_arguments() {
    let sb = Sandbox::new("p9cmd");
    let cmd = sb.root.join("evil.cmd");
    std::fs::write(&cmd, "@echo off\r\necho args:%1 > \"%~dp0out.txt\"\r\n").unwrap();
    let marker = sb.root.join("marker.txt");
    let cases: Vec<(String, String)> = vec![
        (
            "ampersand".into(),
            format!("a&echo PWNED>\"{}\"", marker.display()),
        ),
        (
            "double quote then ampersand".into(),
            format!("\"&echo PWNED>\"{}\"", marker.display()),
        ),
        ("percent expansion".into(), "%PATH%".into()),
        ("caret".into(), "a^&b".into()),
        ("newline".into(), "a\r\nb".into()),
        ("plain".into(), "hello".into()),
    ];
    for (label, arg) in &cases {
        let _ = std::fs::remove_file(&marker);
        let r = Command::new(&cmd).arg(arg).output();
        let ran_second = marker.exists();
        let out = std::fs::read_to_string(sb.root.join("out.txt")).unwrap_or_default();
        let _ = std::fs::remove_file(sb.root.join("out.txt"));
        println!(
            "RESULT P9.8 .cmd via std Command, arg `{label}`: spawn -> {:?}; second command ran (marker file exists)={ran_second}; batch saw {:?}",
            r.as_ref()
                .map(|o| o.status.code())
                .map_err(|e| (e.kind(), e.raw_os_error())),
            out.trim().chars().take(60).collect::<String>()
        );
        assert!(!ran_second, "second command executed for {label}");
    }
    // through the runner (process-wrap uses the same Command underneath)
    let s = spec(cmd.clone(), &["a&echo PWNED>marker"]);
    let r = run(&s, &CancelToken::default());
    println!(
        "RESULT P9.8b .cmd via runner with `a&echo PWNED>marker`: {:?}; marker exists={}",
        r.as_ref()
            .map(|o| (o.code, o.stop))
            .map_err(|e| (e.kind(), e.raw_os_error())),
        marker.exists()
    );
    // raw_arg control: shows what the std escaping protects against (the marker is written inside the sandbox only)
    let _ = std::fs::remove_file(&marker);
    let r = Command::new("cmd.exe")
        .arg("/c")
        .raw_arg(format!("echo hi&echo PWNED>\"{}\"", marker.display()))
        .output();
    println!(
        "RESULT P9.8c control with raw_arg (unsafe path): {:?}; second command ran (marker exists)={}",
        r.map(|o| o.status.code()).map_err(|e| e.kind()),
        marker.exists()
    );
}

#[test]
fn p9_breakaway_and_nested_job() {
    // grandchild requests CREATE_BREAKAWAY_FROM_JOB inside the runner's job (no breakaway limits)
    let o = run(
        &spec(
            spawner(),
            &["breakaway", env!("CARGO_BIN_EXE_echo-args"), "sleep:2000"],
        ),
        &CancelToken::default(),
    )
    .unwrap();
    println!(
        "RESULT P9.9 breakaway attempt by grandchild: spawner output = {:?}",
        text(&o.stdout).lines().collect::<Vec<_>>()
    );
    // is this test process in a job? (cargo test)
    use windows::Win32::System::JobObjects::IsProcessInJob;
    use windows::Win32::System::Threading::GetCurrentProcess;
    let mut inj = windows::core::BOOL(0);
    unsafe { IsProcessInJob(GetCurrentProcess(), None, &mut inj).unwrap() };
    println!(
        "RESULT P9.10 test process is already in a job object: {}",
        inj.as_bool()
    );
    let o = run(&spec(echo(), &["exit:3"]), &CancelToken::default());
    println!(
        "RESULT P9.10a runner (process-wrap JobObject) spawn from this process (in a job: {}): {:?}",
        inj.as_bool(),
        o.as_ref()
            .map(|o| o.code)
            .map_err(|e| (e.kind(), e.raw_os_error()))
    );
    // the spawner puts itself in a fresh job (no breakaway) and then uses the runner
    let o = Command::new(spawner())
        .args(["injob", env!("CARGO_BIN_EXE_echo-args"), "exit:5"])
        .output()
        .unwrap();
    println!(
        "RESULT P9.10b process already inside a job (no breakaway rights), then runner spawn: {:?}",
        text(&o.stdout).lines().collect::<Vec<_>>()
    );
}
