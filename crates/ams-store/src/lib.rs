//! Persistence: the local metadata store. An own schema-step runner over SQLite (`rusqlite`,
//! bundled): ordered steps with a SHA-256 checksum each, one `BEGIN IMMEDIATE` transaction per
//! step, a stop on a checksum mismatch or a newer database (INV-31), plus the typed settings and
//! the snapshot index. The store is never a competing live configuration and never a secret vault
//! (INV-11, INV-20).
use std::path::{Path, PathBuf};
use std::time::Duration;

/// The open database handle, re-exported so the application layer can hold it without a direct
/// dependency on the SQLite crate.
pub use rusqlite::Connection;
use rusqlite::{ErrorCode, TransactionBehavior};
use sha2::{Digest, Sha256};

pub mod custom_folder;
pub mod journal;
pub mod observation;
pub mod scan;
pub mod settings;
pub mod snapshot;

/// `AMS\x01` as a signed 32-bit integer.
pub const APPLICATION_ID: i32 = 0x414D_5301;

#[derive(Debug)]
pub struct Step {
    pub n: u32,
    pub name: &'static str,
    pub sql: &'static str,
}

pub const STEPS: &[Step] = &[
    Step {
        n: 1,
        name: "core",
        sql: include_str!("steps/0001_core.sql"),
    },
    Step {
        n: 2,
        name: "note_count",
        sql: include_str!("steps/0002_note_count.sql"),
    },
    Step {
        n: 3,
        name: "content_reference",
        sql: include_str!("steps/0003_content_reference.sql"),
    },
    Step {
        n: 4,
        name: "snapshot_entry_ordinal",
        sql: include_str!("steps/0004_snapshot_entry_ordinal.sql"),
    },
    Step {
        n: 5,
        name: "scan_run",
        sql: include_str!("steps/0005_scan_run.sql"),
    },
    Step {
        n: 6,
        name: "source_item_diagnostic",
        sql: include_str!("steps/0006_source_item_diagnostic.sql"),
    },
    Step {
        n: 7,
        name: "custom_folder",
        sql: include_str!("steps/0007_custom_folder.sql"),
    },
    Step {
        n: 8,
        name: "operation_journal",
        sql: include_str!("steps/0008_operation_journal.sql"),
    },
    Step {
        n: 9,
        name: "folder_targets",
        sql: include_str!("steps/0009_folder_targets.sql"),
    },
];

#[derive(Debug, PartialEq, Eq, Clone)]
pub enum StoreCode {
    OpenFailed,
    NotADatabase,
    Corrupt,
    ForeignDatabase,
    SchemaChecksumMismatch(u32),
    SchemaNewerThanProduct,
    StepFailed(u32),
    Busy,
    Sql(String),
}

impl From<rusqlite::Error> for StoreCode {
    fn from(e: rusqlite::Error) -> Self {
        match e.sqlite_error_code() {
            Some(ErrorCode::NotADatabase) => StoreCode::NotADatabase,
            Some(ErrorCode::DatabaseCorrupt) => StoreCode::Corrupt,
            Some(ErrorCode::DatabaseBusy) | Some(ErrorCode::DatabaseLocked) => StoreCode::Busy,
            _ => StoreCode::Sql(e.to_string()),
        }
    }
}

/// Checksum input: UTF-8 bytes with line endings normalized to `\n`.
pub fn normalize(sql: &str) -> String {
    sql.replace("\r\n", "\n")
}

pub fn step_checksum(sql: &str) -> [u8; 32] {
    Sha256::digest(normalize(sql).as_bytes()).into()
}

pub fn sha256_hex(b: &[u8]) -> String {
    Sha256::digest(b)
        .iter()
        .map(|x| format!("{x:02x}"))
        .collect()
}

pub fn configure(c: &Connection) -> Result<(), StoreCode> {
    let mode: String = c.pragma_update_and_check(None, "journal_mode", "WAL", |r| r.get(0))?;
    if !mode.eq_ignore_ascii_case("wal") {
        return Err(StoreCode::Sql(format!("journal_mode is {mode}")));
    }
    c.pragma_update(None, "synchronous", "FULL")?;
    c.pragma_update(None, "foreign_keys", "ON")?;
    c.pragma_update(None, "trusted_schema", "OFF")?;
    c.busy_timeout(Duration::from_millis(5000))?;
    Ok(())
}

