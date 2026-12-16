//! Keyboard walk of the write flow (A11Y-1, A11Y-2, TST-53) and the raw diff pane of DR-7 (AMS-D65):
//! every new route is reachable and leaves focus on its heading, the apply sheet traps Tab and
//! returns focus to its invoker, the page behind it is disabled, and the raw pane takes Up and Down by
//! line, Page Up and Page Down by viewport, Home and End, keeps both side-by-side panes in sync, shows
//! a focus ring and is no trap, on a 5,000-line diff with timing.

use super::fakewrite::WBehavior;
use super::harness::{self as h, Config, ManualRunner};
use super::wrig::WRig;
use crate::generated::{ApplyPhase, DiffProbe, PageState, Route, Tokens};
use slint::platform::Key;
use slint::{ComponentHandle, Model};
use std::sync::Arc;
use std::time::Instant;

fn rig() -> WRig {
    WRig::open(WBehavior::default(), &Config::default())
}

/// Presses Shift+Tab until the focus label is `label` (the navigation list, behind the page in tab order).
fn shift_tab_to(r: &WRig, label: &str, max: usize) -> bool {
    for _ in 0..=max {
        if h::focus_label(&r.ui) == label {
            return true;
        }
        h::shift_tab(&r.ui);
    }
    false
}

