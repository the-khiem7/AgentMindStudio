//! Keyboard walk across the Phase 1 screens (A11Y-1, A11Y-2, TST-53): skip link, navigation, the
//! coverage grid, the inventory tree, Settings controls, the Raw view and the About sheet.

use super::fake::{Behavior, UpdateOutcome};
use super::harness::{self as h, Config, Rig};
use crate::generated::{Route, SheetKind, Tokens};
use ams_service_api::Service;
use slint::ComponentHandle;
use slint::platform::Key;

fn rig() -> Rig {
    Rig::open(Behavior::default(), &Config::default())
}

#[test]
fn skip_link_is_the_first_stop_and_moves_focus_to_the_main_region() {
    let r = rig();
    // the page heading has focus at start; Shift+Tab walks back through the banner to the skip link
    assert_eq!(h::focus_label(&r.ui), "Overview, heading");
    let mut seen = vec![];
    for _ in 0..16 {
        h::shift_tab(&r.ui);
        seen.push(h::focus_label(&r.ui));
        if seen.last().is_some_and(|s| s == "Skip to content") {
            break;
        }
    }
    assert!(
        seen.last().is_some_and(|s| s == "Skip to content"),
        "skip link not reached: {seen:?}"
    );
    h::key(&r.ui, Key::Return);
    assert_eq!(
        h::focus_label(&r.ui),
        "Page content",
        "the skip link moves focus to the main region"
    );
}

#[test]
fn tab_order_follows_reading_order_on_the_overview() {
    let r = rig();
    let mut order = vec![];
    for _ in 0..8 {
        h::tab(&r.ui);
        order.push(h::focus_label(&r.ui));
    }
    assert_eq!(order[0], "Scan now");
    assert_eq!(order[1], "Add a custom global path");
    assert!(order[2].starts_with("Copilot CLI, Ready"), "{order:?}");
    assert!(
        order[3].starts_with("Copilot VS Code, Partially readable"),
        "{order:?}"
    );
    // cards expand with Enter and Space, with no focus stop nested inside a card (A11Y-1)
    for _ in 0..5 {
        h::shift_tab(&r.ui);
    }
    assert!(
        h::focus_label(&r.ui).starts_with("Copilot CLI"),
        "{}",
        h::focus_label(&r.ui)
    );
    assert_eq!(
        h::find_prefix(&r.ui, "Copilot CLI, Ready").and_then(|e| e.accessible_expanded()),
        Some(false)
    );
    h::key(&r.ui, Key::Return);
    assert_eq!(
        h::find_prefix(&r.ui, "Copilot CLI, Ready").and_then(|e| e.accessible_expanded()),
        Some(true)
    );
    h::space(&r.ui);
    assert_eq!(
        h::find_prefix(&r.ui, "Copilot CLI, Ready").and_then(|e| e.accessible_expanded()),
        Some(false)
    );
    h::key(&r.ui, Key::RightArrow);
    assert_eq!(
        h::find_prefix(&r.ui, "Copilot CLI, Ready").and_then(|e| e.accessible_expanded()),
        Some(true)
    );
}

#[test]
fn every_route_change_moves_focus_to_the_new_page_heading() {
    let r = rig();
    for (item, route, heading) in [
        ("Clients", Route::Clients, "Clients, heading"),
        ("Inventory", Route::Inventory, "Inventory, heading"),
        ("Coverage", Route::Coverage, "Coverage, heading"),
        ("Settings", Route::Settings, "Settings, heading"),
        ("Overview", Route::Overview, "Overview, heading"),
    ] {
        // go back to the navigation list item by Shift+Tab, then activate it from the keyboard
        let mut reached = false;
        for _ in 0..40 {
            if h::focus_label(&r.ui) == item {
                reached = true;
                break;
            }
            h::shift_tab(&r.ui);
        }
        assert!(reached, "navigation item {item} not reached");
        h::key(&r.ui, Key::Return);
        assert_eq!(r.nav().get_route(), route, "route after Enter on {item}");
        assert_eq!(
            h::focus_label(&r.ui),
            heading,
            "focus after the route change to {item}"
        );
    }
}

