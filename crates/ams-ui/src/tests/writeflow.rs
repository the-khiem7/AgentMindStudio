//! The write flow end to end on the headless window: Plan to Compare to the apply sheet, the
//! acknowledgements, the progress of an apply, the failure ends, Activity with recovery, Restore and
//! Raw Config. The fake write service enforces the contract (token, acknowledgements), so a pass here
//! proves what the UI sends (INV-2, INV-3, INV-4, AMS-D5, AMS-D12, AMS-D28, AMS-D30, FLOW-6, FLOW-14,
//! FLOW-15, FLOW-16).

use super::fakewrite::{ApplyMode, WBehavior};
use super::harness::{self as h, Config, ManualRunner};
use super::wrig::WRig;
use crate::generated::{ApplyPhase, PageState, Route, SheetKind};
use ams_view::{ClientId, ConflictChoice, WarningKind, WritePlanRequest};
use slint::Model;
use std::sync::Arc;

/// A page as tall as its content: the accessibility tree holds only what lies inside the scrolled view.
fn cfg() -> Config {
    Config {
        size: (1280.0, 3200.0),
        ..Config::default()
    }
}

/// Whether the last button with this label is enabled (the last one is the one in an open sheet); none when there is no such button.
fn enabled(r: &WRig, label: &str) -> Option<bool> {
    h::all(&r.ui)
        .into_iter()
        .rfind(|e| h::role_of(e) == "Button" && e.accessible_label().is_some_and(|l| l == label))
        .and_then(|e| e.accessible_enabled())
}

fn has(r: &WRig, needle: &str) -> bool {
    h::all_strings(&r.ui).iter().any(|s| s.contains(needle))
}

#[test]
fn a_plan_is_built_from_an_inventory_item_and_shown_on_plan_and_compare() {
    let r = WRig::open(WBehavior::default(), &cfg());
    assert_eq!(
        r.state_of(Route::Plan),
        PageState::Empty,
        "no item chosen yet"
    );
    r.plan_page();
    assert_eq!(r.nav().get_route(), Route::Plan);
    assert_eq!(r.state_of(Route::Plan), PageState::Ready);
    assert_eq!(r.store().get_plan_subject(), "primary-alias");
    // the operation chooser sends exactly the request the user picked: add to Kilo, merge supported fields
    r.actions().invoke_build_plan(0, 4, 3);
    h::settle();
    let req = r.w.last_request.lock().unwrap().clone().expect("request");
    match req {
        WritePlanRequest::AddBinding {
            to, on_conflict, ..
        } => {
            assert_eq!(to, ClientId::Kilo);
            assert_eq!(on_conflict, ConflictChoice::MergeSupportedFields);
        }
        other => panic!("unexpected request {other:?}"),
    }
    assert_eq!(r.state_of(Route::Plan), PageState::Ready);
    assert_eq!(r.state_of(Route::Compare), PageState::Ready);
    assert!(r.store().get_has_review());
    assert_eq!(r.store().get_review_operation(), "Add binding");
    assert_eq!(r.store().get_review_targets().row_count(), 2);
    // the Plan page: operation, targets with resolved paths, what it fixes
    assert!(has(&r, "Add binding"));
    assert!(has(&r, "C:\\Users\\test\\.kiro\\settings\\mcp.json"));
    assert!(
        has(&r, "local-tool, command"),
        "the change rows name entry and field"
    );
    // Compare: semantic rows, then the raw diff
    r.go(Route::Compare);
    assert!(
        h::find_prefix(
            &r.ui,
            "local-tool, command. Before: (absent). After: ams-fake-tool"
        )
        .is_some()
    );
    assert!(h::find(&r.ui, "Review plan").is_some_and(|e| e.accessible_enabled() == Some(true)));
    r.store().set_diff_tab(1);
    h::settle();
    assert!(
        h::find_prefix(&r.ui, "Raw diff, ").is_some(),
        "the raw pane is on screen"
    );
}

