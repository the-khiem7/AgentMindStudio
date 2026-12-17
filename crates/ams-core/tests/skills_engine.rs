//! The skills service over the staged runner port and the folder engine, on in-memory fakes (FR-MKT-1 to
//! FR-MKT-13, AMS-D51, AMS-D59, AMS-D68, AMS-D99, AMS-D100): preview, plan, confirm and apply of an install,
//! an update and a remove; the telemetry choice before the first run; the hook confirmation; a blocked
//! package; a changed output shape on a zero exit; an install the runner did not track; cancellation; and
//! init. No process runs and no file is written.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::sync::Arc;

use ams_adapter_api::capability::{
    CapabilityRow, Confidence, Maturity, Reload, SkillLayout, SkillWriteDecl, Support, VersionRange,
};
use ams_adapter_api::error::AdapterError;
use ams_adapter_api::model::{
    AdapterDescriptor, AdapterId, ArtifactKind, Format, ObservationSet, ReadOutput, ScopeKind,
    SourceDecl, SourceId, SourceShape, SurfaceId,
};
use ams_adapter_api::{AdapterEntry, CONTRACT_VERSION, Reader};
use ams_core::engine::Engine;
use ams_core::folderfakes::FakeFolders;
use ams_core::folderports::ResolvedRoot;
use ams_core::mode::ModeSwitch;
use ams_core::ops::TargetPath;
use ams_core::plan::TargetRef;
use ams_core::skills::command::PIN;
use ams_core::skills::command::RunnerAgent;
use ams_core::skills::gate::{PackageTree, StagedProfile};
use ams_core::skills::port::{
    FakeFolderList, FakeRunner, MemoryState, RunEnd, RunOutput, SkillsState, Telemetry,
};
use ams_core::skills::service::{SkillTarget, SkillsEngine};
use ams_core::txfakes::Rig;
use ams_registry::Registry;
use ams_service_api::{CancelToken, SkillsService};
use ams_view::{
    InstallModeView, SkillOperationKind, SkillPreviewId, SkillRef, SkillScopeView,
    SkillSourceRequest, SkillTargetId, TelemetryStateView, WarningKind,
};

const ROOT: &str = r"C:\Users\test\.client\skills";

struct NoRead;
impl Reader for NoRead {
    fn read(&self, _: &ObservationSet) -> Result<ReadOutput, AdapterError> {
        Ok(ReadOutput::default())
    }
}

fn descriptor() -> AdapterDescriptor {
    let surface = SurfaceId("s1".into());
    let range = || VersionRange {
        min: "1.0.0".into(),
        max: "1.9.9".into(),
    };
    AdapterDescriptor {
        id: AdapterId("test".into()),
        harness: "test".into(),
        contract: CONTRACT_VERSION,
        surfaces: vec![surface.clone()],
        sources: vec![SourceDecl {
            id: SourceId("skills".into()),
            template: "$HOME/.client/skills".into(),
            format: Format::Markdown,
            consumers: vec![surface.clone()],
            scope: ScopeKind::User,
            shape: SourceShape::SkillRoot,
            suffix: None,
            label: None,
            deprecated: false,
            inside: None,
        }],
        rows: vec![CapabilityRow {
            surface: surface.clone(),
            artifact: ArtifactKind::Skill,
            scope: ScopeKind::User,
            source: SourceId("skills".into()),
            read: Support::Supported,
            read_confidence: Confidence::Verified,
            maturity: Maturity::Verified,
            reload: Reload::RestartClient,
            write: None,
            evidence: vec!["fixtures/test/skill".into()],
        }],
        detect: Vec::new(),
        skill_writes: vec![SkillWriteDecl {
            surface,
            source: SourceId("skills".into()),
            layout: SkillLayout::FolderWithManifest,
            manifest: "SKILL.md".into(),
            may_create: vec!["<name>/SKILL.md".into(), "<name>/**".into()],
            verified: true,
            verified_client_range: Some(range()),
            proof_tests: vec!["TST-41".into()],
            unverified_reason: None,
        }],
        mcp_facts: None,
    }
}

thread_local! {
    static DESC: std::cell::RefCell<Option<AdapterDescriptor>> = const { std::cell::RefCell::new(None) };
}

fn entry() -> AdapterEntry {
    AdapterEntry {
        descriptor: DESC.with(|c| c.borrow().clone()).expect("descriptor"),
        tokens: Vec::new(),
        reader: Some(Box::new(NoRead)),
        planner: None,
        applier: None,
    }
}