#[test]
fn clients_screen_segmented_picker_and_layer_stack_use_arrow_keys() {
    let r = rig();
    r.go(Route::Clients);
    assert_eq!(r.store().get_client_idx(), 0);
    assert!(
        h::tab_to(&r.ui, "Copilot CLI", 8).is_some(),
        "the picker is reachable"
    );
    h::key(&r.ui, Key::RightArrow);
    h::key(&r.ui, Key::RightArrow);
    assert_eq!(
        r.store().get_client_idx(),
        2,
        "two Right arrows select Codex"
    );
    assert_eq!(h::focus_label(&r.ui), "Codex");
    // the layer stack of Codex has three layers, nearest first
    assert!(
        h::tab_to(&r.ui, "Layer 1 of 3", 6).is_some() || h::tab_to(&r.ui, "Layer", 6).is_some()
    );
    h::key(&r.ui, Key::DownArrow);
    assert_eq!(r.store().get_layer_idx(), 1);
    assert!(
        h::focus_label(&r.ui).starts_with("Layer 2 of 3"),
        "{}",
        h::focus_label(&r.ui)
    );
    h::key(&r.ui, Key::UpArrow);
    assert_eq!(r.store().get_layer_idx(), 0);
}

#[test]
fn coverage_grid_keys_and_enter_opens_the_inventory_detail() {
    let r = rig();
    r.go(Route::Coverage);
    assert!(
        h::tab_to(&r.ui, "collision, Copilot CLI, Present", 12).is_some(),
        "Tab enters the grid at the first cell: {}",
        h::focus_str(&r.ui)
    );
    h::key(&r.ui, Key::RightArrow);
    assert!(
        h::focus_label(&r.ui).contains("Copilot VS Code, Present"),
        "{}",
        h::focus_label(&r.ui)
    );
    h::key(&r.ui, Key::DownArrow);
    assert!(
        h::focus_label(&r.ui).starts_with("primary-alias, Copilot VS Code"),
        "{}",
        h::focus_label(&r.ui)
    );
    h::key(&r.ui, Key::End);
    assert!(
        h::focus_label(&r.ui).starts_with("primary-alias, Cline"),
        "End goes to the last cell of the row: {}",
        h::focus_label(&r.ui)
    );
    h::key(&r.ui, Key::Home);
    assert!(
        h::focus_label(&r.ui).starts_with("primary-alias, row"),
        "Home goes to the row header: {}",
        h::focus_label(&r.ui)
    );
    h::ctrl(&r.ui, Key::End);
    assert!(
        h::focus_label(&r.ui).starts_with("remote-beta, Cline"),
        "Ctrl+End: last cell of the grid: {}",
        h::focus_label(&r.ui)
    );
    h::ctrl(&r.ui, Key::Home);
    assert!(
        h::focus_label(&r.ui).starts_with("collision, row"),
        "Ctrl+Home: first cell of the grid: {}",
        h::focus_label(&r.ui)
    );
    // one tab stop: Tab leaves the grid
    h::tab(&r.ui);
    assert!(
        !h::focus_label(&r.ui).contains("collision"),
        "Tab leaves the grid: {}",
        h::focus_label(&r.ui)
    );
    // Enter on a cell opens the structured detail on the Inventory screen (read only)
    h::shift_tab(&r.ui);
    h::key(&r.ui, Key::Return);
    assert_eq!(r.nav().get_route(), Route::Inventory);
    assert!(r.store().get_detail_shown());
    assert_eq!(r.store().get_detail_title(), "primary-alias");
    assert!(r.svc.calls.lock().unwrap().iter().any(|c| c == "detail"));
}

