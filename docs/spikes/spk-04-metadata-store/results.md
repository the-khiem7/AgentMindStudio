# SPK-4 hands-on results (metadata store, snapshots, layout, hashes, identifiers, time)

Date of the runs: 2026-12-15 (H1 to H10) and 2026-12-16 (H8 at 100,000 files, H11, H12). Non-elevated. Scratch directories under `%TEMP%` only; the real AMS data root was never touched (INV-37).

## Environment

| Item | Value |
|---|---|
| Host | The reference host: Windows 11 Pro 23H2 (build 22631) x64, 8-core AMD Ryzen 7 6800H laptop CPU (16 logical processors), integrated AMD Radeon GPU, 24 GB RAM. Time zone of the host: UTC+07:00 without daylight saving. |
| Toolchain | rustc 1.100.1 (20ddd0171 2026-11-25), cargo 1.100.1, `stable-x86_64-pc-windows-msvc`, MSVC 1944 |
| Code | `spikes/platform-store/crates/metadata-store/` (library with the runner, the snapshot module and metrics helpers; tests `h1_h2_runner`, `h3_hash`, `h4_wal`, `h5_state`, `h6_layout`, `h7_snapshot`, `h9_h10_time_ids`, and from 2026-12-16 `h8_100k`, `h11_content_guard`, `h12_settings`; binary `inserter`). Step files: `steps/0001_core.sql`, `steps/0002_note_count.sql`, `steps/0003_content_reference.sql`; library modules `snapshot`, `metrics`, `settings`. |
| Crates actually used | `rusqlite` 0.44.0 (`bundled`, `backup`, `uuid`; bundles SQLite 3.55.0), `sha2` 0.11.3, `blake3` 1.8.9 (`rayon`), `uuid` 1.29.3 (`v7`, `v5`), `time` 0.3.55 (`formatting`, `local-offset`, `macros`), `directories` 6.0.0, `tempfile` 3.27.0, `serde_json` 1.0.157, `cap-std` 4.0.3, `windows` 0.101.0 (metrics only), `hex` 0.4.3 |

Command (from `spikes/platform-store/`): `cargo test --release -p metadata-store --test <file> -- --nocapture --test-threads=1`; `h3_hash` is ignored by default and runs with `-- --ignored`. All non-ignored tests passed in one run.

## Results table

| Proof | Outcome | Key evidence |
|---|---|---|
| H1 bundled SQLite build | **pass** | SQLite 3.55.0, STRICT and WAL work, clean build 66.7 s, MSVC found without extra environment |
| H2 runner suite | **pass** | 11 checks, open plus two steps in 34 to 43 ms, reopen 1.4 to 1.8 ms |
| H3 hashing | **pass** (budget comparison partial) | SHA-256 800 to 1,000 MiB/s, BLAKE3 1,500 to 1,600 MiB/s (2,181 with rayon), digests equal to the OS tool |
| H4 WAL and busy | **pass** | 200 kills, 0 integrity failures; busy after 687 ms for a 500 ms timeout; FULL costs 0.58 ms against 0.03 ms |
| H5 state machine | **pass** | 18 of 18 allowed, 92 of 92 invalid rejected, 4 of 4 classified |
| H6 app-data layout | **pass** | `data_local_dir()` is below `%LOCALAPPDATA%`, `data_dir()` below `%APPDATA%` |
| H7 snapshot format | **pass** | 54 files restored byte-exact, 2 links not followed, 4 fault injections refused, ACL has no broad group |
| H8 snapshot size | **pass** (100,000 files measured on 2026-12-16) | 10,000 files: 59.8 s, 5.98 ms per file; 100,000 files (1.00 GiB): 236 to 340 s to snapshot, 281 s to restore, 22.1 MiB manifest; found and fixed a restore ordering bug above 9,999 entries |
| H11 content-reference guard | **pass** | step 3 `content_reference`: content with a reference cannot be deleted (trigger and foreign key), release order enforced, upgrade of a populated database keeps its data |
| H12 settings in the database | **pass** | typed API over `setting`: defaults, round trip across reopen, 7 invalid values refused, rollback, WAL second connection |
| H9 time | **partial** | millisecond round trip pass; local offset works on any thread; daylight saving untestable on this host |
| H10 identifiers | **pass** | 1,000,000 v7 ids strictly increasing and unique; v5 stable |

