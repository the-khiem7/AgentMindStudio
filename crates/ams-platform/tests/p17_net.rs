#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::print_stdout,
    clippy::panic,
    clippy::field_reassign_with_default
)] // test code
#![allow(unsafe_code)] // the proxy test sets process environment variables
//! P17 (AMS-Q9, GT-01): the real `NetPort` against a loopback listener and one public endpoint.
//! Run: cargo test --release -p ams-platform --test p17_net -- --nocapture --test-threads=1
use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use ams_core::ports::*;
use ams_platform::port_bodies::*;
use ams_platform::ports::*;

const CAP: usize = 1024;

struct Server {
    tcp: u16,
    stop: Arc<AtomicBool>,
}

impl Server {
    fn start() -> Server {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let tcp: u16 = l
            .local_addr()
            .unwrap()
            .to_string()
            .rsplit(':')
            .next()
            .unwrap()
            .parse()
            .unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let s2 = stop.clone();
        thread::spawn(move || {
            for conn in l.incoming() {
                if s2.load(Ordering::SeqCst) {
                    break;
                }
                if let Ok(c) = conn {
                    thread::spawn(move || handle(c, tcp));
                }
            }
        });
        Server { tcp, stop }
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        let _ = TcpStream::connect(("127.0.0.1", self.tcp));
    }
}

fn resp(c: &mut TcpStream, status: &str, extra: &str, body: &[u8], with_len: bool) {
    let mut head = format!("HTTP/1.1 {status}\r\n{extra}Connection: close\r\n");
    if with_len {
        head.push_str(&format!("Content-Length: {}\r\n", body.len()));
    }
    head.push_str("\r\n");
    let _ = c.write_all(head.as_bytes());
    let _ = c.write_all(body);
}

fn handle(mut c: TcpStream, tcp: u16) {
    let mut buf = [0u8; 2048];
    let n = c.read(&mut buf).unwrap_or(0);
    let req = String::from_utf8_lossy(&buf[..n]).to_string();
    let path = req.split_whitespace().nth(1).unwrap_or("/").to_string();
    match path.as_str() {
        "/ok" => resp(&mut c, "200 OK", "", NET_OK_BODY, true),
        "/empty" => resp(&mut c, "200 OK", "", b"", true),
        "/exact" => resp(&mut c, "200 OK", "", &vec![b'x'; CAP], true),
        "/big" => resp(&mut c, "200 OK", "", &vec![b'x'; CAP * 4], true),
        "/big-nolen" => resp(&mut c, "200 OK", "", &vec![b'x'; CAP * 4], false),
        "/server-error" => resp(&mut c, "500 Internal Server Error", "", b"boom", true),
        "/redir-same" => resp(&mut c, "302 Found", "Location: /ok\r\n", b"", true),
        "/redir-rel" => resp(
            &mut c,
            "301 Moved Permanently",
            "Location: ok\r\n",
            b"",
            true,
        ),
        "/redir-cross" => resp(
            &mut c,
            "302 Found",
            &format!("Location: http://localhost:{tcp}/ok\r\n"),
            b"",
            true,
        ),
        "/redir-http-other" => resp(
            &mut c,
            "302 Found",
            "Location: http://example.invalid/ok\r\n",
            b"",
            true,
        ),
        "/redir-loop" => resp(&mut c, "302 Found", "Location: /redir-loop\r\n", b"", true),
        "/hang" => thread::sleep(Duration::from_millis(3000)),
        "/stall-body" => {
            let _ = c.write_all(
                b"HTTP/1.1 200 OK\r\nContent-Length: 100\r\nConnection: close\r\n\r\npartial",
            );
            let _ = c.flush();
            thread::sleep(Duration::from_millis(3000));
        }
        _ => resp(&mut c, "404 Not Found", "", b"nope", true),
    }
}

fn cfg(loopback: bool, cross: bool) -> NetConfig {
    NetConfig {
        allow_loopback_http: loopback,
        follow_cross_origin: cross,
        max_bytes: CAP,
        connect_timeout: Duration::from_millis(400),
        total_timeout: Duration::from_millis(600),
        max_redirects: 3,
        proxy: ProxyMode::Direct,
        ..NetConfig::default()
    }
}