#[test]
fn read_only_mode_offers_no_write_and_the_controller_refuses_one() {
    let r = WRig::open_read_only(WBehavior::default(), &cfg());
    r.go(Route::Inventory);
    r.actions().invoke_open_node(1);
    h::settle();
    assert_eq!(
        enabled(&r, "Plan a change"),
        Some(false),
        "inert, with its reason beside it"
    );
    assert!(has(
        &r,
        "Read-only mode. Switch to Standard mode in Settings to plan changes."
    ));
    // even if the intent arrives, nothing is asked of the service
    r.actions().invoke_plan_from_detail();
    r.actions().invoke_build_plan(0, 4, 3);
    r.actions().invoke_open_review();
    r.actions().invoke_apply();
    h::settle();
    assert_eq!(r.w.called("create_plan"), 0);
    assert_eq!(r.w.called("confirm"), 0);
    assert_eq!(r.w.called("apply"), 0);
    assert!(!r.sheet_open());
    r.go(Route::Plan);
    assert_eq!(enabled(&r, "Build plan"), Some(false));
}

#[test]
fn removals_are_confirmed_before_a_plan_is_built() {
    let r = WRig::open(WBehavior::default(), &cfg());
    r.plan_page();
    r.actions().invoke_build_plan(3, 0, 0);
    h::settle();
    assert_eq!(r.state_of(Route::Plan), PageState::Confirm);
    h::settle();
    assert_eq!(
        r.w.called("create_plan"),
        0,
        "nothing is asked before the confirmation"
    );
    assert!(h::find_prefix(&r.ui, "Build this plan?").is_some());
    // Cancel is the first stop and has focus
    assert_eq!(h::focus_label(&r.ui), "Cancel");
    h::press(&r.ui, "Cancel");
    assert_eq!(r.state_of(Route::Plan), PageState::Ready);
    assert_eq!(r.w.called("create_plan"), 0);
    r.actions().invoke_build_plan(4, 0, 0);
    h::settle();
    assert_eq!(r.state_of(Route::Plan), PageState::Confirm);
    h::press(&r.ui, "Build plan");
    assert_eq!(r.w.called("create_plan"), 1);
    match r.w.last_request.lock().unwrap().clone() {
        Some(WritePlanRequest::RemoveEverywhere { items }) => assert_eq!(items.len(), 1),
        other => panic!("{other:?}"),
    }
    assert_eq!(r.state_of(Route::Plan), PageState::Ready);
}

#[test]
fn apply_is_inert_until_every_warning_and_the_files_are_acknowledged() {
    let r = WRig::open(WBehavior::default(), &cfg());
    r.review();
    assert!(r.sheet_open());
    assert_eq!(r.phase(), ApplyPhase::Review);
    let apply = "Apply to 2 file(s)";
    assert_eq!(enabled(&r, apply), Some(false), "inert at the start");
    assert!(
        has(&r, "Acknowledge each warning above to enable Apply."),
        "the reason is text"
    );
    // the intent is refused as well, whatever the button says
    r.actions().invoke_apply();
    h::settle();
    assert_eq!((r.w.called("confirm"), r.w.called("apply")), (0, 0));
    // the loss is acknowledged, the files are not: still inert, and the reason changes
    h::press(&r.ui, "I reviewed: Fields not carried over");
    assert_eq!(r.store().get_ack_pending(), 0);
    assert_eq!(enabled(&r, apply), Some(false));
    assert!(has(&r, "Confirm the files to enable Apply."));
    r.actions().invoke_apply();
    h::settle();
    assert_eq!(r.w.called("apply"), 0);
    // the files are acknowledged too
    h::press(&r.ui, "Write to the 2 file(s) listed above");
    assert_eq!(enabled(&r, apply), Some(true));
    // un-acknowledging the loss makes Apply inert again
    h::press(&r.ui, "I reviewed: Fields not carried over");
    assert_eq!(enabled(&r, apply), Some(false));
    h::press(&r.ui, "I reviewed: Fields not carried over");
    assert_eq!(enabled(&r, apply), Some(true));
    h::press(&r.ui, apply);
    // the read-only Phase 3 lookups (structure, guidance, matrix) are not part of the write order
    let writes: Vec<String> =
        r.w.calls
            .lock()
            .unwrap()
            .iter()
            .filter(|c| {
                !matches!(
                    c.as_str(),
                    "compare_view" | "reload_guidance" | "coverage_actions"
                )
            })
            .cloned()
            .collect();
    assert_eq!(
        writes,
        vec!["create_plan", "confirm", "apply", "history"],
        "the order is create, confirm, apply"
    );
    assert!(
        r.w.acknowledged
            .lock()
            .unwrap()
            .contains(&WarningKind::FieldsNotCarried)
    );
    assert_eq!(r.phase(), ApplyPhase::Done);
    assert!(has(&r, "2 of 2 file(s) verified"));
    assert!(has(&r, "Every file was read back through its adapter"));
}

