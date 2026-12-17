//! The Clients, Inventory and Coverage screens with Claude Code, Cursor and Cline (AMS-D129), headless
//! on the Slint testing backend: the view models reach the screens, every new control has an
//! accessible name, the tab strip wraps at large text, the matrix scrolls sideways when its eight
//! columns do not fit, and the screens render in the light and the dark set.

use super::fake::Behavior;
use super::harness::{self as h, ColorSet, Config, Rig};
use crate::generated::{Route, Tokens};
use i_slint_backend_testing::AccessibleRole;
use slint::{ComponentHandle, Model};

const CLAUDE: i32 = 5;
const CURSOR: i32 = 6;
const CLINE: i32 = 7;

fn open(route: Route, set: ColorSet, size: (f32, f32)) -> Rig {
    let r = Rig::open(
        Behavior::default(),
        &Config {
            set,
            size,
            ..Config::default()
        },
    );
    r.go(route);
    r
}

fn pick(r: &Rig, client: i32, layer: &str) {
    let s = r.store();
    s.set_client_idx(client);
    let c = s
        .get_clients()
        .row_data(client as usize)
        .expect("client row");
    let i = c.layers.iter().position(|l| l.name == layer).unwrap_or(0);
    s.set_layer_idx(i as i32);
    h::settle();
}

/// The tab of the client strip with this name (other elements, such as a filter choice, can share it).
fn tab(r: &Rig, name: &str) -> i_slint_backend_testing::ElementHandle {
    h::all(&r.ui)
        .into_iter()
        .find(|e| {
            e.accessible_role() == Some(AccessibleRole::RadioButton)
                && e.accessible_label().is_some_and(|l| l == name)
        })
        .unwrap_or_else(|| panic!("tab {name}"))
}

fn has(r: &Rig, needle: &str) -> bool {
    h::all_strings(&r.ui).iter().any(|s| s.contains(needle))
}

#[test]
fn the_tab_strip_names_eight_clients_as_radio_buttons() {
    let r = open(Route::Clients, ColorSet::Dark, (1280.0, 880.0));
    let group = h::find(&r.ui, "Client").expect("the client tab strip");
    assert_eq!(group.accessible_role(), Some(AccessibleRole::RadioGroup));
    for name in [
        "Copilot CLI",
        "Copilot VS Code",
        "Codex",
        "Kiro",
        "Kilo",
        "Claude Code",
        "Cursor",
        "Cline",
    ] {
        let t = tab(&r, name);
        assert_eq!(t.accessible_checkable(), Some(true), "{name}");
    }
    // a tab picks its client through its default action, as a click or Space does
    tab(&r, "Cline").invoke_accessible_default_action();
    h::settle();
    assert_eq!(r.store().get_client_idx(), CLINE);
}

#[test]
fn claude_code_layers_carry_their_chips_notes_and_the_plan_warning() {
    let r = open(Route::Clients, ColorSet::Dark, (1280.0, 1000.0));
    pick(&r, CLAUDE, "User layer");
    for s in [
        "Verified 2.1.341",
        "Local layer",
        "Project layer",
        "Managed policy",
        "Read only. Written by the client.",
        "Only this text is edited.",
        "Claude Code, VS Code extension 2.1.341",
        "Verified for 2.1.341",
        "Yes, through plan review (file hash checked)",
        "Plan warning",
        "Not readable (kept by the client outside files)",
    ] {
        assert!(has(&r, s), "missing {s}");
    }
    // the layer card says what its chips say, so a screen reader hears the version and the note
    let card = h::find_prefix(&r.ui, "Layer 4 of 4, User layer").expect("the user layer card");
    let label = card.accessible_label().unwrap_or_default().to_string();
    assert!(label.contains("Verified 2.1.341"), "{label}");
    assert!(label.contains("writable"), "{label}");
    let local = h::find_prefix(&r.ui, "Layer 2 of 4, Local layer").expect("the local layer card");
    let label = local.accessible_label().unwrap_or_default().to_string();
    assert!(
        label.contains("read-only") && label.contains("Written by the client"),
        "{label}"
    );
    // the chips are named text elements
    let chip = h::find(&r.ui, "Verified 2.1.341").expect("the version chip");
    assert_eq!(chip.accessible_role(), Some(AccessibleRole::Text));
}

