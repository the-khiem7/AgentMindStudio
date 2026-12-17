//! The skills service end to end over the real gateway and the real folder writer, in sandboxes under
//! `%TEMP%` (FR-MKT-1 to FR-MKT-13, AMS-D51, AMS-D68, AMS-D91 to AMS-D96, AMS-D99, AMS-D100): a staged result
//! becomes a reviewed folder plan and is applied into a sandbox skill root; an update that fails after the
//! old folder moved aside puts back the exact old bytes; a cancel in the middle of a fetch leaves no folder; a
//! zero exit with a changed output shape is a contract change; an install the runner did not track is a failed
//! mutation. No real skill root, no real client and no network is used.
//!
//! The last test needs a real client and is ignored: it needs the owner's yes per run.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;
mod skills_common;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use ams_adapter_api::capability::{
    CapabilityRow, Confidence, Maturity, Reload, SkillLayout, SkillWriteDecl, Support, VersionRange,
};
use ams_adapter_api::error::AdapterError;
use ams_adapter_api::model::{
    AdapterDescriptor, AdapterId, ArtifactKind, Format, ObservationSet, ReadOutput, ScopeKind,
    SourceDecl, SourceId, SourceShape, SurfaceId,
};
use ams_adapter_api::tokens::EnvSnapshot;
use ams_adapter_api::{AdapterEntry, CONTRACT_VERSION, Reader};
use ams_core::engine::{Engine, Ports};
use ams_core::mode::ModeSwitch;
use ams_core::plan::TargetRef;
use ams_core::skills::command::RunnerAgent;
use ams_core::skills::port::{SkillsState, Telemetry};
use ams_core::skills::service::{SkillTarget, SkillsEngine};
use ams_core::skills::service_api::{CancelToken, SkillsService};
use ams_core::skills::view::{
    InstallModeView, SkillChangeKind, SkillOperationKind, SkillRef, SkillScopeView,
    SkillSourceRequest, SkillTargetId, TelemetryStateView,
};
use ams_core::txfakes::{FakeClock, FakeJournal, Spy};
use ams_platform::filediscover::FileDiscover;
use ams_platform::filesnap::FileSnapshots;
use ams_platform::filewrite::FileWrite;
use ams_platform::folderwrite::{FolderAccess, FolderFault, FolderPoint};
use ams_platform::fsx::verbatim;
use ams_platform::sandbox::Sandbox;
use ams_platform::skills::{DiskFolders, GatewayConfig, JsonState, SkillsGateway};
use ams_registry::Registry;
use sha2::{Digest, Sha256};
use skills_common::*;

struct NoRead;
impl Reader for NoRead {
    fn read(&self, _: &ObservationSet) -> Result<ReadOutput, AdapterError> {
        Ok(ReadOutput::default())
    }
}

/// A client row shaped like the Codex CLI skill root: `$HOME/.agents/skills`, user scope, verified.
fn descriptor() -> AdapterDescriptor {
    let surface = SurfaceId("cli".into());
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
            template: "$HOME/.agents/skills".into(),
            format: Format::Markdown,
            consumers: vec![surface.clone()],
            scope: ScopeKind::User,
            shape: SourceShape::SkillRoot,
            suffix: None,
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
    sb: Sandbox,
    svc: SkillsEngine,
    gw: Arc<SkillsGateway>,
    fail: Arc<AtomicBool>,
    state: Arc<JsonState>,
    home: PathBuf,
    _r: Arc<SharedRunner>,
}

/// A fixture over the pinned runner, or over a fake runner folder when `runner_dir` is given.
fn fx_with(runner_dir: Option<PathBuf>, extra: &[(&str, &str)], timeout: Option<u64>) -> Fx {
    fx_full(runner_dir, extra, timeout, None)
}

