//! Renders the Phase 1 screens headless (software renderer into a buffer, no window) to PNG files in a
//! scratch folder under the temporary directory. Run on demand:
//! `cargo test -p ams-ui screenshots -- --ignored --nocapture`. The files are evidence, not repository content.

use super::fake::Behavior;
use super::harness::{self as h, ColorSet, Config, Rig, WCAG_SPACING};
use crate::generated::{PageState, Route, Tokens};
use slint::ComponentHandle;

fn out_dir() -> std::path::PathBuf {
    std::env::temp_dir().join("ams-b3-shots")
}

fn name(route: Route) -> &'static str {
    match route {
        Route::Overview => "overview",
        Route::Clients => "clients",
        Route::Inventory => "inventory",
        Route::Coverage => "coverage",
        Route::Settings => "settings",
        Route::Raw => "raw",
        Route::Compare => "compare",
        Route::Plan => "plan",
        Route::Activity => "activity",
        Route::Restore => "restore",
        Route::RawConfig => "raw-config",
        Route::Skills => "skills",
    }
}

fn shoot(r: &Rig, file: &str) {
    h::settle();
    let (w, hh) = h::save_png(&r.ui, &out_dir().join(format!("{file}.png")));
    println!("{file}.png {w}x{hh}");
}

fn open(route: Route, set: ColorSet) -> Rig {
    let r = Rig::open(
        Behavior::default(),
        &Config {
            set,
            ..Config::default()
        },
    );
    match route {
        Route::Raw => r.open_raw(),
        Route::Inventory => {
            r.go(route);
            r.ui.global::<crate::generated::Actions>()
                .invoke_open_node(1);
        }
        Route::Clients => {
            r.go(route);
            r.store().set_client_idx(2);
        }
        _ => r.go(route),
    }
    r
}

#[test]
#[ignore = "writes PNG files to the temporary directory"]
fn screenshots() {
    for set in [ColorSet::Dark, ColorSet::Light, ColorSet::HighContrast] {
        let tag = match set {
            ColorSet::Dark => "dark",
            ColorSet::Light => "light",
            ColorSet::HighContrast => "hc",
        };
        for route in [
            Route::Overview,
            Route::Clients,
            Route::Inventory,
            Route::Coverage,
            Route::Settings,
            Route::Raw,
        ] {
            let r = open(route, set);
            shoot(&r, &format!("{}-{tag}", name(route)));
        }
        let r = open(Route::Overview, set);
        r.about();
        shoot(&r, &format!("about-{tag}"));
    }
    for st in [
        PageState::Loading,
        PageState::Empty,
        PageState::Error,
        PageState::Busy,
        PageState::Stale,
    ] {
        let r = open(Route::Inventory, ColorSet::Dark);
        r.store().set_inventory_error(crate::generated::ErrorInfo {
            code: "AMS-ADP-012".into(),
            title: "AMS could not read the inventory".into(),
            protection: "Read-only mode. No client file was created or changed.".into(),
            cause: "The adapter could not read the source within its limit.".into(),
            next: "Rescan, then open the diagnostics.".into(),
        });
        r.force_state(st);
        shoot(&r, &format!("inventory-state-{st:?}").to_lowercase());
    }
    for route in [Route::Overview, Route::Coverage, Route::Inventory] {
        let r = open(route, ColorSet::Dark);
        r.ui.global::<Tokens>().set_text_scale(2.25);
        shoot(&r, &format!("{}-text-2-25", name(route)));
        let r = open(route, ColorSet::Dark);
        let t = r.ui.global::<Tokens>();
        t.set_letter(WCAG_SPACING.0);
        t.set_line_factor(WCAG_SPACING.1);
        t.set_space_scale(WCAG_SPACING.2);
        shoot(&r, &format!("{}-wcag-spacing", name(route)));
    }
}

/// The write screens and the apply sheet in the dark set, for a look by eye. Evidence, not repository content.
#[test]
#[ignore = "writes PNG files to the temporary directory"]
fn write_screenshots() {
    use super::fakewrite::WBehavior;
    use super::wrig::WRig;
    let dir = std::env::temp_dir().join("ams-b3-write-shots");
    let open = |size: (f32, f32)| {
        WRig::open(
            WBehavior {
                cap: true,
                ..Default::default()
            },
            &Config {
                size,
                ..Config::default()
            },
        )
    };
    let shot = |r: &WRig, file: &str| {
        h::settle();
        let (w, hh) = h::save_png(&r.ui, &dir.join(format!("{file}.png")));
        println!("{file}.png {w}x{hh}");
    };
    let r = open((1280.0, 900.0));
    r.build_default_plan();
    r.go(Route::Plan);
    shot(&r, "plan");
    r.go(Route::Compare);
    shot(&r, "compare-semantic");
    r.store().set_diff_tab(1);
    shot(&r, "compare-raw");
    r.go(Route::Plan);
    r.actions().invoke_open_review();
    shot(&r, "sheet-review");
    r.acknowledge_all();
    shot(&r, "sheet-acknowledged");
    r.actions().invoke_apply();
    shot(&r, "sheet-done");
    let r = open((1280.0, 900.0));
    r.go(Route::Activity);
    shot(&r, "activity");
    r.actions().invoke_restore_preview(0);
    shot(&r, "restore");
    let r = open((420.0, 800.0));
    r.build_default_plan();
    r.go(Route::Plan);
    r.actions().invoke_open_review();
    shot(&r, "narrow-sheet");
    let r = open((1280.0, 1000.0));
    r.build_default_plan();
    r.go(Route::Plan);
    r.ui.global::<Tokens>().set_text_scale(1.5);
    shot(&r, "plan-text-1-5");
}
