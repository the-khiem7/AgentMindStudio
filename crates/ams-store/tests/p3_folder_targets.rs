//! Folder targets in the journal and the snapshot index (schema step 9, additive): one path row per
//! file, the tree fingerprint of an operation and of a snapshot, recovery data that survives a
//! restart, and a schema that holds no file name below the folder and no content.
//! Run: cargo test -p ams-store --test p3_folder_targets -- --nocapture
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::print_stdout,
    clippy::panic
)] // test code
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicI64, Ordering};
use std::time::Instant;

use ams_core::folderports::{FolderTarget, TreeSnapshotRequest};
use ams_core::ops::{
    FileFp, OpState, Operation, OperationId, PlanId, PlanKind, SnapshotId, TargetPath,
};
use ams_core::snapshot::EntryKind;
use ams_core::tree::{CandidateTree, TreeCaps, TreeFp};
use ams_core::txports::{
    AdapterId, AuditPath, AuditRecord, AuditResult, ClockIds, JournalError, JournalPort,
    OperationRecord, PathProgress, PathRecord, SnapshotPort, SourceId, TreeRecord,
};
use ams_platform::filesnap::FileSnapshots;
use ams_platform::fsx::{create_junction, verbatim};
use ams_platform::sandbox::Sandbox;
use ams_store::journal::{SqliteJournal, id_bytes};
use ams_store::*;
use rusqlite::{Connection, params};

#[derive(Debug)]
struct Clock(AtomicI64);
impl ClockIds for Clock {
    fn now(&self) -> i64 {
        self.0.fetch_add(1, Ordering::SeqCst)
    }
    fn next_id(&self) -> u64 {
        self.0.fetch_add(1, Ordering::SeqCst) as u64
    }
    fn mint_token(&self) -> u128 {
        0
    }
}

fn clock() -> Arc<Clock> {
    Arc::new(Clock(AtomicI64::new(1_000)))
}

fn open(p: &Path) -> SqliteJournal {
    SqliteJournal::open(p, clock()).unwrap()
}

fn win(p: &Path) -> PathBuf {
    PathBuf::from(p.to_string_lossy().replace('/', "\\"))
}

const FOLDER: &str = r"C:\Users\test\.client\skills\alpha";

/// The tree of `n` files and the path record of each (an install: every file is added).
fn tree(n: usize) -> CandidateTree {
    let mut files = vec![("SKILL.md".to_owned(), b"---\nname: alpha\n---\n".to_vec())];
    for i in 1..n {
        files.push((
            format!("d{}/f{i}.txt", i % 10),
            format!("file {i}").into_bytes(),
        ));
    }
    CandidateTree::new(files).unwrap()
}

fn install_record(id: u64, t: &CandidateTree) -> OperationRecord {
    OperationRecord {
        id: OperationId(id),
        plan: PlanId(id + 5000),
        kind: PlanKind::Domain(Operation::AddBinding),
        state: OpState::Planned,
        attempts: 0,
        paths: t
            .iter()
            .map(|(rel, b)| PathRecord {
                target: TargetPath(format!("{FOLDER}\\{}", rel.replace('/', "\\"))),
                adapter: AdapterId("test".into()),
                source: SourceId("skills".into()),
                display: format!("$HOME/.client/skills/alpha/{rel}"),
                before: FileFp::Absent,
                after: FileFp::of(b),
                progress: PathProgress::Pending,
            })
            .collect(),
        snapshot: None,
        code: None,
        restores: None,
        created: id as i64,
        updated: id as i64,
    }
}

fn tree_record(before: Option<&CandidateTree>, after: Option<&CandidateTree>) -> TreeRecord {
    TreeRecord {
        folder: TargetPath(FOLDER.to_owned()),
        name: "alpha".to_owned(),
        adapter: AdapterId("test".into()),
        source: SourceId("skills".into()),
        before: before.map(|t| t.fp().digest()),
        after: after.map(|t| t.fp().digest()),
        before_files: before.map_or(0, |t| t.len() as u64),
        after_files: after.map_or(0, |t| t.len() as u64),
    }
}

