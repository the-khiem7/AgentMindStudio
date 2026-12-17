//! The mutation engine writing skill folders through the real platform ports (`FolderAccess`,
//! `FileSnapshots`, `FileDiscover`, `FileWrite`) in a sandbox under `%TEMP%`: install, update and
//! remove with 1, 100 and 1,000 files, a failure injected at every step of the staged write, a
//! process that dies between steps and is recovered at the next start, an outside edit, a link in the
//! tree, rollback to the exact tree, reapplying, and the caps before any write. The journal is the
//! in-memory one of `ams-core`; the database journal has its own tests in `ams-store`.
//!
//! The last test needs a real client and is ignored: it needs the owner's yes per run.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::collections::BTreeMap;
use std::panic::AssertUnwindSafe;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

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
use ams_core::error::{ApplyError, EngineError, Recovery};
use ams_core::folder::{FolderApplyReport, FolderRequest, FolderReview};
use ams_core::mode::ModeSwitch;
use ams_core::ops::OpState;
use ams_core::plan::TargetRef;
use ams_core::process::CancelToken;
use ams_core::tree::{CandidateTree, FileChangeKind, TreeCaps};
use ams_core::txfakes::{FakeClock, FakeJournal, Spy};
use ams_core::txports::{AuditResult, JournalPort, PathProgress};
use ams_platform::filediscover::FileDiscover;
use ams_platform::filesnap::FileSnapshots;
use ams_platform::filewrite::FileWrite;
use ams_platform::folderwrite::{FolderAccess, FolderFault, FolderPoint};
use ams_platform::fsx::{create_junction, verbatim};
use ams_platform::sandbox::Sandbox;
use ams_registry::Registry;
use sha2::{Digest, Sha256};

use common::*;

/// A test seam of the folder port, shared by the engines of one test.
type Hook = Arc<dyn Fn(FolderPoint, &Path) -> Option<FolderFault> + Send + Sync>;

struct NoRead;
impl Reader for NoRead {
    fn read(&self, _: &ObservationSet) -> Result<ReadOutput, AdapterError> {
        Ok(ReadOutput::default())
    }
}

fn descriptor(verified: bool) -> AdapterDescriptor {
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
            verified,
            verified_client_range: verified.then(range),
            proof_tests: if verified {
                vec!["TST-41".into()]
            } else {
                vec![]
            },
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
    engine: Engine,
    journal: Arc<FakeJournal>,
    snapshots: Arc<FileSnapshots>,
    registry: Arc<Registry>,
    spy: Arc<Spy>,
    clock: Arc<FakeClock>,
    target: TargetRef,
}

fn win_sp(sb: &Sandbox, rel: &str) -> PathBuf {
    win(&sb.p(rel))
}

fn make_engine(
    sb: &Sandbox,
    registry: &Arc<Registry>,
    journal: &Arc<FakeJournal>,
    snapshots: &Arc<FileSnapshots>,
    clock: &Arc<FakeClock>,
    hook: Option<Hook>,
) -> Engine {
    let home = win_sp(sb, "home");
    let env = EnvSnapshot::new(
        Some(&home.to_string_lossy()),
        Some(&home.join("AppData").to_string_lossy()),
        &[],
    );
    let mut folders =
        FolderAccess::new(registry.clone(), env.clone(), win_sp(sb, "ams-data/locks"))
            .with_lock_wait(Duration::from_millis(200));
    if let Some(h) = hook {
        folders = folders.with_hook(move |p, f| h(p, f));
    }
    let ports = Ports {
        discover: Arc::new(FileDiscover::new(registry.clone(), env)),
        write: Arc::new(FileWrite::new(win_sp(sb, "ams-data/locks"))),
        snapshots: snapshots.clone(),
        journal: journal.clone(),
        clock: clock.clone(),
    };
    let auth = ModeSwitch::grant_write_after_confirmation();
    Engine::new(registry.clone(), ports, &auth)
        .with_versions(Arc::new(ams_core::versions::StaticVersions::inside(
            registry,
        )))
        .with_folders(Arc::new(folders))
}