#[test]
fn cline_shows_deprecated_chips_and_the_deprecated_block() {
    let r = open(Route::Clients, ColorSet::Light, (1280.0, 1000.0));
    pick(&r, CLINE, "User layer");
    for s in [
        "Older location: Documents",
        "Older location: VS Code storage",
        "Read only. Never written, never moved.",
        "Deprecated location in use",
        "Verified 4.1.30",
    ] {
        assert!(has(&r, s), "missing {s}");
    }
    let chip = h::find(&r.ui, "Deprecated").expect("the Deprecated chip");
    assert_eq!(chip.accessible_role(), Some(AccessibleRole::Text));
    let card = h::find_prefix(&r.ui, "Layer 1 of 3, Older location: Documents").expect("card");
    assert!(
        card.accessible_label()
            .unwrap_or_default()
            .contains("deprecated location")
    );
    // the deprecated block is a polite callout
    let block = h::find_prefix(&r.ui, "Deprecated location in use. ").expect("the block");
    assert_eq!(block.accessible_role(), Some(AccessibleRole::Text));
}

#[test]
fn cursor_has_one_layer_and_no_plan_warning() {
    let r = open(Route::Clients, ColorSet::Dark, (1280.0, 880.0));
    pick(&r, CURSOR, "User layer");
    assert!(has(&r, "Verified 3.34.23"));
    assert!(!has(&r, "Plan warning"));
    assert!(!has(&r, "Deprecated location in use"));
}

#[test]
fn the_tab_strip_wraps_to_a_second_row_at_large_text() {
    let r = open(Route::Clients, ColorSet::Dark, (1280.0, 900.0));
    let row_of = |r: &Rig, n: &str| tab(r, n).absolute_position().y;
    assert_eq!(
        row_of(&r, "Copilot CLI"),
        row_of(&r, "Cline"),
        "one row at 100 percent text"
    );
    r.ui.global::<Tokens>().set_text_scale(2.25);
    h::settle();
    assert!(
        row_of(&r, "Cline") > row_of(&r, "Copilot CLI"),
        "the strip wraps at 225 percent text"
    );
    // every tab stays inside the window
    for n in ["Copilot CLI", "Kilo", "Claude Code", "Cline"] {
        let e = tab(&r, n);
        assert!(e.absolute_position().x + e.size().width <= 1280.0, "{n}");
    }
}

#[test]
fn the_matrix_has_eight_columns_with_version_lines_and_scrolls_when_they_do_not_fit() {
    let r = open(Route::Coverage, ColorSet::Dark, (1280.0, 900.0));
    for (i, s) in [
        (1, "Copilot CLI, unverified"),
        (6, "Claude Code, verified 2.1.341"),
        (7, "Cursor, verified 3.34.23"),
        (8, "Cline, verified 4.1.30"),
    ] {
        assert!(
            h::find(&r.ui, &format!("Column {i}, {s}")).is_some(),
            "column {i}"
        );
    }
    assert!(has(&r, "Read-only and not readable."));
    assert!(has(&r, "Name collision, deprecated location"));
    // the cell of a binding in an older location keeps its state and names the place
    let cell = h::find_prefix(&r.ui, "primary-alias, Cline, Present").expect("the Cline cell");
    assert!(
        cell.accessible_label()
            .unwrap_or_default()
            .contains("older location")
    );
    // wide window: all eight columns are inside the window
    let last = h::find_prefix(&r.ui, "Column 8, Cline").unwrap();
    assert!(last.absolute_position().x + last.size().width <= 1280.0 + 0.5);
    // narrow window at 100 percent text: the columns keep their width and the matrix scrolls
    r.ui.window()
        .set_size(slint::LogicalSize::new(980.0, 900.0));
    h::settle();
    let first = h::find_prefix(&r.ui, "Column 1, Copilot CLI").unwrap();
    assert!(first.size().width >= 100.0, "a column is never squeezed");
    // moving to the last column scrolls it into view
    assert!(h::tab_to(&r.ui, "collision, Copilot CLI, Present", 16).is_some());
    h::key(&r.ui, slint::platform::Key::End);
    let last = h::find_prefix(&r.ui, "collision, Cline").unwrap();
    assert!(
        last.absolute_position().x + last.size().width <= 980.0 + 0.5,
        "End brings the last column into the window: {}",
        last.absolute_position().x
    );
}