#[test]
fn a_new_opening_starts_with_nothing_acknowledged() {
    let r = WRig::open(WBehavior::default(), &cfg());
    r.review();
    r.acknowledge_all();
    let apply = "Apply to 2 file(s)";
    assert_eq!(enabled(&r, apply), Some(true));
    h::press_in_sheet(&r.ui, "Cancel");
    assert!(!r.sheet_open());
    assert_eq!(r.w.called("apply"), 0, "Cancel writes nothing");
    assert!(r.store().get_has_review(), "the plan stays on its page");
    r.go(Route::Plan);
    h::press(&r.ui, "Continue to final review");
    assert!(r.sheet_open());
    assert_eq!(
        enabled(&r, apply),
        Some(false),
        "an earlier review does not carry over"
    );
    assert_eq!(r.store().get_ack_pending(), 1);
}

#[test]
fn the_review_lists_everything_inv_3_names() {
    let r = WRig::open(
        WBehavior {
            cap: true,
            ..Default::default()
        },
        &Config {
            size: (1280.0, 3200.0),
            ..cfg()
        },
    );
    r.review();
    for needle in [
        // the operation and the semantic changes
        "Add binding",
        "local-tool, command",
        // surfaces, layers, tokenized and resolved paths
        "Kiro",
        "Kilo",
        "User layer",
        "$HOME/.kiro/settings/mcp.json",
        "Resolved path: C:\\Users\\test\\.kiro\\settings\\mcp.json",
        // preserved credential binding: the name, never the value
        "AMS_FAKE_TOKEN_ONE",
        "Redacted value",
        // loss, kept comment and credential warnings
        "not carried over",
        "Comment kept, its entry was removed",
        "A comment above the removed entry old-tool stays in the file.",
        "Credentials not copied",
        // snapshot: phase-correct wording, location, size, cap
        "A snapshot will be created immediately before the change.",
        "$AMS_DATA/snapshots",
        "Snapshot size cap",
        "3 older snapshot(s), 3.0 MiB in all, are removed first",
        "5.0 GiB",
        // rollback and reload behaviour, the steps in order
        "every written file is restored from the snapshot and verified",
        "Start a new session in the client.",
        "Pending: Recheck that every file is unchanged since this plan was made.",
        "Pending: Record the operation in the audit history.",
    ] {
        assert!(has(&r, needle), "the review shows {needle:?}");
    }
    // the raw diff is one toggle away, and shows the kept comment flag
    h::press(&r.ui, "Show raw diff");
    assert!(has(&r, "comment kept, its entry was removed"));
    assert!(has(&r, "Value differs, redacted"));
    // no cap text when the new snapshot fits
    let r2 = WRig::open(WBehavior::default(), &cfg());
    r2.review();
    assert!(!has(&r2, "removed first"));
}

