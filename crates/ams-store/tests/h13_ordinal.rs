//! Schema step 4 and the snapshot ordinal (AMS-D54): restore reads and verifies entries ordered by
//! `snapshot_entry.ordinal`; the entry key text is opaque and is never an ordering source.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::print_stdout,
    clippy::panic
)] // test code

mod common;

use ams_core::snapshot::{Entry, EntryKind, SnapErr, hex};
use ams_store::snapshot::{read_index, record};
use ams_store::*;
use common::restore;
use rusqlite::Connection;
use serde_json::json;
use sha2::{Digest, Sha256};

const OP: [u8; 16] = [1; 16];
const SNAP: [u8; 16] = [2; 16];

fn start_operation(c: &Connection) {
    c.execute(
        "INSERT INTO operation (id, plan_id, state, created_at, updated_at) VALUES (?1, ?1, 'planned', 1, 1)",
        [&OP[..]],
    )
    .unwrap();
}

/// An entry whose copy holds `content`.
fn entry(key: &str, ordinal: u64, token: &str, content: &[u8]) -> Entry {
    Entry {
        key: key.into(),
        ordinal,
        token: token.into(),
        kind: EntryKind::File,
        len: content.len() as u64,
        digest: Sha256::digest(content).into(),
    }
}

#[test]
fn step_four_backfills_the_ordinal_from_the_key_digits() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ams.db");
    // a database at schema step 3, as an earlier build of the product left it
    let c = open_and_prepare(&path, &STEPS[..3], 1).unwrap();
    c.execute(
        "INSERT INTO operation (id, plan_id, state, created_at, updated_at) VALUES (?1, ?1, 'planned', 1, 1)",
        [&OP[..]],
    )
    .unwrap();
    c.execute(
        "INSERT INTO snapshot (id, operation_id, created_at, verified) VALUES (?1, ?2, 1, 1)",
        (&SNAP[..], &OP[..]),
    )
    .unwrap();
    for key in ["e9999", "e10000", "e0002", "e0001"] {
        c.execute(
            "INSERT INTO snapshot_entry VALUES (?1, ?2, 't', 'file', 1, 'sha256', zeroblob(32))",
            (&SNAP[..], key),
        )
        .unwrap();
    }
    drop(c);

    let c = open_and_prepare(&path, STEPS, 2).unwrap();
    let by_ordinal: Vec<(String, i64)> = c
        .prepare("SELECT entry_key, ordinal FROM snapshot_entry ORDER BY ordinal")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    assert_eq!(
        by_ordinal,
        vec![
            ("e0001".to_string(), 1),
            ("e0002".to_string(), 2),
            ("e9999".to_string(), 9999),
            ("e10000".to_string(), 10000)
        ]
    );
    let by_key: Vec<String> = c
        .prepare("SELECT entry_key FROM snapshot_entry ORDER BY entry_key")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    assert_eq!(
        &by_key[2..],
        ["e10000", "e9999"],
        "key text order puts e10000 before e9999"
    );
    println!(
        "RESULT H13.1 step 4 backfilled ordinals 1, 2, 9999, 10000; key text order is {by_key:?}"
    );
}

#[test]
fn the_ordinal_is_unique_per_snapshot_and_must_be_named() {
    let dir = tempfile::tempdir().unwrap();
    let mut c = open_and_prepare(&dir.path().join("ams.db"), STEPS, 1).unwrap();
    start_operation(&c);
    record(&mut c, OP, SNAP, &[entry("e0001", 1, "a", b"x")], 1).unwrap();
    // the same ordinal in the same snapshot is refused
    let dup = c.execute(
        "INSERT INTO snapshot_entry
           (snapshot_id, entry_key, target_token, kind, byte_length, algo, digest, ordinal)
         VALUES (?1, 'e0002', 'b', 'file', 1, 'sha256', zeroblob(32), 1)",
        [&SNAP[..]],
    );
    assert!(dup.is_err());
    // an insert that leaves the ordinal at its default 0 works once and fails the second time
    let ins = |key: &str| {
        c.execute(
            "INSERT INTO snapshot_entry
               (snapshot_id, entry_key, target_token, kind, byte_length, algo, digest)
             VALUES (?1, ?2, 'z', 'file', 1, 'sha256', zeroblob(32))",
            (&SNAP[..], key),
        )
    };
    assert!(ins("e0003").is_ok());
    assert!(ins("e0004").is_err());
    // a negative ordinal is refused
    let neg = c.execute(
        "INSERT INTO snapshot_entry
           (snapshot_id, entry_key, target_token, kind, byte_length, algo, digest, ordinal)
         VALUES (?1, 'e0005', 'n', 'file', 1, 'sha256', zeroblob(32), -1)",
        [&SNAP[..]],
    );
    assert!(neg.is_err());
}

