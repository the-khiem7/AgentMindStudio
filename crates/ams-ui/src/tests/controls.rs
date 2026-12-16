//! The own controls (AMS-D46) in the dark, light and high-contrast sets: role, label, state, keys,
//! drawn fill equal to `Tokens.accent`, and the drop-down's edge and expanded state.

use super::contrast::ratio;
use super::fake::Behavior;
use super::harness::{self as h, ColorSet, Config, Rig};
use crate::generated::{PageState, Route, Tokens};
use i_slint_backend_testing::{AccessibleRole, ElementHandle};
use slint::platform::Key;
use slint::{Color, ComponentHandle};

const SETS: [ColorSet; 3] = [ColorSet::Dark, ColorSet::Light, ColorSet::HighContrast];

fn pixel(rig: &Rig, x: f32, y: f32) -> (u8, u8, u8) {
    h::settle();
    let buf = h::snapshot(&rig.ui);
    let (w, hh) = (buf.width() as usize, buf.height() as usize);
    let (xi, yi) = (x as usize, y as usize);
    assert!(xi < w && yi < hh, "pixel ({x}, {y}) outside {w}x{hh}");
    let p = buf.as_slice()[yi * w + xi];
    (p.r, p.g, p.b)
}

fn rgb(c: Color) -> (u8, u8, u8) {
    (c.red(), c.green(), c.blue())
}

fn centre_y(e: &ElementHandle) -> f32 {
    e.absolute_position().y + e.size().height / 2.0
}

#[test]
fn check_box_toggles_by_key_and_fills_with_the_accent() {
    for set in SETS {
        let r = Rig::open(
            Behavior::default(),
            &Config {
                route: Route::Clients,
                set,
                ..Config::default()
            },
        );
        let e = h::find(&r.ui, "Effective view").expect("check box");
        assert_eq!(e.accessible_role(), Some(AccessibleRole::Checkbox));
        assert_eq!(e.accessible_checked(), Some(false));
        assert!(
            h::tab_to(&r.ui, "Effective view", 6).is_some(),
            "{set:?}: reachable"
        );
        h::space(&r.ui);
        let e = h::find(&r.ui, "Effective view").expect("check box");
        assert_eq!(e.accessible_checked(), Some(true), "{set:?}: Space checks");
        h::key(&r.ui, Key::Return);
        assert_eq!(
            h::find(&r.ui, "Effective view").and_then(|e| e.accessible_checked()),
            Some(false),
            "{set:?}: Enter unchecks"
        );
        h::space(&r.ui);
        let e = h::find(&r.ui, "Effective view").expect("check box");
        let accent = rgb(r.ui.global::<Tokens>().get_accent());
        // near the top-left corner of the box, away from the drawn tick
        let got = pixel(&r, e.absolute_position().x + 4.0, centre_y(&e) - 8.0);
        assert_eq!(
            got, accent,
            "{set:?}: the checked box is filled with Tokens.accent"
        );
    }
}

#[test]
fn switch_toggles_and_its_track_uses_the_accent() {
    for set in SETS {
        let r = Rig::open(
            Behavior::default(),
            &Config {
                route: Route::Settings,
                set,
                ..Config::default()
            },
        );
        let e = h::find(&r.ui, "Reduce motion").expect("switch");
        assert_eq!(e.accessible_role(), Some(AccessibleRole::Switch));
        assert!(h::tab_to(&r.ui, "Reduce motion", 8).is_some());
        h::space(&r.ui);
        let e = h::find(&r.ui, "Reduce motion").expect("switch");
        assert_eq!(e.accessible_checked(), Some(true), "{set:?}");
        let accent = rgb(r.ui.global::<Tokens>().get_accent());
        let got = pixel(&r, e.absolute_position().x + 6.0, centre_y(&e));
        assert_eq!(got, accent, "{set:?}: the on track is Tokens.accent");
    }
}

