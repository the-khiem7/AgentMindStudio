// Proof 2 layout defects, measured on the headless backend (software renderer, system fonts, scale 1.0,
// 1280 x 800 logical): page scroll, diff rows, error-panel buttons, and the size tokens at 225 percent text.
mod common;
use ams_design_studio::gallery::Config;
use ams_design_studio::headless as h;
use ams_design_studio::{PageState, Route, Tokens};
use common::*;
use slint::ComponentHandle;

fn bottom(e: &i_slint_backend_testing::ElementHandle) -> f32 {
    e.absolute_position().y + e.size().height
}

#[test]
fn page_scrolls_when_taller_than_the_window() {
    let mut r = Rec::new("layout-page-scroll");
    for (route, std, last_label, heading) in [
        (Route::Overview, false, "Restore sheet", "Overview, heading"),
        (Route::Compare, false, "Restore sheet", "collision: Kiro and Copilot CLI, heading"),
        (Route::Plan, true, "Restore sheet", "Plan: add local-tool, heading"),
    ] {
        let ui = h::open(&Config { route, standard_mode: std, ..Config::default() });
        // elements clipped outside the viewport are not enumerated by the testing backend, so "not found" also means below the fold
        let b0 = h::find(&ui, last_label).map(|e| bottom(&e)).unwrap_or(f32::INFINITY);
        let main = h::find(&ui, "Page content").unwrap();
        let hd = h::find(&ui, heading).unwrap();
        let y0 = hd.absolute_position().y;
        r.note(format!("{route:?}: before scroll the last element (gallery bar) is below the window (800 px): {}; heading at y = {y0:.0}", if b0.is_finite() { format!("ends at y = {b0:.0}") } else { "not in the visible tree".into() }));
        r.check("L1", b0 > 800.0, &format!("{route:?}: page content is taller than the window"));
        for _ in 0..40 {
            main.scroll(0.0, -120.0);
            h::settle();
        }
        let b1 = h::find(&ui, last_label).map(|e| bottom(&e)).unwrap_or(f32::INFINITY);
        let y1 = hd.absolute_position().y;
        r.check("L1", y1 < y0, &format!("{route:?}: scrolling moves the page (heading y {y0:.0} -> {y1:.0})"));
        r.check("L1", b1 <= 800.0, &format!("{route:?}: after scrolling to the end the last element is inside the window (bottom {b1:.0})"));
    }
    r.finish();
}

#[test]
fn diff_is_not_squeezed() {
    let mut r = Rec::new("layout-diff-rows");
    // Compare, semantic list: at least five rows of room, and the rows are instantiated.
    let ui = h::open(&Config { route: Route::Compare, size: (1280.0, 1500.0), ..Config::default() });
    let table = h::find_prefix(&ui, "Semantic changes.").unwrap();
    let rows = h::descendants(&table).into_iter().filter(|e| h::role_of(e) == "ListItem").count();
    r.check("L2", table.size().height >= 5.0 * 64.0, &format!("Compare semantic list is {:.0} px high (>= 320)", table.size().height));
    r.check("L2", rows >= 5, &format!("{rows} semantic rows are laid out"));
    // Compare at the default window: the diff keeps its minimum height, the page scrolls instead.
    let ui2 = h::open(&Config { route: Route::Compare, ..Config::default() });
    let t2 = h::find_prefix(&ui2, "Semantic changes.").unwrap();
    r.check("L2", t2.size().height >= 5.0 * 64.0, &format!("at 1280 x 800 the semantic list is still {:.0} px high (>= 320), not one row", t2.size().height));
    // Plan, same.
    let ui3 = h::open(&Config { route: Route::Plan, standard_mode: true, ..Config::default() });
    let t3 = h::find_prefix(&ui3, "Semantic changes.").unwrap();
    r.check("L2", t3.size().height >= 5.0 * 64.0, &format!("Plan semantic list is {:.0} px high (>= 320)", t3.size().height));
    r.finish();
}

#[test]
fn error_panel_buttons_keep_their_height() {
    let mut r = Rec::new("layout-error-panel");
    for route in [Route::Coverage, Route::Skills, Route::Overview] {
        let ui = h::open(&Config { route, state: PageState::Error, ..Config::default() });
        let panel = h::find_prefix(&ui, "Skills runner incompatible.").unwrap();
        for name in ["Retry check", "Open diagnostics", "Copy issue report", "Cancel"] {
            let b = h::descendants(&panel).into_iter().find(|e| e.accessible_label().is_some_and(|l| l == name)).unwrap();
            r.eq("L3", b.size().height, 44.0, &format!("{route:?}: {name} height"));
        }
        let ph = panel.size().height;
        r.check("L3", ph < 320.0, &format!("{route:?}: the panel is content-sized ({ph:.0} px high, was stretched to the page)"));
    }
    r.finish();
}

#[test]
fn size_tokens_scale_with_text_size() {
    let mut r = Rec::new("layout-text-size-tokens");
    for (scale, want_row, want_cell, want_button) in [(1.0f32, 40.0f32, 48.0f32, 44.0f32), (1.5, 60.0, 72.0, 66.0), (2.25, 90.0, 108.0, 99.0)] {
        let ui = h::open(&Config { text_scale: scale, ..Config::default() });
        let t = ui.global::<Tokens>();
        r.eq("L4", t.get_row_h(), want_row, &format!("text size {scale}: row-h"));
        r.eq("L4", t.get_cell_h(), want_cell, &format!("text size {scale}: cell-h"));
        r.eq("L4", t.get_button_h(), want_button, &format!("text size {scale}: button-h"));
    }
    // measured: a grid cell at 120 percent (the matrix reflows into the list from 125 percent, see text_spacing.rs) and a button at 225 percent
    let ui = h::open(&Config { route: Route::Coverage, text_scale: 1.2, size: (1800.0, 1600.0), ..Config::default() });
    let cell = h::find_prefix(&ui, "collision, Copilot CLI, Present").unwrap();
    r.check("L4", (cell.size().height - 57.6).abs() < 0.01, &format!("grid cell height at 120 percent is {} (48 x 1.2)", cell.size().height));
    let ui = h::open(&Config { route: Route::Coverage, text_scale: 2.25, size: (1800.0, 1600.0), ..Config::default() });
    r.check("L4", h::find_prefix(&ui, "collision, Copilot CLI, Present").is_none(), "at 225 percent the matrix has reflowed into the list");
    let b = h::find(&ui, "Skip to content").unwrap();
    r.eq("L4", b.size().height, 99.0, "button height at 225 percent");
    r.finish();
}

#[test]
fn keyboard_focus_scrolls_the_page_into_view() {
    let mut r = Rec::new("layout-focus-into-view");
    let ui = h::open(&Config { route: Route::Overview, ..Config::default() });
    for label in ["Button | Restore sheet", "ListItem | Kilo Code, Not detected"] {
        r.check("L5", tab_to(&ui, label, 40), &format!("Tab reaches {label}"));
        let name = h::focused(&ui).unwrap().label;
        let e = h::find(&ui, &name);
        let (top, bot) = e.as_ref().map(|e| (e.absolute_position().y, bottom(e))).unwrap_or((f32::NAN, f32::NAN));
        r.check("L5", e.is_some() && top >= 0.0 && bot <= 800.0, &format!("the focused element is inside the window (y {top:.0} to {bot:.0} of 800)"));
    }
    r.finish();
}