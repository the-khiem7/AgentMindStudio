# SPK-4 proof procedure

Status: H1 to H10 run on 2026-12-15 and the addenda (H8 at 100,000 files, H11, H12) on 2026-12-16 on the reference host with rustc 1.100.1 (results, numbers and the corrections made to this procedure are in `results.md`; the proof code is `spikes/platform-store/crates/metadata-store/`, with the first step in `steps/0001_core.sql`). The SQL and Rust below are the sketches that were executed, with the changes listed in `results.md` section "Procedure corrections made while running"; they are proof code, not product code. All proofs use a scratch directory and never the real AMS data root (INV-37).

## 0. Setup

```powershell
$env:AMS_SPIKE_ROOT = Join-Path $env:TEMP ("ams-spk4-" + [guid]::NewGuid().ToString("N"))
New-Item -ItemType Directory -Path $env:AMS_SPIKE_ROOT | Out-Null
cargo new --lib spikes/spk-04-metadata-store
```

`spikes/spk-04-metadata-store/Cargo.toml`:

```toml
[dependencies]
rusqlite = { version = "0.44.0", features = ["bundled", "backup", "uuid"] }
sha2 = "0.11.3"
blake3 = "1.8.9"
uuid = { version = "1.29.3", features = ["v7", "v5"] }
time = { version = "0.3.55", features = ["formatting", "local-offset"] }
directories = "6.0.0"
tempfile = "3.27.0"

[dev-dependencies]
hex = "0.4"   # confirm current version
```

## Schema sketch (first step, `0001_core.sql`, proposal)

```sql
-- ams_schema_steps is created by the runner before step 1, not by a step file
CREATE TABLE ams_schema_steps (
  step        INTEGER PRIMARY KEY,
  name        TEXT    NOT NULL,
  algo        TEXT    NOT NULL CHECK (algo = 'sha256'),
  checksum    BLOB    NOT NULL CHECK (length(checksum) = 32),
  applied_at  INTEGER NOT NULL,          -- UTC epoch milliseconds
  product     TEXT    NOT NULL           -- product version string
) STRICT;

CREATE TABLE operation_transition (
  from_state TEXT NOT NULL,
  to_state   TEXT NOT NULL,
  PRIMARY KEY (from_state, to_state)
) STRICT;
INSERT INTO operation_transition VALUES
 ('planned','confirmed'),('confirmed','snapshotting'),('snapshotting','applying'),
 ('applying','verifying'),('verifying','succeeded'),
 ('planned','failed'),('confirmed','failed'),('snapshotting','failed'),('applying','failed'),('verifying','failed'),
 ('snapshotting','recovery_required'),('applying','recovery_required'),
 ('verifying','recovery_required'),('recovering','recovery_required'),
 ('recovery_required','recovering'),
 ('recovering','recovered'),('recovering','partial_recovery'),('recovering','failed');

CREATE TABLE operation (
  seq          INTEGER PRIMARY KEY,                       -- ordering authority
  id           BLOB    NOT NULL UNIQUE CHECK (length(id) = 16),   -- UUID v7
  plan_id      BLOB    NOT NULL CHECK (length(plan_id) = 16),
  state        TEXT    NOT NULL CHECK (state IN
    ('planned','confirmed','snapshotting','applying','verifying','succeeded',
     'failed','recovery_required','recovering','recovered','partial_recovery')),
  reason_code  TEXT,                                      -- stable code, never free text
  recovery_attempts INTEGER NOT NULL DEFAULT 0,
  created_at   INTEGER NOT NULL,
  updated_at   INTEGER NOT NULL
) STRICT;

CREATE TRIGGER operation_state_guard
BEFORE UPDATE OF state ON operation
WHEN NEW.state <> OLD.state AND NOT EXISTS
  (SELECT 1 FROM operation_transition WHERE from_state = OLD.state AND to_state = NEW.state)
BEGIN SELECT RAISE(ABORT, 'invalid_operation_transition'); END;

CREATE TABLE snapshot (
  seq          INTEGER PRIMARY KEY,
  id           BLOB    NOT NULL UNIQUE CHECK (length(id) = 16),
  operation_id BLOB    NOT NULL REFERENCES operation(id) ON DELETE RESTRICT,
  created_at   INTEGER NOT NULL,
  verified     INTEGER NOT NULL CHECK (verified IN (0,1))
) STRICT;

CREATE TABLE snapshot_entry (
  snapshot_id  BLOB    NOT NULL REFERENCES snapshot(id) ON DELETE RESTRICT,
  entry_key    TEXT    NOT NULL,                          -- opaque, e0001
  target_token TEXT    NOT NULL,                          -- path token, not a resolved user path
  kind         TEXT    NOT NULL CHECK (kind IN ('file','link')),
  byte_length  INTEGER NOT NULL CHECK (byte_length >= 0),
  algo         TEXT    NOT NULL CHECK (algo IN ('sha256')),
  digest       BLOB    NOT NULL CHECK (length(digest) = 32),
  PRIMARY KEY (snapshot_id, entry_key)
) STRICT;
```