#[test]
fn the_list_alternative_names_every_client_in_one_sentence() {
    let r = open(Route::Coverage, ColorSet::Dark, (1280.0, 900.0));
    r.store().set_coverage_view(1);
    h::settle();
    let item = h::find_prefix(&r.ui, "primary-alias. ").expect("the list item");
    let label = item.accessible_label().unwrap_or_default().to_string();
    for c in ["Claude Code", "Cursor", "Cline", "Kilo"] {
        assert!(label.contains(&format!("in {c}")), "{label}");
    }
}

#[test]
fn inventory_lists_the_new_bindings_and_the_client_filter_names_them() {
    let r = open(Route::Inventory, ColorSet::Light, (1280.0, 1100.0));
    for s in [
        "Claude Code, user layer",
        "Claude Code, local layer",
        "Cursor, user layer",
        "Cline, older location",
        "Deprecated, read-only",
    ] {
        assert!(has(&r, s), "missing {s}");
    }
    let filter = r.store().get_client_filter();
    let names: Vec<String> = filter.iter().map(|s| s.to_string()).collect();
    assert_eq!(names.len(), 9);
    assert_eq!(&names[6..], ["Claude Code", "Cursor", "Cline"]);
}

#[test]
fn the_screens_render_in_light_and_dark_and_at_large_text() {
    for set in [ColorSet::Light, ColorSet::Dark] {
        for (route, client) in [
            (Route::Clients, CLAUDE),
            (Route::Clients, CLINE),
            (Route::Inventory, 0),
            (Route::Coverage, 0),
        ] {
            let r = open(route, set, (1280.0, 880.0));
            if route == Route::Clients {
                pick(&r, client, "User layer");
            }
            let buf = h::snapshot(&r.ui);
            assert_eq!((buf.width(), buf.height()), (1280, 880));
            // the page is drawn: more than a handful of colours on it
            let mut seen = std::collections::BTreeSet::new();
            for p in buf.as_slice().iter().step_by(97) {
                seen.insert((p.r, p.g, p.b));
            }
            assert!(seen.len() > 8, "{route:?} {set:?}");
        }
    }
    let r = open(Route::Clients, ColorSet::Dark, (1280.0, 880.0));
    r.ui.global::<Tokens>().set_text_scale(2.25);
    pick(&r, CLAUDE, "User layer");
    let buf = h::snapshot(&r.ui);
    assert_eq!((buf.width(), buf.height()), (1280, 880));
}

#[test]
fn the_five_earlier_clients_show_no_new_chip_or_block() {
    let r = open(Route::Clients, ColorSet::Dark, (1280.0, 1000.0));
    for i in 0..5 {
        r.store().set_client_idx(i);
        r.store().set_layer_idx(0);
        h::settle();
        for s in [
            "Verified ",
            "Deprecated",
            "Plan warning",
            "Not readable (kept",
            "Version state",
        ] {
            assert!(!has(&r, s), "client {i} shows {s}");
        }
    }
}
