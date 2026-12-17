//! A planted secret and a planted user path never reach a rendered string or an accessible label of the
//! Skills page or of the apply sheet of a skill plan (INV-17, INV-18, TST-56). The fake service keeps both in
//! its own domain data (a script hook, a package description) and redacts them before anything becomes a
//! `SafeText`, the way the real gateway does. Every phase of the sheet and every view of the page is read.

use super::fake::PLANTED;
use super::fakeskills::{PLANTED_PATH, SkBehavior};
use super::harness::{self as h, Config};
use super::srig::SRig;
use crate::generated::Actions;
use slint::ComponentHandle;

fn leaks(r: &SRig) -> Vec<String> {
    h::all_strings(&r.ui)
        .into_iter()
        .filter(|s| {
            s.contains(PLANTED)
                || s.contains("planted-user")
                || s.contains(PLANTED_PATH)
                || s.contains(r"C:\Users")
        })
        .collect()
}

fn open() -> SRig {
    SRig::open(
        SkBehavior {
            hook: true,
            large: true,
            ..Default::default()
        },
        &Config {
            size: (1280.0, 6000.0),
            ..Config::default()
        },
    )
}

#[test]
fn the_scan_would_catch_a_leak() {
    let r = open();
    r.skills();
    assert!(leaks(&r).is_empty());
    r.store().set_note(format!("token {PLANTED}").into());
    h::settle();
    assert!(
        !leaks(&r).is_empty(),
        "the scan sees a planted secret in a rendered string"
    );
    r.store().set_note(format!("at {PLANTED_PATH}").into());
    h::settle();
    assert!(!leaks(&r).is_empty(), "the scan sees a planted user path");
}

#[test]
fn every_view_and_state_of_the_skills_page_carries_no_secret_and_no_user_path() {
    let r = open();
    r.skills();
    r.pick("Codex CLI");
    for view in 0..3 {
        r.actions().invoke_set_view(view);
        h::settle();
        assert!(leaks(&r).is_empty(), "view {view}: {:?}", leaks(&r));
    }
    r.actions().invoke_set_view(0);
    r.search("notes");
    assert!(leaks(&r).is_empty(), "{:?}", leaks(&r));
    r.preview("https://example.invalid/pkg");
    assert!(r.store().get_preview_shown());
    assert!(
        leaks(&r).is_empty(),
        "the preview with a hook: {:?}",
        leaks(&r)
    );
    // the hook text is shown, redacted, and the path became a token
    assert!(
        h::all_strings(&r.ui)
            .iter()
            .any(|s| s.contains("Redacted value"))
    );
}

#[test]
fn the_apply_sheet_of_a_skill_plan_in_every_phase_carries_no_secret_and_no_user_path() {
    let r = open();
    r.review();
    assert!(r.sheet_open());
    assert!(leaks(&r).is_empty(), "review: {:?}", leaks(&r));
    h::press_in_sheet(&r.ui, "Show raw diff");
    assert!(leaks(&r).is_empty(), "raw diff: {:?}", leaks(&r));
    r.acknowledge_all();
    r.ui.global::<Actions>().invoke_apply();
    h::settle();
    assert!(leaks(&r).is_empty(), "done: {:?}", leaks(&r));
    // a failed apply: the fake refuses the hook confirmation when it is not passed on
    let r2 = open();
    r2.review();
    r2.sk.b.lock().unwrap().hook = true;
    r2.wstore().set_ack_targets(true);
    h::settle();
    assert!(leaks(&r2).is_empty(), "{:?}", leaks(&r2));
}
