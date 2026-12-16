#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::print_stdout
)] // test code
//! GT-06 read foundation boundary suite (TST-S7), run against the product store and its seven schema steps.
//! TST-S7 store parts: schema without secret or snapshot-content columns, step idempotence, checksum,
//! rollback and reopen, shared-content deletion guard, state transitions and interrupted-state
//! classification. Source: SPK-4 H2, H5, H11 (TST-47, TST-52) over the three schema steps of SPK-4.
use ams_store::*;
use rusqlite::{Connection, params};

const NOW: i64 = 1_800_000_000_000;

fn id(n: u8) -> Vec<u8> {
    let mut b = vec![0u8; 16];
    b[15] = n;
    b
}

fn rows(c: &Connection) -> Vec<(u32, String)> {
    c.prepare("SELECT step, hex(checksum) FROM ams_schema_steps ORDER BY step")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap()
        .map(|x| x.unwrap())
        .collect()
}

fn step(s: &Step) -> Step {
    Step {
        n: s.n,
        name: s.name,
        sql: s.sql,
    }
}

fn count(c: &Connection, t: &str) -> i64 {
    c.query_row(&format!("SELECT count(*) FROM {t}"), [], |r| r.get(0))
        .unwrap()
}

#[test]
fn s7_10_schema_has_no_secret_or_snapshot_content_columns() {
    let dir = tempfile::tempdir().unwrap();
    let c = open_and_prepare(&dir.path().join("ams.db"), STEPS, NOW).unwrap();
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
    ];
    // reviewed exceptions: path tokens, and the setting value restricted by its kind
    // (the observation steps 0005 to 0007 add two more path tokens, bounded by CHECK constraints)
    let allowed = [
        ("snapshot_entry", "target_token"),
        ("binding", "target_token"),
        ("setting", "value"),
        ("source", "path_token"),
        ("custom_folder", "path_token"),
        ("operation_path", "path_token"),
        ("audit_path", "path_token"),
    ];
    let tables: Vec<String> = c
        .prepare("SELECT name FROM sqlite_master WHERE type='table'")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .map(|x| x.unwrap())
        .collect();
    let (mut hits, mut cols_seen, mut blobs) = (vec![], 0, vec![]);
    for t in &tables {
        let cols: Vec<(String, String)> = c
            .prepare(&format!("SELECT name, type FROM pragma_table_info('{t}')"))
            .unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .map(|x| x.unwrap())
            .collect();
        for (col, ty) in cols {
            cols_seen += 1;
            if col.split('_').any(|w| deny.contains(&w))
                && !allowed.contains(&(t.as_str(), col.as_str()))
            {
                hits.push(format!("{t}.{col}"));
            }
            if ty == "BLOB" {
                blobs.push(format!("{t}.{col}"));
            }
        }
    }
    assert!(hits.is_empty(), "deny-list hits {hits:?}");
    // every BLOB column is an identifier, a fingerprint, a digest or a checksum (fixed lengths 16 or 32 enforced by CHECK)
    for b in &blobs {
        let name = b.split('.').nth(1).unwrap();
        assert!(
            [
                "id",
                "plan_id",
                "operation_id",
                "snapshot_id",
                "installed_id",
                "binding_id",
                "scan_run_id",
                "digest",
                "restores_id",
                "before_digest",
                "after_digest",
                "fingerprint",
                "checksum"
            ]
            .contains(&name),
            "unexpected BLOB column {b}"
        );
    }
    // snapshot_entry stores a digest and a length, never bytes
    let entry_cols: Vec<String> = c
        .prepare("SELECT name FROM pragma_table_info('snapshot_entry')")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .map(|x| x.unwrap())
        .collect();
    assert_eq!(
        entry_cols,
        [
            "snapshot_id",
            "entry_key",
            "target_token",
            "kind",
            "byte_length",
            "algo",
            "digest",
            "ordinal"
        ]
    );
    // the setting kind rejects a secret kind and a BLOB value (direct SQL)
    assert!(
        c.execute("INSERT INTO setting VALUES ('x','secret','v')", [])
            .is_err()
    );
    assert!(
        c.execute("INSERT INTO setting VALUES ('x','string','v')", [])
            .is_err()
    );
    assert!(
        c.execute("INSERT INTO setting VALUES ('x','int', x'00')", [])
            .is_err()
    );
    // a digest of the wrong length is refused
    c.execute("INSERT INTO operation (id, plan_id, state, created_at, updated_at) VALUES (?1,?1,'planned',1,1)", [id(1)]).unwrap();
    c.execute(
        "INSERT INTO snapshot (id, operation_id, created_at, verified) VALUES (?1,?2,1,1)",
        params![id(2), id(1)],
    )
    .unwrap();
    assert!(
        c.execute(
            "INSERT INTO snapshot_entry VALUES (?1,'e1','t','file',1,'sha256',x'00',1)",
            [id(2)]
        )
        .is_err()
    );
    part(
        "S7-10",
        "TST-S7 schema excludes secrets and snapshot content",
        "deny-list over every column of every table, BLOB column review, snapshot_entry column list, CHECK constraints",
        &format!(
            "{} tables, {cols_seen} columns, 0 unexpected hits, {} BLOB columns all id/digest/checksum, secret kind refused",
            tables.len(),
            blobs.len()
        ),
    );
}

