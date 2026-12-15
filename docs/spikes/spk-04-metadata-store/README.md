# SPK-4 - Metadata store, schema steps, snapshot format, app-data layout, hashes, identifiers, time (desk research)

Status: research complete and hands-on proofs H1 to H12 run on 2026-12-15 and 2026-12-16 on the reference host (Windows 11 Pro 23H2 (build 22631) x64, 8-core AMD Ryzen 7 6800H laptop CPU, integrated AMD Radeon GPU, 24 GB RAM) with rustc 1.100.1 and bundled SQLite 3.55.0: 11 pass, 1 partial (H9, the reference host's time zone has no daylight saving). On 2026-12-16 H8 was measured at 100,000 files (1.00 GiB, snapshot 236 to 340 s, restore 281 s), the content-reference half of the deletion guard was proven (H11) and settings in the database were proven (H12). Results, numbers and per-recommendation status are in `results.md`; the proof code is in `spikes/platform-store/`. Where a proof contradicts a statement below, the recommendation table in section 11 and `results.md` take precedence. Tags: **documented**, **source-read**, **inference** as in SPK-3. Date of research: 2026-12-15. Crate versions are the crates.io `max_stable_version` on that date.

Companion files: `proof-procedure.md` (schema sketch, runner sketch and proofs H1 to H12) and `results.md` (results of the runs).

## 1. Questions answered

| Id | Question | Section |
|---|---|---|
| AMS-Q28 | Storage engine, driver, schema upgrade tool, schema design | 3, 4, 5 |
| AMS-Q29 | Snapshot format, layout and retention numbers | 6 |
| AMS-Q31 | App-data layout, own settings, test isolation | 7 |
| AMS-Q32 | Hash algorithm, identifiers, time types | 8, 9, 10 |

Gates served: GT-05 (TST-47 and TST-52) and TST-S2. Fixed rules (not reopened here): AMS-D7 (metadata store plus filesystem snapshots), AMS-D19 (store integrity), INV-31 (no raw credential or snapshot-content column; ordered, checksummed, transactional schema steps; startup stops on checksum mismatch), INV-32 (snapshot root owned by AMS, opaque index, restrictive permissions where supported, verified restore), INV-35 (journal before writes), INV-37 (tests never touch real roots).

Vocabulary: this document says "schema step" for what database tools usually call a schema upgrade, to match the pack.

## 2. Requirements the choices must meet

| Requirement | Source |
|---|---|
| Local single-user store, one AMS process normally, a second instance possible | pack |
| Every schema step has a checksum; startup stops when an applied step's checksum differs from the product's | INV-31 |
| Schema steps are transactional and idempotent to re-run on a clean database | TST-47, TST-52 |
| Foreign keys on, strict typing, no credential or snapshot-content column | TST-52 |
| Valid and invalid operation transitions, interrupted-state classification at startup | TST-52, introduction section on operation states |
| A malformed database file is rejected, not repaired silently | TST-47 |
| Operation journal survives a crash between files | INV-35 |
| Hash of large skill folders is bounded and cancellable | AMS-Q32 |

## 3. Storage engine and driver (AMS-Q28, part 1)

SQLite is the engine the pack already assumes. Facts that matter:

- WAL mode: readers and writers do not block each other, but there is **one writer at a time**; all processes must be on the same host (WAL does not work on a network filesystem); a read-only WAL database needs write access to the `-shm` file or its directory (relaxed since SQLite 3.22.0); `PRAGMA synchronous=NORMAL` omits the WAL sync at commit and so can lose the most recent commits on power loss, `FULL` syncs on every commit; the WAL file must be checkpointed regularly to keep reads fast [Q1].
- STRICT tables (SQLite 3.37.0, 2021-11-27) enforce column types and make `integrity_check` verify them; allowed types are `INT`, `INTEGER`, `REAL`, `TEXT`, `BLOB`, `ANY` [Q2].
- `rusqlite` 0.44.0 bundles SQLite 3.55.0 with the `bundled` feature, requires SQLite 3.45.3 or newer when linking a system library, and its README says `bundled` "is the right choice for most programs that control their own SQLite databases" [Q3]. Bundling means the STRICT, WAL and `pragma` behaviour is the same on every machine and no system `sqlite3.dll` is needed on Windows.

| Driver | Version, MSRV, licence | Fit |
|---|---|---|
| `rusqlite` with `bundled` | 0.44.0, rust-version 1.89.0, MIT (bundles public-domain SQLite) [A1] | Synchronous, thin, direct SQL, `backup`, `limits`, `serialize`, `time`/`jiff`/`chrono`/`uuid` value features. Matches the thread-based concurrency model of SPK-3. Compiles C with the MSVC toolchain through the `cc` crate [Q3] |
| `sqlx` | 0.9.1, rust-version 1.94.0, MIT or Apache-2.0 [A1] | Async pool, compile-time query checks need a database at build time or an offline cache; larger dependency tree; async runtime assumption conflicts with the no-tokio recommendation of SPK-3 |
| `diesel` | 2.4.1, rust-version 1.88.0, MIT or Apache-2.0 [A1] | Typed query builder and its own schema step tool; heavier; for a store of this size the builder adds ceremony; AMS-Q28 offers hand-written SQL |
| `sea-orm` | not evaluated | Built on `sqlx`; adds an ORM layer the pack does not ask for |
| Flat files or another embedded engine | not evaluated | Gives up transactions across rows, which INV-35 and AMS-D19 need |

Recommendation: **SQLite through `rusqlite` 0.44.0 with `bundled`**, hand-written SQL in small repository modules behind application-layer traits (so adapters and services never see `rusqlite` types). Confidence: high. Toolchain note: the highest declared rust-version among the candidates in this spike is `rusqlite` 1.89.0 and `refinery` 1.92 [A1]; the Slint crate declares 1.95 [A1], so the toolchain floor is set by Slint, not by the store.

## 4. Schema steps with checksums (AMS-Q28, part 2)

| Option | Checksum per applied step | Startup stops on mismatch | Transactions | Notes |
|---|---|---|---|---|
| `refinery` 0.10.0 (`rusqlite` frontend) | Yes. Stored per applied step; value is a 64-bit SipHash-1-3 over name, version and SQL text, algorithm pinned explicitly for compatibility [M1] | Yes by default: "divergent" (same version, different name or checksum) and "missing" steps abort [M2] | Each step in its own transaction by default; optional single grouped transaction [M2] | Files named `V{n}__{name}`; table `refinery_schema_history`; MSRV 1.92; pulls `regex`, `walkdir`, `url`, `time` into `refinery-core` [A1]; checksum is not cryptographic |
| `rusqlite_migration`, the `user_version`-based schema step crate for `rusqlite` (version 2.9.0, MSRV 1.89, licence Apache-2.0) | **No.** It tracks only the `user_version` integer, the documentation says it is "much lighter" because there is no table; a change by another library to `user_version` makes behaviour unspecified [M3] | No | Atomic update to latest [M3] | Simple and fast, but cannot satisfy INV-31 without a separate checksum table that the crate would not know about |
| Own runner (about 150 lines) | Yes, SHA-256 (the AMS hash, see section 8) over the exact step text, in an `ams_schema_steps` table | Yes, and also "database is newer than this product" and "step gap" | `BEGIN IMMEDIATE` per step, record the step row inside the same transaction | Total control of error codes (stable, secret-free), no extra dependency, testable with a fake step list |
| `diesel` schema steps | Version only | No | Per step | Tied to Diesel |

Recommendation: **own runner** with SHA-256 checksums, steps embedded in the binary with `include_str!` from numbered `.sql` files, and a `build`-time or test-time check that the embedded list is contiguous. Reasons: INV-31 asks for a checksum and a hard stop, the pack's TST-52 asks for "a checksum mismatch stops startup", the two existing crates either lack the checksum (version-integer crate) or use a non-cryptographic 64-bit hash with a crate-defined hashing input (`refinery`), and an own runner also lets AMS refuse a database whose highest step is newer than the binary (downgrade protection), which neither crate documents. `refinery` is an acceptable second choice and is the fallback if the owner prefers a maintained crate over 150 lines of code; it would need a test proving that editing an applied step's SQL aborts startup. Confidence: medium (the rationale is firm, the cost of the own runner is small, but "own code in a safety rule" is a trade-off the owner should accept).

Runner behaviour to specify in tests (H2, H3):

1. Open, set connection pragmas (section 5), read `application_id` and `user_version` (set `application_id` to an AMS constant so a foreign SQLite file is rejected).
2. If the file is not a database or fails `PRAGMA quick_check`, return a stable code and do **not** attempt repair (TST-47 malformed file).
3. If `ams_schema_steps` is missing and the database has other objects: stop (foreign database).
4. For each applied step recorded, compare its stored SHA-256 with the embedded step's SHA-256; any difference stops startup (`schema_checksum_mismatch`).
5. If recorded steps exceed embedded steps: stop (`schema_newer_than_product`).
6. Apply pending steps in order, each inside `BEGIN IMMEDIATE ... COMMIT`, inserting the step row (number, name, checksum, applied-at epoch milliseconds, product version) in the same transaction; a failing step rolls back and the database stays at the previous step.
7. Re-run on an up-to-date database: no change (idempotence).

Before the first step that alters existing tables, take a backup of the database file (SQLite online backup, `rusqlite` feature `backup`) into the snapshot area; schema steps in this product are forward-only, and an undo path is the backup, not reverse SQL. That matches the pack's rule that rollback is restore-from-snapshot.

## 5. WAL, busy handling, pragmas, connections (AMS-Q28, part 3)

Proposed connection setup (every connection, executed by the connection factory; values are proposals until H4):

| Pragma | Value | Reason |
|---|---|---|
| `journal_mode` | `WAL` (persistent in the file) | Readers (UI queries) do not block the single writer [Q1] |
| `synchronous` | `FULL` | The operation journal must survive power loss; AMS writes rarely, so the cost is small. `NORMAL` can lose recent commits [Q1] |
| `foreign_keys` | `ON` (per connection, not persistent) | TST-52 |
| `busy_timeout` | 5000 ms | Contention is rare; a second instance or a UI read during a checkpoint waits instead of failing; 5 s matches the lock-wait proposal in SPK-3 |
| `trusted_schema` | `OFF` | The database holds data only; no triggers or views from a tampered file should run with elevated trust |
| `application_id` | AMS constant | Rejects other SQLite files |
| `wal_autocheckpoint` | default (1000 pages) | Keep WAL small [Q1] |

Connection model: one **writer connection** owned by the service thread, opened once, used with `BEGIN IMMEDIATE` for every write transaction so a lock upgrade can never produce a busy deadlock; short-lived **read connections** per query or per UI view. A second AMS instance is prevented by an instance lock file (SPK-3 section 5), because WAL needs all users on one host and the journal has one authoritative writer. Databases never live on a roaming or network path: see section 7. A read-only open of a WAL database needs the `-shm` file to be creatable [Q1]; AMS opens its own database read-write even in read-only mode, because "read-only mode" (AMS-Q41) concerns client files, not the AMS store. Everything must handle `SQLITE_BUSY` as a stable code, not an unwrap.

Schema design principles (the schema content part of AMS-Q28; the full ER diagram belongs in the pack once the owner approves):

- Every table is `STRICT` [Q2]. Identifiers are `BLOB` of 16 bytes (UUID) or `INTEGER` surrogate keys; no `ANY` columns.
- Times are `INTEGER` UTC milliseconds since the Unix epoch (section 10).
- Hashes are `BLOB` of 32 bytes with a separate small `TEXT` column naming the algorithm (`sha256`), so a second algorithm can coexist (section 8).
- No column named or typed to hold a credential value, header value, environment value or file content (INV-31). Credential bindings store presence and a category code only.
- Operation order is an explicit `seq INTEGER PRIMARY KEY` (rowid alias) in the journal tables. Never rely on sorting by identifier text for order (section 9).
- State machine enforced in the database: a small `operation_transition(from_state, to_state)` table seeded by the first step, a trigger on `operation` that aborts an update whose pair is absent, and a `CHECK` on the state column listing the pack's states. Terminal states have no outgoing rows (TST-52 "valid and invalid operation transitions").
- Startup classification (pack): a single `UPDATE` sets operations in `snapshotting`, `applying`, `verifying` or `recovering` to `recovery_required` with code `process_interrupted`, increments nothing yet; the attempt counter increments when recovery starts.
- Retained content cannot be deleted: a `content_reference` table with `ON DELETE RESTRICT` from bindings (TST-52, INV-28). Proven in H11 (step 3: `installed_content`, `binding`, `content_reference` and a delete trigger on `installed_content` that also holds when `foreign_keys` is off).

A sketch of the first step and the runner is in `proof-procedure.md`; it is a proposal to be proven, not product code.

## 6. Snapshot format, layout and retention (AMS-Q29)

Options from the pack, compared:

| Option | Byte-exact restore | Complexity | Disk | Crash behaviour | Verdict |
|---|---|---|---|---|---|
| Plain copy per operation (one directory per operation, one file per affected path, opaque file names) | Yes, trivially (copy bytes, compare hash) | Low | One copy per operation per path | A half-written copy is detected by hash and length before the record is marked ready | **Recommended for MVP** |
| Archive per operation (zip, tar) | Yes if stored uncompressed or with lossless compression; zip crate 9.9.0 MIT, rust-version 1.89 [A1] | Medium (writer, reader, central directory failure modes, entry name rules, zip-slip class issues on extraction) | Smaller with compression | One file per operation, atomic as a unit | Defer |
| Content-addressed store with deduplication | Yes | High (reference counts, garbage collection, deletion guard for INV-28) | Lowest for repeated skill folders | Partial writes recoverable by hash name | Defer until real skill-folder snapshots show size pressure (Phase 4) |
| Compression (zstd 0.14.5, BSD-3-Clause) [A1] | Lossless | Adds a C build and a format version | Smaller | Same as copy | Defer; add only with a measured need |

Recommended layout under the data directory (section 7):

```
snapshots\
  <operation-id-hex>\            one directory per operation, name is the operation UUID in hex
    manifest.json                written last, after every entry verified; lists opaque entry keys, kind (file or tree entry), byte length, hash algorithm and digest, target path token (see AMS-Q22), reparse-point note
    e0001.bin e0002.bin ...      opaque entry names; bytes exactly as read from the target
```

Rules:

1. Create the snapshot directory inside `snapshots\` using the SPK-3 `BoundedRoot`; never follow reparse points while copying a directory tree (record a reparse point as a manifest entry of kind `link`, not its target's bytes; INV-28).
2. Copy with a bounded streaming reader; compute the hash during the copy; `sync_all`; re-read and re-hash the copy; compare with the source hash taken at plan time (TST-S2 "integrity", "restore verification").
3. Only then write `manifest.json` (temporary name, `sync_all`, atomic replace) and insert the database rows (`snapshot`, `snapshot_entry`) in one transaction with the operation's transition to `applying`. A directory without a manifest, or a manifest without database rows, is an orphan found by the startup scan and handled by retention, never restored.
4. Restore: read the manifest and database rows, require both to agree on entry keys, lengths and hashes, restore through the same atomic replace, then re-hash the restored target (TST-S2 "wrong target" check: the manifest target token must equal the recorded one).
5. The `manifest.json` duplicate of the database index exists so a lost or damaged database does not strand the snapshots; the owner may prefer database-only (then delete the manifest from this layout). It contains path tokens, not content (INV-32; token rules are AMS-Q22).
6. Restrictive permissions: create `snapshots\` under the per-user local data directory (section 7). Windows user profile directories carry a DACL for the user, SYSTEM and Administrators by default (inference; check with `icacls` in H7); do not add explicit ACL calls in the MVP unless H7 shows otherwise. If an explicit ACL is wanted, set a protected DACL that grants only the current user SID on the `snapshots\` root through `SetNamedSecurityInfoW` and rely on inheritance below it.
7. Snapshots are immutable after the manifest is written: set the read-only attribute on entry files (AMS can clear it for retention deletion, which is allowed only inside the application-created snapshot root, INV-28).

Retention (needs the product owner; FR-SAFE-4 gives "count and age, never remove the last known-good"): a starting proposal for the owner to adjust is "keep the newest 50 operations and anything younger than 90 days, whichever keeps more; never remove the newest successfully verified snapshot for any path (last known-good); never remove a snapshot of an operation in `recovery_required`, `recovering` or `partial_recovery`". A size cap is an addition for the owner to consider; with plain copies the worst case is (number of operations kept) times (size of affected files), which for configuration files is small and for skill folders may not be (needs H8 numbers). The numbers are not engineering results and need the product owner. Confidence on format: medium-high; on retention numbers: low (owner decision).

## 7. App-data layout, own settings, test isolation (AMS-Q31)

Facts: `directories` 6.0.0 (MIT or Apache-2.0, last release 2025-01-12) `ProjectDirs::from(qualifier, organization, application)` returns on Windows, for `data_dir()` and `config_dir()`, `{FOLDERID_RoamingAppData}\<org>\<app>\data` and `...\config`, and for `data_local_dir()`, `config_local_dir()` and `cache_dir()`, `{FOLDERID_LocalAppData}\<org>\<app>\...`; `runtime_dir()` and `state_dir()` are `None` on Windows [D1]. `dirs` 7.0.0 and `etcetera` 0.11.0 are alternatives; `known-folders` 1.4.2 gives raw known-folder paths [A1].

Roaming data can be copied to other machines by domain roaming profiles; SQLite WAL files, snapshots and logs must not roam. Therefore AMS uses **`data_local_dir()` only** and never `data_dir()` or `config_dir()`.

Proposed layout (one root, `AppPaths`, constructed once in the composition root):

```
%LOCALAPPDATA%\AgentMindStudio\          root (ProjectDirs::from("", "", "AgentMindStudio").data_local_dir() adds a "data" level on Windows; confirm exact result in H6 and decide whether to trim it)
  data\ams.db  ams.db-wal  ams.db-shm
  data\snapshots\<operation-id>\...
  data\staging\                           application-created staging for skills (INV-29)
  data\locks\<root-token-hash>.lock       instance and write-root lock files (SPK-3)
  logs\                                   rolling logs (SPK-9)
  diagnostics\                            exported bundles before the user moves them (SPK-9)
```

Settings: store in the **database** (a `setting` table with key, type tag, value) so one backup, one schema-step mechanism and one transaction covers them; a separate TOML file adds a second source of truth and a second parser on the write path. The only values needed before the database opens are the data root and the portable-mode marker; those are not settings, they are discovered (below). Confidence: medium.

Portable mode: AMS-D17 says the private MVP is "portable or simple manual". A portable build keeps `AppPaths` pointing at a directory next to the executable only when a marker file (for example `ams.portable`) sits beside it; otherwise it uses the layout above. The marker is read by `main` only and never by library code. Caveat for the owner: a portable folder under `Program Files` is not writable without elevation; the proof is H6.

Test isolation (INV-37): `AppPaths` is a plain struct passed into every component; production builds it from `ProjectDirs` once; tests build it from `tempfile::TempDir`; there is **no global and no ambient environment variable read in library code**. An override variable such as `AMS_DATA_DIR` may exist in the binary's `main` for manual QA, but it must refuse to run when the resolved path equals or contains the real user data root, and automated tests never use it. A guard test fails if any test resolves a path that does not start with the test's `TempDir`. The platform layer's `BoundedRoot` is created from `AppPaths` roots only. Confidence: high for "inject `AppPaths`", medium for the exact folder names.

## 8. Hash algorithm (AMS-Q32, part 1)

Uses: file fingerprint (external-change detection, INV-26), audit before and after hashes, snapshot verification, content references, schema step checksums.

| Option | Version, licence | Properties | Notes |
|---|---|---|---|
| SHA-256, `sha2` | 0.11.3, MIT or Apache-2.0, rust-version 1.88 [A1] | Standard, FIPS-recognized, universally verifiable (PowerShell `Get-FileHash`, `certutil`) | Slower than BLAKE3 on large inputs; hardware SHA extensions used when available (inference; measure in H3) |
| BLAKE3, `blake3` | 1.8.9, CC0 or Apache-2.0 [A1]; official implementation with SSE2, SSE4.1, AVX2, AVX-512 paths and runtime detection on x86, optional `rayon` multithreading [Q4] | Much faster on large inputs by the project's benchmarks (not measured here) | Not a password hash [Q4]. Hand verification by users needs `b3sum`. Build uses the `cc` crate for some assembly paths (inference, verify in H3 on MSVC) |
| `ring` | 0.17.14, last release 2025-03-11 [A1] | SHA-256 and others | Unnecessary extra crate |
| xxHash, CRC32 | `xxhash-rust` 0.8.21 (BSL-1.0), `crc32fast` 1.5.6 | Non-cryptographic | Not acceptable as evidence of byte-exact restore |

Recommendation: **SHA-256 (`sha2`) is the one stored hash in the MVP**, used for schema step checksums, fingerprints, snapshot verification and audit. Hash files in streaming mode with a 1 MiB buffer and a cancel check between buffers. Store the algorithm name next to every digest (`sha256`), so BLAKE3 can be added as a second value if H3 shows the SHA-256 time on large skill folders breaks the scan budget (NFR-2). The decision "keep SHA-256 for compatibility, add BLAKE3 only on measured need" matches the pack's AMS-Q32 option wording. Confidence: high.

Note: a fingerprint also includes size and last-write time as a cheap pre-filter, never as a replacement; a changed hash is the authority (INV-26).

## 9. Identifiers (AMS-Q32, part 2)

| Option | Version | Facts | Fit |
|---|---|---|---|
| UUID v7 (`uuid`, feature `v7`) | 1.29.3, rust-version 1.89.0, Apache-2.0 or MIT [A1] | RFC 9562 type; time-ordered 48-bit millisecond prefix; the crate documentation advises v7 "if you want to use UUIDs as database keys or need to sort them"; `ContextV7` exists for monotonic generation within a process [I1] | Standard, 16-byte `BLOB`, `rusqlite` has a `uuid` value feature [Q3] |
| UUID v4 | same crate | Random only | No locality, no time hint |
| UUID v5 (name based) | same crate | Deterministic from namespace plus name | Good for domain keys derived from a path token and kind (so a re-scan gives the same id); decide with the adapter work |
| ULID (`ulid`) | 3.0.0, MIT [A1] | 128-bit, base32 text, millisecond time plus randomness, `Generator` for monotonic ULIDs documented as matching the reference algorithm "and its issues" [I2] | Equivalent ordering, text form is friendly, but not an RFC type and less ecosystem support |
| Autoincrement integer | n/a | Perfect local order | Not suitable as an external identifier in exports |

Recommendation: **UUID v7 for operation, plan, snapshot, audit and observation-run identifiers, created through a process-wide `ContextV7`, stored as 16-byte `BLOB` and shown as lowercase hex without separators in file and folder names. Ordering authority is the integer `seq` column, not the identifier** (two identifiers created in one millisecond, or after a clock step backwards, do not guarantee order across restarts). Use UUID v5 (or a hash of the path token) for entities whose identity must be reproducible across scans (installations, sources); decide per entity with SPK-5. Confidence: high for v7 over v4 and ULID, medium for the v5 part.

Random source: `uuid` v7 uses the `getrandom` family; all of this is OS cryptographic randomness on Windows (inference; confirm via `cargo tree` that the backend is `getrandom` and no `rand` major mismatch is introduced).

## 10. Time types (AMS-Q32, part 3)

AMS needs UTC instants for storage and ordering, and the local zone only for display.

| Option | Version, licence | Facts | Fit |
|---|---|---|---|
| `time` | 0.3.55, MIT or Apache-2.0, rust-version 1.88.0 [A1] | `OffsetDateTime`, formatting; **already a dependency of `tracing-appender` 0.2.6 and `refinery-core` 0.10.0** [A1], so no new crate; `rusqlite` has a `time` feature [Q3] | Good; the local-offset story needs a test on Windows (H9) |
| `jiff` | 1.1.1, Unlicense or MIT, rust-version 1.85 [A1] | `Timestamp` and time-zone-aware `Zoned`, rich arithmetic, its author's comparison document lists its design advantages over `chrono` and `time` (a vendor document, not neutral) [T1]; `rusqlite` has a `jiff` feature [Q3] | Good, newer API; adds a crate and its zone database handling |
| `chrono` | 0.4.46, MIT or Apache-2.0, rust-version 1.62.0 [A1] | Widely used; `rusqlite` has a `chrono` feature [Q3] | Works; no advantage here |
| Plain `i64` milliseconds | none | Exactly what is stored | Used at the storage boundary regardless of the library |

Recommendation: store **`INTEGER` UTC milliseconds since the Unix epoch**; in code use `time::OffsetDateTime` converted at the repository boundary (a thin `Timestamp(i64)` newtype in the domain, `Clock` trait in the platform layer for tests). Choose `time` because it is already in the dependency tree, which keeps the supply chain smaller; accept `jiff` as an equal alternative if the owner prefers a single modern API. Display in the user's zone is a presenter concern. Confidence: medium (both work; the argument is dependency count). Do not use wall-clock time to order the journal (section 9).

## 11. Recommendation summary

| AMS-Q | Recommendation | Confidence | Proof status (2026-12-15) |
|---|---|---|---|
| AMS-Q28 engine and driver | SQLite via `rusqlite` 0.44.0 `bundled`, hand-written SQL behind repository traits | high | **confirmed** by proof H1 |
| AMS-Q28 schema steps | Own runner, SHA-256 checksum per step, `BEGIN IMMEDIATE` per step, stop on mismatch, stop on newer database; `refinery` 0.10.0 is the second choice; `rusqlite_migration` fails INV-31 | medium | **confirmed** by proof H2 (read-only checks run before the WAL pragma; line endings normalized before hashing) |
| AMS-Q28 pragmas | WAL, `synchronous=FULL`, `foreign_keys=ON`, `busy_timeout=5000`, `trusted_schema=OFF`, STRICT tables, one writer connection, `application_id` | medium-high | **confirmed** by proof H2, H4 |
| AMS-Q29 snapshot format | Plain per-operation directory of byte-exact copies with opaque names and a manifest written last, hash-verified; archive, dedup and compression deferred | medium-high | **confirmed** by proof H7 (verbatim paths for long targets) |
| AMS-Q29 retention | Owner decision; starting proposal given in section 6 | low | **unconfirmed** (owner decision; arithmetic in H8) |
| AMS-Q31 layout | `directories` 6.0.0 `data_local_dir()` only (never Roaming), settings in the database, injected `AppPaths`, no ambient override in libraries, portable marker read only by `main` | medium | **confirmed** by proofs H6 and H12, changed: the library adds a `data` level below `data_local_dir()` (settings in the database proven by H12; the data root and portable marker stay outside) |
| AMS-Q32 hash | SHA-256 (`sha2` 0.11.3), algorithm name stored, BLAKE3 only on measured need | high | **confirmed** by proof H3 (budget comparison unconfirmed: no NFR-2 budget set) |
| AMS-Q32 identifiers | UUID v7 via `ContextV7`, order by integer `seq`; UUID v5 for reproducible domain keys | high / medium | **confirmed** by proof H10 |
| AMS-Q32 time | `INTEGER` UTC milliseconds, `time` 0.3.55 in code (alternative `jiff` 1.1.1) | medium | **confirmed** by proof H9 for storage and local offset; daylight-saving display **unconfirmed** |

## 12. What still needs hands-on proof

| Id | Proof | Settles | Outcome |
|---|---|---|---|
| H1 | Build `rusqlite` `bundled` with the MSVC toolchain; print `sqlite_version()`, compile options, confirm STRICT and WAL | AMS-Q28 driver | pass |
| H2 | Own runner: clean create, idempotent re-run, checksum mismatch stops, newer-than-product stops, failing step rolls back, malformed file rejected, foreign SQLite file rejected, close and reopen | TST-47, TST-52 | pass |
| H3 | SHA-256 versus BLAKE3 throughput and build behaviour on 1 GiB and on 100,000 small files; cancel latency of the streaming hasher | AMS-Q32 hash | pass (budget comparison partial) |
| H4 | WAL behaviour: second connection reading during a write, busy timeout with a held write lock, a kill during commit then reopen, checkpoint size growth | pragma values | pass |
| H5 | Operation state machine in SQL: all valid and invalid transitions, startup classification, deletion guard | TST-52 | pass |
| H6 | `ProjectDirs` actual Windows result for the chosen names; portable marker under a non-writable folder | AMS-Q31 | pass |
| H7 | Snapshot create, verify and restore (byte-exact), ACL of `snapshots\` via `icacls`, orphan detection, junction inside a skill folder recorded not followed | AMS-Q29, TST-S2 | pass |
| H8 | Snapshot size and time for realistic skill folders; fixes retention arithmetic for the owner | retention numbers | pass (100,000 files measured, 2026-12-16) |
| H11 | Content-reference half of the deletion guard (`content_reference` table, delete order, trigger with `foreign_keys` off) | TST-52, INV-28 | pass |
| H12 | Settings in the database: typed API, defaults, reopen, rollback, invalid values | AMS-Q31 | pass |
| H9 | `time` local offset on Windows, round trip of epoch milliseconds through SQLite, DST edge case display | AMS-Q32 time | partial (no daylight saving on the reference host) |
| H10 | UUID v7 monotonic generation under 1 million calls and across a simulated clock step back; `BLOB` round trip through `rusqlite` | AMS-Q32 identifiers | pass |

## 13. Proposed gate exit evidence (GT-05)

1. TST-47 and TST-52 implemented as automated tests against the chosen runner, all passing non-elevated, results recorded with crate and SQLite versions.
2. Written closed decisions for AMS-Q28, AMS-Q29 (format), AMS-Q31 and AMS-Q32, with the owner's retention numbers recorded separately.
3. The ER diagram for the approved schema added to the pack by the folding step, plus the first schema step file under version control with its recorded SHA-256.
4. H1 to H12 result table.
5. A check that no column or table can hold a credential value or snapshot content (a test that scans `sqlite_master` against a deny list and the allowed types).

Status after the proofs of 2026-12-15 and 2026-12-16 (details in `results.md`): item 1 holds (TST-47 and TST-52 as automated tests against the chosen runner, non-elevated, SQLite 3.55.0, now including the content-reference half of the deletion guard, H11); item 4 holds (H1 to H12 table; H8 is measured at 100,000 files; only the daylight-saving part of H9 is open); item 5 holds (deny-list scan with three reviewed exceptions: `snapshot_entry.target_token`, `binding.target_token`, `setting.value`); item 3 holds in part (step files and their stored checksums exist, the ER diagram is for the folding step); item 2 is open (decision records and the owner's retention numbers).

## 14. Sources (all read 2026-12-15)

- [Q1] https://www.sqlite.org/wal.html (page last updated 2026-08-25)
- [Q2] https://www.sqlite.org/stricttables.html
- [Q3] https://raw.githubusercontent.com/rusqlite/rusqlite/master/README.md
- [Q4] https://raw.githubusercontent.com/BLAKE3-team/BLAKE3/master/README.md
- [M1] https://raw.githubusercontent.com/rust-db/refinery/main/refinery_core/src/runner.rs (the unapplied-step constructor and its checksum)
- [M2] https://docs.rs/refinery/0.10.0/refinery/struct.Runner.html (divergent and missing abort, grouped transactions)
- [M3] docs.rs page of `rusqlite_migration` version 2.9.0; read 2026-12-15
- [D1] https://docs.rs/directories/6.0.0/directories/struct.ProjectDirs.html
- [I1] https://docs.rs/uuid/1.29.3/uuid/
- [I2] https://docs.rs/ulid/3.0.0/ulid/
- [T1] https://raw.githubusercontent.com/BurntSushi/jiff/master/COMPARE.md (author's own comparison)
- [A1] crates.io API, https://crates.io/api/v1/crates/{name}, values on 2026-12-15: rusqlite 0.44.0 (rust-version 1.89.0, updated 2026-12-10), sqlx 0.9.1 (1.94.0), diesel 2.4.1 (1.88.0), refinery 0.10.0 (1.92, MIT), `rusqlite_migration` 2.9.0 (1.89, Apache-2.0), sha2 0.11.3 (1.88), blake3 1.8.9, ring 0.17.14, uuid 1.29.3 (1.89.0), ulid 3.0.0, time 0.3.55 (1.88.0), jiff 1.1.1 (1.85), chrono 0.4.46, directories 6.0.0, dirs 7.0.0, etcetera 0.11.0, known-folders 1.4.2, zip 9.9.0 (1.89), zstd 0.14.5, slint 1.19.1 (1.95); dependency lists from the crates.io API dependency endpoints of tracing-appender 0.2.6 and refinery-core 0.10.0
