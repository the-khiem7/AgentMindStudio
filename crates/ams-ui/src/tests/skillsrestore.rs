//! Activity and skill folder operations (AMS-D108): a row of a skill operation uses skill wording, its
//! Restore goes through a reviewed skill plan and never through the file restore, and the application reads
//! the clients and the inventory again after a skill apply so the inventory and Installed agree.

use super::fakeskills::SkBehavior;
use super::harness::{self as h, Config, settle};
use super::srig::SRig;
use crate::generated::{Actions, ApplyPhase, Route, Store};
use slint::{ComponentHandle, Model};

fn cfg() -> Config {
    Config {
        size: (1280.0, 6000.0),
        ..Config::default()
    }
}

fn has(r: &SRig, needle: &str) -> bool {
    h::all_strings(&r.ui).iter().any(|s| s.contains(needle))
}

fn calls(r: &SRig, name: &str) -> usize {
    r.svc
        .calls
        .lock()
        .map(|c| c.iter().filter(|x| x.as_str() == name).count())
        .unwrap_or(0)
}

fn open_activity() -> SRig {
    let r = SRig::open(SkBehavior::default(), &cfg());
    r.w.behavior.lock().expect("behaviour").skill_history = true;
    r.nav().set_route(Route::Activity);
    settle();
    r
}

#[test]
fn a_skill_operation_row_uses_skill_wording_and_a_file_row_keeps_its_own() {
    let r = open_activity();
    let rows: Vec<_> = r.ui.global::<Store>().get_history().iter().collect();
    assert_eq!(rows.len(), 4);
    assert_eq!(rows[0].what, "Update skill");
    assert!(
        !rows[1].what.contains("skill"),
        "a file operation keeps its wording: {}",
        rows[1].what
    );
    assert!(h::find(&r.ui, "Restore: Update skill").is_some());
}

#[test]
fn restore_of_a_skill_row_opens_a_reviewed_skill_plan_and_never_the_file_restore() {
    let r = open_activity();
    h::press(&r.ui, "Restore: Update skill");
    assert_eq!(
        r.sk.called("plan_restore 4"),
        1,
        "the skills service made the plan"
    );
    assert_eq!(
        r.w.called("restore_preview"),
        0,
        "the file restore was not asked"
    );
    assert!(r.sheet_open(), "the apply sheet shows the plan");
    assert!(has(&r, "Restore skill meeting-notes"));
    assert_eq!(
        r.sk.called("confirm_skill_plan"),
        0,
        "nothing is applied before the review"
    );
    // the review is applied like any skill plan: confirm and apply, then the scan runs again
    r.acknowledge_all();
    r.ui.global::<Actions>().invoke_apply();
    settle();
    assert_eq!(r.phase(), ApplyPhase::Done);
    assert_eq!(r.sk.called("confirm_skill_plan"), 1);
    assert_eq!(r.sk.called("apply_skill_plan"), 1);
    assert_eq!(r.w.called("restore"), 0);
    assert_eq!(r.w.called("apply"), 0);
}

#[test]
fn a_file_row_still_restores_through_the_file_restore() {
    let r = open_activity();
    h::press(&r.ui, "Restore: Add primary-alias to Kiro and Kilo");
    assert_eq!(r.w.called("restore_preview"), 1);
    assert_eq!(r.sk.called("plan_restore"), 0);
    assert_eq!(r.route(), Route::Restore);
}

#[test]
fn the_application_scans_and_reads_the_inventory_again_after_a_skill_apply() {
    let r = open_activity();
    let scans = calls(&r, "scan");
    let inventories = calls(&r, "inventory");
    h::press(&r.ui, "Restore: Update skill");
    r.acknowledge_all();
    r.ui.global::<Actions>().invoke_apply();
    settle();
    assert_eq!(r.phase(), ApplyPhase::Done);
    assert_eq!(
        calls(&r, "scan"),
        scans + 1,
        "the clients were scanned again"
    );
    assert!(
        calls(&r, "inventory") > inventories,
        "the inventory was read again after the scan"
    );
}

#[test]
fn a_failed_skill_apply_does_not_scan_again() {
    let r = open_activity();
    let scans = calls(&r, "scan");
    h::press(&r.ui, "Restore: Update skill");
    h::press_in_sheet(&r.ui, "Cancel");
    settle();
    assert_eq!(
        calls(&r, "scan"),
        scans,
        "a review that was not applied scans nothing"
    );
}
