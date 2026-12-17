#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::print_stdout
)]
//! The wiring of the skills engine into the application (FR-MKT-1, AMS-D91, AMS-D100, INV-7, INV-16): the
//! first launch is read-only and installs nothing, the engine exists only in Standard mode, the targets
//! are the skill rows of the shipped adapters and only the verified ones are writable, and the runner
//! install shows its exact command and the telemetry state first. Everything runs on a sandbox profile
//! under `%TEMP%`; the runner is never installed here.
mod common;

use ams_app::app::WriteHooks;
use ams_service_api::{CancelToken, SkillsService};
use ams_view::{Mode, TelemetryStateView};
use common::write::World;

fn shipped(tag: &str) -> World {
    World::shipped(tag, WriteHooks::default())
}

#[test]
fn the_first_launch_is_read_only_installs_nothing_and_every_skills_call_is_refused() {
    let w = shipped("skills-wiring-ro");
    let s = w.svc.skills_service();
    let c = CancelToken::default();
    for code in [
        s.runner_status().err().map(|e| e.code),
        s.skill_targets().err().map(|e| e.code),
        s.installed().err().map(|e| e.code),
        s.runner_install_preview().err().map(|e| e.code),
        s.install_runner(&mut |_| {}).err().map(|e| e.code),
        s.find("anything", &c, &mut |_| {}).err().map(|e| e.code),
    ] {
        assert_eq!(code, Some("AMS-ENG-027"), "the read-only text");
    }
    assert!(
        !w.p.data.join("skills").exists(),
        "nothing was created in the data folder: no runner folder, no state file, no scratch"
    );
}

#[test]
fn a_switch_back_to_read_only_refuses_the_skills_calls_again() {
    let w = shipped("skills-wiring-back");
    w.standard();
    let s = w.svc.skills_service();
    assert!(s.skill_targets().is_ok());
    ams_service_api::Service::set_mode(&*w.svc, Mode::ReadOnly).unwrap();
    assert!(s.skill_targets().is_err());
    assert!(s.installed().is_err());
}

#[test]
fn only_the_verified_skill_rows_are_writable_and_every_other_one_says_why() {
    let w = shipped("skills-wiring-targets");
    w.standard();
    let t = w.svc.skills_service().skill_targets().unwrap();
    assert_eq!(
        t.len(),
        16,
        "every skill surface of the seven adapters is listed"
    );
    let writable: Vec<&str> = t
        .iter()
        .filter(|r| r.writable)
        .map(|r| r.label.as_str())
        .collect();
    assert_eq!(writable, ["Codex CLI", "Kiro CLI"]);
    for r in t.iter().filter(|r| !r.writable) {
        let note = r.note.as_ref().map(|n| n.as_str().len()).unwrap_or(0);
        assert!(note > 20, "{} gives its reason", r.label.as_str());
    }
    for r in &t {
        assert!(
            !r.root_display.as_str().contains(":\\"),
            "the root is a token: {}",
            r.root_display.as_str()
        );
    }
}

#[test]
fn the_runner_install_shows_the_exact_command_the_folder_and_the_telemetry_state_first() {
    let w = shipped("skills-wiring-preview");
    w.standard();
    let s = w.svc.skills_service();
    let p = s.runner_install_preview().unwrap();
    let c = p.command.as_str();
    assert_eq!(
        c,
        "npm install --prefix $AMS_DATA/skills/runner skills@1.11.0 --ignore-scripts --no-audit --no-fund"
    );
    assert_eq!(p.telemetry, TelemetryStateView::Off);
    assert!(p.needs_telemetry_choice, "the choice has not been made");
    assert!(!w.p.data.join("skills").join("runner").exists());
    // a runner run needs the telemetry choice first (INV-16)
    let e = s
        .find("anything", &CancelToken::default(), &mut |_| {})
        .unwrap_err();
    assert_eq!(e.code, "AMS-SKL-018", "telemetry is not confirmed");
    let st = s.confirm_telemetry(TelemetryStateView::Off).unwrap();
    assert!(st.telemetry_confirmed);
    assert!(!s.runner_install_preview().unwrap().needs_telemetry_choice);
}