/// Opens and prepares the store. Checks that need no write run before any write.
pub fn open_and_prepare(path: &Path, steps: &[Step], now_ms: i64) -> Result<Connection, StoreCode> {
    let mut c = Connection::open(path).map_err(|_| StoreCode::OpenFailed)?;
    c.busy_timeout(Duration::from_millis(5000))?;
    // reads only: a non-database file fails here, before any pragma that writes
    let app_id: i32 = c.query_row("PRAGMA application_id", [], |r| r.get(0))?;
    let quick: String = c.query_row("PRAGMA quick_check", [], |r| r.get(0))?;
    if quick != "ok" {
        return Err(StoreCode::Corrupt);
    }
    let table_count: i64 = c.query_row("SELECT count(*) FROM sqlite_master", [], |r| r.get(0))?;
    if app_id != APPLICATION_ID && !(app_id == 0 && table_count == 0) {
        return Err(StoreCode::ForeignDatabase);
    }
    let fresh = table_count == 0;
    configure(&c)?;
    if fresh {
        c.pragma_update(None, "application_id", APPLICATION_ID)?;
    }
    c.execute_batch(
        "CREATE TABLE IF NOT EXISTS ams_schema_steps (
           step INTEGER PRIMARY KEY, name TEXT NOT NULL,
           algo TEXT NOT NULL CHECK (algo = 'sha256'),
           checksum BLOB NOT NULL CHECK (length(checksum) = 32),
           applied_at INTEGER NOT NULL, product TEXT NOT NULL) STRICT;",
    )?;
    // verify applied checksums, refuse a newer database
    let applied: Vec<(u32, Vec<u8>)> = {
        let mut st = c.prepare("SELECT step, checksum FROM ams_schema_steps ORDER BY step")?;
        st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<Result<_, _>>()?
    };
    for (n, sum) in &applied {
        match steps.iter().find(|s| s.n == *n) {
            None => return Err(StoreCode::SchemaNewerThanProduct),
            Some(s) if step_checksum(s.sql).as_slice() != sum.as_slice() => {
                return Err(StoreCode::SchemaChecksumMismatch(*n));
            }
            _ => {}
        }
    }
    for s in steps
        .iter()
        .filter(|s| !applied.iter().any(|(n, _)| *n == s.n))
    {
        let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
        tx.execute_batch(s.sql)
            .map_err(|_| StoreCode::StepFailed(s.n))?;
        tx.execute(
            "INSERT INTO ams_schema_steps VALUES (?1,?2,'sha256',?3,?4,?5)",
            (
                s.n,
                s.name,
                step_checksum(s.sql).as_slice(),
                now_ms,
                env!("CARGO_PKG_VERSION"),
            ),
        )?;
        tx.commit()?;
    }
    Ok(c)
}

/// Startup classification of the store proof: interrupted operations become `recovery_required`
/// with the reason `process_interrupted`. The product classifies through
/// `journal::SqliteJournal::open`, which stores the engine's code `AMS-ENG-016` instead.
pub fn classify_startup(c: &Connection) -> Result<usize, StoreCode> {
    Ok(c.execute(
        "UPDATE operation SET state='recovery_required', reason_code='process_interrupted'
         WHERE state IN ('snapshotting','applying','verifying','recovering')",
        [],
    )?)
}

pub fn db_files_hash(p: &Path) -> String {
    let mut h = Sha256::new();
    for suffix in ["", "-wal", "-shm"] {
        let mut s = p.as_os_str().to_owned();
        s.push(suffix);
        match std::fs::read(PathBuf::from(&s)) {
            Ok(b) => {
                h.update(suffix.as_bytes());
                h.update(&b);
            }
            Err(_) => h.update(format!("absent{suffix}").as_bytes()),
        }
    }
    h.finalize().iter().map(|x| format!("{x:02x}")).collect()
}