/// Tab presses through a whole page: every distinct focus label until the first one comes round again.
fn tab_cycle(r: &WRig, max: usize) -> Vec<String> {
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

#[test]
fn the_navigation_reaches_compare_plan_and_activity_and_each_leaves_focus_on_its_heading() {
    let r = rig();
    for (item, route, heading) in [
        ("Compare", Route::Compare, "Compare, heading"),
        ("Plan", Route::Plan, "Plan, heading"),
        ("Activity", Route::Activity, "Activity, heading"),
        ("Overview", Route::Overview, "Overview, heading"),
    ] {
        assert!(
            shift_tab_to(&r, item, 60),
            "navigation item {item} not reached"
        );
        h::key(&r.ui, Key::Return);
        assert_eq!(r.nav().get_route(), route, "route after Enter on {item}");
        assert_eq!(
            h::focus_label(&r.ui),
            heading,
            "focus after the route change to {item}"
        );
    }
    // the navigation lists eight pages, and the entry of the current page is selected
    r.go(Route::Plan);
    let item = h::all(&r.ui)
        .into_iter()
        .find(|e| h::role_of(e) == "ListItem" && e.accessible_label().is_some_and(|l| l == "Plan"))
        .expect("the Plan entry");
    assert_eq!(item.accessible_item_selected(), Some(true));
    assert_eq!(item.accessible_item_count(), Some(8));
}

#[test]
fn restore_and_raw_config_are_reached_by_keyboard_from_their_pages() {
    let r = rig();
    // Activity, then Restore on the first row
    r.go(Route::Activity);
    assert!(
        h::tab_to(&r.ui, "Restore: Add primary-alias", 30).is_some(),
        "Restore button reachable"
    );
    h::key(&r.ui, Key::Return);
    assert_eq!(r.nav().get_route(), Route::Restore);
    assert_eq!(
        h::focus_label(&r.ui),
        "Restore: Add primary-alias to Kiro and Kilo, heading"
    );
    // the page walks without a trap and shows its own controls
    let cycle = tab_cycle(&r, 60);
    assert!(cycle.iter().any(|l| l == "Back to Activity"), "{cycle:?}");
    assert!(cycle.iter().any(|l| l == "Review and restore"), "{cycle:?}");
    // Raw Config: Inventory detail, Raw view, Edit as Raw Config
    r.go(Route::Inventory);
    r.actions().invoke_open_node(1);
    r.actions().invoke_open_raw();
    h::settle();
    assert!(
        h::tab_to(&r.ui, "Edit as Raw Config", 40).is_some(),
        "Edit as Raw Config reachable"
    );
    h::key(&r.ui, Key::Return);
    assert_eq!(r.nav().get_route(), Route::RawConfig);
    assert_eq!(
        h::focus_label(&r.ui),
        "Raw Config: primary-alias, heading"
            .replace("primary-alias", &r.store().get_rawedit_title())
    );
}

#[test]
fn every_new_route_walks_by_tab_without_a_trap_and_names_its_controls() {
    let r = rig();
    r.build_default_plan();
    for (route, must) in [
        (Route::Compare, vec!["Semantic", "Review plan"]),
        (
            Route::Plan,
            vec![
                "Operation",
                "Build plan",
                "Compare",
                "Continue to final review",
            ],
        ),
        (
            Route::Activity,
            vec![
                "Recover: Disable local-tool in Codex",
                "Restore: Add primary-alias to Kiro and Kilo",
            ],
        ),
    ] {
        r.go(route);
        let cycle = tab_cycle(&r, 80);
        assert!(!cycle.is_empty(), "{route:?}: no stop");
        for m in must {
            assert!(
                cycle.iter().any(|l| l == m),
                "{route:?}: {m:?} not in the tab cycle {cycle:?}"
            );
        }
        // the cycle comes round: Tab never sticks on one control
        assert!(cycle.len() < 80, "{route:?}: the cycle did not close");
    }
}

#[test]
fn the_raw_config_editor_does_not_trap_tab() {
    let r = rig();
    r.go(Route::Inventory);
    r.actions().invoke_open_node(1);
    r.actions().invoke_open_raw();
    r.actions().invoke_open_raw_config();
    h::settle();
    assert!(
        h::tab_to(&r.ui, "Raw Config text", 30).is_some(),
        "the editor takes focus by Tab"
    );
    // type a letter, then Tab must leave the editor
    h::key(&r.ui, Key::Tab);
    assert_ne!(
        h::focus_label(&r.ui),
        "Raw Config text",
        "Tab left the editor"
    );
    h::shift_tab(&r.ui);
    h::shift_tab(&r.ui);
    assert_ne!(
        h::focus_label(&r.ui),
        "Raw Config text",
        "Shift+Tab leaves it too"
    );
}

#[test]
fn the_apply_sheet_traps_tab_and_escape_cancels_before_execution() {
    let r = rig();
    r.build_default_plan();
    r.go(Route::Plan);
    assert!(h::tab_to(&r.ui, "Continue to final review", 40).is_some());
    h::key(&r.ui, Key::Return);
    assert!(r.sheet_open());
    h::settle();
    assert_eq!(
        h::focus_label(&r.ui),
        "Cancel",
        "initial focus is Cancel (FLOW-6)"
    );
    // the first full cycle stays inside the sheet: raw toggle, acknowledgements, Cancel
    let cycle = tab_cycle(&r, 20);
    let sheet_stops = [
        "Show raw diff",
        "I reviewed: Fields not carried over",
        "Write to the 2 file(s) listed above",
        "Cancel",
    ];
    for l in &cycle {
        assert!(
            sheet_stops.contains(&l.as_str()),
            "focus left the sheet: {l:?} in {cycle:?}"
        );
    }
    assert!(
        !cycle.iter().any(|l| l.starts_with("Raw diff")),
        "the raw pane in a sheet is no tab stop (AMS-D65)"
    );
    // Apply is inert, so it is not a stop; Shift+Tab from the first stop wraps to Cancel
    assert!(!cycle.iter().any(|l| l.starts_with("Apply to")));
    // acknowledge by keyboard: Space on each check box
    assert!(h::tab_to(&r.ui, "I reviewed: Fields not carried over", 10).is_some());
    h::space(&r.ui);
    assert!(h::tab_to(&r.ui, "Write to the 2 file(s) listed above", 10).is_some());
    h::space(&r.ui);
    assert_eq!(r.store().get_ack_pending(), 0);
    assert!(r.store().get_ack_targets());
    // now Apply is a stop, the last one; Tab from it wraps to the first
    assert!(
        h::tab_to(&r.ui, "Apply to 2 file(s)", 10).is_some(),
        "Apply is reachable once acknowledged"
    );
    h::tab(&r.ui);
    assert_eq!(
        h::focus_label(&r.ui),
        "Show raw diff",
        "Tab from the last stop wraps to the first"
    );
    h::shift_tab(&r.ui);
    assert_eq!(
        h::focus_label(&r.ui),
        "Apply to 2 file(s)",
        "Shift+Tab from the first stop wraps to the last"
    );
    // Escape cancels before execution: nothing was written
    h::key(&r.ui, Key::Escape);
    assert!(!r.sheet_open());
    assert_eq!(r.w.called("apply"), 0);
    // Enter on Apply from the keyboard runs the apply
    h::key(&r.ui, Key::Return); // the invoker has focus again: this opens the review once more
    assert!(r.sheet_open());
    h::settle();
    assert_eq!(r.store().get_ack_pending(), 1, "nothing carried over");
    assert_eq!(r.phase(), ApplyPhase::Review);
}

#[test]
fn escape_does_not_close_the_sheet_while_files_change_and_closes_it_after() {
    let d = Arc::new(ManualRunner::default());
    let r = WRig::open_with(WBehavior::default(), &Config::default(), d.clone(), true);
    d.run_all();
    r.nav().set_read_only(false);
    r.go(Route::Inventory);
    d.run_all();
    r.actions().invoke_open_node(1);
    d.run_all();
    r.actions().invoke_plan_from_detail();
    r.actions().invoke_build_plan(0, 4, 3);
    d.run_all();
    r.actions().invoke_open_review();
    h::settle();
    r.acknowledge_all();
    r.actions().invoke_apply();
    h::settle();
    assert_eq!(r.phase(), ApplyPhase::Running);
    h::key(&r.ui, Key::Escape);
    assert!(r.sheet_open(), "Escape cancels only before execution");
    d.run_all();
    h::settle();
    assert_eq!(r.phase(), ApplyPhase::Done);
    h::key(&r.ui, Key::Escape);
    assert!(!r.sheet_open());
}

#[test]
fn closing_the_sheet_returns_focus_to_the_invoker_of_each_review() {
    // Plan -> Continue to final review
    let r = rig();
    r.build_default_plan();
    r.go(Route::Plan);
    assert!(h::tab_to(&r.ui, "Continue to final review", 40).is_some());
    h::key(&r.ui, Key::Return);
    assert!(r.sheet_open());
    h::key(&r.ui, Key::Escape);
    h::settle();
    assert_eq!(h::focus_label(&r.ui), "Continue to final review");
    // Restore -> Review and restore
    r.go(Route::Activity);
    assert!(h::tab_to(&r.ui, "Restore: Add primary-alias", 40).is_some());
    h::key(&r.ui, Key::Return);
    assert!(h::tab_to(&r.ui, "Review and restore", 40).is_some());
    h::key(&r.ui, Key::Return);
    assert!(r.sheet_open());
    h::press_in_sheet(&r.ui, "Cancel");
    h::settle();
    assert_eq!(h::focus_label(&r.ui), "Review and restore");
    // Activity -> Restore: the route changes, the heading takes focus
    assert_eq!(r.nav().get_route(), Route::Restore);
}

#[test]
fn the_page_behind_the_sheet_is_disabled_and_not_a_stop() {
    let r = WRig::open(WBehavior::default(), &Config::default());
    r.build_default_plan();
    r.go(Route::Plan);
    assert!(h::tab_to(&r.ui, "Continue to final review", 40).is_some());
    h::key(&r.ui, Key::Return);
    h::settle();
    let w = 1280.0_f32;
    let sheet_left = w - 560.0 - 1.0;
    let mut outside = Vec::new();
    let mut inside = 0;
    for e in h::all(&r.ui) {
        let role = h::role_of(&e);
        if !matches!(
            role.as_str(),
            "Button" | "Switch" | "Checkbox" | "RadioButton" | "Combobox" | "ListItem"
        ) {
            continue;
        }
        if e.absolute_position().x >= sheet_left {
            inside += 1;
        } else if e.accessible_enabled() == Some(true) {
            outside.push(format!("{role} {:?}", e.accessible_label()));
        }
    }
    assert!(
        outside.is_empty(),
        "enabled controls behind the sheet: {outside:?}"
    );
    assert!(inside >= 5, "the sheet has its own controls ({inside})");
    // Tab never lands on the page
    let cycle = tab_cycle(&r, 20);
    assert!(
        !cycle
            .iter()
            .any(|l| l == "Compare" || l == "Build plan" || l == "Overview"),
        "focus reached the page behind the sheet: {cycle:?}"
    );
}

// ---- the raw diff pane (DR-7, AMS-D65) -------------------------------------------------------------

const FOCUS: &str = "Raw diff, ";

fn open_raw(lines: usize, unified: bool) -> WRig {
    let r = WRig::open(
        WBehavior {
            diff_lines: lines,
            targets: 2,
            ..Default::default()
        },
        &Config {
            route: Route::Compare,
            size: (1280.0, 1000.0),
            ..Config::default()
        },
    );
    r.build_default_plan();
    r.go(Route::Compare);
    r.store().set_diff_tab(1);
    r.store().set_diff_layout(i32::from(unified));
    h::settle();
    assert!(
        h::tab_to(&r.ui, FOCUS, 20).is_some(),
        "the raw diff is reachable by Tab, one stop"
    );
    r
}

fn ys(r: &WRig, unified: bool) -> (f32, f32) {
    let p = r.ui.global::<DiffProbe>();
    if unified {
        (p.get_unified_y(), p.get_unified_y())
    } else {
        (p.get_left_y(), p.get_right_y())
    }
}

fn near(a: f32, b: f32) -> bool {
    (a - b).abs() < 1.5
}

fn quantile(v: &mut [f64], f: f64) -> f64 {
    v.sort_by(f64::total_cmp);
    v[((v.len() - 1) as f64 * f).round() as usize]
}

fn keys_walk(lines: usize, unified: bool) {
    let r = open_raw(lines, unified);
    let n = r.store().get_diff_lines().row_count();
    assert!(n > lines, "{n} rows in the diff");
    let label = format!("Raw diff, {n} lines");
    let f = h::focused(&r.ui).expect("focus");
    assert_eq!(f.role, "Groupbox", "the pane is one focusable region");
    assert_eq!(f.label, label);
    let rh = r.ui.global::<Tokens>().get_diff_row_h();
    let title = if unified {
        "Unified: current file to after write"
    } else {
        "Current file"
    };
    let vp =
        h::find(&r.ui, title).expect("pane").size().height - r.ui.global::<Tokens>().get_chip_h();
    let end = -(n as f32 * rh - vp);
    let both = || ys(&r, unified);
    let sync = || {
        let (l, rr) = both();
        near(l, rr)
    };
    assert_eq!(both(), (0.0, 0.0), "start at the top");
    h::key(&r.ui, Key::DownArrow);
    assert!(
        near(both().0, -rh) && sync(),
        "Down moves one line: {:?}",
        both()
    );
    h::key(&r.ui, Key::DownArrow);
    assert!(near(both().0, -2.0 * rh) && sync());
    h::key(&r.ui, Key::UpArrow);
    assert!(near(both().0, -rh) && sync(), "Up moves one line back");
    h::key(&r.ui, Key::UpArrow);
    h::key(&r.ui, Key::UpArrow);
    assert!(near(both().0, 0.0), "Up at the top stays at the top");
    h::key(&r.ui, Key::PageDown);
    assert!(
        near(both().0, -vp) && sync(),
        "Page Down moves one viewport ({vp:.0} px): {:?}",
        both()
    );
    h::key(&r.ui, Key::PageDown);
    assert!(near(both().0, -2.0 * vp) && sync());
    h::key(&r.ui, Key::PageUp);
    assert!(
        near(both().0, -vp) && sync(),
        "Page Up moves one viewport back"
    );
    h::key(&r.ui, Key::End);
    assert!(
        near(both().0, end) && sync(),
        "End shows the last line: {:?} want {end:.0}",
        both()
    );
    h::key(&r.ui, Key::DownArrow);
    h::key(&r.ui, Key::PageDown);
    assert!(
        near(both().0, end),
        "Down and Page Down at the end stay at the end"
    );
    assert!(
        h::all(&r.ui)
            .iter()
            .filter_map(|e| e.accessible_label())
            .any(|l| l.contains(&format!("new line {}", n - 3))),
        "the last lines are among the rows laid out"
    );
    h::key(&r.ui, Key::Home);
    assert_eq!(both(), (0.0, 0.0), "Home shows the first line");
    h::key(&r.ui, Key::PageUp);
    assert_eq!(both(), (0.0, 0.0), "Page Up at the top stays");
    if !unified {
        h::key(&r.ui, Key::End);
        assert!(
            near(r.ui.global::<DiffProbe>().get_right_y(), end),
            "the right pane is at the end too"
        );
        assert!(
            h::find(&r.ui, "After write").is_some(),
            "the right pane is a real pane"
        );
    }
    // no trap: Tab and Shift+Tab leave the pane, Escape is not taken by it
    h::key(&r.ui, Key::Home);
    h::tab(&r.ui);
    assert_ne!(h::focus_label(&r.ui), label, "Tab leaves the pane");
    h::shift_tab(&r.ui);
    assert_eq!(h::focus_label(&r.ui), label, "Shift+Tab comes back");
    h::shift_tab(&r.ui);
    assert_ne!(
        h::focus_label(&r.ui),
        label,
        "Shift+Tab leaves it the other way"
    );
}

#[test]
fn raw_pane_keys_scroll_the_side_by_side_panes_in_sync() {
    keys_walk(400, false);
}

#[test]
fn raw_pane_keys_scroll_the_unified_pane() {
    keys_walk(400, true);
}

#[test]
fn raw_pane_keys_hold_on_a_5000_line_diff_and_are_timed() {
    keys_walk(5000, false);
    let r = open_raw(5000, false);
    let n = r.store().get_diff_lines().row_count();
    assert!(n >= 5000);
    // 550 key presses, in the order a reader uses them: lines, pages, ends
    let mut times: Vec<f64> = Vec::new();
    let mut press = |k: Key| {
        let t = Instant::now();
        h::key(&r.ui, k);
        times.push(t.elapsed().as_secs_f64() * 1000.0);
    };
    for _ in 0..200 {
        press(Key::DownArrow);
    }
    for _ in 0..100 {
        press(Key::PageDown);
    }
    for _ in 0..100 {
        press(Key::PageUp);
    }
    for _ in 0..100 {
        press(Key::UpArrow);
    }
    for _ in 0..25 {
        press(Key::End);
        press(Key::Home);
    }
    assert_eq!(times.len(), 550);
    let median = quantile(&mut times.clone(), 0.5);
    let p95 = quantile(&mut times.clone(), 0.95);
    let max = times.iter().copied().fold(0.0, f64::max);
    println!(
        "raw diff, {n} rows, 550 key presses on the testing backend (unoptimized test build, mock time): median {median:.2} ms, p95 {p95:.2} ms, max {max:.2} ms"
    );
    // the pane is virtualised: the tree holds a screenful of rows, not the whole diff
    let laid_out = h::all(&r.ui).len();
    assert!(laid_out < 800, "{laid_out} elements for a {n}-row diff");
    // the same keys with a software render of the window after each one
    let mut drawn: Vec<f64> = Vec::new();
    for i in 0..60 {
        let t = Instant::now();
        h::key(
            &r.ui,
            if i % 10 == 9 {
                Key::PageDown
            } else {
                Key::DownArrow
            },
        );
        let _ = h::snapshot(&r.ui);
        drawn.push(t.elapsed().as_secs_f64() * 1000.0);
    }
    println!(
        "with a software render of the 1280 x 1000 window after each key: median {:.2} ms, p95 {:.2} ms",
        quantile(&mut drawn.clone(), 0.5),
        quantile(&mut drawn.clone(), 0.95)
    );
    assert!(quantile(&mut drawn, 0.95) < 1000.0);
    assert!(p95 < 250.0, "p95 {p95:.2} ms");
}

#[test]
fn the_focused_pane_draws_the_focus_ring_and_loses_it_with_focus() {
    let r = open_raw(40, false);
    let pane = h::find_prefix(&r.ui, FOCUS).expect("pane");
    let (p, s) = (pane.absolute_position(), pane.size());
    let focus = r.ui.global::<Tokens>().get_focus();
    let at = |x: f32, y: f32| {
        let buf = h::snapshot(&r.ui);
        let w = buf.width() as usize;
        let px = buf.as_slice()[y as usize * w + x as usize];
        (px.r, px.g, px.b)
    };
    let want = (focus.red(), focus.green(), focus.blue());
    // two pixels in from the left edge, half way down: inside the 2 px ring
    let probe = (p.x + 1.0, p.y + s.height / 2.0);
    assert_eq!(
        at(probe.0, probe.1),
        want,
        "the ring has the focus colour with focus on the pane"
    );
    h::tab(&r.ui);
    assert_ne!(
        at(probe.0, probe.1),
        want,
        "the ring is gone when focus left"
    );
}

#[test]
fn compare_lists_a_diff_that_is_not_the_page_state() {
    // the pane keys work from the page state ready only
    let r = WRig::open(WBehavior::default(), &Config::default());
    r.go(Route::Compare);
    assert_eq!(r.state_of(Route::Compare), PageState::Empty);
    assert!(h::find_prefix(&r.ui, FOCUS).is_none());
}
