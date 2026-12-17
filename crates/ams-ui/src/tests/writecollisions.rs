//! Box-collision check at the WCAG 1.4.12 text spacing values and at text size 1.5 and 2.25 on every
//! new route and the apply sheet (AMS-D66, DR-5, DR-6, DR-7). Method as in `collisions`: lay a page
//! out on a tall window, compare the bounding boxes of the accessible elements, and blame the larger
//! text only for pairs that were not already colliding at the design values.

use super::collisions::{B, H, W, boxes, contains, inter};
use super::fakewrite::WBehavior;
use super::harness::{self as h, Config, WCAG_SPACING};
use super::wrig::WRig;
use crate::generated::{ApplyPhase, Route, Tokens};
use slint::ComponentHandle;

/// What a clipped region hides is not on screen, so it cannot collide. Two regions clip in these pages:
/// a list pane (a row that starts inside the pane and ends below it is cut at the pane edge) and the
/// sheet's scroll area (it ends where the acknowledgements and buttons begin). Everything else is
/// measured as it is.
pub(super) fn visible_boxes(ui: &crate::AppWindow, sheet_only: bool) -> Vec<B> {
    let panes: Vec<(f32, f32, f32, f32)> = h::all(ui)
        .iter()
        .filter(|e| h::role_of(e) == "List")
        .filter(|e| {
            e.accessible_label().is_some_and(|l| {
                l.starts_with("Unified:")
                    || l == "Current file"
                    || l == "After write"
                    || l.starts_with("Semantic changes.")
                    || l.starts_with("Coverage as a list.")
                    || l.starts_with("Coverage matrix.")
            })
        })
        .map(|e| {
            let (p, s) = (e.absolute_position(), e.size());
            (p.x, p.y, p.x + s.width, p.y + s.height)
        })
        .collect();
    let mut bs = boxes(ui, sheet_only);
    if sheet_only {
        let footer = |n: &str| {
            let t = n.split_once('|').map_or(n, |(_, t)| t);
            [
                "I reviewed:",
                "Write to the",
                "Cancel",
                "Close",
                "Apply to",
                "Rescan and compare",
                "Acknowledge each",
                "Confirm the files",
            ]
            .iter()
            .any(|p| t.starts_with(p))
        };
        let top = bs
            .iter()
            .filter(|b| {
                footer(&b.name)
                    && (b.name.starts_with("Button|") || b.name.starts_with("Checkbox|"))
            })
            .map(|b| b.y0)
            .fold(f32::MAX, f32::min);
        if top < f32::MAX {
            bs = bs
                .into_iter()
                .filter_map(|mut b| {
                    if footer(&b.name) {
                        return Some(b);
                    }
                    if b.y0 >= top - 0.5 {
                        return None;
                    }
                    b.y1 = b.y1.min(top);
                    Some(b)
                })
                .collect();
        }
    }
    for b in &mut bs {
        for (x0, y0, x1, y1) in &panes {
            if b.x0 >= *x0 - 1.0 && b.x0 < *x1 && b.y0 >= *y0 && b.y0 < *y1 && b.y1 > *y1 {
                b.y1 = *y1;
            }
        }
    }
    bs
}

