//! Test bodies shared by the fake and the real implementation of the ports (AMS-D48).
//!
//! Each body is generic over the ports and is called unchanged with a fake and with the real
//! implementation. A body panics when the contract is broken.

use std::ffi::OsString;
use std::path::Path;
use std::time::Duration;

use crate::proc::{CancelToken, RunSpec, Stop};
use ams_core::ports::*;

fn fs_names(v: Vec<&str>) -> Vec<String> {
    v.into_iter().map(String::from).collect()
}

/// TST-44: bounded read and write under a root whose path has spaces and non-ASCII characters;
/// a `..` escape attempt is rejected.
pub fn tst44_bounded_read_write<F: FsPort>(fs: &F) {
    let rel = "sub dir/f\u{fc}r \u{65e5}\u{672c}/note \u{e9}.txt";
    fs.write_new(rel, "hello \u{65e5}\u{672c}".as_bytes())
        .expect("write under the root");
    assert_eq!(
        fs.read(rel, 1024).expect("read back"),
        "hello \u{65e5}\u{672c}".as_bytes()
    );
    assert_eq!(
        fs.list("sub dir").expect("list"),
        fs_names(vec!["f\u{fc}r \u{65e5}\u{672c}"])
    );
    // a second create of the same name is refused, the first content is untouched
    assert_eq!(fs.write_new(rel, b"other"), Err(PortError::AlreadyExists));
    assert_eq!(
        fs.read(rel, 1024).expect("unchanged"),
        "hello \u{65e5}\u{672c}".as_bytes()
    );
    // bounded read
    assert_eq!(fs.read(rel, 4), Err(PortError::TooLarge));
    // escapes: parent traversal, absolute and drive forms, stream separator
    for bad in [
        "../outside.txt",
        "sub dir/../../outside.txt",
        "..\\outside.txt",
        "/outside.txt",
        "\\outside.txt",
        "C:\\Windows\\win.ini",
        "C:outside.txt",
    ] {
        assert_eq!(fs.read(bad, 1024), Err(PortError::Escape), "read {bad}");
        assert_eq!(
            fs.write_new(bad, b"x"),
            Err(PortError::Escape),
            "write {bad}"
        );
    }
    assert_eq!(fs.write_new("a.txt:ams", b"x"), Err(PortError::InvalidName));
    assert_eq!(fs.read("missing.txt", 10), Err(PortError::NotFound));
    // nothing was created by the rejected calls
    assert_eq!(fs.list("").expect("root list"), fs_names(vec!["sub dir"]));
}

/// TST-45: same-directory temporary write, flush, atomic replace of the target, exclusive lock
/// contention, release and reacquire, cleanup of the temporary file.
pub fn tst45_replace_and_locks<F: FsPort>(fs: &F) {
    fs.write_new("cfg/app.toml", b"v = 1").expect("create");
    fs.replace("cfg/app.toml", b"v = 2 # longer content")
        .expect("replace existing");
    assert_eq!(
        fs.read("cfg/app.toml", 1024).expect("read"),
        b"v = 2 # longer content"
    );
    fs.replace("cfg/new.toml", b"fresh")
        .expect("replace creates a missing target");
    assert_eq!(fs.read("cfg/new.toml", 1024).expect("read"), b"fresh");
    assert_eq!(
        fs.list("cfg").expect("list"),
        fs_names(vec!["app.toml", "new.toml"]),
        "no temporary file remains"
    );
    // a failing replace (the target is a directory) leaves the old tree and no temporary file
    let before = fs.digest().expect("digest");
    assert!(fs.replace("cfg", b"x").is_err());
    assert_eq!(fs.digest().expect("digest"), before);
    assert_eq!(
        fs.list("").expect("list root"),
        fs_names(vec!["cfg"]),
        "no temporary file in the root"
    );
    assert_eq!(
        fs.list("cfg").expect("list"),
        fs_names(vec!["app.toml", "new.toml"])
    );
    // lock contention
    let g = fs.lock_exclusive("cfg/app.toml").expect("first lock");
    assert!(
        matches!(fs.lock_exclusive("cfg/app.toml"), Err(PortError::Locked)),
        "second exclusive lock fails"
    );
    let other = fs
        .lock_exclusive("cfg/new.toml")
        .expect("a different name locks independently");
    drop(other);
    drop(g);
    let again = fs
        .lock_exclusive("cfg/app.toml")
        .expect("reacquire after release");
    drop(again);
    assert_eq!(
        fs.list("cfg").expect("lock files are hidden"),
        fs_names(vec!["app.toml", "new.toml"])
    );
}

fn spec(exe: &Path, args: &[&str], timeout: Duration) -> RunSpec {
    RunSpec {
        exe: exe.to_path_buf(),
        args: args.iter().map(OsString::from).collect(),
        cwd: None,
        env: base_env(),
        timeout,
        stdout_cap: 1 << 20,
        stderr_cap: 1 << 20,
    }
}

