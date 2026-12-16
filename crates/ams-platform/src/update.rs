//! Update check (AMS-D25): notify-only. One user-triggered request asks GitHub for the latest
//! release of the AMS repository, compares its version with the running one and returns the
//! release page. There is no timer, no background call and no download: the caller runs
//! `UpdateChecker::check` from a worker thread when the user presses "Check for updates", and opens
//! `UpdateReport::page_url` only after the user confirms.
//!
//! The repository is build-time configuration: `AMS_UPDATE_REPO_OWNER` and `AMS_UPDATE_REPO_NAME`
//! (placeholder defaults). With the placeholder owner the check refuses to run.

use std::cmp::Ordering;
use std::time::Duration;

use ams_core::ports::{NetConfig, NetPort, PortError};
use serde::Deserialize;

use crate::netproxy::{NetSetupError, real_net_for};
use crate::ports::RealNet;

/// Owner used when the build does not configure one.
pub const PLACEHOLDER_OWNER: &str = "OWNER";
const DEFAULT_NAME: &str = "agentmindstudio";
const API_BASE: &str = "https://api.github.com";

/// The GitHub repository the releases belong to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RepoRef {
    owner: String,
    name: String,
}

fn valid_part(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 100
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

impl RepoRef {
    /// A repository reference; both parts must be plain GitHub names.
    pub fn new(owner: &str, name: &str) -> Result<Self, UpdateError> {
        if valid_part(owner) && valid_part(name) {
            Ok(RepoRef {
                owner: owner.to_string(),
                name: name.to_string(),
            })
        } else {
            Err(UpdateError::NotConfigured)
        }
    }

    /// The repository this build was configured for (placeholder owner by default).
    pub fn from_build() -> Self {
        RepoRef {
            owner: option_env!("AMS_UPDATE_REPO_OWNER")
                .unwrap_or(PLACEHOLDER_OWNER)
                .to_string(),
            name: option_env!("AMS_UPDATE_REPO_NAME")
                .unwrap_or(DEFAULT_NAME)
                .to_string(),
        }
    }

    /// True when the owner is the placeholder or a part is not a plain name.
    pub fn is_unconfigured(&self) -> bool {
        self.owner == PLACEHOLDER_OWNER || !valid_part(&self.owner) || !valid_part(&self.name)
    }

    fn releases_prefix(&self) -> String {
        format!("https://github.com/{}/{}/releases", self.owner, self.name)
    }
}

/// Where the running version stands against the latest release.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpdateStatus {
    UpdateAvailable,
    UpToDate,
    /// The running version is newer than the latest release (a development build).
    Ahead,
}

/// Result of a successful check.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateReport {
    pub status: UpdateStatus,
    pub current: String,
    pub latest: String,
    /// A page under `https://github.com/<owner>/<repo>/releases`; never any other address.
    pub page_url: String,
}

/// Why a check gave no answer. The text is for the user and holds no address or response data.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum UpdateError {
    /// AMS-PLT-010
    #[error("AMS-PLT-010: this build has no update source configured.")]
    NotConfigured,
    /// AMS-PLT-011: HTTP 403 or 429 (rate limit or abuse protection).
    #[error("AMS-PLT-011: GitHub is limiting requests right now. Try again later.")]
    TryLater,
    /// AMS-PLT-012
    #[error(
        "AMS-PLT-012: the update server could not be reached. Check the network and the proxy setting."
    )]
    Network,
    /// AMS-PLT-013
    #[error("AMS-PLT-013: the update server did not answer in time. Try again later.")]
    Timeout,
    /// AMS-PLT-014
    #[error("AMS-PLT-014: no usable release was found ({0}).")]
    NoUsableRelease(&'static str),
    /// AMS-PLT-015
    #[error("AMS-PLT-015: the running version is not a valid version number.")]
    BadCurrentVersion,
    /// AMS-PLT-016: the proxy setting or the network client could not be set up.
    #[error("AMS-PLT-016: {0}")]
    Setup(String),
}

impl UpdateError {
    /// The stable code of the error.
    pub fn code(&self) -> &'static str {
        match self {
            UpdateError::NotConfigured => "AMS-PLT-010",
            UpdateError::TryLater => "AMS-PLT-011",
            UpdateError::Network => "AMS-PLT-012",
            UpdateError::Timeout => "AMS-PLT-013",
            UpdateError::NoUsableRelease(_) => "AMS-PLT-014",
            UpdateError::BadCurrentVersion => "AMS-PLT-015",
            UpdateError::Setup(_) => "AMS-PLT-016",
        }
    }
}

fn map_port(e: PortError) -> UpdateError {
    match e {
        PortError::Http(403 | 429) => UpdateError::TryLater,
        PortError::Http(404) => UpdateError::NoUsableRelease("the repository has no release"),
        PortError::Http(_) => UpdateError::Network,
        PortError::Timeout => UpdateError::Timeout,
        PortError::TooLarge => UpdateError::NoUsableRelease("the answer is too large"),
        _ => UpdateError::Network,
    }
}