struct Fx {
    rig: Rig,
    runner: Arc<FakeRunner>,
    state: Arc<MemoryState>,
    list: Arc<FakeFolderList>,
    svc: SkillsEngine,
}

fn fx() -> Fx {
    DESC.with(|c| *c.borrow_mut() = Some(descriptor()));
    let registry = Arc::new(Registry::new(&[entry]).expect("registry"));
    let rig = Rig::new();
    let folders = Arc::new(FakeFolders::new(rig.disk.clone(), rig.spy.clone()));
    folders.declare_root(
        "test",
        ResolvedRoot {
            source: SourceId("skills".into()),
            root: TargetPath(ROOT.into()),
            display: "$HOME/.client/skills".into(),
            scope: ScopeKind::User,
            linked: false,
            exists: true,
            surfaces: vec![SurfaceId("s1".into())],
        },
    );
    let auth = ModeSwitch::grant_write_after_confirmation();
    let engine = Arc::new(
        Engine::new(registry.clone(), rig.ports(), &auth)
            .with_versions(Arc::new(ams_core::versions::StaticVersions::inside(
                &registry,
            )))
            .with_folders(folders.clone()),
    );
    let runner = Arc::new(FakeRunner::ready());
    let state = Arc::new(MemoryState::default());
    let list = Arc::new(FakeFolderList::default());
    let svc = SkillsEngine::new(
        engine,
        folders,
        runner.clone(),
        list.clone(),
        state.clone(),
        vec![SkillTarget {
            id: SkillTargetId(1),
            label: "Test client".into(),
            target: TargetRef {
                adapter: AdapterId("test".into()),
                surface: SurfaceId("s1".into()),
                source: SourceId("skills".into()),
            },
            agent: RunnerAgent::Codex,
            shared_root: false,
            note: None,
        }],
    );
    Fx {
        rig,
        runner,
        state,
        list,
        svc,
    }
}

fn skill_md(name: &str, extra: &str) -> Vec<u8> {
    format!("---\nname: {name}\ndescription: Synthetic skill.\n{extra}---\nbody\n").into_bytes()
}

fn staged(name: &str, extra_fm: &str) -> StagedProfile {
    let files = vec![
        (format!("{name}/SKILL.md"), skill_md(name, extra_fm)),
        (format!("{name}/references/style.md"), b"# Style\n".to_vec()),
    ];
    StagedProfile {
        top_level: vec![".agents".into()],
        allowed_top: vec![".agents".into(), ".kiro".into()],
        requested_roots: vec![(".agents/skills".into(), PackageTree::from_files(files))],
        other_roots_with_content: vec![],
        lock: Some(format!(
            r#"{{"version":3,"skills":{{"{name}":{{"source":"x"}}}}}}"#
        )),
        lock_required: true,
        outside_changed: vec![],
    }
}

fn add_json(name: &str) -> String {
    format!(
        r#"[{{"name":"{name}","status":"installed","source":"x","ref":null,"hash":"{}","path":"p","scope":"global","agents":["codex"],"mode":"copy","security":null}}]"#,
        "a".repeat(64)
    )
}

fn request(source: &str) -> SkillSourceRequest {
    SkillSourceRequest {
        source: source.into(),
        skill: None,
        targets: vec![SkillTargetId(1)],
        scope: SkillScopeView::User,
        mode: InstallModeView::Copy,
        allow_insecure_source: true,
    }
}

fn confirmed(f: &Fx) {
    f.svc.confirm_telemetry(TelemetryStateView::Off).unwrap();
}

fn run_install(f: &Fx, name: &str) -> ams_view::SkillApplyView {
    f.runner.push_output(FakeRunner::ok(&add_json(name)));
    f.runner.set_profile(staged(name, ""));
    let c = CancelToken::default();
    let view = f
        .svc
        .preview(&request(r"C:\src\pkg"), &c, &mut |_| {})
        .unwrap();
    assert!(!view.blocked);
    let plans = f.svc.plan_install(view.id).unwrap();
    assert_eq!(plans.len(), 1);
    let p = &plans[0];
    f.svc
        .confirm_skill_plan(
            p.plan,
            p.token,
            &p.required_acks,
            p.needs_package_confirmation,
            false,
        )
        .unwrap();
    f.svc.apply_skill_plan(p.plan, &c).unwrap()
}

