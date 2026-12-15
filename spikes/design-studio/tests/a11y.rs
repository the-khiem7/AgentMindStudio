// Proof 4 and 5 accessibility findings and SPK-9 Slint items, read from the accessibility tree of the
// headless testing backend (the same properties Slint hands to AccessKit; the Windows UI Automation
// mapping on top of it cannot run here, see results.md).
mod common;
use ams_design_studio::gallery::Config;
use ams_design_studio::headless as h;
use ams_design_studio::{Nav, Route, SheetKind};
use common::*;
use i_slint_backend_testing::ElementHandle;
use slint::platform::Key;
use slint::ComponentHandle;

#[test]
fn landmarks_are_exposed_with_their_roles() {
    let mut r = Rec::new("a11y-landmarks");
    let ui = h::open(&Config { size: (1280.0, 1700.0), ..Config::default() });
    for (label, role) in [
        ("AgentMindStudio status", "Banner"),
        ("Main", "Navigation"),
        ("Page content", "Main"),
        ("Design gallery controls", "Region"),
        ("Breadcrumb", "Navigation"),
    ] {
        let e = h::find(&ui, label);
        r.eq("A1", e.as_ref().map(h::role_of), Some(role.to_string()), &format!("'{label}' role"));
    }
    let all = h::all(&ui);
    let headings = all.iter().filter(|e| e.accessible_label().is_some_and(|l| l.ends_with(", heading"))).count();
    r.note(format!("{} elements in the tree; {headings} heading-by-name element(s); roles Heading and Dialog do not exist in Slint 1.19.1", all.len()));
    r.finish();
}

fn is_interactive(e: &ElementHandle) -> bool {
    matches!(h::role_of(e).as_str(), "Button" | "Checkbox" | "Switch" | "ListItem" | "Combobox" | "TextInput" | "RadioButton" | "Slider")
}

#[test]
fn page_behind_the_apply_sheet_reports_disabled() {
    let mut r = Rec::new("a11y-page-behind-sheet");
    for (route, sheet, title) in [
        (Route::Compare, SheetKind::Apply, "Review before writing"),
        (Route::Activity, SheetKind::Restore, "Restore op-0007"),
        (Route::Plan, SheetKind::ConfirmLink, "Link as one logical MCP"),
        (Route::Overview, SheetKind::About, "About AgentMindStudio"),
    ] {
        let ui = h::open(&Config { route, sheet, standard_mode: true, size: (1280.0, 1700.0), ..Config::default() });
        let region = h::all(&ui).into_iter().find(|e| h::role_of(e) == "Region" && e.accessible_label().is_some_and(|l| l == title)).unwrap_or_else(|| panic!("sheet region {title}"));
        let inside: Vec<_> = h::descendants(&region);
        let inside_pos: Vec<(f32, f32)> = inside.iter().map(|e| (e.absolute_position().x, e.absolute_position().y)).collect();
        let outside_enabled: Vec<String> = h::all(&ui)
            .into_iter()
            .filter(|e| is_interactive(e) && e.accessible_enabled() != Some(false))
            .filter(|e| {
                let p = (e.absolute_position().x, e.absolute_position().y);
                !inside_pos.contains(&p)
            })
            .map(|e| format!("{} | {}", h::role_of(&e), e.accessible_label().unwrap_or_default()))
            .collect();
        let behind_total = h::all(&ui).into_iter().filter(|e| is_interactive(e)).count() - inside.iter().filter(|e| is_interactive(e)).count();
        r.note(format!("{route:?} + {sheet:?}: {behind_total} interactive elements outside the sheet stay in the tree"));
        r.check("A2", outside_enabled.is_empty(), &format!("{route:?} + {sheet:?}: interactive elements behind the sheet that still report enabled: {outside_enabled:?}"));
    }
    // The elements are still in the tree: Slint 1.19.1 can mark them disabled but cannot remove them from it.
    let ui = h::open(&Config { route: Route::Compare, sheet: SheetKind::Apply, standard_mode: true, size: (1280.0, 1700.0), ..Config::default() });
    r.check("A2", h::find(&ui, "Skip to content").is_some() && h::find(&ui, "Coverage").is_some(), "the page behind remains in the tree (reported disabled, not hidden)");
    r.eq("A2", enabled(&ui, "Skip to content"), Some(false), "Skip to content reports disabled");
    r.eq("A2", enabled(&ui, "Review plan"), Some(false), "Review plan reports disabled");
    // keyboard cannot reach it either
    let stops = cycle(&ui, 12, false);
    r.check("A2", stops.iter().all(|s| !s.contains("Skip to content") && !s.contains("ListItem | Overview")), "Tab never leaves the sheet");
    r.finish();
}