// ---------------------------------------------------------------- versions

/// A semantic version (major.minor.patch, optional pre-release; build metadata is ignored).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Version {
    major: u64,
    minor: u64,
    patch: u64,
    pre: Vec<PreId>,
    text: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum PreId {
    Num(u64),
    Alpha(String),
}

impl Version {
    /// Parses `1.2.3`, `v1.2.3` and `1.2.3-rc.1`; anything else is `None`.
    pub fn parse(s: &str) -> Option<Version> {
        let s = s.trim();
        let s = s.strip_prefix(['v', 'V']).unwrap_or(s);
        let s = s.split('+').next()?;
        let (core, pre) = match s.split_once('-') {
            Some((c, p)) => (c, Some(p)),
            None => (s, None),
        };
        let mut nums = core.split('.');
        let mut next = || -> Option<u64> {
            let part = nums.next()?;
            if part.is_empty()
                || !part.bytes().all(|b| b.is_ascii_digit())
                || (part.len() > 1 && part.starts_with('0'))
            {
                return None;
            }
            part.parse().ok()
        };
        let (major, minor, patch) = (next()?, next()?, next()?);
        if nums.next().is_some() {
            return None;
        }
        let pre = match pre {
            None => Vec::new(),
            Some(p) => p
                .split('.')
                .map(|id| {
                    if id.is_empty() || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
                        None
                    } else if id.bytes().all(|b| b.is_ascii_digit()) {
                        id.parse().ok().map(PreId::Num)
                    } else {
                        Some(PreId::Alpha(id.to_string()))
                    }
                })
                .collect::<Option<Vec<_>>>()?,
        };
        Some(Version {
            major,
            minor,
            patch,
            pre,
            text: s.to_string(),
        })
    }

    /// The version text without a leading `v` and without build metadata.
    pub fn as_str(&self) -> &str {
        &self.text
    }
}

impl Ord for Version {
    fn cmp(&self, other: &Self) -> Ordering {
        (self.major, self.minor, self.patch)
            .cmp(&(other.major, other.minor, other.patch))
            .then_with(|| match (self.pre.is_empty(), other.pre.is_empty()) {
                (true, true) => Ordering::Equal,
                (true, false) => Ordering::Greater,
                (false, true) => Ordering::Less,
                (false, false) => {
                    for (a, b) in self.pre.iter().zip(&other.pre) {
                        let o = match (a, b) {
                            (PreId::Num(x), PreId::Num(y)) => x.cmp(y),
                            (PreId::Num(_), PreId::Alpha(_)) => Ordering::Less,
                            (PreId::Alpha(_), PreId::Num(_)) => Ordering::Greater,
                            (PreId::Alpha(x), PreId::Alpha(y)) => x.cmp(y),
                        };
                        if o != Ordering::Equal {
                            return o;
                        }
                    }
                    self.pre.len().cmp(&other.pre.len())
                }
            })
    }
}

impl PartialOrd for Version {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

// ---------------------------------------------------------------- the check

#[derive(Debug, Deserialize)]
struct Release {
    tag_name: String,
    #[serde(default)]
    html_url: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
}

fn safe_tag(tag: &str) -> bool {
    !tag.is_empty()
        && tag
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | '+'))
}

/// Accepts the page URL of the answer only when it lies under this repository's releases;
/// otherwise builds the tag page, or the releases list when the tag is not a plain name.
fn page_url(repo: &RepoRef, tag: &str, html_url: &str) -> String {
    let prefix = format!("{}/", repo.releases_prefix());
    if html_url.starts_with(&prefix) && !html_url.contains(['\r', '\n', ' ']) {
        html_url.to_string()
    } else if safe_tag(tag) {
        format!("{prefix}tag/{tag}")
    } else {
        repo.releases_prefix()
    }
}

/// Compares the running version with the body of a `releases/latest` answer.
pub fn evaluate(repo: &RepoRef, current: &str, body: &[u8]) -> Result<UpdateReport, UpdateError> {
    let current_v = Version::parse(current).ok_or(UpdateError::BadCurrentVersion)?;
    let rel: Release = serde_json::from_slice(body)
        .map_err(|_| UpdateError::NoUsableRelease("the answer has an unexpected shape"))?;
    if rel.draft || rel.prerelease {
        return Err(UpdateError::NoUsableRelease(
            "the latest release is a draft or a pre-release",
        ));
    }
    let latest = Version::parse(&rel.tag_name).ok_or(UpdateError::NoUsableRelease(
        "the release tag is not a version",
    ))?;
    let status = match latest.cmp(&current_v) {
        Ordering::Greater => UpdateStatus::UpdateAvailable,
        Ordering::Equal => UpdateStatus::UpToDate,
        Ordering::Less => UpdateStatus::Ahead,
    };
    Ok(UpdateReport {
        status,
        current: current_v.as_str().to_string(),
        latest: latest.as_str().to_string(),
        page_url: page_url(repo, &rel.tag_name, &rel.html_url),
    })
}

