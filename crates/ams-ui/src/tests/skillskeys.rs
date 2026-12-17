//! Keyboard walk of the Skills page (A11Y-1, A11Y-2, TST-53, AMS-D55): every view is reachable by Tab
//! without a trap and names its controls, the navigation reaches Skills and leaves focus on its heading,
//! the confirmations take Tab and Enter, Space toggles a target, and the apply sheet of a skill plan traps
//! Tab, returns focus to its invoker on Escape and keeps Apply inert until every confirmation is given.

use super::fakeskills::SkBehavior;
use super::harness::{self as h, Config};
use super::srig::SRig;
use crate::generated::{ApplyPhase, Route};
use slint::Model;
use slint::platform::Key;

fn rig(b: SkBehavior) -> SRig {
    SRig::open(
        b,
        &Config {
            size: (1280.0, 900.0),
            ..Config::default()
        },
    )
}

/// Tab presses through a whole page: every distinct focus label until the first one comes round again.
fn tab_cycle(r: &SRig, max: usize) -> Vec<String> {
    let mut seen: Vec<String> = Vec::new();
    for _ in 0..max {
        h::tab(&r.ui);
        let l = h::focus_label(&r.ui);
        if seen.first() == Some(&l) {
            return seen;
        }
        seen.push(l);
    }
    seen
}

fn walk(r: &SRig, what: &str, must: &[&str]) {
    let cycle = tab_cycle(r, 120);
    assert!(!cycle.is_empty(), "{what}: no stop");
    for m in must {
        assert!(
            cycle.iter().any(|l| l.starts_with(m)),
            "{what}: {m:?} not in the tab cycle {cycle:?}"
        );
    }
    assert!(cycle.len() < 120, "{what}: the cycle did not close");
}

#[test]
fn the_navigation_reaches_skills_and_leaves_focus_on_its_heading() {
    let r = rig(SkBehavior::default());
    let mut reached = false;
    for _ in 0..60 {
        if h::focus_label(&r.ui) == "Skills" {
            reached = true;
            break;
        }
        h::shift_tab(&r.ui);
    }
    assert!(reached, "the Skills entry of the navigation is a stop");
    h::key(&r.ui, Key::Return);
    assert_eq!(r.nav().get_route(), Route::Skills);
    assert_eq!(h::focus_label(&r.ui), "Skills, heading");
    let item = h::all(&r.ui)
        .into_iter()
        .find(|e| {
            h::role_of(e) == "ListItem" && e.accessible_label().is_some_and(|l| l == "Skills")
        })
        .expect("the Skills entry");
    assert_eq!(item.accessible_item_selected(), Some(true));
    assert_eq!(item.accessible_item_count(), Some(9));
}

#[test]
fn every_skills_view_walks_by_tab_without_a_trap_and_names_its_controls() {
    let r = rig(SkBehavior::default());
    r.skills();
    r.pick("Codex CLI");
    r.search("notes");
    r.actions().invoke_set_view(0);
    h::settle();
    walk(
        &r,
        "Discover",
        &[
            "Search skills",
            "Search",
            "Preview note-skill-0 from owner0/skills",
            "Skill source",
            "Skill name in the source",
            "The source is http or a private address and I trust it",
            "Codex CLI",
            "Kiro CLI",
        ],
    );
    r.actions().invoke_set_view(1);
    h::settle();
    walk(
        &r,
        "Installed",
        &[
            "Update meeting-notes in Codex CLI",
            "Remove meeting-notes from Codex CLI",
        ],
    );
    r.actions().invoke_set_view(2);
    h::settle();
    walk(&r, "Initialize", &["New skill name", "Codex CLI"]);
}

#[test]
fn the_segmented_control_takes_arrow_keys_and_each_view_is_sized_to_its_content() {
    let r = rig(SkBehavior::default());
    r.skills();
    assert!(
        h::tab_to(&r.ui, "Discover", 40).is_some(),
        "the view choice is reachable"
    );
    h::key(&r.ui, Key::RightArrow);
    assert_eq!(r.store().get_view(), 1);
    assert_eq!(h::focus_label(&r.ui), "Installed");
    h::key(&r.ui, Key::RightArrow);
    assert_eq!(r.store().get_view(), 2);
    h::key(&r.ui, Key::LeftArrow);
    assert_eq!(r.store().get_view(), 1);
    // the control is as wide as its three options, not as wide as the page
    let seg = h::find(&r.ui, "Skills view").expect("the control");
    let page = h::find(&r.ui, "Page content").expect("the page");
    assert!(
        seg.size().width < page.size().width / 2.0,
        "the view choice is {} px wide on a {} px page",
        seg.size().width,
        page.size().width
    );
}