Deliberately absent (INV-31): any column for a credential value, header value, environment value, file content or snapshot bytes.

Runner sketch (Rust, to be written during H2; shows the contract only):

```rust
pub struct Step { pub n: u32, pub name: &'static str, pub sql: &'static str }
pub const STEPS: &[Step] = &[
    Step { n: 1, name: "core", sql: include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/steps/0001_core.sql")) },
];

pub fn open_and_prepare(path: &Path, now_ms: i64) -> Result<Connection, StoreCode> {
    let mut c = Connection::open(path).map_err(|_| StoreCode::OpenFailed)?;
    c.pragma_update(None, "journal_mode", "WAL")?;          // returns the mode; check it equals "wal"
    c.pragma_update(None, "synchronous", "FULL")?;
    c.pragma_update(None, "foreign_keys", "ON")?;
    c.pragma_update(None, "trusted_schema", "OFF")?;
    c.busy_timeout(Duration::from_millis(5000))?;
    quick_check(&c)?;                                       // StoreCode::NotADatabase / Corrupt
    check_application_id(&c)?;                              // set on first creation
    ensure_steps_table(&c)?;
    verify_applied_checksums(&c, STEPS)?;                   // StoreCode::SchemaChecksumMismatch
    refuse_newer_database(&c, STEPS)?;                      // StoreCode::SchemaNewerThanProduct
    for s in pending(&c, STEPS)? {
        let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
        tx.execute_batch(s.sql)?;
        tx.execute("INSERT INTO ams_schema_steps VALUES (?1,?2,'sha256',?3,?4,?5)",
                   (s.n, s.name, sha256(s.sql.as_bytes()).as_slice(), now_ms, env!("CARGO_PKG_VERSION")))?;
        tx.commit()?;
    }
    Ok(c)
}
```

Notes for H2: `PRAGMA journal_mode=WAL` returns a row, so use the form of `pragma_update_and_check` or `query_row` that the pinned `rusqlite` accepts; record the correct call. A `CREATE TRIGGER` and `PRAGMA foreign_keys` cannot be changed inside a transaction; keep pragmas outside step files. The checksum input is the exact UTF-8 bytes of the step file after normalizing line endings to `\n` at build time (decide and test: a Windows checkout with `core.autocrlf` must not change the checksum).

## H1 Bundled SQLite build

`cargo build --release`; then a test printing `rusqlite::version()`, `SELECT sqlite_version()`, `PRAGMA compile_options`, creating a `STRICT` table and switching to WAL. Pass: version at least 3.45.3 (the README states 3.55.0 for this crate version), `STRICT` accepted, `wal` returned. Record build time and whether the `cc` crate found the MSVC compiler without extra environment.

## H2 Runner suite (TST-47, TST-52)

Tests, each in its own `TempDir`:

1. Clean create: all steps apply, `ams_schema_steps` rows equal `STEPS`.
2. Idempotent: run again, zero changes, row set equal.
3. Checksum mismatch: apply step 1, then change the embedded step text (use a test `Step` list with altered SQL), reopen: stop with `SchemaChecksumMismatch`, no change to the database file bytes (hash the file before and after).
4. Newer than product: pre-insert a step 2 row, run with `STEPS` of length 1: `SchemaNewerThanProduct`.
5. Failing step: a step list whose second step contains invalid SQL: step 1 stays applied, step 2 leaves no rows and no partial objects (`sqlite_master` diff).
6. Transaction rollback leaves zero rows (TST-47): insert inside a transaction, drop it, count.
7. Close and reopen preserves rows.
8. Malformed file: write 4 KiB of random bytes as `ams.db`: `NotADatabase` or `Corrupt`, file untouched. Truncated real database: `Corrupt` or recover only through the documented WAL recovery that SQLite performs itself; AMS does not repair.
9. Foreign SQLite file (a database with a different `application_id`): refused.
10. Foreign keys are on (`PRAGMA foreign_keys` returns 1), insert with a missing parent fails; strict typing: inserting `'abc'` into an `INTEGER` column fails.
11. Deny list scan: no column named like `password`, `token`, `secret`, `header`, `env`, `content`, `bytes`, `value` in `sqlite_master` and `pragma_table_info`, except the explicitly allowed `setting.value` when its `kind` column restricts it to non-secret types (decide in review).

## H3 Hashing

Create a 1 GiB file of pseudo-random bytes in the scratch root and a folder of 100,000 files of 1 to 20 KiB. For each of `sha2::Sha256` and `blake3::Hasher` (single thread, then `blake3` with the `rayon` feature if enabled): streaming with 64 KiB, 1 MiB and 8 MiB buffers; record MiB per second, CPU, peak working set; verify digests against `Get-FileHash -Algorithm SHA256` for the SHA-256 outputs. Cancel test: set a flag after 100 ms and record time to return (target below 250 ms). Pass: SHA-256 time for the 100,000-file folder within the NFR-2 scan budget the owner sets; otherwise add BLAKE3 as a second algorithm.

## H4 WAL and busy handling

1. Reader during write: connection A holds `BEGIN IMMEDIATE` and inserts without committing; connection B runs `SELECT`: must succeed with the pre-write view.
2. Busy: connection B calls `BEGIN IMMEDIATE` with `busy_timeout=500`; it must fail after about 500 ms with `SQLITE_BUSY`, mapped to `StoreCode::Busy`.
3. Kill during commit: a child process inserts in a loop and is killed with `Stop-Process -Force` at random moments, 200 iterations; after each kill reopen and run `PRAGMA integrity_check` and check that the row count is monotonic and no partial row exists.
4. Checkpoint: insert 100 MiB of rows, record `ams.db-wal` size, run `PRAGMA wal_checkpoint(TRUNCATE)`, record sizes.
5. Compare `synchronous=FULL` and `NORMAL` insert times for 1,000 single-row transactions; record the cost the owner pays for FULL.

## H5 State machine

For every ordered pair in the 11 by 11 state grid, attempt the update: allowed pairs succeed, all others raise `invalid_operation_transition`. Terminal states (`succeeded`, `failed`, `recovered`, `partial_recovery`) have no outgoing rows, so test every outgoing attempt. Startup classification: insert operations in each of the 11 states, run the classifier, assert only `snapshotting`, `applying`, `verifying`, `recovering` became `recovery_required`. Deletion guard: a `snapshot` row cannot be deleted while a `snapshot_entry` references it (restrict), and content references behave the same.

## H6 App-data layout

```rust
let pd = directories::ProjectDirs::from("", "", "AgentMindStudio").unwrap();
println!("{:?}\n{:?}\n{:?}", pd.data_local_dir(), pd.data_dir(), pd.config_local_dir());
```

Record the three paths. Pass: `data_local_dir()` starts with the value of `%LOCALAPPDATA%` and `data_dir()` starts with `%APPDATA%` (so the first is the non-roaming one). Decide whether the extra `data` level stays. Portable marker test: create a read-only directory (`attrib +r` on the scratch folder is not a reliable permission model; use `icacls <dir> /deny %USERNAME%:(W)` on a scratch directory only, and restore with `/remove:d`) and check that `main`'s logic falls back or fails with a stable code. A guard test asserts no component resolves a path outside the test `TempDir`.

## H7 Snapshot format proof

