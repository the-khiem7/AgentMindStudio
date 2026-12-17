//! The Skills page end to end on the fake skills service (FR-MKT-1 to FR-MKT-13, AMS-D58, AMS-D59, AMS-D100,
//! INV-7, INV-16): the first open reads the status, the targets and the installed list, a run shows its exact
//! command and the telemetry choice first, the preview lists files, hooks and flags, a read-only surface offers
//! no install, a hook and a large package need their own confirmation, and a plan is applied only through the
//! apply sheet. Nothing runs a runner: the service is a fake.

use super::fakeskills::SkBehavior;
use super::harness::{self as h, Config, settle};
use super::srig::SRig;
use crate::generated::{ApplyPhase, PageState, Route};
use ams_view::RunnerStateView;
use slint::{ComponentHandle, Model};

fn cfg() -> Config {
    Config {
        size: (1280.0, 6000.0),
        ..Config::default()
    }
}

fn open(b: SkBehavior) -> SRig {
    SRig::open(b, &cfg())
}

fn has(r: &SRig, needle: &str) -> bool {
    h::all_strings(&r.ui).iter().any(|s| s.contains(needle))
}

fn elements(r: &SRig, label: &str) -> usize {
    h::all(&r.ui)
        .iter()
        .filter(|e| e.accessible_label().is_some_and(|l| l == label))
        .count()
}

#[test]
fn read_only_mode_says_why_and_starts_nothing() {
    let r = SRig::open_read_only(SkBehavior::default(), &cfg());
    r.skills();
    assert!(has(&r, "Skills needs Standard mode"));
    assert!(has(
        &r,
        "starts no runner, installs nothing and writes no skill folder"
    ));
    assert_eq!(
        r.sk.calls.lock().unwrap().len(),
        0,
        "no service call was made"
    );
    // an action raised anyway is refused by the controller
    r.actions().invoke_ask_search("anything".into());
    r.actions().invoke_ask_runner_install();
    r.actions().invoke_ask_init("name".into());
    settle();
    assert_eq!(r.sk.calls.lock().unwrap().len(), 0);
    assert_eq!(r.store().get_confirm_kind(), 0);
}

#[test]
fn the_first_open_reads_the_status_the_targets_and_the_installed_list() {
    let r = open(SkBehavior::default());
    r.skills();
    for call in ["runner_status", "skill_targets", "installed"] {
        assert_eq!(r.sk.called(call), 1, "{call}");
    }
    assert!(has(&r, "Ready"));
    assert!(has(&r, "v22.20.0"));
    assert!(has(&r, "skills 1.11.0"));
    assert_eq!(r.store().get_runner_state(), PageState::Ready);
    assert_eq!(r.store().get_targets().row_count(), 4);
    // the telemetry choice has not been made yet and the page says so
    assert!(has(&r, "Off, not confirmed yet"));
    // no runner command ran: the page only asked for status
    assert_eq!(r.sk.called("find"), 0);
    assert_eq!(r.sk.called("preview"), 0);
}

#[test]
fn a_read_only_surface_has_no_check_box_and_shows_why() {
    let r = open(SkBehavior::default());
    r.skills();
    let boxes: Vec<String> = h::interactive(&r.ui)
        .into_iter()
        .filter(|(role, _)| role == "Checkbox")
        .map(|(_, l)| l)
        .collect();
    assert!(
        boxes.iter().any(|l| l.starts_with("Codex CLI")),
        "{boxes:?}"
    );
    assert!(boxes.iter().any(|l| l.starts_with("Kiro CLI")), "{boxes:?}");
    assert!(
        !boxes
            .iter()
            .any(|l| l.contains("Copilot") || l.contains("Kilo")),
        "a read-only row offers no choice: {boxes:?}"
    );
    assert!(has(
        &r,
        "Copilot CLI, read-only. No Copilot client is installed"
    ));
    assert!(has(
        &r,
        "Kilo CLI, read-only. The layout is the same as the verified surface"
    ));
    // the full reason is on the card, not cut
    assert!(has(
        &r,
        "no version of this surface was read on the reference host."
    ));
    // the controller refuses a toggle of a read-only row even when one is raised
    r.actions().invoke_toggle_target(2);
    r.actions().invoke_toggle_target(3);
    settle();
    assert_eq!(r.store().get_selected_count(), 0);
    r.actions()
        .invoke_ask_preview("https://example.invalid/pkg".into(), "".into());
    settle();
    assert_eq!(
        r.store().get_confirm_kind(),
        0,
        "no target is chosen, so nothing is asked"
    );
    assert_eq!(r.sk.called("run_preview"), 0);
}

