//! Proxy selection for `RealNet` (AMS-D48, AMS-Q71).
//!
//! Order: a proxy environment variable (`ALL_PROXY`, `HTTPS_PROXY`, `HTTP_PROXY`; `NO_PROXY` lists
//! the exemptions) overrides everything. Without one, the per-user Windows setting (Internet
//! Options: `ProxyEnable`, `ProxyServer`, `ProxyOverride`, `AutoConfigURL`) is used: a fixed
//! server becomes `ProxyMode::Explicit`, a bypass-list match or no setting gives direct access, and
//! a script address (`AutoConfigURL`) is refused with a clear message because AMS does not run
//! proxy scripts.
//!
//! The decision is a pure function of the two inputs (`resolve_proxy`), so it is tested without
//! touching the process environment or the registry.

use std::io;

use ams_core::ports::{NetConfig, PortError, ProxyMode};

use crate::ports::RealNet;
use crate::winenv::{Hive, read_dword, read_string};

const INTERNET_SETTINGS: &str = r"Software\Microsoft\Windows\CurrentVersion\Internet Settings";

/// Why a proxy could not be chosen. The text is for the user; it never holds an address.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ProxyError {
    /// AMS-PLT-001: the Windows setting names an automatic configuration script.
    #[error(
        "AMS-PLT-001: Windows is set to use a proxy configuration script, which AMS does not support. Set the HTTPS_PROXY environment variable to a fixed proxy address, or turn the script off in Windows Internet Options."
    )]
    ScriptUnsupported,
    /// AMS-PLT-002: the Windows setting names only a SOCKS proxy.
    #[error(
        "AMS-PLT-002: Windows is set to use a SOCKS proxy, which AMS does not support. Set the HTTPS_PROXY environment variable to an HTTP proxy address."
    )]
    SocksUnsupported,
    /// AMS-PLT-003: the Windows setting could not be read or its server value is not an address.
    #[error("AMS-PLT-003: the Windows proxy setting could not be read or is not valid.")]
    Unreadable,
}

impl ProxyError {
    /// The stable code of the error.
    pub fn code(&self) -> &'static str {
        match self {
            ProxyError::ScriptUnsupported => "AMS-PLT-001",
            ProxyError::SocksUnsupported => "AMS-PLT-002",
            ProxyError::Unreadable => "AMS-PLT-003",
        }
    }
}

/// Failure to build a `RealNet` with the chosen proxy.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum NetSetupError {
    #[error(transparent)]
    Proxy(#[from] ProxyError),
    #[error("AMS-PLT-004: the network client could not be created ({0:?}).")]
    Port(PortError),
}

/// The proxy environment variables, as read once.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EnvProxy {
    pub all: Option<String>,
    pub https: Option<String>,
    pub http: Option<String>,
    pub no_proxy: Option<String>,
}

impl EnvProxy {
    /// Reads the variables through `lookup` (upper-case name first, then lower-case).
    pub fn from_lookup(lookup: impl Fn(&str) -> Option<String>) -> Self {
        let get = |name: &str| {
            lookup(name)
                .or_else(|| lookup(&name.to_ascii_lowercase()))
                .filter(|v| !v.trim().is_empty())
        };
        EnvProxy {
            all: get("ALL_PROXY"),
            https: get("HTTPS_PROXY"),
            http: get("HTTP_PROXY"),
            no_proxy: get("NO_PROXY"),
        }
    }

    /// Reads the variables of this process.
    pub fn from_process_env() -> Self {
        Self::from_lookup(|k| std::env::var(k).ok())
    }

    /// True when a proxy variable (not only `NO_PROXY`) is set.
    pub fn has_proxy(&self) -> bool {
        self.all.is_some() || self.https.is_some() || self.http.is_some()
    }
}

/// The per-user Internet Options values that decide the proxy.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UserProxySetting {
    /// `ProxyEnable` is 1.
    pub enabled: bool,
    /// `ProxyServer`: `host:port` or `http=host:port;https=host:port;socks=host:port`.
    pub server: Option<String>,
    /// `ProxyOverride`: `;`-separated host patterns and `<local>`.
    pub bypass: Option<String>,
    /// `AutoConfigURL`: the proxy script address.
    pub auto_config_url: Option<String>,
}

/// Reads the per-user setting from the registry (read only).
pub fn read_user_proxy_setting() -> io::Result<UserProxySetting> {
    let nonempty = |s: Option<String>| s.filter(|v| !v.trim().is_empty());
    Ok(UserProxySetting {
        enabled: read_dword(Hive::CurrentUser, INTERNET_SETTINGS, "ProxyEnable")?.unwrap_or(0) == 1,
        server: nonempty(read_string(
            Hive::CurrentUser,
            INTERNET_SETTINGS,
            "ProxyServer",
        )?),
        bypass: nonempty(read_string(
            Hive::CurrentUser,
            INTERNET_SETTINGS,
            "ProxyOverride",
        )?),
        auto_config_url: nonempty(read_string(
            Hive::CurrentUser,
            INTERNET_SETTINGS,
            "AutoConfigURL",
        )?),
    })
}

