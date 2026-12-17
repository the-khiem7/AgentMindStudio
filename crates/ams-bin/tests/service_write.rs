#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::print_stdout
)]
//! The write side of the application service on a sandbox profile under `%TEMP%`, built from the
//! client fixtures, through the real ports (guarded write, file snapshots, metadata store). These
//! are the exit criteria of the mutation engine that need the whole stack: every write has a
//! snapshot and an audit record, a reapplied plan changes nothing (TST-36), a rollback restores the
//! exact bytes and is audited, failures injected at every step leave the files intact or restored
//! (TST-43), and the entry suites of write safety (TST-S1), snapshots (TST-S2) and failure
//! injection (TST-S6) hold in the product crates. The cases that kill a process are in
//! `crash_write.rs`.
mod common;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use ams_app::app::{AppService, WriteHooks};
use ams_core::txports::{RetentionPolicy, SnapshotError};
use ams_platform::filesnap::SnapPoint;
use ams_platform::filewrite::WritePoint;
use ams_service_api::{CancelToken, Service, WriteService};
use ams_view::{
    ApplyEvent, ApplyResultView, ArtifactKind, BindingEdit, ClientId, ConflictChoice, ItemKey,
    Mode, OperationStateView, PathProgressView, ReviewKind, StageView, WarningKind,
    WritePlanRequest,
};
use common::write::*;
use common::{Counts, Profile, profile_digest, spy_ports};

/// Failures and outside edits injected into the guarded write: each rule fires once, on the
/// `nth` time its point is reached for a file whose name ends with `file`.
#[derive(Clone)]
struct Rule {
    point: WritePoint,
    file: &'static str,
    nth: usize,
    code: Option<i32>,
    outside_edit: Option<Vec<u8>>,
}

#[derive(Default)]
struct Fault {
    rules: Mutex<Vec<(Rule, usize)>>,
    seen: Mutex<Vec<(WritePoint, String)>>,
}

impl Fault {
    fn arm(&self, rules: Vec<Rule>) {
        *self.rules.lock().unwrap() = rules.into_iter().map(|r| (r, 0)).collect();
    }
    fn disarm(&self) {
        self.rules.lock().unwrap().clear();
    }
    fn at(&self, point: WritePoint, path: &std::path::Path) -> Option<i32> {
        let name = path.to_string_lossy().to_lowercase();
        self.seen.lock().unwrap().push((point, name.clone()));
        let mut rules = self.rules.lock().unwrap();
        let mut out = None;
        for (r, n) in rules.iter_mut() {
            if r.point == point && name.ends_with(r.file) {
                *n += 1;
                if *n == r.nth {
                    if let Some(bytes) = &r.outside_edit {
                        std::fs::write(path, bytes).unwrap();
                    }
                    out = out.or(r.code);
                }
            }
        }
        out
    }
}

fn hooks_with(fault: &Arc<Fault>) -> WriteHooks {
    let f = Arc::clone(fault);
    WriteHooks {
        write: Some(Arc::new(move |p, path| f.at(p, path))),
        lock_wait: Some(Duration::from_millis(200)),
        ..WriteHooks::default()
    }
}

const CODEX: &str = "config.toml";
const KILO: &str = "kilo.jsonc";

fn both(w: &World) -> WritePlanRequest {
    remove_everywhere(vec![w.binding(ClientId::Codex, "local-tool")])
}

/// The request that changes two files: the item resolves to every file that holds the name.
fn two_files(w: &World) -> WritePlanRequest {
    let k = w.binding(ClientId::Codex, "local-tool");
    let kilo = w.binding(ClientId::Kilo, "local-tool");
    remove_everywhere(vec![k, kilo])
}

fn originals(w: &World) -> (String, String) {
    (sha(&w.codex_path()), sha(&w.kilo_path()))
}

// ------------------------------------------------------------------------------ read-only gates

#[test]
fn the_first_launch_is_read_only_and_every_write_call_is_refused() {
    let w = World::new("ws-ro", WriteHooks::default());
    let before = profile_digest(&w.p);
    assert_eq!(w.svc.settings().unwrap().mode, Mode::ReadOnly);
    let k = w.binding(ClientId::Codex, "local-tool");
    let e = w.write.create_plan(disable(k)).unwrap_err();
    assert_eq!(e.code, "AMS-ENG-027");
    assert!(!e.next_action.as_str().is_empty() && !e.what_was_protected.as_str().is_empty());
    // the history reads the journal, so Activity works in read-only mode
    assert!(w.write.history().unwrap().rows.is_empty());
    assert!(w.write.restore_preview(ams_view::OpId(1)).is_err());
    assert!(w.write.recover(ams_view::OpId(1)).is_err());
    assert_eq!(profile_digest(&w.p), before);
    assert!(!w.p.data.join("snapshots").exists() && !w.p.data.join("locks").exists());
}