fn text(b: &[u8]) -> String {
    String::from_utf8_lossy(b).into_owned()
}

/// TST-46: argument array, exit code, separate streams, environment allowlist, timeout and
/// cancellation. `echo` is the path of the `echo-args` helper (the fake only reads its name).
pub fn tst46_process<P: RunPort>(p: &P, echo: &Path) {
    let args = [
        "exit:7",
        "a b",
        "\u{f1}\u{fc}\u{e9}",
        "",
        "x\"y",
        "--flag=1 2",
        "back\\slash\\",
        "\u{65e5}\u{672c}\u{8a9e} \u{1f600}",
    ];
    let o = p
        .run(
            &spec(echo, &args, Duration::from_secs(20)),
            &CancelToken::default(),
        )
        .expect("run");
    let got: Vec<String> = text(&o.stdout)
        .lines()
        .filter_map(|l| l.strip_prefix("ARG:"))
        .map(String::from)
        .collect();
    let want: Vec<String> = args[1..].iter().map(|s| s.to_string()).collect();
    assert_eq!(got, want, "arguments preserved");
    assert_eq!(o.code, Some(7), "non-zero exit code preserved");
    assert_eq!(o.stop, Stop::Exited);
    assert!(
        text(&o.stderr).contains("ERR-MARKER") && !text(&o.stdout).contains("ERR-MARKER"),
        "streams are separate"
    );
    // environment: a sentinel in this process must not reach the child
    unsafe { std::env::set_var("AMS_SENTINEL", "SECRET") };
    let o = p
        .run(
            &spec(echo, &["exit:0"], Duration::from_secs(20)),
            &CancelToken::default(),
        )
        .expect("run");
    assert!(
        text(&o.stdout)
            .lines()
            .any(|l| l == "ENV:AMS_SENTINEL=ABSENT"),
        "only allowlisted environment passes"
    );
    unsafe { std::env::remove_var("AMS_SENTINEL") };
    // timeout kills the child
    let o = p
        .run(
            &spec(echo, &["sleep:60000"], Duration::from_millis(400)),
            &CancelToken::default(),
        )
        .expect("run");
    assert_eq!(o.stop, Stop::Timeout);
    assert!(
        o.elapsed < Duration::from_secs(10),
        "timeout returned in {:?}",
        o.elapsed
    );
    std::thread::sleep(Duration::from_millis(200));
    assert!(!p.is_alive(o.pid), "child is gone after the timeout");
    // cancellation kills the child
    let cancel = CancelToken::default();
    let c2 = cancel.clone();
    let t = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(250));
        c2.cancel();
    });
    let o = p
        .run(
            &spec(echo, &["sleep:60000"], Duration::from_secs(30)),
            &cancel,
        )
        .expect("run");
    let _ = t.join();
    assert_eq!(o.stop, Stop::Cancelled);
    assert!(
        o.elapsed < Duration::from_secs(10),
        "cancel returned in {:?}",
        o.elapsed
    );
    std::thread::sleep(Duration::from_millis(200));
    assert!(!p.is_alive(o.pid), "child is gone after the cancellation");
}

/// A read-only scan service: lists and reads every file through `FsPort` only.
pub fn read_only_scan<F: FsPort>(fs: &F, dir: &str, files: &mut u32) -> PortResult<()> {
    for name in fs.list(dir)? {
        let rel = if dir.is_empty() {
            name.clone()
        } else {
            format!("{dir}/{name}")
        };
        match fs.read(&rel, 1 << 20) {
            Ok(_) => *files += 1,
            Err(PortError::IsDirectory) => read_only_scan(fs, &rel, files)?,
            Err(e) => return Err(e),
        }
    }
    Ok(())
}

/// TST-48: read-only mode purity. A read-only scan leaves the tree digest unchanged and makes no
/// process or network call. `proc` and `net` are the counting wrappers around the ports.
pub fn tst48_read_only_purity<F: FsPort, R: RunPort, N: NetPort>(
    fs: &F,
    proc_calls: &Counting<R>,
    net_calls: &Counting<N>,
) {
    for d in 0..3 {
        for f in 0..10 {
            fs.write_new(
                &format!("scan/d{d}/f{f}.toml"),
                format!("v = {d}{f}").as_bytes(),
            )
            .expect("setup");
        }
    }
    let before = fs.digest().expect("digest");
    let mut files = 0;
    read_only_scan(fs, "scan", &mut files).expect("scan");
    assert_eq!(files, 30, "the scan read every file");
    assert_eq!(
        fs.digest().expect("digest"),
        before,
        "tree digest unchanged by a read-only scan"
    );
    assert_eq!(proc_calls.count(), 0, "no process call in read-only mode");
    assert_eq!(net_calls.count(), 0, "no network call in read-only mode");
    // control: the digest does detect a write
    fs.replace("scan/d0/f0.toml", b"v = changed")
        .expect("control write");
    assert_ne!(
        fs.digest().expect("digest"),
        before,
        "the digest sees a write"
    );
}