/// The network policy of the check: 10 s for the whole call, 1 MiB body, https only, no
/// cross-origin redirect.
pub fn update_net_config() -> NetConfig {
    NetConfig {
        connect_timeout: Duration::from_secs(5),
        total_timeout: Duration::from_secs(10),
        max_bytes: 1024 * 1024,
        user_agent: "agentmindstudio-update-check".to_string(),
        ..NetConfig::default()
    }
}

/// The update check over a network port.
#[derive(Debug)]
pub struct UpdateChecker<N> {
    net: N,
    repo: RepoRef,
    api_base: String,
}

impl<N: NetPort> UpdateChecker<N> {
    pub fn new(net: N, repo: RepoRef) -> Self {
        UpdateChecker {
            net,
            repo,
            api_base: API_BASE.to_string(),
        }
    }

    /// Replaces the API address (tests use a loopback listener).
    pub fn with_api_base(mut self, base: &str) -> Self {
        self.api_base = base.trim_end_matches('/').to_string();
        self
    }

    /// The repository this checker asks about.
    pub fn repo(&self) -> &RepoRef {
        &self.repo
    }

    /// Makes the one request and compares. Blocking: call it from a worker thread, and only because
    /// the user asked for it.
    pub fn check(&self, current: &str) -> Result<UpdateReport, UpdateError> {
        if self.repo.is_unconfigured() {
            return Err(UpdateError::NotConfigured);
        }
        Version::parse(current).ok_or(UpdateError::BadCurrentVersion)?;
        let url = format!(
            "{}/repos/{}/{}/releases/latest",
            self.api_base, self.repo.owner, self.repo.name
        );
        let body = self.net.get(&url).map_err(map_port)?;
        evaluate(&self.repo, current, &body)
    }
}