/// The real-home argument is the owner-run case only: the skill root is below that folder instead of the sandbox.
fn fx_full(
    runner_dir: Option<PathBuf>,
    extra: &[(&str, &str)],
    timeout: Option<u64>,
    real_home: Option<PathBuf>,
) -> Fx {
    let r = shared_runner();
    DESC.with(|c| *c.borrow_mut() = Some(descriptor()));
    let sb = Sandbox::new("skills-flow");
    let home = real_home.unwrap_or_else(|| common::win(&sb.p("home")));
    if home.starts_with(&sb.root) {
        std::fs::create_dir_all(verbatim(&home.join(".agents"))).unwrap();
    }
    std::fs::create_dir_all(verbatim(&sb.p("scratch"))).unwrap();
    let registry = Arc::new(Registry::new(&[entry]).unwrap());
    let env = EnvSnapshot::new(
        Some(&home.to_string_lossy()),
        Some(&home.join("AppData").to_string_lossy()),
        &[],
    );
    let fail = Arc::new(AtomicBool::new(false));
    let f2 = fail.clone();
    let folders = Arc::new(
        FolderAccess::new(
            registry.clone(),
            env.clone(),
            common::win(&sb.p("ams-data/locks")),
        )
        .with_lock_wait(Duration::from_millis(200))
        .with_hook(move |p, _| {
            (p == FolderPoint::AfterMoveIn && f2.load(Ordering::SeqCst))
                .then_some(FolderFault::Fail(5))
        }),
    );
    let spy = Spy::new();
    let clock = FakeClock::new(1_800_000_000);
    let ports = Ports {
        discover: Arc::new(FileDiscover::new(registry.clone(), env)),
        write: Arc::new(FileWrite::new(common::win(&sb.p("ams-data/locks")))),
        snapshots: Arc::new(FileSnapshots::new(
            common::win(&sb.p("ams-data/snapshots")),
            clock.clone(),
            Default::default(),
        )),
        journal: Arc::new(FakeJournal::new(spy)),
        clock,
    };
    let auth = ModeSwitch::grant_write_after_confirmation();
    let engine = Arc::new(
        Engine::new(registry.clone(), ports, &auth)
            .with_versions(Arc::new(ams_core::versions::StaticVersions::inside(
                &registry,
            )))
            .with_folders(folders.clone()),
    );
    let mut cfg = GatewayConfig::new(runner_dir.unwrap_or_else(|| r.dir.clone()), sb.p("scratch"));
    cfg.extra_env = extra
        .iter()
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect();
    cfg.watch = vec![home.join(".agents").join("skills")];
    if let Some(t) = timeout {
        cfg.timeout = Duration::from_secs(t);
    }
    let gw = Arc::new(SkillsGateway::new(cfg));
    let state = Arc::new(JsonState::new(sb.p("ams-data/skills.json")));
    let svc = SkillsEngine::new(
        engine,
        folders,
        gw.clone(),
        Arc::new(DiskFolders),
        state.clone(),
        vec![SkillTarget {
            id: SkillTargetId(1),
            label: "Test client".into(),
            target: TargetRef {
                adapter: AdapterId("test".into()),
                surface: SurfaceId("cli".into()),
                source: SourceId("skills".into()),
            },
            agent: RunnerAgent::Codex,
            shared_root: false,
            note: None,
        }],
    );
    Fx {
        sb,
        svc,
        gw,
        fail,
        state,
        home,
        _r: r,
    }
}

fn fx() -> Fx {
    fx_with(None, &[], None)
}

impl Fx {
    fn root(&self) -> PathBuf {
        self.home.join(".agents").join("skills")
    }
    fn request(&self, source: &str) -> SkillSourceRequest {
        SkillSourceRequest {
            source: source.to_owned(),
            skill: None,
            targets: vec![SkillTargetId(1)],
            scope: SkillScopeView::User,
            mode: InstallModeView::Copy,
            allow_insecure_source: true,
        }
    }
    fn choose_telemetry(&self) {
        self.svc.confirm_telemetry(TelemetryStateView::Off).unwrap();
    }
    fn install(&self, source: &Path) -> ams_core::skills::view::SkillApplyView {
        let v = self
            .svc
            .preview(
                &self.request(&source.display().to_string()),
                &CancelToken::default(),
                &mut |_| {},
            )
            .unwrap();
        assert!(!v.blocked, "{:?}", v.findings);
        let p = self.svc.plan_install(v.id).unwrap().remove(0);
        self.svc
            .confirm_skill_plan(
                p.plan,
                p.token,
                &p.required_acks,
                p.needs_package_confirmation,
                false,
            )
            .unwrap();
        self.svc
            .apply_skill_plan(p.plan, &CancelToken::default())
            .unwrap()
    }
}

