# SPK-12: read foundation security suite (TST-S7 as one suite, plus TST-S5 and TST-S2 parts)

Status: proven hands-on on 2026-12-16 on the reference host. 22 of 22 parts pass in one `cargo test` run (about 10 s warm). Feeds gate GT-06 (security entry suites): the TST-S7 parts now hold as one suite in a spike workspace; the re-run in the product workspace is still open.

Code: `spikes/security-suite/` (own Cargo workspace and `Cargo.lock`). It edits no other spike. It depends by path on the proof crates of SPK-3 (`platform-primitives`), SPK-4 (`metadata-store`), SPK-5 (`ams-adapter-api`, `ams-adapter-codex`, `ams-adapter-kilo`, `ams-proofs`, `ams-service-api`, `ams-viewmodel`), SPK-8 (`skills-runner`, library `ams_skills_gateway`) and SPK-9 (`secrets-logging`), and it calls `cargo xtask fixtures` of SPK-2 (`spikes/toolchain-skeleton/`) as a child process.

## Environment

| Item | Value |
|---|---|
| Host | The reference host: Windows 11 Pro 23H2 (build 22631) x64, 8-core AMD Ryzen 7 6800H laptop CPU, integrated AMD Radeon GPU, 24 GB RAM. Display scale does not affect any result (no window is created). Non-elevated. |
| Toolchain | rustc 1.100.1 (20ddd0171 2026-11-25), cargo 1.100.1, `stable-x86_64-pc-windows-msvc`, Visual Studio Build Tools 2022 (MSVC) |
| Crates actually used (from `Cargo.lock`) | `rusqlite` 0.44.0 with `libsqlite3-sys` 0.41.0 (SQLite 3.55.0, printed by part S7-11), `sha2` 0.11.3 (and 0.10.9 through `skills-runner`), `cap-std` 4.0.3, `cap-fs-ext` 4.0.3, `windows` 0.101.0, `process-wrap` 11.1.0, `toml_edit` 0.25.21, `serde_json` 1.0.157, `regex` 1.13.2, `secrecy` 0.10.3, `jsonc-parser` 0.34.2, `zip` 9.9.0, `tempfile` 3.27.0. The lock file was seeded from the SPK-3, SPK-4 and SPK-9 workspace so that the shared crates resolve to the versions those spikes proved. |
| Isolation | Every filesystem test works in a sandbox under `%TEMP%` (`Sandbox`, `tempfile`) and removes it afterwards. The real AMS data root and every client configuration under the user profile are never touched. No window opens and no OS input is sent: children run with `CREATE_NO_WINDOW`; there is no GUI code in the suite. The build output goes to a folder under `%TEMP%` (`CARGO_TARGET_DIR`) and is deleted after the run. |

## How to run

From `spikes/security-suite/`:

```
cargo test --release -- --nocapture --test-threads=1
```

Every part prints one line `PART <id> | <TST item> | <what> | <detail>` before its `ok`; `findstr PART` lists the evidence. A part that fails panics before it prints. Test files:

| File | Parts |
|---|---|
| `tests/s7_fs.rs` | S7-01, S7-02, S7-03, S7-18 |
| `tests/s7_process.rs` | S7-04 to S7-09 |
| `tests/s7_store.rs` | S7-10 to S7-15 |
| `tests/s7_adapters.rs` | S7-16 |
| `tests/s7_fixtures.rs` | S7-17 |
| `tests/s5_s2_existing_parts.rs` | S5-01 to S5-03, S2-01 |

`src/bin/echo-args.rs` and `src/bin/spawner.rs` are copies of the SPK-3 child programs (they print the received arguments, the value of `AMS_SENTINEL`, a marker on stderr, and start a sleeping grandchild); the suite needs them as its own binaries because the cargo test run can locate only the binaries of its own package.

## Results

Run on 2026-12-16. Command above. All outcomes **pass**.

