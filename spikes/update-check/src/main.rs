//! Notify-only update check (SPK-11 probe).
#![allow(clippy::print_stdout)]

use semver::Version;
use serde::Deserialize;
use std::time::Duration;

#[derive(Debug, Deserialize)]
struct Release {
    tag_name: String,
    html_url: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
}

#[derive(Debug, PartialEq, Eq)]
enum Outcome {
    UpToDate { latest: Version },
    UpdateAvailable { latest: Version, page_url: String },
    Ahead { latest: Version },
    NoUsableRelease(String),
}

/// Strip a leading `v` or `V` from a tag and parse it as semver.
fn parse_tag(tag: &str) -> Result<Version, semver::Error> {
    Version::parse(tag.strip_prefix(['v', 'V']).unwrap_or(tag))
}

/// Accept the API's page URL only when it points at this repository's releases on github.com.
fn safe_page_url(owner_repo: &str, tag: &str, html_url: &str) -> String {
    let prefix = format!("https://github.com/{owner_repo}/releases/");
    if html_url.starts_with(&prefix) {
        html_url.to_string()
    } else {
        format!("{prefix}tag/{tag}")
    }
}

fn evaluate(owner_repo: &str, current: &Version, body: &str) -> Outcome {
    let rel: Release = match serde_json::from_str(body) {
        Ok(r) => r,
        Err(e) => return Outcome::NoUsableRelease(format!("unexpected response shape: {e}")),
    };
    if rel.draft || rel.prerelease {
        return Outcome::NoUsableRelease("latest is a draft or prerelease".into());
    }
    let latest = match parse_tag(&rel.tag_name) {
        Ok(v) => v,
        Err(_) => return Outcome::NoUsableRelease(format!("tag '{}' is not semver", rel.tag_name)),
    };
    use std::cmp::Ordering::*;
    match latest.cmp(current) {
        Greater => Outcome::UpdateAvailable {
            page_url: safe_page_url(owner_repo, &rel.tag_name, &rel.html_url),
            latest,
        },
        Equal => Outcome::UpToDate { latest },
        Less => Outcome::Ahead { latest },
    }
}

fn fetch(owner_repo: &str) -> Result<String, String> {
    let url = format!("https://api.github.com/repos/{owner_repo}/releases/latest");
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(10)))
        .build()
        .into();
    let mut resp = agent
        .get(&url)
        .header("Accept", "application/vnd.github+json")
        .header("User-Agent", "agentmindstudio-update-check")
        .call()
        .map_err(|e| format!("request failed: {e}"))?;
    resp.body_mut().with_config().limit(1024 * 1024).read_to_string().map_err(|e| format!("read failed: {e}"))
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut file = None;
    let mut pos = Vec::new();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        if a == "--file" {
            file = it.next().cloned();
        } else {
            pos.push(a.clone());
        }
    }
    let Some(cur) = pos.first() else {
        println!("usage: update-check <current-version> [owner/repo] [--file <json>]");
        std::process::exit(2);
    };
    let owner_repo = pos.get(1).cloned().unwrap_or_else(|| "slint-ui/slint".into());
    let Ok(current) = parse_tag(cur) else {
        println!(r#"{{"state":"error","message":"current version is not semver"}}"#);
        std::process::exit(2);
    };
    let body = match &file {
        Some(p) => std::fs::read_to_string(p).map_err(|e| e.to_string()),
        None => fetch(&owner_repo),
    };
    let json = match body {
        Err(e) => serde_json::json!({"state": "error", "current": current.to_string(), "message": e}),
        Ok(b) => match evaluate(&owner_repo, &current, &b) {
            Outcome::UpToDate { latest } => serde_json::json!({"state": "up_to_date", "current": current.to_string(), "latest": latest.to_string()}),
            Outcome::Ahead { latest } => serde_json::json!({"state": "ahead", "current": current.to_string(), "latest": latest.to_string()}),
            Outcome::UpdateAvailable { latest, page_url } => serde_json::json!({"state": "update_available", "current": current.to_string(), "latest": latest.to_string(), "page_url": page_url}),
            Outcome::NoUsableRelease(m) => serde_json::json!({"state": "no_release", "current": current.to_string(), "message": m}),
        },
    };
    println!("{json}");
}

#[cfg(test)]
mod tests {
    use super::*;

    fn body(tag: &str, url: &str, draft: bool, pre: bool) -> String {
        format!(r#"{{"tag_name":"{tag}","html_url":"{url}","draft":{draft},"prerelease":{pre},"extra":1}}"#)
    }
    const U: &str = "https://github.com/o/r/releases/tag/v1.2.0";

    #[test]
    fn newer_gives_page_url() {
        let o = evaluate("o/r", &Version::new(1, 1, 9), &body("v1.2.0", U, false, false));
        assert_eq!(o, Outcome::UpdateAvailable { latest: Version::new(1, 2, 0), page_url: U.into() });
    }
    #[test]
    fn minor_beats_string_order() {
        // 1.10.0 is newer than 1.9.0 (a string compare would say otherwise).
        let o = evaluate("o/r", &Version::new(1, 9, 0), &body("1.10.0", U, false, false));
        assert!(matches!(o, Outcome::UpdateAvailable { .. }));
    }
    #[test]
    fn equal_and_ahead() {
        assert!(matches!(evaluate("o/r", &Version::new(1, 2, 0), &body("v1.2.0", U, false, false)), Outcome::UpToDate { .. }));
        assert!(matches!(evaluate("o/r", &Version::new(2, 0, 0), &body("v1.2.0", U, false, false)), Outcome::Ahead { .. }));
    }
    #[test]
    fn prerelease_tag_is_older_than_release() {
        let cur = Version::parse("1.2.0-rc.1").unwrap();
        assert!(matches!(evaluate("o/r", &cur, &body("v1.2.0", U, false, false)), Outcome::UpdateAvailable { .. }));
    }
    #[test]
    fn draft_prerelease_and_bad_tag_are_ignored() {
        let c = Version::new(0, 1, 0);
        assert!(matches!(evaluate("o/r", &c, &body("v9.0.0", U, true, false)), Outcome::NoUsableRelease(_)));
        assert!(matches!(evaluate("o/r", &c, &body("v9.0.0", U, false, true)), Outcome::NoUsableRelease(_)));
        assert!(matches!(evaluate("o/r", &c, &body("nightly", U, false, false)), Outcome::NoUsableRelease(_)));
        assert!(matches!(evaluate("o/r", &c, "{}"), Outcome::NoUsableRelease(_)));
    }
    #[test]
    fn foreign_page_url_is_rebuilt() {
        let o = evaluate("o/r", &Version::new(1, 0, 0), &body("v1.2.0", "https://evil.example/x", false, false));
        assert_eq!(o, Outcome::UpdateAvailable { latest: Version::new(1, 2, 0), page_url: "https://github.com/o/r/releases/tag/v1.2.0".into() });
    }
}