#[test]
fn a_folder_operation_has_one_path_row_per_file_and_a_tree_record() {
    for n in [1usize, 100, 1000] {
        let dir = tempfile::tempdir().unwrap();
        let j = open(&dir.path().join("ams.db"));
        let t = tree(n);
        let op = OperationId(1);
        let t0 = Instant::now();
        j.begin(install_record(1, &t)).unwrap();
        j.set_tree(op, tree_record(None, Some(&t))).unwrap();
        j.transition(op, OpState::Confirmed, None).unwrap();
        let d_begin = t0.elapsed();

        let rows: i64 = j
            .with_connection(|c| {
                c.query_row(
                    "SELECT count(*) FROM operation_path WHERE operation_id = ?1",
                    [&id_bytes(1)[..]],
                    |r| r.get(0),
                )
            })
            .unwrap();
        assert_eq!(rows, n as i64, "one path row per file");
        let trees: i64 = j
            .with_connection(|c| {
                c.query_row("SELECT count(*) FROM operation_tree", [], |r| r.get(0))
            })
            .unwrap();
        assert_eq!(trees, 1, "one tree row per operation");

        let got = j.tree(op).unwrap().expect("tree record");
        assert_eq!(got, tree_record(None, Some(&t)));
        assert_eq!(got.before, None);
        assert_eq!(got.after, Some(t.fp().digest()));

        // progress of every file in one statement, then read back
        for to in [OpState::Snapshotting, OpState::Applying] {
            j.transition(op, to, None).unwrap();
        }
        let t1 = Instant::now();
        for p in [
            PathProgress::Snapshotted,
            PathProgress::Written,
            PathProgress::Verified,
        ] {
            j.set_progress_all(op, p).unwrap();
            let r = j.load(op).unwrap();
            assert_eq!(r.paths.len(), n);
            assert!(r.paths.iter().all(|x| x.progress == p));
        }
        let d_progress = t1.elapsed();
        j.transition(op, OpState::Verifying, None).unwrap();
        // the audit record carries one row per file too
        let t2 = Instant::now();
        j.audit(AuditRecord {
            operation: op,
            plan: PlanId(5001),
            kind: PlanKind::Domain(Operation::AddBinding),
            adapters: vec!["test@1.0".into()],
            paths: install_record(1, &t)
                .paths
                .iter()
                .map(|p| AuditPath {
                    target: p.target.clone(),
                    before: p.before,
                    after: p.after,
                })
                .collect(),
            snapshot: None,
            result: AuditResult::Succeeded,
            codes: vec![],
            restores: None,
            at: 5,
        })
        .unwrap();
        j.transition(op, OpState::Succeeded, None).unwrap();
        let d_audit = t2.elapsed();
        let (rec, audit) = j.history().unwrap().into_iter().next().unwrap();
        assert_eq!(rec.state, OpState::Succeeded);
        assert_eq!(audit.unwrap().paths.len(), n);
        println!(
            "RESULT P3.store journal of a folder operation, {n} files: begin+tree {} ms, 3 progress sweeps {} ms, audit {} ms",
            d_begin.as_millis(),
            d_progress.as_millis(),
            d_audit.as_millis()
        );
    }
}

#[test]
fn a_file_operation_has_no_tree_record_and_the_tree_is_replaced_by_a_second_call() {
    let dir = tempfile::tempdir().unwrap();
    let j = open(&dir.path().join("ams.db"));
    let t = tree(3);
    j.begin(install_record(1, &t)).unwrap();
    j.begin(install_record(2, &t)).unwrap();
    assert_eq!(j.tree(OperationId(1)).unwrap(), None);
    j.set_tree(OperationId(2), tree_record(None, Some(&t)))
        .unwrap();
    let u = tree(5);
    j.set_tree(OperationId(2), tree_record(Some(&t), Some(&u)))
        .unwrap();
    assert_eq!(
        j.tree(OperationId(2)).unwrap(),
        Some(tree_record(Some(&t), Some(&u)))
    );
    // an operation that does not exist has no tree row (the foreign key)
    assert!(j.set_tree(OperationId(9), tree_record(None, None)).is_err());
    // a removal has no after digest and no file after
    j.begin(install_record(3, &t)).unwrap();
    j.set_tree(OperationId(3), tree_record(Some(&t), None))
        .unwrap();
    let rec = j.tree(OperationId(3)).unwrap().unwrap();
    assert_eq!((rec.after, rec.after_files), (None, 0));
}