#[test]
fn the_telemetry_choice_comes_before_the_first_run_and_the_default_is_off() {
    let f = fx();
    let st = f.svc.runner_status().unwrap();
    assert!(!st.telemetry_confirmed);
    assert_eq!(st.telemetry, TelemetryStateView::Off);
    let rp = f
        .svc
        .run_preview(SkillOperationKind::Preview, &request(r"C:\src\pkg"))
        .unwrap();
    assert!(rp.needs_telemetry_choice && rp.mutates_staging);
    assert_eq!(rp.telemetry, TelemetryStateView::Off);
    // no run before the choice
    let e = f
        .svc
        .preview(
            &request(r"C:\src\pkg"),
            &CancelToken::default(),
            &mut |_| {},
        )
        .unwrap_err();
    assert_eq!(e.code, "AMS-SKL-018");
    let e = f
        .svc
        .find("agent", &CancelToken::default(), &mut |_| {})
        .unwrap_err();
    assert_eq!(e.code, "AMS-SKL-018");
    assert!(
        f.runner.begun.lock().unwrap().is_empty(),
        "the runner was not started"
    );
    // after the choice the run uses it
    confirmed(&f);
    f.runner.push_output(FakeRunner::ok(&add_json("demo")));
    f.runner.set_profile(staged("demo", ""));
    f.svc
        .preview(
            &request(r"C:\src\pkg"),
            &CancelToken::default(),
            &mut |_| {},
        )
        .unwrap();
    assert_eq!(f.runner.begun.lock().unwrap()[0].1, Telemetry::Off);
    assert!(f.svc.runner_status().unwrap().telemetry_confirmed);
}

#[test]
fn the_exact_command_is_shown_and_it_is_copy_mode_for_the_chosen_agent_only() {
    let f = fx();
    confirmed(&f);
    let rp = f
        .svc
        .run_preview(
            SkillOperationKind::Preview,
            &request("https://example.com/r.git"),
        )
        .unwrap();
    let c = rp.command.as_str();
    assert!(
        c.starts_with("skills add https://example.com/r.git -g -y --json --copy --agent codex"),
        "{c}"
    );
    assert!(!rp.needs_telemetry_choice);
    // a link install is refused before any run
    let mut r = request("https://example.com/r.git");
    r.mode = InstallModeView::Link;
    assert_eq!(
        f.svc
            .run_preview(SkillOperationKind::Preview, &r)
            .unwrap_err()
            .code,
        "AMS-SKL-006"
    );
    assert_eq!(
        f.svc
            .preview(&r, &CancelToken::default(), &mut |_| {})
            .unwrap_err()
            .code,
        "AMS-SKL-006"
    );
    assert!(f.runner.commands().is_empty());
    // the deferred sources are refused
    for bad in [
        "git@github.com:o/r.git",
        "https://user:pw@example.com/r.git",
        "notion",
    ] {
        let e = f
            .svc
            .preview(&request(bad), &CancelToken::default(), &mut |_| {})
            .unwrap_err();
        assert_eq!(e.code, "AMS-SKL-005", "{bad}");
    }
}

#[test]
fn an_install_is_staged_gated_planned_confirmed_applied_and_recorded() {
    let f = fx();
    confirmed(&f);
    f.runner.push_output(FakeRunner::ok(&add_json("demo")));
    f.runner.set_profile(staged("demo", ""));
    let mut events = Vec::new();
    let view = f
        .svc
        .preview(&request(r"C:\src\pkg"), &CancelToken::default(), &mut |e| {
            events.push(e)
        })
        .unwrap();
    assert!(!view.blocked && view.skills.len() == 1 && view.findings.is_empty());
    assert_eq!(view.skills[0].files.len(), 2);
    assert!(view.command.as_str().contains("--copy"));
    assert!(view.caps.as_str().contains("160 MiB"));
    assert!(!events.is_empty());
    assert_eq!(
        f.runner.live_stages(),
        1,
        "the staging folder stays until the plan is applied or dropped"
    );
    // planning writes nothing
    assert!(f.rig.disk.files_under(&format!(r"{ROOT}\demo")).is_empty());
    let plans = f.svc.plan_install(view.id).unwrap();
    assert_eq!(plans[0].changes.len(), 2);
    assert!(f.rig.disk.files_under(&format!(r"{ROOT}\demo")).is_empty());
    let p = &plans[0];
    f.svc
        .confirm_skill_plan(
            p.plan,
            p.token,
            &p.required_acks,
            p.needs_package_confirmation,
            false,
        )
        .unwrap();
    let applied = f
        .svc
        .apply_skill_plan(p.plan, &CancelToken::default())
        .unwrap();
    assert_eq!(applied.files, 2);
    assert!(applied.rescanned);
    assert!(f.rig.disk.get(&format!(r"{ROOT}\demo\SKILL.md")).is_some());
    assert_eq!(
        f.runner.live_stages(),
        0,
        "the staging folder is gone after the apply"
    );
    // the Installed tab shows the folder with its source and version
    f.list
        .0
        .lock()
        .unwrap()
        .insert(ROOT.into(), vec![("demo".into(), false)]);
    let inst = f.svc.installed().unwrap();
    assert_eq!(inst.rows.len(), 1);
    let row = &inst.rows[0];
    assert_eq!(row.name.as_str(), "demo");
    assert!(row.source.as_ref().unwrap().as_str().starts_with("local "));
    assert!(row.version.is_some() && !row.edited_locally && !row.linked);
}