#[test]
fn progress_bar_exposes_its_value_and_fills_with_the_accent() {
    for set in SETS {
        let r = Rig::open(
            Behavior::default(),
            &Config {
                set,
                ..Config::default()
            },
        );
        r.store().set_scan_progress(0.5);
        r.force_state(PageState::Busy);
        let bar = h::all(&r.ui)
            .into_iter()
            .find(|e| e.accessible_role() == Some(AccessibleRole::ProgressIndicator))
            .expect("progress bar");
        assert_eq!(bar.accessible_value_minimum(), Some(0.0));
        assert_eq!(bar.accessible_value_maximum(), Some(1.0));
        assert_eq!(
            bar.accessible_value().map(|v| v.to_string()),
            Some("0.5".into()),
            "{set:?}"
        );
        let accent = rgb(r.ui.global::<Tokens>().get_accent());
        let got = pixel(&r, bar.absolute_position().x + 8.0, centre_y(&bar));
        assert_eq!(got, accent, "{set:?}: the filled part is Tokens.accent");
        // indeterminate: no value is exposed
        r.store().set_scan_progress(-1.0);
        h::settle();
        let bar = h::all(&r.ui)
            .into_iter()
            .find(|e| e.accessible_role() == Some(AccessibleRole::ProgressIndicator))
            .expect("progress bar");
        assert!(
            bar.accessible_value().is_none_or(|v| v.is_empty()),
            "{set:?}: indeterminate has no value"
        );
    }
}

#[test]
fn combo_box_opens_closes_and_keeps_a_visible_edge_in_every_set() {
    for set in SETS {
        let r = Rig::open(
            Behavior::default(),
            &Config {
                route: Route::Inventory,
                set,
                ..Config::default()
            },
        );
        let combo = h::find(&r.ui, "Client filter").expect("combo box");
        assert_eq!(combo.accessible_role(), Some(AccessibleRole::Combobox));
        assert_eq!(
            combo.accessible_value().map(|v| v.to_string()),
            Some("All clients".into())
        );
        assert_eq!(combo.accessible_expanded(), Some(false));
        assert!(h::tab_to(&r.ui, "Client filter", 8).is_some(), "{set:?}");
        h::key(&r.ui, Key::DownArrow);
        assert_eq!(
            h::find(&r.ui, "Client filter")
                .and_then(|e| e.accessible_value())
                .map(|v| v.to_string()),
            Some("Copilot CLI".into()),
            "{set:?}: Down changes the value"
        );
        assert_eq!(r.store().get_inv_client(), 1);
        h::space(&r.ui);
        assert_eq!(
            h::find(&r.ui, "Client filter").and_then(|e| e.accessible_expanded()),
            Some(true),
            "{set:?}: Space opens"
        );
        h::key(&r.ui, Key::Escape);
        assert_eq!(
            h::find(&r.ui, "Client filter").and_then(|e| e.accessible_expanded()),
            Some(false),
            "{set:?}: Escape closes"
        );
        // the edge the user sees is the line-strong token, at least 3:1 against the panel
        let t = r.ui.global::<Tokens>();
        assert!(
            ratio(t.get_line_strong(), t.get_panel()) >= 3.0,
            "{set:?}: edge contrast"
        );
        let c = h::find(&r.ui, "Client filter").expect("combo box");
        let edge = pixel(&r, c.absolute_position().x + 1.0, centre_y(&c));
        assert_eq!(
            edge,
            rgb(t.get_line_strong()),
            "{set:?}: the drawn edge is Tokens.line-strong"
        );
    }
}

#[test]
fn high_contrast_uses_system_black_and_white_for_the_own_controls() {
    let r = Rig::open(
        Behavior::default(),
        &Config {
            route: Route::Settings,
            set: ColorSet::HighContrast,
            ..Config::default()
        },
    );
    let t = r.ui.global::<Tokens>();
    assert_eq!(rgb(t.get_panel()), (0, 0, 0));
    assert_eq!(rgb(t.get_text()), (255, 255, 255));
    assert_eq!(rgb(t.get_accent()), (255, 255, 0));
    assert!(
        ratio(t.get_focus(), t.get_panel()) >= 7.0,
        "the focus ring stands out from the high-contrast panel"
    );
    assert_eq!(
        t.get_focus_width(),
        3.0,
        "the ring is 3 px wide in high contrast"
    );
}
