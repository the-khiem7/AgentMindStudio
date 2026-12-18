#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::print_stdout
)]
//! The setup file sheets headless over the real service on sandbox profiles under `%TEMP%` (AMS-D138,
//! AMS-D140, TST-70, TST-S5): the Export sheet writes a file and refuses a planted secret without showing
//! it, and the Import sheet reads that file and applies two one-server plans into a sandbox Codex file.
//! The real screens run on the Slint testing backend: no window opens, no file dialog opens and no
//! operating-system input is sent. The secret is a synthetic sentinel.
mod common;

use ams_app::app::WriteHooks;
use ams_ui::Appearance;
use ams_ui::headless::{Headless, Page};
use common::setup::{SENTINEL, out_dir, plant_servers, side};
use common::write::World;

fn has(ui: &Headless, needle: &str) -> bool {
    ui.strings().iter().any(|s| s.contains(needle))
}

fn standard(ui: &Headless) {
    ui.go(Page::Settings);
    ui.set_mode(1);
    ui.go(Page::Inventory);
}

#[test]
fn the_export_sheet_blocks_a_planted_secret_by_name_and_then_writes_the_clean_servers() {
    let w = World::new("sheets-export", WriteHooks::default());
    plant_servers(&w);
    let s = side(&w);
    let out = out_dir(&w).join("sheet-export.amssetup.json");
    std::thread::scope(|sc| {
        sc.spawn(|| {
            let ui = Headless::open_with_setup(
                w.svc.clone(),
                w.write.clone(),
                w.svc.skills_service(),
                s.clone(),
                None,
                Appearance::default(),
            );
            ui.resize(1280.0, 4000.0);
            ui.scan();
            ui.go(Page::Inventory);
            ui.setup_open_export();
            ui.setup_export_path(&out.to_string_lossy());
            ui.setup_export_run();
            assert!(has(&ui, "AMS-SET-005"), "the secret rule is named");
            assert!(has(&ui, "setup-bad-env") && has(&ui, "env.PLAIN_NAME"));
            assert!(has(&ui, "setup-bad-header") && has(&ui, "header.X-Planted"));
            assert!(
                ui.strings().iter().all(|t| !t.contains(SENTINEL)),
                "no value on the sheet or in the accessibility tree"
            );
            assert!(!out.exists(), "a blocked export writes nothing");
            ui.setup_export_only(&["setup-local", "setup-remote"]);
            ui.setup_export_run();
            assert!(has(&ui, "No secret values written."), "{:?}", ui.strings());
            assert!(has(&ui, "SHA-256"));
            assert!(
                ui.strings().iter().all(|t| !t.contains(SENTINEL)),
                "no value after the write either"
            );
        })
        .join()
        .unwrap();
    });
    let bytes = std::fs::read(&out).unwrap();
    assert!(
        !String::from_utf8_lossy(&bytes).contains(SENTINEL),
        "the file holds no value"
    );
}

#[test]
fn the_import_sheet_reads_the_file_and_applies_two_plans_one_after_the_other() {
    let a = World::new("sheets-import-a", WriteHooks::default());
    plant_servers(&a);
    let sa = side(&a);
    let (path, r) = common::setup::export_named(
        &a,
        &sa,
        &["setup-local", "setup-remote"],
        "sheet-import.amssetup.json",
    );
    r.unwrap();
    let b = World::new("sheets-import-b", WriteHooks::default());
    b.standard();
    let sb = side(&b);
    let before = std::fs::read(b.codex_path()).unwrap();
    std::thread::scope(|sc| {
        sc.spawn(|| {
            let ui = Headless::open_with_setup(
                b.svc.clone(),
                b.write.clone(),
                b.svc.skills_service(),
                sb.clone(),
                None,
                Appearance::default(),
            );
            ui.resize(1280.0, 6000.0);
            ui.scan();
            standard(&ui);
            ui.setup_open_import(2);
            ui.setup_import_read(&path.to_string_lossy());
            assert!(has(&ui, "File read and checked"), "{:?}", ui.strings());
            assert!(has(&ui, "SETUP_API_KEY_VAR") || has(&ui, "Servers"));
            ui.setup_import_next();
            assert!(has(&ui, "Step 2 of 4: Servers"));
            assert!(has(&ui, "SETUP_API_KEY_VAR"), "the secret name, no value");
            ui.setup_import_next();
            assert!(has(&ui, "Step 3 of 4: Targets"));
            ui.setup_import_next();
            assert!(has(&ui, "Plan 1 of 2"), "{:?}", ui.strings());
            // nothing is written before the acknowledgement
            ui.setup_import_apply();
            assert_eq!(std::fs::read(b.codex_path()).unwrap(), before);
            ui.setup_acknowledge_all();
            ui.setup_import_apply();
            assert!(
                has(&ui, "Plan 2 of 2"),
                "the next plan is shown for its own review"
            );
            assert_ne!(
                std::fs::read(b.codex_path()).unwrap(),
                before,
                "plan 1 wrote"
            );
            ui.setup_acknowledge_all();
            ui.setup_import_apply();
            assert!(has(&ui, "2 of 2 plans applied and verified"));
            assert!(
                ui.strings().iter().all(|t| !t.contains(SENTINEL)),
                "no secret value anywhere"
            );
        })
        .join()
        .unwrap();
    });
    let now = String::from_utf8_lossy(&std::fs::read(b.codex_path()).unwrap()).into_owned();
    assert!(now.contains("setup-local") && now.contains("setup-remote"));
    assert_eq!(b.history().rows.len(), 2, "one operation per plan");
}
