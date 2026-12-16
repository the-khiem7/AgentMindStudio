//! Every page state renders on every new route and the apply sheet shows every phase (INV-15, FLOW-6,
//! FLOW-15): ready, loading, empty, error, busy, stale, conflict (a file changed: the plan is invalid,
//! rescan) and confirmation. Each combination is laid out and rendered by the software renderer.

use super::fakewrite::WBehavior;
use super::harness::{self as h, Config};
use super::wrig::WRig;
use crate::generated::{ApplyPhase, ErrorInfo, PageState, Route, SheetKind};
use i_slint_backend_testing::{AccessibleLiveness, AccessibleRole};

const ROUTES: [Route; 5] = [
    Route::Compare,
    Route::Plan,
    Route::Activity,
    Route::Restore,
    Route::RawConfig,
];

const STATES: [PageState; 8] = [
    PageState::Ready,
    PageState::Loading,
    PageState::Empty,
    PageState::Error,
    PageState::Busy,
    PageState::Stale,
    PageState::Conflict,
    PageState::Confirm,
];

fn error_info() -> ErrorInfo {
    ErrorInfo {
        code: "AMS-ENG-011".into(),
        title: "Test failure title".into(),
        protection: "Every written file was restored from the snapshot.".into(),
        cause: "A file could not be written.".into(),
        next: "Rescan, then review a new plan.".into(),
    }
}

fn anchor(route: Route, st: PageState) -> &'static str {
    match (route, st) {
        (_, PageState::Error) => "Test failure title",
        (_, PageState::Stale) => "Changed externally",
        (_, PageState::Busy) => "",
        (Route::Compare | Route::Plan, PageState::Conflict) => "Changed after this plan was made",
        (Route::Restore, PageState::Conflict) => "A file changed after this restore was prepared",
        (Route::RawConfig, PageState::Conflict) => "The file changed after you opened it",
        (Route::Activity, PageState::Conflict) => "Changed after this plan was made",
        (Route::Plan, PageState::Confirm) => "Build this plan?",
        (Route::Activity, PageState::Confirm) => "Recover this operation?",
        (_, PageState::Confirm) => "Confirm. ",
        (Route::Compare, PageState::Loading) => "Building the comparison",
        (Route::Plan, PageState::Loading) => "Loading the plan",
        (Route::Activity, PageState::Loading) => "Reading the operation history",
        (Route::Restore, PageState::Loading) => "Reading the snapshot",
        (Route::RawConfig, PageState::Loading) => "Reading the source",
        (Route::Compare, PageState::Empty) => "Nothing to compare yet",
        (Route::Plan, PageState::Empty) => "No item chosen",
        (Route::Activity, PageState::Empty) => "No operations yet",
        (Route::Restore, PageState::Empty) => "No operation chosen",
        (Route::RawConfig, PageState::Empty) => "No source chosen",
        (Route::Compare, PageState::Ready) => "Semantic changes.",
        (Route::Plan, PageState::Ready) => "OPERATION",
        (Route::Activity, PageState::Ready) => "Add primary-alias to Kiro and Kilo",
        (Route::Restore, PageState::Ready) => "FINGERPRINTS",
        (Route::RawConfig, PageState::Ready) => "Stronger warnings than the guided forms",
        _ => "",
    }
}

fn set_state(r: &WRig, route: Route, st: PageState) {
    let s = r.store();
    s.set_compare_error(error_info());
    s.set_plan_error(error_info());
    s.set_activity_error(error_info());
    s.set_restore_error(error_info());
    s.set_rawedit_error(error_info());
    match route {
        Route::Compare => s.set_compare_state(st),
        Route::Plan => s.set_plan_state(st),
        Route::Activity => s.set_activity_state(st),
        Route::Restore => s.set_restore_state(st),
        _ => s.set_rawedit_state(st),
    }
    h::settle();
}

/// A window with a review, an operation history, a restore preview and a Raw Config text behind it,
/// on the route under test.
fn prepared(route: Route) -> WRig {
    let r = WRig::open(
        WBehavior::default(),
        &Config {
            size: (1280.0, 3200.0),
            ..Config::default()
        },
    );
    match route {
        Route::Restore => {
            r.go(Route::Activity);
            r.actions().invoke_restore_preview(0);
            h::settle();
        }
        Route::RawConfig => {
            r.go(Route::Inventory);
            r.actions().invoke_open_node(1);
            r.actions().invoke_open_raw_config();
            h::settle();
        }
        Route::Activity => r.go(Route::Activity),
        _ => {
            r.build_default_plan();
            r.go(route);
        }
    }
    assert_eq!(r.nav().get_route(), route);
    r
}