## H1 Bundled SQLite build

- `rusqlite::version()` and `SELECT sqlite_version()` both return **3.55.0** (the README expectation was 3.55.0).
- `PRAGMA compile_options` lists 51 entries, including `COMPILER=msvc-1944`, `THREADSAFE=1`, `DEFAULT_FOREIGN_KEYS`, `DEFAULT_SYNCHRONOUS=2`, `DEFAULT_WAL_AUTOCHECKPOINT=1000`, `ENABLE_LOAD_EXTENSION`, `DEFAULT_PAGE_SIZE=4096`, `MAX_VARIABLE_NUMBER=32766`, `ENABLE_FTS5`, `ENABLE_RTREE`. The bundled build turns foreign keys on by default; the connection factory still sets them explicitly.
- A `STRICT` table is accepted; inserting `'abc'` into an `INTEGER` column fails with `cannot store TEXT value in INTEGER column t.a`.
- `pragma_update_and_check(None, "journal_mode", "WAL", |r| r.get(0))` returns `wal`. This is the call form that works in rusqlite 0.44.0 for a pragma that returns a row.
- Clean release build of a crate that depends only on `rusqlite` 0.44.0 (`bundled`, `backup`, `uuid`) in an empty target directory: 66.7 s, executable 1.8 MB. The `cc` crate found the MSVC compiler without a developer prompt (`VSINSTALLDIR` and `INCLUDE` were not set in the shell).

## H2 Runner suite (TST-47, TST-52)

The runner is `open_and_prepare` in `src/lib.rs`. It differs from the sketch in two ways: checks that need no write (application id, `quick_check`, applied step checksums, newer-than-product) run before any pragma that writes, so a refused file is never modified; and the application id is set only on a database with no tables.

| # | Check | Result |
|---|---|---|
| 1 | clean create | 2 steps applied, rows equal `STEPS` by name and SHA-256, open plus applying both steps 33.9 ms and 43.4 ms in two runs |
| 2 | idempotent reopen | zero changes, row set equal, 1.4 ms and 1.8 ms |
| 3 | checksum mismatch (altered text for step 1) | `SchemaChecksumMismatch(1)`; hash of the db, `-wal` and `-shm` files identical before and after |
| 3b | line endings | the committed step file has CRLF on this checkout; the checksum is computed over the text with `\r\n` normalized to `\n`, and a CRLF copy and an LF copy give the same checksum |
| 4 | database has step 2, product knows step 1 | `SchemaNewerThanProduct` |
| 5 | step 2 contains invalid SQL after a valid `CREATE TABLE` and `INSERT` | `StepFailed(2)`; step 1 row kept; 0 objects of the failed step in `sqlite_master` |
| 6 | transaction dropped without commit | 0 rows |
| 7 | close and reopen | committed row present |
| 8a | 4 KiB of pseudo-random bytes as `ams.db` | `NotADatabase`; file untouched (hash equal) |
| 8b | real database truncated from 122,880 to 61,540 bytes | `Corrupt`; file untouched; AMS does not repair |
| 9a | other database with `application_id` 0x1234 | `ForeignDatabase`; untouched |
| 9b | other database with application id 0 and one table | `ForeignDatabase` |
| 10 | foreign keys, strict typing, pragmas | `foreign_keys` 1, `trusted_schema` 0, `synchronous` 2 (FULL), `busy_timeout` 5000; missing parent: `FOREIGN KEY constraint failed`; `'abc'` into `INTEGER`: rejected |
| 11 | deny-list scan of 7 tables (words `password`, `token`, `secret`, `header`, `env`, `content`, `bytes`, `value`, `credential`, `key_material` split on `_`) | 0 unexpected hits; two reviewed exceptions: `snapshot_entry.target_token` (a path token) and `setting.value` (the `kind` column restricts values to `bool`, `int`, `enum`, `path_token`) |