#[test]
fn a_target_toggles_by_space_and_a_confirmation_runs_by_enter() {
    let r = rig(SkBehavior::default());
    r.skills();
    assert!(
        h::tab_to(&r.ui, "Codex CLI", 60).is_some(),
        "the Codex CLI target is a stop"
    );
    h::space(&r.ui);
    assert_eq!(r.store().get_selected_count(), 1);
    h::space(&r.ui);
    assert_eq!(r.store().get_selected_count(), 0);
    h::space(&r.ui);
    // the search field takes text input and Enter runs the question, not the run
    assert!(
        h::tab_to(&r.ui, "Search skills", 60).is_some() || {
            // the field is before the targets in the order: walk back
            for _ in 0..60 {
                if h::focus_label(&r.ui) == "Search skills" {
                    break;
                }
                h::shift_tab(&r.ui);
            }
            h::focus_label(&r.ui) == "Search skills"
        }
    );
    r.store().set_query("notes".into());
    h::key(&r.ui, Key::Return);
    assert_eq!(
        r.store().get_confirm_kind(),
        2,
        "Enter asks; it does not run"
    );
    assert_eq!(r.sk.called("find"), 0);
    // the confirmation is reachable and its buttons take Enter
    assert!(h::tab_to(&r.ui, "Run command", 60).is_some());
    h::key(&r.ui, Key::Return);
    assert_eq!(r.sk.called("find"), 1);
    assert_eq!(r.store().get_confirm_kind(), 0);
}

#[test]
fn the_confirmation_of_the_runner_install_is_a_walk_of_its_own() {
    let r = rig(SkBehavior {
        runner: ams_view::RunnerStateView::RunnerMissing,
        ..Default::default()
    });
    r.skills();
    h::press(&r.ui, "Install the skills runner");
    let cycle = tab_cycle(&r, 120);
    for m in ["Install runner", "Cancel"] {
        assert!(cycle.iter().any(|l| l == m), "{m:?} in {cycle:?}");
    }
    assert!(cycle.len() < 120);
}

#[test]
fn the_apply_sheet_of_a_skill_plan_traps_tab_and_escape_returns_focus_to_the_invoker() {
    let r = rig(SkBehavior {
        hook: true,
        ..Default::default()
    });
    r.skills();
    r.pick("Codex CLI");
    r.preview("https://example.invalid/pkg");
    assert!(
        h::tab_to(&r.ui, "Review install", 80).is_some(),
        "the review button is a stop"
    );
    h::key(&r.ui, Key::Return);
    assert!(r.sheet_open());
    assert_eq!(
        h::focus_label(&r.ui),
        "Cancel",
        "Cancel takes the first focus"
    );
    // Tab cycles inside the sheet and never reaches the page
    let mut seen = Vec::new();
    for _ in 0..40 {
        h::tab(&r.ui);
        seen.push(h::focus_label(&r.ui));
    }
    assert!(
        seen.iter()
            .any(|l| l.starts_with("I reviewed: Script hook")),
        "{seen:?}"
    );
    assert!(
        !seen
            .iter()
            .any(|l| l == "Skills, heading" || l == "Search skills"),
        "focus stayed in the sheet: {seen:?}"
    );
    // Apply is not a stop while it is inert
    assert!(!seen.iter().any(|l| l.starts_with("Apply to ")), "{seen:?}");
    h::key(&r.ui, Key::Escape);
    assert!(!r.sheet_open());
    assert_eq!(r.phase(), ApplyPhase::Review);
    assert_eq!(
        h::focus_label(&r.ui),
        "Review install",
        "focus returned to the invoker"
    );
    assert_eq!(r.sk.cancelled_plans.lock().unwrap().len(), 1);
    // the sheet shows exactly the extras it should, so the page rows are the same rows
    assert!(r.wstore().get_review_extras().row_count() <= 4);
}