#[test]
fn s7_11_step_idempotence() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("ams.db");
    let c = open_and_prepare(&p, STEPS, NOW).unwrap();
    let first = rows(&c);
    let master1: Vec<String> = c
        .prepare("SELECT type||':'||name||':'||coalesce(sql,'') FROM sqlite_master ORDER BY 1")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .map(|x| x.unwrap())
        .collect();
    assert_eq!(first.len(), STEPS.len());
    drop(c);
    let mut times = vec![];
    for i in 0..3 {
        let t0 = std::time::Instant::now();
        let c = open_and_prepare(&p, STEPS, NOW + 1 + i).unwrap();
        times.push(t0.elapsed());
        assert_eq!(rows(&c), first, "rows unchanged on reopen {i}");
        let applied_at: Vec<i64> = c
            .prepare("SELECT applied_at FROM ams_schema_steps")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .map(|x| x.unwrap())
            .collect();
        assert!(
            applied_at.iter().all(|a| *a == NOW),
            "applied_at not rewritten"
        );
        let master2: Vec<String> = c
            .prepare("SELECT type||':'||name||':'||coalesce(sql,'') FROM sqlite_master ORDER BY 1")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .map(|x| x.unwrap())
            .collect();
        assert_eq!(master1, master2, "schema objects unchanged on reopen {i}");
    }
    // upgrade of a populated database: open at step 1 and 2 only, add data, reopen with step 3
    let p2 = dir.path().join("upgrade.db");
    let two: Vec<Step> = STEPS[..2].iter().map(step).collect();
    let c = open_and_prepare(&p2, &two, NOW).unwrap();
    c.execute("INSERT INTO setting VALUES ('ui.theme','enum','dark')", [])
        .unwrap();
    c.execute("INSERT INTO operation (id, plan_id, state, created_at, updated_at) VALUES (?1,?1,'planned',1,1)", [id(7)]).unwrap();
    drop(c);
    let c = open_and_prepare(&p2, STEPS, NOW + 5).unwrap();
    assert_eq!(rows(&c).len(), STEPS.len());
    assert_eq!(count(&c, "setting"), 1);
    assert_eq!(count(&c, "operation"), 1);
    part(
        "S7-11",
        "TST-S7 schema step idempotence",
        "create, 3 reopens (rows, applied_at, sqlite_master text equal), upgrade of a populated 2-step db to every step",
        &format!(
            "{} steps recorded; reopen times {:?}; upgrade kept its data; SQLite {}",
            first.len(),
            times,
            rusqlite::version()
        ),
    );
}