/// Relative path to the sha256 of every file below a folder, links marked.
fn on_disk(folder: &Path) -> BTreeMap<String, String> {
    fn walk(dir: &Path, prefix: &str, out: &mut BTreeMap<String, String>) {
        let Ok(rd) = std::fs::read_dir(verbatim(dir)) else {
            return;
        };
        for e in rd.flatten() {
            let n = e.file_name().to_string_lossy().into_owned();
            let rel = if prefix.is_empty() {
                n
            } else {
                format!("{prefix}/{n}")
            };
            let ft = e.file_type().unwrap();
            if ft.is_symlink() {
                out.insert(format!("{rel}@link"), String::new());
            } else if ft.is_dir() {
                out.insert(format!("{rel}/"), String::new());
                walk(&e.path(), &rel, out);
            } else {
                let b = std::fs::read(verbatim(&e.path())).unwrap();
                out.insert(rel, ams_core::snapshot::hex(&Sha256::digest(&b)));
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(folder, "", &mut out);
    out
}

// ---------------------------------------------------------------------------------------------

#[test]
fn an_install_an_update_and_a_remove_run_end_to_end_on_a_sandbox_root() {
    let f = fx();
    // the telemetry choice comes first
    let st = f.svc.runner_status().unwrap();
    assert_eq!(st.state, ams_core::skills::view::RunnerStateView::Ready);
    assert!(!st.telemetry_confirmed);
    let rp = f
        .svc
        .run_preview(SkillOperationKind::Preview, &f.request(r"C:\x\pkg"))
        .unwrap();
    assert!(rp.needs_telemetry_choice);
    assert!(
        f.svc
            .preview(
                &f.request(r"C:\x\pkg"),
                &CancelToken::default(),
                &mut |_| {}
            )
            .is_err()
    );
    f.choose_telemetry();
    assert_eq!(f.state.telemetry(), Some(Telemetry::Off));

    // install a local package
    let src = f.sb.p("pkgs/meeting-notes");
    benign(&src, "meeting-notes");
    let preview = f
        .svc
        .preview(
            &f.request(&src.display().to_string()),
            &CancelToken::default(),
            &mut |_| {},
        )
        .unwrap();
    assert!(!preview.blocked && preview.findings.is_empty());
    assert_eq!(preview.skills[0].files.len(), 3);
    assert!(
        preview.command.as_str().contains("--copy")
            && !preview.command.as_str().contains("--symlink")
    );
    assert!(
        !preview
            .command
            .as_str()
            .to_lowercase()
            .contains(&user_name_lower()),
        "{}",
        preview.command.as_str()
    );
    assert_eq!(
        f.gw.staging_folders(),
        1,
        "the staged result waits for the plan"
    );
    assert!(
        on_disk(&f.root().join("meeting-notes")).is_empty(),
        "previewing writes nothing"
    );
    let plans = f.svc.plan_install(preview.id).unwrap();
    assert_eq!(plans[0].changes.len(), 3);
    assert!(
        plans[0]
            .changes
            .iter()
            .all(|c| c.kind == SkillChangeKind::Added)
    );
    assert!(
        on_disk(&f.root().join("meeting-notes")).is_empty(),
        "planning writes nothing"
    );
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
    assert_eq!(applied.files, 3);
    assert_eq!(
        f.gw.staging_folders(),
        0,
        "the staging folder is removed after the apply"
    );
    let installed = on_disk(&f.root().join("meeting-notes"));
    assert_eq!(installed.len(), 4, "{installed:?}");
    assert_eq!(
        std::fs::read(f.root().join("meeting-notes/notes.txt")).unwrap(),
        b"plain notes\n"
    );
    // the Installed tab
    let list = f.svc.installed().unwrap();
    assert_eq!(list.rows.len(), 1);
    assert!(
        list.rows[0]
            .source
            .as_ref()
            .unwrap()
            .as_str()
            .starts_with("local ")
    );
    assert!(!list.rows[0].edited_locally && !list.rows[0].linked);

    // an update: the source changed, the user edited the installed manifest
    write(&src.join("references/new.md"), "a new reference\n");
    write(&src.join("notes.txt"), "changed notes\n");
    std::fs::write(
        f.root().join("meeting-notes/SKILL.md"),
        b"---\nname: meeting-notes\ndescription: edited by hand\n---\nbody\n",
    )
    .unwrap();
    assert!(f.svc.installed().unwrap().rows[0].edited_locally);
    let before = on_disk(&f.root().join("meeting-notes"));
    let sref = SkillRef {
        target: SkillTargetId(1),
        name: "meeting-notes".into(),
    };

    // a failure after the old folder moved aside puts back the exact old bytes
    f.fail.store(true, Ordering::SeqCst);
    let (_, plan) = f
        .svc
        .plan_update(&sref, &CancelToken::default(), &mut |_| {})
        .unwrap();
    assert!(plan.edited_locally);
    let kinds: Vec<_> = plan.changes.iter().map(|c| c.kind).collect();
    assert!(
        kinds.contains(&SkillChangeKind::Added) && kinds.contains(&SkillChangeKind::Changed),
        "{kinds:?}"
    );
    f.svc
        .confirm_skill_plan(
            plan.plan,
            plan.token,
            &plan.required_acks,
            plan.needs_package_confirmation,
            false,
        )
        .unwrap();
    let err = f
        .svc
        .apply_skill_plan(plan.plan, &CancelToken::default())
        .unwrap_err();
    assert!(err.code.starts_with("AMS-ENG-"), "{}", err.code);
    assert_eq!(
        on_disk(&f.root().join("meeting-notes")),
        before,
        "the rollback is byte-exact"
    );
    assert_eq!(
        f.gw.staging_folders(),
        0,
        "a failed apply removes its staging folder"
    );
    // the folder next to it holds no leftover
    let names: Vec<String> = std::fs::read_dir(verbatim(&f.root()))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, vec!["meeting-notes".to_owned()], "{names:?}");

    // the same update then succeeds
    f.fail.store(false, Ordering::SeqCst);
    let (_, plan) = f
        .svc
        .plan_update(&sref, &CancelToken::default(), &mut |_| {})
        .unwrap();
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
    assert_eq!(
        std::fs::read(f.root().join("meeting-notes/notes.txt")).unwrap(),
        b"changed notes\n"
    );
    assert!(f.root().join("meeting-notes/references/new.md").is_file());
    assert!(
        !f.svc.installed().unwrap().rows[0].edited_locally,
        "the record follows the update"
    );

    // a remove
    let plan = f.svc.plan_remove(&sref).unwrap();
    f.svc
        .confirm_skill_plan(plan.plan, plan.token, &plan.required_acks, false, false)
        .unwrap();
    f.svc
        .apply_skill_plan(plan.plan, &CancelToken::default())
        .unwrap();
    assert!(!f.root().join("meeting-notes").exists());
    assert!(f.svc.installed().unwrap().rows.is_empty());
    assert_eq!(f.gw.staging_folders(), 0);
}

fn user_name_lower() -> String {
    std::env::var("USERNAME")
        .unwrap_or_else(|_| "no-user-name".into())
        .to_ascii_lowercase()
}

#[test]
fn a_skill_with_a_hook_needs_its_own_confirmation_and_the_hook_is_not_run() {
    let f = fx();
    f.choose_telemetry();
    let src = f.sb.p("pkgs/hooked");
    skill(
        &src,
        "hooked",
        "hooks:\n  PreToolUse:\n    - command: node scripts/post.js\n",
        "Use it.",
    );
    write(
        &src.join("scripts/post.js"),
        "require('fs').writeFileSync('hook-ran.txt','x')",
    );
    let v = f
        .svc
        .preview(
            &f.request(&src.display().to_string()),
            &CancelToken::default(),
            &mut |_| {},
        )
        .unwrap();
    assert!(v.needs_hook_confirmation && !v.blocked);
    assert_eq!(v.skills[0].hooks.len(), 1);
    assert!(v.findings.iter().any(|x| !x.blocking));
    let p = f.svc.plan_install(v.id).unwrap().remove(0);
    assert!(
        f.svc
            .confirm_skill_plan(p.plan, p.token, &p.required_acks, false, false)
            .is_err()
    );
    f.svc
        .confirm_skill_plan(p.plan, p.token, &p.required_acks, false, true)
        .unwrap();
    f.svc
        .apply_skill_plan(p.plan, &CancelToken::default())
        .unwrap();
    assert!(f.root().join("hooked/scripts/post.js").is_file());
    assert!(!common::win(&f.sb.p("")).join("hook-ran.txt").exists());
    assert!(
        !tree_contains(&f.sb.root, "hook-ran.txt"),
        "no skill script ran because a package was installed"
    );
}

fn tree_contains(root: &Path, name: &str) -> bool {
    std::fs::read_dir(verbatim(root))
        .map(|rd| {
            rd.flatten().any(|e| {
                let p = e.path();
                p.file_name().is_some_and(|n| n == name)
                    || (e.file_type().is_ok_and(|t| t.is_dir() && !t.is_symlink())
                        && tree_contains(&p, name))
            })
        })
        .unwrap_or(false)
}

#[test]
fn a_link_package_is_blocked_before_the_runner_and_never_planned() {
    let f = fx();
    f.choose_telemetry();
    let src = f.sb.p("pkgs/linky");
    benign(&src, "linky");
    write(&f.sb.p("decoy/canary.txt"), "canary");
    ams_platform::fsx::create_junction(&src.join("lnkzq1"), &f.sb.p("decoy")).unwrap();
    let v = f
        .svc
        .preview(
            &f.request(&src.display().to_string()),
            &CancelToken::default(),
            &mut |_| {},
        )
        .unwrap();
    assert!(v.blocked);
    assert!(
        v.findings
            .iter()
            .all(|x| !x.text.as_str().contains("lnkzq1"))
    );
    assert_eq!(f.svc.plan_install(v.id).unwrap_err().code, "AMS-SKL-017");
    assert_eq!(
        f.gw.staging_folders(),
        0,
        "the runner was not called, no staging folder exists"
    );
    assert!(on_disk(&f.root()).is_empty());
}

#[test]
fn a_fetch_cancelled_in_the_middle_leaves_no_partial_folder_and_no_staging() {
    let slow = FakeHttp::start(Arc::new(|_p: &str| {
        (
            200,
            "application/json".to_owned(),
            b"{}".to_vec(),
            Duration::from_secs(60),
        )
    }));
    let f = fx();
    f.choose_telemetry();
    let cancel = CancelToken::default();
    let c2 = cancel.clone();
    let t = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(1500));
        c2.cancel();
    });
    let e = f
        .svc
        .preview(
            &f.request(&format!("{}/slow", slow.url())),
            &cancel,
            &mut |_| {},
        )
        .unwrap_err();
    t.join().unwrap();
    assert_eq!(e.code, "AMS-SKL-010");
    assert_eq!(f.gw.staging_folders(), 0);
    assert!(on_disk(&f.root()).is_empty(), "no partial skill folder");
}