#[test]
fn a_progress_run_shows_the_steps_and_paths_and_cancel_stays_in_the_sheet() {
    let d = Arc::new(ManualRunner::default());
    let r = WRig::open_with(
        WBehavior {
            apply: ApplyMode::Fails,
            ..Default::default()
        },
        &cfg(),
        d.clone(),
        true,
    );
    d.run_all();
    h::settle();
    r.nav().set_read_only(false); // the held settings reply has arrived: Standard mode again
    r.go(Route::Inventory);
    d.run_all();
    r.actions().invoke_open_node(1);
    d.run_all();
    h::settle();
    r.actions().invoke_plan_from_detail();
    r.actions().invoke_build_plan(0, 4, 3);
    d.run_all();
    h::settle();
    r.actions().invoke_open_review();
    h::settle();
    r.acknowledge_all();
    h::press(&r.ui, "Apply to 2 file(s)");
    // the service ran, its reply is still on the way: the UI is Running and the timer draws the events
    assert_eq!(r.phase(), ApplyPhase::Running);
    h::settle();
    let steps: Vec<i32> = r
        .store()
        .get_review_steps()
        .iter()
        .map(|s| s.state)
        .collect();
    assert_eq!(
        steps,
        vec![2, 2, 1, 0, 0],
        "recheck and snapshot done, write in progress"
    );
    let paths: Vec<String> = r
        .store()
        .get_apply_paths()
        .iter()
        .map(|p| p.state.to_string())
        .collect();
    assert_eq!(paths, vec!["Written", "Written"]);
    let p = r.store().get_apply_progress();
    assert!(p > 0.0 && p < 1.0, "progress {p}");
    assert!(has(
        &r,
        "Something failed. Every written file is being restored from the snapshot."
    ));
    assert!(has(
        &r,
        "In progress: Write each file through a temporary file and an atomic replace."
    ));
    // Cancel while running asks the service to stop and does not close the sheet
    h::press_in_sheet(&r.ui, "Cancel");
    assert!(r.sheet_open());
    assert_eq!(r.phase(), ApplyPhase::Running);
    d.run_all();
    h::settle();
    assert_eq!(r.phase(), ApplyPhase::Failed);
    assert!(has(&r, "A file could not be written"));
    assert!(has(&r, "AMS-ENG-011"));
    assert!(has(
        &r,
        "Every written file was restored from the snapshot."
    ));
    // Close drops the plan and the sheet
    h::press_in_sheet(&r.ui, "Close");
    assert!(!r.sheet_open());
    assert!(!r.store().get_has_review());
}

#[test]
fn a_finished_apply_marks_every_step_done_and_offers_close() {
    let r = WRig::open(WBehavior::default(), &cfg());
    r.review();
    r.acknowledge_all();
    h::press(&r.ui, "Apply to 2 file(s)");
    assert_eq!(r.phase(), ApplyPhase::Done);
    let steps: Vec<i32> = r
        .store()
        .get_review_steps()
        .iter()
        .map(|s| s.state)
        .collect();
    assert_eq!(steps, vec![2; 5]);
    assert_eq!(r.store().get_apply_progress(), 1.0);
    assert!(h::find(&r.ui, "Close").is_some());
    assert!(
        h::find(&r.ui, "Apply to 2 file(s)").is_none_or(|e| e.computed_opacity() < 0.01
            || e.size().width < 1.0
            || e.accessible_enabled() != Some(true))
    );
    h::press(&r.ui, "Close");
    assert!(!r.sheet_open());
    assert!(!r.store().get_has_review());
    // the history was reloaded after the run (the durable outcome lives in Activity)
    assert!(r.w.called("history") >= 1);
}