fn fx_with(verified: bool, hook: Option<Hook>) -> Fx {
    DESC.with(|c| *c.borrow_mut() = Some(descriptor(verified)));
    let sb = Sandbox::new("e2e");
    std::fs::create_dir_all(verbatim(&win_sp(&sb, "home/.client/skills"))).unwrap();
    let registry = Arc::new(Registry::new(&[entry]).unwrap());
    let spy = Spy::new();
    let clock = FakeClock::new(1_800_000_000);
    let journal = Arc::new(FakeJournal::new(spy.clone()));
    let snapshots = Arc::new(FileSnapshots::new(
        win_sp(&sb, "ams-data/snapshots"),
        clock.clone(),
        Default::default(),
    ));
    let engine = make_engine(&sb, &registry, &journal, &snapshots, &clock, hook);
    Fx {
        sb,
        engine,
        journal,
        snapshots,
        registry,
        spy,
        clock,
        target: TargetRef {
            adapter: AdapterId("test".into()),
            surface: SurfaceId("s1".into()),
            source: SourceId("skills".into()),
        },
    }
}

fn fx() -> Fx {
    fx_with(true, None)
}

fn skill_root(f: &Fx) -> PathBuf {
    win_sp(&f.sb, "home/.client/skills")
}

fn manifest(name: &str, salt: &str) -> Vec<u8> {
    format!("---\nname: {name}\ndescription: {salt}\n---\nbody\n").into_bytes()
}

/// `n` files: the manifest, then files over ten subfolders.
fn make_tree(name: &str, n: usize, salt: &str) -> CandidateTree {
    let mut files = vec![("SKILL.md".to_owned(), manifest(name, salt))];
    for i in 1..n {
        files.push((
            format!("d{}/f{i}.txt", i % 10),
            format!("{salt}-{i}-{}", "x".repeat(i % 40)).into_bytes(),
        ));
    }
    CandidateTree::new(files).unwrap()
}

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

fn expected(t: &CandidateTree) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for (rel, b) in t.iter() {
        let mut parts: Vec<&str> = rel.split('/').collect();
        parts.pop();
        let mut acc = String::new();
        for p in parts {
            acc = if acc.is_empty() {
                p.to_owned()
            } else {
                format!("{acc}/{p}")
            };
            out.insert(format!("{acc}/"), String::new());
        }
        out.insert(rel.clone(), ams_core::snapshot::hex(&Sha256::digest(b)));
    }
    out
}

/// Names next to the skill root and in it, other than the named folders.
fn strays(f: &Fx, keep: &[&str]) -> Vec<String> {
    let root = skill_root(f);
    let mut v = Vec::new();
    for dir in [root.clone(), root.parent().unwrap().to_path_buf()] {
        for e in std::fs::read_dir(verbatim(&dir)).unwrap().flatten() {
            let n = e.file_name().to_string_lossy().into_owned();
            if keep.contains(&n.as_str()) || n == "skills" {
                continue;
            }
            v.push(n);
        }
    }
    v.sort();
    v
}

impl Fx {
    fn install(&self, name: &str, t: CandidateTree) -> Result<FolderReview, EngineError> {
        self.engine.create_folder_plan(FolderRequest::Install {
            target: self.target.clone(),
            name: name.into(),
            tree: t,
        })
    }
    fn update(&self, name: &str, t: CandidateTree) -> Result<FolderReview, EngineError> {
        self.engine.create_folder_plan(FolderRequest::Update {
            target: self.target.clone(),
            name: name.into(),
            tree: t,
        })
    }
    fn remove(&self, name: &str) -> Result<FolderReview, EngineError> {
        self.engine.create_folder_plan(FolderRequest::Remove {
            target: self.target.clone(),
            name: name.into(),
        })
    }
    fn run(&self, r: &FolderReview) -> Result<FolderApplyReport, ApplyError> {
        self.run_on(&self.engine, r)
    }
    fn run_on(&self, e: &Engine, r: &FolderReview) -> Result<FolderApplyReport, ApplyError> {
        let acks = r.plan.required_acks();
        e.confirm_folder(r.plan.id, r.token, &acks, r.plan.needs_package_confirmation)
            .map_err(ApplyError::from)?;
        e.apply_folder(r.plan.id, &CancelToken::default(), &mut |_| {})
    }
    fn folder(&self, name: &str) -> PathBuf {
        skill_root(self).join(name)
    }
}