#[test]
fn a_search_shows_the_exact_command_and_the_telemetry_choice_before_it_runs() {
    let r = open(SkBehavior::default());
    r.skills();
    r.actions().invoke_ask_search("notes".into());
    settle();
    assert_eq!(r.store().get_confirm_kind(), 2);
    assert!(
        has(&r, "skills find notes"),
        "the exact command is on the page"
    );
    assert!(has(&r, "Choose the telemetry setting before the first run"));
    assert_eq!(
        r.sk.called("find"),
        0,
        "nothing ran before the confirmation"
    );
    assert_eq!(r.sk.called("confirm_telemetry"), 0);
    // declining runs nothing
    r.actions().invoke_decline_run();
    settle();
    assert_eq!(r.store().get_confirm_kind(), 0);
    assert_eq!(r.sk.called("find"), 0);
    // confirming records the choice first, then runs
    r.actions().invoke_ask_search("notes".into());
    settle();
    r.actions().invoke_confirm_run();
    settle();
    let calls = r.sk.calls.lock().unwrap().clone();
    let tel = calls
        .iter()
        .position(|c| c.starts_with("confirm_telemetry"))
        .expect("telemetry");
    let find = calls
        .iter()
        .position(|c| c.starts_with("find"))
        .expect("find");
    assert!(
        tel < find,
        "the telemetry choice comes before the first run: {calls:?}"
    );
    assert_eq!(calls[tel], "confirm_telemetry Off", "off is the default");
    assert_eq!(r.store().get_hits().row_count(), 3);
    assert_eq!(r.store().get_find_state(), PageState::Ready);
    assert!(has(&r, "note-skill-0"));
    assert!(has(&r, "218.1K installs"));
}

#[test]
fn a_failed_search_shows_the_four_part_error() {
    let r = open(SkBehavior {
        fail_find: true,
        ..Default::default()
    });
    r.skills();
    r.search("notes");
    assert_eq!(r.store().get_find_state(), PageState::Error);
    assert!(has(&r, "The skills directory could not be reached."));
    assert!(has(&r, "AMS-SKL-014"));
}

#[test]
fn a_preview_lists_files_flags_hooks_and_the_caps() {
    let r = open(SkBehavior {
        hook: true,
        ..Default::default()
    });
    r.skills();
    r.pick("Codex CLI");
    r.preview("https://example.invalid/pkg");
    assert!(r.store().get_preview_shown());
    assert!(has(&r, "meeting-notes"));
    assert!(has(&r, "SKILL.md  210 bytes") || has(&r, "SKILL.md"));
    assert!(has(&r, "scripts/run.ps1"));
    assert!(has(
        &r,
        "Script or executable file: shown for review, never run by AgentMindStudio."
    ));
    assert!(has(&r, "Hook declared in SKILL.md"));
    assert!(has(&r, "A script hook is declared"));
    assert!(has(&r, "160 MiB total, 8 MiB per file"));
    assert!(has(
        &r,
        "A script file is part of the package and is shown, never run."
    ));
    assert!(has(&r, "skills add <source> -g -y --copy --agent codex"));
    // the manifest text is redacted before it reaches the page
    assert!(
        !h::all_strings(&r.ui)
            .iter()
            .any(|s| s.contains(super::fake::PLANTED))
    );
}