#[test]
fn switching_back_to_read_only_stops_a_plan_that_was_already_confirmed() {
    let w = World::new("ws-back", WriteHooks::default());
    w.standard();
    let before = originals(&w);
    let review = w
        .write
        .create_plan(disable(w.binding(ClientId::Codex, "local-tool")))
        .unwrap();
    w.write
        .confirm(review.plan, review.confirm_token, &review.required_acks())
        .unwrap();
    w.svc.set_mode(Mode::ReadOnly).unwrap();
    assert_eq!(w.svc.settings().unwrap().mode, Mode::ReadOnly);
    let e = w
        .write
        .apply(review.plan, &CancelToken::default(), &mut |_| {})
        .unwrap_err();
    assert_eq!(e.code, "AMS-ENG-027");
    assert_eq!(originals(&w), before);
    assert_eq!(w.snapshot_dirs(), 0);
    // and back again: the same plan is still valid
    w.standard();
    let out = w
        .write
        .apply(review.plan, &CancelToken::default(), &mut |_| {})
        .unwrap();
    assert_eq!(out.result, ApplyResultView::Applied);
}

#[test]
fn the_shipped_descriptors_write_only_through_a_verified_row_and_a_detected_version() {
    let p = Profile::new("ws-shipped");
    p.five_surfaces();
    let counts = Arc::new(Counts::default());
    let svc = AppService::open(
        ams_app::build_registry().unwrap(),
        p.config(),
        spy_ports(&counts),
    )
    .unwrap();
    svc.scan(&CancelToken::default()).unwrap();
    svc.set_mode(Mode::Standard).unwrap();
    let write = svc.write_service();
    let before = profile_digest(&p);
    let tree = svc
        .inventory(ArtifactKind::Mcp, &ams_view::InventoryQuery::default())
        .unwrap();
    let mut keys: Vec<(ClientId, ItemKey)> = Vec::new();
    let mut logical = String::new();
    for n in &tree.nodes {
        match n.kind {
            ams_view::NodeKind::Logical => logical = n.label.as_str().to_owned(),
            ams_view::NodeKind::Binding if logical == "local-tool" => {
                keys.push((n.client.unwrap(), n.key));
            }
            _ => {}
        }
    }
    assert!(keys.len() >= 5, "{keys:?}");
    for (client, key) in &keys {
        for request in [
            WritePlanRequest::DisableBinding { item: *key },
            WritePlanRequest::RemoveBinding { item: *key },
            WritePlanRequest::UpdateBinding {
                item: *key,
                edit: BindingEdit {
                    enabled: Some(true),
                    endpoint: None,
                },
            },
            WritePlanRequest::RawEdit {
                item: *key,
                text: "# nothing".into(),
            },
            WritePlanRequest::AddBinding {
                from: *key,
                to: ClientId::Kiro,
                on_conflict: ConflictChoice::Skip,
            },
        ] {
            // a profile with no detected client version: the three verified rows refuse as
            // `version unverified`, every other row has no verified write at all
            let e = write.create_plan(request).unwrap_err();
            assert!(
                matches!(
                    e.code,
                    "AMS-ENG-006" | "AMS-ENG-009" | "AMS-ENG-017" | "AMS-ADP-002"
                ),
                "{client:?}: {}",
                e.code
            );
        }
    }
    assert_eq!(profile_digest(&p), before, "no client file changed");
    assert!(!p.data.join("snapshots").exists());
    assert_eq!(
        write.history().unwrap().rows.len(),
        0,
        "a refused plan leaves no operation"
    );
}

// ------------------------------------------------------------------- every write: snapshot + audit

