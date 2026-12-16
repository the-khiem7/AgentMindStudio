//! H11 content-reference half of the deletion guard (TST-52, INV-28). Run:
//! cargo test --release --test h11_content_guard -- --nocapture --test-threads=1
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::print_stdout,
    clippy::panic
)] // test code
use ams_store::*;
use rusqlite::{Connection, params};

fn id(n: u8) -> Vec<u8> {
    let mut b = vec![0u8; 16];
    b[15] = n;
    b
}

fn seed(c: &Connection) {
    c.execute("INSERT INTO installed_content (id, fingerprint, kind, created_at) VALUES (?1, zeroblob(32), 'skill', 1)", [id(1)]).unwrap();
    for n in [11u8, 12] {
        c.execute("INSERT INTO binding (id, target_token, created_at) VALUES (?1, 'token:skills-root', 1)", [id(n)]).unwrap();
        c.execute(
            "INSERT INTO content_reference VALUES (?1, ?2)",
            params![id(1), id(n)],
        )
        .unwrap();
    }
}

fn err(r: rusqlite::Result<usize>) -> String {
    r.err()
        .map(|e| e.to_string())
        .unwrap_or_else(|| "deleted".into())
}

fn count(c: &Connection, t: &str) -> i64 {
    c.query_row(&format!("SELECT count(*) FROM {t}"), [], |r| r.get(0))
        .unwrap()
}

#[test]
fn h11_content_cannot_be_deleted_while_referenced() {
    let dir = tempfile::tempdir().unwrap();
    let c = open_and_prepare(&dir.path().join("ams.db"), STEPS, 0).unwrap();
    seed(&c);
    // 1. the retained content cannot be deleted
    let e1 = err(c.execute("DELETE FROM installed_content WHERE id = ?1", [id(1)]));
    println!(
        "RESULT H11.1 delete installed content that two bindings retain -> {e1}; rows left: content={}, references={}",
        count(&c, "installed_content"),
        count(&c, "content_reference")
    );
    assert!(e1.contains("content_retained"));
    assert_eq!(
        (
            count(&c, "installed_content"),
            count(&c, "content_reference")
        ),
        (1, 2)
    );
    // 2. a binding that retains content cannot be deleted either
    let e2 = err(c.execute("DELETE FROM binding WHERE id = ?1", [id(11)]));
    println!("RESULT H11.2 delete a binding that holds a reference -> {e2}");
    assert!(e2.contains("FOREIGN KEY"));
    // 3. releasing one reference is not enough while the other remains
    c.execute(
        "DELETE FROM content_reference WHERE binding_id = ?1",
        [id(11)],
    )
    .unwrap();
    let e3 = err(c.execute("DELETE FROM installed_content WHERE id = ?1", [id(1)]));
    println!("RESULT H11.3 one of two references released, delete content -> {e3}");
    assert!(e3.contains("content_retained"));
    // 4. release the last reference, then delete in order
    c.execute(
        "DELETE FROM content_reference WHERE binding_id = ?1",
        [id(12)],
    )
    .unwrap();
    let e4 = err(c.execute("DELETE FROM installed_content WHERE id = ?1", [id(1)]));
    c.execute("DELETE FROM binding", []).unwrap();
    println!(
        "RESULT H11.4 all references released, delete content -> {e4}; bindings deleted; rows left: content={}, bindings={}",
        count(&c, "installed_content"),
        count(&c, "binding")
    );
    assert_eq!(e4, "deleted");
    // 5. a reference to content or a binding that does not exist is refused
    let e5 = err(c.execute(
        "INSERT INTO content_reference VALUES (?1, ?2)",
        params![id(9), id(9)],
    ));
    println!("RESULT H11.5 reference to missing content and binding -> {e5}");
    assert!(e5.contains("FOREIGN KEY"));
}

