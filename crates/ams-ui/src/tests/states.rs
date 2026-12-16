//! Every page state renders on every Phase 1 screen: ready, loading, empty, error, busy and stale
//! (FR-INV-7, INV-15, FLOW-1, FLOW-15), plus the real service flows that produce them.

use super::fake::Behavior;
use super::harness::{self as h, Config, ManualRunner, Rig};
use crate::generated::{ErrorInfo, PageState, Route};
use i_slint_backend_testing::{AccessibleLiveness, AccessibleRole};
use std::sync::Arc;

const ROUTES: [Route; 6] = [
    Route::Overview,
    Route::Clients,
    Route::Inventory,
    Route::Coverage,
    Route::Settings,
    Route::Raw,
];

fn error_info() -> ErrorInfo {
    ErrorInfo {
        code: "AMS-ADP-012".into(),
        title: "Test failure title".into(),
        protection: "Read-only mode. No client file was changed.".into(),
        cause: "The adapter could not read the source.".into(),
        next: "Rescan, then open the diagnostics.".into(),
    }
}

fn anchor(route: Route, st: PageState) -> &'static str {
    match (route, st) {
        (_, PageState::Error) => "Test failure title",
        (_, PageState::Stale) => "Changed externally",
        (Route::Overview, PageState::Empty) => "No AI client was detected",
        (Route::Clients, PageState::Empty) => "Copilot CLI was not detected",
        (Route::Inventory, PageState::Empty) => "No MCP servers found",
        (Route::Coverage, PageState::Empty) => "Nothing to compare yet",
        (Route::Settings, PageState::Empty) => "Nothing to show yet",
        (Route::Raw, PageState::Empty) => "No source selected",
        (Route::Overview | Route::Clients, PageState::Loading) => {
            "Reading the known global locations"
        }
        (Route::Inventory, PageState::Loading) => "Reading the inventory",
        (Route::Coverage, PageState::Loading) => "Reading the coverage",
        (Route::Settings, PageState::Loading) => "Loading the settings",
        (Route::Raw, PageState::Loading) => "Reading the source",
        (_, PageState::Busy) => "",
        (Route::Overview, PageState::Ready) => "Scan finished",
        (Route::Clients, PageState::Ready) => "Layer stack",
        (Route::Inventory, PageState::Ready) => "Inventory.",
        (Route::Coverage, PageState::Ready) => "Coverage matrix",
        (Route::Settings, PageState::Ready) => "Mode",
        (Route::Raw, PageState::Ready) => "Redacted raw text",
        // the write routes and the conflict and confirmation states are covered in `writestates`
        _ => "",
    }
}

#[test]
fn every_page_state_renders_on_every_screen() {
    let mut rows = vec![];
    for route in ROUTES {
        for st in [
            PageState::Ready,
            PageState::Loading,
            PageState::Empty,
            PageState::Error,
            PageState::Busy,
            PageState::Stale,
        ] {
            let r = Rig::open(
                Behavior::default(),
                &Config {
                    route,
                    ..Config::default()
                },
            );
            if route == Route::Raw {
                r.open_raw();
            }
            let s = r.store();
            let set = error_info();
            s.set_overview_error(set.clone());
            s.set_inventory_error(set.clone());
            s.set_coverage_error(set.clone());
            s.set_settings_error(set.clone());
            s.set_raw_error(set);
            r.force_state(st);
            let heading = h::all(&r.ui).iter().any(|e| {
                e.accessible_label()
                    .is_some_and(|l| l.ends_with(", heading"))
            });
            assert!(heading, "{route:?}/{st:?}: the page heading stays");
            let a = anchor(route, st);
            let hit = if a.is_empty() {
                h::all(&r.ui)
                    .iter()
                    .any(|e| e.accessible_role() == Some(AccessibleRole::ProgressIndicator))
            } else {
                h::find_prefix(&r.ui, a).is_some()
            };
            assert!(hit, "{route:?}/{st:?}: expected {a:?} on screen");
            if st == PageState::Error {
                let live = h::find_prefix(&r.ui, "Test failure title")
                    .and_then(|e| e.accessible_live_region());
                assert_eq!(
                    live,
                    Some(AccessibleLiveness::Assertive),
                    "{route:?}: a blocking error is announced assertively"
                );
                assert!(
                    h::find_prefix(&r.ui, "Test failure title")
                        .and_then(|e| e.accessible_label())
                        .is_some_and(|l| l.contains("AMS-ADP-012")),
                    "the error shows its code"
                );
            }
            rows.push(format!("{route:?}/{st:?} ok"));
        }
    }
    assert_eq!(rows.len(), 36);
}