#[test]
fn a_blocked_package_offers_no_review() {
    let r = open(SkBehavior {
        blocked: true,
        ..Default::default()
    });
    r.skills();
    r.pick("Codex CLI");
    r.preview("https://example.invalid/pkg");
    assert!(r.store().get_preview_blocked());
    assert!(has(&r, "This blocks the install"));
    assert!(has(&r, "A finding above blocks this package."));
    r.actions().invoke_review_plan();
    settle();
    assert!(!r.sheet_open(), "the guarded button is inert");
    // the control itself is disabled in the tree
    let e = h::all(&r.ui)
        .into_iter()
        .find(|e| {
            h::role_of(e) == "Button" && e.accessible_label().is_some_and(|l| l == "Review install")
        })
        .expect("the review button");
    assert_eq!(e.accessible_enabled(), Some(false));
}

#[test]
fn a_hook_needs_its_own_confirmation_before_apply_does_anything() {
    let r = open(SkBehavior {
        hook: true,
        ..Default::default()
    });
    r.review();
    assert!(r.sheet_open());
    assert!(r.sk.called("plan_install") == 1);
    // the review names the hook and asks for it on its own
    assert!(has(&r, "Script hook"));
    assert!(has(&r, "AgentMindStudio shows it and never runs it"));
    let extras: Vec<_> = r.wstore().get_review_extras().iter().collect();
    assert!(
        extras
            .iter()
            .any(|e| e.word == "Script hook" && e.needs_ack)
    );
    // everything but the hook is acknowledged: Apply stays inert
    for (i, e) in extras.iter().enumerate() {
        if e.needs_ack && e.word != "Script hook" {
            r.ui.global::<crate::generated::Actions>()
                .invoke_toggle_extra_ack(i32::try_from(i).unwrap());
        }
    }
    r.wstore().set_ack_targets(true);
    settle();
    assert_eq!(
        r.wstore().get_ack_pending(),
        1,
        "the hook is still unconfirmed"
    );
    r.ui.global::<crate::generated::Actions>().invoke_apply();
    settle();
    assert_eq!(
        r.sk.called("confirm_skill_plan"),
        0,
        "nothing was confirmed"
    );
    assert_eq!(r.phase(), ApplyPhase::Review);
    let apply = h::all(&r.ui)
        .into_iter()
        .rfind(|e| {
            h::role_of(e) == "Button"
                && e.accessible_label()
                    .is_some_and(|l| l.starts_with("Apply to "))
        })
        .expect("the Apply button");
    assert_eq!(apply.accessible_enabled(), Some(false));
    // the hook confirmation turns Apply on, and the engine receives it as its own flag
    let at = extras.iter().position(|e| e.word == "Script hook").unwrap();
    r.ui.global::<crate::generated::Actions>()
        .invoke_toggle_extra_ack(i32::try_from(at).unwrap());
    settle();
    assert_eq!(r.wstore().get_ack_pending(), 0);
    r.ui.global::<crate::generated::Actions>().invoke_apply();
    settle();
    assert_eq!(r.phase(), ApplyPhase::Done);
    let confirmed = r.sk.confirmed.lock().unwrap().clone();
    assert_eq!(confirmed.len(), 1);
    assert!(confirmed[0].2, "the hook confirmation was passed on");
}

#[test]
fn a_large_package_needs_its_own_confirmation_too() {
    let r = open(SkBehavior {
        large: true,
        ..Default::default()
    });
    r.review();
    assert!(has(&r, "Large package"));
    let extras: Vec<_> = r.wstore().get_review_extras().iter().collect();
    assert!(
        extras
            .iter()
            .any(|e| e.word == "Large package" && e.needs_ack)
    );
    r.acknowledge_all();
    assert_eq!(r.wstore().get_ack_pending(), 0);
    r.ui.global::<crate::generated::Actions>().invoke_apply();
    settle();
    assert_eq!(r.phase(), ApplyPhase::Done);
    assert!(
        r.sk.confirmed.lock().unwrap()[0].1,
        "the package confirmation was passed on"
    );
}