#[test]
fn the_tree_record_survives_a_restart_and_the_interrupted_operation_is_recoverable() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("ams.db");
    let t = tree(40);
    {
        let j = open(&p);
        j.begin(install_record(1, &t)).unwrap();
        j.set_tree(OperationId(1), tree_record(None, Some(&t)))
            .unwrap();
        for s in [OpState::Confirmed, OpState::Snapshotting, OpState::Applying] {
            j.transition(OperationId(1), s, None).unwrap();
        }
        j.set_progress_all(OperationId(1), PathProgress::Written)
            .unwrap();
        // the process dies here: nothing else is written
    }
    let j = open(&p);
    assert_eq!(j.interrupted_at_open(), [OperationId(1)]);
    let rec = j.load(OperationId(1)).unwrap();
    assert_eq!(rec.state, OpState::RecoveryRequired);
    assert_eq!(rec.code.as_deref(), Some("AMS-ENG-016"));
    assert_eq!(rec.paths.len(), 40);
    assert!(
        rec.paths
            .iter()
            .all(|x| x.progress == PathProgress::Written)
    );
    assert_eq!(
        j.tree(OperationId(1)).unwrap(),
        Some(tree_record(None, Some(&t)))
    );
    // recovery runs and ends the operation
    j.transition(OperationId(1), OpState::Recovering, None)
        .unwrap();
    j.set_progress_all(OperationId(1), PathProgress::RolledBack)
        .unwrap();
    j.transition(OperationId(1), OpState::Recovered, None)
        .unwrap();
    assert_eq!(j.load(OperationId(1)).unwrap().state, OpState::Recovered);
}

#[test]
fn step_9_is_additive_a_step_8_database_keeps_every_row() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("ams.db");
    {
        let c = open_and_prepare(&p, &STEPS[..8], 10).unwrap();
        c.execute(
            "INSERT INTO operation (id, plan_id, state, created_at, updated_at, kind)
             VALUES (?1, ?1, 'succeeded', 1, 1, 'raw_edit')",
            [&id_bytes(1)[..]],
        )
        .unwrap();
        c.execute(
            "INSERT INTO snapshot (id, operation_id, created_at, verified) VALUES (?1,?2,5,1)",
            params![&id_bytes(50)[..], &id_bytes(1)[..]],
        )
        .unwrap();
        c.execute(
            "INSERT INTO snapshot_entry VALUES (?1,'e0001','$HOME/f0.toml','file',5,'sha256',zeroblob(32),1)",
            [&id_bytes(50)[..]],
        )
        .unwrap();
        let tables: i64 = c
            .query_row(
                "SELECT count(*) FROM sqlite_master WHERE name IN ('operation_tree','snapshot_tree')",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(tables, 0);
    }
    let before_sql = {
        let c = Connection::open(&p).unwrap();
        schema_of(
            &c,
            &[
                "operation",
                "operation_path",
                "snapshot",
                "snapshot_entry",
                "audit_history",
                "audit_path",
            ],
        )
    };
    let j = open(&p);
    assert_eq!(j.load(OperationId(1)).unwrap().state, OpState::Succeeded);
    assert_eq!(j.list_snapshots().unwrap().len(), 1);
    assert_eq!(j.tree(OperationId(1)).unwrap(), None);
    assert_eq!(j.snapshot_tree(SnapshotId(50)).unwrap(), None);
    drop(j);
    let c = Connection::open(&p).unwrap();
    let after_sql = schema_of(
        &c,
        &[
            "operation",
            "operation_path",
            "snapshot",
            "snapshot_entry",
            "audit_history",
            "audit_path",
        ],
    );
    assert_eq!(before_sql, after_sql, "no existing table changed");
    let steps: i64 = c
        .query_row("SELECT count(*) FROM ams_schema_steps", [], |r| r.get(0))
        .unwrap();
    assert_eq!(steps, 9);
    // reopening changes nothing
    drop(c);
    open(&p);
    let c = Connection::open(&p).unwrap();
    let steps: i64 = c
        .query_row("SELECT count(*) FROM ams_schema_steps", [], |r| r.get(0))
        .unwrap();
    assert_eq!(steps, 9);
}

fn schema_of(c: &Connection, tables: &[&str]) -> Vec<String> {
    tables
        .iter()
        .map(|t| {
            c.query_row("SELECT sql FROM sqlite_master WHERE name = ?1", [t], |r| {
                r.get::<_, String>(0)
            })
            .unwrap()
        })
        .collect()
}