## H3 Hashing (1 GiB pseudo-random file, release build, warm file cache)

| Algorithm and buffer | Throughput | Wall | CPU time | Peak working set |
|---|---|---|---|---|
| SHA-256, 64 KiB | 1,000 MiB/s | 1.02 s | 0.59 s | 5 MiB |
| SHA-256, 1 MiB | 796 MiB/s | 1.29 s | 0.69 s | 5 MiB |
| SHA-256, 8 MiB | 903 MiB/s | 1.13 s | 0.86 s | 12 MiB |
| BLAKE3 one thread, 64 KiB | 1,622 MiB/s | 0.63 s | 0.41 s | 12 MiB |
| BLAKE3 one thread, 1 MiB | 1,609 MiB/s | 0.64 s | 0.41 s | 12 MiB |
| BLAKE3 one thread, 8 MiB | 1,499 MiB/s | 0.68 s | 0.44 s | 12 MiB |
| BLAKE3 `update_rayon`, 64 MiB chunks | 2,181 MiB/s | 0.47 s | 0.78 s | 69 MiB |

- The SHA-256 digest of the 1 GiB file equals the one from `certutil -hashfile SHA256`. `Get-FileHash` was not found in the Windows PowerShell process that the test launched (the cmdlet exists in an interactive shell), so `certutil`, an independent OS implementation, was the verifier.
- Cancel after 100 ms: the hasher stopped 62 microseconds (64 KiB buffer), 620 microseconds (1 MiB) and 66.7 ms (8 MiB) after the flag was set. All meet the 250 ms target; the 8 MiB buffer is the only one where the latency is visible.
- Folder of 100,000 small files (shared with SPK-3 P10): read plus SHA-256 84 MiB/s and read plus BLAKE3 190 MiB/s with a 1 MiB buffer, dominated by opening each file. The pass criterion "within the NFR-2 scan budget the owner sets" cannot be decided because that budget is not set; for reference a 100,000-file, 1 GiB folder was read and hashed with SHA-256 in 12.2 s on a warm cache.
- BLAKE3 is about 1.6 times faster than SHA-256 on this CPU, not an order of magnitude; the build of `blake3` needed no extra tools.

## H4 WAL and busy handling