/// The content half holds with `foreign_keys` off (trigger); the binding half then does not,
/// and `PRAGMA foreign_key_check` is the detector.
#[test]
fn h11_guard_with_foreign_keys_off() {
    let dir = tempfile::tempdir().unwrap();
    let c = open_and_prepare(&dir.path().join("ams.db"), STEPS, 0).unwrap();
    seed(&c);
    c.pragma_update(None, "foreign_keys", "OFF").unwrap();
    let e1 = err(c.execute("DELETE FROM installed_content WHERE id = ?1", [id(1)]));
    let e2 = err(c.execute("DELETE FROM binding WHERE id = ?1", [id(11)]));
    let dangling: i64 = c
        .prepare("PRAGMA foreign_key_check")
        .unwrap()
        .query_map([], |_| Ok(()))
        .unwrap()
        .count() as i64;
    println!(
        "RESULT H11.6 foreign_keys OFF: delete content -> {e1}; delete a binding with a reference -> {e2}; foreign_key_check reports {dangling} violation row(s)"
    );
    assert!(e1.contains("content_retained"));
    assert_eq!(e2, "deleted");
    assert_eq!(dangling, 1);
    // every connection opened through `configure` has foreign keys on
    let c2 = Connection::open(dir.path().join("ams.db")).unwrap();
    configure(&c2).unwrap();
    let on: i64 = c2
        .query_row("PRAGMA foreign_keys", [], |r| r.get(0))
        .unwrap();
    println!("RESULT H11.7 a connection prepared by `configure` has foreign_keys={on}");
    assert_eq!(on, 1);
}

/// The snapshot half and the content half together: both kinds of retained data refuse deletion.
#[test]
fn h11_both_halves() {
    let dir = tempfile::tempdir().unwrap();
    let c = open_and_prepare(&dir.path().join("ams.db"), STEPS, 0).unwrap();
    seed(&c);
    c.execute("INSERT INTO operation (id, plan_id, state, created_at, updated_at) VALUES (?1, ?1, 'planned', 1, 1)", [id(21)]).unwrap();
    c.execute(
        "INSERT INTO snapshot (id, operation_id, created_at, verified) VALUES (?1, ?2, 1, 1)",
        params![id(31), id(21)],
    )
    .unwrap();
    c.execute("INSERT INTO snapshot_entry VALUES (?1, 'e0001', 'config.toml', 'file', 5, 'sha256', zeroblob(32), 1)", [id(31)]).unwrap();
    let a = err(c.execute("DELETE FROM snapshot WHERE id = ?1", [id(31)]));
    let b = err(c.execute("DELETE FROM operation WHERE id = ?1", [id(21)]));
    let d = err(c.execute("DELETE FROM installed_content WHERE id = ?1", [id(1)]));
    println!(
        "RESULT H11.8 delete snapshot with entries -> {a}; delete operation with a snapshot -> {b}; delete referenced content -> {d}"
    );
    assert!(
        a.contains("FOREIGN KEY") && b.contains("FOREIGN KEY") && d.contains("content_retained")
    );
}

/// A populated database written by the first two steps is upgraded by step 3 without loss.
#[test]
fn h11_upgrade_keeps_data() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("ams.db");
    {
        let c = open_and_prepare(&p, &STEPS[..2], 0).unwrap();
        c.execute(
            "INSERT INTO setting VALUES ('ui.theme', 'enum', 'dark')",
            [],
        )
        .unwrap();
        c.execute("INSERT INTO operation (id, plan_id, state, created_at, updated_at) VALUES (?1, ?1, 'planned', 1, 1)", [id(21)]).unwrap();
        c.execute("INSERT INTO note_count (n) VALUES (7)", [])
            .unwrap();
    }
    let c = open_and_prepare(&p, STEPS, 5).unwrap();
    let steps: Vec<String> = c
        .prepare("SELECT step || ':' || name FROM ams_schema_steps ORDER BY step")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .map(|x| x.unwrap())
        .collect();
    let theme: String = c
        .query_row(
            "SELECT value FROM setting WHERE key = 'ui.theme'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    println!(
        "RESULT H11.9 upgrade of a populated 2-step database: steps {steps:?}; setting kept={theme:?}; operations={}; note_count={}; content tables present={}",
        count(&c, "operation"),
        count(&c, "note_count"),
        count(&c, "installed_content") == 0
    );
    assert_eq!(steps.len(), STEPS.len());
    assert_eq!(
        (
            theme.as_str(),
            count(&c, "operation"),
            count(&c, "note_count")
        ),
        ("dark", 1, 1)
    );
    // step 3 checksum is verified on the next open and a changed file is refused
    let bad = [
        Step {
            n: 1,
            name: "core",
            sql: STEPS[0].sql,
        },
        Step {
            n: 2,
            name: "note_count",
            sql: STEPS[1].sql,
        },
        Step {
            n: 3,
            name: "content_reference",
            sql: "-- edited\nSELECT 1;",
        },
    ];
    let e = open_and_prepare(&p, &bad, 6).err();
    println!("RESULT H11.10 step 3 text changed after it was applied -> {e:?}");
    assert_eq!(e, Some(StoreCode::SchemaChecksumMismatch(3)));
}
