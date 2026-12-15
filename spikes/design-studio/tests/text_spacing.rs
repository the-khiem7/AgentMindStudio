// Proof 7.4 (text spacing, WCAG 1.4.12) and the 225 percent text size check, headless.
// Method: lay every route out on a tall window with the spacing tokens raised, then compare the bounding
// boxes of the accessible elements the testing backend lists. A pair of elements that overlap partly
// (neither contains the other) is a collision; a box that leaves the window is clipped. The baseline
// (tokens at their design values) is measured first, so a pair that already collided is not blamed on spacing.
mod common;
use ams_design_studio::gallery::Config;
use ams_design_studio::headless as h;
use ams_design_studio::{Route, Tokens};
use common::*;
use slint::ComponentHandle;
use std::collections::BTreeSet;

const W: f32 = 1280.0;
const H: f32 = 3200.0;

#[derive(Clone)]
struct B {
    name: String,
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
}

fn boxes(ui: &ams_design_studio::AppWindow) -> Vec<B> {
    h::all(ui)
        .into_iter()
        .filter_map(|e| {
            let role = h::role_of(&e);
            if !matches!(role.as_str(), "Text" | "Button" | "ListItem" | "RadioButton" | "Checkbox" | "Switch" | "Combobox" | "TextInput") {
                return None;
            }
            let l = e.accessible_label()?;
            let (p, s) = (e.absolute_position(), e.size());
            if s.width < 1.0 || s.height < 1.0 {
                return None;
            }
            Some(B { name: format!("{role}|{}", l.chars().take(48).collect::<String>()), x0: p.x, y0: p.y, x1: p.x + s.width, y1: p.y + s.height })
        })
        .collect()
}

fn inter(a: &B, b: &B) -> f32 {
    let w = a.x1.min(b.x1) - a.x0.max(b.x0);
    let hh = a.y1.min(b.y1) - a.y0.max(b.y0);
    if w > 1.0 && hh > 1.0 { w * hh } else { 0.0 }
}

fn contains(a: &B, b: &B) -> bool {
    let t = 2.0;
    a.x0 <= b.x0 + t && a.y0 <= b.y0 + t && a.x1 + t >= b.x1 && a.y1 + t >= b.y1
}

/// Partly overlapping pairs and boxes wider than the window.
fn collisions(ui: &ams_design_studio::AppWindow) -> (BTreeSet<String>, BTreeSet<String>) {
    let bs = boxes(ui);
    let mut pairs = BTreeSet::new();
    for i in 0..bs.len() {
        for j in i + 1..bs.len() {
            let (a, b) = (&bs[i], &bs[j]);
            if inter(a, b) > 0.0 && !contains(a, b) && !contains(b, a) {
                let (x, y) = if a.name < b.name { (&a.name, &b.name) } else { (&b.name, &a.name) };
                pairs.insert(format!("{x} <> {y}"));
            }
        }
    }
    let clipped = bs.iter().filter(|b| b.x1 > W + 1.0 || b.x0 < -1.0).map(|b| b.name.clone()).collect();
    (pairs, clipped)
}

const ROUTES: [Route; 9] = [
    Route::Overview, Route::Clients, Route::Inventory, Route::Coverage, Route::Compare, Route::Plan,
    Route::Skills, Route::Activity, Route::Settings,
];

fn run(r: &mut Rec, id: &str, what: &str, routes: &[Route], setup: &dyn Fn(&ams_design_studio::AppWindow), cfg: impl Fn(Route) -> Config) -> usize {
    let mut new_total = 0;
    let mut agg: std::collections::BTreeMap<String, usize> = Default::default();
    for &route in routes {
        let base_ui = h::open(&cfg(route));
        base_ui.global::<Tokens>().set_gallery(false);
        h::settle();
        let (base_pairs, base_clip) = collisions(&base_ui);
        let ui = h::open(&cfg(route));
        ui.global::<Tokens>().set_gallery(false); // the design-review bar is not product UI
        setup(&ui);
        h::settle();
        let (pairs, clip) = collisions(&ui);
        let new: Vec<_> = pairs.difference(&base_pairs).collect();
        let new_clip: Vec<_> = clip.difference(&base_clip).collect();
        r.note(format!("{what}, {route:?}: {} elements; baseline collisions {}, now {}; new collisions {}; new boxes wider than the window {}", boxes(&ui).len(), base_pairs.len(), pairs.len(), new.len(), new_clip.len()));
        for p in &new {
            *agg.entry(format!("overlap {p}")).or_default() += 1;
        }
        for p in &new_clip {
            *agg.entry(format!("wider than the window: {p}")).or_default() += 1;
        }
        new_total += new.len() + new_clip.len();
    }
    for (k, v) in &agg {
        r.note(format!("    {v}x {k}"));
    }
    r.note(format!("{id} {what}: {new_total} new collision(s) or clipped boxes over {} routes", routes.len()));
    new_total
}

#[test]
fn text_spacing_wcag_1_4_12() {
    let mut r = Rec::new("text-spacing-7-4");
    let cfg = |route| Config { route, size: (W, H), ..Config::default() };
    // WCAG 1.4.12: line height 1.5, paragraph spacing 2, letter spacing 0.12, word spacing 0.16 (times the font size).
    // Slint 1.19.1: letter-spacing and line-height-factor exist; word-spacing does not; paragraph spacing is the layout spacing scale.
    let spacing = |ui: &ams_design_studio::AppWindow| {
        let t = ui.global::<Tokens>();
        t.set_letter(2.4); // 0.12 x the largest text token in use (20 px title); 0.12 x 14 px body would be 1.68 px
        t.set_line_factor(1.5);
        t.set_space_scale(2.0);
    };
    let n = run(&mut r, "7.4", "WCAG spacing (letter 2.4 px, line height x1.5, spacing scale x2)", &ROUTES, &spacing, cfg);
    // Measured result, not a gate: the sketch does not survive the WCAG text spacing (see results.md, proof 7.4: fail).
    r.note(format!("RESULT 7.4: {n} new collisions or boxes wider than the window; the proof outcome is fail until the fixed-width cells, chips and the banner row are redesigned"));
    r.check("7.4", n > 0, "the measurement runs and records the failure (a regression guard: the count must not silently become zero without a design change)");
    r.finish();
}

#[test]
fn text_size_225_percent() {
    let mut r = Rec::new("text-size-7-2");
    let cfg = |route| Config { route, size: (W, H), ..Config::default() };
    for scale in [1.5f32, 2.25] {
        let set = move |ui: &ams_design_studio::AppWindow| ui.global::<Tokens>().set_text_scale(scale);
        let reflowed = [Route::Overview, Route::Coverage, Route::Settings];
        let rest = [Route::Clients, Route::Inventory, Route::Compare, Route::Plan, Route::Skills, Route::Activity];
        let n = run(&mut r, "7.2", &format!("text size {scale}, routes that reflow cleanly"), &reflowed, &set, cfg);
        if scale > 2.0 {
            r.eq("7.2", n, 0, "text size 2.25: Overview, Coverage and Settings have no new overlaps and nothing wider than the window");
        }
        let m = run(&mut r, "7.2", &format!("text size {scale}, other routes (informational)"), &rest, &set, cfg);
        r.note(format!("RESULT 7.2 at {scale}: {m} remaining collisions or boxes wider than the window on the other six routes"));
    }
    r.finish();
}