1. Create a source tree in the scratch root: one config-like file (CRLF line endings, BOM, trailing newline absent), one with a long path, one 0-byte file, one 50 MiB file, one skill-like folder (50 files, 3 levels) containing a junction to `outside` and a symlink if privileges allow.
2. Snapshot via the SPK-3 `BoundedRoot` implementation: copy, fsync, re-read hash, write `manifest.json` last, insert rows.
3. Restore into a fresh scratch location and via atomic replace onto a modified original; compare every file by SHA-256 and by `fc /b`; junction entries are recorded as kind `link` and not followed (assert nothing under `outside` appears in the snapshot).
4. Fault injection: stop after copying but before the manifest (orphan detected, not restored); corrupt one byte in an entry file (restore refuses, `snapshot_corrupt`); swap the manifest target token (restore refuses, wrong target).
5. `icacls <scratch>\snapshots` and record the inherited ACL entries; compare with `icacls $env:LOCALAPPDATA` to see who else could read. Pass criterion for the MVP: no entry for `Everyone`, `Users` or `Authenticated Users` with read access on the real AMS root (check only the equivalent real folder's ACL read-only after the product exists; here use the scratch folder under `%TEMP%`, which has the same default per-user ACL pattern).

## H8 Snapshot size

For the folders measured in SPK-3 P10 (10,000 and 100,000 files), snapshot time and bytes with plain copies; report the arithmetic "operations kept times affected bytes" for the proposal in the README (newest 50 operations or 90 days) so the owner can accept or change the numbers.

## H9 Time

Round-trip 1,000 random epoch-millisecond values through `OffsetDateTime::from_unix_timestamp_nanos` and the `INTEGER` column. `OffsetDateTime::now_local()` and `UtcOffset::current_local_offset()` on the reference host: record whether they return a value or an error when called from a non-main thread, and across a DST date if the reference host zone has one (change nothing on the system; compute with a fixed historic instant and that zone's current rules). If the local offset is unreliable, display times as UTC with an offset label or switch to `jiff` and repeat.

## H10 Identifiers

Generate 1,000,000 UUID v7 values through one `ContextV7`: assert strictly increasing order within the process, uniqueness, and the version and variant bits. Simulate a clock step back (use the explicit timestamp constructor, not the system clock) and record that `seq`, not the identifier, is the order. Round-trip a UUID as a 16-byte `BLOB` through `rusqlite` with and without the `uuid` feature. Generate a UUID v5 from a fixed namespace and a path token and assert it is stable across runs.

## H8 addendum: the 100,000-file run (2026-12-16)

Run `tests/h8_100k.rs` (ignored by default): generate 100,000 files with the SPK-3 P10 generator (about 1 GiB, depth 6), create the snapshot, record the entries in `snapshot_entry` in one transaction, restore into an empty folder with the full verification, and print time, size, CPU and peak working set. The first run found a restore ordering bug for more than 9,999 entries (see `results.md` H8); the restore now orders the index rows by the numeric part of the entry key.

## H11 Content-reference half of the deletion guard

Step 3 (`steps/0003_content_reference.sql`) adds `installed_content`, `binding` and `content_reference` (both foreign keys `ON DELETE RESTRICT`) and the trigger `installed_content_retained`. Run `tests/h11_content_guard.rs`. Pass: content with one or more references cannot be deleted; a binding that holds a reference cannot be deleted; deleting the references first makes both deletable; the content trigger also holds with `foreign_keys` off (the binding side then needs `PRAGMA foreign_key_check`); a populated database written by the first two steps is upgraded by step 3 without loss; a changed step 3 text is refused by the checksum.

## H12 Settings in the database

Run `tests/h12_settings.rs` against `src/settings.rs`. Pass: declared defaults before any write; values of every kind round trip across close and reopen; invalid values (enum member outside the set, kind mismatch, drive-letter path, URL with credentials, parent segment, `@`, empty path token, unknown key) are refused and leave no row; the `CHECK` on `kind` refuses other kinds in direct SQL; an uncommitted transaction leaves the old values; a second WAL connection reads the committed value.

## Cleanup

```powershell
Remove-Item -Recurse -Force $env:AMS_SPIKE_ROOT   # junctions removed first with `cmd /c rmdir`
```

## Results template

| Proof | Date | Machine and Windows build | rustc and crate versions | Outcome | Evidence file |
|---|---|---|---|---|---|
| H1 | | | | | |
| H2 | | | | | |
| H3 | | | | | |
| H4 | | | | | |
| H5 | | | | | |
| H6 | | | | | |
| H7 | | | | | |
| H8 | | | | | |
| H9 | | | | | |
| H10 | | | | | |
