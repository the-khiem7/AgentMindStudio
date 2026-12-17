//! B4 metadata repositories populated from read observations (steps 0005 to 0007). Run:
//! cargo test --release --test b4_observation -- --nocapture --test-threads=1
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::print_stdout,
    clippy::panic
)] // test code
use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use ams_store::custom_folder::*;
use ams_store::observation::*;
use ams_store::scan::*;
use ams_store::*;
use rusqlite::Connection;
use sha2::{Digest, Sha256};

fn id(n: u32) -> Id {
    let mut b = [0u8; 16];
    b[12..].copy_from_slice(&n.to_be_bytes());
    b
}

fn fp(tag: &str) -> [u8; 32] {
    Sha256::digest(tag.as_bytes()).into()
}

fn item(kind: ArtefactKind, name: &str, aliases: &[&str]) -> ItemRecord {
    ItemRecord {
        kind,
        identity: name.into(),
        fingerprint: fp(name),
        aliases: aliases.iter().map(|a| (*a).to_string()).collect(),
    }
}

fn source(key: &str, items: Vec<ItemRecord>, diagnostics: Vec<DiagnosticRecord>) -> SourceRecord {
    SourceRecord {
        key: key.into(),
        surface_id: "codex".into(),
        path_token: format!("$CODEX_HOME/{key}.toml"),
        scope: Scope::User,
        ownership: "user".into(),
        format: Format::Toml,
        confidence: Confidence::Verified,
        read_state: ReadState::Present,
        parse_state: ParseState::Valid,
        byte_length: Some(1234),
        fingerprint: Some(fp(key)),
        adapter_version: Some("1.0.0".into()),
        items,
        diagnostics,
    }
}

fn run(n: u32, state: RunState, sources: Vec<SourceRecord>) -> ScanRecord {
    ScanRecord {
        id: id(n),
        state,
        reason_code: if state == RunState::Completed {
            None
        } else {
            Some("AMS-SCN-001".into())
        },
        started_at: i64::from(n) * 1000,
        finished_at: i64::from(n) * 1000 + 50,
        clients: vec![
            ClientRecord {
                surface_id: "codex".into(),
                version: Some("0.1.0-beta+7".into()),
                state: DetectionState::Detected,
            },
            ClientRecord {
                surface_id: "kiro".into(),
                version: None,
                state: DetectionState::NotFound,
            },
        ],
        sources,
    }
}

fn open(dir: &tempfile::TempDir) -> Connection {
    open_and_prepare(&dir.path().join("ams.db"), STEPS, 0).unwrap()
}

fn count(c: &Connection, t: &str) -> i64 {
    c.query_row(&format!("SELECT count(*) FROM {t}"), [], |r| r.get(0))
        .unwrap()
}

const OBS_TABLES: [&str; 7] = [
    "scan_run",
    "detected_client",
    "source",
    "observed_item",
    "observed_item_alias",
    "source_diagnostic",
    "custom_folder",
];

fn total_rows(c: &Connection) -> i64 {
    OBS_TABLES.iter().map(|t| count(c, t)).sum()
}

fn pinned(n: usize) -> String {
    sha256_hex(&step_checksum(STEPS[n - 1].sql))
}

