//! P14 (AMS-Q41): the runtime `ModeGate` rejects every mutation in read-only mode.
//! Run: cargo test --release --test p14_modegate -- --nocapture --test-threads=1
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::print_stdout,
    clippy::panic
)] // test code
use std::ffi::OsString;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::Duration;

use ams_core::ports::*;
use ams_platform::caps::ModeSwitch;
use ams_platform::port_bodies::{base_env, read_only_scan};
use ams_platform::ports::*;
use ams_platform::proc::{CancelToken, RunSpec};
use ams_platform::sandbox::Sandbox;

fn echo() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_echo-args"))
}

fn run_spec() -> RunSpec {
    RunSpec {
        exe: echo(),
        args: vec![OsString::from("exit:0")],
        cwd: None,
        env: base_env(),
        timeout: Duration::from_secs(10),
        stdout_cap: 1 << 16,
        stderr_cap: 1 << 16,
    }
}

/// The body: build the gated ports over counting wrappers, so a call that reaches the wrapped implementation
/// is visible, and walk the whole mode cycle.
fn modegate_body<F: FsPort, R: RunPort, N: NetPort>(fs: F, run: R, net: N) -> (u32, u32) {
    // setup happens before the gate exists (the composition root owns the raw ports)
    let fs = Counting::new(fs);
    fs.inner
        .write_new("client/config.toml", b"v = 1")
        .expect("setup");
    fs.calls.store(0, Ordering::SeqCst);
    let (run, net) = (Counting::new(run), Counting::new(net));
    let gate = ModeGate::new_read_only();
    let (gfs, grun, gnet) = (
        Gated::new(&fs, gate.clone()),
        Gated::new(&run, gate.clone()),
        Gated::new(&net, gate.clone()),
    );
    assert!(gate.is_read_only(), "the gate starts read-only");
    let before = fs.digest().expect("digest");

    // every mutation is refused with the stable code and never reaches the wrapped implementation
    assert_eq!(
        gfs.write_new("client/new.toml", b"x"),
        Err(PortError::ReadOnly)
    );
    assert_eq!(
        gfs.replace("client/config.toml", b"v = 2"),
        Err(PortError::ReadOnly)
    );
    assert!(matches!(
        gfs.lock_exclusive("client/config.toml"),
        Err(PortError::ReadOnly)
    ));
    assert!(matches!(
        grun.run(&run_spec(), &CancelToken::default()),
        Err(PortError::ReadOnly)
    ));
    assert_eq!(
        gnet.get("https://example.invalid/"),
        Err(PortError::ReadOnly)
    );
    assert_eq!(
        (fs.count(), run.count(), net.count()),
        (0, 0, 0),
        "no refused call reached a wrapped implementation"
    );
    assert_eq!(
        fs.digest().expect("digest"),
        before,
        "the tree is unchanged"
    );

    // reads pass through the gate
    assert_eq!(gfs.read("client/config.toml", 64).expect("read"), b"v = 1");
    let mut files = 0;
    read_only_scan(&gfs, "client", &mut files).expect("scan");
    assert_eq!(files, 1);

    // the mode switch grants write authority; the same gate object now allows mutations
    let auth = ModeSwitch::grant_write_after_confirmation();
    gate.allow_writes(&auth);
    assert!(!gate.is_read_only());
    gfs.replace("client/config.toml", b"v = 2")
        .expect("write allowed after the switch");
    assert_ne!(fs.digest().expect("digest"), before);
    gnet.get("https://example.invalid/")
        .expect("network call allowed after the switch");

    // switching back is effective immediately
    gate.deny_writes();
    assert_eq!(
        gfs.replace("client/config.toml", b"v = 3"),
        Err(PortError::ReadOnly)
    );
    assert_eq!(fs.read("client/config.toml", 64).expect("read"), b"v = 2");
    (fs.count(), net.count())
}

#[test]
fn modegate_fake() {
    let (fs_calls, net_calls) = modegate_body(FakeFs::new(), FakeRun::new(), FakeNet);
    println!(
        "RESULT P14.1 ModeGate body over FakeFs, FakeRun, FakeNet: pass; inner calls after the cycle: fs={fs_calls} net={net_calls}"
    );
}

#[test]
fn modegate_real() {
    let sb = Sandbox::new("p14");
    let (fs_calls, net_calls) = modegate_body(RealFs::open(&sb.root).unwrap(), RealRun, FakeNet);
    println!(
        "RESULT P14.1 ModeGate body over RealFs, RealRun, FakeNet: pass; inner calls after the cycle: fs={fs_calls} net={net_calls}"
    );
}

/// Clones of the gate share one mode; after `deny_writes` returns, no mutation from any thread
/// lands. Four writers run while the main thread flips the mode.
#[test]
fn modegate_flip_under_concurrency() {
    let sb = Sandbox::new("p14c");
    let fs = Arc::new(RealFs::open(&sb.root).unwrap());
    let gate = ModeGate::new_read_only();
    gate.allow_writes(&ModeSwitch::grant_write_after_confirmation());
    let stop = Arc::new(AtomicBool::new(false));
    let landed_after_flip = Arc::new(AtomicU32::new(0));
    let flipped = Arc::new(AtomicBool::new(false));
    let written = Arc::new(AtomicU32::new(0));
    let mut hs = vec![];
    for t in 0..4 {
        let gfs = Gated::new(fs.clone(), gate.clone());
        let (stop, la, fl, w) = (
            stop.clone(),
            landed_after_flip.clone(),
            flipped.clone(),
            written.clone(),
        );
        hs.push(std::thread::spawn(move || {
            let mut i = 0;
            while !stop.load(Ordering::SeqCst) {
                let after = fl.load(Ordering::SeqCst); // read the flag BEFORE the call
                let r = gfs.write_new(&format!("t{t}/f{i}.txt"), b"x");
                if r.is_ok() {
                    w.fetch_add(1, Ordering::SeqCst);
                    if after {
                        la.fetch_add(1, Ordering::SeqCst);
                    }
                }
                i += 1;
            }
        }));
    }
    std::thread::sleep(Duration::from_millis(300));
    gate.deny_writes();
    flipped.store(true, Ordering::SeqCst);
    std::thread::sleep(Duration::from_millis(300));
    stop.store(true, Ordering::SeqCst);
    for h in hs {
        h.join().unwrap();
    }
    let n = written.load(Ordering::SeqCst);
    let late = landed_after_flip.load(Ordering::SeqCst);
    println!(
        "RESULT P14.2 4 writer threads, mode flipped to read-only after 300 ms: {n} writes landed before the flip, {late} landed after it"
    );
    assert!(n > 0);
    assert_eq!(late, 0);
}