#[test]
fn every_write_has_a_snapshot_and_an_audit_record() {
    let w = World::new("ws-every", WriteHooks::default());
    w.standard();
    let codex = w.binding(ClientId::Codex, "local-tool");
    let mut applied = 0;
    let check = |w: &World, what: &str, applied: &mut i64| {
        *applied += 1;
        let n = *applied;
        assert_eq!(
            w.count("SELECT count(*) FROM operation WHERE state = 'succeeded'"),
            n,
            "{what}: operations"
        );
        assert_eq!(
            w.count("SELECT count(*) FROM audit_history WHERE result = 'succeeded' AND snapshot_id IS NOT NULL"),
            n,
            "{what}: audit records with a snapshot"
        );
        assert_eq!(
            w.count("SELECT count(*) FROM snapshot"),
            n,
            "{what}: snapshot index rows"
        );
        assert_eq!(w.snapshot_dirs() as i64, n, "{what}: snapshot folders");
        // every snapshot of the index holds the path the operation changed, as the same token
        assert_eq!(
            w.count(
                "SELECT count(*) FROM operation_path p JOIN operation o ON o.id = p.operation_id \
                 WHERE NOT EXISTS (SELECT 1 FROM snapshot_entry e WHERE e.snapshot_id = o.snapshot_id \
                 AND e.target_token = p.path_token)"
            ),
            0,
            "{what}: path tokens agree between the journal and the snapshot index"
        );
    };

    // 1 disable
    let (r, _) = w.run(disable(codex));
    w.rescan();
    let codex = w.binding(ClientId::Codex, "local-tool");
    assert_eq!(r.unwrap().result, ApplyResultView::Applied);
    check(&w, "disable", &mut applied);
    // 2 update (enable again)
    let (r, _) = w.run(WritePlanRequest::UpdateBinding {
        item: codex,
        edit: BindingEdit {
            enabled: Some(true),
            endpoint: None,
        },
    });
    assert_eq!(r.unwrap().result, ApplyResultView::Applied);
    check(&w, "update", &mut applied);
    // 3 remove binding (the Kilo entry)
    let (r, _) = w.run(WritePlanRequest::RemoveBinding {
        item: w.binding(ClientId::Kilo, "local-tool"),
    });
    assert_eq!(r.unwrap().result, ApplyResultView::Applied);
    check(&w, "remove", &mut applied);
    // 4 add (the Codex entry back into Kilo)
    w.rescan();
    let (r, _) = w.run(WritePlanRequest::AddBinding {
        from: w.binding(ClientId::Codex, "local-tool"),
        to: ClientId::Kilo,
        on_conflict: ConflictChoice::KeepTarget,
    });
    assert_eq!(r.unwrap().result, ApplyResultView::Applied);
    check(&w, "add", &mut applied);
    // 5 remove everywhere (two files)
    w.rescan();
    let (r, _) = w.run(two_files(&w));
    let out = r.unwrap();
    assert_eq!(out.result, ApplyResultView::Applied);
    assert_eq!(out.paths.len(), 2);
    check(&w, "remove everywhere", &mut applied);
    // 6 raw edit
    w.rescan();
    let text = std::fs::read_to_string(w.codex_path()).unwrap();
    let (r, _) = w.run(WritePlanRequest::RawEdit {
        item: w.binding(ClientId::Codex, "collision"),
        text: format!("{text}\n# a note\n"),
    });
    assert_eq!(r.unwrap().result, ApplyResultView::Applied);
    check(&w, "raw edit", &mut applied);
    // 7 restore (the rollback is its own audited, snapshotted operation)
    let first = w.history().rows.last().unwrap().operation;
    let review = w.write.restore_preview(first).unwrap();
    assert_eq!(review.kind, ReviewKind::Restore);
    w.write
        .confirm(review.plan, review.confirm_token, &review.required_acks())
        .unwrap();
    let out = w
        .write
        .restore(review.plan, &CancelToken::default(), &mut |_| {})
        .unwrap();
    assert_eq!(out.result, ApplyResultView::Applied);
    check(&w, "restore", &mut applied);

    // the audit rows hold hashes and tokens only
    for (table, col) in [
        ("operation_path", "path_token"),
        ("audit_path", "path_token"),
        ("snapshot_entry", "target_token"),
    ] {
        let sql =
            format!("SELECT count(*) FROM {table} WHERE {col} LIKE '%\\%' OR {col} LIKE '%:%'");
        assert_eq!(w.count(&sql), 0, "{table} holds a resolved path");
        let sql = format!("SELECT count(*) FROM {table} WHERE {col} NOT LIKE '$%'");
        assert_eq!(w.count(&sql), 0, "{table} holds a path with no token");
    }
    let rows = w.history().rows;
    assert_eq!(rows.len(), 7);
    assert!(rows.iter().all(|r| r.can_restore));
    println!(
        "every write: {applied} operations, {applied} snapshots, {applied} audit records, 0 resolved paths in {} journal path rows",
        w.count("SELECT count(*) FROM operation_path")
    );
}

// --------------------------------------------------------------------------------------- TST-36

