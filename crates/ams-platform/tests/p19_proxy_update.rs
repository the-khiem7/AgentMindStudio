#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)] // test code
//! P19 (AMS-D25, AMS-D48, AMS-Q71): the proxy choice and the update check over the real network
//! port, against listeners on 127.0.0.1 only. The public GitHub call is an ignored test in
//! `update.rs`.
//! Run: cargo test -p ams-platform --test p19_proxy_update
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use ams_core::ports::NetConfig;
use ams_platform::netproxy::{
    EnvProxy, NetSetupError, ProxyError, UserProxySetting, real_net_with,
};
use ams_platform::update::{RepoRef, UpdateChecker, UpdateError, UpdateStatus, update_net_config};

const RELEASE: &str = r#"{"tag_name":"v9.0.0","html_url":"https://github.com/o/r/releases/tag/v9.0.0","draft":false,"prerelease":false}"#;

/// Reads one request head (up to the blank line); None when the peer closed or timed out.
fn read_request(c: &mut TcpStream) -> Option<String> {
    let mut head = Vec::new();
    let mut buf = [0u8; 1024];
    while !head.windows(4).any(|w| w == b"\r\n\r\n") {
        let n = c.read(&mut buf).ok().filter(|n| *n > 0)?;
        head.extend_from_slice(&buf[..n]);
    }
    Some(String::from_utf8_lossy(&head).into_owned())
}

/// A listener that answers every request with one fixed status and body and records the request
/// lines it saw.
struct Server {
    port: u16,
    seen: Arc<Mutex<Vec<String>>>,
    stop: Arc<AtomicBool>,
}

impl Server {
    fn start(status: &'static str, body: &'static str) -> Server {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let seen = Arc::new(Mutex::new(Vec::new()));
        let stop = Arc::new(AtomicBool::new(false));
        let (seen2, stop2) = (seen.clone(), stop.clone());
        thread::spawn(move || {
            for conn in listener.incoming() {
                if stop2.load(Ordering::SeqCst) {
                    break;
                }
                let Ok(mut c) = conn else { continue };
                let seen = seen2.clone();
                thread::spawn(move || {
                    let _ = c.set_read_timeout(Some(Duration::from_secs(5)));
                    loop {
                        let Some(req) = read_request(&mut c) else {
                            return;
                        };
                        let line = req.lines().next().unwrap_or("").to_string();
                        let is_connect = line.starts_with("CONNECT ");
                        seen.lock().unwrap().push(line);
                        if is_connect {
                            // An HTTP proxy opens a tunnel first; the real request follows on it.
                            let _ = c.write_all(b"HTTP/1.1 200 Connection established\r\n\r\n");
                            continue;
                        }
                        let head = format!(
                            "HTTP/1.1 {status}\r\nConnection: close\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n",
                            body.len()
                        );
                        let _ = c.write_all(head.as_bytes());
                        let _ = c.write_all(body.as_bytes());
                        return;
                    }
                });
            }
        });
        Server { port, seen, stop }
    }

    fn requests(&self) -> Vec<String> {
        self.seen.lock().unwrap().clone()
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        let _ = TcpStream::connect(("127.0.0.1", self.port));
    }
}

fn loopback_cfg() -> NetConfig {
    NetConfig {
        allow_loopback_http: true,
        total_timeout: Duration::from_secs(5),
        ..update_net_config()
    }
}

fn checker(
    env: &EnvProxy,
    user: &UserProxySetting,
    base: &str,
) -> UpdateChecker<ams_platform::ports::RealNet> {
    let net = real_net_with(loopback_cfg(), env, user, false, "localhost").unwrap();
    UpdateChecker::new(net, RepoRef::new("o", "r").unwrap()).with_api_base(base)
}

fn user_proxy(port: u16) -> UserProxySetting {
    UserProxySetting {
        enabled: true,
        server: Some(format!("127.0.0.1:{port}")),
        ..Default::default()
    }
}

#[test]
fn a_direct_check_reaches_the_release_endpoint_and_reports_the_update() {
    let api = Server::start("200 OK", RELEASE);
    let c = checker(
        &EnvProxy::default(),
        &UserProxySetting::default(),
        &format!("http://127.0.0.1:{}", api.port),
    );
    let report = c.check("0.1.0").unwrap();
    assert_eq!(report.status, UpdateStatus::UpdateAvailable);
    assert_eq!(report.latest, "9.0.0");
    assert_eq!(
        report.page_url,
        "https://github.com/o/r/releases/tag/v9.0.0"
    );
    assert_eq!(api.requests(), ["GET /repos/o/r/releases/latest HTTP/1.1"]);
}

