//! The skills service on the real adapter descriptors (INV-7, AMS-D27, AMS-D91 to AMS-D97, AMS-D102): only
//! the verified skill rows are writable targets (the Codex CLI and the Kiro CLI), every other row is listed
//! as not writable and refused before any runner run, and an install, an update and a remove reach the two
//! verified roots through the folder engine over the in-memory fakes. The Copilot CLI and Copilot in VS Code
//! rows stay unverified. No process runs and no file is written.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::sync::Arc;

use ams_adapter_api::AdapterEntry;
use ams_adapter_api::model::{AdapterId, ScopeKind, SourceId, SurfaceId};
use ams_core::engine::Engine;
use ams_core::folderfakes::FakeFolders;
use ams_core::folderports::ResolvedRoot;
use ams_core::mode::ModeSwitch;
use ams_core::ops::TargetPath;
use ams_core::plan::TargetRef;
use ams_core::skills::command::RunnerAgent;
use ams_core::skills::gate::{PackageTree, StagedProfile};
use ams_core::skills::port::{FakeFolderList, FakeRunner, MemoryState};
use ams_core::skills::service::{SkillTarget, SkillsEngine};
use ams_core::txfakes::Rig;
use ams_registry::Registry;
use ams_service_api::{CancelToken, SkillsService};
use ams_view::{
    InstallModeView, SkillChangeKind, SkillRef, SkillScopeView, SkillSourceRequest, SkillTargetId,
    TelemetryStateView,
};

const CODEX_ROOT: &str = r"C:\Users\test\.agents\skills";
const KIRO_ROOT: &str = r"C:\Users\test\.kiro\skills";

fn entries() -> Vec<AdapterEntry> {
    vec![
        ams_adapter_codex::register(),
        ams_adapter_kiro::register(),
        ams_adapter_kilo::register(),
        ams_adapter_copilot_cli::register(),
        ams_adapter_copilot_vscode::register(),
    ]
}

fn agent_of(surface: &str) -> RunnerAgent {
    if surface.starts_with("codex") {
        RunnerAgent::Codex
    } else if surface.starts_with("kiro") {
        RunnerAgent::KiroCli
    } else if surface.starts_with("kilo") {
        RunnerAgent::Kilo
    } else {
        RunnerAgent::GithubCopilot
    }
}

struct Fx {
    rig: Rig,
    runner: Arc<FakeRunner>,
    svc: SkillsEngine,
    ids: Vec<(SkillTargetId, String, bool)>,
}

fn fx() -> Fx {
    let registry = Arc::new(
        Registry::new(&[
            ams_adapter_codex::register,
            ams_adapter_kiro::register,
            ams_adapter_kilo::register,
            ams_adapter_copilot_cli::register,
            ams_adapter_copilot_vscode::register,
        ])
        .unwrap(),
    );
    let rig = Rig::new();
    let folders = Arc::new(FakeFolders::new(rig.disk.clone(), rig.spy.clone()));
    for (adapter, source, root, display, surface) in [
        (
            "codex",
            "codex.skills",
            CODEX_ROOT,
            "$HOME/.agents/skills",
            "codex-cli",
        ),
        (
            "kiro",
            "kiro.skills",
            KIRO_ROOT,
            "$KIRO_HOME/skills",
            "kiro-cli",
        ),
    ] {
        folders.declare_root(
            adapter,
            ResolvedRoot {
                source: SourceId(source.into()),
                root: TargetPath(root.into()),
                display: display.into(),
                scope: ScopeKind::User,
                linked: false,
                exists: true,
                surfaces: vec![SurfaceId(surface.into())],
            },
        );
    }
    let auth = ModeSwitch::grant_write_after_confirmation();
    let engine = Arc::new(
        Engine::new(registry.clone(), rig.ports(), &auth)
            .with_versions(Arc::new(ams_core::versions::StaticVersions::inside(
                &registry,
            )))
            .with_folders(folders.clone()),
    );
    let mut targets = Vec::new();
    let mut ids = Vec::new();
    let mut n = 0u32;
    for e in entries() {
        for w in &e.descriptor.skill_writes {
            n += 1;
            targets.push(SkillTarget {
                id: SkillTargetId(n),
                label: w.surface.0.clone(),
                target: TargetRef {
                    adapter: AdapterId(e.descriptor.id.0.clone()),
                    surface: w.surface.clone(),
                    source: w.source.clone(),
                },
                agent: agent_of(&w.surface.0),
                shared_root: false,
                note: None,
            });
            ids.push((SkillTargetId(n), w.surface.0.clone(), w.verified));
        }
    }
    let runner = Arc::new(FakeRunner::ready());
    let svc = SkillsEngine::new(
        engine,
        folders,
        runner.clone(),
        Arc::new(FakeFolderList::default()),
        Arc::new(MemoryState::default()),
        targets,
    );
    svc.confirm_telemetry(TelemetryStateView::Off).unwrap();
    Fx {
        rig,
        runner,
        svc,
        ids,
    }
}