#[test]
fn inventory_tree_expands_with_right_and_left_and_enter_opens_the_detail() {
    // tall enough that the twelve rows of the tree are all inside the scrolled view
    let r = Rig::open(
        Behavior::default(),
        &Config {
            size: (1280.0, 1100.0),
            ..Config::default()
        },
    );
    r.go(Route::Inventory);
    let rows = |r: &Rig| slint::Model::row_count(&r.store().get_inv_nodes());
    let start = rows(&r);
    assert_eq!(
        start, 11,
        "the local-tool group is collapsed: 12 nodes, 1 hidden"
    );
    assert!(
        h::tab_to(&r.ui, "Level 1, MCP servers", 12).is_some(),
        "{}",
        h::focus_str(&r.ui)
    );
    // header, primary-alias, its bindings (Claude Code, Cursor and Cline among them), then local-tool
    for _ in 0..16 {
        if h::focus_label(&r.ui).contains("local-tool") {
            break;
        }
        h::key(&r.ui, Key::DownArrow);
    }
    assert!(
        h::focus_label(&r.ui).contains("local-tool"),
        "{}",
        h::focus_label(&r.ui)
    );
    h::key(&r.ui, Key::RightArrow);
    assert_eq!(rows(&r), start + 1, "Right expands local-tool");
    h::key(&r.ui, Key::LeftArrow);
    assert_eq!(rows(&r), start, "Left collapses it again");
    for _ in 0..16 {
        if h::focus_label(&r.ui).contains("primary-alias") {
            break;
        }
        h::key(&r.ui, Key::UpArrow);
    }
    assert!(
        h::focus_label(&r.ui).contains("primary-alias"),
        "{}",
        h::focus_label(&r.ui)
    );
    h::key(&r.ui, Key::Return);
    assert!(r.store().get_detail_shown());
    // every item shows its source path, scope, owner and adapter confidence
    let fields: Vec<String> = slint::Model::iter(&r.store().get_detail_fields())
        .map(|f| format!("{}={}", f.k, f.v))
        .collect();
    for want in [
        "Source path=",
        "Scope=user layer",
        "Owner=you",
        "Adapter confidence=verified",
    ] {
        assert!(
            fields.iter().any(|f| f.starts_with(want)),
            "{want} missing in {fields:?}"
        );
    }
}

#[test]
fn settings_controls_work_from_the_keyboard() {
    let r = rig();
    r.go(Route::Settings);
    assert!(h::tab_to(&r.ui, "Read-only", 6).is_some());
    h::key(&r.ui, Key::RightArrow);
    assert_eq!(r.store().get_mode_idx(), 1, "Standard is selectable");
    assert_eq!(
        r.svc.settings().map(|s| s.mode).ok(),
        Some(ams_view::Mode::Standard)
    );
    h::key(&r.ui, Key::LeftArrow);
    assert_eq!(r.store().get_mode_idx(), 0);
    assert!(r.nav().get_read_only());
    // theme
    assert!(
        h::tab_to(&r.ui, "Dark", 6).is_some(),
        "the current theme is the tab stop"
    );
    h::key(&r.ui, Key::LeftArrow);
    assert_eq!(r.ui.global::<Tokens>().get_scheme_override(), 1, "Light");
    h::key(&r.ui, Key::RightArrow);
    assert_eq!(r.ui.global::<Tokens>().get_scheme_override(), 2, "Dark");
    // reduce motion switch
    assert!(h::tab_to(&r.ui, "Reduce motion", 4).is_some());
    h::space(&r.ui);
    assert!(r.ui.global::<Tokens>().get_reduce_motion());
    assert_eq!(
        h::find(&r.ui, "Reduce motion").and_then(|e| e.accessible_checked()),
        Some(true)
    );
    h::key(&r.ui, Key::Return);
    assert!(!r.ui.global::<Tokens>().get_reduce_motion());
}

#[test]
fn raw_view_is_reachable_read_only_and_has_no_keyboard_trap() {
    let r = rig();
    r.go(Route::Inventory);
    assert!(h::tab_to(&r.ui, "Level 1, MCP servers", 12).is_some());
    h::key(&r.ui, Key::DownArrow);
    h::key(&r.ui, Key::Return);
    assert!(
        h::tab_to(&r.ui, "Raw view (redacted)", 8).is_some(),
        "{}",
        h::focus_str(&r.ui)
    );
    h::key(&r.ui, Key::Return);
    assert_eq!(r.nav().get_route(), Route::Raw);
    assert_eq!(h::focus_label(&r.ui), "Raw view: primary-alias, heading");
    assert!(r.store().get_raw_text().contains("Redacted value"));
    let edit = h::all(&r.ui).into_iter().find(|e| {
        e.accessible_label()
            .is_some_and(|l| l.starts_with("Redacted raw text"))
    });
    assert_eq!(
        edit.and_then(|e| e.accessible_read_only()),
        Some(true),
        "the raw text cannot be edited in this version"
    );
    // Tab leaves the viewer: the skip link comes round again within a few presses
    assert!(
        h::tab_to(&r.ui, "Skip to content", 16).is_some(),
        "Tab keeps moving: {}",
        h::focus_str(&r.ui)
    );
}

