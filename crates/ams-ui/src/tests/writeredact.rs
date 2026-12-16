//! Redaction of the write flow (INV-17, INV-18, A11Y-4, TST-56): the fake write service keeps a planted
//! secret in its own file text and redacts before a diff row exists, the way the real service does.
//! No rendered string and no accessible label of any new route, state or sheet phase carries it, and a
//! preserved credential binding shows its name and the words "Redacted value" only.

use super::fake::PLANTED;
use super::fakewrite::{FakeWrite, WBehavior, domain_text};
use super::harness::{self as h, Config};
use super::wrig::WRig;
use crate::generated::{ApplyPhase, PageState, Route, SheetKind};
use ams_service_api::WriteService;
use ams_view::{ItemKey, WritePlanRequest};
use slint::Model;

const FORBIDDEN: [&str; 8] = [
    "sk-planted",
    "Bearer ",
    "ghp_",
    "xoxb-",
    "password=",
    "secret=",
    "4f9c1d7ab2e84",
    "-other\"",
];

fn assert_clean(strings: &[String], where_: &str) {
    for s in strings {
        assert!(!s.contains(PLANTED), "planted secret in {where_}: {s}");
        for f in FORBIDDEN {
            assert!(!s.contains(f), "value-like text {f:?} in {where_}: {s}");
        }
    }
}

#[test]
fn the_fake_service_holds_the_secret_and_its_review_does_not() {
    assert!(
        domain_text().contains(PLANTED),
        "the service's own text has the planted value"
    );
    let w = FakeWrite::new();
    let review = w
        .create_plan(WritePlanRequest::DisableBinding { item: ItemKey(1) })
        .expect("plan");
    // the service's own file text has the value; every text of the review has not
    let mut texts: Vec<String> = Vec::new();
    for t in &review.targets {
        for r in &t.diff {
            texts.push(r.text.as_str().to_owned());
        }
        texts.push(t.display_path.as_str().to_owned());
        texts.push(t.resolved_path.as_str().to_owned());
    }
    for c in &review.changes {
        texts.extend([&c.entry, &c.field, &c.before, &c.after].map(|x| x.as_str().to_owned()));
    }
    for p in &review.preserved {
        texts.push(p.binding.name.as_str().to_owned());
        texts.push(p.form.as_str().to_owned());
    }
    for wn in &review.warnings {
        texts.push(wn.text.as_str().to_owned());
    }
    assert!(texts.len() > 20);
    assert_clean(&texts, "the review view model");
    assert!(
        texts.iter().any(|t| t.contains("Redacted value")),
        "a credential line says Redacted value"
    );
    assert_eq!(
        review.preserved[0].binding.value.label(),
        "Redacted value",
        "a preserved binding has no value, only the words"
    );
    assert!(w.calls.lock().unwrap().iter().any(|c| c == "create_plan"));
}

fn open(extra_lines: usize) -> WRig {
    WRig::open(
        WBehavior {
            diff_lines: extra_lines,
            ..Default::default()
        },
        &Config {
            size: (1280.0, 3200.0),
            ..Config::default()
        },
    )
}

#[test]
fn a_planted_secret_reaches_no_rendered_string_or_accessible_name_of_any_write_screen() {
    let mut trees = 0usize;
    let mut seen = 0usize;
    for extra in [4usize, 600] {
        for route in [
            Route::Compare,
            Route::Plan,
            Route::Activity,
            Route::Restore,
            Route::RawConfig,
        ] {
            for st in [
                PageState::Ready,
                PageState::Loading,
                PageState::Empty,
                PageState::Error,
                PageState::Busy,
                PageState::Stale,
                PageState::Conflict,
                PageState::Confirm,
            ] {
                let r = open(extra);
                match route {
                    Route::Restore => {
                        r.go(Route::Activity);
                        r.actions().invoke_restore_preview(0);
                    }
                    Route::RawConfig => {
                        r.go(Route::Inventory);
                        r.actions().invoke_open_node(1);
                        r.actions().invoke_open_raw_config();
                    }
                    Route::Activity => r.go(Route::Activity),
                    _ => {
                        r.build_default_plan();
                        r.go(route);
                    }
                }
                // the raw diff and the semantic table both on screen in turn
                for tab in [0, 1] {
                    r.store().set_diff_tab(tab);
                    match route {
                        Route::Compare => r.store().set_compare_state(st),
                        Route::Plan => r.store().set_plan_state(st),
                        Route::Activity => r.store().set_activity_state(st),
                        Route::Restore => r.store().set_restore_state(st),
                        _ => r.store().set_rawedit_state(st),
                    }
                    h::settle();
                    let all = h::all_strings(&r.ui);
                    seen += all.len();
                    assert_clean(&all, &format!("{route:?}/{st:?}/tab {tab}/{extra} lines"));
                    trees += 1;
                }
            }
        }
    }
    println!(
        "write-flow redaction: {trees} trees, {seen} strings scanned, none carries the planted secret"
    );
    assert!(trees > 150);
}

#[test]
fn the_apply_sheet_in_every_phase_and_with_the_raw_diff_open_carries_no_secret() {
    let mut trees = 0usize;
    for phase in [
        ApplyPhase::Review,
        ApplyPhase::Running,
        ApplyPhase::Done,
        ApplyPhase::Conflict,
        ApplyPhase::Failed,
    ] {
        for raw in [false, true] {
            let r = open(600);
            r.review();
            if raw {
                h::press(&r.ui, "Show raw diff");
            }
            r.store().set_apply_phase(phase);
            r.nav().set_sheet(SheetKind::Apply);
            h::settle();
            assert_clean(
                &h::all_strings(&r.ui),
                &format!("sheet/{phase:?}/raw {raw}"),
            );
            trees += 1;
        }
    }
    // a real run, end to end, with every event drawn
    let r = open(600);
    r.review();
    r.acknowledge_all();
    h::press(&r.ui, "Apply to 2 file(s)");
    assert_clean(&h::all_strings(&r.ui), "after a run");
    // the rows the Store holds are clean too, not only the ones on screen
    let rows = r.store().get_diff_lines();
    for i in 0..rows.row_count() {
        let row = rows.row_data(i).expect("row");
        assert!(!row.text.contains(PLANTED), "diff row {i}: {}", row.text);
        assert!(!row.text.contains("sk-planted"));
    }
    // the credential binding is named and says Redacted value
    let strings = h::all_strings(&r.ui);
    assert!(
        strings.iter().any(|s| s.contains("AMS_FAKE_TOKEN_ONE")),
        "the binding is named"
    );
    assert!(
        strings
            .iter()
            .any(|s| s.contains("Redacted value, environment variable name")),
        "its value is the words Redacted value"
    );
    assert!(trees == 10);
}

#[test]
fn the_scan_would_catch_a_leak() {
    // negative control: a value put into a row the screen draws is found by the same scan
    let r = open(4);
    r.build_default_plan();
    r.go(Route::Compare);
    r.store().set_diff_tab(1);
    let leak = crate::generated::DiffLineRow {
        mark: crate::generated::DiffMark::Added,
        old_no: "".into(),
        new_no: "1".into(),
        text: PLANTED.into(),
        kept: false,
    };
    r.store()
        .set_diff_lines(slint::ModelRc::new(slint::VecModel::from(vec![leak])));
    h::settle();
    let all = h::all_strings(&r.ui);
    let caught = std::panic::catch_unwind(|| assert_clean(&all, "control")).is_err();
    assert!(
        caught,
        "a planted value in a drawn row is found by the scan"
    );
}