/// A snapshot folder with the keys that break text ordering: `e9999`, `e10000`, `e10001`.
fn write_snapshot(snap: &std::path::Path, entries: &[(Entry, &[u8])]) {
    std::fs::create_dir_all(snap).unwrap();
    for (e, content) in entries {
        std::fs::write(snap.join(format!("{}.bin", e.key)), content).unwrap();
    }
    let list: Vec<_> = entries
        .iter()
        .map(|(e, _)| {
            json!({
                "key": e.key, "ordinal": e.ordinal, "token": e.token, "kind": "file",
                "len": e.len, "algo": "sha256", "digest": hex(&e.digest)
            })
        })
        .collect();
    let manifest =
        json!({"version": 1, "operation": "op", "target": "token:root", "entries": list});
    std::fs::write(
        snap.join("manifest.json"),
        serde_json::to_string(&manifest).unwrap(),
    )
    .unwrap();
}

#[test]
fn restore_reads_and_verifies_entries_in_ordinal_order() {
    let dir = tempfile::tempdir().unwrap();
    let mut c = open_and_prepare(&dir.path().join("ams.db"), STEPS, 1).unwrap();
    start_operation(&c);
    let files: Vec<(Entry, &[u8])> = vec![
        (entry("e9999", 9999, "a/first.txt", b"first"), b"first"),
        (entry("e10000", 10000, "a/second.txt", b"second"), b"second"),
        (entry("e10001", 10001, "b/third.txt", b"third"), b"third"),
    ];
    let snap = dir.path().join("snap");
    write_snapshot(&snap, &files);
    // recorded in a scrambled order on purpose: the index must not depend on insertion order
    let scrambled: Vec<Entry> = vec![files[2].0.clone(), files[0].0.clone(), files[1].0.clone()];
    record(&mut c, OP, SNAP, &scrambled, 1).unwrap();

    let rows = read_index(&c, SNAP).unwrap();
    let keys: Vec<&str> = rows.iter().map(|r| r.key.as_str()).collect();
    assert_eq!(keys, ["e9999", "e10000", "e10001"], "ordered by ordinal");

    let dest = dir.path().join("restored");
    assert_eq!(restore(&snap, &c, SNAP, "token:root", &dest), Ok(3));
    assert_eq!(
        std::fs::read(dest.join("a").join("first.txt")).unwrap(),
        b"first"
    );
    assert_eq!(
        std::fs::read(dest.join("b").join("third.txt")).unwrap(),
        b"third"
    );

    // control: the order of the key text, as an index that sorted by key would hand over, fails
    // the cross-check against the manifest, which lists the entries in creation order
    let mut by_text = rows.clone();
    by_text.sort_by(|a, b| a.key.cmp(&b.key));
    assert_eq!(by_text[0].key, "e10000");
    let wrong =
        ams_platform::snapshot::restore(&snap, &by_text, "token:root", &dir.path().join("never"));
    assert_eq!(wrong, Err(SnapErr::IndexMismatch));
    assert!(!dir.path().join("never").exists());
    println!(
        "RESULT H13.3 restore of e9999, e10000, e10001 by ordinal: 3 files; the key-text order fails with IndexMismatch"
    );
}