#[test]
fn b4_1_step_checksums_and_edit_refused() {
    assert_eq!(STEPS.len(), 9);
    for (i, s) in STEPS.iter().enumerate() {
        assert_eq!(s.n as usize, i + 1);
    }
    // the step text is pinned: editing an applied step must be a deliberate, visible change
    let expected = [
        (
            5,
            "scan_run",
            "ff8d7ea51c80968c3e9d8f0f2782004954783f1b219bd37f329dd16db15007b6",
        ),
        (
            6,
            "source_item_diagnostic",
            "205490f5187c223d42d96b90f487bcba009480763ce72887189e36ae50fb566f",
        ),
        (
            7,
            "custom_folder",
            "2a04cbfa5e4ea4557b584fed58df65d527c5002cc25f1efcc64994b9947b260d",
        ),
        (
            9,
            "folder_targets",
            "e27f0ca752f073c81a141fcf43aa13e36c7c07dae274dd71ada8c3390f387ac0",
        ),
    ];
    for (n, name, sum) in expected {
        assert_eq!(STEPS[n - 1].name, name);
        assert_eq!(pinned(n), sum, "step {n} text changed");
        println!("RESULT B4.1 step {n} {name} sha256={sum}");
    }
    // CRLF checkout gives the same checksum
    let crlf = STEPS[4].sql.replace('\n', "\r\n");
    assert_eq!(step_checksum(&crlf), step_checksum(STEPS[4].sql));
    // a stored checksum equals the recomputed one, and an edited step is refused on the next open
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("ams.db");
    let c = open_and_prepare(&p, STEPS, 0).unwrap();
    let stored: Vec<(u32, Vec<u8>)> = c
        .prepare("SELECT step, checksum FROM ams_schema_steps WHERE step >= 5 ORDER BY step")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap()
        .map(|x| x.unwrap())
        .collect();
    assert_eq!(stored.len(), 5);
    for (n, sum) in &stored {
        assert_eq!(sum.as_slice(), step_checksum(STEPS[*n as usize - 1].sql));
    }
    drop(c);
    for n in 5..=7u32 {
        let edited: Vec<Step> = STEPS
            .iter()
            .map(|s| Step {
                n: s.n,
                name: s.name,
                sql: if s.n == n {
                    "-- edited\nSELECT 1;"
                } else {
                    s.sql
                },
            })
            .collect();
        let e = open_and_prepare(&p, &edited, 1).err();
        assert_eq!(e, Some(StoreCode::SchemaChecksumMismatch(n)));
    }
}

#[test]
fn b4_2_upgrade_from_step_4_with_data_and_idempotence() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("ams.db");
    {
        let c = open_and_prepare(&p, &STEPS[..4], 10).unwrap();
        c.execute("INSERT INTO setting VALUES ('ui.theme','enum','dark')", [])
            .unwrap();
        c.execute(
            "INSERT INTO operation (id, plan_id, state, created_at, updated_at)
             VALUES (?1, ?1, 'planned', 1, 1)",
            [&id(1)[..]],
        )
        .unwrap();
        c.execute(
            "INSERT INTO snapshot (id, operation_id, created_at, verified) VALUES (?1,?2,1,1)",
            [&id(2)[..], &id(1)[..]],
        )
        .unwrap();
        c.execute(
            "INSERT INTO snapshot_entry VALUES (?1,'e0001','token:cfg','file',5,'sha256',zeroblob(32),1)",
            [&id(2)[..]],
        )
        .unwrap();
        c.execute(
            "INSERT INTO installed_content (id, fingerprint, kind, created_at)
             VALUES (?1, zeroblob(32), 'skill', 1)",
            [&id(3)[..]],
        )
        .unwrap();
    }
    let t0 = Instant::now();
    let mut c = open_and_prepare(&p, STEPS, 20).unwrap();
    let upgrade = t0.elapsed();
    let applied = |c: &Connection| -> Vec<(u32, i64)> {
        c.prepare("SELECT step, applied_at FROM ams_schema_steps ORDER BY step")
            .unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .map(|x| x.unwrap())
            .collect()
    };
    let first = applied(&c);
    assert_eq!(
        first,
        vec![
            (1, 10),
            (2, 10),
            (3, 10),
            (4, 10),
            (5, 20),
            (6, 20),
            (7, 20),
            (8, 20),
            (9, 20)
        ]
    );
    let theme: String = c
        .query_row("SELECT value FROM setting WHERE key='ui.theme'", [], |r| {
            r.get(0)
        })
        .unwrap();
    assert_eq!(theme, "dark");
    for (t, n) in [
        ("operation", 1),
        ("snapshot", 1),
        ("snapshot_entry", 1),
        ("installed_content", 1),
    ] {
        assert_eq!(count(&c, t), n, "{t}");
    }
    assert_eq!(total_rows(&c), 0);
    // the new tables work on the upgraded database
    record_scan_run(
        &mut c,
        &run(1, RunState::Completed, vec![source("a", vec![], vec![])]),
    )
    .unwrap();
    drop(c);
    // reopen with the same steps changes nothing
    let c = open_and_prepare(&p, STEPS, 99).unwrap();
    assert_eq!(applied(&c), first);
    assert_eq!(count(&c, "scan_run"), 1);
    let fk: i64 = c
        .prepare("PRAGMA foreign_key_check")
        .unwrap()
        .query_map([], |_| Ok(()))
        .unwrap()
        .count() as i64;
    assert_eq!(fk, 0);
    println!(
        "RESULT B4.2 upgrade of a populated 4-step database to 9 steps in {upgrade:?}; data kept, reopen idempotent"
    );
}

