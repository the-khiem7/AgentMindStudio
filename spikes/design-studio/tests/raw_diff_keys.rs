// AMS-Q67: the raw diff pane on Compare is a tab stop and scrolls by keyboard. Headless proofs on the Slint testing
// backend (software renderer, mock time): keys go through the window event entry point, focus is read from the window's
// focus item, the focus ring is read from a snapshot buffer. No window is shown and no operating-system input is used.
mod common;
use ams_design_studio::gallery::{ColorSet, Config};
use ams_design_studio::headless as h;
use ams_design_studio::{AppWindow, Probe, Route, Sample, Tokens};
use common::*;
use i_slint_backend_testing::ElementHandle;
use slint::platform::Key;
use slint::{ComponentHandle, Model};
use std::time::Instant;

const FOCUS: &str = "raw diff, ";

fn row_h(ui: &AppWindow) -> f32 {
    ui.global::<Tokens>().get_diff_row_h()
}

/// Opens Compare in the given colour set with `lines` synthetic lines (None keeps the 14-line sample) and walks to the
/// raw diff the way a keyboard user does: Semantic radio, Right to choose Raw, Tab to the layout radio, Tab to the pane.
fn open_raw(set: ColorSet, lines: Option<usize>, unified: bool, size: (f32, f32)) -> AppWindow {
    let ui = h::open(&Config { route: Route::Compare, set, size, diff_lines: lines, ..Config::default() });
    assert!(tab_to_exact(&ui, "RadioButton | Semantic", 10), "Semantic radio reachable");
    h::key(&ui, Key::RightArrow);
    assert_eq!(focus_str(&ui), "RadioButton | Raw");
    if unified {
        assert!(tab_to_exact(&ui, "RadioButton | Side by side", 4), "layout radio reachable");
        h::key(&ui, Key::RightArrow);
        assert_eq!(focus_str(&ui), "RadioButton | Unified");
    }
    assert!(tab_to_lower(&ui, 6), "raw diff reachable by Tab");
    ui
}

fn tab_to_lower(ui: &AppWindow, max: usize) -> bool {
    for _ in 0..=max {
        if focus_str(ui).to_lowercase().contains(FOCUS) {
            return true;
        }
        h::tab(ui);
    }
    false
}

fn ys(ui: &AppWindow, unified: bool) -> (f32, f32) {
    let p = ui.global::<Probe>();
    if unified { (p.get_unified_y(), p.get_unified_y()) } else { (p.get_left_y(), p.get_right_y()) }
}

fn quantile(v: &mut [f64], f: f64) -> f64 {
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    v[((v.len() - 1) as f64 * f).round() as usize]
}

/// Pane viewport height as the list reports it: the pane minus its 28 px title strip.
fn viewport(ui: &AppWindow, title: &str) -> f32 {
    let pane = h::find(ui, title).expect("pane");
    pane.size().height - 28.0 * ui.global::<Tokens>().get_k()
}