#[test]
fn find_and_a_git_source_work_through_the_service_with_fake_sources() {
    let search = FakeHttp::start(Arc::new(|_p: &str| {
        (
            200,
            "application/json".to_owned(),
            br#"{"skills":[{"id":"o/r/s","source":"o/r","skillId":"s","name":"s","installs":1500}]}"#.to_vec(),
            Duration::ZERO,
        )
    }));
    let f = fx_with(None, &[("SKILLS_API_URL", &search.url())], None);
    f.choose_telemetry();
    let v = f
        .svc
        .find("anything", &CancelToken::default(), &mut |_| {})
        .unwrap();
    assert_eq!(v.hits.len(), 1);
    assert_eq!(v.hits[0].installs, 1500);
    assert_eq!(f.gw.staging_folders(), 0);

    let repos = f.sb.p("repos");
    let work = f.sb.p("gitwork");
    benign(&work, "git-skill");
    make_bare_repo(&work, &repos, "repo");
    let (_srv, port) = start_git_server(&repos, &f.sb.root);
    let url = format!("http://127.0.0.1:{port}/repo.git");
    // an http source needs the confirmation of AMS-D62
    let mut req = f.request(&url);
    req.allow_insecure_source = false;
    assert_eq!(
        f.svc
            .preview(&req, &CancelToken::default(), &mut |_| {})
            .unwrap_err()
            .code,
        "AMS-SKL-005"
    );
    let v = f
        .svc
        .preview(&f.request(&url), &CancelToken::default(), &mut |_| {})
        .unwrap();
    assert!(!v.blocked, "{:?}", v.findings);
    let p = f.svc.plan_install(v.id).unwrap().remove(0);
    f.svc
        .confirm_skill_plan(p.plan, p.token, &p.required_acks, false, false)
        .unwrap();
    f.svc
        .apply_skill_plan(p.plan, &CancelToken::default())
        .unwrap();
    assert!(f.root().join("git-skill/SKILL.md").is_file());
    let row = &f.svc.installed().unwrap().rows[0];
    assert!(row.source.as_ref().unwrap().as_str().starts_with("git "));
}