fn table_sql(c: &Connection, t: &str) -> String {
    c.query_row("SELECT sql FROM sqlite_master WHERE name = ?1", [t], |r| {
        r.get(0)
    })
    .unwrap()
}

#[test]
fn b4_3_no_column_can_hold_a_secret_or_file_content() {
    let dir = tempfile::tempdir().unwrap();
    let c = open(&dir);
    // (a) the deny-list scan of H2.11, over every table including the new ones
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
        "data",
        "payload",
        "excerpt",
        "raw",
    ];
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
        .prepare("SELECT name FROM sqlite_master WHERE type='table' AND name NOT LIKE 'sqlite_%'")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .map(|x| x.unwrap())
        .collect();
    let mut hits = vec![];
    let mut unbounded = vec![];
    for t in &tables {
        let cols: Vec<(String, String)> = c
            .prepare(&format!("SELECT name, type FROM pragma_table_info('{t}')"))
            .unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .map(|x| x.unwrap())
            .collect();
        let sql = table_sql(&c, t)
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        let fks: Vec<String> = c
            .prepare(&format!(
                "SELECT \"from\" FROM pragma_foreign_key_list('{t}')"
            ))
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .map(|x| x.unwrap())
            .collect();
        for (col, ty) in &cols {
            if col.split('_').any(|w| deny.contains(&w))
                && !allowed.contains(&(t.as_str(), col.as_str()))
            {
                hits.push(format!("{t}.{col}"));
            }
            // (b) in the observation tables every blob has a fixed length and every text column is
            // bounded, enumerated or pattern-checked, so no column takes free-size content
            if OBS_TABLES.contains(&t.as_str()) {
                let bounded = sql.contains(&format!("length({col})"))
                    || sql.contains(&format!("{col} IN ("))
                    || sql.contains(&format!("{col} = '"))
                    || sql.contains(&format!("{col} GLOB"));
                if (ty == "BLOB" || ty == "TEXT") && !bounded && !fks.contains(col) {
                    unbounded.push(format!("{t}.{col}"));
                }
            }
        }
    }
    println!(
        "RESULT B4.3 deny-list scan over {} tables: unexpected hits={hits:?}; unbounded text or blob columns in the observation tables={unbounded:?}",
        tables.len()
    );
    assert!(hits.is_empty(), "{hits:?}");
    assert!(unbounded.is_empty(), "{unbounded:?}");

    // (c) direct SQL cannot get content-sized or secret-shaped values past the constraints
    let long = "x".repeat(5000);
    c.execute(
        "INSERT INTO scan_run (id,state,started_at,finished_at) VALUES (?1,'completed',1,1)",
        [&id(1)[..]],
    )
    .unwrap();
    let ins_source = |key: &str, token: &str, ownership: &str| {
        c.execute(
            "INSERT INTO source (scan_run_id, source_key, surface_id, path_token, scope, ownership,
               format, confidence, read_state, parse_state)
             VALUES (?1,?2,'codex',?3,'user',?4,'toml','verified','not_found','not_found')",
            (&id(1)[..], key, token, ownership),
        )
    };
    assert!(ins_source("ok", "$HOME/a.toml", "user").is_ok());
    for (what, r) in [
        ("long key", ins_source(&long, "$HOME/a", "user")),
        ("long token", ins_source("k1", &long, "user")),
        ("drive path", ins_source("k2", "C:/Users/x/a.toml", "user")),
        ("backslash path", ins_source("k3", "a\\b", "user")),
        ("rooted path", ins_source("k4", "/etc/x", "user")),
        ("url path", ins_source("k5", "https://h/x", "user")),
        ("parent segment", ins_source("k6", "$HOME/../x", "user")),
        (
            "free-text ownership",
            ins_source("k7", "$HOME/a", "Sk-123 secret"),
        ),
        ("long ownership", ins_source("k8", "$HOME/a", &long)),
    ] {
        assert!(r.is_err(), "{what} was accepted");
    }
    let src_seq: i64 = c
        .query_row("SELECT seq FROM source", [], |r| r.get(0))
        .unwrap();
    let ins_item = |identity: &str, fingerprint: Vec<u8>| {
        c.execute(
            "INSERT INTO observed_item (source_seq, artefact_kind, identity, fingerprint)
             VALUES (?1,'skill',?2,?3)",
            (src_seq, identity, fingerprint),
        )
    };
    assert!(ins_item("docs", vec![0; 32]).is_ok());
    assert!(ins_item("a", vec![0; 33]).is_err(), "33-byte blob");
    assert!(ins_item("b", vec![0; 5000]).is_err(), "file-sized blob");
    assert!(ins_item(&long, vec![0; 32]).is_err());
    assert!(ins_item("https://user:pw@host/x", vec![0; 32]).is_err());
    assert!(ins_item("user@host", vec![0; 32]).is_err());
    assert!(
        c.execute(
            "INSERT INTO source_diagnostic (source_seq, code) VALUES (?1,'bad token value')",
            [src_seq]
        )
        .is_err(),
        "free-text diagnostic"
    );
    assert!(
        c.execute(
            "INSERT INTO source_diagnostic (source_seq, code) VALUES (?1,?2)",
            (src_seq, "AMS-ADP-005".repeat(10))
        )
        .is_err()
    );
    assert!(
        c.execute(
            "INSERT INTO source_diagnostic (source_seq, code, line) VALUES (?1,'AMS-ADP-005',3)",
            [src_seq]
        )
        .is_ok()
    );
    assert!(
        c.execute("INSERT INTO detected_client (scan_run_id, surface_id, version, detection_state) VALUES (?1,'codex','1.0 token=abc','detected')", [&id(1)[..]]).is_err(),
        "free-text version"
    );
    assert!(
        c.execute(
            "INSERT INTO custom_folder (id, path_token, enabled, added_at) VALUES (?1,'D:\\x',1,1)",
            [&id(5)[..]]
        )
        .is_err()
    );
}