fn open_with_keyboard(ui: &ams_design_studio::AppWindow, invoker: &str) {
    assert!(tab_to_exact(ui, invoker, 60), "reach {invoker}: at {}", focus_str(ui));
    h::key(ui, Key::Return);
}

#[test]
fn focus_returns_to_the_invoker_when_a_sheet_closes() {
    let mut r = Rec::new("a11y-focus-return");
    // (route, standard mode, invoker focus string, closer)
    let cases: [(Route, bool, &str); 6] = [
        (Route::Overview, false, "Button | Last change op-0007. Review restore"),
        (Route::Overview, false, "Button | Check for updates"),
        (Route::Overview, false, "Button | About AgentMindStudio"),
        (Route::Overview, false, "Button | Apply sheet"),
        (Route::Plan, true, "Button | Continue to final review"),
        (Route::Activity, true, "Button | Review restore"),
    ];
    for (route, std, invoker) in cases {
        for closer in ["Escape", "Cancel"] {
            let ui = h::open(&Config { route, standard_mode: std, ..Config::default() });
            open_with_keyboard(&ui, invoker);
            let nav = ui.global::<Nav>();
            r.check("A5", nav.get_sheet() as i32 != SheetKind::None as i32, &format!("{invoker}: sheet opened"));
            if closer == "Escape" {
                h::key(&ui, Key::Escape);
            } else {
                // Cancel or Close is the first focus; Enter activates it
                let f = focus_str(&ui);
                assert!(f.contains("Cancel") || f.contains("Close"), "first focus in the sheet is {f}");
                h::key(&ui, Key::Return);
            }
            h::settle();
            r.eq("A5", nav.get_sheet() as i32, SheetKind::None as i32, &format!("{invoker} + {closer}: sheet closed"));
            r.eq("A5", focus_str(&ui), invoker.to_string(), &format!("{invoker} + {closer}: focus after close"));
        }
    }
    // no invoker (sheet open from the start): the fallback is the main region
    let ui = h::open(&Config { sheet: SheetKind::About, ..Config::default() });
    h::key(&ui, Key::Escape);
    h::settle();
    r.eq("A5", focus_str(&ui), "Main | Page content".to_string(), "no invoker: focus falls back to the main region");
    r.finish();
}

#[test]
fn spk9_cards_activate_with_enter_and_space_and_the_default_action() {
    let mut r = Rec::new("spk9-a3-cards");
    let ui = h::open(&Config::default());
    assert!(tab_to(&ui, "ListItem | Kiro, ", 40));
    let card = h::find_prefix(&ui, "Kiro, ").unwrap();
    r.eq("A3", card.accessible_expandable(), Some(true), "card is expandable");
    let e0 = card.accessible_expanded().unwrap();
    h::key(&ui, Key::Return);
    r.eq("A3", card.accessible_expanded(), Some(!e0), "Enter toggles");
    h::space(&ui);
    r.eq("A3", card.accessible_expanded(), Some(e0), "Space toggles back");
    card.invoke_accessible_default_action();
    r.eq("A3", card.accessible_expanded(), Some(!e0), "the accessible default action toggles");
    card.invoke_accessible_expand_action();
    r.eq("A3", card.accessible_expanded(), Some(e0), "the accessible expand action toggles");
    // a navigation item activates with Enter and Space as well
    assert!(tab_to_exact(&ui, "ListItem | Skills", 60));
    h::space(&ui);
    r.eq("A3", ui.global::<Nav>().get_route() as i32, Route::Skills as i32, "Space on a navigation item opens the page");
    r.finish();
}

#[test]
fn spk9_disabled_actions_are_exposed_as_disabled() {
    let mut r = Rec::new("spk9-a9-disabled");
    let ui = h::open(&Config { route: Route::Compare, size: (1280.0, 1700.0), ..Config::default() });
    for (label, reason) in [
        ("Use left endpoint in right", "Read-only mode. The preview would not replace credentials."),
        ("Use right endpoint in left", "Kilo's adapter has no verified write row for this change."),
        ("Review plan", "Read-only mode. Switch in Settings to plan changes."),
    ] {
        let b = h::find(&ui, label).unwrap();
        r.eq("A9", b.accessible_enabled(), Some(false), &format!("'{label}' is exposed as disabled"));
        r.eq("A9", b.accessible_description().map(|s| s.to_string()), Some(reason.to_string()), &format!("'{label}' description carries the reason"));
        r.check("A9", h::find(&ui, reason).is_some(), &format!("'{label}': the reason is also visible text"));
        let before = ui.global::<Nav>().get_route() as i32;
        b.invoke_accessible_default_action();
        r.eq("A9", ui.global::<Nav>().get_route() as i32, before, &format!("'{label}': the default action does nothing while disabled"));
    }
    r.finish();
}