| # | Check | Result |
|---|---|---|
| 1 | reader B while A holds an uncommitted `BEGIN IMMEDIATE` insert | B sees the pre-write view (count 1) in 0.67 ms |
| 2 | B `BEGIN IMMEDIATE` with `busy_timeout` 500 ms | `SQLITE_BUSY` mapped to `Busy` after 687 ms (the retry back-off overshoots the timeout) |
| 3 | child inserts 3 rows per transaction in a loop, killed at a random moment (5 to 125 ms after start), 200 iterations in 96 s | integrity_check failures 0; row count decreased 0 times; partial transactions (rows not a multiple of 3, or gaps) 0; reopen failures 0; 36,318 rows at the end; slowest reopen 210 ms |
| 4a | 102,400 rows of 1 KiB (100 MiB) in one transaction | 15.7 s; after commit: db 133 MiB, WAL 134 MiB |
| 4b | `PRAGMA wal_checkpoint(TRUNCATE)` | `(busy 0, log 0, checkpointed 0)` (the commit's automatic checkpoint had already run); WAL file 0 bytes afterwards |
| 4c | 20,000 single-row autocommit inserts of 1 KiB with `synchronous=FULL` | 28.2 s (1.41 ms each); largest sampled WAL 3 MiB (the automatic checkpoint at 1,000 pages keeps it small) |
| 5 | 1,000 single-row transactions | FULL: total 682 ms, median 0.577 ms, p95 0.977 ms, max 17.0 ms. NORMAL: total 65 ms, median 0.030 ms, p95 0.085 ms, max 19.6 ms |

The cost of FULL is about 0.55 ms per commit on this host, which is negligible for a journal that AMS writes a few times per operation.

## H5 State machine

- The 11 by 11 grid (121 ordered pairs): all 18 allowed transitions succeed; the 11 same-state updates are accepted as no-ops (the guard fires only when the state changes); 92 other pairs raise `invalid_operation_transition`; 0 unexpected results. Outgoing attempts from the four terminal states (`succeeded`, `failed`, `recovered`, `partial_recovery`): 40 of 40 rejected.
- Startup classification over one operation per state: 4 rows changed (those in `snapshotting`, `applying`, `verifying`, `recovering`), each with `reason_code` `process_interrupted`; 5 operations are now in `recovery_required` (one pre-existing); the other 6 states are untouched.
- Deletion guard: deleting a snapshot that has entries, or an operation that has a snapshot, fails with `FOREIGN KEY constraint failed`; deleting children first works. The "content reference" half of the check is not covered because no `content_reference` table exists in the first step.

## H6 App-data layout

`ProjectDirs::from("", "", "AgentMindStudio")` on Windows (paths printed with the environment prefixes replaced by placeholders):

| Call | Path |
|---|---|
| `data_local_dir()` | `%LOCALAPPDATA%\AgentMindStudio\data` |
| `data_dir()` | `%APPDATA%\AgentMindStudio\data` |
| `config_local_dir()` | `%LOCALAPPDATA%\AgentMindStudio\config` |
| `config_dir()` | `%APPDATA%\AgentMindStudio\config` |
| `cache_dir()` | `%LOCALAPPDATA%\AgentMindStudio\cache` |
| `state_dir()`, `runtime_dir()` | `None` |

Pass condition held: `data_local_dir()` starts with `%LOCALAPPDATA%`, `data_dir()` with `%APPDATA%` (roaming), and the first is not below the second. The extra `data` level is added by the library; the layout in the README therefore becomes `%LOCALAPPDATA%\AgentMindStudio\data\ams.db`, with `logs` and `diagnostics` as siblings built from the parent of `data_local_dir()`, or the root `AppPaths` takes the parent explicitly. Portable marker: with `ams.portable` beside the executable and a writable folder, the layout is portable (root `data` below the executable folder); with the marker and a folder where the user was denied add-file and add-subdirectory (`icacls /deny`, applied to a scratch directory only and removed afterwards), `AppPaths::resolve` returns the stable code `PortableDirNotWritable` instead of falling back silently. A guard test shows that `db`, `snapshots` and `logs` built from an injected root all start with the test `TempDir`.

## H7 Snapshot format

Source tree (scratch): `config.toml` (UTF-8 BOM, CRLF, no trailing newline), a 0-byte file, a 50 MiB file, a file at a 390-character path, a skill-like folder (50 files, 3 levels) containing a junction and a directory symlink to `outside\`, whose `secret.txt` holds a sentinel. Snapshot created through a cap-std `Dir` (SPK-3 `ReadRoot` walk), copy and `sync_all`, re-read hash, `manifest.json` written last through a temp file and a no-clobber move, rows inserted in one `BEGIN IMMEDIATE` transaction.

| # | Check | Result |
|---|---|---|
| 2 | snapshot | 54 file entries (50 MiB), 2 link entries not followed, 0.2 to 0.33 s; nothing from `outside\` in entries or files; entry files read-only after the manifest is written |
| 3a | restore into a fresh location | 54 files in 0.24 s; every file equal by SHA-256 (54 of 54); equal by `fc /b` for 53 of 54; the exception is the 390-character path, which the `fc` tool itself cannot open (a limit of the external tool, SHA-256 was equal); links not restored |
| 3b | restore onto the modified originals (one file changed, one config replaced, one deleted) with `ReplaceFileW` or the no-clobber move | 54 files in 0.93 to 1.47 s; equal to the snapshot by SHA-256 (54 of 54), by `fc /b` for 53 of 54 |
| 4a | copy finished, no manifest (simulated stop) | the orphan scan finds 1 directory; restore returns `Incomplete`; the destination is not created |
| 4b | one byte of `e0001.bin` flipped | restore returns `Corrupt("e0001")` before touching any target; target bytes unchanged |
| 4c | restore asked for another target token | `WrongTarget` |
| 4d | target token swapped inside `manifest.json` | `WrongTarget` |
| 5 | ACL of `snapshots\` | entries are all inherited from the scratch parent: the current user, SYSTEM and Administrators with full control, plus several other principals with modify (a sandbox-users group and per-SID entries present on the reference host); no `Everyone`, `Users` or `Authenticated Users` entry. The listing of the per-user local data folder (read-only listing of that folder's ACL, no content read) has the same pattern with read-and-execute for other principals and no broad group. |

Finding: the long-path restore needed verbatim paths in the `ReplaceFileW` and move calls; with a plain 390-character path `ReplaceFileW` has no long-path support unless the process manifest declares it. `Snapshot` code therefore passes `\\?\` paths with `\` separators (a `/` in a verbatim path is invalid).

## H8 Snapshot size and time

Two fixtures. The first run (2026-12-15) used 10,000 files (102.3 MiB, depth 6, the SPK-3 P10 generator). The 100,000-file run was made on 2026-12-16 with the same generator: 100,000 files, 1026.2 MiB (1.00 GiB), depth 6, generated in 104.3 s. Test: `tests/h8_100k.rs`, ignored by default; command `cargo test --release -p metadata-store --test h8_100k -- --ignored --nocapture --test-threads=1`.

| Measurement | 10,000 files | 100,000 files (measured) |
|---|---|---|
| Plain-copy snapshot (copy, `sync_all`, re-read hash, manifest) | 59.8 s = 5.98 ms per file, 1.7 MiB/s | run 1: 340.2 s (5.7 min), 3.40 ms per file, 3.0 MiB/s, process CPU 82 s. Run 2 (after the restore fix below): 235.7 s (3.9 min), 2.36 ms per file, 4.4 MiB/s, process CPU 63 s. Peak working set 235 MiB in both |
| `manifest.json` | not recorded | 22.1 MiB for 100,000 entries |
| Recording the entries in `snapshot_entry` (one transaction) | not recorded | 1.5 s (run 1), 2.4 s (run 2); database plus WAL 28.0 MiB |
| Verified restore into an empty folder (manifest and index cross-check, every entry hash, copy, re-hash) | not run | 281.0 s (4.7 min), 100,000 files |
| Linear extrapolation made on 2026-12-15 | about 598 s and 1.0 GiB | measured 236 to 340 s and 1.00 GiB: the per-file cost was 0.39 to 0.57 times that of the 10,000-file run (page cache and other builds on the host change the number from run to run); the size estimate held |
| Retention arithmetic for "newest 50 operations or 90 days" | 50 snapshots of a 10,000-file skill folder (102 MiB each): 5.0 GiB | 50 snapshots of a 100,000-file folder (1.00 GiB each): 50 GiB; configuration files, 10 files of 64 KiB per operation: 31 MiB for 50 operations |

Finding from the 100,000-file run. Run 1 created the snapshot and recorded the index, then failed in `restore` with `IndexMismatch`. Cause: the entry keys are `e0001`, `e0002` and so on and the restore read the index rows `ORDER BY entry_key` as text, while the manifest lists them in creation order; from the 10,000th entry on the keys have five or six digits (`e10000`, `e100000`) and text order differs from creation order. The 54-file restore of H7 could not show it. Fix applied in `snapshot.rs`: `ORDER BY CAST(substr(entry_key, 2) AS INTEGER)`. Recommendation for the production schema: store the creation order as an integer column (`ordinal`) in `snapshot_entry` instead of deriving it from the key text, or use fixed-width keys wide enough for the entry limit. After the fix run 2 restored all 100,000 files with every hash equal.

For the product owner: the configuration case costs megabytes; a skill folder of 100,000 files costs about 4 to 6 minutes per snapshot (the per-file `sync_all` and the re-read dominate), 1 GiB per snapshot and 50 GiB at 50 retained operations, plus about 5 minutes to restore. Options not measured: one `FlushFileBuffers` pass after all copies, hard links or deduplication.
## H9 Time

| # | Check | Result |
|---|---|---|
| 1 | 1,000 random instants between 1970 and 2200 through `OffsetDateTime::from_unix_timestamp_nanos` and an `INTEGER` column | 1,000 identical |
| 2 | `UtcOffset::current_local_offset()` and `OffsetDateTime::now_local()` | `Ok(+07:00:00)` on the test harness thread and on a freshly spawned thread; 8 threads calling `now_local()` 1,000 times each returned a value 8,000 of 8,000 times (no `IndeterminateOffset` error on Windows) |
| 3 | offset in force at 2023-01-15T12:00Z and 2023-07-15T12:00Z | `+07:00:00` for both; the reference host's zone has no daylight saving, so a daylight-saving transition **could not be tested** |
| 5 | display | `2027-01-15T08:00:00Z` for 1,800,000,000,000 ms (UTC with an explicit offset label) |

The daylight-saving sub-claim is unconfirmed. `jiff` was not tried because the local offset was reliable.

## H10 Identifiers

| # | Check | Result |
|---|---|---|
| 1 | 1,000,000 UUID v7 through one `ContextV7` | 0.62 s; strictly increasing, all unique, version nibble 7 and variant bits `10` correct |
| 2 | clock stepped back 1,000 s with `Timestamp::from_unix` on the same `ContextV7` | the second id carries the first id's timestamp (the context clamps), so it still sorts after the first within the process |
| 2b | without a shared context, an id made later with an earlier timestamp | sorts before the earlier-created id: across restarts or contexts the identifier is not an order authority; `seq` stays the order |
| 3 | UUID as 16-byte `BLOB` | with the rusqlite `uuid` feature (`ToSql` and `FromSql` on `Uuid`) equal, stored length 16; without the feature (`as_bytes().to_vec()` and `Uuid::from_slice`) equal |
| 4 | UUID v5 from a fixed namespace and the token `token:src-root/skill/a0` | `5f75f4d2-2f8c-5ace-b1a3-9e6e787c3744`, identical across two test runs and compiled in as an assertion |

## H11 Content-reference half of the deletion guard (TST-52, INV-28)

New step `steps/0003_content_reference.sql` (run by the same runner, so its SHA-256 is stored): tables `installed_content` (id, fingerprint of 32 bytes, kind, created_at), `binding` (id, `target_token`, created_at) and `content_reference` (`installed_id` to `installed_content(id)` and `binding_id` to `binding(id)`, both `ON DELETE RESTRICT`, primary key over the pair), plus a trigger `installed_content_retained` that aborts a delete of content that still has a reference. Test: `tests/h11_content_guard.rs`, command `cargo test --release -p metadata-store --test h11_content_guard -- --nocapture --test-threads=1`. The column names avoid the deny-list words (`installed_id` instead of `content_id`); `binding.target_token` joined `snapshot_entry.target_token` in the reviewed exceptions of the H2 deny-list scan (a path token).

| Check | Result |
|---|---|
| H11.1 delete content that two bindings retain | refused: `content_retained`; content 1 row and references 2 rows remain |
| H11.2 delete a binding that holds a reference | refused: `FOREIGN KEY constraint failed` |
| H11.3 one of two references released, delete content | still refused: `content_retained` |
| H11.4 all references released, delete content, then the bindings | deleted; 0 rows left |
| H11.5 reference to missing content and binding | refused: `FOREIGN KEY constraint failed` |
| H11.6 `foreign_keys` OFF on the connection | content delete still refused (the trigger); a binding with a reference is then deletable and `PRAGMA foreign_key_check` reports 1 violation row |
| H11.7 a connection prepared by `configure` | `foreign_keys` = 1 |
| H11.8 both halves together | deleting a snapshot that has entries and an operation that has a snapshot: `FOREIGN KEY constraint failed`; deleting referenced content: `content_retained` |
| H11.9 upgrade of a populated two-step database by step 3 | steps `1:core`, `2:note_count`, `3:content_reference` recorded; the setting, the operation row and the note row survive |
| H11.10 step 3 text changed after it was applied | `SchemaChecksumMismatch(3)` |

Limit: the binding half of the guard depends on `foreign_keys` being on; every connection must go through `configure`, and `foreign_key_check` is the detector.

## H12 Settings stored in the database (AMS-Q31)

Code: `src/settings.rs` (typed API over the existing `setting` table: key, kind in `bool`, `int`, `enum`, `path_token`, text value) and `tests/h12_settings.rs`; command `cargo test --release -p metadata-store --test h12_settings -- --nocapture --test-threads=1`. Five settings are declared with defaults (`ui.theme` enum, `scan.max_depth` int, `scan.follow_junctions` bool, `snapshots.keep_operations` int, `paths.custom_root` path token).

| Check | Result |
|---|---|
| H12.1 defaults before any write | `ui.theme` system, `scan.max_depth` 8, `scan.follow_junctions` false, `snapshots.keep_operations` 50, `paths.custom_root` empty |
| H12.2 write four values, update one, close, reopen | all four values read back (`light`, 12, true, `token:extra-skills/team one`); 4 rows, the update replaced the first value |
| H12.3 invalid values | 7 refused by the typed API (enum member outside the set, kind mismatch, a drive-letter path, a URL with credentials, a `..` segment, a path with `@`, an empty path token); an unknown key (`api.token`) is refused with `UnknownKey`; no row is written |
| H12.4 direct SQL | kind `secret` and kind `string` rejected by the `CHECK`; a BLOB in the STRICT TEXT column rejected |
| H12.5 limit | direct SQL can still store any text under an allowed kind; the typed API and the deny-list review are the controls |
| H12.6 transaction not committed | both changed settings keep their previous values |
| H12.7 stored kind differs from the declared kind | the default is used |
| H12.8 second connection (WAL) | reads the committed value |

Settings that are needed before the database opens (the data root and the portable marker) stay outside the database, as the recommendation says; they were not part of this proof.
## Procedure corrections made while running

- `hex = "0.4"` is declared but the tests use a local hex helper (`sha2` 0.11 digests do not implement `LowerHex`).
- `PRAGMA journal_mode=WAL` uses `pragma_update_and_check`; the application id check and `quick_check` run before it so that a refused file is not modified.
- H3: `Get-FileHash` could not be invoked from the test process; `certutil -hashfile` was used for the digest comparison.
- H4 step 3 inserts 3 rows per transaction so that a partial commit is detectable as a count that is not a multiple of 3.
- H7: `fc /b` cannot open paths over `MAX_PATH`, so SHA-256 is the comparison of record for the long-path file.
- `blake3` is enabled with the `rayon` feature for the multithreaded measurement only.
- The `time` crate needs no `rusqlite` feature because values are stored as `i64`.

## Recommendation status (AMS-Q)

| AMS-Q | Status | Evidence and change |
|---|---|---|
| AMS-Q28 engine and driver | **confirmed by proof H1** | `rusqlite` 0.44.0 `bundled`, SQLite 3.55.0, STRICT and WAL work, builds with MSVC alone |
| AMS-Q28 schema steps | **confirmed by proof H2** | own runner with SHA-256 per step stops on mismatch and on a newer database, rolls a failing step back completely, refuses malformed and foreign files without touching them. Change: do the read-only checks before the pragma that switches to WAL; normalize line endings before hashing |
| AMS-Q28 pragmas | **confirmed by proof H2, H4** | WAL, FULL, `foreign_keys`, `busy_timeout` 5000, `trusted_schema` OFF, STRICT; 200 forced kills left 0 damaged databases; FULL costs about 0.55 ms per commit. `application_id` set on a fresh database. "One writer connection" was exercised only in the H4 busy test |
| AMS-Q29 snapshot format | **confirmed by proof H7** | per-operation directory, opaque names, manifest last, hash verification, orphan detection and refusal on corrupt entries and wrong targets, links recorded not followed. Change: verbatim paths for long targets; per-file `sync_all` is the dominant cost (H8) |
| AMS-Q29 retention | **unconfirmed** (owner decision) | H8 gives the arithmetic: 31 MiB for configuration files, about 5 GiB (10,000-file folder) or 50 GiB (100,000-file folder, measured size 1.00 GiB per snapshot) for 50 retained operations; time per snapshot of the 100,000-file folder 4 to 6 minutes |
| AMS-Q29 snapshot format | addition | the 100,000-file run found that `restore` must not order entries by the key text; store an integer `ordinal` (fixed in the proof code by ordering on the numeric part of the key) |
| AMS-Q28 content-reference guard | **confirmed by proof H11** | `content_reference` with `ON DELETE RESTRICT` on both sides plus a delete trigger on `installed_content`; the binding side needs `foreign_keys` on for every connection |
| AMS-Q31 layout | **confirmed by proof H6**, with one change | `data_local_dir()` is local and `data_dir()` roaming as documented; the library adds a `data` level, so the root must be taken from the parent of `data_local_dir()` or the layout names adjusted. A non-writable portable folder fails with a stable code. Settings in the database: **confirmed by proof H12** (typed API over `setting`, validation per kind, reopen, rollback); the values needed before the database opens (data root, portable marker) stay outside it and were not part of H12 |
| AMS-Q32 hash | **confirmed by proof H3** | SHA-256 runs at 0.8 to 1.0 GiB/s here and matches the OS tool; BLAKE3 is 1.6 times faster; no measured need for BLAKE3 yet. The comparison with the NFR-2 scan budget is unconfirmed because the budget is not set |
| AMS-Q32 identifiers | **confirmed by proof H10** | v7 through `ContextV7` is strictly increasing and unique over 1,000,000 ids; `seq` must stay the order authority (H10.2b); v5 is stable |
| AMS-Q32 time | **confirmed by proof H9** for storage and the local offset; daylight-saving display **unconfirmed** | `time` 0.3.55 returns the local offset on any thread on Windows |

## Gate GT-05: proposed exit evidence

| Evidence item | Holds | Missing |
|---|---|---|
| 1. TST-47 and TST-52 as automated tests against the chosen runner, non-elevated, with crate and SQLite versions | **yes** | none (H2, H5; versions above) |
| 2. Closed decisions for AMS-Q28, AMS-Q29 (format), AMS-Q31, AMS-Q32 and the owner's retention numbers | no | decision records are written by the folding step; retention numbers need the owner |
| 3. ER diagram and first step file with its recorded SHA-256 | partly | `steps/0001_core.sql` and `0002_note_count.sql` exist and their checksums are stored by the runner; the ER diagram belongs to the folding step |
| 4. H1 to H12 result table | **yes** | the daylight-saving part of H9 (the reference host zone has none) |
| 5. Deny-list check that no column holds a credential value or snapshot content | **yes** | the review of the exceptions (`snapshot_entry.target_token`, `binding.target_token`, `setting.value`) |
| 6. Content-reference half of the deletion guard (TST-52) | **yes** | H11 |
| 7. Snapshot of a 100,000-file folder measured | **yes** | H8; the retention numbers still need the owner |