#[test]
fn install_update_and_remove_through_the_engine_with_1_100_and_1000_files() {
    for n in [1usize, 100, 1000] {
        let f = fx();
        let v1 = make_tree("alpha", n, "one");
        let t0 = Instant::now();
        let r = f.install("alpha", v1.clone()).unwrap();
        let d_plan = t0.elapsed();
        assert_eq!(r.plan.changes.len(), n);
        assert!(r.plan.changes.iter().all(|c| c.kind == FileChangeKind::Add));
        assert!(!f.folder("alpha").exists(), "planning wrote nothing");
        let t1 = Instant::now();
        let rep = f.run(&r).unwrap();
        let d_install = t1.elapsed();
        assert_eq!(rep.result, AuditResult::Succeeded);
        assert_eq!(on_disk(&f.folder("alpha")), expected(&v1), "{n}: install");
        let rec = f.journal.load(rep.operation).unwrap();
        assert_eq!(rec.state, OpState::Succeeded);
        assert_eq!(rec.paths.len(), n);
        assert!(
            rec.paths
                .iter()
                .all(|p| p.progress == PathProgress::Verified)
        );

        // update: a share of the files changed, one removed, one added
        let mut files: Vec<(String, Vec<u8>)> = v1
            .iter()
            .enumerate()
            .filter(|(i, _)| *i == 0 || i % 9 != 4)
            .map(|(i, (p, b))| {
                let mut b = b.clone();
                if i % 4 == 1 {
                    b.extend_from_slice(b"-v2");
                }
                (p.clone(), b)
            })
            .collect();
        files.push(("added/new.md".to_owned(), b"new".to_vec()));
        let v2 = CandidateTree::new(files).unwrap();
        let u = f.update("alpha", v2.clone()).unwrap();
        let t2 = Instant::now();
        let rep2 = f.run(&u).unwrap();
        let d_update = t2.elapsed();
        assert_eq!(on_disk(&f.folder("alpha")), expected(&v2), "{n}: update");
        assert!(rep2.snapshot.is_some());

        let rm = f.remove("alpha").unwrap();
        let t3 = Instant::now();
        f.run(&rm).unwrap();
        let d_remove = t3.elapsed();
        assert!(!f.folder("alpha").exists(), "{n}: remove");
        assert!(strays(&f, &[]).is_empty(), "{:?}", strays(&f, &[]));
        eprintln!(
            "TIMING engine skill folder, {n} files: plan {} ms, install {} ms, update {} ms, remove {} ms",
            d_plan.as_millis(),
            d_install.as_millis(),
            d_update.as_millis(),
            d_remove.as_millis()
        );
    }
}

/// Every point where a failure is injected, in the order of the write.
const POINTS: [FolderPoint; 12] = [
    FolderPoint::AfterLock,
    FolderPoint::AfterRecheck,
    FolderPoint::AfterStageFile(0),
    FolderPoint::StageBuilt,
    FolderPoint::StageVerified,
    FolderPoint::BeforeFinalRecheck,
    FolderPoint::BeforeMoveAside,
    FolderPoint::AfterMoveAside,
    FolderPoint::BeforeMoveIn,
    FolderPoint::AfterMoveIn,
    FolderPoint::AfterVerify,
    FolderPoint::BeforeCleanup,
];

#[test]
fn a_failure_at_every_step_of_an_update_leaves_the_old_tree_byte_identical() {
    for point in POINTS {
        let armed = Arc::new(AtomicBool::new(false));
        let a2 = armed.clone();
        let f = fx_with(
            true,
            Some(Arc::new(move |p, _| {
                (p == point && a2.load(Ordering::SeqCst)).then_some(FolderFault::Fail(112))
            })),
        );
        let old = make_tree("alpha", 40, "old");
        f.run(&f.install("alpha", old.clone()).unwrap()).unwrap();
        let before = on_disk(&f.folder("alpha"));
        assert_eq!(before, expected(&old));
        let u = f.update("alpha", make_tree("alpha", 25, "new")).unwrap();
        armed.store(true, Ordering::SeqCst);
        let r = f.run(&u);
        armed.store(false, Ordering::SeqCst);
        if point == FolderPoint::BeforeCleanup {
            // the new tree is in place and verified: only the removal of the old folder failed
            r.unwrap();
            assert_eq!(
                on_disk(&f.folder("alpha")),
                expected(&make_tree("alpha", 25, "new"))
            );
            assert!(
                strays(&f, &["alpha"]).is_empty(),
                "the engine sweeps the old folder"
            );
            continue;
        }
        let err = r.expect_err("the update must fail");
        assert_eq!(
            on_disk(&f.folder("alpha")),
            before,
            "{point:?}: the old tree is not byte identical"
        );
        assert!(
            strays(&f, &["alpha"]).is_empty(),
            "{point:?}: {:?}",
            strays(&f, &["alpha"])
        );
        let rec = f.journal.load(err.operation.unwrap()).unwrap();
        assert!(
            matches!(rec.state, OpState::Recovered | OpState::Failed),
            "{point:?}: {:?}",
            rec.state
        );
        assert_ne!(err.recovery, Recovery::Partial, "{point:?}");
        // the folder is usable again
        let again = f.update("alpha", make_tree("alpha", 25, "new")).unwrap();
        f.run(&again).unwrap();
        assert_eq!(
            on_disk(&f.folder("alpha")),
            expected(&make_tree("alpha", 25, "new"))
        );
    }
}