#[test]
fn the_new_tables_refuse_bad_rows_and_hold_no_secret_or_content_column() {
    let dir = tempfile::tempdir().unwrap();
    let c = open_and_prepare(&dir.path().join("ams.db"), STEPS, 0).unwrap();
    c.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
    c.execute(
        "INSERT INTO operation (id, plan_id, state, created_at, updated_at) VALUES (?1,?1,'planned',1,1)",
        [&id_bytes(1)[..]],
    )
    .unwrap();
    let ins = |digest: Vec<u8>, files: i64, folder: &str| {
        c.execute(
            "INSERT INTO operation_tree
               (operation_id, folder_path, folder_name, adapter_id, source_id, before_digest,
                after_digest, before_files, after_files)
             VALUES (?1,?2,'alpha','test','skills',NULL,?3,0,?4)",
            params![&id_bytes(1)[..], folder, digest, files],
        )
    };
    assert!(
        ins(vec![0; 31], 1, "f").is_err(),
        "a digest of the wrong length"
    );
    assert!(ins(vec![0; 32], -1, "f").is_err(), "a negative count");
    assert!(ins(vec![0; 32], 1, "").is_err(), "an empty folder path");
    assert!(
        c.execute(
            "INSERT INTO operation_tree
               (operation_id, folder_path, folder_name, adapter_id, source_id, before_digest,
                after_digest, before_files, after_files)
             VALUES (?1,'f','alpha','test','skills',NULL,NULL,0,3)",
            [&id_bytes(1)[..]],
        )
        .is_err(),
        "files after the operation with no tree digest"
    );
    ins(vec![0; 32], 1, "f").unwrap();
    // a tree row of an unknown operation, and the removal of an operation that has a tree
    assert!(
        c.execute(
            "INSERT INTO operation_tree
               (operation_id, folder_path, folder_name, adapter_id, source_id, before_digest,
                after_digest, before_files, after_files)
             VALUES (?1,'f','alpha','test','skills',NULL,NULL,0,0)",
            [&id_bytes(7)[..]],
        )
        .is_err()
    );
    assert!(
        c.execute("DELETE FROM operation WHERE id = ?1", [&id_bytes(1)[..]])
            .is_err()
    );
    assert!(
        c.execute(
            "INSERT INTO snapshot_tree VALUES (?1,'f',zeroblob(31),1,1,0)",
            [&id_bytes(1)[..]]
        )
        .is_err()
    );

    // no column that could hold a secret or content (the lists of the other schema tests)
    let deny = [
        "password",
        "token",
        "secret",
        "header",
        "env",
        "content",
        "bytes",
        "value",
        "credential",
        "key_material",
        "body",
        "text",
        "message",
        "payload",
        "raw",
        "data",
        "excerpt",
    ];
    for t in ["operation_tree", "snapshot_tree"] {
        let cols: Vec<(String, String)> = c
            .prepare(&format!("SELECT name, type FROM pragma_table_info('{t}')"))
            .unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .map(|x| x.unwrap())
            .collect();
        for (name, ty) in cols {
            assert!(!name.split('_').any(|w| deny.contains(&w)), "{t}.{name}");
            if ty == "BLOB" {
                assert!(
                    [
                        "operation_id",
                        "snapshot_id",
                        "before_digest",
                        "after_digest",
                        "digest"
                    ]
                    .contains(&name.as_str()),
                    "unexpected BLOB column {t}.{name}"
                );
            }
        }
    }
}

fn make_folder(sb: &Sandbox, t: &CandidateTree) -> (PathBuf, FolderTarget) {
    let root = win(&sb.p("client/skills"));
    for (rel, b) in t.iter() {
        let p = root.join("alpha").join(rel.replace('/', "\\"));
        std::fs::create_dir_all(verbatim(p.parent().unwrap())).unwrap();
        std::fs::write(verbatim(&p), b).unwrap();
    }
    let target = FolderTarget {
        root: TargetPath(root.to_string_lossy().into_owned()),
        name: "alpha".into(),
    };
    (root, target)
}