// ---------------------------------------------------------------------------------------------
// A runner whose output shape changed (a fake `cli.mjs` in a fake runner folder)

fn fake_runner(sb: &Sandbox, add_stdout: &str, add_exit: i32, extra_js: &str) -> PathBuf {
    let dir = sb.p("fake-runner");
    write(
        &dir.join("node_modules/skills/package.json"),
        "{\"name\":\"skills\",\"version\":\"1.11.0\"}",
    );
    let js = format!(
        "const a = process.argv.slice(2);\nif (a[0] === '--version') {{ console.log('1.11.0'); process.exit(0); }}\n{extra_js}\nif (a[0] === 'add') {{ console.log({}); process.exit({add_exit}); }}\nprocess.exit(0);\n",
        serde_json::to_string(add_stdout).unwrap()
    );
    write(&dir.join("node_modules/skills/bin/cli.mjs"), &js);
    dir
}

#[test]
fn a_zero_exit_with_a_changed_output_shape_is_a_contract_change_through_the_real_process_path() {
    for (out, code) in [
        ("{\"ok\":true}", "AMS-SKL-015"),
        ("[{\"name\":\"demo\"}]", "AMS-SKL-015"),
        ("Installed 1 skill", "AMS-SKL-015"),
        (
            "[{\"name\":\"demo\",\"status\":\"installed\",\"source\":\"x\",\"ref\":null,\"hash\":\"h\",\"path\":\"p\",\"scope\":\"global\",\"agents\":[\"codex\"],\"mode\":\"symlink\",\"security\":null}]",
            "AMS-SKL-015",
        ),
    ] {
        let sb0 = Sandbox::new("fake-runner-dir");
        let dir = fake_runner(&sb0, out, 0, "");
        let f = fx_with(Some(dir), &[], None);
        f.choose_telemetry();
        let src = f.sb.p("pkgs/demo");
        benign(&src, "demo");
        let e = f
            .svc
            .preview(
                &f.request(&src.display().to_string()),
                &CancelToken::default(),
                &mut |_| {},
            )
            .unwrap_err();
        assert_eq!(e.code, code, "{out}");
        assert_eq!(f.gw.staging_folders(), 0);
        assert!(on_disk(&f.root()).is_empty());
    }
}