#[test]
fn service_flags_produce_the_states() {
    // nothing detected: Overview and Clients are empty, and "not detected" is not an error
    let r = Rig::open(
        Behavior {
            none_detected: true,
            ..Default::default()
        },
        &Config::default(),
    );
    assert_eq!(r.store().get_overview_state(), PageState::Empty);
    assert!(h::find_prefix(&r.ui, "No AI client was detected").is_some());
    assert_eq!(
        r.store().get_health_text(),
        "0 ready, 0 warning, 5 not detected"
    );
    // stale
    let r = Rig::open(
        Behavior {
            stale: true,
            ..Default::default()
        },
        &Config::default(),
    );
    assert_eq!(r.store().get_overview_state(), PageState::Stale);
    assert!(h::find_prefix(&r.ui, "Changed externally").is_some());
    h::press(&r.ui, "Rescan");
    assert!(
        r.svc.calls.lock().unwrap().iter().any(|c| c == "scan"),
        "Rescan asks the service to scan"
    );
    for route in [Route::Inventory, Route::Coverage] {
        r.go(route);
        assert!(
            h::find_prefix(&r.ui, "Changed externally").is_some(),
            "{route:?}: stale banner"
        );
    }
    // not scanned yet: the places to be read are listed and the banner says so
    let r = Rig::open(
        Behavior {
            unscanned: true,
            ..Default::default()
        },
        &Config::default(),
    );
    assert!(h::find_prefix(&r.ui, "Not scanned yet").is_some());
    assert_eq!(r.store().get_health_text(), "Scan not run yet");
    assert_eq!(slint::Model::row_count(&r.store().get_locations()), 6);
    // empty inventory and coverage
    let r = Rig::open(
        Behavior {
            empty_inventory: true,
            empty_coverage: true,
            ..Default::default()
        },
        &Config::default(),
    );
    r.go(Route::Inventory);
    assert_eq!(r.store().get_inventory_state(), PageState::Empty);
    r.go(Route::Coverage);
    assert_eq!(r.store().get_coverage_state(), PageState::Empty);
}

#[test]
fn a_service_error_shows_the_four_part_panel_and_retry_recovers() {
    let r = Rig::open(
        Behavior {
            fail: Some("clients"),
            ..Default::default()
        },
        &Config::default(),
    );
    assert_eq!(r.store().get_overview_state(), PageState::Error);
    let label = h::find_prefix(&r.ui, "AMS could not read the clients data")
        .and_then(|e| e.accessible_label())
        .expect("error panel");
    for part in [
        "Read-only mode. No client file was created or changed.",
        "The adapter could not read the source within its limit.",
        "Rescan, then open Diagnostics if the problem stays.",
        "AMS-ADP-012",
    ] {
        assert!(label.contains(part), "the error names {part:?}: {label}");
    }
    r.svc.behavior.lock().unwrap().fail = None;
    h::press(&r.ui, "Retry");
    assert_eq!(r.store().get_overview_state(), PageState::Ready);
    // the other screens
    for (flag, route) in [
        ("inventory", Route::Inventory),
        ("coverage", Route::Coverage),
        ("settings", Route::Settings),
    ] {
        let r = Rig::open(
            Behavior {
                fail: Some(flag),
                ..Default::default()
            },
            &Config::default(),
        );
        r.go(route);
        assert!(
            h::find_prefix(&r.ui, "AMS could not read the").is_some(),
            "{flag}: error panel"
        );
    }
}

#[test]
fn scan_shows_busy_with_cancel_and_cancel_restores_the_last_result() {
    let d = Arc::new(ManualRunner::default());
    let r = Rig::open_with(Behavior::default(), &Config::default(), d.clone());
    assert_eq!(
        r.store().get_overview_state(),
        PageState::Loading,
        "loading until the first reply"
    );
    d.run_all();
    h::settle();
    assert_eq!(r.store().get_overview_state(), PageState::Ready);
    h::press(&r.ui, "Scan now");
    assert_eq!(r.store().get_overview_state(), PageState::Busy);
    assert!(h::find_prefix(&r.ui, "Scanning the known global locations").is_some());
    assert!(
        h::find(&r.ui, "Cancel").is_some(),
        "a running scan can be cancelled"
    );
    assert_eq!(
        h::find(&r.ui, "Scanning").and_then(|e| e.accessible_enabled()),
        Some(false),
        "Scan now is off while scanning"
    );
    d.run_all();
    h::settle();
    assert_eq!(r.store().get_overview_state(), PageState::Ready);
    // second scan, cancelled before its reply arrives: the late reply is ignored
    h::press(&r.ui, "Scan now");
    assert_eq!(r.store().get_overview_state(), PageState::Busy);
    h::press(&r.ui, "Cancel");
    assert_eq!(r.store().get_overview_state(), PageState::Ready);
    d.run_all();
    h::settle();
    assert_eq!(
        r.store().get_overview_state(),
        PageState::Ready,
        "the cancelled scan's reply changes nothing"
    );
}

#[test]
fn nothing_scans_by_itself() {
    let r = Rig::open(Behavior::default(), &Config::default());
    h::settle();
    let calls = r.svc.calls.lock().unwrap().clone();
    assert!(
        !calls
            .iter()
            .any(|c| c == "scan" || c == "check_for_updates" || c == "open_release_page"),
        "start-up calls: {calls:?}"
    );
}