#[test]
fn every_page_state_renders_on_every_write_screen() {
    let mut rows = 0;
    for route in ROUTES {
        for st in STATES {
            let r = prepared(route);
            set_state(&r, route, st);
            let heading = h::all(&r.ui).iter().any(|e| {
                e.accessible_label()
                    .is_some_and(|l| l.ends_with(", heading"))
            });
            assert!(heading, "{route:?}/{st:?}: the page heading stays");
            let a = anchor(route, st);
            let hit = if a.is_empty() {
                // busy: a progress bar with its words
                h::all(&r.ui)
                    .iter()
                    .any(|e| e.accessible_role() == Some(AccessibleRole::ProgressIndicator))
            } else {
                h::find_prefix(&r.ui, a).is_some()
            };
            assert!(hit, "{route:?}/{st:?}: expected {a:?} on screen");
            match st {
                PageState::Error => {
                    let e = h::find_prefix(&r.ui, "Test failure title").expect("error");
                    assert_eq!(
                        e.accessible_live_region(),
                        Some(AccessibleLiveness::Assertive)
                    );
                    assert!(
                        e.accessible_label()
                            .is_some_and(|l| l.contains("AMS-ENG-011"))
                    );
                }
                PageState::Conflict => {
                    let e = h::find_prefix(&r.ui, a).expect("conflict");
                    assert_eq!(
                        e.accessible_live_region(),
                        Some(AccessibleLiveness::Assertive),
                        "{route:?}: a conflict is announced assertively"
                    );
                    assert!(
                        h::find(&r.ui, "Rescan and compare").is_some(),
                        "{route:?}: a conflict offers the rescan"
                    );
                }
                PageState::Confirm => {
                    assert!(
                        h::find(&r.ui, "Cancel").is_some(),
                        "{route:?}: a confirmation offers Cancel"
                    );
                }
                _ => {}
            }
            // the page behind a conflict is gone (the plan is invalid); behind a confirmation it stays
            if route == Route::Plan && st == PageState::Conflict {
                assert!(
                    h::find_prefix(&r.ui, "OPERATION").is_none(),
                    "an invalid plan is hidden"
                );
            }
            if route == Route::Plan && st == PageState::Confirm {
                assert!(
                    h::find_prefix(&r.ui, "OPERATION").is_some(),
                    "the page stays beside a confirmation"
                );
            }
            // every combination is drawn
            let shot = h::snapshot(&r.ui);
            assert!(shot.width() > 0 && shot.height() > 0);
            rows += 1;
        }
    }
    assert_eq!(rows, 40, "five routes in eight states");
}

#[test]
fn the_apply_sheet_shows_each_phase_with_its_own_title_and_actions() {
    for (phase, title, button) in [
        (ApplyPhase::Review, "Review before writing", "Cancel"),
        (
            ApplyPhase::Running,
            "Writing, do not close the app",
            "Cancel",
        ),
        (ApplyPhase::Done, "Change applied and verified", "Close"),
        (ApplyPhase::Conflict, "Nothing was changed", "Close"),
        (ApplyPhase::Failed, "The change did not complete", "Close"),
    ] {
        let r = WRig::open(
            WBehavior::default(),
            &Config {
                size: (1280.0, 3200.0),
                ..Config::default()
            },
        );
        r.build_default_plan();
        r.store().set_apply_error(error_info());
        r.nav().set_sheet(SheetKind::Apply);
        r.store().set_apply_phase(phase);
        h::settle();
        assert!(
            h::find(&r.ui, title).is_some(),
            "{phase:?}: sheet title {title:?}"
        );
        assert!(
            h::all(&r.ui)
                .iter()
                .any(|e| h::role_of(e) == "Button"
                    && e.accessible_label().is_some_and(|l| l == button)),
            "{phase:?}: {button}"
        );
        let apply_visible = h::all(&r.ui).iter().any(|e| {
            h::role_of(e) == "Button"
                && e.accessible_label()
                    .is_some_and(|l| l.starts_with("Apply to") || l == "Rescan and compare")
                && e.computed_opacity() > 0.01
                && e.size().width > 1.0
        });
        assert_eq!(
            apply_visible,
            matches!(phase, ApplyPhase::Review | ApplyPhase::Conflict),
            "{phase:?}: Apply is offered only in review (and the rescan in a conflict)"
        );
        if phase == ApplyPhase::Failed {
            let e = h::find_prefix(&r.ui, "Test failure title").expect("failure text");
            assert_eq!(
                e.accessible_live_region(),
                Some(AccessibleLiveness::Assertive)
            );
        }
        let _ = h::snapshot(&r.ui);
    }
}
