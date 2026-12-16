#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::print_stdout
)]
//! The write flow headless, against the real service on a sandbox profile under `%TEMP%`: the
//! Settings action switches to Standard mode, an item is opened, a plan is built on Plan and shown
//! on Compare, the apply review needs its acknowledgements before Apply does anything, Apply runs
//! with progress, Activity lists the operation and Restore brings the file back. The real screens
//! run on the Slint testing backend: no window opens and no operating-system input is sent.
mod common;

use ams_app::app::WriteHooks;
use ams_ui::Appearance;
use ams_ui::headless::{Headless, Page};
use ams_view::ClientId;
use common::write::*;

fn has(ui: &Headless, needle: &str) -> bool {
    let s = ui.strings();
    let found = s.iter().any(|s| s.contains(needle));
    if !found {
        let words: Vec<&str> = needle.split_whitespace().take(1).collect();
        for x in s
            .iter()
            .filter(|x| words.iter().any(|w| x.contains(w)))
            .take(25)
        {
            println!("  near: {x}");
        }
    }
    found
}

#[test]
fn compare_plan_review_apply_activity_and_restore_run_on_the_real_service() {
    let w = World::new("ui-walk", WriteHooks::default());
    let pre = std::fs::read(w.codex_path()).unwrap();
    // the window lives on its own thread: the testing backend keeps the window state in thread
    // locals, so the service (and its database) is released when the thread ends
    std::thread::scope(|s| {
        s.spawn(|| walk(&w, &pre)).join().unwrap();
    });
    assert_eq!(w.history().rows.len(), 2);
}

fn walk(w: &World, pre: &[u8]) {
    let ui = Headless::open_with_writes(w.svc.clone(), w.write.clone(), Appearance::default());
    ui.resize(1280.0, 6000.0);
    ui.scan();

    // the first launch is read-only: the banner says so and the detail offers no plan
    assert!(has(&ui, "Read-only"), "the mode is shown");
    ui.go(Page::Inventory);
    ui.open_item(w.binding(ClientId::Codex, "local-tool"));
    assert!(
        has(
            &ui,
            "Read-only mode. Switch to Standard mode in Settings to plan changes."
        ),
        "the reason is shown beside the inert action"
    );

    // the Settings action switches to Standard mode
    ui.go(Page::Settings);
    ui.set_mode(1);
    assert_eq!(
        ams_service_api::Service::settings(&*w.svc).unwrap().mode,
        ams_view::Mode::Standard
    );
    assert!(has(&ui, "Standard mode"));

    // an item, then Plan: disable it in Codex
    ui.go(Page::Inventory);
    ui.open_item(w.binding(ClientId::Codex, "local-tool"));
    ui.plan_from_detail();
    ui.build_plan(2, 0, 0);
    assert!(has(&ui, "Disable binding"), "the plan names the operation");
    assert!(
        has(&ui, "Structural difference"),
        "the plan names the drift it fixes"
    );
    assert!(
        has(&ui, ".codex\\config.toml"),
        "the resolved path is listed"
    );

    // Compare shows the diff of the plan under review and only offers Review plan
    ui.go(Page::Compare);
    assert!(has(&ui, "Semantic changes"), "the semantic diff is there");
    assert!(has(&ui, "Review plan"), "the next step is Review plan");
    assert!(!has(&ui, "Apply to 1 file(s)"));

    // the final review: Apply is inert until the files are acknowledged
    ui.go(Page::Plan);
    ui.open_review();
    assert!(has(
        &ui,
        "A snapshot will be created immediately before the change."
    ));
    let before_ack = std::fs::read(w.codex_path()).unwrap();
    ui.apply();
    assert_eq!(std::fs::read(w.codex_path()).unwrap(), before_ack, "inert");
    assert_eq!(w.history().rows.len(), 0, "no operation was started");
    assert!(ui.press("Write to the 1 file(s) listed above"));
    // a warning that needs it is acknowledged (this plan has none, so nothing is pressed)
    let _ = ui.press_prefix("I reviewed: ");
    assert!(ui.press("Apply to 1 file(s)"));
    let after = std::fs::read_to_string(w.codex_path()).unwrap();
    assert!(after.contains("enabled = false"), "the change is on disk");
    assert!(
        has(&ui, "1 of 1 file(s) verified"),
        "progress ran to the end"
    );

    // Activity lists the operation, with a restore
    assert!(ui.press("Close"));
    ui.go(Page::Activity);
    assert!(has(&ui, "Succeeded") || has(&ui, "succeeded"));
    assert!(ui.press_prefix("Restore: "), "a restore is offered");
    assert!(has(&ui, "$AMS_DATA/snapshots"));
    assert!(ui.press("Review and restore"));
    assert!(ui.press("Write to the 1 file(s) listed above"));
    assert!(has(&ui, "Restore snapshot"));
    ui.apply();
    assert_eq!(
        std::fs::read(w.codex_path()).unwrap(),
        pre,
        "the bytes are back"
    );
    let rows = w.history().rows;
    assert_eq!(rows.len(), 2, "the restore is its own audited operation");
    println!(
        "UI walk: Settings, Inventory, Plan, Compare, review with acknowledgements, Apply, Activity, Restore; {} operations",
        rows.len()
    );
    drop(ui);
}