fn keys_walk(unified: bool, name: &'static str) {
    let mut r = Rec::new(name);
    let ui = open_raw(ColorSet::Dark, Some(400), unified, (1280.0, 1000.0));
    let rh = row_h(&ui);
    let (title, other) = if unified { ("Unified: current file to after write", "") } else { ("Current file", "After write") };
    let vp = viewport(&ui, title);
    let total = 400.0 * rh;
    let end = -(total - vp);
    r.at("K0", "Tab to the raw diff", &ui);
    r.note(format!("row height {rh} px, viewport {vp:.0} px, 400 lines = {total:.0} px, end offset {end:.0}"));
    r.check("K0", focus_str(&ui).starts_with("Groupbox | Raw diff, 400 lines"), "focus is on the pane: role group, label 'Raw diff, 400 lines'");
    let near = |a: f32, b: f32| (a - b).abs() < 1.5;
    let both = |ui: &AppWindow| { let (l, rr) = ys(ui, unified); (l, rr) };
    let sync = |ui: &AppWindow| { let (l, rr) = both(ui); near(l, rr) };
    r.check("K1", both(&ui) == (0.0, 0.0), "start at the top");
    h::key(&ui, Key::DownArrow);
    r.check("K1", near(both(&ui).0, -rh) && sync(&ui), &format!("Down moves one line: {:?}", both(&ui)));
    h::key(&ui, Key::DownArrow);
    r.check("K1", near(both(&ui).0, -2.0 * rh) && sync(&ui), &format!("Down again: {:?}", both(&ui)));
    h::key(&ui, Key::UpArrow);
    r.check("K2", near(both(&ui).0, -rh) && sync(&ui), &format!("Up moves one line back: {:?}", both(&ui)));
    h::key(&ui, Key::UpArrow);
    h::key(&ui, Key::UpArrow);
    r.check("K2", near(both(&ui).0, 0.0) && sync(&ui), "Up at the top stays at the top");
    h::key(&ui, Key::PageDown);
    r.check("K3", near(both(&ui).0, -vp) && sync(&ui), &format!("Page Down moves one viewport ({vp:.0} px): {:?}", both(&ui)));
    h::key(&ui, Key::PageDown);
    r.check("K3", near(both(&ui).0, -2.0 * vp) && sync(&ui), &format!("Page Down again: {:?}", both(&ui)));
    h::key(&ui, Key::PageUp);
    r.check("K4", near(both(&ui).0, -vp) && sync(&ui), &format!("Page Up moves one viewport back: {:?}", both(&ui)));
    h::key(&ui, Key::End);
    r.check("K5", near(both(&ui).0, end) && sync(&ui), &format!("End shows the last line: {:?} (want {end:.0})", both(&ui)));
    h::key(&ui, Key::DownArrow);
    h::key(&ui, Key::PageDown);
    r.check("K5", near(both(&ui).0, end), "Down and Page Down at the end stay at the end");
    let shown = h::find(&ui, title).map(|p| h::descendants(&p).iter().filter_map(|e| e.accessible_label()).any(|l| l.contains("new line 400"))).unwrap_or(false);
    r.check("K5", shown, "the last line (400) is among the rows laid out");
    h::key(&ui, Key::PageUp);
    r.check("K4", near(both(&ui).0, end + vp) && sync(&ui), &format!("Page Up from the end: {:?}", both(&ui)));
    h::key(&ui, Key::Home);
    r.check("K6", both(&ui) == (0.0, 0.0), "Home shows the first line");
    h::key(&ui, Key::PageUp);
    r.check("K6", both(&ui) == (0.0, 0.0), "Page Up at the top stays");
    if !unified {
        // the right pane is a real pane with its own element and follows the left one
        let right = h::find(&ui, other).expect("right pane");
        h::key(&ui, Key::End);
        r.check("K7", near(ui.global::<Probe>().get_right_y(), end), &format!("side by side: right pane at the end too ({:.0})", ui.global::<Probe>().get_right_y()));
        r.note(format!("right pane {:.0} x {:.0}", right.size().width, right.size().height));
    }
    r.finish();
}

#[test]
fn keys_scroll_side_by_side_panes_in_sync() {
    keys_walk(false, "rawkeys-side-by-side");
}

#[test]
fn keys_scroll_unified_pane() {
    keys_walk(true, "rawkeys-unified");
}