#[test]
fn a_failure_at_every_step_of_an_install_leaves_nothing_behind() {
    for point in POINTS {
        if point == FolderPoint::BeforeCleanup || point == FolderPoint::AfterMoveAside {
            continue; // an install has no old folder to clean up or to move aside
        }
        let armed = Arc::new(AtomicBool::new(true));
        let a2 = armed.clone();
        let f = fx_with(
            true,
            Some(Arc::new(move |p, _| {
                (p == point && a2.load(Ordering::SeqCst)).then_some(FolderFault::Fail(5))
            })),
        );
        let err = f
            .run(&f.install("alpha", make_tree("alpha", 10, "n")).unwrap())
            .expect_err("must fail");
        assert!(!f.folder("alpha").exists(), "{point:?}");
        assert!(
            strays(&f, &[]).is_empty(),
            "{point:?}: {:?}",
            strays(&f, &[])
        );
        let rec = f.journal.load(err.operation.unwrap()).unwrap();
        assert!(
            matches!(rec.state, OpState::Recovered | OpState::Failed),
            "{point:?}"
        );
    }
}

#[test]
fn a_process_that_dies_at_a_step_is_recovered_at_the_next_start_to_the_exact_old_tree() {
    for point in [
        FolderPoint::StageVerified,
        FolderPoint::AfterMoveAside,
        FolderPoint::BeforeMoveIn,
        FolderPoint::AfterMoveIn,
        FolderPoint::AfterVerify,
        FolderPoint::BeforeCleanup,
    ] {
        let armed = Arc::new(AtomicBool::new(false));
        let a2 = armed.clone();
        let f = fx_with(
            true,
            Some(Arc::new(move |p, _| {
                if p == point && a2.load(Ordering::SeqCst) {
                    // the process dies here: nothing after this line runs
                    std::panic::resume_unwind(Box::new("simulated crash"));
                }
                None
            })),
        );
        let old = make_tree("alpha", 30, "old");
        f.run(&f.install("alpha", old.clone()).unwrap()).unwrap();
        let before = on_disk(&f.folder("alpha"));
        let u = f.update("alpha", make_tree("alpha", 12, "new")).unwrap();
        armed.store(true, Ordering::SeqCst);
        let died = std::panic::catch_unwind(AssertUnwindSafe(|| f.run(&u)));
        assert!(died.is_err(), "{point:?}: the crash unwinds");
        armed.store(false, Ordering::SeqCst);

        // a new process over the same disk, journal and snapshots
        let engine2 = make_engine(&f.sb, &f.registry, &f.journal, &f.snapshots, &f.clock, None);
        let open = engine2.startup().unwrap();
        assert_eq!(open.len(), 1, "{point:?}");
        let rep = engine2.recover(open[0]).unwrap();
        assert_eq!(rep.result, AuditResult::Recovered, "{point:?}");
        assert_eq!(
            on_disk(&f.folder("alpha")),
            before,
            "{point:?}: the old tree is not byte identical after recovery"
        );
        assert!(
            strays(&f, &["alpha"]).is_empty(),
            "{point:?}: {:?}",
            strays(&f, &["alpha"])
        );
        assert_eq!(f.journal.load(open[0]).unwrap().state, OpState::Recovered);
        let _ = &f.spy;
    }
}

#[test]
fn rollback_restores_the_exact_tree_and_the_restore_of_an_install_removes_it() {
    let f = fx();
    let v1 = make_tree("alpha", 120, "one");
    let first = f.run(&f.install("alpha", v1.clone()).unwrap()).unwrap();
    let original = on_disk(&f.folder("alpha"));
    let v2 = make_tree("alpha", 60, "two");
    let second = f.run(&f.update("alpha", v2.clone()).unwrap()).unwrap();
    assert_eq!(on_disk(&f.folder("alpha")), expected(&v2));

    let restore = f
        .engine
        .create_folder_plan(FolderRequest::Restore {
            operation: second.operation,
        })
        .unwrap();
    f.run(&restore).unwrap();
    assert_eq!(
        on_disk(&f.folder("alpha")),
        original,
        "the exact tree is back"
    );
    assert_eq!(on_disk(&f.folder("alpha")), expected(&v1));

    let undo = f
        .engine
        .create_folder_plan(FolderRequest::Restore {
            operation: first.operation,
        })
        .unwrap();
    f.run(&undo).unwrap();
    assert!(!f.folder("alpha").exists());
    assert!(strays(&f, &[]).is_empty());
}