#[test]
fn s7_12_checksum() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("ams.db");
    let c = open_and_prepare(&p, STEPS, NOW).unwrap();
    for (row, s) in rows(&c).iter().zip(STEPS) {
        assert_eq!(
            row.1.to_lowercase(),
            hex(&step_checksum(s.sql)),
            "stored checksum is SHA-256 of the step text"
        );
    }
    drop(c);
    // altered step text: refused, the files are not modified
    let before = db_files_hash(&p);
    let mut altered: Vec<Step> = STEPS.iter().map(step).collect();
    altered[0] = Step {
        n: 1,
        name: "core",
        sql: "-- altered\nCREATE TABLE x (a INTEGER) STRICT;",
    };
    assert_eq!(
        open_and_prepare(&p, &altered, NOW).err(),
        Some(StoreCode::SchemaChecksumMismatch(1))
    );
    assert_eq!(
        before,
        db_files_hash(&p),
        "db, -wal and -shm bytes identical after the refusal"
    );
    // step 3 changed after it was applied
    let mut altered3: Vec<Step> = STEPS.iter().map(step).collect();
    altered3[2] = Step {
        n: 3,
        name: "content_reference",
        sql: "-- changed\nSELECT 1;",
    };
    assert_eq!(
        open_and_prepare(&p, &altered3, NOW).err(),
        Some(StoreCode::SchemaChecksumMismatch(3))
    );
    // line endings are normalized before hashing
    let lf = normalize(STEPS[0].sql);
    assert_eq!(step_checksum(&lf.replace('\n', "\r\n")), step_checksum(&lf));
    // a database newer than the product is refused
    assert_eq!(
        open_and_prepare(&p, &STEPS[..1], NOW).err(),
        Some(StoreCode::SchemaNewerThanProduct)
    );
    assert_eq!(before, db_files_hash(&p));
    part(
        "S7-12",
        "TST-S7 schema checksum",
        "stored SHA-256 equals step text; changed step 1 and step 3 refused; CRLF equals LF; newer-than-product refused",
        "SchemaChecksumMismatch(1), SchemaChecksumMismatch(3), SchemaNewerThanProduct; db files byte-identical after refusals",
    );
}