#[test]
fn tst_36_reapplying_an_applied_plan_changes_nothing() {
    let w = World::new("ws-tst36", WriteHooks::default());
    w.standard();
    let review = w
        .write
        .create_plan(disable(w.binding(ClientId::Codex, "local-tool")))
        .unwrap();
    let (first, _) = w.apply_review(&review);
    assert_eq!(first.unwrap().result, ApplyResultView::Applied);
    let (codex, kilo) = originals(&w);
    let snapshots = (w.snapshot_dirs(), w.count("SELECT count(*) FROM snapshot"));
    let audits = w.count("SELECT count(*) FROM audit_history");
    let again = w
        .write
        .apply(review.plan, &CancelToken::default(), &mut |_| {})
        .unwrap();
    assert_eq!(again.result, ApplyResultView::NoChange);
    assert_eq!((sha(&w.codex_path()), sha(&w.kilo_path())), (codex, kilo));
    assert_eq!(
        (w.snapshot_dirs(), w.count("SELECT count(*) FROM snapshot")),
        snapshots,
        "no new snapshot"
    );
    // the second run touches no port: no write, no snapshot, no new journal row
    assert_eq!(w.count("SELECT count(*) FROM audit_history"), audits);
    // the same request again has nothing to do
    let e = w
        .write
        .create_plan(disable(w.binding(ClientId::Codex, "local-tool")))
        .unwrap_err();
    assert_eq!(e.code, "AMS-ENG-019");
    println!("TST-36: second apply = no change, 0 new snapshots, files byte-identical");
}

// ------------------------------------------------------------------------------------- rollback

#[test]
fn rollback_restores_the_exact_pre_operation_bytes_and_is_itself_audited() {
    let w = World::new("ws-rollback", WriteHooks::default());
    w.standard();
    let pre_codex = std::fs::read(w.codex_path()).unwrap();
    let pre_kilo = std::fs::read(w.kilo_path()).unwrap();
    let (before_c, before_k) = originals(&w);
    let (r, events) = w.run(two_files(&w));
    let out = r.unwrap();
    assert_eq!(out.paths.len(), 2);
    assert_ne!(sha(&w.codex_path()), before_c);
    assert_ne!(sha(&w.kilo_path()), before_k);
    // progress: the five stages in order, and per path snapshotted, written, verified
    let stages: Vec<StageView> = events
        .iter()
        .filter_map(|e| match e {
            ApplyEvent::Stage { stage, .. } => Some(*stage),
            _ => None,
        })
        .collect();
    assert_eq!(
        stages,
        vec![
            StageView::Snapshot,
            StageView::Recheck,
            StageView::AtomicWrite,
            StageView::Reparse,
            StageView::Audit
        ]
    );
    let op = out.operation;

    let audits = w.count("SELECT count(*) FROM audit_history");
    let review = w.write.restore_preview(op).unwrap();
    assert_eq!(review.kind, ReviewKind::Restore);
    assert_eq!(review.targets.len(), 2);
    w.write
        .confirm(review.plan, review.confirm_token, &review.required_acks())
        .unwrap();
    let restored = w
        .write
        .restore(review.plan, &CancelToken::default(), &mut |_| {})
        .unwrap();
    assert_eq!(restored.result, ApplyResultView::Applied);
    assert!(
        restored
            .paths
            .iter()
            .all(|p| p.progress == PathProgressView::Verified)
    );

    // hash-compare every path, and the bytes themselves
    assert_eq!(sha(&w.codex_path()), before_c);
    assert_eq!(sha(&w.kilo_path()), before_k);
    assert_eq!(std::fs::read(w.codex_path()).unwrap(), pre_codex);
    assert_eq!(std::fs::read(w.kilo_path()).unwrap(), pre_kilo);

    // the rollback is audited, links to the operation it restores, and made its own snapshot
    assert_eq!(w.count("SELECT count(*) FROM audit_history"), audits + 1);
    assert_eq!(
        w.count(
            "SELECT count(*) FROM audit_history WHERE kind = 'restore_snapshot' \
             AND restores_id IS NOT NULL AND snapshot_id IS NOT NULL"
        ),
        1
    );
    assert_eq!(w.count("SELECT count(*) FROM snapshot"), 2);
    let rows = w.history().rows;
    assert_eq!(rows.len(), 2, "both records stay");
    assert!(
        rows.iter()
            .all(|r| r.state == OperationStateView::Succeeded)
    );
    println!(
        "rollback: 2 paths hash-equal to the pre-operation state, 1 restore audit record, 2 snapshots"
    );
}

#[test]
fn a_restore_over_a_newer_change_needs_an_acknowledgement_and_keeps_the_newer_bytes_restorable() {
    let w = World::new("ws-rollback-newer", WriteHooks::default());
    w.standard();
    let pre = std::fs::read(w.codex_path()).unwrap();
    let (r, _) = w.run(disable(w.binding(ClientId::Codex, "local-tool")));
    let op = r.unwrap().operation;
    let newer = b"# the user edited this file by hand\n[mcp_servers.x]\ncommand = \"x\"\n";
    std::fs::write(w.codex_path(), newer).unwrap();
    let review = w.write.restore_preview(op).unwrap();
    // the review says the file changed since, and the apply needs that acknowledged
    let changed = review
        .warnings
        .iter()
        .find(|x| x.kind == WarningKind::ChangedSincePlan)
        .expect("a changed-since warning");
    assert!(changed.needs_ack);
    let e = w
        .write
        .confirm(review.plan, review.confirm_token, &[])
        .unwrap_err();
    assert_eq!(e.code, "AMS-ENG-004");
    let review = w.write.restore_preview(op).unwrap();
    let (r, _) = w.apply_review_restore(&review);
    let restore_op = r.unwrap().operation;
    assert_eq!(std::fs::read(w.codex_path()).unwrap(), pre);
    // the newer bytes went into the restore's own snapshot, so the restore can be undone
    let back = w.write.restore_preview(restore_op).unwrap();
    let (r, _) = w.apply_review_restore(&back);
    r.unwrap();
    assert_eq!(std::fs::read(w.codex_path()).unwrap(), newer);
}
// -------------------------------------------------------------------------------- Raw Config rule