#[test]
fn reapplying_changes_nothing_and_an_identical_plan_has_nothing_to_do() {
    let f = fx();
    let r = f.install("alpha", make_tree("alpha", 30, "one")).unwrap();
    f.run(&r).unwrap();
    let disk = on_disk(&f.folder("alpha"));
    let again = f
        .engine
        .apply_folder(r.plan.id, &CancelToken::default(), &mut |_| {})
        .unwrap();
    assert_eq!(again.result, AuditResult::NoChange);
    assert_eq!(on_disk(&f.folder("alpha")), disk);
    assert!(matches!(
        f.update("alpha", make_tree("alpha", 30, "one")),
        Err(EngineError::NothingToDo)
    ));
    assert_eq!(
        f.journal.audits().len(),
        1,
        "the reapply opened no second operation"
    );
}

#[test]
fn an_outside_edit_aborts_and_is_never_overwritten() {
    // after the plan, before the apply
    let f = fx();
    f.run(&f.install("alpha", make_tree("alpha", 20, "old")).unwrap())
        .unwrap();
    let u = f.update("alpha", make_tree("alpha", 10, "new")).unwrap();
    put(
        &f.folder("alpha").join("d3").join("f3.txt"),
        b"typed by hand",
    );
    let edited = on_disk(&f.folder("alpha"));
    let err = f.run(&u).expect_err("abort");
    assert!(
        matches!(err.error, EngineError::ExternalChange),
        "{:?}",
        err.error
    );
    assert_eq!(on_disk(&f.folder("alpha")), edited);
    assert!(strays(&f, &["alpha"]).is_empty());

    // between the last recheck and the rename
    let armed = Arc::new(AtomicBool::new(false));
    let a2 = armed.clone();
    let g = fx_with(
        true,
        Some(Arc::new(move |p, folder| {
            if p == FolderPoint::BeforeMoveAside && a2.swap(false, Ordering::SeqCst) {
                std::fs::write(
                    verbatim(&folder.join("d1").join("f1.txt")),
                    b"saved just now",
                )
                .unwrap();
            }
            None
        })),
    );
    g.run(&g.install("alpha", make_tree("alpha", 20, "old")).unwrap())
        .unwrap();
    let u = g.update("alpha", make_tree("alpha", 10, "new")).unwrap();
    armed.store(true, Ordering::SeqCst);
    let err = g.run(&u).expect_err("abort");
    assert!(
        matches!(err.error, EngineError::ExternalChange),
        "{:?}",
        err.error
    );
    assert_eq!(
        std::fs::read(verbatim(&g.folder("alpha").join("d1").join("f1.txt"))).unwrap(),
        b"saved just now"
    );
    assert!(
        strays(&g, &["alpha"]).is_empty(),
        "{:?}",
        strays(&g, &["alpha"])
    );
}

#[test]
fn a_link_in_the_tree_blocks_the_write_before_anything_changes() {
    let f = fx();
    f.run(&f.install("alpha", make_tree("alpha", 10, "old")).unwrap())
        .unwrap();
    let outside = win_sp(&f.sb, "outside");
    put(&outside.join("precious.txt"), b"do not touch");
    let before = on_disk(&f.folder("alpha"));
    // a link that exists when the plan is made
    create_junction(&win(&f.folder("alpha").join("refs")), &win(&outside)).unwrap();
    let linked = on_disk(&f.folder("alpha"));
    assert!(matches!(
        f.update("alpha", make_tree("alpha", 5, "new")),
        Err(EngineError::LinkedSource)
    ));
    assert!(matches!(f.remove("alpha"), Err(EngineError::LinkedSource)));
    assert_eq!(on_disk(&f.folder("alpha")), linked);
    assert_eq!(get(&outside.join("precious.txt")), b"do not touch");

    // a link that appears after the plan
    std::fs::remove_dir(verbatim(&win(&f.folder("alpha").join("refs")))).unwrap();
    assert_eq!(on_disk(&f.folder("alpha")), before);
    let u = f.update("alpha", make_tree("alpha", 5, "new")).unwrap();
    create_junction(&win(&f.folder("alpha").join("sneaky")), &win(&outside)).unwrap();
    let err = f.run(&u).expect_err("blocked");
    assert!(
        matches!(err.error, EngineError::LinkedSource),
        "{:?}",
        err.error
    );
    assert_eq!(get(&outside.join("precious.txt")), b"do not touch");
    assert!(strays(&f, &["alpha"]).is_empty());

    // the folder to install over is a link
    let g = fx();
    let target = win_sp(&g.sb, "outside2");
    put(&target.join("SKILL.md"), b"outside skill");
    create_junction(&win(&g.folder("beta")), &win(&target)).unwrap();
    assert!(matches!(
        g.install("beta", make_tree("beta", 2, "n")),
        Err(EngineError::LinkedSource)
    ));
    assert_eq!(get(&target.join("SKILL.md")), b"outside skill");
}

