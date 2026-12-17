#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
//! Parser tests on captured runner output (redacted at capture time; no absolute path, no secret).
use ams_core::skills::parse::*;

struct Cap {
    exit: i32,
    out: String,
    err: String,
}

fn capture_text(name: &str) -> &'static str {
    match name {
        "add-github" => include_str!("skills_captures/add-github.txt"),
        "add-local" => include_str!("skills_captures/add-local.txt"),
        "check-after-update" => include_str!("skills_captures/check-after-update.txt"),
        "check-empty" => include_str!("skills_captures/check-empty.txt"),
        "check-local-git" => include_str!("skills_captures/check-local-git.txt"),
        "check-local" => include_str!("skills_captures/check-local.txt"),
        "check-updates" => include_str!("skills_captures/check-updates.txt"),
        "check-uptodate" => include_str!("skills_captures/check-uptodate.txt"),
        "find-hits" => include_str!("skills_captures/find-hits.txt"),
        "find-none" => include_str!("skills_captures/find-none.txt"),
        "pass4-notion" => include_str!("skills_captures/pass4-notion.txt"),
        "pass4-symlink" => include_str!("skills_captures/pass4-symlink.txt"),
        "pass4-update-github" => include_str!("skills_captures/pass4-update-github.txt"),
        "pass4-update-local-git" => include_str!("skills_captures/pass4-update-local-git.txt"),
        "pass4-update-refusals" => include_str!("skills_captures/pass4-update-refusals.txt"),
        "remove-local" => include_str!("skills_captures/remove-local.txt"),
        "remove-missing" => include_str!("skills_captures/remove-missing.txt"),
        "remove-ok" => include_str!("skills_captures/remove-ok.txt"),
        "search-api" => include_str!("skills_captures/search-api.json"),
        "update-applied" => include_str!("skills_captures/update-applied.txt"),
        "update-empty" => include_str!("skills_captures/update-empty.txt"),
        "update-local-git" => include_str!("skills_captures/update-local-git.txt"),
        "update-local" => include_str!("skills_captures/update-local.txt"),
        "use-github" => include_str!("skills_captures/use-github.txt"),
        "use-local" => include_str!("skills_captures/use-local.txt"),
        "use-missing" => include_str!("skills_captures/use-missing.txt"),
        other => panic!("no capture named {other}"),
    }
}

const ALL: &[&str] = &[
    "add-github",
    "add-local",
    "check-after-update",
    "check-empty",
    "check-local-git",
    "check-local",
    "check-updates",
    "check-uptodate",
    "find-hits",
    "find-none",
    "pass4-notion",
    "pass4-symlink",
    "pass4-update-github",
    "pass4-update-local-git",
    "pass4-update-refusals",
    "remove-local",
    "remove-missing",
    "remove-ok",
    "search-api",
    "update-applied",
    "update-empty",
    "update-local-git",
    "update-local",
    "use-github",
    "use-local",
    "use-missing",
];

fn load(name: &str) -> Cap {
    let t = &capture_text(name).replace("\r\n", "\n");
    let first = t.lines().next().unwrap();
    let exit = first
        .trim_start_matches("# exit: Exit(")
        .trim_end_matches(')')
        .parse()
        .unwrap_or(-1);
    let (_, rest) = t.split_once("# --- stdout ---\n").unwrap();
    let (out, err) = rest.split_once("\n# --- stderr ---\n").unwrap();
    Cap {
        exit,
        out: out.to_string(),
        err: err.to_string(),
    }
}
#[test]
fn captures_hold_no_absolute_path_or_user_name() {
    for name in ALL {
        let t = capture_text(name);
        let low = t.to_ascii_lowercase();
        assert!(
            !low.contains("sentinel_user")
                && !low.contains("ams-gt08-")
                && !low.contains("\\users\\"),
            "{:?} holds a staging path",
            name
        );
        for w in t.as_bytes().windows(3) {
            // a drive path would be `X:\` or `X:/` that is not part of `https://`
            assert!(
                !(w[0].is_ascii_alphabetic() && w[1] == b':' && w[2] == b'\\'),
                "{:?} holds a drive path",
                name
            );
        }
        assert!(
            !low.contains("ghp_")
                && !low.contains("bearer ")
                && !low.contains("password=")
                && !low.contains("authorization:")
                && !low.contains("token="),
            "{:?} holds a credential-looking string",
            name
        );
    }
}

#[test]
fn find_hits() {
    let c = load("find-hits");
    let FindResult::Hits(h) = parse_find(&c.out).unwrap() else {
        panic!("expected hits")
    };
    assert!(h.len() >= 5, "{}", h.len());
    assert_eq!(
        (h[0].source.as_str(), h[0].skill.as_str()),
        ("vercel-labs/agent-browser", "agent-browser")
    );
    assert!(
        h.iter().any(|x| x.source == "skills.volces.com"
            && x.skill == "agent-browser"
            && x.installs == 313),
        "host-only source"
    );
    assert!(
        h.iter()
            .any(|x| x.skill == "Agent Browser" && x.installs == 135),
        "skill name with a space"
    );
    assert!(h[0].installs >= 1_000_000 && h[0].installs_text.ends_with('M'));
    assert_eq!(
        h[0].url.as_deref(),
        Some("https://skills.sh/vercel-labs/agent-browser/agent-browser")
    );
    assert!(h.iter().all(|x| x.url.is_some() && x.installs > 0));
}

#[test]
fn find_none() {
    let c = load("find-none");
    assert_eq!(
        parse_find(&c.out).unwrap(),
        FindResult::NoResults {
            query: "zzzzqqqxxnonexistent".into()
        }
    );
}