#[test]
fn s7_13_rollback_and_reopen() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("ams.db");
    // a failing step rolls back completely and keeps the earlier step
    let bad: Vec<Step> = vec![
        step(&STEPS[0]),
        Step {
            n: 2,
            name: "bad",
            sql: "CREATE TABLE half_done (a INTEGER) STRICT; INSERT INTO half_done VALUES (1); THIS IS NOT SQL;",
        },
    ];
    assert_eq!(
        open_and_prepare(&p, &bad, NOW).err(),
        Some(StoreCode::StepFailed(2))
    );
    let c = Connection::open(&p).unwrap();
    let n: i64 = c
        .query_row("SELECT count(*) FROM ams_schema_steps", [], |r| r.get(0))
        .unwrap();
    let half: i64 = c
        .query_row(
            "SELECT count(*) FROM sqlite_master WHERE name='half_done'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!((n, half), (1, 0));
    drop(c);
    // the same file then opens with the good steps
    let mut c = open_and_prepare(&p, STEPS, NOW).unwrap();
    // transaction dropped without commit leaves nothing; committed row survives a reopen
    {
        let tx = c.transaction().unwrap();
        tx.execute("INSERT INTO note_count (n) VALUES (1)", [])
            .unwrap();
    }
    assert_eq!(count(&c, "note_count"), 0);
    c.execute("INSERT INTO note_count (n) VALUES (42)", [])
        .unwrap();
    drop(c);
    let c = open_and_prepare(&p, STEPS, NOW).unwrap();
    assert_eq!(
        c.query_row::<i64, _, _>("SELECT n FROM note_count", [], |r| r.get(0))
            .unwrap(),
        42
    );
    drop(c);
    // refused files are never modified: random bytes, foreign database, truncated database
    let junk_p = dir.path().join("junk.db");
    let mut x = 0x1234_5678_9abc_def0u64;
    let junk: Vec<u8> = (0..4096)
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            x as u8
        })
        .collect();
    std::fs::write(&junk_p, &junk).unwrap();
    let h = db_files_hash(&junk_p);
    assert!(matches!(
        open_and_prepare(&junk_p, STEPS, NOW).err(),
        Some(StoreCode::NotADatabase) | Some(StoreCode::Corrupt)
    ));
    assert_eq!(h, db_files_hash(&junk_p));
    let foreign = dir.path().join("other.db");
    {
        let c = Connection::open(&foreign).unwrap();
        c.pragma_update(None, "application_id", 0x1234).unwrap();
        c.execute_batch("CREATE TABLE t (a INTEGER);").unwrap();
    }
    let h = db_files_hash(&foreign);
    assert_eq!(
        open_and_prepare(&foreign, STEPS, NOW).err(),
        Some(StoreCode::ForeignDatabase)
    );
    assert_eq!(h, db_files_hash(&foreign));
    let trunc = dir.path().join("trunc.db");
    let c = open_and_prepare(&trunc, STEPS, NOW).unwrap();
    for i in 0..2000 {
        c.execute(
            "INSERT INTO setting VALUES (?1,'int','1')",
            [format!("k{i}")],
        )
        .unwrap();
    }
    c.pragma_update(None, "wal_checkpoint", "TRUNCATE").ok();
    drop(c);
    let len = std::fs::metadata(&trunc).unwrap().len();
    std::fs::OpenOptions::new()
        .write(true)
        .open(&trunc)
        .unwrap()
        .set_len(len / 2 + 100)
        .unwrap();
    let h = db_files_hash(&trunc);
    assert!(open_and_prepare(&trunc, STEPS, NOW).is_err());
    assert_eq!(h, db_files_hash(&trunc), "AMS does not repair");
    // connection settings
    let c = open_and_prepare(&p, STEPS, NOW).unwrap();
    let fk: i32 = c
        .query_row("PRAGMA foreign_keys", [], |r| r.get(0))
        .unwrap();
    let ts: i32 = c
        .query_row("PRAGMA trusted_schema", [], |r| r.get(0))
        .unwrap();
    let sync: i32 = c.query_row("PRAGMA synchronous", [], |r| r.get(0)).unwrap();
    let bt: i32 = c
        .query_row("PRAGMA busy_timeout", [], |r| r.get(0))
        .unwrap();
    assert_eq!((fk, ts, sync, bt), (1, 0, 2, 5000));
    part(
        "S7-13",
        "TST-S7 schema rollback and reopen",
        "failing step 2 rolled back, step 1 kept; uncommitted transaction dropped; committed row after reopen; junk, foreign and truncated files untouched; pragmas",
        &format!(
            "StepFailed(2), 0 objects of the failed step, row 42 after reopen, 3 refused files byte-identical, foreign_keys={fk} trusted_schema={ts} synchronous={sync} busy_timeout={bt}"
        ),
    );
}

