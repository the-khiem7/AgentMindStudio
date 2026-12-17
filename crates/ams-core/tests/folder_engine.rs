//! Folder targets in the engine over the in-memory fakes (AMS-D82 extended, AMS-D58, AMS-D38,
//! INV-7, INV-26): plans that list every file, the caps before any write, a failure at every named
//! point of the staged write, an outside edit, links, recovery after a crash, rollback of the exact
//! tree, idempotence, and the capability that decides which operations a target offers.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::panic::AssertUnwindSafe;
use std::sync::Arc;

use ams_adapter_api::capability::{
    CapabilityRow, Confidence, Maturity, Operation as CapOp, Preservation, Reload, SkillLayout,
    SkillWriteDecl, Support, VersionRange, WriteDecl,
};
use ams_adapter_api::error::AdapterError;
use ams_adapter_api::model::{
    AdapterDescriptor, AdapterId, ArtifactKind, Candidate, Format, ObservationSet, PlanOutput,
    PlanRequest, ReadOutput, ScopeKind, SourceDecl, SourceId, SourceShape, SurfaceId, Verification,
};
use ams_adapter_api::{AdapterEntry, Applier, CONTRACT_VERSION, Planner, Reader};
use ams_core::engine::Engine;
use ams_core::error::{EngineError, Recovery};
use ams_core::folder::{FolderRequest, FolderReview};
use ams_core::folderfakes::{FakeFolders, folder_digest};
use ams_core::folderports::ResolvedRoot;
use ams_core::mode::ModeSwitch;
use ams_core::ops::{OpState, Operation, OperationId, TargetPath};
use ams_core::plan::{ApplyEvent, TargetRef};
use ams_core::process::CancelToken;
use ams_core::tree::{CandidateTree, FileChangeKind, TreeCaps};
use ams_core::txfakes::{Rig, SimulatedCrash};
use ams_core::txports::{AuditResult, JournalPort, PathProgress, SnapshotPort};
use ams_registry::Registry;

const ROOT: &str = r"C:\Users\test\.client\skills";

struct NoRead;
impl Reader for NoRead {
    fn read(&self, _: &ObservationSet) -> Result<ReadOutput, AdapterError> {
        Ok(ReadOutput::default())
    }
}
struct NoPlan;
impl Planner for NoPlan {
    fn plan(&self, _: &PlanRequest<'_>) -> Result<PlanOutput, AdapterError> {
        Err(AdapterError::ValidationFailed { rule: "stub" })
    }
}
struct NoApply;
impl Applier for NoApply {
    fn apply(&self, _: &PlanOutput, _: &ObservationSet) -> Result<Candidate, AdapterError> {
        Err(AdapterError::ValidationFailed { rule: "stub" })
    }
    fn verify(&self, _: &PlanOutput, _: &ObservationSet) -> Result<Verification, AdapterError> {
        Err(AdapterError::ValidationFailed { rule: "stub" })
    }
}

fn range() -> VersionRange {
    VersionRange {
        min: "1.0.0".into(),
        max: "1.9.9".into(),
    }
}

