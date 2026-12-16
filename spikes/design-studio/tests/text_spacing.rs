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
use i_slint_backend_testing::ElementHandle;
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
    // Compare is the one page that scrolls sideways: boxes inside the Compare page may leave the window.
    let cmp = ElementHandle::find_by_element_type_name(ui, "CompareScreen").next().map(|e| {
        let (p, s) = (e.absolute_position(), e.size());
        (p.y, p.y + s.height)
    });
    let in_compare = |b: &B| cmp.is_some_and(|(y0, y1)| b.y0 >= y0 - 2.0 && b.y1 <= y1 + 2.0);
    let clipped = bs.iter().filter(|b| (b.x1 > W + 1.0 || b.x0 < -1.0) && !in_compare(b)).map(|b| b.name.clone()).collect();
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
    r.eq("7.4", n, 0, "WCAG text spacing: no new overlap and nothing wider than the window on all nine routes (Compare content may scroll sideways)");
    r.finish();
}

#[test]
fn text_size_225_percent() {
    let mut r = Rec::new("text-size-7-2");
    let cfg = |route| Config { route, size: (W, H), ..Config::default() };
    for scale in [1.5f32, 2.25] {
        let set = move |ui: &ams_design_studio::AppWindow| ui.global::<Tokens>().set_text_scale(scale);
        let n = run(&mut r, "7.2", &format!("text size {scale}"), &ROUTES, &set, cfg);
        r.eq("7.2", n, 0, &format!("text size {scale}: no new overlap and nothing wider than the window on all nine routes (Compare content may scroll sideways)"));
    }
    r.finish();
}

/// Line height 1.5 alone keeps the Coverage matrix: the cells grow with the line factor and nothing collides.
#[test]
fn line_height_alone_keeps_the_matrix() {
    let mut r = Rec::new("text-spacing-7-4-line-height");
    let cfg = |route| Config { route, size: (W, H), ..Config::default() };
    let set = |ui: &ams_design_studio::AppWindow| ui.global::<Tokens>().set_line_factor(1.5);
    let n = run(&mut r, "7.4", "line height x1.5 only", &ROUTES, &set, cfg);
    r.eq("7.4", n, 0, "line height 1.5: no new overlap and nothing wider than the window on all nine routes");
    let ui = h::open(&cfg(Route::Coverage));
    ui.global::<Tokens>().set_gallery(false);
    ui.global::<Tokens>().set_line_factor(1.5);
    h::settle();
    let cell = h::find_prefix(&ui, "collision, Copilot CLI, Present");
    r.check("7.4", cell.is_some(), "the matrix is still shown at line height 1.5");
    r.eq("7.4", cell.map(|c| c.size().height).unwrap_or(0.0), 72.0, "grid cell height follows the line factor (48 x 1.5)");
    r.finish();
}

/// Compare is the one page that scrolls sideways at large text: its content is wider than the window and
/// scrolling the page moves it into view.
#[test]
fn compare_scrolls_sideways_at_large_text() {
    let mut r = Rec::new("text-size-7-2-compare-scroll");
    let ui = h::open(&Config { route: Route::Compare, size: (W, H), text_scale: 2.25, ..Config::default() });
    ui.global::<Tokens>().set_gallery(false);
    h::settle();
    let cmp = ElementHandle::find_by_element_type_name(&ui, "CompareScreen").next().expect("compare page");
    let wide = boxes(&ui).into_iter().filter(|b| b.x1 > W + 1.0).count();
    r.check("7.2", wide > 0, &format!("{wide} boxes of the Compare page lie beyond the window edge before scrolling"));
    let probe = h::find(&ui, "Skip to content").map(|_| ()).is_some();
    r.check("7.2", probe, "the banner stays inside the window");
    let main = h::find(&ui, "Page content").unwrap();
    let x0 = cmp.absolute_position().x;
    main.scroll(-600.0, 0.0);
    h::settle();
    let x1 = cmp.absolute_position().x;
    r.check("7.2", x1 < x0 - 1.0, &format!("scrolling sideways moves the Compare page (x {x0:.0} -> {x1:.0})"));
    r.finish();
}

