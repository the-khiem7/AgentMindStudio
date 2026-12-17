//! Box-collision check at the WCAG 1.4.12 text spacing values and at text size 1.5 and 2.25 on every
//! Phase 1 route (AMS-D66, DR-5, DR-6). Method: lay a route out on a tall window, then compare the
//! bounding boxes of the accessible elements the testing backend lists. A pair that overlaps partly
//! (neither contains the other) is a collision; a box that leaves the window is clipped. The design
//! values are measured first, so a pair that already collided is not blamed on the larger text.

use super::fake::Behavior;
use super::harness::{self as h, Config, Rig, WCAG_SPACING};
use crate::generated::{Actions, Route, SheetKind, Tokens};
use slint::ComponentHandle;
use std::collections::BTreeSet;

pub(crate) const W: f32 = 1280.0;
pub(crate) const H: f32 = 3200.0;

#[derive(Clone)]
pub(crate) struct B {
    pub(crate) name: String,
    pub(crate) x0: f32,
    pub(crate) y0: f32,
    pub(crate) x1: f32,
    pub(crate) y1: f32,
}

pub(crate) fn boxes(ui: &crate::AppWindow, sheet_only: bool) -> Vec<B> {
    let all = h::all(ui);
    // the sheet is the last child of the window: its elements follow its region element in tree order
    let skip = if sheet_only {
        all.iter()
            .rposition(|e| {
                e.accessible_role() == Some(i_slint_backend_testing::AccessibleRole::Region)
            })
            .unwrap_or(0)
    } else {
        0
    };
    all.into_iter()
        .skip(skip)
        .filter_map(|e| {
            let role = h::role_of(&e);
            if !matches!(
                role.as_str(),
                "Text"
                    | "Button"
                    | "ListItem"
                    | "RadioButton"
                    | "Checkbox"
                    | "Switch"
                    | "Combobox"
                    | "TextInput"
            ) {
                return None;
            }
            let l = e.accessible_label()?;
            let (p, s) = (e.absolute_position(), e.size());
            if s.width < 1.0 || s.height < 1.0 || e.computed_opacity() < 0.01 {
                return None;
            }
            Some(B {
                name: format!("{role}|{}", l.chars().take(48).collect::<String>()),
                x0: p.x,
                y0: p.y,
                x1: p.x + s.width,
                y1: p.y + s.height,
            })
        })
        .collect()
}

pub(crate) fn inter(a: &B, b: &B) -> f32 {
    let w = a.x1.min(b.x1) - a.x0.max(b.x0);
    let hh = a.y1.min(b.y1) - a.y0.max(b.y0);
    if w > 1.0 && hh > 1.0 { w * hh } else { 0.0 }
}

pub(crate) fn contains(a: &B, b: &B) -> bool {
    let t = 2.0;
    a.x0 <= b.x0 + t && a.y0 <= b.y0 + t && a.x1 + t >= b.x1 && a.y1 + t >= b.y1
}

/// Partly overlapping pairs and boxes wider than the window.
pub(crate) fn collisions(
    ui: &crate::AppWindow,
    sheet_only: bool,
) -> (BTreeSet<String>, BTreeSet<String>, usize) {
    let bs = boxes(ui, sheet_only);
    let mut pairs = BTreeSet::new();
    for i in 0..bs.len() {
        for j in i + 1..bs.len() {
            let (a, b) = (&bs[i], &bs[j]);
            if inter(a, b) > 0.0 && !contains(a, b) && !contains(b, a) {
                let (x, y) = if a.name < b.name {
                    (&a.name, &b.name)
                } else {
                    (&b.name, &a.name)
                };
                pairs.insert(format!("{x} <> {y}"));
            }
        }
    }
    let clipped = bs
        .iter()
        .filter(|b| b.x1 > W + 1.0 || b.x0 < -1.0)
        .map(|b| format!("{} (x {:.0} to {:.0})", b.name, b.x0, b.x1))
        .collect();
    (pairs, clipped, bs.len())
}

/// The routes of Phase 1 and the About sheet, each prepared with data on screen.
#[derive(Clone, Copy, Debug)]
enum Page {
    Route(Route),
    About,
}

const PAGES: [Page; 7] = [
    Page::Route(Route::Overview),
    Page::Route(Route::Clients),
    Page::Route(Route::Inventory),
    Page::Route(Route::Coverage),
    Page::Route(Route::Settings),
    Page::Route(Route::Raw),
    Page::About,
];

fn prepare(r: &Rig, page: Page) {
    let a = r.ui.global::<Actions>();
    match page {
        Page::Route(Route::Raw) => r.open_raw(),
        Page::Route(Route::Inventory) => {
            r.go(Route::Inventory);
            a.invoke_open_node(1);
        }
        Page::Route(Route::Clients) => {
            r.go(Route::Clients);
            r.store().set_client_idx(2); // Codex: three layers
        }
        Page::Route(Route::Settings) => {
            r.go(Route::Settings);
            a.invoke_add_folder("sample-agents".into());
        }
        Page::Route(route) => r.go(route),
        Page::About => {
            a.invoke_check_updates();
            r.nav().set_sheet(SheetKind::About);
        }
    }
    if matches!(page, Page::Route(Route::Overview)) {
        // expanded cards show the longest text of the page
        h::settle();
    }
    h::settle();
}