#[test]
fn s7_14_deletion_guard_snapshots_and_shared_content() {
    let dir = tempfile::tempdir().unwrap();
    let c = open_and_prepare(&dir.path().join("ams.db"), STEPS, NOW).unwrap();
    // snapshot half: operation -> snapshot -> entries (ON DELETE RESTRICT)
    c.execute("INSERT INTO operation (id, plan_id, state, created_at, updated_at) VALUES (?1,?1,'planned',1,1)", [id(1)]).unwrap();
    c.execute(
        "INSERT INTO snapshot (id, operation_id, created_at, verified) VALUES (?1,?2,1,1)",
        params![id(2), id(1)],
    )
    .unwrap();
    c.execute(
        "INSERT INTO snapshot_entry VALUES (?1,'e1','token:t','file',1,'sha256',zeroblob(32),1)",
        [id(2)],
    )
    .unwrap();
    let e1 = c
        .execute("DELETE FROM snapshot WHERE id=?1", [id(2)])
        .unwrap_err()
        .to_string();
    let e2 = c
        .execute("DELETE FROM operation WHERE id=?1", [id(1)])
        .unwrap_err()
        .to_string();
    assert!(e1.contains("FOREIGN KEY") && e2.contains("FOREIGN KEY"));
    c.execute("DELETE FROM snapshot_entry WHERE snapshot_id=?1", [id(2)])
        .unwrap();
    c.execute("DELETE FROM snapshot WHERE id=?1", [id(2)])
        .unwrap();
    c.execute("DELETE FROM operation WHERE id=?1", [id(1)])
        .unwrap();
    // content half: installed content retained by two bindings
    c.execute("INSERT INTO installed_content (id, fingerprint, kind, created_at) VALUES (?1, zeroblob(32), 'skill', 1)", [id(10)]).unwrap();
    for n in [11u8, 12] {
        c.execute("INSERT INTO binding (id, target_token, created_at) VALUES (?1, 'token:skills-root', 1)", [id(n)]).unwrap();
        c.execute(
            "INSERT INTO content_reference VALUES (?1, ?2)",
            params![id(10), id(n)],
        )
        .unwrap();
    }
    let a = c
        .execute("DELETE FROM installed_content WHERE id=?1", [id(10)])
        .unwrap_err()
        .to_string();
    let b = c
        .execute("DELETE FROM binding WHERE id=?1", [id(11)])
        .unwrap_err()
        .to_string();
    assert!(a.contains("content_retained"), "{a}");
    assert!(b.contains("FOREIGN KEY"), "{b}");
    c.execute(
        "DELETE FROM content_reference WHERE binding_id=?1",
        [id(11)],
    )
    .unwrap();
    assert!(
        c.execute("DELETE FROM installed_content WHERE id=?1", [id(10)])
            .unwrap_err()
            .to_string()
            .contains("content_retained"),
        "one reference still holds the content"
    );
    c.execute(
        "DELETE FROM content_reference WHERE binding_id=?1",
        [id(12)],
    )
    .unwrap();
    c.execute("DELETE FROM installed_content WHERE id=?1", [id(10)])
        .unwrap();
    c.execute("DELETE FROM binding", []).unwrap();
    // a reference to something missing is refused
    assert!(
        c.execute(
            "INSERT INTO content_reference VALUES (?1, ?2)",
            params![id(99), id(99)]
        )
        .unwrap_err()
        .to_string()
        .contains("FOREIGN KEY")
    );
    // foreign_keys OFF: the content half still holds through the trigger; foreign_key_check is the detector for the binding half
    c.execute("INSERT INTO installed_content (id, fingerprint, kind, created_at) VALUES (?1, zeroblob(32), 'skill', 1)", [id(20)]).unwrap();
    c.execute(
        "INSERT INTO binding (id, target_token, created_at) VALUES (?1, 'token:skills-root', 1)",
        [id(21)],
    )
    .unwrap();
    c.execute(
        "INSERT INTO content_reference VALUES (?1, ?2)",
        params![id(20), id(21)],
    )
    .unwrap();
    c.pragma_update(None, "foreign_keys", "OFF").unwrap();
    assert!(
        c.execute("DELETE FROM installed_content WHERE id=?1", [id(20)])
            .unwrap_err()
            .to_string()
            .contains("content_retained")
    );
    c.execute("DELETE FROM binding WHERE id=?1", [id(21)])
        .unwrap();
    let violations: i64 = c
        .query_row("SELECT count(*) FROM pragma_foreign_key_check", [], |r| {
            r.get(0)
        })
        .unwrap();
    assert_eq!(violations, 1);
    part(
        "S7-14",
        "TST-S7 shared-content deletion guard",
        "snapshot and operation delete refused while children exist; content refused while any reference exists; release order; missing parents refused; foreign_keys OFF case",
        "all refusals hold (FOREIGN KEY constraint failed, content_retained); foreign_keys OFF: content still protected, foreign_key_check reports 1 row (known limit, every connection must go through configure)",
    );
}

