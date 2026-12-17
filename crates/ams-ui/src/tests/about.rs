//! The About dialog (SCR-13, AMS-D22, AMS-D23): the `AboutSlint` widget, the AMS licence (Apache-2.0), the
//! version and the third-party notices are present, and a keyboard alone opens the dialog, reaches the
//! details region, scrolls it to its end and closes it. No window is shown and no input reaches the system.

use super::fake::Behavior;
use super::harness::{self as h, Config, Rig};
use crate::generated::SheetKind;
use slint::ComponentHandle;
use slint::platform::Key;

fn rig() -> Rig {
    Rig::open(Behavior::default(), &Config::default())
}

fn open_by_keyboard(r: &Rig) {
    assert!(
        h::tab_to(&r.ui, "About AgentMindStudio", 40).is_some(),
        "the About button is a tab stop"
    );
    h::key(&r.ui, Key::Return);
    assert_eq!(r.nav().get_sheet(), SheetKind::About);
}

fn has(r: &Rig, needle: &str) -> bool {
    h::all_strings(&r.ui).iter().any(|s| s.contains(needle))
}

#[test]
fn the_dialog_shows_the_slint_widget_the_licence_the_version_and_the_notices() {
    let r = rig();
    open_by_keyboard(&r);
    assert!(has(&r, "Version 0.1.0"), "the version");
    assert!(has(&r, "Licence"), "the licence label");
    assert!(has(&r, "Apache-2.0"), "the AMS licence");
    assert!(has(&r, "THIRD-PARTY NOTICES"), "the notices heading");
    assert!(has(&r, "Slint 1.19.1, Slint Royalty-free License 2.0"));
    assert!(
        has(&r, "LicenseRef-Slint-Royalty-free-2.0.md"),
        "the Slint licence text is named"
    );
    assert!(
        has(
            &r,
            "listed in THIRD-PARTY-NOTICES.txt next to the application"
        ),
        "the notices file is named"
    );
    assert!(has(&r, "BUILT WITH"));
    assert!(
        has(&r, "Slint Royalty-free License 2.0."),
        "the sentence that the toolkit is used under that licence"
    );
    let widget = h::all(&r.ui).iter().any(|e| {
        e.type_name().is_some_and(|n| n.contains("AboutSlint"))
            || e.bases()
                .is_some_and(|mut b| b.any(|n| n.contains("AboutSlint")))
    });
    assert!(widget, "the AboutSlint widget is in the dialog");
}

#[test]
fn a_keyboard_reaches_every_part_of_the_dialog_and_scrolls_it_to_the_end() {
    let r = rig();
    // a short window: the dialog content is taller than the dialog, so reaching the end needs scrolling
    r.ui.window()
        .set_size(slint::LogicalSize::new(1280.0, 420.0));
    h::settle();
    open_by_keyboard(&r);
    // Tab visits the details region, the update button and Close, and never leaves the dialog
    let mut stops = Vec::new();
    for _ in 0..4 {
        stops.push(h::focus_label(&r.ui));
        h::tab(&r.ui);
    }
    assert!(
        stops.iter().any(|s| s.starts_with("About details")),
        "the details region is a tab stop: {stops:?}"
    );
    assert!(stops.iter().any(|s| s == "Close"), "{stops:?}");
    assert!(stops.iter().any(|s| s == "Check for updates"), "{stops:?}");
    assert!(
        h::tab_to(&r.ui, "About details", 6).is_some(),
        "Tab reaches the details region"
    );
    // the text element is found by its text (the notice lines carry no accessible label of their own)
    // elements that scrolled out of the dialog are not in the tree: what a keyboard user cannot see
    // is not there for a test either, so the scroll is proved by what appears and where "Licence" is
    let y_of = |label: &str| {
        h::find(&r.ui, label)
            .map(|e| e.absolute_position().y)
            .unwrap_or_else(|| panic!("no element {label:?}"))
    };
    let notice = "Every other third-party component";
    let start = y_of("Licence");
    assert!(!has(&r, notice), "the notices are below the fold at first");
    h::key(&r.ui, Key::DownArrow);
    assert!(y_of("Licence") < start, "Down scrolled one line");
    h::key(&r.ui, Key::UpArrow);
    assert_eq!(y_of("Licence"), start, "Up returns one line");
    h::key(&r.ui, Key::PageDown);
    assert!(
        h::find(&r.ui, "Licence").is_none(),
        "Page Down moved the licence line out of the dialog"
    );
    h::key(&r.ui, Key::PageUp);
    assert_eq!(y_of("Licence"), start, "Page Up returns a page");
    h::key(&r.ui, Key::End);
    assert!(has(&r, notice), "End shows the third-party notices");
    assert!(has(&r, "Slint 1.19.1, Slint Royalty-free License 2.0"));
    h::key(&r.ui, Key::Home);
    assert_eq!(y_of("Licence"), start, "Home returns to the top");
    assert!(!has(&r, notice));
    // Tab leaves the region and Escape closes the dialog
    h::tab(&r.ui);
    assert!(!h::focus_label(&r.ui).starts_with("About details"));
    h::key(&r.ui, Key::Escape);
    assert_eq!(r.nav().get_sheet(), SheetKind::None);
}