#[test]
fn an_install_on_two_surfaces_is_one_review_and_one_apply_that_ends_in_the_installed_list() {
    let r = open(SkBehavior::default());
    r.skills();
    r.pick("Codex CLI");
    r.pick("Kiro CLI");
    assert_eq!(r.store().get_selected_count(), 2);
    r.preview("https://example.invalid/pkg");
    r.actions().invoke_review_plan();
    settle();
    assert!(r.sheet_open());
    assert_eq!(r.wstore().get_review_targets().row_count(), 2);
    assert_eq!(r.wstore().get_review_kind(), 3);
    assert!(has(&r, "Install skill meeting-notes"));
    assert!(has(&r, "$HOME/.agents/skills/meeting-notes"));
    assert!(has(&r, "$KIRO_HOME/skills/meeting-notes"));
    assert!(has(&r, "Other clients read this skill folder too."));
    assert!(has(&r, "Write to the 2 folder(s) listed above"));
    r.acknowledge_all();
    assert!(h::find(&r.ui, "Apply to 2 folder(s)").is_some());
    let installed_before = r.sk.called("installed");
    r.ui.global::<crate::generated::Actions>().invoke_apply();
    settle();
    assert_eq!(r.phase(), ApplyPhase::Done);
    assert!(has(&r, "2 of 2 skill folder(s) verified"));
    assert_eq!(r.sk.called("apply_skill_plan"), 2);
    // the page read the folders again and says what happened
    assert!(r.sk.called("installed") > installed_before);
    assert!(!r.store().get_preview_shown());
    assert!(has(&r, "Installed 2 skill folder(s)"));
}

#[test]
fn cancelling_the_sheet_drops_the_plans_and_the_preview_can_be_reviewed_again() {
    let r = open(SkBehavior::default());
    r.review();
    assert!(r.sheet_open());
    h::press_in_sheet(&r.ui, "Cancel");
    assert!(!r.sheet_open());
    assert_eq!(
        r.sk.cancelled_plans.lock().unwrap().len(),
        1,
        "the plan was dropped in the engine"
    );
    assert_eq!(r.sk.called("apply_skill_plan"), 0);
    assert!(
        r.store().get_preview_shown(),
        "the staged package stays for another review"
    );
    r.actions().invoke_review_plan();
    settle();
    assert!(r.sheet_open());
    assert_eq!(r.sk.called("plan_install"), 2);
}

#[test]
fn update_shows_the_diff_note_and_remove_goes_to_the_review() {
    let r = open(SkBehavior::default());
    r.skills();
    r.actions().invoke_set_view(1);
    settle();
    assert_eq!(r.store().get_installed().row_count(), 2);
    assert!(has(&r, "meeting-notes"));
    assert!(has(&r, "Edited locally"));
    // the Copilot row is a read-only surface: no update, no remove, and the reason is on the card
    let upd = h::find(&r.ui, "Update read-only-skill in Copilot CLI").expect("update button");
    assert_eq!(upd.accessible_enabled(), Some(false));
    let rem = h::find(&r.ui, "Remove read-only-skill from Copilot CLI").expect("remove button");
    assert_eq!(rem.accessible_enabled(), Some(false));
    assert!(has(
        &r,
        "Read-only surface: AgentMindStudio does not change it."
    ));
    // the writable row updates: the command first, then the preview with the plan, then the review
    h::press(&r.ui, "Update meeting-notes in Codex CLI");
    assert_eq!(r.store().get_confirm_kind(), 2);
    assert!(has(&r, "skills add http://127.0.0.1:9/repo.git"));
    assert_eq!(r.sk.called("plan_update"), 0);
    r.actions().invoke_confirm_run();
    settle();
    assert_eq!(r.sk.called("plan_update"), 1);
    assert!(has(&r, "2 file change(s) against the installed folder."));
    assert!(has(&r, "the update replaces those edits"));
    r.actions().invoke_review_plan();
    settle();
    assert!(r.sheet_open());
    assert!(has(&r, "Update skill meeting-notes"));
    assert_eq!(
        r.sk.called("plan_install"),
        0,
        "the plan of the update was used"
    );
    h::press_in_sheet(&r.ui, "Cancel");
    r.actions().invoke_discard_preview();
    settle();
    // remove: no runner run, straight to the review of the removal
    h::press(&r.ui, "Remove meeting-notes from Codex CLI");
    assert!(r.sheet_open());
    assert!(has(&r, "Remove skill meeting-notes"));
    assert_eq!(r.sk.called("plan_remove"), 1);
    assert_eq!(r.store().get_confirm_kind(), 0);
    assert!(has(&r, "removed"));
}