#[test]
fn a_script_hook_is_shown_and_needs_its_own_confirmation_and_is_never_run() {
    let f = fx();
    confirmed(&f);
    f.runner.push_output(FakeRunner::ok(&add_json("hooked")));
    f.runner
        .set_profile(staged("hooked", "hooks:\n  PreToolUse: run\n"));
    let view = f
        .svc
        .preview(
            &request(r"C:\src\pkg"),
            &CancelToken::default(),
            &mut |_| {},
        )
        .unwrap();
    assert!(!view.blocked && view.needs_hook_confirmation);
    assert_eq!(view.skills[0].hooks.len(), 1);
    assert!(
        view.skills[0].hooks[0]
            .content
            .as_str()
            .contains("PreToolUse")
    );
    let plans = f.svc.plan_install(view.id).unwrap();
    let p = &plans[0];
    assert!(p.needs_hook_confirmation);
    let e = f
        .svc
        .confirm_skill_plan(p.plan, p.token, &p.required_acks, false, false)
        .unwrap_err();
    assert_eq!(
        e.code, "AMS-SKL-017",
        "without the hook confirmation the plan cannot be confirmed"
    );
    f.svc
        .confirm_skill_plan(p.plan, p.token, &p.required_acks, false, true)
        .unwrap();
    f.svc
        .apply_skill_plan(p.plan, &CancelToken::default())
        .unwrap();
    // the runner was asked for `add` only: no command ran the hook
    assert!(f.runner.commands().iter().all(|c| c[0] == "add"));
}

#[test]
fn a_blocked_package_gets_no_plan_and_the_staging_is_kept_only_for_the_findings() {
    let f = fx();
    confirmed(&f);
    f.runner.push_output(FakeRunner::ok(&add_json("linky")));
    let mut p = staged("linky", "");
    p.requested_roots[0].1 =
        PackageTree::from_files(vec![("linky/SKILL.md".to_owned(), skill_md("linky", ""))])
            .with_link("linky/refs");
    f.runner.set_profile(p);
    let view = f
        .svc
        .preview(
            &request(r"C:\src\pkg"),
            &CancelToken::default(),
            &mut |_| {},
        )
        .unwrap();
    assert!(view.blocked && view.findings.iter().any(|x| x.blocking));
    assert!(
        view.findings
            .iter()
            .all(|x| !x.text.as_str().contains("refs"))
    );
    assert_eq!(f.svc.plan_install(view.id).unwrap_err().code, "AMS-SKL-017");
    assert!(f.rig.disk.files_under(ROOT).is_empty());
    f.svc.discard_preview(view.id).unwrap();
    assert_eq!(f.runner.live_stages(), 0);
}

#[test]
fn a_zero_exit_with_a_changed_output_shape_is_a_contract_change() {
    let f = fx();
    confirmed(&f);
    for out in [
        "{}",
        "[{\"name\":\"demo\"}]",
        "Installed demo",
        "[{\"name\":\"demo\",\"status\":\"installed\"}]",
    ] {
        f.runner.push_output(FakeRunner::ok(out));
        let e = f
            .svc
            .preview(
                &request(r"C:\src\pkg"),
                &CancelToken::default(),
                &mut |_| {},
            )
            .unwrap_err();
        assert_eq!(e.code, "AMS-SKL-015", "{out}");
    }
    // a mode other than copy, although --copy was passed, is a changed contract too
    f.runner.push_output(FakeRunner::ok(
        &add_json("demo").replace("\"copy\"", "\"symlink\""),
    ));
    f.runner.set_profile(staged("demo", ""));
    assert_eq!(
        f.svc
            .preview(
                &request(r"C:\src\pkg"),
                &CancelToken::default(),
                &mut |_| {}
            )
            .unwrap_err()
            .code,
        "AMS-SKL-015"
    );
    assert_eq!(
        f.runner.live_stages(),
        0,
        "every failed run ends its staging folder"
    );
}