#[test]
fn raw_config_puts_the_hidden_values_back_and_refuses_a_marker_it_cannot_restore() {
    let w = World::new("ws-raw", WriteHooks::default());
    w.p.plant_sentinels();
    w.rescan();
    w.standard();
    let item = w.binding(ClientId::Codex, "planted-local");
    let original = std::fs::read_to_string(w.codex_path()).unwrap();
    let view = w.svc.raw(item).unwrap();
    let shown = view.text.as_str().to_owned();
    assert!(shown.contains("[redacted]"), "the view hides values");
    assert!(!shown.contains("SENTINEL_"));

    // direction 1: an edit elsewhere keeps every hidden value as it was
    let edited = shown.replace("command = \"planted-tool\"", "command = \"planted-tool-2\"");
    assert_ne!(edited, shown);
    let (r, _) = w.run(WritePlanRequest::RawEdit { item, text: edited });
    assert_eq!(r.unwrap().result, ApplyResultView::Applied);
    let after = std::fs::read_to_string(w.codex_path()).unwrap();
    assert!(!after.contains("[redacted]"), "no marker reached the file");
    assert_eq!(
        after,
        original.replace("command = \"planted-tool\"", "command = \"planted-tool-2\""),
        "only the edited line changed; every hidden value is back"
    );
    for s in [
        "SENTINEL_URL_PASSWORD_91c4",
        "SENTINEL_ARG_VALUE_3e66",
        "SENTINEL_TOML_ENV_VALUE_88cd",
    ] {
        assert!(after.contains(s), "{s} kept");
    }

    // direction 2: an edit around a marker, or a typed marker, is refused and writes nothing
    w.rescan();
    let item = w.binding(ClientId::Codex, "planted-local");
    let shown = w.svc.raw(item).unwrap().text.as_str().to_owned();
    let hash = sha(&w.codex_path());
    let snapshots = w.count("SELECT count(*) FROM snapshot");
    let marker_line = shown
        .lines()
        .find(|l| l.contains("[redacted]"))
        .expect("a hidden line")
        .to_owned();
    for bad in [
        shown.replace(
            &marker_line,
            &marker_line.replacen('=', "= \"changed\" +", 1),
        ),
        format!(
            "{shown}\n[mcp_servers.fresh]\nurl = \"https://x.example.invalid/?k=[redacted]\"\n"
        ),
    ] {
        let e = w
            .write
            .create_plan(WritePlanRequest::RawEdit { item, text: bad })
            .unwrap_err();
        assert_eq!(e.code, "AMS-ENG-028");
        assert!(!e.next_action.as_str().is_empty());
    }
    assert_eq!(sha(&w.codex_path()), hash);
    assert_eq!(w.count("SELECT count(*) FROM snapshot"), snapshots);
}

// ----------------------------------------------------------------------------------- TST-43 steps