#[test]
fn a_changed_file_makes_the_plan_invalid_and_a_rescan_starts_over() {
    // at apply time
    let r = WRig::open(
        WBehavior {
            apply: ApplyMode::External,
            ..Default::default()
        },
        &cfg(),
    );
    r.review();
    r.acknowledge_all();
    h::press(&r.ui, "Apply to 2 file(s)");
    assert_eq!(r.phase(), ApplyPhase::Conflict);
    assert!(has(&r, "A file changed after this plan was made"));
    assert!(has(
        &r,
        "Nothing was written. Rescan the target and review a new plan."
    ));
    assert_eq!(r.state_of(Route::Plan), PageState::Conflict);
    assert_eq!(r.state_of(Route::Compare), PageState::Conflict);
    let scans = r
        .svc
        .calls
        .lock()
        .unwrap()
        .iter()
        .filter(|c| *c == "scan")
        .count();
    h::press_in_sheet(&r.ui, "Rescan and compare");
    assert!(!r.sheet_open());
    assert!(!r.store().get_has_review(), "the invalid plan is gone");
    assert_eq!(r.state_of(Route::Plan), PageState::Ready);
    assert_eq!(r.state_of(Route::Compare), PageState::Empty);
    assert_eq!(
        r.svc
            .calls
            .lock()
            .unwrap()
            .iter()
            .filter(|c| *c == "scan")
            .count(),
        scans + 1,
        "Rescan and compare asks the read service to scan"
    );
    // while the plan is built
    let r = WRig::open(
        WBehavior {
            plan_error: Some("AMS-ENG-005"),
            ..Default::default()
        },
        &cfg(),
    );
    r.plan_page();
    r.actions().invoke_build_plan(0, 4, 3);
    h::settle();
    assert_eq!(r.state_of(Route::Plan), PageState::Conflict);
    assert!(h::find_prefix(&r.ui, "Changed after this plan was made").is_some());
    h::press(&r.ui, "Rescan and compare");
    assert_eq!(r.state_of(Route::Plan), PageState::Ready);
}

#[test]
fn a_plan_error_shows_the_four_part_panel_and_retry_returns_to_the_page() {
    let r = WRig::open(
        WBehavior {
            plan_error: Some("AMS-ENG-006"),
            ..Default::default()
        },
        &cfg(),
    );
    r.plan_page();
    r.actions().invoke_build_plan(0, 4, 3);
    h::settle();
    assert_eq!(r.state_of(Route::Plan), PageState::Error);
    let label = h::find_prefix(&r.ui, "The plan could not be built")
        .and_then(|e| e.accessible_label())
        .expect("error panel");
    for part in [
        "Nothing was written.",
        "Rescan the target, then review a new plan.",
        "AMS-ENG-006",
    ] {
        assert!(label.contains(part), "{part:?} in {label}");
    }
    h::press(&r.ui, "Retry");
    assert_eq!(r.state_of(Route::Plan), PageState::Ready);
}

#[test]
fn recovery_and_partial_recovery_are_told_in_words() {
    for (mode, title, next) in [
        (
            ApplyMode::Recovered,
            "The change did not complete and every file was restored",
            "Nothing was changed. Review a new plan when you are ready.",
        ),
        (
            ApplyMode::PartialRecovery,
            "The change did not complete and some files could not be restored",
            "Open Activity and choose Recover on this operation.",
        ),
    ] {
        let r = WRig::open(
            WBehavior {
                apply: mode,
                ..Default::default()
            },
            &cfg(),
        );
        r.review();
        r.acknowledge_all();
        h::press(&r.ui, "Apply to 2 file(s)");
        assert_eq!(r.phase(), ApplyPhase::Failed, "{mode:?}");
        assert!(has(&r, title), "{mode:?}: {title}");
        assert!(has(&r, next), "{mode:?}: {next}");
        let states: Vec<String> = r
            .store()
            .get_apply_paths()
            .iter()
            .map(|p| p.state.to_string())
            .collect();
        let want = if mode == ApplyMode::Recovered {
            "Restored from the snapshot"
        } else {
            "Could not be restored"
        };
        assert!(states.iter().all(|s| s == want), "{mode:?}: {states:?}");
    }
    // reapplying an applied plan changes nothing (TST-36)
    let r = WRig::open(
        WBehavior {
            apply: ApplyMode::NoChange,
            ..Default::default()
        },
        &cfg(),
    );
    r.review();
    r.acknowledge_all();
    h::press(&r.ui, "Apply to 2 file(s)");
    assert_eq!(r.phase(), ApplyPhase::Done);
    assert!(has(&r, "Nothing changed"));
}