#[test]
fn b4_4_round_trip_latest_set_diagnostics_and_runs() {
    let dir = tempfile::tempdir().unwrap();
    let mut c = open(&dir);
    assert_eq!(latest_observation_set(&c).unwrap(), None);
    let d = |code: &str, line, column| DiagnosticRecord {
        code: code.into(),
        line,
        column,
    };
    let mut s1 = source(
        "codex_config",
        vec![
            item(ArtefactKind::McpServer, "docs", &["docs", "docs-server"]),
            item(ArtefactKind::Skill, "review", &[]),
        ],
        vec![
            d("AMS-ADP-005", Some(4), Some(9)),
            d("AMS-ADP-006", None, None),
        ],
    );
    s1.adapter_version = None;
    let mut s2 = source(
        "kiro_mcp",
        vec![item(ArtefactKind::Instruction, "rules", &["rules"])],
        vec![],
    );
    s2.scope = Scope::Managed;
    s2.ownership = "organization".into();
    s2.format = Format::MarkdownFrontMatter;
    s2.confidence = Confidence::Unverified;
    let mut s3 = source("missing", vec![], vec![d("AMS-ADP-003", None, None)]);
    s3.read_state = ReadState::NotFound;
    s3.parse_state = ParseState::NotFound;
    s3.byte_length = None;
    s3.fingerprint = None;
    let r1 = run(
        1,
        RunState::Completed,
        vec![s1.clone(), s2.clone(), s3.clone()],
    );
    record_scan_run(&mut c, &r1).unwrap();
    assert_eq!(latest_observation_set(&c).unwrap(), Some(r1.clone()));

    // a newer cancelled run does not replace the latest completed observation set
    let r2 = run(2, RunState::Cancelled, vec![s2.clone()]);
    record_scan_run(&mut c, &r2).unwrap();
    assert_eq!(latest_observation_set(&c).unwrap(), Some(r1.clone()));
    assert_eq!(read_scan_run(&c, id(2)).unwrap(), Some(r2));
    assert_eq!(read_scan_run(&c, id(77)).unwrap(), None);

    // a newer completed run does
    let r3 = run(3, RunState::Completed, vec![s1.clone()]);
    record_scan_run(&mut c, &r3).unwrap();
    assert_eq!(latest_observation_set(&c).unwrap(), Some(r3));

    // diagnostics by source
    assert_eq!(
        list_diagnostics(&c, id(1), "codex_config").unwrap(),
        vec![
            d("AMS-ADP-005", Some(4), Some(9)),
            d("AMS-ADP-006", None, None)
        ]
    );
    assert_eq!(list_diagnostics(&c, id(1), "kiro_mcp").unwrap(), vec![]);
    assert_eq!(
        list_diagnostics(&c, id(1), "missing").unwrap(),
        vec![d("AMS-ADP-003", None, None)]
    );
    assert_eq!(list_diagnostics(&c, id(1), "nope").unwrap(), vec![]);

    // run list, newest first, with counts
    let runs = list_scan_runs(&c, 10).unwrap();
    assert_eq!(
        runs.iter().map(|r| r.id).collect::<Vec<_>>(),
        vec![id(3), id(2), id(1)]
    );
    assert_eq!((runs[2].clients, runs[2].sources, runs[2].items), (2, 3, 3));
    assert_eq!(runs[1].state, RunState::Cancelled);
    assert_eq!(runs[1].reason_code.as_deref(), Some("AMS-SCN-001"));
    assert_eq!(list_scan_runs(&c, 2).unwrap().len(), 2);

    // the bytes of a source are not stored: the row holds the length and the digest only
    let (len, digest): (i64, Vec<u8>) = c
        .query_row(
            "SELECT byte_length, fingerprint FROM source WHERE source_key='codex_config' LIMIT 1",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!((len, digest.len()), (1234, 32));
}

#[test]
fn b4_5_validation_refuses_before_any_write_and_never_echoes_input() {
    let dir = tempfile::tempdir().unwrap();
    let mut c = open(&dir);
    let secret = "sk-live-TOPSECRET-123";
    let bad: Vec<(&str, ScanRecord)> = {
        let mk = |f: &dyn Fn(&mut ScanRecord)| {
            let mut r = run(
                1,
                RunState::Completed,
                vec![source(
                    "a",
                    vec![item(ArtefactKind::Skill, "s", &["x"])],
                    vec![],
                )],
            );
            f(&mut r);
            r
        };
        vec![
            (
                "item.identity",
                mk(&|r| r.sources[0].items[0].identity = format!("https://u:{secret}@h/")),
            ),
            (
                "item.alias",
                mk(&|r| r.sources[0].items[0].aliases = vec![format!("{secret}@h")]),
            ),
            (
                "source.path_token",
                mk(&|r| r.sources[0].path_token = format!("C:\\Users\\{secret}")),
            ),
            (
                "source.path_token",
                mk(&|r| r.sources[0].path_token = "$HOME/../x".into()),
            ),
            (
                "source.ownership",
                mk(&|r| r.sources[0].ownership = format!("Own {secret}")),
            ),
            (
                "source.adapter_version",
                mk(&|r| r.sources[0].adapter_version = Some(format!("1 {secret}"))),
            ),
            (
                "source.fingerprint",
                mk(&|r| r.sources[0].fingerprint = None),
            ),
            (
                "client.version",
                mk(&|r| r.clients[0].version = Some(format!("1 {secret}"))),
            ),
            (
                "client.surface_id",
                mk(&|r| r.clients[0].surface_id = secret.into()),
            ),
            ("finished_at", mk(&|r| r.finished_at = r.started_at - 1)),
            (
                "reason_code",
                mk(&|r| r.reason_code = Some(format!("failed: {secret}"))),
            ),
            (
                "diagnostic.code",
                mk(&|r| {
                    r.sources[0].diagnostics = vec![DiagnosticRecord {
                        code: format!("AMS-{secret}"),
                        line: None,
                        column: None,
                    }]
                }),
            ),
            (
                "diagnostic.position",
                mk(&|r| {
                    r.sources[0].diagnostics = vec![DiagnosticRecord {
                        code: "AMS-ADP-005".into(),
                        line: None,
                        column: Some(3),
                    }]
                }),
            ),
        ]
    };
    for (field, r) in bad {
        let e = record_scan_run(&mut c, &r).unwrap_err();
        assert_eq!(e, ObservationError::Invalid { field });
        let shown = format!("{e} {e:?}");
        assert!(!shown.contains("TOPSECRET"), "{shown}");
        assert!(shown.contains("AMS-STORE-101"));
    }
    assert_eq!(total_rows(&c), 0);
    let e = add_custom_folder(
        &c,
        &CustomFolder {
            id: id(1),
            path_token: "C:\\Users".into(),
            enabled: true,
            added_at: 1,
        },
    )
    .unwrap_err();
    assert_eq!(
        e,
        ObservationError::Invalid {
            field: "custom_folder.path_token"
        }
    );
}

#[test]
fn b4_6_prune_follows_the_retention_rule() {
    const DAY: i64 = 86_400_000;
    let dir = tempfile::tempdir().unwrap();
    let mut c = open(&dir);
    let now = 100 * DAY;
    let mut mk = |n: u32, age_days: i64, state: RunState| {
        let mut r = run(
            n,
            state,
            vec![source(
                "a",
                vec![item(ArtefactKind::Skill, "s", &["x"])],
                vec![DiagnosticRecord {
                    code: "AMS-ADP-005".into(),
                    line: None,
                    column: None,
                }],
            )],
        );
        r.started_at = now - age_days * DAY;
        r.finished_at = r.started_at;
        record_scan_run(&mut c, &r).unwrap();
    };
    // 1..=25 are 60 days old, 26 and 27 are 5 days old, 28 is a 3-day-old failed run
    for n in 1..=25 {
        mk(n, 60, RunState::Completed);
    }
    mk(26, 5, RunState::Completed);
    mk(27, 5, RunState::Completed);
    mk(28, 3, RunState::Failed);
    assert_eq!(count(&c, "scan_run"), 28);
    // newest 20 are runs 9..=28; runs 26..=28 are also young; so 1..=8 go
    let rep = prune_scan_runs(&mut c, now, Retention::DEFAULT).unwrap();
    assert_eq!(
        rep,
        PruneReport {
            runs: 8,
            sources: 8,
            items: 8
        }
    );
    let left: Vec<Id> = list_scan_runs(&c, 100)
        .unwrap()
        .iter()
        .map(|r| r.id)
        .collect();
    assert_eq!(left.len(), 20);
    assert_eq!(left.last(), Some(&id(9)));
    // children are gone with their runs
    assert_eq!(count(&c, "scan_run"), 20);
    assert_eq!(count(&c, "detected_client"), 40);
    assert_eq!(count(&c, "source"), 20);
    assert_eq!(count(&c, "observed_item"), 20);
    assert_eq!(count(&c, "observed_item_alias"), 20);
    assert_eq!(count(&c, "source_diagnostic"), 20);
    // idempotent
    assert_eq!(
        prune_scan_runs(&mut c, now, Retention::DEFAULT).unwrap(),
        PruneReport::default()
    );
    // a day later nothing younger than 30 days is removed; 60 days later all but the newest 20 go
    // and the newest completed run (27) stays even with keep_last = 0
    let strict = Retention {
        keep_days: 0,
        keep_last: 0,
    };
    let rep = prune_scan_runs(&mut c, now + 400 * DAY, strict).unwrap();
    assert_eq!(rep.runs, 19);
    let left = list_scan_runs(&c, 100).unwrap();
    assert_eq!(left.len(), 1);
    assert_eq!(left[0].id, id(27));
    assert_eq!(latest_observation_set(&c).unwrap().unwrap().id, id(27));
    let fk = c
        .prepare("PRAGMA foreign_key_check")
        .unwrap()
        .query_map([], |_| Ok(()))
        .unwrap()
        .count();
    assert_eq!(fk, 0);
    println!(
        "RESULT B4.6 prune: 28 runs -> 20 (30 days / last 20), then -> 1 (newest completed kept)"
    );
}

#[test]
fn b4_7_custom_folders() {
    let dir = tempfile::tempdir().unwrap();
    let c = open(&dir);
    let f = |n: u32, t: &str| CustomFolder {
        id: id(n),
        path_token: t.into(),
        enabled: true,
        added_at: i64::from(n),
    };
    add_custom_folder(&c, &f(1, "$USERPROFILE/work/skills")).unwrap();
    add_custom_folder(&c, &f(2, "rel:team/agents")).unwrap();
    assert_eq!(
        add_custom_folder(&c, &f(3, "rel:team/agents")).unwrap_err(),
        ObservationError::Conflict
    );
    assert!(set_custom_folder_enabled(&c, id(2), false).unwrap());
    assert!(!set_custom_folder_enabled(&c, id(9), false).unwrap());
    let l = list_custom_folders(&c).unwrap();
    assert_eq!(
        l.iter()
            .map(|x| (x.path_token.as_str(), x.enabled))
            .collect::<Vec<_>>(),
        vec![
            ("$USERPROFILE/work/skills", true),
            ("rel:team/agents", false)
        ]
    );
    assert!(remove_custom_folder(&c, id(1)).unwrap());
    assert!(!remove_custom_folder(&c, id(1)).unwrap());
    assert_eq!(list_custom_folders(&c).unwrap().len(), 1);
}

fn big_run(n: u32, sources: u32, per_source: u32) -> ScanRecord {
    let srcs = (0..sources)
        .map(|s| {
            let items = (0..per_source)
                .map(|i| {
                    let kind = match i % 3 {
                        0 => ArtefactKind::McpServer,
                        1 => ArtefactKind::Skill,
                        _ => ArtefactKind::Instruction,
                    };
                    item(
                        kind,
                        &format!("s{s}-i{i}"),
                        &[&format!("a{s}-{i}"), &format!("b{s}-{i}")],
                    )
                })
                .collect();
            let diags = if s % 10 == 0 {
                vec![DiagnosticRecord {
                    code: "AMS-ADP-005".into(),
                    line: Some(s + 1),
                    column: Some(2),
                }]
            } else {
                vec![]
            };
            source(&format!("src-{s:04}"), items, diags)
        })
        .collect();
    run(n, RunState::Completed, srcs)
}

#[test]
fn b4_8_scale_1000_sources_10000_items() {
    let dir = tempfile::tempdir().unwrap();
    let mut c = open(&dir);
    let r = big_run(1, 1000, 10);
    let t0 = Instant::now();
    record_scan_run(&mut c, &r).unwrap();
    let write = t0.elapsed();
    let t0 = Instant::now();
    let back = latest_observation_set(&c).unwrap().unwrap();
    let read = t0.elapsed();
    assert_eq!(back, r);
    let t0 = Instant::now();
    let runs = list_scan_runs(&c, 20).unwrap();
    let list = t0.elapsed();
    assert_eq!((runs[0].sources, runs[0].items), (1000, 10_000));
    let t0 = Instant::now();
    let diags = list_diagnostics(&c, id(1), "src-0010").unwrap();
    let diag_t = t0.elapsed();
    assert_eq!(diags.len(), 1);
    assert_eq!(count(&c, "observed_item_alias"), 20_000);
    // a second run, then pruning the first at 'strict' retention measures the delete path
    record_scan_run(&mut c, &big_run(2, 1000, 10)).unwrap();
    let t0 = Instant::now();
    let rep = prune_scan_runs(
        &mut c,
        10_000_000_000,
        Retention {
            keep_days: 0,
            keep_last: 1,
        },
    )
    .unwrap();
    let prune = t0.elapsed();
    assert_eq!(
        rep,
        PruneReport {
            runs: 1,
            sources: 1000,
            items: 10_000
        }
    );
    assert_eq!(count(&c, "observed_item"), 10_000);
    println!(
        "RESULT B4.8 scan of 1,000 sources, 10,000 items, 20,000 aliases, 100 diagnostics (synchronous=FULL, {}): record {write:?}, read latest set {read:?}, list runs {list:?}, list diagnostics of a source {diag_t:?}, prune one such run {prune:?}",
        if cfg!(debug_assertions) {
            "debug build"
        } else {
            "release build"
        }
    );
    let bound = Duration::from_secs(if cfg!(debug_assertions) { 30 } else { 5 });
    assert!(write < bound && read < bound && prune < bound);
}

#[test]
fn b4_9_rollback_on_a_failed_write() {
    let dir = tempfile::tempdir().unwrap();
    let mut c = open(&dir);
    // a good run first, so a leak into it would show
    record_scan_run(&mut c, &big_run(1, 5, 3)).unwrap();
    let before = total_rows(&c);
    // the 500th of 1,000 sources repeats a key: the database refuses it after 499 sources and
    // 4,990 items were written inside the transaction
    let mut bad = big_run(2, 1000, 10);
    bad.sources[499].key = bad.sources[498].key.clone();
    let t0 = Instant::now();
    assert_eq!(
        record_scan_run(&mut c, &bad).unwrap_err(),
        ObservationError::Conflict
    );
    let el = t0.elapsed();
    assert_eq!(total_rows(&c), before);
    assert_eq!(list_scan_runs(&c, 10).unwrap().len(), 1);
    // a duplicate alias inside one item fails late in the run as well
    let mut bad = big_run(3, 20, 3);
    bad.sources[19].items[2].aliases = vec!["dup".into(), "dup".into()];
    assert_eq!(
        record_scan_run(&mut c, &bad).unwrap_err(),
        ObservationError::Conflict
    );
    // a repeated run id
    assert_eq!(
        record_scan_run(&mut c, &big_run(1, 1, 1)).unwrap_err(),
        ObservationError::Conflict
    );
    assert_eq!(total_rows(&c), before);
    // the connection is usable and the same run id can be written once it is valid
    record_scan_run(&mut c, &big_run(2, 5, 3)).unwrap();
    assert_eq!(list_scan_runs(&c, 10).unwrap().len(), 2);
    let ic: String = c
        .query_row("PRAGMA integrity_check", [], |r| r.get(0))
        .unwrap();
    assert_eq!(ic, "ok");
    println!(
        "RESULT B4.9 conflict after 499 sources and 4,990 items rolled back in {el:?}; table row counts unchanged ({before}); same run id accepted afterwards"
    );
}

struct KillOnDrop(Child);
impl Drop for KillOnDrop {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Reuses the H4.3 pattern: a child writes runs in a loop, the test kills it at a random moment
/// and reopens. The child is killed on drop, the READY line has a timeout.
#[test]
fn b4_10_reopen_after_forced_kill() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("ams.db");
    drop(open_and_prepare(&p, STEPS, 0).unwrap());
    let mut state = 42u64;
    let mut next = move || {
        state = state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        state >> 33
    };
    let (mut bad, mut partial, mut reopen_fail) = (0, 0, 0);
    let mut last_runs = 0i64;
    let mut non_monotonic = 0;
    let mut max_reopen = Duration::ZERO;
    let t_all = Instant::now();
    let iterations = 60;
    for _ in 0..iterations {
        let mut child = Command::new(env!("CARGO_BIN_EXE_scan_writer"))
            .arg(&p)
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let out = child.stdout.take().unwrap();
        let guard = KillOnDrop(child);
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let mut l = String::new();
            let _ = BufReader::new(out).read_line(&mut l);
            let _ = tx.send(l);
        });
        let line = rx
            .recv_timeout(Duration::from_secs(60))
            .expect("scan_writer did not become ready in 60 s");
        assert!(line.starts_with("READY"));
        std::thread::sleep(Duration::from_millis(5 + next() % 120));
        drop(guard); // kill and wait
        let t0 = Instant::now();
        match open_and_prepare(&p, STEPS, 0) {
            Ok(c) => {
                max_reopen = max_reopen.max(t0.elapsed());
                let ic: String = c
                    .query_row("PRAGMA integrity_check", [], |r| r.get(0))
                    .unwrap();
                let fk = c
                    .prepare("PRAGMA foreign_key_check")
                    .unwrap()
                    .query_map([], |_| Ok(()))
                    .unwrap()
                    .count();
                let runs = count(&c, "scan_run");
                if ic != "ok" || fk != 0 {
                    bad += 1;
                }
                if runs < last_runs {
                    non_monotonic += 1;
                }
                // every stored run is whole: 1 detected client, 3 sources, 15 items, 15 aliases, 3 diagnostics
                let whole = [
                    ("detected_client", 1),
                    ("source", 3),
                    ("observed_item", 15),
                    ("observed_item_alias", 15),
                    ("source_diagnostic", 3),
                ]
                .iter()
                .all(|(t, per)| count(&c, t) == runs * per);
                if !whole {
                    partial += 1;
                }
                last_runs = runs;
            }
            Err(_) => reopen_fail += 1,
        }
    }
    println!(
        "RESULT B4.10 {iterations} kill-at-random-moment iterations in {:?}: integrity or foreign key failures={bad}, run count decreased={non_monotonic}, partial runs={partial}, reopen failures={reopen_fail}, final runs={last_runs}, slowest reopen={max_reopen:?}",
        t_all.elapsed()
    );
    assert_eq!((bad, non_monotonic, partial, reopen_fail), (0, 0, 0, 0));
}
