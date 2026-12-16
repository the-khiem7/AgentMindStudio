//! Accessibility structure: landmarks, the page behind a sheet (AMS-D55), breadcrumb on every route
//! (DR-4), live regions, non-colour state cues (A11Y-3) and the redacted binding labels (A11Y-4).

use super::fake::Behavior;
use super::harness::{self as h, Config, Rig};
use crate::generated::{CellState, Route, StateWords};
use i_slint_backend_testing::{AccessibleLiveness, AccessibleRole};
use slint::ComponentHandle;
use std::collections::BTreeSet;

#[test]
fn the_shell_names_its_regions() {
    let r = Rig::open(Behavior::default(), &Config::default());
    let roles: BTreeSet<String> = h::all(&r.ui)
        .iter()
        .filter(|e| e.accessible_label().is_some())
        .map(h::role_of)
        .collect();
    for want in ["Banner", "Navigation", "Main"] {
        assert!(roles.contains(want), "landmark {want} missing: {roles:?}");
    }
    r.about();
    let sheet = h::find(&r.ui, "About AgentMindStudio").is_some_and(|_| {
        h::all(&r.ui)
            .iter()
            .any(|e| e.accessible_role() == Some(AccessibleRole::Region))
    });
    assert!(sheet, "the sheet is a named region");
    // the scan health chip is a polite live region, a running scan too (A11Y-2)
    let chip = h::find_prefix(&r.ui, "2 ready, 2 warning, 1 not detected")
        .and_then(|e| e.accessible_live_region());
    assert_eq!(chip, Some(AccessibleLiveness::Polite));
}

#[test]
fn while_a_sheet_is_open_only_the_sheet_is_enabled() {
    let r = Rig::open(Behavior::default(), &Config::default());
    let enabled_before = h::all(&r.ui)
        .iter()
        .filter(|e| e.accessible_enabled() == Some(true))
        .count();
    r.about();
    let w = 1280.0;
    let sheet_left = w - 560.0 - 1.0;
    let mut outside = vec![];
    let mut inside = 0;
    let mut disabled = 0;
    for e in h::all(&r.ui) {
        match e.accessible_enabled() {
            Some(true) => {
                if e.absolute_position().x >= sheet_left {
                    inside += 1;
                } else {
                    outside.push(format!("{} | {:?}", h::role_of(&e), e.accessible_label()));
                }
            }
            Some(false) => disabled += 1,
            None => {}
        }
    }
    assert!(
        outside.is_empty(),
        "enabled controls behind the sheet: {outside:?}"
    );
    assert!(inside >= 2, "the sheet has its own controls ({inside})");
    assert!(
        disabled >= 8,
        "the page controls stay in the tree as disabled ({disabled}, {enabled_before} were enabled before)"
    );
}

#[test]
fn the_breadcrumb_names_every_route_and_its_first_crumb_leads_there() {
    let r = Rig::open(Behavior::default(), &Config::default());
    let cases: [(&str, Route, Vec<&str>, Route); 6] = [
        (
            "overview",
            Route::Overview,
            vec!["Overview"],
            Route::Overview,
        ),
        (
            "clients",
            Route::Clients,
            vec!["Clients", "Copilot CLI", "User layer"],
            Route::Clients,
        ),
        (
            "inventory",
            Route::Inventory,
            vec!["Inventory", "MCP servers"],
            Route::Inventory,
        ),
        (
            "coverage",
            Route::Coverage,
            vec!["Coverage", "MCP servers"],
            Route::Coverage,
        ),
        (
            "settings",
            Route::Settings,
            vec!["Settings"],
            Route::Settings,
        ),
        (
            "raw",
            Route::Raw,
            vec!["Inventory", "primary-alias", "Raw view"],
            Route::Inventory,
        ),
    ];
    for (name, route, crumbs, first_leads_to) in cases {
        if route == Route::Raw {
            r.open_raw();
        } else {
            r.go(route);
        }
        let crumb_nav = h::find(&r.ui, "Breadcrumb").expect("breadcrumb");
        let (cp, cs) = (crumb_nav.absolute_position(), crumb_nav.size());
        let found: Vec<String> = h::all(&r.ui)
            .iter()
            .filter(|e| e.accessible_role() == Some(AccessibleRole::Button))
            .filter(|e| {
                let p = e.absolute_position();
                p.y >= cp.y - 1.0
                    && p.y <= cp.y + cs.height + 1.0
                    && p.x >= cp.x - 1.0
                    && p.x <= cp.x + cs.width + 1.0
            })
            .filter_map(|e| e.accessible_label().map(|l| l.to_string()))
            .collect();
        assert_eq!(found, crumbs, "{name}: crumbs");
        // activating the first crumb goes to its route
        h::press(&r.ui, crumbs[0]);
        assert_eq!(r.nav().get_route(), first_leads_to, "{name}: first crumb");
    }
}

