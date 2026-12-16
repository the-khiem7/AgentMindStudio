//! P18 (AMS-D69): single instance without a visible window.
//! The primary is a console test program (no window is ever shown); the second start is a
//! separate process. Run: cargo test --release -p ams-platform --test p18_single_instance -- --nocapture --test-threads=1
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::print_stdout,
    clippy::panic
)] // test code
use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::thread;
use std::time::{Duration, Instant};

const EXE: &str = env!("CARGO_BIN_EXE_single-instance-probe");

struct Proc {
    child: Child,
    lines: Receiver<String>,
    seen: Vec<String>,
}

fn spawn(key: &str, extra: &[&str], fwd: &[&str]) -> Proc {
    let mut c = Command::new(EXE);
    c.args(["--key", key]).args(extra);
    if !fwd.is_empty() {
        c.arg("--").args(fwd);
    }
    let mut child = c
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let out = child.stdout.take().unwrap();
    let (tx, rx) = channel();
    thread::spawn(move || {
        for l in BufReader::new(out).lines().map_while(Result::ok) {
            let _ = tx.send(l);
        }
    });
    Proc {
        child,
        lines: rx,
        seen: vec![],
    }
}

/// Kills the child on every exit path of a test, so a failed assertion cannot leave an orphan.
impl Drop for Proc {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Proc {
    fn wait_line(&mut self, prefix: &str, within: Duration) -> Option<String> {
        let end = Instant::now() + within;
        loop {
            let left = end.saturating_duration_since(Instant::now());
            match self.lines.recv_timeout(left) {
                Ok(l) => {
                    self.seen.push(l.clone());
                    if l.starts_with(prefix) {
                        return Some(l);
                    }
                }
                Err(_) => return None,
            }
        }
    }
    fn exit(&mut self, within: Duration) -> Option<i32> {
        let end = Instant::now() + within;
        while Instant::now() < end {
            if let Some(s) = self.child.try_wait().unwrap() {
                while let Ok(l) = self.lines.try_recv() {
                    self.seen.push(l);
                }
                return s.code();
            }
            thread::sleep(Duration::from_millis(10));
        }
        None
    }
}

fn key(tag: &str) -> String {
    use std::sync::atomic::{AtomicU32, Ordering};
    static NEXT: AtomicU32 = AtomicU32::new(0);
    format!(
        "{tag}-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::SeqCst)
    )
}

#[test]
fn p18_1_second_start_forwards_and_exits() {
    let k = key("fwd");
    let mut p = spawn(&k, &["--expect", "2"], &[]);
    let ready = p
        .wait_line("PRIMARY ready", Duration::from_secs(10))
        .expect("primary ready");
    assert!(ready.starts_with("PRIMARY ready pid="), "{ready}");
    let t = Instant::now();
    let mut s1 = spawn(
        &k,
        &[],
        &["open", "C:\\a b\\x.md", "caf\u{e9} \u{65e5}\u{672c}"],
    );
    let code1 = s1.exit(Duration::from_secs(5));
    let ms1 = t.elapsed().as_millis();
    let mut s2 = spawn(&k, &[], &["--flag=1"]);
    let code2 = s2.exit(Duration::from_secs(5));
    assert_eq!(code1, Some(0), "second start exits 0: {:?}", s1.seen);
    assert_eq!(code2, Some(0));
    let g1 = p
        .wait_line("PRIMARY got #1", Duration::from_secs(5))
        .expect("first forward");
    let g2 = p
        .wait_line("PRIMARY got #2", Duration::from_secs(5))
        .expect("second forward");
    assert!(
        g1.contains("open | C:\\a b\\x.md | caf\u{e9} \u{65e5}\u{672c}"),
        "{g1}"
    );
    assert!(g2.ends_with("--flag=1"), "{g2}");
    let done = p
        .wait_line("PRIMARY done", Duration::from_secs(5))
        .expect("primary done");
    assert!(done.contains("count=2"), "{done}");
    assert_eq!(p.exit(Duration::from_secs(5)), Some(0));
    println!(
        "RESULT P18.1 primary without a window, second start exited 0 in {ms1} ms ({}); arguments with spaces and non-ASCII arrived intact; a third start forwarded too; primary count=2 and exit 0: pass",
        s1.seen
            .iter()
            .find(|l| l.starts_with("SECONDARY"))
            .cloned()
            .unwrap_or_default()
    );
}

#[test]
fn p18_2_stale_lock_after_kill() {
    let k = key("kill");
    let mut p = spawn(&k, &["--expect", "0", "--max-ms", "60000"], &[]);
    p.wait_line("PRIMARY ready", Duration::from_secs(10))
        .expect("ready");
    // while it lives a second start is a secondary
    let mut s = spawn(&k, &[], &["x"]);
    assert_eq!(s.exit(Duration::from_secs(5)), Some(0));
    p.child.kill().unwrap(); // TerminateProcess: no destructors, no clean shutdown
    p.child.wait().unwrap();
    let t = Instant::now();
    let mut n = spawn(&k, &["--expect", "0", "--max-ms", "1500"], &[]);
    let ready = n.wait_line("PRIMARY ready", Duration::from_secs(10));
    let ms = t.elapsed().as_millis();
    assert!(
        ready.is_some(),
        "the new start must become primary after a kill: {:?}",
        n.seen
    );
    let _ = n.child.kill();
    println!(
        "RESULT P18.2 primary killed with TerminateProcess; the next start became primary (PRIMARY ready after {ms} ms); no stale lock, no cleanup step needed: pass"
    );
}

#[test]
fn p18_3_normal_exit_releases() {
    let k = key("exit");
    let mut p = spawn(&k, &["--expect", "1"], &[]);
    p.wait_line("PRIMARY ready", Duration::from_secs(10))
        .unwrap();
    let mut s = spawn(&k, &[], &["a"]);
    assert_eq!(s.exit(Duration::from_secs(5)), Some(0));
    assert_eq!(p.exit(Duration::from_secs(5)), Some(0));
    let mut n = spawn(&k, &["--expect", "0", "--max-ms", "1000"], &[]);
    assert!(
        n.wait_line("PRIMARY ready", Duration::from_secs(10))
            .is_some()
    );
    let _ = n.child.kill();
    println!("RESULT P18.3 after the primary exited normally the next start became primary: pass");
}

#[test]
fn p18_4_hung_primary_times_out() {
    let k = key("hung");
    let mut p = spawn(
        &k,
        &["--no-serve", "--expect", "0", "--max-ms", "30000"],
        &[],
    );
    p.wait_line("PRIMARY ready", Duration::from_secs(10))
        .unwrap();
    let t = Instant::now();
    let mut s = spawn(&k, &[], &["x"]);
    let code = s.exit(Duration::from_secs(10));
    let ms = t.elapsed().as_millis();
    let _ = p.child.kill();
    assert_eq!(code, Some(3), "{:?}", s.seen);
    assert!((2900..4500).contains(&(ms as u64)), "{ms} ms");
    println!(
        "RESULT P18.4 primary holds the mutex but serves no pipe: the second start gave up with exit code 3 after {ms} ms (3 s limit), so it never hangs forever: pass"
    );
}

#[test]
fn p18_5_five_simultaneous_starts() {
    let k = key("race");
    let t = Instant::now();
    let mut procs: Vec<Proc> = (0..5)
        .map(|i| {
            spawn(
                &k,
                &["--expect", "4", "--max-ms", "15000"],
                &["race", &i.to_string()],
            )
        })
        .collect();
    let mut primaries = 0;
    let mut secondaries_ok = 0;
    let mut other = 0;
    // The primary stays alive until it got 4 messages; secondaries exit by themselves.
    thread::sleep(Duration::from_millis(100));
    let mut codes = vec![];
    for p in procs.iter_mut() {
        codes.push(p.exit(Duration::from_secs(15)));
    }
    for (p, c) in procs.iter().zip(&codes) {
        if p.seen.iter().any(|l| l.starts_with("PRIMARY ready")) {
            primaries += 1;
            assert_eq!(*c, Some(0), "primary exit: {:?}", p.seen);
            let got = p
                .seen
                .iter()
                .filter(|l| l.starts_with("PRIMARY got"))
                .count();
            assert_eq!(got, 4, "primary got four forwards: {:?}", p.seen);
        } else if *c == Some(0) {
            secondaries_ok += 1;
        } else {
            other += 1;
        }
    }
    let ms = t.elapsed().as_millis();
    assert_eq!((primaries, secondaries_ok, other), (1, 4, 0));
    println!(
        "RESULT P18.5 five processes started at once: exactly 1 primary and 4 secondaries, all 4 forwards received, every process exited 0 within {ms} ms: pass"
    );
}

#[test]
fn p18_6_size_limit() {
    use ams_platform::single_instance::{ForwardError, InstanceNames, forward};
    let k = key("size");
    // A list above the 64 KiB cap is refused before anything is sent (the Windows command line
    // itself is limited to 32767 characters, so a real second start cannot reach it).
    let names = InstanceNames::for_current_user(&k).unwrap();
    let r = forward(&names, &["x".repeat(70_000)], Duration::from_millis(200));
    assert!(matches!(r, Err(ForwardError::TooLarge)), "{r:?}");
    let mut p = spawn(&k, &["--expect", "1", "--max-ms", "8000"], &[]);
    p.wait_line("PRIMARY ready", Duration::from_secs(10))
        .unwrap();
    let ok = "y".repeat(30_000);
    let mut s2 = spawn(&k, &[], &[&ok]);
    assert_eq!(s2.exit(Duration::from_secs(5)), Some(0));
    let g = p
        .wait_line("PRIMARY got #1", Duration::from_secs(5))
        .expect("got");
    assert!(g.len() > 30_000);
    let _ = p.child.kill();
    println!(
        "RESULT P18.6 a 70000-byte argument list is refused inside the second start before anything is sent (ForwardError::TooLarge); a 30000-character argument (near the 32767 command-line limit) is delivered whole: pass"
    );
}