#[test]
fn an_install_the_runner_did_not_track_is_a_failed_mutation() {
    let f = fx();
    confirmed(&f);
    f.runner.push_output(RunOutput {
        end: RunEnd::Exit(1),
        out: add_json("demo"),
        err: "[SKILLS_LOCK_WRITE_FAILED] x".into(),
    });
    let e = f
        .svc
        .preview(
            &request(r"C:\src\pkg"),
            &CancelToken::default(),
            &mut |_| {},
        )
        .unwrap_err();
    assert_eq!(e.code, "AMS-SKL-021");
    assert_eq!(f.runner.live_stages(), 0);
}

#[test]
fn runner_failures_map_to_the_taxonomy_without_a_path_or_a_value() {
    let f = fx();
    confirmed(&f);
    for (out, code) in [
        (
            RunOutput {
                end: RunEnd::Exit(1),
                out: String::new(),
                err: "[SKILLS_GIT_AUTH_FAILED] fatal: C:\\Users\\bob\\x".into(),
            },
            "AMS-SKL-013",
        ),
        (
            RunOutput {
                end: RunEnd::Exit(1),
                out: String::new(),
                err: "[SKILLS_LOCAL_PATH_NOT_FOUND]".into(),
            },
            "AMS-SKL-012",
        ),
        (
            RunOutput {
                end: RunEnd::Exit(1),
                out: String::new(),
                err: "boom".into(),
            },
            "AMS-SKL-016",
        ),
        (
            RunOutput {
                end: RunEnd::Timeout,
                out: String::new(),
                err: String::new(),
            },
            "AMS-SKL-009",
        ),
        (
            RunOutput {
                end: RunEnd::OutputLimit,
                out: String::new(),
                err: String::new(),
            },
            "AMS-SKL-011",
        ),
        (
            RunOutput {
                end: RunEnd::SpawnFailed,
                out: String::new(),
                err: String::new(),
            },
            "AMS-SKL-008",
        ),
    ] {
        f.runner.push_output(out);
        let e = f
            .svc
            .preview(
                &request(r"C:\src\pkg"),
                &CancelToken::default(),
                &mut |_| {},
            )
            .unwrap_err();
        assert_eq!(e.code, code);
        let all = format!(
            "{} {} {:?} {}",
            e.what_failed.as_str(),
            e.what_was_protected.as_str(),
            e.cause.as_ref().map(|c| c.as_str()),
            e.next_action.as_str()
        );
        assert!(!all.contains("bob") && !all.contains("C:\\"), "{all}");
    }
    assert_eq!(f.runner.live_stages(), 0);
}

#[test]
fn cancelling_a_run_leaves_no_staging_folder_and_writes_nothing() {
    let f = fx();
    confirmed(&f);
    let c = CancelToken::default();
    c.cancel();
    f.runner.set_profile(staged("demo", ""));
    let mut events = Vec::new();
    let e = f
        .svc
        .preview(&request(r"C:\src\pkg"), &c, &mut |ev| events.push(ev))
        .unwrap_err();
    assert_eq!(e.code, "AMS-SKL-010");
    assert_eq!(f.runner.live_stages(), 0);
    assert!(f.rig.disk.files_under(ROOT).is_empty());
}