#[test]
fn role_label_and_description() {
    let mut r = Rec::new("rawkeys-accessible");
    let ui = open_raw(ColorSet::Dark, None, false, (1280.0, 1000.0));
    let n = ui.global::<Sample>().get_raw_lines().row_count();
    let label = format!("Raw diff, {n} lines");
    let e = h::find(&ui, &label).expect("pane element by its label");
    r.eq("A1", h::role_of(&e), "Groupbox".to_string(), "role");
    r.eq("A1", e.accessible_label().map(|s| s.to_string()), Some(label.clone()), "label reads 'Raw diff, N lines' with N from the model");
    r.note(format!("N = {n} (the sample); description: {:?}", e.accessible_description()));
    r.check("A1", e.accessible_description().is_some_and(|d| d.contains("Page Up") && d.contains("Home")), "the description names the keys");
    r.eq("A1", focus_str(&ui), format!("Groupbox | {label}"), "the focused element is that one");
    let ui = open_raw(ColorSet::Dark, Some(5000), false, (1280.0, 1000.0));
    r.check("A1", h::find(&ui, "Raw diff, 5000 lines").is_some(), "label follows the model: 5000 lines");
    r.finish();
}

#[test]
fn focus_enters_and_leaves_without_a_trap() {
    let mut r = Rec::new("rawkeys-focus-in-out");
    // in Semantic view there is no raw pane and no stop for it
    let ui = h::open(&Config { route: Route::Compare, ..Config::default() });
    let stops = cycle(&ui, 40, false);
    r.check("F0", !stops.iter().any(|s| s.to_lowercase().contains(FOCUS)), "Semantic view: no raw diff stop");
    drop(ui);

    let ui = open_raw(ColorSet::Dark, Some(400), false, (1280.0, 1000.0));
    r.at("F1", "Tab enters", &ui);
    let on = focus_str(&ui);
    r.check("F1", on.contains("Raw diff, 400 lines"), "focus entered the pane with Tab");
    let before = ys(&ui, false).0;
    h::key(&ui, Key::PageDown);
    let moved = ys(&ui, false).0;
    r.check("F1", moved < before, "keys act while focused");
    h::tab(&ui);
    let after = focus_str(&ui);
    r.at("F2", "Tab leaves", &ui);
    r.check("F2", after != on && !after.to_lowercase().contains(FOCUS), "Tab moved focus to another element");
    r.check("F2", ys(&ui, false).0 == moved, "leaving does not scroll");
    h::key(&ui, Key::PageDown);
    r.check("F2", ys(&ui, false).0 == moved, "keys no longer scroll the pane once focus is elsewhere");
    h::shift_tab(&ui);
    r.eq("F3", focus_str(&ui), on.clone(), "Shift+Tab returns to the pane");
    h::shift_tab(&ui);
    let back = focus_str(&ui);
    r.at("F3", "Shift+Tab leaves backwards", &ui);
    r.check("F3", back != on && back.contains("Raw layout") || back.contains("Side by side"), "Shift+Tab moves to the layout radio before it");
    // a long cycle visits the pane once and always moves on
    let stops = cycle(&ui, 60, false);
    let n = stops.iter().filter(|s| s.to_lowercase().contains(FOCUS)).count();
    r.note(format!("60 Tab presses: the pane appears {n} times"));
    r.check("F4", n >= 2 && stops.windows(2).all(|w| !(w[0].to_lowercase().contains(FOCUS) && w[1].to_lowercase().contains(FOCUS))), "the pane is one stop per cycle and no two Tab presses in a row stay on it");
    let back_stops = cycle(&ui, 60, true);
    r.check("F4", back_stops.windows(2).all(|w| !(w[0].to_lowercase().contains(FOCUS) && w[1].to_lowercase().contains(FOCUS))), "same with Shift+Tab");
    // Escape and letters are not swallowed
    r.check("F5", tab_to_lower(&ui, 70), "back on the pane");
    let y0 = ys(&ui, false).0;
    h::key(&ui, Key::Escape);
    h::space(&ui);
    r.check("F5", ys(&ui, false).0 == y0 && focus_str(&ui).to_lowercase().contains(FOCUS), "Escape and Space are ignored by the pane and do not move focus");
    r.finish();
}