#[test]
fn tst_43_a_failure_at_every_write_step_of_every_path_leaves_the_originals() {
    let points = [
        WritePoint::AfterLock,
        WritePoint::AfterRecheck,
        WritePoint::TempWritten,
        WritePoint::BeforeFinalRecheck,
        WritePoint::BeforeReplace,
        WritePoint::AfterReplace,
    ];
    let mut cases = 0;
    let mut recovered = 0;
    for file in [CODEX, KILO] {
        for point in points {
            let fault = Arc::new(Fault::default());
            let w = World::new(&format!("ws-43-{cases}"), hooks_with(&fault));
            w.standard();
            let before = originals(&w);
            let review = w.write.create_plan(two_files(&w)).unwrap();
            fault.arm(vec![Rule {
                point,
                file,
                nth: 1,
                code: Some(112), // disk full
                outside_edit: None,
            }]);
            let (r, _) = w.apply_review(&review);
            let e = r.unwrap_err();
            fault.disarm();
            assert_eq!(e.code, "AMS-ENG-011", "{file} {point:?}: {}", e.code);
            assert!(!e.what_was_protected.as_str().is_empty());
            assert_eq!(
                originals(&w),
                before,
                "{file} {point:?}: the originals are intact"
            );
            assert!(w.temp_files(&w.codex_path()).is_empty(), "{file} {point:?}");
            assert!(w.temp_files(&w.kilo_path()).is_empty(), "{file} {point:?}");
            let rows = w.history().rows;
            assert_eq!(rows.len(), 1);
            assert!(
                matches!(
                    rows[0].state,
                    OperationStateView::Failed | OperationStateView::Recovered
                ),
                "{file} {point:?}: {:?}",
                rows[0].state
            );
            assert_eq!(w.history().recovery_required, 0);
            // a snapshot and an audit record exist even for the failed operation
            assert_eq!(w.count("SELECT count(*) FROM audit_history"), 1);
            assert_eq!(w.count("SELECT count(*) FROM snapshot"), 1);
            if rows[0].state == OperationStateView::Recovered {
                recovered += 1;
            }
            cases += 1;
        }
    }
    assert_eq!(cases, 12);
    assert!(recovered >= 1, "some case needed the automatic restore");
    println!(
        "TST-43 write steps: {cases} cases (6 points x 2 files), {recovered} needed the automatic restore, 0 originals changed"
    );
}

#[test]
fn tst_43_a_failure_while_the_snapshot_is_made_writes_nothing() {
    for (i, point) in [
        SnapPoint::AfterEntry(1),
        SnapPoint::AfterEntry(2),
        SnapPoint::BeforeManifest,
    ]
    .into_iter()
    .enumerate()
    {
        let hooks = WriteHooks {
            snapshot: Some(Arc::new(move |p| (p == point).then_some(112))),
            ..WriteHooks::default()
        };
        let w = World::new(&format!("ws-43s-{i}"), hooks);
        w.standard();
        let before = originals(&w);
        let (r, _) = w.run(two_files(&w));
        let e = r.unwrap_err();
        assert_eq!(e.code, "AMS-ENG-010", "{point:?}");
        assert_eq!(originals(&w), before);
        assert_eq!(w.snapshot_dirs(), 0, "no restore point without a manifest");
        assert_eq!(w.count("SELECT count(*) FROM snapshot"), 0);
        assert_eq!(w.history().rows.len(), 1);
        // the folder of the interrupted snapshot is an orphan; the next start removes it
        let leftovers = std::fs::read_dir(w.p.data.join("snapshots"))
            .map(|rd| rd.count())
            .unwrap_or(0);
        assert!(leftovers <= 1);
        drop(w.svc);
    }
}

#[test]
fn tst_43_a_file_edited_from_outside_is_never_overwritten() {
    // between the plan and the apply
    let w = World::new("ws-43-stale", WriteHooks::default());
    w.standard();
    let review = w.write.create_plan(two_files(&w)).unwrap();
    let theirs = b"# edited by hand after the plan\n";
    std::fs::write(w.kilo_path(), theirs).unwrap();
    let (r, _) = w.apply_review(&review);
    assert_eq!(r.unwrap_err().code, "AMS-ENG-005");
    assert_eq!(std::fs::read(w.kilo_path()).unwrap(), theirs);

    // in the middle of the write of the second path: the first is restored, the edit stays
    let fault = Arc::new(Fault::default());
    let w = World::new("ws-43-stale2", hooks_with(&fault));
    w.standard();
    let before_codex = sha(&w.codex_path());
    let review = w.write.create_plan(two_files(&w)).unwrap();
    fault.arm(vec![
        Rule {
            point: WritePoint::AfterRecheck,
            file: KILO,
            nth: 1,
            code: None,
            outside_edit: Some(theirs.to_vec()),
        },
        Rule {
            point: WritePoint::AfterRecheck,
            file: CODEX,
            nth: 1,
            code: None,
            outside_edit: None,
        },
    ]);
    let (r, _) = w.apply_review(&review);
    let e = r.unwrap_err();
    assert_eq!(e.code, "AMS-ENG-005", "{}", e.code);
    assert_eq!(
        std::fs::read(w.kilo_path()).unwrap(),
        theirs,
        "the edit stays"
    );
    assert_eq!(
        sha(&w.codex_path()),
        before_codex,
        "the first path is restored"
    );
}