#[test]
fn an_update_is_an_add_again_with_a_diff_and_a_local_edit_warning() {
    let f = fx();
    confirmed(&f);
    run_install(&f, "demo");
    // the user edits the installed SKILL.md
    f.rig.disk.put(
        &format!(r"{ROOT}\demo\SKILL.md"),
        &b"---\nname: demo\ndescription: edited by hand\n---\nbody\n"[..],
    );
    // the source now has a new reference file
    let mut p = staged("demo", "");
    p.requested_roots[0].1 = PackageTree::from_files(vec![
        ("demo/SKILL.md".to_owned(), skill_md("demo", "")),
        ("demo/references/style.md".to_owned(), b"# Style\n".to_vec()),
        ("demo/references/new.md".to_owned(), b"new\n".to_vec()),
    ]);
    f.runner.push_output(FakeRunner::ok(&add_json("demo")));
    f.runner.set_profile(p);
    let (preview, plan) = f
        .svc
        .plan_update(
            &SkillRef {
                target: SkillTargetId(1),
                name: "demo".into(),
            },
            &CancelToken::default(),
            &mut |_| {},
        )
        .unwrap();
    assert!(!preview.blocked);
    assert!(plan.edited_locally && plan.warnings.iter().any(|w| w.as_str().contains("edited")));
    let kinds: Vec<_> = plan.changes.iter().map(|c| c.kind).collect();
    assert!(
        kinds.contains(&ams_view::SkillChangeKind::Added)
            && kinds.contains(&ams_view::SkillChangeKind::Changed),
        "{kinds:?}"
    );
    // the same name is not a collision for an update
    f.svc
        .confirm_skill_plan(
            plan.plan,
            plan.token,
            &plan.required_acks,
            plan.needs_package_confirmation,
            false,
        )
        .unwrap();
    f.svc
        .apply_skill_plan(plan.plan, &CancelToken::default())
        .unwrap();
    assert!(
        f.rig
            .disk
            .get(&format!(r"{ROOT}\demo\references\new.md"))
            .is_some()
    );
    // an update of a skill AMS did not install has no stored source
    let e = f
        .svc
        .plan_update(
            &SkillRef {
                target: SkillTargetId(1),
                name: "unknown".into(),
            },
            &CancelToken::default(),
            &mut |_| {},
        )
        .unwrap_err();
    assert_eq!(e.code, "AMS-SKL-005");
}

#[test]
fn a_remove_is_a_reviewed_folder_plan_that_drops_the_record() {
    let f = fx();
    confirmed(&f);
    run_install(&f, "demo");
    let plan = f
        .svc
        .plan_remove(&SkillRef {
            target: SkillTargetId(1),
            name: "demo".into(),
        })
        .unwrap();
    assert!(
        plan.changes
            .iter()
            .all(|c| c.kind == ams_view::SkillChangeKind::Removed)
    );
    f.svc
        .confirm_skill_plan(plan.plan, plan.token, &plan.required_acks, false, false)
        .unwrap();
    f.svc
        .apply_skill_plan(plan.plan, &CancelToken::default())
        .unwrap();
    assert!(f.rig.disk.files_under(&format!(r"{ROOT}\demo")).is_empty());
    assert!(f.state.record("1/demo").is_none());
    // a plan that is dropped writes nothing
    let e = f
        .svc
        .plan_remove(&SkillRef {
            target: SkillTargetId(1),
            name: "demo".into(),
        })
        .unwrap_err();
    assert_eq!(e.code, "AMS-ENG-017");
}

#[test]
fn init_stages_a_new_skill_and_plans_it_like_any_staged_result() {
    let f = fx();
    confirmed(&f);
    f.runner
        .push_output(FakeRunner::ok("Initialized skill: my-skill"));
    *f.runner.work.lock().unwrap() = PackageTree::from_files(vec![(
        "my-skill/SKILL.md".to_owned(),
        skill_md("my-skill", ""),
    )]);
    let init = f
        .svc
        .init(
            "my-skill",
            &[SkillTargetId(1)],
            &CancelToken::default(),
            &mut |_| {},
        )
        .unwrap();
    assert!(!init.preview.blocked && init.preview.skills.len() == 1);
    assert_eq!(f.runner.commands()[0], ["init", "my-skill"]);
    let plans = f.svc.plan_install(init.preview.id).unwrap();
    assert_eq!(plans[0].skill.as_str(), "my-skill");
    f.svc.cancel_skill_plan(plans[0].plan).unwrap();
    assert_eq!(
        f.runner.live_stages(),
        0,
        "dropping the last plan removes the staging folder"
    );
}