#[test]
fn sheets_keep_their_exact_tab_cycle() {
    // the raw diff inside the review sheets is not a tab stop (their cycle is asserted by walk S14 and S18)
    let mut r = Rec::new("rawkeys-sheets-unchanged");
    let ui = h::open(&Config { route: Route::Activity, sheet: ams_design_studio::SheetKind::Restore, standard_mode: true, ..Config::default() });
    let c = cycle(&ui, 6, false);
    r.check("X1", c.iter().all(|s| s == "Button | Cancel" || s == "Button | Restore snapshot"), &format!("restore sheet cycle: {c:?}"));
    r.finish();
}

/// Reads the colour of the focus ring from a snapshot: the ring is a 2 px (3 px high contrast) border inside the pane bounds.
fn ring_pixel(ui: &AppWindow) -> [u8; 4] {
    // the ring is drawn over the whole RawDiff, whose bounds are those of its focus scope (unnamed rectangles are not in the element tree)
    let ring = ElementHandle::find_by_element_id(ui, "RawDiff::fs").next().expect("raw diff focus scope");
    let pos = ring.absolute_position();
    let size = ring.size();
    let buf = h::snapshot(ui);
    let x = (pos.x + 1.0) as u32;
    let y = (pos.y + size.height / 2.0) as u32;
    let w = buf.width() as usize;
    let px = buf.as_slice()[y as usize * w + x as usize];
    [px.r, px.g, px.b, px.a]
}

#[test]
fn focus_ring_uses_the_focus_token_in_every_colour_set() {
    let mut r = Rec::new("rawkeys-focus-ring");
    for (set, want) in [(ColorSet::Dark, [0xFF, 0xD8, 0x4D]), (ColorSet::Light, [0x00, 0x3E, 0x9C]), (ColorSet::HighContrast, [0x00, 0xFF, 0xFF])] {
        let ui = h::open(&Config { route: Route::Compare, set, size: (1280.0, 1000.0), ..Config::default() });
        assert!(tab_to_exact(&ui, "RadioButton | Semantic", 10));
        h::key(&ui, Key::RightArrow);
        let ui_ref = &ui;
        // not focused yet: Tab has not reached the pane
        let off = ring_pixel(ui_ref);
        assert!(tab_to_lower(ui_ref, 6));
        let on = ring_pixel(ui_ref);
        let ok = on[..3] == want && off[..3] != want;
        r.check("R1", ok, &format!("{}: ring pixel {off:?} before focus, {on:?} on focus (want {want:?})", set.name()));
        let tok = ui.global::<Tokens>();
        let width = tok.get_focus_width();
        r.note(format!("{}: ring width {width} px, token focus colour {:?}", set.name(), tok.get_focus()));
        h::tab(&ui);
        let gone = ring_pixel(&ui);
        r.check("R1", gone[..3] != want, &format!("{}: ring is gone after Tab: {gone:?}", set.name()));
    }
    r.finish();
}