#[test]
fn about_sheet_traps_tab_and_returns_focus_to_each_invoker() {
    for (invoker, closer) in [
        ("About AgentMindStudio", "Escape"),
        ("About AgentMindStudio", "Close"),
        ("Check for updates", "Escape"),
        ("Check for updates", "Close"),
    ] {
        let r = rig();
        assert!(
            h::tab_to(&r.ui, invoker, 40).is_some(),
            "invoker {invoker} not reached"
        );
        h::key(&r.ui, Key::Return);
        assert_eq!(
            r.nav().get_sheet(),
            SheetKind::About,
            "{invoker}: sheet open"
        );
        assert_eq!(
            h::focus_label(&r.ui),
            "Close",
            "{invoker}: focus starts on Close"
        );
        // Tab cycles inside the sheet only
        let mut seen = std::collections::BTreeSet::new();
        for _ in 0..6 {
            h::tab(&r.ui);
            seen.insert(h::focus_label(&r.ui));
        }
        assert!(
            seen.iter().all(|l| l == "Close"
                || l == "Check for updates"
                || l == "Cancel check"
                || l == "Open release page"
                || l.starts_with("About details")),
            "{invoker}: focus left the sheet: {seen:?}"
        );
        h::shift_tab(&r.ui);
        let now = h::focus_label(&r.ui);
        assert!(
            ["Close", "Check for updates", "Cancel check"].contains(&now.as_str())
                || now.starts_with("About details"),
            "{now}"
        );
        if closer == "Escape" {
            h::key(&r.ui, Key::Escape);
        } else {
            assert!(h::tab_to(&r.ui, "Close", 4).is_some());
            h::key(&r.ui, Key::Return);
        }
        assert_eq!(
            r.nav().get_sheet(),
            SheetKind::None,
            "{invoker}/{closer}: sheet closed"
        );
        assert_eq!(
            h::focus_label(&r.ui),
            invoker,
            "{invoker}/{closer}: focus returns to the invoker"
        );
    }
}

#[test]
fn settings_buttons_open_about_and_get_focus_back() {
    for button in ["About AgentMindStudio", "Check for updates"] {
        let r = rig();
        r.go(Route::Settings);
        // the Settings button is the second match of the label (the first is in the navigation)
        let mut hits = 0;
        let mut found = false;
        for _ in 0..60 {
            h::tab(&r.ui);
            if h::focus_label(&r.ui) == button && r.nav().get_route() == Route::Settings {
                hits += 1;
                // the navigation copy is before the page in tab order and has the same label
                if hits == 2 {
                    found = true;
                    break;
                }
            }
        }
        assert!(found, "Settings button {button} not reached");
        h::key(&r.ui, Key::Return);
        assert_eq!(r.nav().get_sheet(), SheetKind::About);
        h::key(&r.ui, Key::Escape);
        assert_eq!(
            h::focus_label(&r.ui),
            button,
            "focus returns to the Settings button {button}"
        );
    }
}

