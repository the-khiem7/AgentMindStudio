//! P8 locks. Run: cargo test --release --test p8_locks -- --nocapture --test-threads=1
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::print_stdout,
    clippy::panic
)] // test code
use std::io::{BufRead, BufReader, Read, Write};
use std::os::windows::fs::FileExt;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use ams_platform::sandbox::Sandbox;

fn hold(
    path: &std::path::Path,
    kind: &str,
) -> (Child, BufReader<std::process::ChildStdout>, Vec<String>) {
    let mut ch = Command::new(env!("CARGO_BIN_EXE_lockproc"))
        .arg(path)
        .arg(kind)
        .arg("hold")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut out = BufReader::new(ch.stdout.take().unwrap());
    let mut lines = vec![];
    let want = if kind == "std" { 4 } else { 1 };
    for _ in 0..want {
        let mut l = String::new();
        out.read_line(&mut l).unwrap();
        lines.push(l.trim().to_string());
    }
    (ch, out, lines)
}

fn try_other(path: &std::path::Path, kind: &str) -> String {
    let o = Command::new(env!("CARGO_BIN_EXE_lockproc"))
        .arg(path)
        .arg(kind)
        .arg("try")
        .output()
        .unwrap();
    String::from_utf8_lossy(&o.stdout).trim().to_string()
}

fn run(kind: &str) {
    let sb = Sandbox::new(&format!("p8{kind}"));
    let lock = sb.root.join("ams.lock");
    let target = sb.root.join("target.toml");
    std::fs::write(&target, "a = 1").unwrap();

    let (mut a, mut aout, lines) = hold(&lock, kind);
    println!("RESULT P8.{kind}.1 process A holds the lock: {lines:?}");
    let b1 = try_other(&lock, kind);
    println!("RESULT P8.{kind}.2 process B try_lock while A holds -> {b1}");
    assert_eq!(b1, "WOULDBLOCK");
    // item 5: unrelated writer on the target file
    let w = std::fs::write(&target, "a = 2");
    println!(
        "RESULT P8.{kind}.5 writer on the target file while A holds the lock file -> {:?}",
        w.as_ref().map_err(|e| e.raw_os_error())
    );
    assert!(w.is_ok());
    // what other processes see of the lock file itself (mandatory enforcement)
    let rd = std::fs::read(&lock);
    let wr = std::fs::OpenOptions::new()
        .write(true)
        .open(&lock)
        .and_then(|f| f.seek_write(b"x", 0));
    let far = std::fs::OpenOptions::new()
        .write(true)
        .open(&lock)
        .and_then(|f| f.seek_write(b"x", 1 << 40));
    println!(
        "RESULT P8.{kind}.6a other process reads lock file -> {:?}, writes at offset 0 -> {:?}, writes at offset 2^40 -> {:?}",
        rd.as_ref().map_err(|e| e.raw_os_error()),
        wr.as_ref().map_err(|e| e.raw_os_error()),
        far.as_ref().map_err(|e| e.raw_os_error())
    );
    // release by closing stdin (A exits normally), then re-acquire (TST-45)
    drop(a.stdin.take());
    let t0 = Instant::now();
    let _ = a.wait();
    let mut b2 = String::new();
    for _ in 0..200 {
        b2 = try_other(&lock, kind);
        if b2 == "LOCKED" {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    println!(
        "RESULT P8.{kind}.2b after A exited normally, B try_lock -> {b2} (attempts until success counted from exit: {:?})",
        t0.elapsed()
    );
    assert_eq!(b2, "LOCKED");
    let _ = aout.read_to_end(&mut Vec::new());

    // item 4: kill A while it holds the lock
    let (mut a, _aout, _l) = hold(&lock, kind);
    let t0 = Instant::now();
    a.kill().unwrap();
    let _ = a.wait();
    let killed_at = t0.elapsed();
    let mut tries = 0;
    let got;
    loop {
        tries += 1;
        if try_other(&lock, kind) == "LOCKED" {
            got = t0.elapsed();
            break;
        }
        if t0.elapsed() > Duration::from_secs(10) {
            got = Duration::MAX;
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    println!(
        "RESULT P8.{kind}.4 A killed (TerminateProcess) while holding: process gone after {killed_at:?}; B first successful try_lock after {got:?} ({tries} tries, each one spawns a process)"
    );
}

#[test]
fn p8_std_try_lock() {
    run("std");
    // item 1 variant: explicit unlock then B succeeds while A is still alive
    let sb = Sandbox::new("p8unlock");
    let lock = sb.root.join("ams.lock");
    let mut ch = Command::new(env!("CARGO_BIN_EXE_lockproc"))
        .arg(&lock)
        .arg("std")
        .arg("hold")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut out = BufReader::new(ch.stdout.take().unwrap());
    let mut l = String::new();
    for _ in 0..4 {
        l.clear();
        out.read_line(&mut l).unwrap();
        print!("RESULT P8.std.3 A says: {l}");
    }
    writeln!(ch.stdin.as_mut().unwrap(), "unlock").unwrap();
    ch.stdin.as_mut().unwrap().flush().unwrap();
    l.clear();
    out.read_line(&mut l).unwrap();
    let b = try_other(&lock, "std");
    println!(
        "RESULT P8.std.1b A calls unlock() ({}), A still alive, B try_lock -> {b}",
        l.trim()
    );
    assert_eq!(b, "LOCKED");
    drop(ch.stdin.take());
    let _ = ch.wait();
}

#[test]
fn p8_fd_lock() {
    run("fdlock");
}