struct Outcome {
    lines: Vec<String>,
    new_total: usize,
}

fn run(what: &str, set: &dyn Fn(&Rig)) -> Outcome {
    let mut lines = vec![];
    let mut new_total = 0;
    for page in PAGES {
        let cfg = Config {
            size: (W, H),
            ..Config::default()
        };
        let r = Rig::open(
            Behavior {
                long_names: true,
                ..Default::default()
            },
            &cfg,
        );
        prepare(&r, page);
        let sheet_only = matches!(page, Page::About);
        let (base_pairs, base_clip, _) = collisions(&r.ui, sheet_only);
        set(&r);
        h::settle();
        h::settle(); // a sheet that changes width restarts its slide: let it finish
        let (pairs, clip, n) = collisions(&r.ui, sheet_only);
        let new: Vec<_> = pairs.difference(&base_pairs).collect();
        let new_clip: Vec<_> = clip.difference(&base_clip).collect();
        lines.push(format!(
            "{what}, {page:?}: {n} boxes; design values {} collisions, now {}; new collisions {}; new boxes wider than the window {}",
            base_pairs.len(),
            pairs.len(),
            new.len(),
            new_clip.len()
        ));
        for p in &new {
            lines.push(format!("    overlap {p}"));
        }
        for p in &new_clip {
            lines.push(format!("    wider than the window: {p}"));
        }
        new_total += new.len() + new_clip.len();
    }
    Outcome { lines, new_total }
}

fn report(o: &Outcome) {
    for l in &o.lines {
        println!("{l}");
    }
}

#[test]
fn text_spacing_wcag_1_4_12_adds_no_collision_on_any_route() {
    let o = run(
        "WCAG spacing (letter 2.4 px, line height x1.5, spacing scale x2)",
        &|r: &Rig| {
            let t = r.ui.global::<Tokens>();
            t.set_letter(WCAG_SPACING.0);
            t.set_line_factor(WCAG_SPACING.1);
            t.set_space_scale(WCAG_SPACING.2);
        },
    );
    report(&o);
    assert_eq!(
        o.new_total, 0,
        "WCAG 1.4.12 spacing must add no overlap and no box beyond the window"
    );
}

#[test]
fn text_size_1_5_adds_no_collision_on_any_route() {
    let o = run("text size 1.5", &|r: &Rig| {
        r.ui.global::<Tokens>().set_text_scale(1.5)
    });
    report(&o);
    assert_eq!(o.new_total, 0);
}

#[test]
fn text_size_2_25_adds_no_collision_on_any_route() {
    let o = run("text size 2.25", &|r: &Rig| {
        r.ui.global::<Tokens>().set_text_scale(2.25)
    });
    report(&o);
    assert_eq!(o.new_total, 0);
}

#[test]
fn line_height_alone_keeps_the_matrix() {
    // line height 1.5 alone does not reflow the matrix: the cells grow with the line factor ((48 + 20) x 1.5 = 102)
    let r = Rig::open(
        Behavior::default(),
        &Config {
            route: Route::Coverage,
            size: (W, H),
            ..Config::default()
        },
    );
    r.ui.global::<Tokens>().set_line_factor(1.5);
    h::settle();
    let cell = h::find_prefix(&r.ui, "collision, Copilot CLI, Present")
        .expect("the matrix is still shown");
    assert_eq!(cell.size().height, 102.0);
}

#[test]
fn the_matrix_reflows_to_the_list_at_large_text_and_the_narrow_layout_starts_late() {
    let r = Rig::open(
        Behavior::default(),
        &Config {
            route: Route::Coverage,
            size: (W, H),
            text_scale: 1.5,
            ..Config::default()
        },
    );
    assert!(
        h::find(
            &r.ui,
            "Coverage as a list. Each item names every client and its state."
        )
        .is_some(),
        "the list replaces the matrix"
    );
    assert!(h::find_prefix(&r.ui, "Coverage matrix.").is_none());
    let r = Rig::open(
        Behavior::default(),
        &Config {
            size: (1000.0, H),
            text_scale: 1.0,
            ..Config::default()
        },
    );
    assert!(
        !r.nav().get_narrow(),
        "1000 px is not narrow at text size 1"
    );
    let r = Rig::open(
        Behavior::default(),
        &Config {
            size: (1000.0, H),
            text_scale: 2.0,
            ..Config::default()
        },
    );
    assert!(
        r.nav().get_narrow(),
        "1000 px is narrow at text size 2: the navigation moves to the top row"
    );
}