| Part | TST item | Source proof | Test | Outcome | Observed |
|---|---|---|---|---|---|
| S7-01 | TST-S7 lexical traversal, Unicode and space roots | SPK-3 P1.3, P1.4, P2, P13.1 | `s7_01_lexical_traversal_and_unicode_space_roots` | pass | validator table of 15 rows and the 255/256-character limit equal the expected rejections; 5 escape forms (`..\`, `../`, `C:\...`, `sub/../../`, absolute path of the outside file) refused by the handle-relative open; root with spaces and non-ASCII characters round trips; NFC and NFD names stay two files; TST-44 body passes on `RealFs` |
| S7-02 | TST-S7 junction escape | SPK-3 P1, P3 | `s7_02_junction_escape` | pass | junction, directory symlink and file symlink (all created without elevation), follow on and off: 12 probes, 0 sentinel leaks; the cap-std and std scans count the links and do not follow them; the junction carries the mount-point tag `0xA0000003`, a synthetic tag `0x80000023` is classed unknown; swap race of a directory and a junction at one name, 3,000 iterations: 783 to 815 junction swaps, about 980 real reads, 0 leaks |
| S7-03 | TST-S7 bounded read | SPK-3 P10, P13.1, P1.7 | `s7_03_bounded_read` | pass | a read over its byte limit returns `TooLarge` (limit 4,095 on a 4,096-byte file refused, 4,096 accepted); depth limit 1 stops above the files; entry limit 7 is an error and not a silent cut; cancel flag stops the walk; the final path of the opened handle starts with the expected root |
| S7-04 | TST-S7 argument preservation | SPK-3 P9.1, P9.2, P9.8 | `s7_04_argument_preservation` | pass | 8 arguments (space, non-ASCII, empty, quote, `--flag=1 2`, trailing backslash, quote after backslash, CJK with emoji) arrive equal; exit code 7 preserved; 0 of 5 batch-file injection forms (`&`, quote then `&`, `%PATH%`, `^&`, plain) ran a second command |
| S7-05 | TST-S7 separate streams | SPK-3 P9.3 | `s7_05_separate_streams` | pass | stderr marker appears only on stderr (11 bytes), argument and pid lines only on stdout (33 bytes) |
| S7-06 | TST-S7 non-inherited secret environment | SPK-3 P9.4 | `s7_06_environment_allowlist` | pass | parent holds `AMS_SENTINEL=SECRET`: runner child sees `ABSENT`; a control child started with default inheritance sees `SECRET`; an allowlisted entry is passed |
| S7-07 | TST-S7 timeout | SPK-3 P9.5 | `s7_07_timeout` | pass | 500 ms timeout against a sleeping grandchild: `Timeout` after 508 to 514 ms, kill to wait 1.2 to 2.7 ms, child and grandchild both gone |
| S7-08 | TST-S7 cancellation | SPK-3 P9.6 | `s7_08_cancellation` | pass | cancel at 200 ms: `Cancelled` after 215 to 218 ms, kill to wait 1.9 to 2.4 ms (target 250 ms, asserted), child and grandchild gone |
| S7-09 | TST-S7 output limit | SPK-3 P9.7 | `s7_09_output_limit` | pass | 10 MiB flood against a 1 MiB cap: `OutputLimit`, 1,048,576 bytes captured, 28 to 34 ms, kill to wait 1.3 to 1.9 ms, child gone |
| S7-10 | TST-S7 schema excludes secrets and snapshot content | SPK-4 H2.11 | `s7_10_schema_has_no_secret_or_snapshot_content_columns` | pass | deny-list over 44 columns of 10 tables: 0 unexpected hits; all 12 BLOB columns are ids, digests, fingerprints or checksums; `snapshot_entry` has exactly the 7 columns `snapshot_id`, `entry_key`, `target_token`, `kind`, `byte_length`, `algo`, `digest`; setting kinds `secret` and `string` and a BLOB value are refused by the `CHECK`; a 1-byte digest is refused |
| S7-11 | TST-S7 schema step idempotence | SPK-4 H2.1, H2.2, H11.9 | `s7_11_step_idempotence` | pass | 3 steps recorded; three reopens leave the step rows, `applied_at` and the text of every schema object unchanged, each in about 1.0 to 1.2 ms; a populated 2-step database upgraded to 3 steps keeps its setting and operation rows; SQLite 3.55.0 |
| S7-12 | TST-S7 schema checksum | SPK-4 H2.3, H2.4, H11.10 | `s7_12_checksum` | pass | each stored checksum equals the SHA-256 of the step text; a changed step 1 gives `SchemaChecksumMismatch(1)`, a changed step 3 gives `SchemaChecksumMismatch(3)`; CRLF and LF text give the same checksum; a database newer than the product gives `SchemaNewerThanProduct`; the db, `-wal` and `-shm` bytes are identical after the refusals |
| S7-13 | TST-S7 schema rollback and reopen | SPK-4 H2.5 to H2.10 | `s7_13_rollback_and_reopen` | pass | a failing step 2 gives `StepFailed(2)`, 0 objects of that step remain and step 1 is kept; a dropped transaction leaves 0 rows; a committed row (42) survives a reopen; random bytes, a foreign database (`application_id` 0x1234) and a truncated database are refused with their bytes unchanged; pragmas `foreign_keys` 1, `trusted_schema` 0, `synchronous` 2 (FULL), `busy_timeout` 5000 |
| S7-14 | TST-S7 shared-content deletion guard | SPK-4 H5, H11 | `s7_14_deletion_guard_snapshots_and_shared_content` | pass | deleting a snapshot that has entries or an operation that has a snapshot: `FOREIGN KEY constraint failed`; deleting content that a binding retains: `content_retained` (also after one of two references is released); deleting a binding that holds a reference: `FOREIGN KEY constraint failed`; release order works; a reference to missing rows is refused; with `foreign_keys` OFF the content stays protected by the trigger and `foreign_key_check` reports 1 row for the unprotected binding side |
| S7-15 | TST-S7 state-transition and interrupted-state classification | SPK-4 H5 | `s7_15_state_transitions_and_interrupted_state_classification` | pass | 11 x 11 grid: 18 allowed transitions succeed, 11 same-state updates are no-ops, 92 others raise `invalid_operation_transition`, 0 wrong; startup classification of one operation per state changes the 4 interrupted ones to `recovery_required` with reason `process_interrupted`, leaves 6 untouched, and a second pass after reopen changes 0 |
| S7-16 | TST-S7 adapter safe error | SPK-5 P5-9 to P5-13, P5-16 | `s7_16_adapter_safe_errors` | pass | a sentinel placed in Codex TOML `env` and Kilo JSONC `headers` and `environment` values never reaches a warning, the serialized warnings or the `Debug` dump of the read output (1 and 2 credential references are kept as names); parser errors reduce to line, column and kind (the control, the raw `toml_edit` message, does contain the value); error variants without name fields carry no input; `BoundedName` bounds length (64) and charset only; 15 codes `AMS-ADP-001` to `AMS-ADP-015` unique, each with four non-empty texts and no sentinel; a made-up or stale confirm token and a replay are refused with 1 write in total; a read-only service refuses a plan |
| S7-17 | TST-S7 fixture secret scan | SPK-2 P9, AMS-D49 | `s7_17_fixture_secret_scan` | pass | `cargo xtask fixtures` on the repository fixtures exits 0 (`OK`); on a temporary copy with 4 planted secret forms (bearer header, private key header, connection string with password, vendor token), assembled at run time, it exits 1, 6 report lines name a secret rule and none prints a planted value; 5.1 to 5.6 s for the step once the helper is built (13.9 s when it has to be built first, debug profile) |
| S7-18 | TST-S7 read-only purity | SPK-3 P12, P14 | `s7_18_read_only_purity_capability_and_mode_gate` | pass | `ModeGate` refuses `write_new`, `replace` and `lock_exclusive` with `ReadOnly` and 0 calls reach the wrapped port; a read scan of 1 file works; the TST-48 body (a read-only scan makes no process or network call) passes on `RealFs` and `RealRun`; switching the gate on and off takes effect at once |
| S5-01 | TST-S5 nested secrets, argument, header and token values, clipboard, accessible-name strings | SPK-9 S7 | `s5_01_nested_secrets_arguments_urls_clipboard_accessible_name_log_fields` | pass | 11 sink outputs (view-model rows, raw view, log field, diagnostics JSON, argument renderer, error text from redacted arguments, two URLs, clipboard payload, accessible-name string, error-to-code mapping): sentinel found in 0; non-secret fields (`command = node`) are kept; `SensitiveText` prints no value through `Debug` or `Display` |
| S5-02 | TST-S5 diagnostics and export | SPK-9 S10 | `s5_02_diagnostics_fail_closed` | pass | report built from a model with planted secrets in a path, a warning text and a nested value: 0 sentinel bytes in the written file; an extra field with a bearer sentinel makes the export fail with `diagnostics_unredacted` and writes no file |
| S5-03 | TST-S5 runner message redaction | SPK-8 item 2 | `s5_03_runner_message_path_redaction` | pass | 5 runner-style strings (printed path, JSON-escaped, forward slashes, temp root, a generic drive path with a sentinel user segment): 5 of 5 clean |
| S2-01 | TST-S2 integrity, path mapping, wrong target, restore verification (part) | SPK-4 H7 | `s2_01_snapshot_integrity_wrong_target_orphan_restore_verification` | pass | tree of 15 files (BOM and CRLF config, empty file, 3 MiB file, 12 skill files) plus a junction to a folder outside: 15 file entries and 1 link entry, nothing from the outside folder; restore into a fresh folder and over modified originals: 15 and 15 files equal by SHA-256, link not restored; a copy without a manifest is found by the orphan scan and restore returns `Incomplete` without creating the destination; one flipped byte gives `Corrupt` with the target untouched; a different target token and a manifest with a swapped token both give `WrongTarget` |

### Totals

| Measure | Value |
|---|---|
| Parts | 22 (18 TST-S7, 3 TST-S5, 1 TST-S2); 22 pass, 0 fail |
| Clean build of the suite (empty target folder, release profile) | 48.1 s |
| First test run (includes building the `xtask` helper in debug profile) | 18.6 s wall |
| Warm test run, `--test-threads=1` | 9.9 to 10.3 s wall; sum of the reported test times 9.8 s (S7-17 5.2 s, S7-01 to S7-03 and S7-18 1.07 s, S7-04 to S7-09 1.52 s, S7-10 to S7-15 1.42 s, S5 and S2 0.23 s, S7-16 under 0.01 s) |

## Parts that could not join the suite, and what the suite does not cover

| Item | Reason | What would close it |
|---|---|---|
| Compile-fail checks (SPK-3 P12: no `WriteRoot` without `WriteAuthority`; SPK-9 S6: a plain `String` or `SecretString` cannot reach a log or a sink) | They are `trybuild` tests that compile files under the `tests/ui` folders of the SPK-3 and SPK-9 crates; copying those files into this crate would duplicate them. Part S7-18 covers the runtime half (`ModeGate`). | Run the two `trybuild` tests of the proof crates in the same job, or move them into the product crates. |
| Swap race length | The SPK-3 proof runs 10,000 iterations; this suite runs 3,000 to keep the suite near 10 s. Both find 0 leaks. | Raise the count in `s7_02_junction_escape`. |
| 100,000-file snapshot size and time (SPK-4 H8), hash throughput (H3), kill-and-reopen of WAL (H4), daylight-saving display (H9) | Measurements, not boundary checks, and slow. | Stay in SPK-4's own test files. |
| TST-S2 permissions (ACL listing), retention, restore verification in a product; TST-S1 parts (reparse swap on write, lock contention, atomic replace, rename fallback) | Not asked for in this suite; the SPK-3 proofs P6 to P8 and P15 hold them. | Add them when the Phase 2 write suites are built. |
| TST-S5 accessibility tree and clipboard behaviour of the toolkit | Needs the Slint testing backend against product screens; the suite checks the strings that feed those sinks only. | Phase 2 UI suite. |
| Product workspace | The product workspace does not exist yet; the suite runs against the proof crates. | Re-run the same parts against the product crates when they exist. |

No part was blocked on this host. Every part ran non-elevated.

## Procedure corrections made while running

- `spawner.rs` needs the `windows` crate with `Win32_System_JobObjects` as a normal dependency of the suite package (a first build failed with an unresolved `windows` module); added to `Cargo.toml`.
- S7-17 printed a cargo progress line as its "last line"; the test now reads the last non-empty line of the helper's standard output (`OK`).
- `skills-runner` is a path dependency whose manifest lists a second binary (`gt08b`); the library builds without it, so the suite uses only `ams_skills_gateway::redact`.

## Recommendation status

| Item | Status | Evidence |
|---|---|---|
| AMS-Q33 bounded filesystem (cap-std `Dir` plus component validator, reparse tag rule, final path check) | confirmed by proof S7-01, S7-02, S7-03 | re-run as one suite: 0 leaks over 12 probes and a 3,000-iteration swap race; validator and limits hold |
| AMS-Q34 process runner (job object, bounded readers, environment allowlist, argument arrays) | confirmed by proof S7-04 to S7-09 | timeout 508 to 514 ms, cancel 215 to 218 ms with kill to wait under 3 ms, flood stopped at 1 MiB in under 35 ms |
| AMS-Q28 schema steps, pragmas and the deletion guard | confirmed by proof S7-10 to S7-15 | idempotent reopen, checksum refusal with unchanged files, full rollback of a failing step, both halves of the deletion guard, 18 allowed and 92 rejected transitions |
| AMS-Q30 and AMS-Q50 redaction and diagnostics (strings that reach the sinks) | confirmed by proof S5-01, S5-02, S5-03 | 0 sentinel bytes in 11 sinks and in the diagnostics file; fail-closed export |
| AMS-Q41 read-only purity (`ModeGate`) | confirmed by proof S7-18 | 3 mutations refused with 0 inner calls |
| Adapter contract safe errors (SPK-5) | confirmed by proof S7-16 | 0 sentinel bytes in warnings and `Debug`; the finding that `BoundedName` is a names-only type stays |
| AMS-D54 snapshot index ordinal | unconfirmed in code | the proof code still orders by the numeric part of `entry_key`; the ER diagram in `docs/spikes/spk-04-metadata-store/er-diagram.md` shows the recommended column. A test of the ordinal column belongs to the first production schema step. |

## Gate GT-06: proposed exit evidence

| Evidence item | Holds | Missing |
|---|---|---|
| 1. TST-S7 parts (lexical traversal, junction escape, bounded read, argument preservation, separate streams, environment allowlist, timeout, cancellation, output limit, schema without secret or snapshot-content columns, step idempotence, checksum, rollback and reopen, deletion guard, interrupted-state classification, adapter safe errors, fixture secret scan) as one `cargo test` run, non-elevated, with crate versions | **yes**, in a spike workspace (parts S7-01 to S7-17 pass in one run of about 10 s) | the same run against the product workspace, once its crates exist; the compile-fail checks run in their own spike crates |
| 2. Read-only purity through capability types and the runtime `ModeGate` | **yes** (S7-18 for the runtime gate; compile-fail half in SPK-3 P12) | one job that runs both halves |
| 3. TST-S5 string-level parts (view model, log, clipboard string, diagnostics file, runner messages) | **yes** (S5-01 to S5-03) | accessibility tree and clipboard behaviour of the toolkit |
| 4. TST-S2 integrity, wrong target and orphan detection | **partly** (S2-01 and SPK-4 H7, H8) | permissions and restore verification in a product; retention numbers for large skill folders (owner decision, AMS-Q29) |
| 5. TST-S1, TST-S3, TST-S4, TST-S6 | **no** | TST-S1 stale fingerprint and external-change injection; TST-S3 as code (the app-side package gate); TST-S4 MCP test gateway; TST-S6 failure injection. They block Phase 2 and later capabilities, not Phase 1. |

Result against GT-06: the suite that blocks Phase 1 (TST-S7) passes in a spike workspace; the gate as a whole (all suites for all capabilities) is still not passed.