/// Case-insensitive `*` wildcard match of a bypass pattern against a host name.
fn wildcard_match(pattern: &str, host: &str) -> bool {
    let p: Vec<char> = pattern.to_lowercase().chars().collect();
    let h: Vec<char> = host.to_lowercase().chars().collect();
    let (mut pi, mut hi) = (0usize, 0usize);
    let (mut star, mut mark) = (None, 0usize);
    while hi < h.len() {
        if pi < p.len() && p[pi] == '*' {
            star = Some(pi);
            mark = hi;
            pi += 1;
        } else if pi < p.len() && p[pi] == h[hi] {
            pi += 1;
            hi += 1;
        } else if let Some(s) = star {
            pi = s + 1;
            mark += 1;
            hi = mark;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
}

/// True when the `ProxyOverride` list exempts `host`.
fn bypassed(list: &str, host: &str) -> bool {
    list.split(';').map(str::trim).any(|entry| {
        if entry.is_empty() {
            false
        } else if entry.eq_ignore_ascii_case("<local>") {
            !host.contains('.')
        } else {
            // A port or scheme in the entry is not part of the host match.
            let entry = entry.rsplit("://").next().unwrap_or(entry);
            let entry = entry.split(':').next().unwrap_or(entry);
            wildcard_match(entry, host)
        }
    })
}

fn with_scheme(server: &str) -> String {
    if server.contains("://") {
        server.to_string()
    } else {
        format!("http://{server}")
    }
}

/// Picks the proxy server entry for a target out of a `ProxyServer` value.
fn pick_server(value: &str, https_target: bool) -> Result<Option<String>, ProxyError> {
    let value = value.trim();
    if value.is_empty() {
        return Ok(None);
    }
    if !value.contains('=') {
        return Ok(Some(with_scheme(value)));
    }
    let mut http = None;
    let mut https = None;
    let mut socks = false;
    for part in value.split(';').map(str::trim).filter(|p| !p.is_empty()) {
        match part.split_once('=') {
            Some((scheme, addr)) if scheme.eq_ignore_ascii_case("http") => http = Some(addr),
            Some((scheme, addr)) if scheme.eq_ignore_ascii_case("https") => https = Some(addr),
            Some((scheme, _)) if scheme.to_ascii_lowercase().starts_with("socks") => socks = true,
            Some(_) => {}
            None => return Err(ProxyError::Unreadable),
        }
    }
    let chosen = if https_target { https } else { http };
    match chosen {
        Some(addr) if !addr.is_empty() => Ok(Some(with_scheme(addr))),
        _ if socks && http.is_none() && https.is_none() => Err(ProxyError::SocksUnsupported),
        _ => Ok(None),
    }
}

/// Chooses the proxy for one request target. Pure: no environment, no registry.
pub fn resolve_proxy(
    env: &EnvProxy,
    user: &UserProxySetting,
    https_target: bool,
    host: &str,
) -> Result<ProxyMode, ProxyError> {
    if env.has_proxy() {
        // `RealNet` reads the same variables, including NO_PROXY, when it is built.
        return Ok(ProxyMode::FromEnv);
    }
    if user.auto_config_url.is_some() {
        return Err(ProxyError::ScriptUnsupported);
    }
    if !user.enabled {
        return Ok(ProxyMode::Direct);
    }
    let Some(server) = user.server.as_deref() else {
        return Ok(ProxyMode::Direct);
    };
    if user.bypass.as_deref().is_some_and(|b| bypassed(b, host)) {
        return Ok(ProxyMode::Direct);
    }
    match pick_server(server, https_target)? {
        Some(url) => Ok(ProxyMode::Explicit(url)),
        None => Ok(ProxyMode::Direct),
    }
}

/// Builds a `RealNet` for requests to `target_url` using the environment override and the
/// per-user Windows setting. The proxy field of `cfg` is replaced by the chosen mode.
pub fn real_net_for(cfg: NetConfig, target_url: &str) -> Result<RealNet, NetSetupError> {
    let parsed =
        url::Url::parse(target_url).map_err(|_| NetSetupError::Port(PortError::SchemeRefused))?;
    let host = parsed.host_str().unwrap_or_default().to_string();
    let env = EnvProxy::from_process_env();
    let user = if env.has_proxy() {
        UserProxySetting::default()
    } else {
        read_user_proxy_setting().map_err(|_| ProxyError::Unreadable)?
    };
    real_net_with(cfg, &env, &user, parsed.scheme() == "https", &host)
}

/// Same as `real_net_for` with the inputs given, for tests.
pub fn real_net_with(
    mut cfg: NetConfig,
    env: &EnvProxy,
    user: &UserProxySetting,
    https_target: bool,
    host: &str,
) -> Result<RealNet, NetSetupError> {
    cfg.proxy = resolve_proxy(env, user, https_target, host)?;
    RealNet::new(cfg).map_err(NetSetupError::Port)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn user(server: &str) -> UserProxySetting {
        UserProxySetting {
            enabled: true,
            server: Some(server.to_string()),
            ..Default::default()
        }
    }

    fn resolve(env: &EnvProxy, u: &UserProxySetting) -> Result<ProxyMode, ProxyError> {
        resolve_proxy(env, u, true, "api.github.com")
    }

    #[test]
    fn nothing_set_is_direct() {
        assert_eq!(
            resolve(&EnvProxy::default(), &UserProxySetting::default()),
            Ok(ProxyMode::Direct)
        );
    }

    #[test]
    fn a_fixed_server_becomes_explicit_with_http_scheme() {
        assert_eq!(
            resolve(&EnvProxy::default(), &user("proxy.corp:8080")),
            Ok(ProxyMode::Explicit("http://proxy.corp:8080".into()))
        );
    }

    #[test]
    fn a_disabled_setting_is_ignored() {
        let mut u = user("proxy.corp:8080");
        u.enabled = false;
        assert_eq!(resolve(&EnvProxy::default(), &u), Ok(ProxyMode::Direct));
    }

    #[test]
    fn the_per_scheme_list_picks_the_entry_of_the_target() {
        let u = user("http=a:1;https=b:2;ftp=c:3");
        assert_eq!(
            resolve_proxy(&EnvProxy::default(), &u, true, "x.test"),
            Ok(ProxyMode::Explicit("http://b:2".into()))
        );
        assert_eq!(
            resolve_proxy(&EnvProxy::default(), &u, false, "x.test"),
            Ok(ProxyMode::Explicit("http://a:1".into()))
        );
    }

    #[test]
    fn a_list_without_the_scheme_is_direct_and_socks_only_is_refused() {
        assert_eq!(
            resolve_proxy(&EnvProxy::default(), &user("http=a:1"), true, "x.test"),
            Ok(ProxyMode::Direct)
        );
        assert_eq!(
            resolve(&EnvProxy::default(), &user("socks=s:1080")),
            Err(ProxyError::SocksUnsupported)
        );
    }

    #[test]
    fn the_bypass_list_gives_direct_access() {
        let mut u = user("proxy.corp:8080");
        u.bypass = Some("*.corp.example;10.*;<local>".into());
        for host in ["git.corp.example", "10.1.2.3", "intranet"] {
            assert_eq!(
                resolve_proxy(&EnvProxy::default(), &u, true, host),
                Ok(ProxyMode::Direct),
                "{host}"
            );
        }
        assert_eq!(
            resolve_proxy(&EnvProxy::default(), &u, true, "api.github.com"),
            Ok(ProxyMode::Explicit("http://proxy.corp:8080".into()))
        );
    }

    #[test]
    fn a_script_address_is_refused_with_its_own_code_and_no_address_in_the_text() {
        let u = UserProxySetting {
            auto_config_url: Some("http://wpad.corp/secret-token.pac".into()),
            ..Default::default()
        };
        let err = resolve(&EnvProxy::default(), &u).unwrap_err();
        assert_eq!(err, ProxyError::ScriptUnsupported);
        assert_eq!(err.code(), "AMS-PLT-001");
        let text = err.to_string();
        assert!(text.contains("proxy configuration script"));
        assert!(!text.contains("secret-token"));
    }

    #[test]
    fn the_environment_overrides_the_windows_setting_even_a_script() {
        let env = EnvProxy::from_lookup(|k| (k == "HTTPS_PROXY").then(|| "http://e:1".to_string()));
        let u = UserProxySetting {
            auto_config_url: Some("http://wpad/x.pac".into()),
            ..user("proxy.corp:8080")
        };
        assert_eq!(resolve(&env, &u), Ok(ProxyMode::FromEnv));
    }

    #[test]
    fn only_no_proxy_in_the_environment_does_not_count_as_a_proxy() {
        let env = EnvProxy::from_lookup(|k| (k == "NO_PROXY").then(|| "*".to_string()));
        assert!(!env.has_proxy());
        assert_eq!(
            resolve(&env, &user("p:1")),
            Ok(ProxyMode::Explicit("http://p:1".into()))
        );
    }

    #[test]
    fn lower_case_variables_and_empty_values_are_read_like_the_tools_do() {
        let env = EnvProxy::from_lookup(|k| match k {
            "https_proxy" => Some("http://l:1".into()),
            "HTTP_PROXY" => Some("  ".into()),
            _ => None,
        });
        assert_eq!(env.https.as_deref(), Some("http://l:1"));
        assert_eq!(env.http, None);
    }

    #[test]
    fn wildcards_match_like_internet_options() {
        assert!(wildcard_match("*.example.com", "a.b.example.com"));
        assert!(wildcard_match("192.168.*", "192.168.1.5"));
        assert!(!wildcard_match("*.example.com", "example.org"));
        assert!(wildcard_match("EXAMPLE.com", "example.COM"));
    }

    #[test]
    fn the_registry_read_works_on_this_user() {
        // Read only; the values themselves are not asserted because they differ per user.
        assert!(read_user_proxy_setting().is_ok());
    }
}