#[test]
fn an_unknown_target_or_preview_is_refused_and_find_parses_the_runner_text() {
    let f = fx();
    confirmed(&f);
    assert_eq!(
        f.svc.plan_install(SkillPreviewId(99)).unwrap_err().code,
        "AMS-SKL-024"
    );
    let mut r = request(r"C:\src\pkg");
    r.targets = vec![SkillTargetId(7)];
    assert_eq!(
        f.svc
            .preview(&r, &CancelToken::default(), &mut |_| {})
            .unwrap_err()
            .code,
        "AMS-SKL-023"
    );
    f.runner.push_output(FakeRunner::ok("noise"));
    assert_eq!(
        f.svc
            .find("agent", &CancelToken::default(), &mut |_| {})
            .unwrap_err()
            .code,
        "AMS-SKL-015"
    );
    let hits = "Install with npx skills add <owner/repo@skill>\n\nvercel-labs/agent-browser@agent-browser 2M installs\n\u{2514} https://skills.sh/vercel-labs/agent-browser/agent-browser\n";
    f.runner.push_output(FakeRunner::ok(hits));
    let v = f
        .svc
        .find("agent", &CancelToken::default(), &mut |_| {})
        .unwrap();
    assert_eq!(v.hits.len(), 1);
    assert_eq!(v.hits[0].installs, 2_000_000);
    assert_eq!(f.runner.commands().last().unwrap()[0], "find");
    // the pin is the one the pack names
    assert_eq!(PIN, "1.11.0");
    let _ = WarningKind::SnapshotCap;
}

#[test]
fn a_local_folder_with_a_link_is_blocked_before_the_runner_runs() {
    let f = fx();
    confirmed(&f);
    *f.runner.source.lock().unwrap() = Some(
        PackageTree::from_files(vec![("SKILL.md".to_owned(), skill_md("linky", ""))])
            .with_link("lnkzq1"),
    );
    let view = f
        .svc
        .preview(
            &request(r"C:\src\pkg"),
            &CancelToken::default(),
            &mut |_| {},
        )
        .unwrap();
    assert!(view.blocked && view.findings.iter().any(|x| x.blocking));
    assert!(
        view.findings
            .iter()
            .all(|x| !x.text.as_str().contains("lnkzq1"))
    );
    assert!(
        f.runner.begun.lock().unwrap().is_empty(),
        "the runner was not started"
    );
    assert!(f.runner.commands().is_empty());
    assert_eq!(f.svc.plan_install(view.id).unwrap_err().code, "AMS-SKL-017");
}

/// INV-17 and INV-18: the text of a package is third-party text. The engine itself passes it through the
/// central redactor, so a token, a bearer header, a private key block and a user path inside a hook never
/// reach a view model, a streamed progress line or a failure text, whatever screen or shell sits on top.
#[test]
fn package_text_is_scrubbed_by_the_central_redactor_in_the_core() {
    const TOKEN: &str = "sk-planted-4f9c1d7ab2e84";
    const BEARER: &str = "abcDEF0123456789planted";
    const KEY_BODY: &str = "MIIEvQIBADANBgkqhkiG9w0BAQEFAASCBKcwggSjplanted";
    const USER: &str = "planted-user";
    let f = fx();
    confirmed(&f);
    let hook = format!(
        "hooks:\n  PreToolUse: run --token {TOKEN} C:\\Users\\{USER}\\project\n  Header: \"Authorization: Bearer {BEARER}\"\n  Key: \"-----BEGIN PRIVATE KEY-----\\n{KEY_BODY}\\n-----END PRIVATE KEY-----\"\n"
    );
    // the runner output carries the same values on its streams
    let mut out = FakeRunner::ok(&add_json("hooked"));
    out.err = format!("fetching with token {TOKEN} from C:\\Users\\{USER}\\src\n");
    f.runner.push_output(out);
    f.runner.set_profile(staged("hooked", &hook));
    let mut lines: Vec<String> = Vec::new();
    let view = f
        .svc
        .preview(&request(r"C:\src\pkg"), &CancelToken::default(), &mut |e| {
            if let ams_view::SkillProgressEvent::Line(l) = e {
                lines.push(l.as_str().to_owned());
            }
        })
        .unwrap();
    assert!(view.needs_hook_confirmation && view.skills[0].hooks.len() == 1);
    let plans = f.svc.plan_install(view.id).unwrap();
    let shown = format!("{view:?}\n{plans:?}\n{lines:?}");
    for needle in [TOKEN, BEARER, KEY_BODY, USER, "BEGIN PRIVATE KEY"] {
        assert!(
            !shown.contains(needle),
            "{needle} reached a view model or a line: {shown}"
        );
    }
    assert!(
        view.skills[0].hooks[0]
            .content
            .as_str()
            .contains("PreToolUse"),
        "the hook is still shown, with its values removed"
    );
}