#[test]
fn tst_43_permission_loss_on_either_file_restores_the_other_and_a_later_plan_works() {
    for (n, second_is_kilo) in [false, true].into_iter().enumerate() {
        let w = World::new(&format!("ws-43-perm-{n}"), WriteHooks::default());
        w.standard();
        let before = originals(&w);
        let review = w.write.create_plan(two_files(&w)).unwrap();
        let p = if second_is_kilo {
            w.kilo_path()
        } else {
            w.codex_path()
        };
        let mut perm = std::fs::metadata(&p).unwrap().permissions();
        perm.set_readonly(true);
        std::fs::set_permissions(&p, perm).unwrap();
        let (r, _) = w.apply_review(&review);
        assert!(r.is_err(), "{p:?}");
        let mut perm = std::fs::metadata(&p).unwrap().permissions();
        #[allow(clippy::permissions_set_readonly_false)]
        perm.set_readonly(false);
        std::fs::set_permissions(&p, perm).unwrap();
        assert_eq!(originals(&w), before, "{p:?}: the originals are intact");
        // a fresh plan after the permission is back works
        let again = w.write.create_plan(two_files(&w)).unwrap();
        let (r, _) = w.apply_review(&again);
        assert_eq!(r.unwrap().result, ApplyResultView::Applied);
    }
}
#[test]
fn tst_43_a_file_held_open_by_another_process_fails_the_write_and_keeps_the_original() {
    use std::os::windows::fs::OpenOptionsExt;
    let w = World::new("ws-43-lock", hooks_with(&Arc::new(Fault::default())));
    w.standard();
    let before = originals(&w);
    let review = w.write.create_plan(two_files(&w)).unwrap();
    // an exclusive handle: no sharing at all, like a client that keeps its config open
    let holder = std::fs::OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(w.kilo_path())
        .unwrap();
    let (r, _) = w.apply_review(&review);
    let e = r.unwrap_err();
    assert!(
        matches!(e.code, "AMS-ENG-010" | "AMS-ENG-011"),
        "{}",
        e.code
    );
    drop(holder);
    assert_eq!(originals(&w), before);
    assert!(w.temp_files(&w.codex_path()).is_empty());
    assert!(w.temp_files(&w.kilo_path()).is_empty());
}

#[test]
fn tst_43_a_post_write_mismatch_is_reported_and_an_outside_edit_is_not_overwritten() {
    // the reparse swap: another writer changes the file right after the replace
    let fault = Arc::new(Fault::default());
    let w = World::new("ws-43-swap", hooks_with(&fault));
    w.standard();
    let before_codex = sha(&w.codex_path());
    let review = w.write.create_plan(two_files(&w)).unwrap();
    let swapped = b"# swapped in by another program\n".to_vec();
    fault.arm(vec![Rule {
        point: WritePoint::AfterReplace,
        file: KILO,
        nth: 1,
        code: None,
        outside_edit: Some(swapped.clone()),
    }]);
    let (r, _) = w.apply_review(&review);
    let e = r.unwrap_err();
    assert_eq!(e.code, "AMS-ENG-012", "{}", e.code);
    assert_eq!(
        std::fs::read(w.kilo_path()).unwrap(),
        swapped,
        "not overwritten"
    );
    assert_eq!(
        sha(&w.codex_path()),
        before_codex,
        "the other file is back as it was"
    );
    let rows = w.history().rows;
    assert_eq!(rows[0].state, OperationStateView::PartialRecovery);
    assert_eq!(w.history().recovery_required, 0);
}

#[test]
fn tst_43_a_rollback_that_fails_is_reported_and_the_snapshot_restores_later() {
    let fault = Arc::new(Fault::default());
    let w = World::new("ws-43-rbf", hooks_with(&fault));
    w.standard();
    let before = originals(&w);
    let review = w.write.create_plan(two_files(&w)).unwrap();
    let first = &review.targets[0].resolved_path;
    let (first_file, second_file) = if first.as_str().to_lowercase().ends_with(CODEX) {
        (CODEX, KILO)
    } else {
        (KILO, CODEX)
    };
    // the second path fails to write, and then the restore of the first path fails too
    fault.arm(vec![
        Rule {
            point: WritePoint::TempWritten,
            file: second_file,
            nth: 1,
            code: Some(112),
            outside_edit: None,
        },
        Rule {
            point: WritePoint::TempWritten,
            file: first_file,
            nth: 2,
            code: Some(112),
            outside_edit: None,
        },
    ]);
    let (r, _) = w.apply_review(&review);
    let e = r.unwrap_err();
    assert_eq!(e.code, "AMS-ENG-011");
    assert!(
        e.what_was_protected
            .as_str()
            .contains("could not be restored"),
        "{}",
        e.what_was_protected.as_str()
    );
    fault.disarm();
    let rows = w.history().rows;
    assert_eq!(rows[0].state, OperationStateView::PartialRecovery);
    assert_ne!(originals(&w), before, "one file still holds the new bytes");
    // Activity offers the restore of that operation; it brings every path back
    assert!(rows[0].can_restore);
    let restore = w.write.restore_preview(rows[0].operation).unwrap();
    w.write
        .confirm(
            restore.plan,
            restore.confirm_token,
            &restore.required_acks(),
        )
        .unwrap();
    w.write
        .restore(restore.plan, &CancelToken::default(), &mut |_| {})
        .unwrap();
    assert_eq!(originals(&w), before);
}