#[test]
fn activity_lists_operations_and_recovers_an_interrupted_one_after_a_confirmation() {
    let r = WRig::open(WBehavior::default(), &cfg());
    r.go(Route::Activity);
    assert_eq!(r.state_of(Route::Activity), PageState::Ready);
    assert_eq!(r.store().get_recovery_count(), 1);
    assert!(h::find_prefix(&r.ui, "An operation needs recovery").is_some());
    assert!(has(&r, "Recovery required"));
    assert!(has(&r, "Result code AMS-ENG-016. Recovery attempts: 1."));
    assert!(has(&r, "Succeeded") && has(&r, "Failed"));
    // the recovery action sits on the row that needs it, and only there
    assert!(h::find(&r.ui, "Recover: Disable local-tool in Codex").is_some());
    assert!(h::find_prefix(&r.ui, "Recover: Add primary-alias").is_none());
    h::press(&r.ui, "Recover: Disable local-tool in Codex");
    h::settle();
    assert_eq!(r.state_of(Route::Activity), PageState::Confirm);
    assert_eq!(
        r.w.called("recover"),
        0,
        "nothing runs before the confirmation"
    );
    assert_eq!(h::focus_label(&r.ui), "Cancel");
    h::press(&r.ui, "Cancel");
    assert_eq!(r.state_of(Route::Activity), PageState::Ready);
    h::press(&r.ui, "Recover: Disable local-tool in Codex");
    h::press(&r.ui, "Recover");
    assert_eq!(r.w.called("recover"), 1);
    assert_eq!(r.state_of(Route::Activity), PageState::Ready);
    assert_eq!(r.store().get_recovery_count(), 0);
    assert!(has(
        &r,
        "Every written file was restored from the snapshot and verified."
    ));
    assert!(h::find_prefix(&r.ui, "An operation needs recovery").is_none());
    // a failed history read is the four-part panel
    let r = WRig::open(
        WBehavior {
            history_error: true,
            ..Default::default()
        },
        &cfg(),
    );
    r.go(Route::Activity);
    assert_eq!(r.state_of(Route::Activity), PageState::Error);
}

#[test]
fn restore_previews_the_snapshot_and_runs_through_the_same_sheet() {
    let r = WRig::open(
        WBehavior {
            restore_changed: true,
            ..Default::default()
        },
        &cfg(),
    );
    r.go(Route::Activity);
    h::press(&r.ui, "Restore: Add primary-alias to Kiro and Kilo");
    assert_eq!(r.nav().get_route(), Route::Restore);
    assert_eq!(r.state_of(Route::Restore), PageState::Ready);
    assert_eq!(r.store().get_review_kind(), 2);
    assert!(
        h::find_prefix(
            &r.ui,
            "Restore: Add primary-alias to Kiro and Kilo, heading"
        )
        .is_some()
    );
    // fingerprints, snapshot, the external change warning
    assert!(has(&r, "1f3c0a99e2b1 before, 8be1c2d7f410 after"));
    assert!(has(&r, "$AMS_DATA/snapshots"));
    assert!(has(
        &r,
        "A target changed after this operation. Restoring overwrites that change."
    ));
    h::press(&r.ui, "Review and restore");
    assert!(r.sheet_open());
    assert!(has(&r, "Review before restoring"));
    // the changed-file warning needs its own acknowledgement
    assert_eq!(enabled(&r, "Restore snapshot"), Some(false));
    assert_eq!(
        r.store().get_ack_pending(),
        2,
        "the loss and the overwritten change"
    );
    r.acknowledge_all();
    assert_eq!(enabled(&r, "Restore snapshot"), Some(true));
    h::press_in_sheet(&r.ui, "Restore snapshot");
    assert_eq!(r.phase(), ApplyPhase::Done);
    assert_eq!(r.w.called("restore"), 1);
    assert_eq!(r.w.called("apply"), 0, "a restore never goes through apply");
    assert!(has(&r, "Snapshot restored and verified"));
    h::press_in_sheet(&r.ui, "Close");
    assert_eq!(
        r.nav().get_route(),
        Route::Activity,
        "a finished restore returns to Activity"
    );
    // a restore that meets a changed file is a conflict
    let r = WRig::open(
        WBehavior {
            plan_error: Some("AMS-ENG-005"),
            ..Default::default()
        },
        &cfg(),
    );
    r.go(Route::Activity);
    h::press(&r.ui, "Restore: Add primary-alias to Kiro and Kilo");
    assert_eq!(r.state_of(Route::Restore), PageState::Conflict);
}