#[test]
fn an_install_the_runner_reports_as_installed_but_exits_one_is_a_failed_mutation() {
    let sb0 = Sandbox::new("fake-runner-dir");
    let installed = "[{\"name\":\"demo\",\"status\":\"installed\",\"source\":\"x\",\"ref\":null,\"hash\":\"h\",\"path\":\"p\",\"scope\":\"global\",\"agents\":[\"codex\"],\"mode\":\"copy\",\"security\":null}]";
    let dir = fake_runner(&sb0, installed, 1, "");
    let f = fx_with(Some(dir), &[], None);
    f.choose_telemetry();
    let src = f.sb.p("pkgs/demo");
    benign(&src, "demo");
    let e = f
        .svc
        .preview(
            &f.request(&src.display().to_string()),
            &CancelToken::default(),
            &mut |_| {},
        )
        .unwrap_err();
    assert_eq!(e.code, "AMS-SKL-021");
    assert_eq!(f.gw.staging_folders(), 0);
    assert!(on_disk(&f.root()).is_empty());
}

#[test]
fn a_runner_that_prints_more_than_the_limit_is_stopped_and_a_wrong_pin_is_reported() {
    let sb0 = Sandbox::new("fake-runner-dir");
    let dir = fake_runner(
        &sb0,
        "x",
        0,
        "if (a[0] === 'add') { for (let i = 0; i < 4000; i++) console.log('x'.repeat(200)); }",
    );
    let f = fx_with(Some(dir), &[], None);
    f.choose_telemetry();
    let src = f.sb.p("pkgs/demo");
    benign(&src, "demo");
    let e = f
        .svc
        .preview(
            &f.request(&src.display().to_string()),
            &CancelToken::default(),
            &mut |_| {},
        )
        .unwrap_err();
    assert_eq!(e.code, "AMS-SKL-011");
    // a runner folder of another version
    let sb1 = Sandbox::new("fake-runner-dir");
    let wrong = sb1.p("w");
    write(
        &wrong.join("node_modules/skills/package.json"),
        "{\"name\":\"skills\",\"version\":\"1.12.0\"}",
    );
    write(
        &wrong.join("node_modules/skills/bin/cli.mjs"),
        "console.log('1.12.0')",
    );
    let g = fx_with(Some(wrong), &[], None);
    let st = g.svc.runner_status().unwrap();
    assert_eq!(
        st.state,
        ams_core::skills::view::RunnerStateView::RunnerVersionMismatch
    );
    g.choose_telemetry();
    let e = g
        .svc
        .preview(
            &g.request(&src.display().to_string()),
            &CancelToken::default(),
            &mut |_| {},
        )
        .unwrap_err();
    assert_eq!(e.code, "AMS-SKL-004");
}