#[test]
fn update_check_flow_with_the_release_confirmation() {
    let r = Rig::open(
        Behavior {
            update: Some(UpdateOutcome::Available),
            ..Default::default()
        },
        &Config::default(),
    );
    assert!(h::tab_to(&r.ui, "Check for updates", 40).is_some());
    h::key(&r.ui, Key::Return);
    // the nav button also starts the check (one request, user triggered)
    assert_eq!(r.store().get_update_state(), 3, "a newer version was found");
    assert_eq!(r.store().get_update_text(), "Version 0.2.0 is available.");
    assert_eq!(
        r.svc
            .calls
            .lock()
            .unwrap()
            .iter()
            .filter(|c| *c == "check_for_updates")
            .count(),
        1
    );
    assert!(
        h::tab_to(&r.ui, "Open release page", 6).is_some(),
        "{}",
        h::focus_str(&r.ui)
    );
    h::key(&r.ui, Key::Return);
    assert!(r.store().get_update_confirm());
    assert_eq!(h::focus_label(&r.ui), "Open in browser");
    let named = h::all_strings(&r.ui).iter().any(|s| s.contains("Open https://github.com/example-org/agentmindstudio/releases/tag/v0.2.0 in your browser?"));
    assert!(named, "the confirmation names the address");
    assert!(
        !r.svc
            .calls
            .lock()
            .unwrap()
            .iter()
            .any(|c| c == "open_release_page"),
        "nothing opens before the confirmation"
    );
    // Escape backs out of the confirmation without closing the sheet
    h::key(&r.ui, Key::Escape);
    assert!(!r.store().get_update_confirm());
    assert_eq!(r.nav().get_sheet(), SheetKind::About);
    h::tab_to(&r.ui, "Open release page", 6);
    h::key(&r.ui, Key::Return);
    h::key(&r.ui, Key::Return);
    assert!(
        r.svc
            .calls
            .lock()
            .unwrap()
            .iter()
            .any(|c| c == "open_release_page")
    );
}

#[test]
fn every_update_result_has_its_own_plain_sentence() {
    for (outcome, state, text) in [
        (
            UpdateOutcome::UpToDate,
            2,
            "AMS is up to date. Running version 0.1.0.",
        ),
        (
            UpdateOutcome::NewerBuild,
            4,
            "This build (0.3.0) is newer than the latest release (0.2.0).",
        ),
        (UpdateOutcome::NoRelease, 5, "No release found."),
    ] {
        let r = Rig::open(
            Behavior {
                update: Some(outcome),
                ..Default::default()
            },
            &Config::default(),
        );
        r.about();
        h::press_in_sheet(&r.ui, "Check for updates");
        assert_eq!(r.store().get_update_state(), state);
        assert_eq!(r.store().get_update_text(), text);
        assert!(
            h::find(&r.ui, "Open release page").and_then(|e| e.accessible_enabled()) != Some(true),
            "no release page is offered"
        );
    }
    // an error: four parts, a stable code, and the sentence that nothing was changed, announced assertively
    let r = Rig::open(
        Behavior {
            update: Some(UpdateOutcome::Error),
            ..Default::default()
        },
        &Config::default(),
    );
    r.about();
    h::press_in_sheet(&r.ui, "Check for updates");
    assert_eq!(r.store().get_update_state(), 6);
    let strings = h::all_strings(&r.ui);
    assert!(strings.iter().any(|s| s.starts_with("AMS could not reach the release server. Read-only mode. No client file was created or changed.")), "{strings:?}");
    assert!(strings.iter().any(|s| s.contains("AMS-NET-007")));
    let live = h::all(&r.ui)
        .into_iter()
        .find(|e| {
            e.accessible_label()
                .is_some_and(|l| l.starts_with("AMS could not reach"))
        })
        .and_then(|e| e.accessible_live_region());
    assert_eq!(
        live,
        Some(i_slint_backend_testing::AccessibleLiveness::Assertive)
    );
}

#[test]
fn a_running_check_can_be_cancelled_and_leaves_nothing_changed() {
    let d = std::sync::Arc::new(super::harness::ManualRunner::default());
    let r = Rig::open_with(Behavior::default(), &Config::default(), d.clone());
    d.run_all();
    r.about();
    h::press_in_sheet(&r.ui, "Check for updates");
    assert_eq!(r.store().get_update_state(), 1, "checking");
    assert!(h::find(&r.ui, "Cancel check").is_some());
    h::press_in_sheet(&r.ui, "Cancel check");
    assert_eq!(r.store().get_update_state(), 0);
    assert_eq!(
        r.store().get_update_text(),
        "Check cancelled. Nothing was changed."
    );
    d.run_all();
    h::settle();
    assert_eq!(
        r.store().get_update_state(),
        0,
        "the late reply of a cancelled check is ignored"
    );
}