// ---------------------------------------------------------------- NetPort bodies (P17)

/// URLs of the paths a network fixture serves. RealNet is tested against a loopback listener,
/// the fake against a route table; both serve the same paths and bodies.
#[derive(Debug)]
pub struct NetFixture {
    /// Base URL without a trailing slash, for example `http://127.0.0.1:41234`.
    pub base: String,
    /// The same host under another name, a different origin (for example `http://localhost:41234`).
    pub other_origin: String,
    /// The size cap the NetPort under test was built with.
    pub max_bytes: usize,
}

/// The payload of `/ok`.
pub const NET_OK_BODY: &[u8] = b"hello";

/// NET-1: the contract of `NetPort::get` under the product defaults (cap, timeouts, https only,
/// no cross-origin redirect). The NetPort must be built with `allow_loopback_http`, a 1 KiB cap and a
/// 600 ms total timeout.
pub fn net_contract<N: NetPort>(net: &N, fx: &NetFixture) {
    let url = |p: &str| format!("{}{}", fx.base, p);
    assert_eq!(
        net.get(&url("/ok")).expect("ok"),
        NET_OK_BODY,
        "plain 200 returns the body"
    );
    assert_eq!(
        net.get(&url("/empty")).expect("empty"),
        Vec::<u8>::new(),
        "an empty 200 is an empty body"
    );
    assert_eq!(
        net.get(&url("/exact")).expect("exact").len(),
        fx.max_bytes,
        "a body of exactly the cap is accepted"
    );
    assert_eq!(
        net.get(&url("/big")),
        Err(PortError::TooLarge),
        "declared length above the cap"
    );
    assert_eq!(
        net.get(&url("/big-nolen")),
        Err(PortError::TooLarge),
        "no length header, body above the cap"
    );
    assert_eq!(
        net.get(&url("/missing")),
        Err(PortError::Http(404)),
        "404 is a status error"
    );
    assert_eq!(
        net.get(&url("/server-error")),
        Err(PortError::Http(500)),
        "500 is a status error"
    );
    assert_eq!(
        net.get(&url("/redir-same")).expect("same-origin redirect"),
        NET_OK_BODY,
        "a same-origin redirect is followed"
    );
    assert_eq!(
        net.get(&url("/redir-rel")).expect("relative redirect"),
        NET_OK_BODY,
        "a relative redirect is followed"
    );
    assert_eq!(
        net.get(&url("/redir-cross")),
        Err(PortError::RedirectRefused),
        "another origin without the flag"
    );
    assert_eq!(
        net.get(&url("/redir-http-other")),
        Err(PortError::SchemeRefused),
        "redirect to plain http on a non-loopback host"
    );
    assert_eq!(
        net.get(&url("/redir-loop")),
        Err(PortError::RedirectLimit),
        "redirect loop hits the limit"
    );
    assert_eq!(
        net.get(&url("/hang")),
        Err(PortError::Timeout),
        "no answer within the time limit"
    );
    assert_eq!(
        net.get(&url("/stall-body")),
        Err(PortError::Timeout),
        "headers sent, body stalls"
    );
    assert_eq!(
        net.get("http://example.invalid/x"),
        Err(PortError::SchemeRefused),
        "plain http to a non-loopback host"
    );
    assert_eq!(
        net.get("ftp://example.invalid/x"),
        Err(PortError::SchemeRefused),
        "ftp"
    );
    assert_eq!(
        net.get("file:///C:/Windows/win.ini"),
        Err(PortError::SchemeRefused),
        "file"
    );
    assert_eq!(
        net.get("http://user:pw@127.0.0.1/x"),
        Err(PortError::SchemeRefused),
        "user info in the URL"
    );
    assert_eq!(
        net.get("not a url"),
        Err(PortError::SchemeRefused),
        "garbage"
    );
}

/// NET-2: with the cross-origin flag the same redirect is followed. X_cross_origin` and `allow_loopback_http`.
pub fn net_cross_origin_flag<N: NetPort>(net: &N, fx: &NetFixture) {
    assert_eq!(
        net.get(&format!("{}/redir-cross", fx.base))
            .expect("flagged redirect"),
        NET_OK_BODY
    );
}

/// NET-3: with the product defaults (no loopback flag), a loopback `http` URL is refused.
pub fn net_default_refuses_http<N: NetPort>(net: &N, fx: &NetFixture) {
    assert_eq!(
        net.get(&format!("{}/ok", fx.base)),
        Err(PortError::SchemeRefused)
    );
}

/// Convenience for the bodies: the environment allowlist for the helper program.
pub fn base_env() -> Vec<(OsString, OsString)> {
    std::env::var_os("SystemRoot")
        .map(|v| vec![(OsString::from("SystemRoot"), v)])
        .unwrap_or_default()
}