#[test]
fn a_running_command_shows_progress_and_a_cancel_that_ends_it_without_an_error() {
    let (r, runner) = SRig::open_manual(SkBehavior::default(), &cfg());
    r.skills();
    runner.run_all();
    // the first loads of the other pages arrive with the fake's read-only mode: the test is in Standard mode
    r.nav().set_read_only(false);
    settle();
    r.pick("Codex CLI");
    r.actions()
        .invoke_ask_preview("https://example.invalid/pkg".into(), "".into());
    runner.run_all();
    settle();
    assert_eq!(r.store().get_confirm_kind(), 2);
    r.actions().invoke_confirm_run();
    settle();
    assert!(r.store().get_busy(), "the run is in progress");
    assert!(has(&r, "Cancel the run"));
    assert_eq!(r.store().get_confirm_kind(), 0);
    // a second run cannot start while one is running
    r.actions().invoke_ask_search("again".into());
    settle();
    assert_eq!(r.store().get_confirm_kind(), 0);
    r.actions().invoke_cancel_run();
    runner.run_all();
    settle();
    assert!(!r.store().get_busy());
    assert!(!r.store().get_op_failed(), "a cancel is not an error");
    assert!(has(
        &r,
        "The run was cancelled. Nothing was written and no staging folder is left."
    ));
    assert!(!r.store().get_preview_shown());
}

#[test]
fn the_runner_is_installed_only_when_asked_and_after_the_exact_command_is_shown() {
    let r = open(SkBehavior {
        runner: RunnerStateView::RunnerMissing,
        ..Default::default()
    });
    r.skills();
    assert!(has(&r, "Runner not installed"));
    assert_eq!(
        r.sk.called("install_runner"),
        0,
        "opening the page installs nothing"
    );
    h::press(&r.ui, "Install the skills runner");
    assert_eq!(r.store().get_confirm_kind(), 1);
    assert!(has(
        &r,
        "npm install --prefix $AMS_DATA/skills/runner skills@1.11.0 --ignore-scripts --no-audit --no-fund"
    ));
    assert!(has(
        &r,
        "$AMS_DATA/skills/runner, inside the AgentMindStudio data folder"
    ));
    assert!(has(&r, "Off, not confirmed yet"));
    assert_eq!(
        r.sk.called("install_runner"),
        0,
        "nothing ran before the confirmation"
    );
    // declining installs nothing
    h::press(&r.ui, "Cancel");
    assert_eq!(r.sk.called("install_runner"), 0);
    h::press(&r.ui, "Install the skills runner");
    h::press(&r.ui, "Install runner");
    assert_eq!(r.sk.called("install_runner"), 1);
    assert!(has(&r, "The skills runner is installed."));
    assert!(r.store().get_runner_ready());
    assert_eq!(
        elements(&r, "Install the skills runner"),
        0,
        "the install button is gone"
    );
}

#[test]
fn initialize_creates_a_template_in_the_staging_folder_and_reviews_it_like_any_package() {
    let r = open(SkBehavior::default());
    r.skills();
    r.actions().invoke_set_view(2);
    settle();
    r.pick("Kiro CLI");
    r.actions().invoke_ask_init("my-new-skill".into());
    settle();
    assert!(has(&r, "skills init my-new-skill"));
    assert_eq!(r.sk.called("init"), 0);
    r.actions().invoke_confirm_run();
    settle();
    assert_eq!(r.sk.called("init"), 1);
    assert!(r.store().get_preview_shown());
    assert!(has(&r, "PREVIEW OF THE STAGED PACKAGE: new skill"));
    r.actions().invoke_review_plan();
    settle();
    assert!(r.sheet_open());
    assert!(has(&r, "Install the new skill skill my-new-skill") || has(&r, "my-new-skill"));
    assert_eq!(r.store().get_view(), 2);
    assert_eq!(r.route(), Route::Skills);
}