#[test]
fn check_up_to_date_with_new_skills_notice() {
    let c = load("check-uptodate");
    let r = parse_check(c.exit, &c.out).unwrap();
    assert_eq!(r.state, CheckState::UpToDate);
    assert!(r.updatable.is_empty());
    assert_eq!(r.sources_checked, vec!["vercel-labs/agent-skills"]);
    assert_eq!(
        r.new_skills,
        vec![NewSkills {
            source: "vercel-labs/agent-skills".into(),
            count: 8
        }]
    );
}

#[test]
fn check_updates_available_exits_one() {
    let c = load("check-updates");
    assert_eq!(c.exit, 1);
    let r = parse_check(c.exit, &c.out).unwrap();
    assert_eq!(r.state, CheckState::UpdatesAvailable);
    assert_eq!(r.updatable, vec!["web-design-guidelines"]);
    // the same text with exit 0 contradicts the documented contract
    assert!(parse_check(0, &c.out).is_err());
}

#[test]
fn check_nothing_tracked() {
    let c = load("check-empty");
    assert_eq!(
        parse_check(c.exit, &c.out).unwrap().state,
        CheckState::NothingTracked
    );
}

#[test]
fn check_local_source_is_uncheckable_and_drops_the_path() {
    for n in ["check-local", "check-local-git"] {
        let c = load(n);
        assert_eq!(c.exit, 0, "exit code alone is not a signal");
        let r = parse_check(c.exit, &c.out).unwrap();
        assert_eq!(r.state, CheckState::OnlyUncheckable);
        assert_eq!(r.uncheckable.len(), 1);
        assert_eq!(r.uncheckable[0].names, vec!["demo-skill"]);
        assert_eq!(r.uncheckable[0].reason, "Local path");
        assert_eq!(
            r.uncheckable[0].source_hint, None,
            "a filesystem path is never kept"
        );
    }
}

#[test]
fn update_applied() {
    let c = load("update-applied");
    let r = parse_update(c.exit, &c.out).unwrap();
    assert_eq!(r.found, 1);
    assert_eq!(r.updated, vec!["web-design-guidelines"]);
    assert_eq!(r.updated_count, 1);
    assert!(r.failed.is_empty());
}

#[test]
fn update_nothing_tracked() {
    let c = load("update-empty");
    let r = parse_update(c.exit, &c.out).unwrap();
    assert_eq!(r.check.state, CheckState::NothingTracked);
    assert_eq!((r.found, r.updated_count), (0, 0));
}

#[test]
fn update_local_sources_change_nothing() {
    for n in ["update-local", "update-local-git"] {
        let c = load(n);
        let r = parse_update(c.exit, &c.out).unwrap();
        assert_eq!(r.check.state, CheckState::OnlyUncheckable);
        assert_eq!(r.updated_count, 0);
        assert_eq!(r.check.uncheckable[0].reason, "Local path");
    }
}

#[test]
fn remove_variants() {
    let c = load("remove-ok");
    assert_eq!(
        parse_remove(&c.out).unwrap(),
        RemoveReport {
            found: 1,
            removed: 1,
            nothing_to_remove: false
        }
    );
    let c = load("remove-local");
    assert_eq!(parse_remove(&c.out).unwrap().removed, 1);
    let c = load("remove-missing");
    assert_eq!(
        parse_remove(&c.out).unwrap(),
        RemoveReport {
            found: 0,
            removed: 0,
            nothing_to_remove: true
        }
    );
}

#[test]
fn use_prompt_and_missing() {
    let c = load("use-github");
    let UseResult::Prompt {
        skill_md,
        skill_name,
    } = parse_use(c.exit, &c.out, &c.err).unwrap()
    else {
        panic!("prompt")
    };
    assert_eq!(skill_name.as_deref(), Some("web-design-guidelines"));
    assert!(skill_md.starts_with("---\nname: web-design-guidelines"));
    let c = load("use-local");
    assert!(matches!(
        parse_use(c.exit, &c.out, &c.err).unwrap(),
        UseResult::Prompt { .. }
    ));
    let c = load("use-missing");
    assert_eq!(c.exit, 1);
    let UseResult::NoMatchingSkill {
        requested,
        available,
    } = parse_use(c.exit, &c.out, &c.err).unwrap()
    else {
        panic!("no match")
    };
    assert_eq!(requested, "no-such-skill");
    assert!(available.contains(&"web-design-guidelines".to_string()) && available.len() >= 5);
}

#[test]
fn shape_drift_is_a_contract_error() {
    assert!(matches!(
        parse_remove("Removed everything"),
        Err(ParseError::Contract(_))
    ));
    assert!(matches!(
        parse_update(0, "Done"),
        Err(ParseError::Contract(_))
    ));
    assert!(matches!(
        parse_use(0, "just text", ""),
        Err(ParseError::Contract(_))
    ));
    assert!(matches!(parse_find("<html>"), Err(ParseError::Contract(_))));
}

#[test]
fn search_endpoint_json() {
    let body = capture_text("search-api");
    let hits = parse_search_json(body).unwrap();
    assert_eq!(hits.len(), 100);
    assert_eq!(
        (hits[0].source.as_str(), hits[0].skill_id.as_str()),
        ("vercel-labs/agent-browser", "agent-browser")
    );
    assert!(hits[0].installs > 1_000_000);
    assert!(parse_search_json("{\"skills\":[{\"id\":\"a\"}]}").is_err());
    assert!(parse_search_json("<html>").is_err());
}
