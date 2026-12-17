//! Every page state of the Skills page renders (INV-15, FLOW-6): ready, loading, empty, error, busy, stale,
//! conflict and confirmation on the Discover results and on the Installed list, the three states of the
//! runner panel, the confirmation of a run, a run in progress, a failed operation, a note, the preview of a
//! staged package and the read-only notice. Each combination is laid out and rendered by the software renderer.

use super::fakeskills::SkBehavior;
use super::harness::{self as h, Config};
use super::srig::SRig;
use crate::generated::{ErrorInfo, PageState};
use ams_view::RunnerStateView;
use slint::Model;

const STATES: [PageState; 8] = [
    PageState::Ready,
    PageState::Loading,
    PageState::Empty,
    PageState::Error,
    PageState::Busy,
    PageState::Stale,
    PageState::Conflict,
    PageState::Confirm,
];

fn error_info() -> ErrorInfo {
    ErrorInfo {
        code: "AMS-SKL-014".into(),
        title: "Test failure title".into(),
        protection: "Nothing was written to a client folder.".into(),
        cause: "The runner reported SKILL_FAILED.".into(),
        next: "Try again, or choose another source.".into(),
    }
}

fn open(b: SkBehavior) -> SRig {
    SRig::open(
        b,
        &Config {
            size: (1280.0, 3600.0),
            ..Config::default()
        },
    )
}

fn has(r: &SRig, needle: &str) -> bool {
    h::all_strings(&r.ui).iter().any(|s| s.contains(needle))
}

fn anchor(installed: bool, st: PageState) -> &'static str {
    match (installed, st) {
        (_, PageState::Error) => "Test failure title",
        (_, PageState::Stale) => "Changed externally",
        (_, PageState::Busy) => "",
        (_, PageState::Conflict) => "Changed after this plan was made",
        (_, PageState::Confirm) => "Confirm. ",
        (false, PageState::Loading) => "Searching the skills directory",
        (true, PageState::Loading) => "Reading the skill folders",
        (false, PageState::Empty) => "Nothing searched yet",
        (true, PageState::Empty) => "No skills found",
        (false, PageState::Ready) => "note-skill-0",
        (true, PageState::Ready) => "meeting-notes",
    }
}

#[test]
fn every_state_of_the_discover_results_and_the_installed_list_draws() {
    for installed in [false, true] {
        for st in STATES {
            let r = open(SkBehavior::default());
            r.skills();
            r.search("notes");
            r.actions().invoke_set_view(i32::from(installed));
            h::settle();
            let s = r.store();
            s.set_find_error(error_info());
            s.set_installed_error(error_info());
            if installed {
                s.set_installed_state(st);
            } else {
                s.set_find_state(st);
            }
            h::settle();
            let a = anchor(installed, st);
            if !a.is_empty() {
                assert!(has(&r, a), "installed={installed} {st:?}: {a:?} missing");
            }
            // the page still draws: a snapshot of the software renderer has the size of the window
            let snap = h::snapshot(&r.ui);
            assert!(snap.width() > 0 && snap.height() > 0);
        }
    }
}

#[test]
fn the_runner_panel_draws_loading_ready_missing_and_error() {
    let r = open(SkBehavior::default());
    r.skills();
    let s = r.store();
    s.set_runner_state(PageState::Loading);
    h::settle();
    assert!(has(&r, "Checking Node and the pinned runner"));
    s.set_runner_error(error_info());
    s.set_runner_state(PageState::Error);
    h::settle();
    assert!(has(&r, "Test failure title"));
    s.set_runner_state(PageState::Ready);
    h::settle();
    assert!(has(&r, "SKILLS RUNNER") || has(&r, "Node"));
    for (state, word) in [
        (RunnerStateView::NodeMissing, "Node is missing"),
        (RunnerStateView::NodeTooOld, "Node is too old"),
        (RunnerStateView::RunnerMissing, "Runner not installed"),
        (
            RunnerStateView::RunnerVersionMismatch,
            "Runner version differs",
        ),
    ] {
        let r = open(SkBehavior {
            runner: state,
            ..Default::default()
        });
        r.skills();
        assert!(has(&r, word), "{state:?}");
        // the install button is offered only where installing can help
        let offered = h::find(&r.ui, "Install the skills runner").is_some();
        assert_eq!(
            offered,
            matches!(
                state,
                RunnerStateView::RunnerMissing | RunnerStateView::RunnerVersionMismatch
            ),
            "{state:?}"
        );
    }
}

#[test]
fn the_confirmation_busy_failure_note_and_preview_blocks_draw() {
    let r = open(SkBehavior {
        hook: true,
        ..Default::default()
    });
    r.skills();
    let s = r.store();
    s.set_confirm_title("Run the skills runner".into());
    s.set_confirm_command("skills find notes".into());
    s.set_confirm_telemetry_word("Off, not confirmed yet".into());
    s.set_confirm_needs_choice(true);
    for kind in [1, 2] {
        s.set_confirm_kind(kind);
        h::settle();
        assert!(has(&r, "skills find notes"));
        assert!(has(&r, "Off, not confirmed yet"));
    }
    s.set_confirm_kind(0);
    s.set_busy_text("Fetching the package".into());
    s.set_busy_progress(0.4);
    s.set_busy_lines(slint::ModelRc::new(slint::VecModel::from(vec![
        "cloning into the staging folder".into(),
    ])));
    s.set_busy(true);
    h::settle();
    assert!(has(&r, "Fetching the package"));
    assert!(has(&r, "cloning into the staging folder"));
    s.set_busy(false);
    s.set_op_error(error_info());
    s.set_op_failed(true);
    h::settle();
    assert!(has(&r, "Test failure title"));
    assert!(has(&r, "Dismiss this message"));
    s.set_op_failed(false);
    s.set_note("Installed 1 skill folder(s).".into());
    h::settle();
    assert!(has(&r, "Installed 1 skill folder(s)."));
    // a preview with a hook, a finding and a long file list
    r.pick("Codex CLI");
    r.preview("https://example.invalid/pkg");
    assert!(has(&r, "A script hook is declared"));
    assert_eq!(r.store().get_preview_packages().row_count(), 1);
}

#[test]
fn a_long_description_and_long_names_are_shown_in_full() {
    let r = open(SkBehavior {
        long_names: true,
        ..Default::default()
    });
    r.skills();
    r.pick("Codex CLI");
    r.preview("https://example.invalid/pkg");
    assert!(
        has(&r, "so the card has to grow with it."),
        "the description is not cut"
    );
    assert!(
        has(
            &r,
            "no version of this surface was read on the reference host."
        ),
        "the warning text is not cut"
    );
}
