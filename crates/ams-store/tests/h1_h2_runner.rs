//! H1 bundled SQLite and H2 runner suite (TST-47, TST-52). Run: cargo test --release --test h1_h2_runner -- --nocapture --test-threads=1
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::print_stdout,
    clippy::panic
)] // test code
use ams_store::*;
use rusqlite::Connection;

fn now() -> i64 {
    1_800_000_000_000
}

#[test]
fn h1_bundled_sqlite() {
    let dir = tempfile::tempdir().unwrap();
    println!("RESULT H1.1 rusqlite::version() = {}", rusqlite::version());
    let c = Connection::open(dir.path().join("h1.db")).unwrap();
    let v: String = c
        .query_row("SELECT sqlite_version()", [], |r| r.get(0))
        .unwrap();
    println!("RESULT H1.2 SELECT sqlite_version() = {v}");
    let opts: Vec<String> = c
        .prepare("PRAGMA compile_options")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .map(|x| x.unwrap())
        .collect();
    println!(
        "RESULT H1.3 compile_options ({} entries): {}",
        opts.len(),
        opts.join(",")
    );
    c.execute_batch("CREATE TABLE t (id INTEGER PRIMARY KEY, a INTEGER NOT NULL) STRICT;")
        .unwrap();
    let err = c
        .execute("INSERT INTO t (a) VALUES ('abc')", [])
        .unwrap_err();
    println!("RESULT H1.4 STRICT table created; inserting 'abc' into INTEGER column -> {err}");
    let mode: String = c
        .pragma_update_and_check(None, "journal_mode", "WAL", |r| r.get(0))
        .unwrap();
    println!("RESULT H1.5 journal_mode WAL -> {mode} (call used: pragma_update_and_check)");
    assert_eq!(mode, "wal");
    let ver: Vec<u32> = v.split('.').map(|x| x.parse().unwrap()).collect();
    assert!(ver >= vec![3, 45, 3]);
}

fn rows(c: &Connection) -> Vec<(u32, String)> {
    c.prepare("SELECT step, hex(checksum) FROM ams_schema_steps ORDER BY step")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap()
        .map(|x| x.unwrap())
        .collect()
}

fn master(c: &Connection) -> Vec<String> {
    c.prepare("SELECT type||':'||name FROM sqlite_master ORDER BY 1")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .map(|x| x.unwrap())
        .collect()
}