#[test]
fn the_per_user_proxy_setting_sends_the_request_through_the_proxy() {
    let proxy = Server::start("200 OK", RELEASE);
    // Nothing listens on localhost:8080, so only the proxy can answer.
    let c = checker(
        &EnvProxy::default(),
        &user_proxy(proxy.port),
        "http://localhost:8080",
    );
    let report = c.check("0.1.0").unwrap();
    assert_eq!(report.status, UpdateStatus::UpdateAvailable);
    let seen = proxy.requests();
    // The client asks the proxy for a tunnel to the API host, then sends the request through it.
    assert_eq!(seen[0], "CONNECT localhost:8080 HTTP/1.1", "{seen:?}");
    assert_eq!(
        seen[1], "GET /repos/o/r/releases/latest HTTP/1.1",
        "{seen:?}"
    );
}

#[test]
fn the_bypass_list_skips_the_proxy() {
    let proxy = Server::start("500 Internal Server Error", "{}");
    let api = Server::start("200 OK", RELEASE);
    let mut user = user_proxy(proxy.port);
    user.bypass = Some("127.0.0.1".into());
    let net = real_net_with(
        loopback_cfg(),
        &EnvProxy::default(),
        &user,
        false,
        "127.0.0.1",
    )
    .unwrap();
    let c = UpdateChecker::new(net, RepoRef::new("o", "r").unwrap())
        .with_api_base(&format!("http://127.0.0.1:{}", api.port));
    assert_eq!(
        c.check("0.1.0").unwrap().status,
        UpdateStatus::UpdateAvailable
    );
    assert!(proxy.requests().is_empty());
    assert_eq!(api.requests().len(), 1);
}

#[test]
fn a_closed_proxy_is_a_network_error_with_a_hint_not_a_hang() {
    // Bind and drop to get a port nothing listens on.
    let port = TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let c = checker(
        &EnvProxy::default(),
        &user_proxy(port),
        "http://localhost:8080",
    );
    let e = c.check("0.1.0").unwrap_err();
    assert_eq!(e, UpdateError::Network);
    assert!(e.to_string().contains("proxy setting"));
}

#[test]
fn http_403_and_429_from_the_update_check_mean_try_later() {
    for status in ["403 Forbidden", "429 Too Many Requests"] {
        let api = Server::start(status, r#"{"message":"rate limit exceeded"}"#);
        let c = checker(
            &EnvProxy::default(),
            &UserProxySetting::default(),
            &format!("http://127.0.0.1:{}", api.port),
        );
        let e = c.check("0.1.0").unwrap_err();
        assert_eq!(e, UpdateError::TryLater, "{status}");
        assert!(!e.to_string().contains("rate limit exceeded"));
    }
}

#[test]
fn http_500_is_a_network_error_and_404_is_no_release() {
    let api = Server::start("500 Internal Server Error", "{}");
    let c = checker(
        &EnvProxy::default(),
        &UserProxySetting::default(),
        &format!("http://127.0.0.1:{}", api.port),
    );
    assert_eq!(c.check("0.1.0").unwrap_err(), UpdateError::Network);
    let api = Server::start("404 Not Found", "{}");
    let c = checker(
        &EnvProxy::default(),
        &UserProxySetting::default(),
        &format!("http://127.0.0.1:{}", api.port),
    );
    assert_eq!(c.check("0.1.0").unwrap_err().code(), "AMS-PLT-014");
}

#[test]
fn a_script_address_stops_the_net_client_with_the_clear_message() {
    let user = UserProxySetting {
        auto_config_url: Some("http://wpad.example/proxy.pac".into()),
        ..Default::default()
    };
    let err = real_net_with(
        NetConfig::default(),
        &EnvProxy::default(),
        &user,
        true,
        "api.github.com",
    )
    .unwrap_err();
    assert_eq!(err, NetSetupError::Proxy(ProxyError::ScriptUnsupported));
    assert!(err.to_string().contains("proxy configuration script"));
}

#[test]
fn a_response_over_the_size_limit_is_refused() {
    let big: &'static str = Box::leak("x".repeat(2 * 1024 * 1024).into_boxed_str());
    let api = Server::start("200 OK", big);
    let c = checker(
        &EnvProxy::default(),
        &UserProxySetting::default(),
        &format!("http://127.0.0.1:{}", api.port),
    );
    assert_eq!(c.check("0.1.0").unwrap_err().code(), "AMS-PLT-014");
}