impl UpdateChecker<RealNet> {
    /// A checker over the real network port with the proxy chosen from the environment and the
    /// per-user Windows setting.
    pub fn for_user(repo: RepoRef) -> Result<Self, UpdateError> {
        let net = real_net_for(update_net_config(), &format!("{API_BASE}/"))
            .map_err(|e: NetSetupError| UpdateError::Setup(e.to_string()))?;
        Ok(UpdateChecker::new(net, repo))
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use ams_core::ports::{Reply, ScriptedNet};

    use super::*;

    fn repo() -> RepoRef {
        RepoRef::new("o", "r").unwrap()
    }

    fn body(tag: &str, url: &str, draft: bool, pre: bool) -> Vec<u8> {
        format!(
            r#"{{"tag_name":"{tag}","html_url":"{url}","draft":{draft},"prerelease":{pre},"extra":1}}"#
        )
        .into_bytes()
    }

    const PAGE: &str = "https://github.com/o/r/releases/tag/v1.2.0";

    fn net(reply: Reply) -> ScriptedNet {
        ScriptedNet::new(
            update_net_config(),
            BTreeMap::from([("/repos/o/r/releases/latest".to_string(), reply)]),
        )
    }

    fn check(current: &str, reply: Reply) -> Result<UpdateReport, UpdateError> {
        UpdateChecker::new(net(reply), repo()).check(current)
    }

    #[test]
    fn newer_release_is_an_update_with_the_release_page() {
        let r = check("1.1.9", Reply::Body(body("v1.2.0", PAGE, false, false))).unwrap();
        assert_eq!(r.status, UpdateStatus::UpdateAvailable);
        assert_eq!((r.current.as_str(), r.latest.as_str()), ("1.1.9", "1.2.0"));
        assert_eq!(r.page_url, PAGE);
    }

    #[test]
    fn equal_is_up_to_date_and_older_release_is_ahead() {
        let b = Reply::Body(body("v1.2.0", PAGE, false, false));
        assert_eq!(
            check("1.2.0", b.clone()).unwrap().status,
            UpdateStatus::UpToDate
        );
        assert_eq!(check("2.0.0", b).unwrap().status, UpdateStatus::Ahead);
    }

    #[test]
    fn versions_compare_by_number_not_by_text() {
        let b = Reply::Body(body("1.10.0", PAGE, false, false));
        assert_eq!(
            check("1.9.0", b).unwrap().status,
            UpdateStatus::UpdateAvailable
        );
    }

    #[test]
    fn a_pre_release_running_version_is_older_than_its_release() {
        let b = Reply::Body(body("v1.2.0", PAGE, false, false));
        assert_eq!(
            check("1.2.0-rc.1", b).unwrap().status,
            UpdateStatus::UpdateAvailable
        );
    }

    #[test]
    fn pre_release_identifiers_follow_semver_order() {
        let v = |s| Version::parse(s).unwrap();
        assert!(v("1.0.0-alpha") < v("1.0.0-alpha.1"));
        assert!(v("1.0.0-alpha.1") < v("1.0.0-alpha.beta"));
        assert!(v("1.0.0-alpha.beta") < v("1.0.0-beta"));
        assert!(v("1.0.0-beta.2") < v("1.0.0-beta.11"));
        assert!(v("1.0.0-rc.1") < v("1.0.0"));
        assert_eq!(v("1.0.0+build5"), v("1.0.0+other"));
    }

    #[test]
    fn invalid_versions_are_rejected() {
        for s in [
            "", "1", "1.2", "1.2.3.4", "01.2.3", "1.2.x", "nightly", "1.2.3-",
        ] {
            assert!(Version::parse(s).is_none(), "{s}");
        }
    }

    #[test]
    fn draft_pre_release_bad_tag_and_wrong_shape_give_no_usable_release() {
        for reply in [
            body("v9.0.0", PAGE, true, false),
            body("v9.0.0", PAGE, false, true),
            body("nightly", PAGE, false, false),
            b"{}".to_vec(),
            b"not json".to_vec(),
        ] {
            let e = check("0.1.0", Reply::Body(reply)).unwrap_err();
            assert_eq!(e.code(), "AMS-PLT-014", "{e}");
        }
    }

    #[test]
    fn a_foreign_page_address_is_replaced_by_the_tag_page() {
        let b = body("v1.2.0", "https://evil.example/x", false, false);
        let r = check("1.0.0", Reply::Body(b)).unwrap();
        assert_eq!(r.page_url, PAGE);
        let b = body(
            "v1.2.0",
            "https://github.com/other/repo/releases/tag/v1.2.0",
            false,
            false,
        );
        assert_eq!(check("1.0.0", Reply::Body(b)).unwrap().page_url, PAGE);
    }

    #[test]
    fn http_403_and_429_mean_try_later() {
        for status in [403, 429] {
            let e = check("1.0.0", Reply::Status(status)).unwrap_err();
            assert_eq!(e, UpdateError::TryLater);
            assert!(e.to_string().contains("Try again later"));
        }
    }

    #[test]
    fn other_failures_map_to_their_own_errors() {
        assert_eq!(
            check("1.0.0", Reply::Status(404)).unwrap_err().code(),
            "AMS-PLT-014"
        );
        assert_eq!(
            check("1.0.0", Reply::Status(500)).unwrap_err(),
            UpdateError::Network
        );
        assert_eq!(
            check("1.0.0", Reply::Hang).unwrap_err(),
            UpdateError::Timeout
        );
    }

    #[test]
    fn the_placeholder_repository_makes_no_request() {
        // An empty route table would answer 404, so a request would show as a different error.
        let checker = UpdateChecker::new(
            ScriptedNet::new(update_net_config(), BTreeMap::new()),
            RepoRef::from_build(),
        );
        if checker.repo().is_unconfigured() {
            assert_eq!(
                checker.check("1.0.0").unwrap_err(),
                UpdateError::NotConfigured
            );
        }
        let unconfigured = RepoRef {
            owner: PLACEHOLDER_OWNER.into(),
            name: "x".into(),
        };
        let c = UpdateChecker::new(
            ScriptedNet::new(update_net_config(), BTreeMap::new()),
            unconfigured,
        );
        assert_eq!(c.check("1.0.0").unwrap_err(), UpdateError::NotConfigured);
    }

    #[test]
    fn a_running_version_that_is_not_a_version_is_an_error() {
        let e = check("dev", Reply::Body(body("v1.0.0", PAGE, false, false))).unwrap_err();
        assert_eq!(e, UpdateError::BadCurrentVersion);
    }

    #[test]
    fn repository_parts_are_plain_names() {
        assert!(RepoRef::new("a/b", "r").is_err());
        assert!(RepoRef::new("o", "r r").is_err());
        assert!(RepoRef::new("", "r").is_err());
        assert!(RepoRef::new("my-org", "ams.app_1").is_ok());
    }

    /// The public GitHub call. Needs the network; run on demand:
    /// `cargo test -p ams-platform --lib update -- --ignored`
    #[test]
    #[ignore = "calls the public GitHub API"]
    fn public_github_call_answers_for_a_real_repository() {
        let repo = RepoRef::new("rust-lang", "rust").unwrap();
        let checker = UpdateChecker::for_user(repo).unwrap();
        match checker.check("0.0.1") {
            Ok(r) => assert_eq!(r.status, UpdateStatus::UpdateAvailable),
            Err(UpdateError::TryLater) => {}
            Err(e) => panic!("{e}"),
        }
    }
}