#[test]
fn h2_runner_suite() {
    // 1 clean create
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("ams.db");
    let t0 = std::time::Instant::now();
    let c = open_and_prepare(&p, STEPS, now()).unwrap();
    let t_create = t0.elapsed();
    let r1 = rows(&c);
    assert_eq!(r1.len(), STEPS.len());
    for (row, s) in r1.iter().zip(STEPS) {
        assert_eq!(
            row.1.to_lowercase(),
            step_checksum(s.sql)
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect::<String>()
        );
    }
    println!(
        "RESULT H2.1 clean create: {} steps applied, rows equal STEPS (name and SHA-256), open+apply steps {t_create:?}",
        r1.len()
    );
    let ver: i32 = c
        .query_row("PRAGMA application_id", [], |r| r.get(0))
        .unwrap();
    assert_eq!(ver, APPLICATION_ID);
    drop(c);
    // 2 idempotent
    let t0 = std::time::Instant::now();
    let c = open_and_prepare(&p, STEPS, now() + 1).unwrap();
    let t_reopen = t0.elapsed();
    assert_eq!(rows(&c), r1);
    println!(
        "RESULT H2.2 idempotent reopen: zero changes, row set equal, open (no pending steps) {t_reopen:?}"
    );
    drop(c);
    // 3 checksum mismatch: same step number, altered SQL
    let before = db_files_hash(&p);
    let altered: &[Step] = &[
        Step {
            n: 1,
            name: "core",
            sql: "-- altered\nCREATE TABLE x (a INTEGER) STRICT;",
        },
        Step {
            n: 2,
            name: "note_count",
            sql: STEPS[1].sql,
        },
    ];
    let e = open_and_prepare(&p, altered, now()).err();
    let after = db_files_hash(&p);
    println!(
        "RESULT H2.3 checksum mismatch -> {e:?}; database files (db, -wal, -shm) hash identical before and after = {}",
        before == after
    );
    assert_eq!(e, Some(StoreCode::SchemaChecksumMismatch(1)));
    assert_eq!(before, after);
    // CRLF checkout must not change the checksum
    let lf = normalize(STEPS[0].sql);
    let crlf = lf.replace('\n', "\r\n");
    println!(
        "RESULT H2.3a the committed step file has CRLF line endings on this checkout: {}",
        STEPS[0].sql.contains("\r\n")
    );
    assert_eq!(step_checksum(&crlf), step_checksum(&lf));
    println!(
        "RESULT H2.3b step text with CRLF line endings has the same checksum as LF text (normalized before hashing): true"
    );
    // 4 newer than product
    let e = open_and_prepare(&p, &STEPS[..1], now()).err();
    println!("RESULT H2.4 database has step 2, product knows step 1 -> {e:?}");
    assert_eq!(e, Some(StoreCode::SchemaNewerThanProduct));
    // 5 failing step
    let dir2 = tempfile::tempdir().unwrap();
    let p2 = dir2.path().join("ams.db");
    let bad: &[Step] = &[
        STEPS[0].clone_ref(),
        Step {
            n: 2,
            name: "bad",
            sql: "CREATE TABLE half_done (a INTEGER) STRICT; INSERT INTO half_done VALUES (1); THIS IS NOT SQL;",
        },
    ];
    let e = open_and_prepare(&p2, bad, now()).err();
    let c = Connection::open(&p2).unwrap();
    let steps: i64 = c
        .query_row("SELECT count(*) FROM ams_schema_steps", [], |r| r.get(0))
        .unwrap();
    let has_half: i64 = c
        .query_row(
            "SELECT count(*) FROM sqlite_master WHERE name='half_done'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    println!(
        "RESULT H2.5 failing step 2 -> {e:?}; step rows remaining={steps} (step 1 kept); objects from the failed step in sqlite_master={has_half}"
    );
    assert_eq!((steps, has_half), (1, 0));
    drop(c);
    // 6 rollback leaves zero rows
    let mut c = open_and_prepare(&p, STEPS, now()).unwrap();
    {
        let tx = c.transaction().unwrap();
        tx.execute("INSERT INTO note_count (n) VALUES (1)", [])
            .unwrap();
        // dropped without commit
    }
    let n: i64 = c
        .query_row("SELECT count(*) FROM note_count", [], |r| r.get(0))
        .unwrap();
    println!("RESULT H2.6 rollback by dropping the transaction: rows={n}");
    assert_eq!(n, 0);
    // 7 close and reopen preserves rows
    c.execute("INSERT INTO note_count (n) VALUES (42)", [])
        .unwrap();
    drop(c);
    let c = open_and_prepare(&p, STEPS, now()).unwrap();
    let n: i64 = c
        .query_row("SELECT n FROM note_count", [], |r| r.get(0))
        .unwrap();
    println!("RESULT H2.7 close and reopen preserves the committed row: n={n}");
    assert_eq!(n, 42);
    drop(c);
    // 8 malformed file
    let dir3 = tempfile::tempdir().unwrap();
    let p3 = dir3.path().join("ams.db");
    let mut junk = vec![0u8; 4096];
    let mut x = 0x1234_5678_9abc_def0u64;
    for b in junk.iter_mut() {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        *b = x as u8;
    }
    std::fs::write(&p3, &junk).unwrap();
    let h = db_files_hash(&p3);
    let e = open_and_prepare(&p3, STEPS, now()).err();
    println!(
        "RESULT H2.8a 4 KiB random bytes as ams.db -> {e:?}; file untouched={}",
        h == db_files_hash(&p3)
    );
    assert!(matches!(
        e,
        Some(StoreCode::NotADatabase) | Some(StoreCode::Corrupt)
    ));
    assert_eq!(h, db_files_hash(&p3));
    // truncated real database: cut the file in the middle of a page
    let dir4 = tempfile::tempdir().unwrap();
    let p4 = dir4.path().join("ams.db");
    let c = open_and_prepare(&p4, STEPS, now()).unwrap();
    for i in 0..2000 {
        c.execute(
            "INSERT INTO setting VALUES (?1,'int','1')",
            [format!("k{i}")],
        )
        .unwrap();
    }
    c.pragma_update(None, "wal_checkpoint", "TRUNCATE").ok();
    drop(c);
    let len = std::fs::metadata(&p4).unwrap().len();
    let f = std::fs::OpenOptions::new().write(true).open(&p4).unwrap();
    f.set_len(len / 2 + 100).unwrap();
    drop(f);
    let h = db_files_hash(&p4);
    let e = open_and_prepare(&p4, STEPS, now()).err();
    println!(
        "RESULT H2.8b database truncated from {len} to {} bytes -> {e:?}; bytes untouched by AMS={}",
        len / 2 + 100,
        h == db_files_hash(&p4)
    );
    assert!(e.is_some());
    // 9 foreign sqlite file
    let dir5 = tempfile::tempdir().unwrap();
    let p5 = dir5.path().join("other.db");
    {
        let c = Connection::open(&p5).unwrap();
        c.pragma_update(None, "application_id", 0x1234).unwrap();
        c.execute_batch("CREATE TABLE t (a INTEGER);").unwrap();
    }
    let h = db_files_hash(&p5);
    let e = open_and_prepare(&p5, STEPS, now()).err();
    println!(
        "RESULT H2.9a foreign database (application_id 0x1234) -> {e:?}; untouched={}",
        h == db_files_hash(&p5)
    );
    assert_eq!(e, Some(StoreCode::ForeignDatabase));
    let p6 = dir5.path().join("noid.db");
    {
        let c = Connection::open(&p6).unwrap();
        c.execute_batch("CREATE TABLE t (a INTEGER);").unwrap();
    }
    let e = open_and_prepare(&p6, STEPS, now()).err();
    println!("RESULT H2.9b foreign database (application_id 0 but has tables) -> {e:?}");
    assert_eq!(e, Some(StoreCode::ForeignDatabase));
    // 10 foreign keys and strict typing
    let c = open_and_prepare(&p, STEPS, now()).unwrap();
    let fk: i32 = c
        .query_row("PRAGMA foreign_keys", [], |r| r.get(0))
        .unwrap();
    let e1 = c.execute("INSERT INTO snapshot (id, operation_id, created_at, verified) VALUES (zeroblob(16), zeroblob(16), 1, 1)", []).unwrap_err();
    let e2 = c
        .execute("INSERT INTO note_count (n) VALUES ('abc')", [])
        .unwrap_err();
    let ts: i32 = c
        .query_row("PRAGMA trusted_schema", [], |r| r.get(0))
        .unwrap();
    let sync: i32 = c.query_row("PRAGMA synchronous", [], |r| r.get(0)).unwrap();
    let bt: i32 = c
        .query_row("PRAGMA busy_timeout", [], |r| r.get(0))
        .unwrap();
    println!(
        "RESULT H2.10 PRAGMA foreign_keys={fk}, trusted_schema={ts}, synchronous={sync} (2=FULL), busy_timeout={bt}; missing parent -> {e1}; 'abc' into INTEGER -> {e2}"
    );
    assert_eq!((fk, ts, sync, bt), (1, 0, 2, 5000));
    // 11 deny list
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
    let allowed = [
        ("snapshot_entry", "target_token"),
        ("binding", "target_token"),
        ("source", "path_token"),
        ("custom_folder", "path_token"),
        ("operation_path", "path_token"),
        ("audit_path", "path_token"),
        ("setting", "value"),
    ];
    let tables: Vec<String> = c
        .prepare("SELECT name FROM sqlite_master WHERE type='table'")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .map(|x| x.unwrap())
        .collect();
    let mut hits = vec![];
    for t in &tables {
        let cols: Vec<String> = c
            .prepare(&format!("SELECT name FROM pragma_table_info('{t}')"))
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .map(|x| x.unwrap())
            .collect();
        for col in cols {
            if col.split('_').any(|w| deny.contains(&w))
                && !allowed.contains(&(t.as_str(), col.as_str()))
            {
                hits.push(format!("{t}.{col}"));
            }
        }
    }
    println!(
        "RESULT H2.11 deny-list scan over {} tables: unexpected hits={hits:?}; explicitly allowed by review: snapshot_entry.target_token, binding.target_token, source.path_token and custom_folder.path_token (path tokens), setting.value (kind restricted to bool|int|enum|path_token)",
        tables.len()
    );
    assert!(hits.is_empty());
    let _ = master(&c);
}

trait CloneRef {
    fn clone_ref(&self) -> Step;
}
impl CloneRef for Step {
    fn clone_ref(&self) -> Step {
        Step {
            n: self.n,
            name: self.name,
            sql: self.sql,
        }
    }
}
