//! H12 settings stored in the database. Run:
//! cargo test --release --test h12_settings -- --nocapture --test-threads=1
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::print_stdout,
    clippy::panic
)] // test code
use ams_store::settings::*;
use ams_store::*;
use rusqlite::Connection;

fn open(dir: &std::path::Path) -> Connection {
    open_and_prepare(&dir.join("ams.db"), STEPS, 0).unwrap()
}

#[test]
fn h12_defaults_round_trip_and_reopen() {
    let dir = tempfile::tempdir().unwrap();
    {
        let c = open(dir.path());
        let defaults: Vec<Value> = DECLARED.iter().map(|d| get(&c, d.key).unwrap()).collect();
        println!("RESULT H12.1 defaults before any write: {defaults:?}");
        assert_eq!(get(&c, "ui.theme").unwrap(), Value::Enum("system".into()));
        assert_eq!(get(&c, "scan.max_depth").unwrap(), Value::Int(8));
        set(&c, "ui.theme", &Value::Enum("dark".into())).unwrap();
        set(&c, "scan.max_depth", &Value::Int(12)).unwrap();
        set(&c, "scan.follow_junctions", &Value::Bool(true)).unwrap();
        set(
            &c,
            "paths.custom_root",
            &Value::PathToken("token:extra-skills/team one".into()),
        )
        .unwrap();
        set(&c, "ui.theme", &Value::Enum("light".into())).unwrap(); // update in place
    }
    let c = open(dir.path());
    let got: Vec<Value> = [
        "ui.theme",
        "scan.max_depth",
        "scan.follow_junctions",
        "paths.custom_root",
    ]
    .iter()
    .map(|k| get(&c, k).unwrap())
    .collect();
    let rows: i64 = c
        .query_row("SELECT count(*) FROM setting", [], |r| r.get(0))
        .unwrap();
    println!(
        "RESULT H12.2 after close and reopen: {got:?}; rows in `setting`={rows} (one per key, the update replaced the first value)"
    );
    assert_eq!(
        got,
        vec![
            Value::Enum("light".into()),
            Value::Int(12),
            Value::Bool(true),
            Value::PathToken("token:extra-skills/team one".into())
        ]
    );
    assert_eq!(rows, 4);
}

#[test]
fn h12_invalid_values_are_refused() {
    let dir = tempfile::tempdir().unwrap();
    let c = open(dir.path());
    let user_path = ["C:", "\\", "Users", "\\", "someone", "\\", ".codex"].concat();
    let cases: Vec<(&str, Value, &str)> = vec![
        ("ui.theme", Value::Enum("neon".into()), "enum member"),
        ("scan.max_depth", Value::Bool(true), "kind mismatch"),
        (
            "paths.custom_root",
            Value::PathToken(user_path),
            "path token",
        ),
        (
            "paths.custom_root",
            Value::PathToken("https://user:pass@host/x".into()),
            "path token",
        ),
        (
            "paths.custom_root",
            Value::PathToken("token:../escape".into()),
            "path token",
        ),
        (
            "paths.custom_root",
            Value::PathToken("token:a@b".into()),
            "path token",
        ),
        (
            "paths.custom_root",
            Value::PathToken(String::new()),
            "path token",
        ),
    ];
    let mut refused = 0;
    for (k, v, why) in &cases {
        let r = set(&c, k, v);
        assert_eq!(r, Err(SettingError::NotAllowed(why)), "{k}");
        refused += 1;
    }
    let unknown = set(&c, "api.token", &Value::Enum("x".into()));
    println!(
        "RESULT H12.3 {refused} invalid values refused by the typed API (enum member, kind mismatch, drive-letter path, URL with credentials, parent segment, `@`, empty); unknown key -> {unknown:?}"
    );
    assert_eq!(unknown, Err(SettingError::UnknownKey));
    let rows: i64 = c
        .query_row("SELECT count(*) FROM setting", [], |r| r.get(0))
        .unwrap();
    assert_eq!(rows, 0, "a refused value leaves no row");
}

#[test]
fn h12_database_constraints_hold_without_the_api() {
    let dir = tempfile::tempdir().unwrap();
    let c = open(dir.path());
    let secret_kind = c
        .execute("INSERT INTO setting VALUES ('x', 'secret', 'v')", [])
        .err()
        .map(|e| e.to_string());
    let string_kind = c
        .execute("INSERT INTO setting VALUES ('y', 'string', 'v')", [])
        .err()
        .map(|e| e.to_string());
    let int_as_blob = c
        .execute("INSERT INTO setting VALUES ('z', 'int', x'00ff')", [])
        .err()
        .map(|e| e.to_string());
    println!(
        "RESULT H12.4 direct SQL with kind 'secret' -> {secret_kind:?}; kind 'string' -> {string_kind:?}; a BLOB value in a STRICT TEXT column -> {int_as_blob:?}"
    );
    assert!(secret_kind.is_some_and(|e| e.contains("CHECK")));
    assert!(string_kind.is_some_and(|e| e.contains("CHECK")));
    assert!(int_as_blob.is_some());
    // limit of the column rule: the kind check does not look at the text of the value
    let text_ok = c
        .execute(
            "INSERT INTO setting VALUES ('w', 'enum', 'anything at all')",
            [],
        )
        .is_ok();
    println!(
        "RESULT H12.5 limit: direct SQL can still store any text under an allowed kind ({text_ok}); the typed API and the deny-list review are the controls"
    );
    assert!(text_ok);
}

#[test]
fn h12_transaction_rollback_and_kind_drift() {
    let dir = tempfile::tempdir().unwrap();
    let mut c = open(dir.path());
    set(&c, "scan.max_depth", &Value::Int(3)).unwrap();
    {
        let tx = c.transaction().unwrap();
        set(&tx, "scan.max_depth", &Value::Int(99)).unwrap();
        set(&tx, "ui.theme", &Value::Enum("dark".into())).unwrap();
        // dropped without commit
    }
    let after = (
        get(&c, "scan.max_depth").unwrap(),
        get(&c, "ui.theme").unwrap(),
    );
    println!("RESULT H12.6 two settings changed in a transaction that is not committed: {after:?}");
    assert_eq!(after, (Value::Int(3), Value::Enum("system".into())));
    // a row whose stored kind no longer matches the declaration falls back to the default
    c.execute(
        "UPDATE setting SET kind = 'bool', value = 'true' WHERE key = 'scan.max_depth'",
        [],
    )
    .unwrap();
    let drift = get(&c, "scan.max_depth").unwrap();
    println!("RESULT H12.7 stored kind differs from the declared kind -> default used: {drift:?}");
    assert_eq!(drift, Value::Int(8));
}

#[test]
fn h12_second_connection_sees_committed_value() {
    let dir = tempfile::tempdir().unwrap();
    let w = open(dir.path());
    let r = open(dir.path());
    set(&w, "ui.theme", &Value::Enum("dark".into())).unwrap();
    let seen = get(&r, "ui.theme").unwrap();
    println!("RESULT H12.8 a second connection (WAL) reads the committed value: {seen:?}");
    assert_eq!(seen, Value::Enum("dark".into()));
}