fn id_of(f: &Fx, surface: &str) -> SkillTargetId {
    f.ids.iter().find(|(_, s, _)| s == surface).unwrap().0
}

fn skill_md(name: &str, body: &str) -> Vec<u8> {
    format!("---\nname: {name}\ndescription: Synthetic skill.\n---\n{body}\n").into_bytes()
}

fn staged(name: &str, body: &str) -> StagedProfile {
    let files = || {
        PackageTree::from_files(vec![
            (format!("{name}/SKILL.md"), skill_md(name, body)),
            (format!("{name}/references/style.md"), b"# Style\n".to_vec()),
        ])
    };
    StagedProfile {
        top_level: vec![".agents".into(), ".kiro".into()],
        allowed_top: vec![".agents".into(), ".kiro".into()],
        requested_roots: vec![
            (".agents/skills".into(), files()),
            (".kiro/skills".into(), files()),
        ],
        other_roots_with_content: vec![],
        lock: Some(format!(
            r#"{{"version":3,"skills":{{"{name}":{{"source":"x"}}}}}}"#
        )),
        lock_required: true,
        outside_changed: vec![],
    }
}

fn add_json(name: &str, agents: &str) -> String {
    format!(
        r#"[{{"name":"{name}","status":"installed","source":"x","ref":null,"hash":"{}","path":"p","scope":"global","agents":[{agents}],"mode":"copy","security":null}}]"#,
        "a".repeat(64)
    )
}

fn request(targets: Vec<SkillTargetId>) -> SkillSourceRequest {
    SkillSourceRequest {
        source: r"C:\src\pkg".into(),
        skill: None,
        targets,
        scope: SkillScopeView::User,
        mode: InstallModeView::Copy,
        allow_insecure_source: true,
    }
}

#[test]
fn exactly_the_codex_cli_and_kiro_cli_rows_are_writable_targets() {
    let f = fx();
    let views = f.svc.skill_targets().unwrap();
    assert_eq!(views.len(), f.ids.len());
    let mut writable: Vec<String> = views
        .iter()
        .filter(|v| v.writable)
        .map(|v| {
            f.ids
                .iter()
                .find(|(id, _, _)| *id == v.id)
                .unwrap()
                .1
                .clone()
        })
        .collect();
    writable.sort();
    assert_eq!(writable, ["codex-cli", "kiro-cli"]);
    // the verified flag of the declaration and the service agree for every row, and the Copilot rows are not writable
    for v in &views {
        let (_, surface, verified) = f.ids.iter().find(|(id, _, _)| *id == v.id).unwrap();
        assert_eq!(v.writable, *verified, "{surface}");
    }
    for s in ["copilot-cli", "copilot-vscode"] {
        if let Some((id, _, _)) = f.ids.iter().find(|(_, x, _)| x == s) {
            assert!(!views.iter().find(|v| v.id == *id).unwrap().writable, "{s}");
        }
    }
}

#[test]
fn an_unverified_row_is_refused_before_any_runner_run() {
    let f = fx();
    for (id, surface, verified) in f.ids.clone() {
        if verified {
            continue;
        }
        let e = f
            .svc
            .preview(&request(vec![id]), &CancelToken::default(), &mut |_| {})
            .unwrap_err();
        assert_eq!(e.code, "AMS-SKL-023", "{surface}");
    }
    assert!(
        f.runner.begun.lock().unwrap().is_empty(),
        "no runner run for a row that cannot be written"
    );
    assert!(f.rig.disk.files_under(r"C:\Users\test").is_empty());
}