#[test]
fn coverage_states_have_glyph_word_and_accessible_name() {
    // TST-55: all six states are distinct in word and in drawn shape, and the legend names each one
    let r = Rig::open(Behavior::default(), &Config::default());
    let sw = r.ui.global::<StateWords>();
    let states = [
        CellState::Present,
        CellState::Missing,
        CellState::Linked,
        CellState::Conflict,
        CellState::Incompatible,
        CellState::Intentional,
    ];
    let words: BTreeSet<String> = states
        .iter()
        .map(|s| sw.invoke_cell_word(*s).to_string())
        .collect();
    let shapes: BTreeSet<String> = states
        .iter()
        .map(|s| sw.invoke_glyph(*s).to_string())
        .collect();
    assert_eq!(words.len(), 6, "{words:?}");
    assert_eq!(shapes.len(), 6, "six distinct shapes");
    assert_eq!(
        words,
        [
            "Present",
            "Missing",
            "Linked aliases",
            "Name collision",
            "Incompatible",
            "Intentional override"
        ]
        .iter()
        .map(|s| s.to_string())
        .collect()
    );
    r.go(Route::Coverage);
    for w in &words {
        assert!(
            h::find(&r.ui, w).is_some_and(|e| h::role_of(&e) == "Text"),
            "legend entry {w} has an accessible name"
        );
    }
    // every state also appears in the matrix with its word inside the cell's accessible name
    let labels: Vec<String> = h::all(&r.ui)
        .iter()
        .filter(|e| e.accessible_role() == Some(AccessibleRole::ListItem))
        .filter_map(|e| e.accessible_label())
        .map(|l| l.to_string())
        .collect();
    for w in &words {
        assert!(
            labels.iter().any(|l| l.contains(&format!(", {w}"))),
            "no matrix cell is named {w}"
        );
    }
}

#[test]
fn redacted_bindings_say_so_in_every_name() {
    // A11Y-4: the name stays, the value is "Redacted value", and a differing binding says "binding differs"
    let r = Rig::open(Behavior::default(), &Config::default());
    r.go(Route::Coverage);
    let cell = h::find_prefix(&r.ui, "primary-alias, Copilot CLI, Present")
        .and_then(|e| e.accessible_label())
        .expect("cell");
    assert!(
        cell.contains("credential binding differs, values redacted"),
        "{cell}"
    );
    r.go(Route::Inventory);
    r.ui.global::<crate::generated::Actions>()
        .invoke_open_node(1);
    h::settle();
    let creds: Vec<(String, String)> = slint::Model::iter(&r.store().get_detail_creds())
        .map(|c| (c.name.to_string(), c.note.to_string()))
        .collect();
    assert_eq!(creds.len(), 2);
    for (name, note) in creds {
        assert!(!name.is_empty());
        assert!(note.starts_with("Redacted value"), "{note}");
        assert!(note.contains("binding differs"), "{note}");
    }
}