#[test]
fn raw_config_builds_a_raw_edit_plan_and_opens_the_same_review() {
    let r = WRig::open(WBehavior::default(), &cfg());
    r.go(Route::Inventory);
    r.actions().invoke_open_node(1);
    r.actions().invoke_open_raw();
    h::settle();
    assert_eq!(r.nav().get_route(), Route::Raw);
    h::press(&r.ui, "Edit as Raw Config");
    assert_eq!(r.nav().get_route(), Route::RawConfig);
    assert_eq!(r.state_of(Route::RawConfig), PageState::Ready);
    // the editor starts from the redacted text, never the value
    let text = r.store().get_rawedit_text().to_string();
    assert!(text.contains("Redacted value") && !text.contains(super::fake::PLANTED));
    r.store().set_rawedit_text(
        "[mcp_servers.primary-alias]\nurl = \"https://edited.example.invalid/mcp\"\n".into(),
    );
    h::press(&r.ui, "Review the change");
    match r.w.last_request.lock().unwrap().clone() {
        Some(WritePlanRequest::RawEdit { text, .. }) => {
            assert!(
                text.contains("edited.example.invalid"),
                "the typed text is the request"
            );
        }
        other => panic!("{other:?}"),
    }
    assert!(r.sheet_open(), "the review opens by itself");
    assert_eq!(r.store().get_review_kind(), 1);
    assert!(has(&r, "Raw Config edit"));
    r.acknowledge_all();
    h::press(&r.ui, "Apply to 2 file(s)");
    assert_eq!(r.phase(), ApplyPhase::Done);
    // closing returns focus to the button that built the plan
    h::press_in_sheet(&r.ui, "Close");
    h::settle();
    assert_eq!(h::focus_label(&r.ui), "Review the change");
}

#[test]
fn raw_config_that_the_service_refuses_keeps_the_typed_text() {
    let r = WRig::open(
        WBehavior {
            plan_error: Some("AMS-ENG-021"),
            ..Default::default()
        },
        &cfg(),
    );
    r.go(Route::Inventory);
    r.actions().invoke_open_node(1);
    r.actions().invoke_open_raw();
    r.actions().invoke_open_raw_config();
    h::settle();
    r.store().set_rawedit_text("not valid".into());
    h::press(&r.ui, "Review the change");
    assert_eq!(r.state_of(Route::RawConfig), PageState::Error);
    assert!(!r.sheet_open());
    h::press(&r.ui, "Retry");
    assert_eq!(r.state_of(Route::RawConfig), PageState::Ready);
    assert_eq!(
        r.store().get_rawedit_text(),
        "not valid",
        "the text is kept"
    );
}

#[test]
fn an_instruction_item_offers_no_plan_and_no_raw_config() {
    let r = WRig::open(WBehavior::default(), &cfg());
    r.store().set_inv_kind(2);
    r.actions().invoke_inventory_kind_changed(2);
    r.go(Route::Inventory);
    h::settle();
    r.actions().invoke_open_node(1);
    h::settle();
    assert!(r.store().get_detail_shown());
    assert!(h::find(&r.ui, "Plan a change").is_none());
    assert!(h::find(&r.ui, "Edit as Raw Config").is_none());
    r.actions().invoke_open_raw();
    h::settle();
    assert!(
        h::find(&r.ui, "Edit as Raw Config").is_none(),
        "instruction sources are never raw-writable"
    );
}

#[test]
fn the_sheet_kind_after_an_unsupported_open_is_none() {
    // opening the review with no plan on screen does nothing
    let r = WRig::open(WBehavior::default(), &cfg());
    r.actions().invoke_open_review();
    h::settle();
    assert_eq!(r.nav().get_sheet(), SheetKind::None);
}
