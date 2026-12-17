//! Box-collision check of the Skills page and the apply sheet of a skill plan at the WCAG 1.4.12 text
//! spacing values and at text size 1.5 and 2.25 (AMS-D66, DR-5, DR-6, DR-8). Method as in `writecollisions`:
//! lay a page out on a tall window, compare the bounding boxes of the accessible elements, and blame the
//! larger text only for pairs that were not already colliding at the design values.

use super::collisions::{H, W};
use super::fakeskills::SkBehavior;
use super::harness::{self as h, Config, WCAG_SPACING};
use super::srig::SRig;
use super::writecollisions::collisions;
use crate::generated::Tokens;
use ams_view::RunnerStateView;
use slint::ComponentHandle;

#[derive(Clone, Copy, Debug)]
enum Page {
    Discover,
    DiscoverPreview,
    Installed,
    Initialize,
    RunnerMissing,
    Confirm,
    Busy,
    ReadOnly,
    SheetReview,
    SheetDone,
}

const PAGES: [Page; 10] = [
    Page::Discover,
    Page::DiscoverPreview,
    Page::Installed,
    Page::Initialize,
    Page::RunnerMissing,
    Page::Confirm,
    Page::Busy,
    Page::ReadOnly,
    Page::SheetReview,
    Page::SheetDone,
];

fn cfg() -> Config {
    Config {
        size: (W, H),
        ..Config::default()
    }
}

fn open(page: Page) -> SRig {
    let b = SkBehavior {
        long_names: true,
        hook: matches!(
            page,
            Page::DiscoverPreview | Page::SheetReview | Page::SheetDone
        ),
        large: matches!(
            page,
            Page::DiscoverPreview | Page::SheetReview | Page::SheetDone
        ),
        runner: if matches!(page, Page::RunnerMissing) {
            RunnerStateView::RunnerMissing
        } else {
            RunnerStateView::Ready
        },
        ..Default::default()
    };
    let r = if matches!(page, Page::ReadOnly) {
        SRig::open_read_only(b, &cfg())
    } else {
        SRig::open(b, &cfg())
    };
    r.skills();
    match page {
        Page::Discover => {
            r.pick("Codex CLI");
            r.search("notes");
        }
        Page::DiscoverPreview => {
            r.pick("Codex CLI");
            r.search("notes");
            r.preview("https://example.invalid/pkg");
        }
        Page::Installed => {
            r.actions().invoke_set_view(1);
        }
        Page::Initialize => {
            r.actions().invoke_set_view(2);
            r.pick("Kiro CLI");
            r.store().set_init_name("my-new-skill".into());
        }
        Page::RunnerMissing => h::press(&r.ui, "Install the skills runner"),
        Page::Confirm => {
            r.actions()
                .invoke_ask_search("a long search phrase about meeting notes".into());
        }
        Page::Busy => {
            let s = r.store();
            s.set_busy_text("Fetching the package".into());
            s.set_busy_progress(0.4);
            s.set_busy_lines(slint::ModelRc::new(slint::VecModel::from(vec![
                "cloning into the staging folder, a line long enough to wrap at the largest text size".into(),
            ])));
            s.set_busy(true);
        }
        Page::ReadOnly => {}
        Page::SheetReview | Page::SheetDone => {
            r.pick("Codex CLI");
            r.pick("Kiro CLI");
            r.preview("https://example.invalid/pkg");
            r.actions().invoke_review_plan();
            if matches!(page, Page::SheetDone) {
                r.acknowledge_all();
                r.ui.global::<crate::generated::Actions>().invoke_apply();
            }
        }
    }
    h::settle();
    r
}

struct Outcome {
    lines: Vec<String>,
    new_total: usize,
}

fn run(what: &str, set: &dyn Fn(&SRig)) -> Outcome {
    let mut lines = vec![];
    let mut new_total = 0;
    for page in PAGES {
        let r = open(page);
        let sheet_only = matches!(page, Page::SheetReview | Page::SheetDone);
        let (base_pairs, base_clip, _) = collisions(&r.ui, sheet_only);
        set(&r);
        h::settle();
        h::settle();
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
fn the_design_values_have_no_collision_on_the_skills_page_and_its_sheet() {
    let mut total = 0;
    for page in PAGES {
        let r = open(page);
        let sheet_only = matches!(page, Page::SheetReview | Page::SheetDone);
        let (pairs, clip, n) = collisions(&r.ui, sheet_only);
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
fn text_spacing_wcag_1_4_12_adds_no_collision_on_the_skills_page() {
    let o = run(
        "WCAG spacing (letter 2.4 px, line height x1.5, spacing scale x2)",
        &|r: &SRig| {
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
fn text_size_1_5_adds_no_collision_on_the_skills_page() {
    let o = run("text size 1.5", &|r: &SRig| {
        r.ui.global::<Tokens>().set_text_scale(1.5)
    });
    report(&o);
    assert_eq!(o.new_total, 0);
}

#[test]
fn text_size_2_25_adds_no_collision_on_the_skills_page() {
    let o = run("text size 2.25", &|r: &SRig| {
        r.ui.global::<Tokens>().set_text_scale(2.25)
    });
    report(&o);
    assert_eq!(o.new_total, 0);
}