#[test]
fn five_thousand_lines_cost_per_key_press() {
    let mut r = Rec::new("rawkeys-5000-lines");
    let ui = open_raw(ColorSet::Dark, Some(5000), false, (1280.0, 900.0));
    let rh = row_h(&ui);
    let vp = viewport(&ui, "Current file");
    let tree0 = h::all(&ui).len();
    let rows = |ui: &AppWindow| h::descendants(&h::find(ui, "Current file").unwrap()).iter().filter(|e| h::role_of(e) == "ListItem").count();
    r.note(format!("5,000 synthetic lines, side by side; viewport {vp:.0} px; {} rows laid out per pane; {tree0} elements in the tree", rows(&ui)));
    let p = ui.global::<Probe>();
    let mut per_key: Vec<(&str, Vec<f64>, Vec<f64>)> = Vec::new();
    let mut run = |label: &'static str, key: Key, n: usize, ui: &AppWindow| {
        let (mut lay, mut frame) = (Vec::new(), Vec::new());
        for _ in 0..n {
            let t = Instant::now();
            h::key(ui, key);
            let _ = h::all(ui).len(); // layout of the visible rows plus the accessibility tree a screen reader reads
            lay.push(t.elapsed().as_secs_f64() * 1000.0);
            let buf = h::snapshot(ui);
            frame.push(t.elapsed().as_secs_f64() * 1000.0);
            assert_eq!(buf.width(), 1280);
        }
        per_key.push((label, lay, frame));
    };
    run("Down", Key::DownArrow, 200, &ui);
    let y_down = p.get_left_y();
    r.check("P1", (y_down + 200.0 * rh).abs() < 1.5 && (p.get_left_y() - p.get_right_y()).abs() < 1.5, &format!("200 x Down: offset {y_down:.0} (want {:.0}), panes in sync", -200.0 * rh));
    run("Up", Key::UpArrow, 100, &ui);
    r.check("P1", (p.get_left_y() + 100.0 * rh).abs() < 1.5, &format!("100 x Up: offset {:.0}", p.get_left_y()));
    run("PageDown", Key::PageDown, 100, &ui);
    let after_pd = p.get_left_y();
    r.check("P1", (after_pd + 100.0 * rh + 100.0 * vp).abs() < 2.0, &format!("100 x Page Down: offset {after_pd:.0} (want {:.0})", -(100.0 * rh + 100.0 * vp)));
    run("PageUp", Key::PageUp, 50, &ui);
    let end = -(5000.0 * rh - vp);
    h::key(&ui, Key::End);
    r.check("P2", (p.get_left_y() - end).abs() < 1.5 && (p.get_left_y() - p.get_right_y()).abs() < 1.5, &format!("End: offset {:.0} (want {end:.0})", p.get_left_y()));
    let mut lay_h = Vec::new();
    let mut frame_h = Vec::new();
    for _ in 0..50 {
        let t = Instant::now();
        h::key(&ui, Key::Home);
        let _ = h::all(&ui).len();
        lay_h.push(t.elapsed().as_secs_f64() * 1000.0);
        let _ = h::snapshot(&ui);
        frame_h.push(t.elapsed().as_secs_f64() * 1000.0);
        let t = Instant::now();
        h::key(&ui, Key::End);
        let _ = h::all(&ui).len();
        lay_h.push(t.elapsed().as_secs_f64() * 1000.0);
        let _ = h::snapshot(&ui);
        frame_h.push(t.elapsed().as_secs_f64() * 1000.0);
    }
    per_key.push(("Home/End", lay_h, frame_h));
    let tree1 = h::all(&ui).len();
    let (mut all_l, mut all_f) = (Vec::new(), Vec::new());
    r.note("per key press, on the software renderer of the reference host (key + settle + layout + accessibility tree read; then + full render):".to_string());
    for (label, l, f) in per_key.iter_mut() {
        r.note(format!("{label:<9} n={:<3} layout median {:.2} ms, p95 {:.2} ms | with render median {:.2} ms, p95 {:.2} ms", l.len(), quantile(l, 0.5), quantile(l, 0.95), quantile(f, 0.5), quantile(f, 0.95)));
        all_l.extend(l.iter().copied());
        all_f.extend(f.iter().copied());
    }
    let (ml, pl, mf, pf) = (quantile(&mut all_l, 0.5), quantile(&mut all_l, 0.95), quantile(&mut all_f, 0.5), quantile(&mut all_f, 0.95));
    r.note(format!("all {} key presses: layout median {ml:.2} ms, p95 {pl:.2} ms; with render median {mf:.2} ms, p95 {pf:.2} ms", all_l.len()));
    r.note(format!("tree {tree0} -> {tree1} elements; rows laid out per pane now {}", rows(&ui)));
    r.check("P3", tree1 < tree0 + 100, "the accessibility tree does not grow with scrolling");
    r.check("P3", rows(&ui) < 60, "rows stay virtualised (fewer than 60 of 5,000)");
    r.check("P3", pl < 100.0 && pf < 100.0, &format!("p95 layout {pl:.1} ms and p95 with render {pf:.1} ms are under the 100 ms budget"));
    r.finish();
}