#[test]
fn a_tree_snapshot_is_indexed_one_row_per_file_with_the_fingerprint_and_reads_back() {
    for n in [1usize, 100, 1000] {
        let sb = Sandbox::new("p3-snap");
        let t = tree(n);
        let (_, target) = make_folder(&sb, &t);
        let snaps = FileSnapshots::new(
            win(&sb.p("ams-data/snapshots")),
            clock(),
            Default::default(),
        );
        let info = snaps
            .create_tree(&TreeSnapshotRequest {
                operation: OperationId(1),
                target: target.clone(),
                caps: TreeCaps::D58,
            })
            .unwrap();
        let facts = snaps.tree_of(info.id).unwrap().unwrap();
        let rows = snaps.entries(info.id).unwrap();

        let dir = tempfile::tempdir().unwrap();
        let j = open(&dir.path().join("ams.db"));
        j.begin(install_record(1, &t)).unwrap();
        let t0 = Instant::now();
        j.record_snapshot_tree(OperationId(1), info.id, &rows, &facts)
            .unwrap();
        let d_index = t0.elapsed();

        let count: i64 = j
            .with_connection(|c| {
                c.query_row("SELECT count(*) FROM snapshot_entry", [], |r| r.get(0))
            })
            .unwrap();
        assert_eq!(count, n as i64, "{n}: one entry row per file");
        // the index and the manifest agree on every fact
        let from_index = j.snapshot_tree(info.id).unwrap().expect("tree row");
        assert_eq!(from_index, facts, "{n}");
        assert_eq!(from_index.digest, t.fp().digest());
        assert_eq!(from_index.files, n as u64);
        // the listed snapshot names every file by its path
        let listed = j.list_snapshots().unwrap();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].targets.len(), n);
        assert!(
            listed[0]
                .targets
                .iter()
                .all(|p| p.0.starts_with(&target.folder().0))
        );
        // a tree row without entries, or entries of a snapshot that has no tree row, read back as such
        assert_eq!(j.snapshot_tree(SnapshotId(999)).unwrap(), None);
        // the rebuilt fingerprint of the index rows is the tree fingerprint
        let mut fp = TreeFp::new();
        let index =
            j.with_connection(|c| ams_store::snapshot::read_index(c, id_bytes(info.id.0)).unwrap());
        for e in &index {
            let rel = e.token[target.folder().0.len() + 1..].replace('\\', "/");
            fp.insert(
                rel,
                FileFp::Present {
                    len: e.len,
                    sha256: e.digest,
                },
            );
        }
        assert_eq!(fp.digest(), t.fp().digest(), "{n}");
        println!(
            "RESULT P3.store snapshot index of a folder, {n} files: indexed in {} ms",
            d_index.as_millis()
        );
    }
}

#[test]
fn a_recorded_link_is_a_link_row_and_a_second_index_of_the_same_snapshot_is_refused() {
    let sb = Sandbox::new("p3-link");
    let t = tree(5);
    let (root, target) = make_folder(&sb, &t);
    let outside = win(&sb.p("outside"));
    std::fs::create_dir_all(verbatim(&outside)).unwrap();
    std::fs::write(verbatim(&outside.join("x.txt")), b"outside").unwrap();
    create_junction(&root.join("alpha").join("refs"), &outside).unwrap();
    let snaps = FileSnapshots::new(
        win(&sb.p("ams-data/snapshots")),
        clock(),
        Default::default(),
    );
    let info = snaps
        .create_tree(&TreeSnapshotRequest {
            operation: OperationId(1),
            target,
            caps: TreeCaps::D58,
        })
        .unwrap();
    let facts = snaps.tree_of(info.id).unwrap().unwrap();
    let rows = snaps.entries(info.id).unwrap();
    assert!(rows.iter().any(|e| e.kind == EntryKind::Link));
    let dir = tempfile::tempdir().unwrap();
    let j = open(&dir.path().join("ams.db"));
    j.begin(install_record(1, &t)).unwrap();
    j.record_snapshot_tree(OperationId(1), info.id, &rows, &facts)
        .unwrap();
    let back = j.snapshot_tree(info.id).unwrap().unwrap();
    assert_eq!(back.links, vec!["refs".to_owned()]);
    assert_eq!(back.files, 5);
    assert!(
        !back.rels.iter().any(|r| r.starts_with("refs")),
        "nothing below the link"
    );
    // the same snapshot cannot be indexed twice, and the failed call leaves the first intact
    let err = j.record_snapshot_tree(OperationId(1), info.id, &rows, &facts);
    assert!(matches!(err, Err(JournalError::Io(_))));
    assert_eq!(j.snapshot_tree(info.id).unwrap().unwrap(), back);
}