fn fixture(tcp: u16) -> NetFixture {
    NetFixture {
        base: format!("http://127.0.0.1:{tcp}"),
        other_origin: format!("http://localhost:{tcp}"),
        max_bytes: CAP,
    }
}

fn routes(tcp: u16) -> BTreeMap<String, Reply> {
    let mut m = BTreeMap::new();
    m.insert("/ok".into(), Reply::Body(NET_OK_BODY.to_vec()));
    m.insert("/empty".into(), Reply::Body(vec![]));
    m.insert("/exact".into(), Reply::Body(vec![b'x'; CAP]));
    m.insert("/big".into(), Reply::Body(vec![b'x'; CAP * 4]));
    m.insert("/big-nolen".into(), Reply::Body(vec![b'x'; CAP * 4]));
    m.insert("/server-error".into(), Reply::Status(500));
    m.insert("/redir-same".into(), Reply::Redirect("/ok".into()));
    m.insert("/redir-rel".into(), Reply::Redirect("ok".into()));
    m.insert(
        "/redir-cross".into(),
        Reply::Redirect(format!("http://localhost:{tcp}/ok")),
    );
    m.insert(
        "/redir-http-other".into(),
        Reply::Redirect("http://example.invalid/ok".into()),
    );
    m.insert("/redir-loop".into(), Reply::Redirect("/redir-loop".into()));
    m.insert("/hang".into(), Reply::Hang);
    m.insert("/stall-body".into(), Reply::Hang);
    m
}

#[test]
fn net_contract_fake() {
    let fx = fixture(41000);
    net_contract(&ScriptedNet::new(cfg(true, false), routes(41000)), &fx);
    net_cross_origin_flag(&ScriptedNet::new(cfg(true, true), routes(41000)), &fx);
    net_default_refuses_http(&ScriptedNet::new(cfg(false, false), routes(41000)), &fx);
    println!("RESULT P17.1 NetPort bodies NET-1, NET-2, NET-3 against ScriptedNet: pass");
}

#[test]
fn net_contract_real_loopback() {
    let s = Server::start();
    let fx = fixture(s.tcp);
    let t = Instant::now();
    net_contract(&RealNet::new(cfg(true, false)).unwrap(), &fx);
    let d1 = t.elapsed();
    net_cross_origin_flag(&RealNet::new(cfg(true, true)).unwrap(), &fx);
    net_default_refuses_http(&RealNet::new(cfg(false, false)).unwrap(), &fx);
    println!(
        "RESULT P17.2 NetPort bodies NET-1, NET-2, NET-3 against RealNet and a 127.0.0.1 listener: pass (NET-1 took {} ms including two 600 ms timeouts)",
        d1.as_millis()
    );
}

#[test]
fn timeout_is_bounded() {
    let s = Server::start();
    let net = RealNet::new(cfg(true, false)).unwrap();
    let t = Instant::now();
    let r = net.get(&format!("http://127.0.0.1:{}/hang", s.tcp));
    let ms = t.elapsed().as_millis();
    assert_eq!(r, Err(PortError::Timeout));
    assert!((500..1500).contains(&ms), "timeout fired at {ms} ms");
    let t = Instant::now();
    let mut slow = cfg(true, false);
    slow.connect_timeout = Duration::from_secs(5);
    slow.total_timeout = Duration::from_secs(8);
    let r = RealNet::new(slow).unwrap().get("http://127.0.0.1:1/x");
    let ms2 = t.elapsed().as_millis();
    assert_eq!(r, Err(PortError::Network));
    println!(
        "RESULT P17.3 total timeout 600 ms fired at {ms} ms; a refused connection to a closed loopback address returned Network after {ms2} ms: pass"
    );
}

