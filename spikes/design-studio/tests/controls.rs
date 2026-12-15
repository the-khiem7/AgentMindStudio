// Own check box, switch and progress bar (SPK-10 proof 9 decision), tested headless: accessible role,
// label, checked state and value; keyboard and accessible actions; the fill colour is Tokens.accent in
// every colour set (read from the rendered pixels, not from the property).
mod common;
use ams_design_studio::gallery::{ColorSet, Config};
use ams_design_studio::headless as h;
use ams_design_studio::{PageState, Route};
use common::*;
use slint::platform::Key;

fn px(ui: &ams_design_studio::AppWindow, x: f32, y: f32) -> (u8, u8, u8) {
    let buf = h::snapshot(ui);
    let w = buf.width() as usize;
    let p = buf.as_slice()[y as usize * w + x as usize];
    (p.r, p.g, p.b)
}

const ACCENT: [(ColorSet, (u8, u8, u8)); 3] = [
    (ColorSet::Dark, (0x5B, 0xC0, 0xF8)),
    (ColorSet::Light, (0x0A, 0x5C, 0x9E)),
    (ColorSet::HighContrast, (0xFF, 0xFF, 0x00)),
];

#[test]
fn check_box() {
    let mut r = Rec::new("controls-checkbox");
    let ui = h::open(&Config { route: Route::Plan, standard_mode: true, size: (1280.0, 1600.0), ..Config::default() });
    let cb = h::find(&ui, "Target Kiro (IDE and CLI)").unwrap();
    r.eq("C1", h::role_of(&cb), "Checkbox".to_string(), "role");
    r.eq("C1", cb.accessible_checkable(), Some(true), "checkable");
    r.eq("C1", cb.accessible_checked(), Some(true), "Kiro is chosen in the sample");
    r.eq("C1", cb.accessible_enabled(), Some(true), "enabled");
    cb.invoke_accessible_default_action();
    r.eq("C1", cb.accessible_checked(), Some(false), "the accessible default action unchecks it");
    cb.invoke_accessible_default_action();
    assert!(tab_to(&ui, "Checkbox | Target Kiro", 20));
    h::space(&ui);
    r.eq("C1", cb.accessible_checked(), Some(false), "Space toggles");
    h::key(&ui, Key::Return);
    r.eq("C1", cb.accessible_checked(), Some(true), "Enter toggles");
    let blocked = h::find(&ui, "Target Copilot in VS Code").unwrap();
    r.eq("C1", blocked.accessible_enabled(), Some(false), "a blocked target is exposed as disabled");
    blocked.invoke_accessible_default_action();
    r.eq("C1", blocked.accessible_checked(), Some(false), "and the default action does not check it");
    // fill colour from pixels, three colour sets
    for (set, want) in ACCENT {
        let ui = h::open(&Config { route: Route::Plan, standard_mode: true, size: (1280.0, 1600.0), set, ..Config::default() });
        let cb = h::find(&ui, "Target Kiro (IDE and CLI)").unwrap();
        let (p, s) = (cb.absolute_position(), cb.size());
        // 3 px inside the left edge of the 24 px box, vertically centred: the filled box (2 px border + fill), clear of the tick
        let got = px(&ui, p.x + 3.0, p.y + s.height / 2.0);
        r.eq("C1", got, want, &format!("{} set: checked fill pixel equals Tokens.accent", set.name()));
        let off = h::find(&ui, "Target Codex").unwrap();
        let (p2, s2) = (off.absolute_position(), off.size());
        let got2 = px(&ui, p2.x + 8.0, p2.y + s2.height / 2.0 - 8.0);
        r.check("C1", got2 != want, &format!("{} set: an unchecked box is not accent-filled ({got2:?})", set.name()));
    }
    r.finish();
}

#[test]
fn switch() {
    let mut r = Rec::new("controls-switch");
    let ui = h::open(&Config { route: Route::Skills, standard_mode: true, size: (1280.0, 1600.0), ..Config::default() });
    let sw = h::find(&ui, "Allow the skills tool's anonymous telemetry").unwrap();
    r.eq("C2", h::role_of(&sw), "Switch".to_string(), "role");
    r.eq("C2", sw.accessible_checkable(), Some(true), "checkable");
    r.eq("C2", sw.accessible_checked(), Some(false), "off at start");
    assert!(tab_to(&ui, "Switch |", 30));
    h::space(&ui);
    r.eq("C2", sw.accessible_checked(), Some(true), "Space turns it on");
    h::key(&ui, Key::Return);
    r.eq("C2", sw.accessible_checked(), Some(false), "Enter turns it off");
    sw.invoke_accessible_default_action();
    r.eq("C2", sw.accessible_checked(), Some(true), "the accessible default action turns it on");
    for (set, want) in ACCENT {
        let ui = h::open(&Config { route: Route::Skills, standard_mode: true, size: (1280.0, 1600.0), set, ..Config::default() });
        let sw = h::find(&ui, "Allow the skills tool's anonymous telemetry").unwrap();
        sw.invoke_accessible_default_action();
        h::settle();
        let (p, s) = (sw.absolute_position(), sw.size());
        // the track: 3 px inside its left edge, at mid height (the knob sits at the right when on)
        let got = px(&ui, p.x + 4.0, p.y + s.height / 2.0);
        r.eq("C2", got, want, &format!("{} set: switch track pixel equals Tokens.accent when on", set.name()));
    }
    r.finish();
}

#[test]
fn progress() {
    let mut r = Rec::new("controls-progress");
    // determinate: Skills busy shows 45 percent
    let ui = h::open(&Config { route: Route::Skills, state: PageState::Busy, standard_mode: true, ..Config::default() });
    let pb = h::all(&ui).into_iter().find(|e| h::role_of(e) == "ProgressIndicator").expect("progress bar");
    r.eq("C3", pb.accessible_label().map(|s| s.to_string()), Some("Installing ams-valid-skill into a staging area, then verifying".to_string()), "label");
    r.eq("C3", pb.accessible_value_minimum(), Some(0.0), "minimum");
    r.eq("C3", pb.accessible_value_maximum(), Some(1.0), "maximum");
    let v: f32 = pb.accessible_value().map(|s| s.to_string()).unwrap_or_default().parse().unwrap_or(-1.0);
    r.check("C3", (v - 0.45).abs() < 1e-3, &format!("value is 0.45 (got {v})"));
    // indeterminate: no value
    let ui2 = h::open(&Config { route: Route::Plan, state: PageState::Busy, standard_mode: true, ..Config::default() });
    let pb2 = h::all(&ui2).into_iter().find(|e| h::role_of(e) == "ProgressIndicator").expect("progress bar");
    let v2 = pb2.accessible_value().map(|s| s.to_string()).unwrap_or_default();
    r.check("C3", v2.is_empty(), &format!("indeterminate bar exposes no value (got {v2:?})"));
    // fill colour from pixels
    for (set, want) in ACCENT {
        let ui = h::open(&Config { route: Route::Skills, state: PageState::Busy, standard_mode: true, set, ..Config::default() });
        let pb = h::all(&ui).into_iter().find(|e| h::role_of(e) == "ProgressIndicator").unwrap();
        let (p, s) = (pb.absolute_position(), pb.size());
        let got = px(&ui, p.x + 6.0, p.y + s.height / 2.0);
        r.eq("C3", got, want, &format!("{} set: progress fill pixel equals Tokens.accent", set.name()));
    }
    r.finish();
}