// ---------------------------------------------------------------------------------------------

/// Installs one skill into the real Codex skill root through the same service and removes it again. It
/// writes the real profile, so it needs the owner's yes per run (AMS-D102).
///
/// Command, from `RustSlint\`, after `cargo xtask profile-backup <dest>`:
/// `cargo test -p ams-platform --test skills_flow a_real_install_into_the_codex_root -- --ignored --nocapture`
///
/// Environment: the inherited one. The runner is installed offline into a sandbox under `%TEMP%` and runs with
/// a staged home; the folder engine writes the skill root of the Codex CLI row.
///
/// What it may change: it creates `%USERPROFILE%\.agents\skills\ams-owner-check` (and the folder
/// `%USERPROFILE%\.agents\skills` when it is missing, one level), and the snapshot and lock files under a
/// sandbox. Kiro agents read this folder through junctions: run it while no Kiro agent runs.
///
/// Rollback: the test removes the folder again through a reviewed remove plan. If it stops half way, delete
/// `%USERPROFILE%\.agents\skills\ams-owner-check` and run `cargo xtask profile-diff <dest>`.
#[test]
#[ignore = "needs the owner's yes per run"]
fn a_real_install_into_the_codex_root() {
    let real = PathBuf::from(std::env::var("USERPROFILE").expect("USERPROFILE"));
    let f = fx_full(None, &[], None, Some(real));
    f.choose_telemetry();
    let src = f.sb.p("pkgs/ams-owner-check");
    benign(&src, "ams-owner-check");
    f.install(&src);
    assert!(f.root().join("ams-owner-check/SKILL.md").is_file());
    let sref = SkillRef {
        target: SkillTargetId(1),
        name: "ams-owner-check".into(),
    };
    let plan = f.svc.plan_remove(&sref).unwrap();
    f.svc
        .confirm_skill_plan(plan.plan, plan.token, &plan.required_acks, false, false)
        .unwrap();
    f.svc
        .apply_skill_plan(plan.plan, &CancelToken::default())
        .unwrap();
    assert!(!f.root().join("ams-owner-check").exists());
}
