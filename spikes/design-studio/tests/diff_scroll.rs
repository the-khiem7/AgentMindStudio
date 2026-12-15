// Proof 7.5 on the headless backend: side-by-side scroll sync on Compare, and the 5,000-line diff scroll
// measurement (wheel events through the window, software renderer into a buffer). Timings are the cost of
// layout plus software rendering on the CPU of the reference host, not GPU frame pacing.
mod common;
use ams_design_studio::gallery::Config;
use ams_design_studio::headless as h;
use ams_design_studio::{Probe, Route, SheetKind};
use common::*;
use slint::ComponentHandle;
use std::time::Instant;

fn rows_in(pane: &i_slint_backend_testing::ElementHandle) -> usize {
    h::descendants(pane).iter().filter(|e| h::role_of(e) == "ListItem").count()
}

#[test]
fn side_by_side_scroll_stays_in_sync() {
    let mut r = Rec::new("diff-sync-side-by-side");
    // sample data: more than one row visible on Compare
    let ui = h::open(&Config { route: Route::Compare, size: (1280.0, 1700.0), ..Config::default() });
    h::find(&ui, "Raw").unwrap().invoke_accessible_default_action();
    h::settle();
    let left = h::find(&ui, "Current file").expect("left pane");
    let right = h::find(&ui, "After write").expect("right pane");
    r.check("D1", rows_in(&left) >= 8, &format!("Compare raw diff shows {} rows in the left pane, {} in the right (sample has 14 lines)", rows_in(&left), rows_in(&right)));
    r.note(format!("pane size {:.0} x {:.0}", left.size().width, left.size().height));

    // 400 synthetic lines so there is something to scroll
    let ui = h::open(&Config { route: Route::Compare, size: (1280.0, 1700.0), diff_lines: Some(400), ..Config::default() });
    h::find(&ui, "Raw").unwrap().invoke_accessible_default_action();
    h::settle();
    let left = h::find(&ui, "Current file").unwrap();
    let right = h::find(&ui, "After write").unwrap();
    let p = ui.global::<Probe>();
    r.eq("D1", (p.get_left_y(), p.get_right_y()), (0.0, 0.0), "both panes start at the top");
    let mut samples = Vec::new();
    for n in 1..=12 {
        let t = Instant::now();
        left.scroll(0.0, -120.0);
        h::settle();
        samples.push((n, p.get_left_y(), p.get_right_y(), t.elapsed().as_secs_f64() * 1000.0));
    }
    for (n, l, rr, ms) in &samples {
        r.note(format!("scroll left pane, notch {n:>2}: left content-y {l:>7.1}, right content-y {rr:>7.1} ({ms:.2} ms)"));
    }
    let last = samples.last().unwrap();
    r.check("D1", last.1 < -100.0, &format!("the left pane scrolled: content-y {:.0}", last.1));
    r.check("D1", samples.iter().all(|s| (s.1 - s.2).abs() < 0.5), "right pane followed the left pane at every notch");
    for _ in 0..5 {
        right.scroll(0.0, 120.0);
        h::settle();
    }
    r.check("D1", (p.get_left_y() - p.get_right_y()).abs() < 0.5 && p.get_left_y() > last.1, &format!("scrolling the right pane up moves both: left {:.0}, right {:.0}", p.get_left_y(), p.get_right_y()));
    let before = p.get_left_y();
    for _ in 0..200 {
        left.scroll(0.0, -120.0);
        h::settle();
    }
    r.check("D1", (p.get_left_y() - p.get_right_y()).abs() < 0.5, &format!("after 200 more notches both sit at {:.0} (end of 400 lines x 24 px is about -9,600 + pane height)", p.get_left_y()));
    r.note(format!("virtualised rows laid out per pane: left {}, right {} (400 lines); content-y before the long scroll {before:.0}", rows_in(&left), rows_in(&right)));
    r.check("D1", rows_in(&left) < 60, "rows are virtualised (fewer than 60 laid out of 400)");
    r.finish();
}

#[test]
fn five_thousand_line_diff_scroll_cost() {
    let mut r = Rec::new("diff-scroll-5000-lines");
    let ui = h::open(&Config { route: Route::Activity, sheet: SheetKind::Restore, standard_mode: true, diff_lines: Some(5000), size: (1280.0, 900.0), ..Config::default() });
    let pane = h::find(&ui, "Unified: current file to after write").expect("raw pane in the restore sheet");
    let p = ui.global::<Probe>();
    let rows0 = rows_in(&pane);
    let tree0 = h::all(&ui).len();
    r.note(format!("5,000 synthetic lines; pane {:.0} x {:.0}; {rows0} rows laid out; {tree0} elements in the whole tree", pane.size().width, pane.size().height));

    let mut layout_ms = Vec::new();
    let mut frame_ms = Vec::new();
    let mut run = |delta: f32, notches: usize| {
        for _ in 0..notches {
            let t = Instant::now();
            pane.scroll(0.0, delta);
            i_slint_backend_testing::mock_elapsed_time(std::time::Duration::from_millis(16));
            slint::platform::update_timers_and_animations();
            let _ = h::all(&ui).len(); // the accessibility tree a screen reader would read
            let a = t.elapsed().as_secs_f64() * 1000.0;
            let buf = h::snapshot(&ui);
            let b = t.elapsed().as_secs_f64() * 1000.0;
            assert_eq!(buf.width(), 1280);
            layout_ms.push(a);
            frame_ms.push(b);
        }
    };
    run(-120.0, 300);
    let y_down = p.get_unified_y();
    run(120.0, 150);
    let y_up = p.get_unified_y();
    let rows1 = rows_in(&pane);
    let tree1 = h::all(&ui).len();
    let stats = |v: &mut Vec<f64>| {
        v.sort_by(|a, b| a.partial_cmp(b).unwrap());
        let q = |f: f64| v[((v.len() - 1) as f64 * f).round() as usize];
        (q(0.5), q(0.95), v[v.len() - 1])
    };
    let (m1, p1, x1) = stats(&mut layout_ms);
    let (m2, p2, x2) = stats(&mut frame_ms);
    r.note(format!("{} notches (300 down, 150 up): scroll + layout + tree read: median {m1:.2} ms, p95 {p1:.2} ms, max {x1:.2} ms", frame_ms.len()));
    r.note(format!("same, plus a full software render into a buffer: median {m2:.2} ms, p95 {p2:.2} ms, max {x2:.2} ms"));
    r.note(format!("content-y after 300 down: {y_down:.0}; after 150 up: {y_up:.0}; rows laid out {rows0} -> {rows1}; tree {tree0} -> {tree1} elements"));
    r.check("D2", y_down < -5000.0, &format!("the wheel moved the list (content-y {y_down:.0})"));
    r.check("D2", y_up > y_down, "scrolling up moved it back");
    r.check("D2", tree1 < tree0 + 100, "the accessibility tree does not grow with scrolling (rows are virtualised)");
    r.check("D2", p2 < 100.0, &format!("95th percentile of scroll plus render is {p2:.1} ms"));
    r.finish();
}