// ------------------------------------------------------------------------ stray temporary files

#[test]
fn a_write_sweeps_the_stray_temporary_file_of_a_dead_process_next_to_its_target() {
    let w = World::new("ws-stray", WriteHooks::default());
    w.standard();
    let stray = w.codex_path().with_file_name(".ams-tmp-2000001-9");
    let other = w.codex_path().with_file_name(".ams-tmp-notmine");
    std::fs::write(&stray, b"half a write").unwrap();
    std::fs::write(&other, b"not ours").unwrap();
    let (r, _) = w.run(disable(w.binding(ClientId::Codex, "local-tool")));
    r.unwrap();
    assert!(!stray.exists(), "the stray file of AMS's own pattern went");
    assert!(other.exists(), "a file of another shape stays");
}

// ----------------------------------------------------------------- retention (TST-S2 in the product)

#[test]
fn the_total_cap_prunes_older_snapshots_and_the_review_says_so() {
    let policy = RetentionPolicy {
        keep_days: 30,
        keep_last: 1,
        cap_bytes: 2_000,
        cap_keep_last: 1,
    };
    let w = World::new(
        "ws-cap",
        WriteHooks {
            policy: Some(policy),
            ..WriteHooks::default()
        },
    );
    w.standard();
    let item = w.binding(ClientId::Codex, "local-tool");
    let mut warned = false;
    for i in 0..6 {
        let request = if i % 2 == 0 {
            disable(item)
        } else {
            WritePlanRequest::UpdateBinding {
                item,
                edit: BindingEdit {
                    enabled: Some(true),
                    endpoint: None,
                },
            }
        };
        let review = w.write.create_plan(request).unwrap();
        warned |= review
            .warnings
            .iter()
            .any(|x| x.kind == WarningKind::SnapshotCap);
        let (r, _) = w.apply_review(&review);
        r.unwrap();
    }
    assert!(warned, "the review warned that the cap would be passed");
    assert!(
        w.snapshot_dirs() < 6,
        "{} snapshot folders after 6 writes",
        w.snapshot_dirs()
    );
    // the newest operation can still be restored
    let newest = w.history().rows[0].operation;
    let restore = w.write.restore_preview(newest).unwrap();
    assert_eq!(restore.kind, ReviewKind::Restore);
}

#[test]
fn the_snapshot_error_for_read_only_mode_is_its_own_code() {
    assert_eq!(
        SnapshotError::ReadOnly.to_string(),
        "AMS-SNP-006 the mode is read-only"
    );
}

// ---------------------------------------------------------------------- drift types on the review

#[test]
fn a_plan_review_names_the_drift_it_fixes() {
    use ams_view::DriftKind;
    let w = World::new("ws-drift", WriteHooks::default());
    w.standard();
    let (r, _) = w.run(WritePlanRequest::RemoveBinding {
        item: w.binding(ClientId::Kilo, "local-tool"),
    });
    r.unwrap();
    w.rescan();
    let codex = w.binding(ClientId::Codex, "local-tool");
    let add = w
        .write
        .create_plan(WritePlanRequest::AddBinding {
            from: codex,
            to: ClientId::Kilo,
            on_conflict: ConflictChoice::KeepTarget,
        })
        .unwrap();
    assert_eq!(add.drift, vec![DriftKind::MissingBinding]);
    let dis = w.write.create_plan(disable(codex)).unwrap();
    assert_eq!(dis.drift, vec![DriftKind::StructuralDifference]);
    let rm = w
        .write
        .create_plan(WritePlanRequest::RemoveBinding { item: codex })
        .unwrap();
    assert!(rm.drift.is_empty());
    let raw = w
        .write
        .create_plan(WritePlanRequest::RawEdit {
            item: codex,
            text: format!(
                "{}\n# n\n",
                std::fs::read_to_string(w.codex_path()).unwrap()
            ),
        })
        .unwrap();
    assert!(raw.drift.is_empty());
    let _ = both(&w);
}

impl World {
    fn apply_review_restore(
        &self,
        review: &ams_view::PlanReview,
    ) -> (
        Result<ams_view::ApplyOutcome, ams_view::UserFacingError>,
        Vec<ApplyEvent>,
    ) {
        self.write
            .confirm(review.plan, review.confirm_token, &review.required_acks())
            .unwrap();
        let mut events = Vec::new();
        let r = self
            .write
            .restore(review.plan, &CancelToken::default(), &mut |e| {
                events.push(e)
            });
        (r, events)
    }
}