/// One surface with a skill root and an MCP file; the flags decide what its rows declare.
fn descriptor(verified: bool, mcp_ops: &[CapOp]) -> AdapterDescriptor {
    let surface = SurfaceId("s1".into());
    AdapterDescriptor {
        id: AdapterId("test".into()),
        harness: "test".into(),
        contract: CONTRACT_VERSION,
        surfaces: vec![surface.clone()],
        sources: vec![
            SourceDecl {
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
            },
            SourceDecl {
                id: SourceId("cfg".into()),
                template: "$HOME/.client/mcp.json".into(),
                format: Format::Json,
                consumers: vec![surface.clone()],
                scope: ScopeKind::User,
                shape: SourceShape::File,
                suffix: None,
                label: None,
                deprecated: false,
                inside: None,
            },
        ],
        rows: vec![
            CapabilityRow {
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
            },
            CapabilityRow {
                surface: surface.clone(),
                artifact: ArtifactKind::McpServer,
                scope: ScopeKind::User,
                source: SourceId("cfg".into()),
                read: Support::Supported,
                read_confidence: Confidence::Verified,
                maturity: Maturity::Verified,
                reload: Reload::NewSession,
                write: Some(WriteDecl {
                    operations: mcp_ops.to_vec(),
                    verified_client_range: Some(range()),
                    schema_confidence: Confidence::Verified,
                    preservation: Preservation {
                        unknown_fields: true,
                        credential_bindings: true,
                        comments: true,
                    },
                    proof_tests: vec!["TST-41".into()],
                }),
                evidence: vec!["fixtures/test/mcp".into()],
            },
        ],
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
    let d = DESC.with(|c| c.borrow().clone()).expect("descriptor set");
    AdapterEntry {
        descriptor: d,
        tokens: Vec::new(),
        reader: Some(Box::new(NoRead)),
        planner: Some(Box::new(NoPlan)),
        applier: Some(Box::new(NoApply)),
    }
}

struct Fx {
    rig: Rig,
    folders: Arc<FakeFolders>,
    engine: Engine,
    target: TargetRef,
}

fn fx_with(verified: bool, mcp_ops: &[CapOp]) -> Fx {
    fx_versions(verified, mcp_ops, |r| {
        ams_core::versions::StaticVersions::inside(r)
    })
}

fn fx_versions(
    verified: bool,
    mcp_ops: &[CapOp],
    versions: impl FnOnce(&Registry) -> ams_core::versions::StaticVersions,
) -> Fx {
    DESC.with(|c| *c.borrow_mut() = Some(descriptor(verified, mcp_ops)));
    let registry = Arc::new(Registry::new(&[entry]).expect("valid registry"));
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
    let engine = Engine::new(registry.clone(), rig.ports(), &auth)
        .with_versions(Arc::new(versions(&registry)))
        .with_folders(folders.clone());
    Fx {
        rig,
        folders,
        engine,
        target: TargetRef {
            adapter: AdapterId("test".into()),
            surface: SurfaceId("s1".into()),
            source: SourceId("skills".into()),
        },
    }
}

fn fx() -> Fx {
    fx_with(true, &[CapOp::AddBinding, CapOp::RemoveBinding])
}

fn tree(files: &[(&str, &str)]) -> CandidateTree {
    CandidateTree::new(
        files
            .iter()
            .map(|(p, b)| ((*p).to_owned(), b.as_bytes().to_vec())),
    )
    .expect("valid tree")
}

fn skill(name: &str, extra: &[(&str, &str)]) -> CandidateTree {
    let manifest = format!("---\nname: {name}\ndescription: test\n---\nbody\n");
    let mut files = vec![("SKILL.md", manifest.as_str())];
    files.extend_from_slice(extra);
    tree(&files)
}

fn folder(name: &str) -> String {
    format!(r"{ROOT}\{name}")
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
    fn run(
        &self,
        r: &FolderReview,
    ) -> Result<ams_core::folder::FolderApplyReport, ams_core::error::ApplyError> {
        let big = r.plan.needs_package_confirmation;
        let acks: Vec<_> = r.plan.required_acks();
        self.engine
            .confirm_folder(r.plan.id, r.token, &acks, big)
            .map_err(ams_core::error::ApplyError::from)?;
        self.engine
            .apply_folder(r.plan.id, &CancelToken::default(), &mut |_: ApplyEvent| {})
    }
    /// Fails the next call of `point` (the spy counts calls from the start of the test).
    fn fail_next(&self, point: &str) {
        self.rig.spy.fail(point, self.rig.spy.count(point) + 1);
    }
    fn crash_next(&self, point: &str) {
        self.rig.spy.crash(point, self.rig.spy.count(point) + 1);
    }
    fn digest(&self, name: &str) -> String {
        folder_digest(&self.rig.disk, &folder(name))
    }
}

#[test]
fn an_install_lists_every_file_writes_the_tree_and_records_a_row_per_file() {
    let f = fx();
    let t = skill("alpha", &[("refs/a.md", "a"), ("refs/deep/b.md", "b")]);
    let review = f.install("alpha", t.clone()).expect("plan");
    assert_eq!(review.plan.changes.len(), 3);
    assert!(
        review
            .plan
            .changes
            .iter()
            .all(|c| c.kind == FileChangeKind::Add)
    );
    assert_eq!(review.plan.display, "$HOME/.client/skills/alpha");
    // planning wrote nothing
    assert!(f.rig.disk.files_under(&folder("alpha")).is_empty());
    assert_eq!(f.rig.spy.count("folder.write"), 0);

    let report = f.run(&review).expect("apply");
    assert_eq!(report.result, AuditResult::Succeeded);
    assert_eq!(report.reload, vec![Reload::RestartClient]);
    assert_eq!(report.snapshot, None, "an install has no old tree to keep");
    for (rel, bytes) in t.iter() {
        let on_disk = f
            .rig
            .disk
            .get(&format!("{}\\{}", folder("alpha"), rel.replace('/', "\\")));
        assert_eq!(on_disk.as_deref(), Some(bytes.as_slice()), "{rel}");
    }
    let rec = f.rig.journal.load(report.operation).expect("record");
    assert_eq!(rec.state, OpState::Succeeded);
    assert_eq!(rec.paths.len(), 3);
    assert!(
        rec.paths
            .iter()
            .all(|p| p.progress == PathProgress::Verified)
    );
    let tr = f
        .rig
        .journal
        .tree(report.operation)
        .expect("tree")
        .expect("some");
    assert_eq!(tr.before, None);
    assert_eq!(tr.after, Some(t.fp().digest()));
    assert_eq!((tr.before_files, tr.after_files), (0, 3));
    let audits = f.rig.journal.audits();
    assert_eq!(audits.len(), 1);
    assert_eq!(audits[0].result, AuditResult::Succeeded);
    assert_eq!(audits[0].paths.len(), 3);
}

#[test]
fn reapplying_is_a_no_op_and_a_second_identical_plan_has_nothing_to_do() {
    let f = fx();
    let review = f.install("alpha", skill("alpha", &[])).expect("plan");
    f.run(&review).expect("first apply");
    let before = f.digest("alpha");
    let writes = f.rig.spy.count("folder.write");
    let again = f
        .engine
        .apply_folder(review.plan.id, &CancelToken::default(), &mut |_| {})
        .expect("reapply");
    assert_eq!(again.result, AuditResult::NoChange);
    assert_eq!(
        f.rig.spy.count("folder.write"),
        writes,
        "no write on reapply"
    );
    assert_eq!(f.digest("alpha"), before);
    assert!(matches!(
        f.update("alpha", skill("alpha", &[])),
        Err(EngineError::NothingToDo)
    ));
    // installing over an installed folder needs a decision, it is not a silent overwrite
    assert!(matches!(
        f.install("alpha", skill("alpha", &[("x.md", "x")])),
        Err(EngineError::Conflict)
    ));
}

#[test]
fn an_update_lists_adds_changes_and_removes_and_leaves_the_rest_alone() {
    let f = fx();
    let r = f
        .install(
            "alpha",
            skill(
                "alpha",
                &[("keep.md", "k"), ("old.md", "o"), ("chg.md", "1")],
            ),
        )
        .expect("plan");
    f.run(&r).expect("install");
    let next = skill(
        "alpha",
        &[("keep.md", "k"), ("chg.md", "2"), ("new/n.md", "n")],
    );
    let u = f.update("alpha", next.clone()).expect("update plan");
    let kinds: Vec<_> = u
        .plan
        .changes
        .iter()
        .map(|c| (c.rel.as_str(), c.kind))
        .collect();
    assert_eq!(
        kinds,
        vec![
            ("chg.md", FileChangeKind::Change),
            ("new/n.md", FileChangeKind::Add),
            ("old.md", FileChangeKind::Remove)
        ]
    );
    let rep = f.run(&u).expect("update");
    assert!(rep.snapshot.is_some());
    let on_disk: Vec<_> = f
        .rig
        .disk
        .files_under(&folder("alpha"))
        .into_iter()
        .map(|(p, _)| p.0)
        .collect();
    assert_eq!(on_disk.len(), next.len());
    assert_eq!(f.digest("alpha"), folder_digest_of(&f, &next));
}

fn folder_digest_of(f: &Fx, t: &CandidateTree) -> String {
    // the digest of a folder holding exactly the tree `t`
    let scratch = ams_core::txfakes::FakeDisk::new();
    for (rel, b) in t.iter() {
        scratch.put(
            &format!("{}\\{}", folder("alpha"), rel.replace('/', "\\")),
            b,
        );
    }
    let _ = f;
    folder_digest(&scratch, &folder("alpha"))
}

#[test]
fn a_remove_deletes_the_folder_and_keeps_the_snapshot() {
    let f = fx();
    let r = f
        .install("alpha", skill("alpha", &[("a.md", "a")]))
        .expect("plan");
    f.run(&r).expect("install");
    let rm = f.remove("alpha").expect("remove plan");
    assert!(
        rm.plan
            .changes
            .iter()
            .all(|c| c.kind == FileChangeKind::Remove)
    );
    let rep = f.run(&rm).expect("remove");
    assert!(f.rig.disk.files_under(&folder("alpha")).is_empty());
    assert!(rep.snapshot.is_some());
    assert!(matches!(
        f.remove("alpha"),
        Err(EngineError::TargetNotFound)
    ));
}

/// Every named point of the staged write, in order.
const POINTS: [&str; 9] = [
    "folder.write",
    "folder.lock",
    "folder.recheck",
    "folder.stage",
    "folder.stage_verify",
    "folder.final_recheck",
    "folder.move_aside",
    "folder.move_in",
    "folder.verify",
];

#[test]
fn a_failure_at_every_step_leaves_the_old_tree_byte_identical() {
    for point in POINTS {
        let f = fx();
        let r = f
            .install("alpha", skill("alpha", &[("a.md", "a"), ("b/c.md", "c")]))
            .expect("plan");
        f.run(&r).expect("install");
        let old = f.digest("alpha");
        let u = f
            .update("alpha", skill("alpha", &[("a.md", "A!"), ("n.md", "n")]))
            .expect("update plan");
        f.fail_next(point);
        let err = f.run(&u).expect_err(point);
        assert_eq!(f.digest("alpha"), old, "{point}: old tree changed");
        assert_eq!(f.folders.aside_count(), 0, "{point}: aside folder left");
        let rec = f
            .rig
            .journal
            .load(err.operation.expect("operation"))
            .expect("record");
        assert!(
            matches!(rec.state, OpState::Recovered | OpState::Failed),
            "{point}: {:?}",
            rec.state
        );
        f.rig.spy.clear_faults();
        // the folder is usable again: the same update goes through
        let again = f
            .update("alpha", skill("alpha", &[("a.md", "A!"), ("n.md", "n")]))
            .expect("plan again");
        f.run(&again)
            .unwrap_or_else(|e| panic!("{point}: retry failed: {e}"));
    }
}

#[test]
fn a_failure_in_the_snapshot_or_the_journal_changes_nothing() {
    for point in [
        "snapshot.create_tree",
        "snapshot.verify",
        "journal.snapshot",
        "journal.tree",
    ] {
        let f = fx();
        let r = f
            .install("alpha", skill("alpha", &[("a.md", "a")]))
            .expect("plan");
        f.run(&r).expect("install");
        let old = f.digest("alpha");
        let u = f
            .update("alpha", skill("alpha", &[("a.md", "b")]))
            .expect("update");
        f.fail_next(point);
        assert!(f.run(&u).is_err(), "{point}");
        assert_eq!(f.digest("alpha"), old, "{point}");
        assert_eq!(
            f.rig.spy.count("folder.write"),
            1,
            "{point}: only the install wrote"
        );
    }
}

#[test]
fn an_outside_edit_after_the_plan_aborts_and_is_never_overwritten() {
    let f = fx();
    let r = f
        .install("alpha", skill("alpha", &[("a.md", "a"), ("b.md", "b")]))
        .expect("plan");
    f.run(&r).expect("install");
    let u = f
        .update("alpha", skill("alpha", &[("a.md", "A")]))
        .expect("update");
    // an editor saves one file after the plan was made
    f.rig
        .disk
        .put(&format!(r"{}\b.md", folder("alpha")), b"edited by hand");
    let edited = f.digest("alpha");
    let err = f.run(&u).expect_err("must abort");
    assert!(
        matches!(err.error, EngineError::ExternalChange),
        "{:?}",
        err.error
    );
    assert_eq!(f.digest("alpha"), edited, "the outside edit stays");
    assert_eq!(
        f.rig.spy.count("folder.write"),
        1,
        "no second write was attempted"
    );
}

#[test]
fn an_outside_edit_between_the_recheck_and_the_rename_aborts_the_write() {
    let f = fx();
    let r = f
        .install("alpha", skill("alpha", &[("a.md", "a")]))
        .expect("plan");
    f.run(&r).expect("install");
    let u = f
        .update("alpha", skill("alpha", &[("a.md", "A")]))
        .expect("update");
    let disk = f.rig.disk.clone();
    let path = format!(r"{}\a.md", folder("alpha"));
    let nth = f.rig.spy.count("folder.final_recheck") + 1;
    f.rig.spy.on("folder.final_recheck", nth, move || {
        disk.put(&path, b"typed during the write");
    });
    let err = f.run(&u).expect_err("must abort");
    assert!(
        matches!(err.error, EngineError::ExternalChange),
        "{:?}",
        err.error
    );
    assert_eq!(
        f.rig
            .disk
            .get(&format!(r"{}\a.md", folder("alpha")))
            .as_deref(),
        Some(b"typed during the write".as_slice())
    );
    assert_eq!(f.folders.aside_count(), 0);
}

#[test]
fn a_link_in_the_tree_or_above_it_blocks_the_write() {
    let f = fx();
    let r = f.install("alpha", skill("alpha", &[])).expect("plan");
    f.run(&r).expect("install");
    f.folders.add_link(&folder("alpha"), "refs");
    assert!(matches!(
        f.update("alpha", skill("alpha", &[("n.md", "n")])),
        Err(EngineError::LinkedSource)
    ));
    assert!(matches!(f.remove("alpha"), Err(EngineError::LinkedSource)));

    let g = fx();
    g.folders.mark_linked(&folder("beta"));
    assert!(matches!(
        g.install("beta", skill("beta", &[])),
        Err(EngineError::LinkedSource)
    ));
    assert_eq!(g.rig.spy.count("folder.write"), 0);

    // a linked skill root is read-only as a whole (AMS-D38)
    let h = fx();
    h.folders.declare_root(
        "test",
        ResolvedRoot {
            source: SourceId("skills".into()),
            root: TargetPath(ROOT.into()),
            display: "$HOME/.client/skills".into(),
            scope: ScopeKind::User,
            linked: true,
            exists: true,
            surfaces: vec![SurfaceId("s1".into())],
        },
    );
    assert!(matches!(
        h.install("gamma", skill("gamma", &[])),
        Err(EngineError::LinkedSource)
    ));
}

#[test]
fn a_link_that_appears_after_the_plan_blocks_the_apply() {
    let f = fx();
    let r = f
        .install("alpha", skill("alpha", &[("a.md", "a")]))
        .expect("plan");
    f.run(&r).expect("install");
    let u = f
        .update("alpha", skill("alpha", &[("a.md", "b")]))
        .expect("update");
    f.folders.add_link(&folder("alpha"), "sneaky");
    let old = f.digest("alpha");
    let err = f.run(&u).expect_err("blocked");
    assert!(matches!(err.error, EngineError::LinkedSource));
    assert_eq!(f.digest("alpha"), old);
}

#[test]
fn caps_refuse_an_oversized_package_before_any_write() {
    let caps = TreeCaps {
        max_total_bytes: 100,
        max_file_bytes: 60,
        max_files: 4,
        max_depth: 2,
        confirm_bytes: 50,
        confirm_files: 2,
    };
    let f = fx();
    let f = Fx {
        engine: f.engine.with_tree_caps(caps),
        ..f
    };
    let cases: [(CandidateTree, &str); 4] = [
        (
            tree(&[
                ("SKILL.md", "x"),
                ("a", "x"),
                ("b", "x"),
                ("c", "x"),
                ("d", "x"),
            ]),
            "caps-files",
        ),
        (
            {
                let big = "y".repeat(61);
                tree(&[("SKILL.md", big.as_str())])
            },
            "caps-file-size",
        ),
        (
            {
                let m = "m".repeat(50);
                tree(&[("SKILL.md", m.as_str()), ("b", m.as_str()), ("c", "c")])
            },
            "caps-bytes",
        ),
        (
            tree(&[("SKILL.md", "x"), ("a/b/c/d.md", "x")]),
            "caps-depth",
        ),
    ];
    for (t, reason) in cases {
        match f.install("alpha", t) {
            Err(EngineError::SourceBlocked { reason: r }) => assert_eq!(r, reason),
            other => panic!("{reason}: {other:?}"),
        }
    }
    assert_eq!(f.rig.spy.count("folder.write"), 0);
    assert_eq!(f.rig.spy.count("snapshot.create_tree"), 0);
    assert!(
        f.rig.journal.records().is_empty(),
        "no operation was opened"
    );
    // at the limit the package passes; above the thresholds it needs the confirmation
    let ok = f
        .install(
            "alpha",
            tree(&[("SKILL.md", "x"), ("a.md", "y"), ("b.md", "z")]),
        )
        .expect("within caps");
    assert!(ok.plan.needs_package_confirmation, "3 files is above 2");
    assert!(matches!(
        f.engine.confirm_folder(ok.plan.id, ok.token, &[], false),
        Err(EngineError::AckMissing)
    ));
    f.engine
        .confirm_folder(ok.plan.id, ok.token, &[], true)
        .expect("confirmed with the package confirmation");
}

#[test]
fn names_paths_and_undeclared_files_are_refused_at_planning() {
    let f = fx();
    for bad in ["", "..", "a/b", "con", ".hidden", ".ams-x", "x."] {
        assert!(
            matches!(
                f.install(bad, skill("alpha", &[])),
                Err(EngineError::SourceBlocked { reason: "bad-name" })
            ),
            "{bad:?}"
        );
    }
    assert!(CandidateTree::new(vec![("../x".to_owned(), vec![])]).is_err());
    assert!(matches!(
        f.install("alpha", tree(&[("README.md", "x")])),
        Err(EngineError::SourceBlocked {
            reason: "no-skill-file"
        })
    ));
    assert!(matches!(
        f.install("alpha", skill("other", &[])),
        Err(EngineError::SourceBlocked {
            reason: "name-mismatch"
        })
    ));
    assert_eq!(f.rig.spy.count("folder.write"), 0);
}

#[test]
fn rollback_through_a_restore_plan_puts_the_exact_tree_back() {
    let f = fx();
    let r = f
        .install(
            "alpha",
            skill(
                "alpha",
                &[("a.md", "a"), ("b/c.md", "c"), ("d.bin", "\u{0}\u{1}")],
            ),
        )
        .expect("plan");
    f.run(&r).expect("install");
    let original = f.digest("alpha");
    let u = f
        .update("alpha", skill("alpha", &[("a.md", "A2"), ("z.md", "z")]))
        .expect("update");
    let rep = f.run(&u).expect("update");
    assert_ne!(f.digest("alpha"), original);

    let restore = f
        .engine
        .create_folder_plan(FolderRequest::Restore {
            operation: rep.operation,
        })
        .expect("restore plan");
    assert_eq!(restore.plan.restores, Some(rep.operation));
    f.run(&restore).expect("restore");
    assert_eq!(f.digest("alpha"), original, "the exact tree is back");

    // restoring the install removes the folder
    let first = f.rig.journal.records().first().expect("record").id;
    let undo = f
        .engine
        .create_folder_plan(FolderRequest::Restore { operation: first })
        .expect("undo install");
    f.run(&undo).expect("undo");
    assert!(f.rig.disk.files_under(&folder("alpha")).is_empty());
}

#[test]
fn a_crash_at_every_point_is_classified_at_start_up_and_recovered_to_the_exact_old_tree() {
    for point in [
        "folder.stage",
        "folder.final_recheck",
        "folder.move_aside",
        "folder.move_in",
        "folder.verify",
        "folder.cleanup",
    ] {
        let f = fx();
        let r = f
            .install("alpha", skill("alpha", &[("a.md", "a"), ("b/c.md", "c")]))
            .expect("plan");
        f.run(&r).expect("install");
        let old = f.digest("alpha");
        let u = f
            .update("alpha", skill("alpha", &[("a.md", "A"), ("n.md", "n")]))
            .expect("update");
        f.crash_next(point);
        let crashed = std::panic::catch_unwind(AssertUnwindSafe(|| f.run(&u)));
        let payload = crashed.expect_err("the crash unwinds");
        assert!(
            payload.downcast_ref::<SimulatedCrash>().is_some(),
            "{point}"
        );
        f.rig.spy.clear_faults();

        // a new process: start-up classifies the open operation, recovery restores the tree
        let ops = f.engine.startup().expect("startup");
        assert_eq!(ops.len(), 1, "{point}");
        let rep = f.engine.recover(ops[0]).expect("recover");
        assert_eq!(rep.result, AuditResult::Recovered, "{point}");
        assert_eq!(f.digest("alpha"), old, "{point}: old tree not exact");
        assert_eq!(f.folders.aside_count(), 0, "{point}");
        let rec = f.rig.journal.load(ops[0]).expect("record");
        assert_eq!(rec.state, OpState::Recovered, "{point}");
        assert!(
            rec.paths
                .iter()
                .all(|p| p.progress == PathProgress::RolledBack
                    || p.progress == PathProgress::Snapshotted),
            "{point}: {:?}",
            rec.paths.iter().map(|p| p.progress).collect::<Vec<_>>()
        );
    }
}

#[test]
fn a_crashed_install_is_recovered_by_removing_the_new_folder() {
    let f = fx();
    let r = f
        .install("alpha", skill("alpha", &[("a.md", "a")]))
        .expect("plan");
    f.crash_next("folder.verify");
    let _ = std::panic::catch_unwind(AssertUnwindSafe(|| f.run(&r)));
    f.rig.spy.clear_faults();
    assert!(!f.rig.disk.files_under(&folder("alpha")).is_empty());
    let ops = f.engine.startup().expect("startup");
    let rep = f.engine.recover(ops[0]).expect("recover");
    assert_eq!(rep.result, AuditResult::Recovered);
    assert!(f.rig.disk.files_under(&folder("alpha")).is_empty());
}

#[test]
fn a_recovery_never_overwrites_a_folder_someone_else_changed() {
    let f = fx();
    let r = f
        .install("alpha", skill("alpha", &[("a.md", "a")]))
        .expect("plan");
    f.run(&r).expect("install");
    let u = f
        .update("alpha", skill("alpha", &[("a.md", "A")]))
        .expect("update");
    f.crash_next("folder.verify");
    let _ = std::panic::catch_unwind(AssertUnwindSafe(|| f.run(&u)));
    f.rig.spy.clear_faults();
    // the user edits the folder before AMS starts again
    f.rig
        .disk
        .put(&format!(r"{}\a.md", folder("alpha")), b"my own text");
    let ops = f.engine.startup().expect("startup");
    let rep = f.engine.recover(ops[0]).expect("recover");
    assert_eq!(rep.result, AuditResult::PartialRecovery);
    assert_eq!(
        f.rig
            .disk
            .get(&format!(r"{}\a.md", folder("alpha")))
            .as_deref(),
        Some(b"my own text".as_slice())
    );
}

#[test]
fn a_failure_after_the_write_recovers_in_the_same_process() {
    let f = fx();
    let r = f
        .install("alpha", skill("alpha", &[("a.md", "a")]))
        .expect("plan");
    f.run(&r).expect("install");
    let old = f.digest("alpha");
    let u = f
        .update("alpha", skill("alpha", &[("a.md", "b")]))
        .expect("update");
    // the journal fails when the operation is about to succeed: the folder was written already
    f.fail_next("journal.audit");
    let err = f.run(&u).expect_err("journal failure");
    assert!(matches!(err.error, EngineError::Journal));
    assert_eq!(err.recovery, Recovery::Recovered);
    assert_eq!(f.digest("alpha"), old);
}

#[test]
fn disabling_is_offered_only_where_the_row_declares_it_and_never_for_a_skill() {
    // a client whose MCP row has no disable operation: disable is not offered and not planned
    let f = fx_with(
        true,
        &[
            CapOp::AddBinding,
            CapOp::UpdateBinding,
            CapOp::RemoveBinding,
        ],
    );
    let mcp = TargetRef {
        source: SourceId("cfg".into()),
        ..f.target.clone()
    };
    let offered = f.engine.offered_operations(&mcp, ArtifactKind::McpServer);
    assert!(offered.contains(&Operation::UpdateBinding));
    assert!(!offered.contains(&Operation::DisableBinding), "{offered:?}");
    let skills = f.engine.offered_operations(&f.target, ArtifactKind::Skill);
    assert!(!skills.contains(&Operation::DisableBinding));
    assert!(skills.contains(&Operation::AddBinding) && skills.contains(&Operation::RemoveBinding));

    // the same client with the operation declared offers it
    let g = fx_with(
        true,
        &[
            CapOp::AddBinding,
            CapOp::UpdateBinding,
            CapOp::DisableBinding,
            CapOp::RemoveBinding,
        ],
    );
    let mcp = TargetRef {
        source: SourceId("cfg".into()),
        ..g.target.clone()
    };
    assert!(
        g.engine
            .offered_operations(&mcp, ArtifactKind::McpServer)
            .contains(&Operation::DisableBinding)
    );
    // an instruction target offers nothing
    assert!(
        g.engine
            .offered_operations(&mcp, ArtifactKind::Instruction)
            .is_empty()
    );
}

#[test]
fn an_unverified_skill_write_is_refused_and_offers_nothing() {
    let f = fx_with(false, &[CapOp::AddBinding]);
    assert!(
        f.engine
            .offered_operations(&f.target, ArtifactKind::Skill)
            .is_empty()
    );
    assert!(matches!(
        f.install("alpha", skill("alpha", &[])),
        Err(EngineError::NotWritable { rule: "unverified" })
    ));
    assert_eq!(f.rig.spy.count("folder.write"), 0);
}

#[test]
fn a_missing_root_and_a_file_in_the_place_of_the_folder_are_blocked() {
    let f = fx();
    f.folders.declare_root(
        "test",
        ResolvedRoot {
            source: SourceId("skills".into()),
            root: TargetPath(ROOT.into()),
            display: "$HOME/.client/skills".into(),
            scope: ScopeKind::User,
            linked: false,
            exists: false,
            surfaces: vec![SurfaceId("s1".into())],
        },
    );
    assert!(matches!(
        f.install("alpha", skill("alpha", &[])),
        Err(EngineError::SourceBlocked {
            reason: "root-missing"
        })
    ));
    let g = fx();
    g.rig.disk.put(&folder("alpha"), b"i am a file");
    assert!(matches!(
        g.install("alpha", skill("alpha", &[])),
        Err(EngineError::SourceBlocked {
            reason: "not-a-folder"
        })
    ));
}

#[test]
fn a_plan_needs_its_confirmation_and_works_once() {
    let f = fx();
    let r = f.install("alpha", skill("alpha", &[])).expect("plan");
    let wrong = ams_core::ops::ConfirmToken(7);
    assert!(matches!(
        f.engine.confirm_folder(r.plan.id, wrong, &[], false),
        Err(EngineError::BadToken)
    ));
    assert!(matches!(
        f.engine
            .apply_folder(r.plan.id, &CancelToken::default(), &mut |_| {})
            .map_err(|e| e.error),
        Err(EngineError::NotConfirmed)
    ));
    f.engine
        .confirm_folder(r.plan.id, r.token, &[], false)
        .expect("confirm");
    assert!(matches!(
        f.engine.confirm_folder(r.plan.id, r.token, &[], false),
        Err(EngineError::BadToken)
    ));
    assert_eq!(f.rig.disk.files_under(&folder("alpha")).len(), 0);
}

#[test]
fn a_cancelled_apply_writes_nothing() {
    let f = fx();
    let r = f.install("alpha", skill("alpha", &[])).expect("plan");
    f.engine
        .confirm_folder(r.plan.id, r.token, &[], false)
        .expect("confirm");
    let cancel = CancelToken::default();
    cancel.cancel();
    let err = f
        .engine
        .apply_folder(r.plan.id, &cancel, &mut |_| {})
        .expect_err("cancelled");
    assert!(matches!(err.error, EngineError::Cancelled));
    assert_eq!(f.rig.spy.count("folder.write"), 0);
    assert!(f.rig.disk.files_under(&folder("alpha")).is_empty());
    let _: OperationId = err.operation.expect("operation");
    let _ = f.rig.snapshots.list();
}

#[test]
fn a_skill_write_needs_a_detected_version_inside_the_verified_range() {
    use ams_core::versions::StaticVersions;
    for (version, ok) in [
        (Some("1.0.0"), true),
        (Some("1.9.9"), true),
        (Some("1.5.2"), true),
        (Some("0.9.9"), false),
        (Some("2.0.0"), false),
        (Some("1.9.10"), false),
        (Some("none"), false),
        (None, false),
    ] {
        let f = fx_versions(true, &[CapOp::AddBinding], |_| match version {
            Some(v) => StaticVersions::new().with("test", "s1", v),
            None => StaticVersions::new(),
        });
        let r = f.engine.create_folder_plan(FolderRequest::Install {
            target: f.target.clone(),
            name: "alpha".into(),
            tree: skill("alpha", &[]),
        });
        match (ok, r) {
            (true, Ok(_)) => {}
            (false, Err(EngineError::VersionUnverified)) => {}
            (_, other) => panic!("{version:?}: {:?}", other.err()),
        }
        let offered = f.engine.offered_operations(&f.target, ArtifactKind::Skill);
        assert_eq!(!offered.is_empty(), ok, "{version:?}");
    }
}

// ------------------------------------------------------------------------------ missing skill root

/// A fixture whose declared skill root does not exist yet; its parent exists.
fn fx_missing_root() -> Fx {
    let f = fx();
    f.folders.declare_root(
        "test",
        ResolvedRoot {
            source: SourceId("skills".into()),
            root: TargetPath(ROOT.into()),
            display: "$HOME/.client/skills".into(),
            scope: ScopeKind::User,
            linked: false,
            exists: false,
            surfaces: vec![SurfaceId("s1".into())],
        },
    );
    f.folders.declare_parent(ROOT);
    f
}

#[test]
fn an_install_creates_a_missing_root_below_an_existing_parent_and_the_plan_shows_it() {
    let f = fx_missing_root();
    let r = f
        .install("alpha", skill("alpha", &[("a.md", "a")]))
        .expect("plan");
    assert_eq!(r.plan.new_root.as_deref(), Some("$HOME/.client/skills"));
    assert_eq!(
        f.folders.root_exists(ROOT),
        None,
        "planning creates nothing"
    );
    let rep = f.run(&r).expect("apply");
    assert_eq!(rep.result, AuditResult::Succeeded);
    assert_eq!(f.folders.root_exists(ROOT), Some(true));
    let rec = f.rig.journal.load(rep.operation).expect("record");
    // one row for the new root and one per file
    assert_eq!(rec.paths.len(), 3);
    assert!(
        rec.paths[0].display.ends_with("(new folder)"),
        "{:?}",
        rec.paths[0].display
    );
    assert_eq!(rec.paths[0].target.0, ROOT);
    assert!(
        rec.paths
            .iter()
            .all(|p| p.progress == PathProgress::Verified)
    );
}

#[test]
fn a_missing_root_is_created_only_for_an_install_and_only_below_an_existing_parent() {
    // no parent: blocked as before
    let f = fx_missing_root();
    f.folders.declare_root(
        "test",
        ResolvedRoot {
            source: SourceId("skills".into()),
            root: TargetPath(r"C:\Users\test\.other\skills".into()),
            display: "$HOME/.other/skills".into(),
            scope: ScopeKind::User,
            linked: false,
            exists: false,
            surfaces: vec![SurfaceId("s1".into())],
        },
    );
    assert!(matches!(
        f.install("alpha", skill("alpha", &[])),
        Err(EngineError::SourceBlocked {
            reason: "root-missing"
        })
    ));
    // an update or a removal has nothing to act on in a missing root
    let g = fx_missing_root();
    for r in [g.update("alpha", skill("alpha", &[])), g.remove("alpha")] {
        assert!(matches!(
            r,
            Err(EngineError::SourceBlocked {
                reason: "root-missing"
            })
        ));
    }
    assert_eq!(g.folders.root_exists(ROOT), None);
}

#[test]
fn a_failed_install_into_a_missing_root_leaves_no_new_root() {
    for point in ["folder.stage", "folder.move_in", "folder.verify"] {
        let f = fx_missing_root();
        let r = f
            .install("alpha", skill("alpha", &[("a.md", "a")]))
            .expect("plan");
        f.fail_next(point);
        let e = f.run(&r).expect_err("fails");
        assert_ne!(e.recovery, Recovery::Partial, "{point}");
        assert_eq!(
            f.folders.root_exists(ROOT),
            Some(false),
            "{point}: root removed again"
        );
        assert!(
            f.rig.disk.files_under(&folder("alpha")).is_empty(),
            "{point}"
        );
    }
}

#[test]
fn recovery_and_rollback_remove_the_root_an_install_created() {
    // a crash after the folder moved in: recovery removes the folder and then the root
    let f = fx_missing_root();
    let r = f
        .install("alpha", skill("alpha", &[("a.md", "a")]))
        .expect("plan");
    f.crash_next("folder.verify");
    let _ = std::panic::catch_unwind(AssertUnwindSafe(|| f.run(&r)));
    f.rig.spy.clear_faults();
    assert_eq!(f.folders.root_exists(ROOT), Some(true));
    let ops = f.engine.startup().expect("startup");
    let rep = f.engine.recover(ops[0]).expect("recover");
    assert_eq!(rep.result, AuditResult::Recovered);
    assert!(f.rig.disk.files_under(&folder("alpha")).is_empty());
    assert_eq!(f.folders.root_exists(ROOT), Some(false));

    // a finished install, then its rollback through a restore plan
    let g = fx_missing_root();
    let r = g
        .install("alpha", skill("alpha", &[("a.md", "a")]))
        .expect("plan");
    let done = g.run(&r).expect("apply");
    assert_eq!(g.folders.root_exists(ROOT), Some(true));
    let undo = g
        .engine
        .create_folder_plan(FolderRequest::Restore {
            operation: done.operation,
        })
        .expect("restore plan");
    assert!(undo.plan.drop_root);
    g.run(&undo).expect("restore");
    assert_eq!(g.folders.root_exists(ROOT), Some(false));
}

#[test]
fn a_root_that_holds_something_else_is_never_removed() {
    let f = fx_missing_root();
    let r = f
        .install("alpha", skill("alpha", &[("a.md", "a")]))
        .expect("plan");
    let done = f.run(&r).expect("apply");
    // the user keeps another skill in the root after the install
    f.rig.disk.put(&format!(r"{ROOT}\mine\SKILL.md"), b"mine");
    let undo = f
        .engine
        .create_folder_plan(FolderRequest::Restore {
            operation: done.operation,
        })
        .expect("restore plan");
    f.run(&undo).expect("restore");
    assert_eq!(f.folders.root_exists(ROOT), Some(true));
    assert!(f.rig.disk.get(&format!(r"{ROOT}\mine\SKILL.md")).is_some());
}