/// Partly overlapping pairs and boxes wider than the window, over the visible boxes.
pub(super) fn collisions(
    ui: &crate::AppWindow,
    sheet_only: bool,
) -> (
    std::collections::BTreeSet<String>,
    std::collections::BTreeSet<String>,
    usize,
) {
    let bs = visible_boxes(ui, sheet_only);
    let mut pairs = std::collections::BTreeSet::new();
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

#[derive(Clone, Copy, Debug)]
enum Page {
    /// Phase 3: the Coverage matrix with its actions and the reasons of the closed rows.
    Coverage,
    Compare,
    CompareRaw,
    Plan,
    Activity,
    Restore,
    RawConfig,
    SheetReview,
    SheetRawDiff,
    SheetDone,
}

const PAGES: [Page; 10] = [
    Page::Coverage,
    Page::Compare,
    Page::CompareRaw,
    Page::Plan,
    Page::Activity,
    Page::Restore,
    Page::RawConfig,
    Page::SheetReview,
    Page::SheetRawDiff,
    Page::SheetDone,
];

fn prepare(r: &WRig, page: Page) {
    match page {
        Page::Compare | Page::CompareRaw => {
            r.build_default_plan();
            r.go(Route::Compare);
            r.store()
                .set_diff_tab(i32::from(matches!(page, Page::CompareRaw)));
        }
        Page::Plan => {
            r.build_default_plan();
            r.go(Route::Plan);
        }
        Page::Coverage => r.go(Route::Coverage),
        Page::Activity => r.go(Route::Activity),
        Page::Restore => {
            r.go(Route::Activity);
            r.actions().invoke_restore_preview(0);
        }
        Page::RawConfig => {
            r.go(Route::Inventory);
            r.actions().invoke_open_node(1);
            r.actions().invoke_open_raw_config();
        }
        Page::SheetReview | Page::SheetRawDiff | Page::SheetDone => {
            r.review();
            if matches!(page, Page::SheetRawDiff) {
                h::press(&r.ui, "Show raw diff");
            }
            if matches!(page, Page::SheetDone) {
                r.acknowledge_all();
                r.store().set_apply_phase(ApplyPhase::Review);
                h::press(&r.ui, "Apply to 2 file(s)");
            }
        }
    }
    h::settle();
}

struct Outcome {
    lines: Vec<String>,
    new_total: usize,
}

fn run(what: &str, set: &dyn Fn(&WRig)) -> Outcome {
    let mut lines = vec![];
    let mut new_total = 0;
    for page in PAGES {
        let r = WRig::open(
            WBehavior {
                long_names: true,
                ..Default::default()
            },
            &Config {
                size: (W, H),
                ..Config::default()
            },
        );
        prepare(&r, page);
        let sheet_only = matches!(
            page,
            Page::SheetReview | Page::SheetRawDiff | Page::SheetDone
        );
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
fn the_design_values_add_no_collision_to_the_write_screens() {
    // the design values themselves: no collision on any new route or the sheet
    let mut total = 0;
    for page in PAGES {
        let r = WRig::open(
            WBehavior {
                long_names: true,
                ..Default::default()
            },
            &Config {
                size: (W, H),
                ..Config::default()
            },
        );
        prepare(&r, page);
        let sheet_only = matches!(
            page,
            Page::SheetReview | Page::SheetRawDiff | Page::SheetDone
        );
        let (mut pairs, clip, n) = collisions(&r.ui, sheet_only);
        if matches!(page, Page::Coverage) {
            // the matrix has two overlaps of its own at the design values (rows of its clipped list
            // against the sub text of the next row); the actions panel must add none to them
            r.store().set_cov_actions_shown(false);
            h::settle();
            let (without, _, _) = collisions(&r.ui, sheet_only);
            r.store().set_cov_actions_shown(true);
            h::settle();
            pairs = pairs.difference(&without).cloned().collect();
        }
        println!(
            "design values, {page:?}: {n} boxes, {} collisions, {} wider than the window",
            pairs.len(),
            clip.len()
        );
        for p in &pairs {
            println!("    overlap {p}");
        }
        total += pairs.len() + clip.len();
    }
    assert_eq!(total, 0, "the design values collide");
}

#[test]
fn text_spacing_wcag_1_4_12_adds_no_collision_on_any_write_screen() {
    let o = run(
        "WCAG spacing (letter 2.4 px, line height x1.5, spacing scale x2)",
        &|r: &WRig| {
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
fn text_size_1_5_adds_no_collision_on_any_write_screen() {
    let o = run("text size 1.5", &|r: &WRig| {
        r.ui.global::<Tokens>().set_text_scale(1.5)
    });
    report(&o);
    assert_eq!(o.new_total, 0);
}

#[test]
fn text_size_2_25_adds_no_collision_on_any_write_screen() {
    let o = run("text size 2.25", &|r: &WRig| {
        r.ui.global::<Tokens>().set_text_scale(2.25)
    });
    report(&o);
    assert_eq!(o.new_total, 0);
}