#[test]
fn the_caps_refuse_an_oversized_package_before_any_write() {
    let f = fx();
    let big_count = CandidateTree::new(
        (0..7001)
            .map(|i| {
                (
                    if i == 0 {
                        "SKILL.md".to_owned()
                    } else {
                        format!("f{i}")
                    },
                    manifest("alpha", "c"),
                )
            })
            .collect::<Vec<_>>(),
    )
    .unwrap();
    let big_file = CandidateTree::new(vec![(
        "SKILL.md".to_owned(),
        vec![b'y'; 8 * 1024 * 1024 + 1],
    )])
    .unwrap();
    let deep = CandidateTree::new(vec![
        ("SKILL.md".to_owned(), manifest("alpha", "c")),
        ("a/b/c/d/e/f/g/h/i/j/k/l/m/n.md".to_owned(), b"x".to_vec()),
    ])
    .unwrap();
    for (t, reason) in [
        (big_count, "caps-files"),
        (big_file, "caps-file-size"),
        (deep, "caps-depth"),
    ] {
        match f.install("alpha", t) {
            Err(EngineError::SourceBlocked { reason: r }) => assert_eq!(r, reason),
            other => panic!("{reason}: {other:?}"),
        }
    }
    // the total cap, with a smaller cap for speed
    let small = TreeCaps {
        max_total_bytes: 10_000,
        ..TreeCaps::D58
    };
    let f2 = fx();
    let f2 = Fx {
        engine: f2.engine.with_tree_caps(small),
        ..f2
    };
    let total = CandidateTree::new(vec![
        ("SKILL.md".to_owned(), manifest("alpha", "c")),
        ("a.bin".to_owned(), vec![1u8; 6_000]),
        ("b.bin".to_owned(), vec![2u8; 6_000]),
    ])
    .unwrap();
    assert!(matches!(
        f2.install("alpha", total),
        Err(EngineError::SourceBlocked {
            reason: "caps-bytes"
        })
    ));
    for fx in [&f, &f2] {
        assert!(fx.journal.records().is_empty(), "no operation was opened");
        assert!(!fx.folder("alpha").exists());
        assert!(strays(fx, &[]).is_empty());
        assert!(
            !win_sp(&fx.sb, "ams-data/snapshots").exists(),
            "no snapshot was made"
        );
    }
    // a package at the confirmation thresholds needs the separate confirmation
    let g = fx();
    let r = g.install("alpha", make_tree("alpha", 301, "many")).unwrap();
    assert!(r.plan.needs_package_confirmation, "301 files is above 300");
    assert!(matches!(
        g.engine.confirm_folder(r.plan.id, r.token, &[], false),
        Err(EngineError::AckMissing)
    ));
    let h = fx();
    assert!(
        !h.install("alpha", make_tree("alpha", 300, "many"))
            .unwrap()
            .plan
            .needs_package_confirmation
    );
}

#[test]
fn an_unverified_declaration_and_a_missing_root_write_nothing() {
    let f = fx_with(false, None);
    assert!(matches!(
        f.install("alpha", make_tree("alpha", 2, "n")),
        Err(EngineError::NotWritable { rule: "unverified" })
    ));
    assert!(
        f.engine
            .offered_operations(&f.target, ArtifactKind::Skill)
            .is_empty()
    );
    assert!(strays(&f, &[]).is_empty());

    // the skill root and its parent do not exist: AMS creates no folder two levels deep
    let g = fx();
    std::fs::remove_dir(verbatim(&skill_root(&g))).unwrap();
    std::fs::remove_dir(verbatim(skill_root(&g).parent().unwrap())).unwrap();
    assert!(matches!(
        g.install("alpha", make_tree("alpha", 2, "n")),
        Err(EngineError::SourceBlocked {
            reason: "root-missing"
        })
    ));
    assert!(!skill_root(&g).exists());
}