const STATES: [&str; 11] = [
    "planned",
    "confirmed",
    "snapshotting",
    "applying",
    "verifying",
    "succeeded",
    "failed",
    "recovery_required",
    "recovering",
    "recovered",
    "partial_recovery",
];
const ALLOWED: [(&str, &str); 23] = [
    ("planned", "confirmed"),
    ("confirmed", "snapshotting"),
    ("snapshotting", "applying"),
    ("applying", "verifying"),
    ("verifying", "succeeded"),
    ("planned", "failed"),
    ("confirmed", "failed"),
    ("snapshotting", "failed"),
    ("applying", "failed"),
    ("verifying", "failed"),
    ("snapshotting", "recovery_required"),
    ("applying", "recovery_required"),
    ("verifying", "recovery_required"),
    ("recovering", "recovery_required"),
    ("recovery_required", "recovering"),
    ("recovering", "recovered"),
    ("recovering", "partial_recovery"),
    ("recovering", "failed"),
    ("confirmed", "succeeded"),
    ("snapshotting", "recovering"),
    ("applying", "recovering"),
    ("verifying", "recovering"),
    ("recovery_required", "failed"),
];

#[test]
fn s7_15_state_transitions_and_interrupted_state_classification() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("ams.db");
    let c = open_and_prepare(&p, STEPS, NOW).unwrap();
    let (mut ok, mut noop, mut rejected, mut wrong) = (0, 0, 0, 0);
    let mut n = 0u8;
    for from in STATES {
        for to in STATES {
            n = n.wrapping_add(1);
            c.execute("INSERT INTO operation (id, plan_id, state, created_at, updated_at) VALUES (?1,?1,?2,1,1)", params![id(n), from]).unwrap();
            let r = c.execute(
                "UPDATE operation SET state=?1 WHERE id=?2",
                params![to, id(n)],
            );
            match (&r, from == to, ALLOWED.contains(&(from, to))) {
                (Ok(_), true, _) => noop += 1,
                (Ok(_), false, true) => ok += 1,
                (Err(e), false, false)
                    if e.to_string().contains("invalid_operation_transition") =>
                {
                    rejected += 1
                }
                _ => wrong += 1,
            }
        }
    }
    assert_eq!((ok, noop, rejected, wrong), (23, 11, 87, 0));
    // startup classification: one operation per state, four are interrupted
    let dir2 = tempfile::tempdir().unwrap();
    let c = open_and_prepare(&dir2.path().join("ams.db"), STEPS, NOW).unwrap();
    for (i, s) in STATES.iter().enumerate() {
        c.execute("INSERT INTO operation (id, plan_id, state, created_at, updated_at) VALUES (?1,?1,?2,1,1)", params![id(i as u8 + 1), s]).unwrap();
    }
    let changed = classify_startup(&c).unwrap();
    assert_eq!(changed, 4);
    let reasons: i64 = c.query_row("SELECT count(*) FROM operation WHERE reason_code='process_interrupted' AND state='recovery_required'", [], |r| r.get(0)).unwrap();
    assert_eq!(reasons, 4);
    let untouched: i64 = c.query_row("SELECT count(*) FROM operation WHERE state IN ('planned','confirmed','succeeded','failed','recovered','partial_recovery') AND reason_code IS NULL", [], |r| r.get(0)).unwrap();
    assert_eq!(untouched, 6);
    // the classification survives a reopen and a second classification changes nothing
    drop(c);
    let c = open_and_prepare(&dir2.path().join("ams.db"), STEPS, NOW).unwrap();
    assert_eq!(classify_startup(&c).unwrap(), 0);
    part(
        "S7-15",
        "TST-S7 state-transition and interrupted-state classification",
        "11 x 11 transition grid on the trigger; classification of one operation per state; reopen",
        &format!(
            "{ok} allowed ok, {noop} same-state no-ops, {rejected} invalid rejected (invalid_operation_transition), {wrong} wrong; {changed} interrupted rows set to recovery_required/process_interrupted, 6 untouched, second pass 0"
        ),
    );
}

/// One evidence line in a fixed shape so a run can be searched: `PART <id> | <item> | <what> | <detail>`.
fn part(id: &str, item: &str, what: &str, detail: &str) {
    println!("PART {id} | {item} | {what} | {detail}");
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}