/// The proxy behaviour: an explicit proxy and the environment are honoured, loopback is not exempt.
#[test]
fn proxy_behaviour() {
    let s = Server::start();
    let url = format!("http://127.0.0.1:{}/ok", s.tcp);
    let mut c = cfg(true, false);
    c.proxy = ProxyMode::Explicit("http://127.0.0.1:1".into());
    c.connect_timeout = Duration::from_secs(5);
    c.total_timeout = Duration::from_secs(8);
    let via_dead_proxy = RealNet::new(c).unwrap().get(&url);
    let from_env = || {
        let mut c = cfg(true, false);
        c.proxy = ProxyMode::FromEnv;
        c.connect_timeout = Duration::from_secs(5);
        c.total_timeout = Duration::from_secs(8);
        RealNet::new(c).unwrap()
    };
    unsafe {
        std::env::set_var("HTTP_PROXY", "http://127.0.0.1:1");
    }
    let env_dead = from_env().get(&url);
    unsafe {
        std::env::set_var("NO_PROXY", "127.0.0.1");
    }
    let env_no_proxy = from_env().get(&url);
    unsafe {
        std::env::remove_var("NO_PROXY");
    }
    let direct_with_env = RealNet::new(cfg(true, false)).unwrap().get(&url);
    unsafe {
        std::env::remove_var("HTTP_PROXY");
    }
    println!(
        "OBSERVED explicit dead proxy: {via_dead_proxy:?}; HTTP_PROXY dead: {env_dead:?}; HTTP_PROXY dead plus NO_PROXY=127.0.0.1: {env_no_proxy:?}; Direct with HTTP_PROXY set: {direct_with_env:?}"
    );
    assert_eq!(via_dead_proxy, Err(PortError::Network));
    assert_eq!(env_dead, Err(PortError::Network));
    assert_eq!(env_no_proxy.as_deref(), Ok(NET_OK_BODY));
    assert_eq!(direct_with_env.as_deref(), Ok(NET_OK_BODY));
    println!(
        "RESULT P17.4 proxy: explicit and HTTP_PROXY honoured (dead proxy gives Network), NO_PROXY exempts, Direct ignores the environment: pass"
    );
}

const PUBLIC_URL: &str = "https://api.github.com/repos/cli/cli/releases/latest";

/// One public HTTPS endpoint (the GitHub Releases API used by the update check). Needs internet.
#[test]
#[ignore = "needs the public internet; run with --run-ignored"]
fn public_github_releases() {
    let net = RealNet::new(NetConfig::default()).unwrap();
    let t = Instant::now();
    let r = net.get(PUBLIC_URL);
    let ms = t.elapsed().as_millis();
    let body = match r {
        Ok(b) => b,
        Err(e) => {
            println!("RESULT P17.5 public endpoint: FAILED {e:?} after {ms} ms");
            panic!("{e:?}");
        }
    };
    let v: serde_json::Value = serde_json::from_slice(&body).expect("json");
    assert!(v["tag_name"].as_str().is_some());
    assert_eq!(
        net.get("http://api.github.com/repos/cli/cli/releases/latest"),
        Err(PortError::SchemeRefused)
    );
    let mut small = NetConfig::default();
    small.max_bytes = 100;
    assert_eq!(
        RealNet::new(small).unwrap().get(PUBLIC_URL),
        Err(PortError::TooLarge)
    );
    let mut fast = NetConfig::default();
    fast.total_timeout = Duration::from_millis(1);
    assert_eq!(
        RealNet::new(fast).unwrap().get(PUBLIC_URL),
        Err(PortError::Timeout)
    );
    println!(
        "RESULT P17.5 GET {PUBLIC_URL} -> {} bytes in {ms} ms (tag_name present), http refused, 100-byte cap gives TooLarge, 1 ms limit gives Timeout: pass",
        body.len()
    );
}

/// Observation only: a public URL that redirects. `github.com/cli/cli/releases/latest` redirects to a tag page on the same origin.
#[test]
#[ignore = "needs the public internet; run with --run-ignored"]
fn public_redirect_observation() {
    let net = RealNet::new(NetConfig::default()).unwrap();
    let r = net.get("https://github.com/cli/cli/releases/latest");
    println!(
        "OBSERVED https://github.com/cli/cli/releases/latest -> {:?}",
        r.as_ref().map(|b| b.len())
    );
    let r2 = net.get("https://api.github.com/repos/cli/cli/releases/latest/");
    println!(
        "OBSERVED trailing-slash release API URL -> {:?}",
        r2.as_ref().map(|b| b.len())
    );
}