#[test]
fn the_audit_and_the_journal_hold_hashes_and_codes_and_no_file_content() {
    let f = fx();
    let r = f
        .install(
            "alpha",
            CandidateTree::new(vec![
                ("SKILL.md".to_owned(), manifest("alpha", "d")),
                (
                    "notes.md".to_owned(),
                    b"correct horse battery staple".to_vec(),
                ),
            ])
            .unwrap(),
        )
        .unwrap();
    let rep = f.run(&r).unwrap();
    let text = format!(
        "{:?}{:?}{:?}{:?}",
        f.journal.records(),
        f.journal.audits(),
        f.journal.tree(rep.operation).unwrap(),
        r.plan
    );
    assert!(!text.contains("battery"));
    assert!(!text.contains("correct horse"));
}

/// Owner-run: a real client reads an installed skill folder.
///
/// needs the owner's yes per run. It starts a client program, which AMS tests never do on their
/// own, because a client may write outside the folder it is pointed at.
///
/// Command (PowerShell, from `RustSlint\`):
///
/// ```text
/// $env:AMS_OWNER_CLIENT_EXE = '<full path of the client executable>'
/// $env:AMS_OWNER_CLIENT_ARGS = '<arguments that list the skills the client sees>'
/// cargo test -p ams-platform --test folder_engine_real -- --ignored a_real_client_lists_the_installed_skill
/// ```
///
/// Environment the test sets for the child only: `HOME`, `USERPROFILE`, `CODEX_HOME`, `KIRO_HOME`
/// and `XDG_CONFIG_HOME` all point at a sandbox folder under `%TEMP%`; nothing else is changed. The
/// real profile is not named anywhere in the child's environment.
///
/// What it may change: files under the sandbox folder (the client may create its own state there)
/// and, if the client ignores the variables, files under the real profile. That second case is why
/// the run needs the owner's yes.
///
/// Rollback: the test deletes the sandbox when it ends. If the client wrote under the real profile,
/// the owner restores it from the snapshot folder of AMS or from the client's own backup; the test
/// prints the executable and the arguments it ran so the owner can see what to check.
///
/// Pass condition: the child exits with code 0 within 60 seconds and its output names the skill.
#[test]
#[ignore = "needs the owner's yes per run: starts a real client program"]
fn a_real_client_lists_the_installed_skill() {
    let (Some(exe), Some(args)) = (
        std::env::var_os("AMS_OWNER_CLIENT_EXE"),
        std::env::var("AMS_OWNER_CLIENT_ARGS").ok(),
    ) else {
        panic!("set AMS_OWNER_CLIENT_EXE and AMS_OWNER_CLIENT_ARGS (see the comment of this test)");
    };
    let f = fx();
    f.run(
        &f.install("ams-owner-check", make_tree("ams-owner-check", 3, "owner"))
            .unwrap(),
    )
    .unwrap();
    let home = win_sp(&f.sb, "home");
    let mut child = std::process::Command::new(&exe)
        .args(args.split_whitespace())
        .env("HOME", &home)
        .env("USERPROFILE", &home)
        .env("CODEX_HOME", home.join(".codex"))
        .env("KIRO_HOME", home.join(".kiro"))
        .env("XDG_CONFIG_HOME", home.join(".config"))
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    struct Kill(std::process::Child);
    impl Drop for Kill {
        fn drop(&mut self) {
            let _ = self.0.kill();
        }
    }
    let start = Instant::now();
    let status = loop {
        if let Some(s) = child.try_wait().unwrap() {
            break s;
        }
        assert!(
            start.elapsed() < Duration::from_secs(60),
            "the client did not exit in 60 s"
        );
        std::thread::sleep(Duration::from_millis(100));
    };
    let mut guard = Kill(child);
    let mut out = String::new();
    if let Some(mut s) = guard.0.stdout.take() {
        use std::io::Read;
        let _ = s.read_to_string(&mut out);
    }
    eprintln!("ran {exe:?} {args}");
    assert!(status.success());
    assert!(
        out.contains("ams-owner-check"),
        "the client output does not name the skill"
    );
}

// ------------------------------------------------------------------------------ missing skill root

/// A sandbox whose skill root does not exist; its parent folder does.
fn fx_without_root(hook: Option<Hook>) -> Fx {
    let f = fx_with(true, hook);
    std::fs::remove_dir(verbatim(&skill_root(&f))).unwrap();
    f
}