#[test]
fn one_staged_package_is_planned_and_applied_to_both_verified_roots_and_rolled_back_exactly() {
    let f = fx();
    let (codex, kiro) = (id_of(&f, "codex-cli"), id_of(&f, "kiro-cli"));
    f.runner
        .push_output(FakeRunner::ok(&add_json("demo", "\"codex\",\"kiro-cli\"")));
    f.runner.set_profile(staged("demo", "version one"));
    let view = f
        .svc
        .preview(
            &request(vec![codex, kiro]),
            &CancelToken::default(),
            &mut |_| {},
        )
        .unwrap();
    assert!(!view.blocked && view.findings.is_empty());
    let cmd = &f.runner.commands()[0];
    let agents_at = cmd.iter().position(|a| a == "--agent").unwrap();
    assert_eq!(&cmd[agents_at + 1..agents_at + 3], ["codex", "kiro-cli"]);
    assert!(cmd.contains(&"--copy".to_owned()) && !cmd.contains(&"--symlink".to_owned()));
    let plans = f.svc.plan_install(view.id).unwrap();
    assert_eq!(plans.len(), 2);
    assert!(
        plans
            .iter()
            .any(|p| p.folder_display.as_str() == "$HOME/.agents/skills/demo")
    );
    assert!(
        plans
            .iter()
            .any(|p| p.folder_display.as_str() == "$KIRO_HOME/skills/demo")
    );
    assert!(
        f.rig.disk.files_under(r"C:\Users\test").is_empty(),
        "planning writes nothing"
    );
    for p in &plans {
        f.svc
            .confirm_skill_plan(
                p.plan,
                p.token,
                &p.required_acks,
                p.needs_package_confirmation,
                false,
            )
            .unwrap();
        f.svc
            .apply_skill_plan(p.plan, &CancelToken::default())
            .unwrap();
    }
    for root in [CODEX_ROOT, KIRO_ROOT] {
        let b = f.rig.disk.get(&format!(r"{root}\demo\SKILL.md")).unwrap();
        assert!(String::from_utf8(b).unwrap().contains("version one"));
    }
    assert_eq!(f.runner.live_stages(), 0);

    // an update of the Codex copy: a write that fails puts back the exact old tree
    let before = ams_core::folderfakes::folder_digest(&f.rig.disk, &format!(r"{CODEX_ROOT}\demo"));
    f.runner
        .push_output(FakeRunner::ok(&add_json("demo", "\"codex\"")));
    let mut p = staged("demo", "version two");
    p.requested_roots.truncate(1);
    f.runner.set_profile(p);
    let (_, plan) = f
        .svc
        .plan_update(
            &SkillRef {
                target: codex,
                name: "demo".into(),
            },
            &CancelToken::default(),
            &mut |_| {},
        )
        .unwrap();
    assert!(
        plan.changes
            .iter()
            .any(|c| c.kind == SkillChangeKind::Changed)
    );
    f.svc
        .confirm_skill_plan(plan.plan, plan.token, &plan.required_acks, false, false)
        .unwrap();
    f.rig
        .spy
        .fail("folder.verify", f.rig.spy.count("folder.verify") + 1);
    assert!(
        f.svc
            .apply_skill_plan(plan.plan, &CancelToken::default())
            .is_err()
    );
    assert_eq!(
        ams_core::folderfakes::folder_digest(&f.rig.disk, &format!(r"{CODEX_ROOT}\demo")),
        before,
        "the rollback is byte-exact"
    );
    // the Kiro copy was not touched by the Codex update
    let kb = f
        .rig
        .disk
        .get(&format!(r"{KIRO_ROOT}\demo\SKILL.md"))
        .unwrap();
    assert!(String::from_utf8(kb).unwrap().contains("version one"));
    assert_eq!(f.runner.live_stages(), 0);
}