#[test]
fn an_install_creates_the_missing_root_one_level_and_a_restore_removes_it_again() {
    let f = fx_without_root(None);
    let t = make_tree("alpha", 3, "one");
    let r = f.install("alpha", t.clone()).unwrap();
    assert!(r.plan.new_root.is_some());
    assert!(!skill_root(&f).exists(), "planning created nothing");
    let rep = f.run(&r).unwrap();
    assert_eq!(rep.result, AuditResult::Succeeded);
    assert_eq!(on_disk(&f.folder("alpha")), expected(&t));
    assert_eq!(
        strays(&f, &["alpha"]),
        Vec::<String>::new(),
        "no staging or aside folder is left"
    );
    // the plan of the rollback gives the root back
    let undo = f
        .engine
        .create_folder_plan(FolderRequest::Restore {
            operation: rep.operation,
        })
        .unwrap();
    assert!(undo.plan.drop_root);
    f.run(&undo).unwrap();
    assert!(!skill_root(&f).exists(), "the empty root is gone again");
    assert!(skill_root(&f).parent().unwrap().exists());
}

#[test]
fn a_root_two_levels_deep_is_not_created() {
    let f = fx_without_root(None);
    std::fs::remove_dir(verbatim(skill_root(&f).parent().unwrap())).unwrap();
    assert!(matches!(
        f.install("alpha", make_tree("alpha", 1, "one")),
        Err(EngineError::SourceBlocked {
            reason: "root-missing"
        })
    ));
    assert!(
        !skill_root(&f).parent().unwrap().exists(),
        "nothing was created"
    );
}

#[test]
fn a_failed_write_and_a_crash_leave_no_root_behind() {
    // a failure after the root was created removes it again
    let f = fx_without_root(Some(Arc::new(|p, _| {
        (p == FolderPoint::StageVerified).then_some(FolderFault::Fail(112))
    })));
    let r = f.install("alpha", make_tree("alpha", 3, "one")).unwrap();
    assert!(f.run(&r).is_err());
    assert!(
        !skill_root(&f).exists(),
        "the root of the failed write is gone"
    );

    // a crash after the folder moved in: start-up recovery removes folder and root
    let g = fx_without_root(Some(Arc::new(|p, _| {
        if p == FolderPoint::AfterVerify {
            // the process dies here: nothing after this line runs
            std::panic::resume_unwind(Box::new("simulated crash"));
        }
        None
    })));
    let r = g.install("alpha", make_tree("alpha", 3, "one")).unwrap();
    let died = std::panic::catch_unwind(AssertUnwindSafe(|| g.run(&r)));
    assert!(died.is_err());
    assert!(g.folder("alpha").exists(), "the crash left the new folder");
    let engine = make_engine(&g.sb, &g.registry, &g.journal, &g.snapshots, &g.clock, None);
    let ops = engine.startup().unwrap();
    assert_eq!(ops.len(), 1);
    let rep = engine.recover(ops[0]).unwrap();
    assert_eq!(rep.result, AuditResult::Recovered);
    assert!(
        !skill_root(&g).exists(),
        "recovery removed the folder and the root"
    );
}

#[test]
fn a_root_somebody_filled_in_stays_when_the_install_is_rolled_back() {
    let f = fx_without_root(None);
    let r = f.install("alpha", make_tree("alpha", 2, "one")).unwrap();
    let rep = f.run(&r).unwrap();
    std::fs::create_dir_all(verbatim(&f.folder("mine"))).unwrap();
    std::fs::write(verbatim(&f.folder("mine").join("SKILL.md")), b"mine").unwrap();
    let undo = f
        .engine
        .create_folder_plan(FolderRequest::Restore {
            operation: rep.operation,
        })
        .unwrap();
    f.run(&undo).unwrap();
    assert!(f.folder("mine").join("SKILL.md").exists());
    assert!(!f.folder("alpha").exists());
}

#[test]
fn an_empty_sub_folder_is_not_part_of_a_tree_and_an_update_does_not_keep_it() {
    let f = fx();
    let v1 = make_tree("alpha", 3, "one");
    f.run(&f.install("alpha", v1.clone()).unwrap()).unwrap();
    // somebody makes an empty folder inside the skill: the observation does not see it
    let empty = f.folder("alpha").join("scratch");
    std::fs::create_dir_all(verbatim(&empty)).unwrap();
    let seen = f
        .engine
        .create_folder_plan(FolderRequest::Update {
            target: f.target.clone(),
            name: "alpha".into(),
            tree: v1.clone(),
        })
        .err();
    assert!(
        matches!(seen, Some(EngineError::NothingToDo)),
        "the tree is the same with or without the empty folder: {seen:?}"
    );
    // an update writes the files of the new tree; the empty folder is not carried over
    let v2 = make_tree("alpha", 3, "two");
    let u = f.update("alpha", v2.clone()).unwrap();
    assert!(u.plan.changes.iter().all(|c| !c.rel.contains("scratch")));
    f.run(&u).unwrap();
    assert_eq!(on_disk(&f.folder("alpha")), expected(&v2));
    assert!(!empty.exists());
}
