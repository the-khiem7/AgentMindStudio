# SPK-9 hands-on results (secrets, redaction, logging, panic hook, diagnostics)

Date of the runs: 2026-12-15. Non-elevated. Only generated sentinel values (`AMS-SENTINEL-` plus 32 random hex characters) were used as "secrets"; no real token, password or client configuration was read. Credential Manager entries all used the target prefix `AMS-SPIKE-`; `cmdkey /list:AMS-SPIKE*` showed no `Target:` line after the tests (checked at the end of each credential test and once more by hand).

## Environment

| Item | Value |
|---|---|
| Host | The reference host: Windows 11 Pro 23H2 (build 22631) x64, 8-core AMD Ryzen 7 6800H laptop CPU (16 logical processors), integrated AMD Radeon GPU, 24 GB RAM |
| Toolchain | rustc 1.100.1 (20ddd0171 2026-11-25), cargo 1.100.1, `stable-x86_64-pc-windows-msvc` |
| Code | `spikes/platform-store/crates/secrets-logging/` (library `redact`, `logging`, `panic`, `diag`, `mem`, `dpapi`; binaries `credreader`, `logproc`, `panicproc`; tests `s1_s6_secrets`, `s7_redaction`, `s8_s10_logging`, compile-fail cases in `tests/ui_s7/` and `tests/ui_s8/`) |
| Crates actually used | `secrecy` 0.10.3, `zeroize` 1.9.2 (declared, used through `secrecy`), `regex` 1.13.2, `tracing` 0.1.45, `tracing-subscriber` 0.3.24 (`fmt`), `tracing-appender` 0.2.6, `keyring-core` 1.1.0, `windows-native-keyring-store` 1.1.0, `windows` 0.101.0, `serde` 1.0.230, `serde_json` 1.0.157, `zip` 9.9.0 (`deflate`), `uuid` 1.29.3 (`v4`), `sha2` 0.11.3, `trybuild` 1.0.127, `tempfile` 3.27.0; comparison only: `windows-dpapi` 0.2.0 |

Command (from `spikes/platform-store/`): `cargo test --release -p secrets-logging --test <file> -- --nocapture --test-threads=1`. The minute-rotation test is ignored by default and runs with `s8_rotation_minutely -- --ignored`. All non-ignored tests passed in one run.

## Results table

| Proof | Outcome | Key evidence |
|---|---|---|
| S1 Credential Manager round trip | **pass** with two corrections | UTF-16 limit means 1,280 ASCII characters, not 2,560; default persistence is Enterprise |
| S2 persistence label | **pass** | `Local` with the modifier; `Enterprise` without it |
| S3 same-user read | **pass** (the risk is real) | a second process of the same user read the secret |
| S4 DPAPI round trip | **pass** | 100 KiB in 8 ms; tamper and wrong entropy both fail with 0x8007000D |
| S5 feature names and build | **pass** | features listed below; `windows` build 34.3 s against 4.0 s for `windows-dpapi` |
| S6 memory after drop | **pass** | zeroize clears the live buffer; copies left by reallocation and plain `String` copies remain |
| S7 redaction adversarial suite | **pass** for position-classified cases; pattern-only misses listed | 12 of 12 sink outputs clean |
| S8 logging | **pass** | rotation, flood, flush, ACL and typed fields as below |
| S9 panic hook | **pass** | no payload, no backtrace, record flushed on a main-thread panic |
| S10 diagnostics bundle | **pass** | typed report clean; fail-closed on a planted bearer secret |

## S1 Credential Manager round trip (`keyring-core` 1.1.0, `windows-native-keyring-store` 1.1.0)

| Check | Result |
|---|---|
| set, get, delete with `Entry::new_with_modifiers(service, user, {"persistence": "Local"})` after `set_default_store(Store::new()?)` | value read back equal; entry deleted |
| password of 2,560 ASCII characters | `TooLong("password encoded as UTF-16", 2560)`, mapped to the stable code `too_long` |
| 2,561 and 1,281 ASCII characters | the same error |
| 1,280 ASCII characters | accepted, read back equal |
| default delimiter: service `y.z` with user `AMS-SPIKE-x`, and service `z` with user `AMS-SPIKE-x.y` | both map to the target name `AMS-SPIKE-x.y.z`; the second entry read the first entry's value (collision confirmed) |
| two threads, 100 set plus get on the same logical entry, each with its own `Entry` | 0 errors in both threads (the store documents that ordering is not reliable; none was seen in this run) |

Corrections to the written procedure: the store encodes the password as UTF-16 before writing, so the 2,560-byte blob limit means 1,280 characters of ASCII text, and the documented "2,560-byte secret succeeds" does not hold for the store crate. The default target name is `{user}.{service}` (user first), so the collision example in the procedure had to be written the other way round (service `y.z` with user `x`, against service `z` with user `x.y`).

## S2 Persistence label

- `Entry::get_attributes()` returns the keys `comment`, `persistence`, `target_alias`, `target_name`, `username`; `persistence` is `Local` for an entry created with the modifier and **`Enterprise` for an entry created without it**.
- `CredReadW` shows `Persist` = 2 (local machine) and 3 (enterprise) respectively; `cmdkey /list:AMS-SPIKE*` printed `Target: AMS-SPIKE-u1.svc`, `Type: Generic`, `User: AMS-SPIKE-u1`, `Local machine persistence` (the control panel was not opened).
- A 45-character ASCII value is stored as a 90-byte blob (UTF-16).

Pass condition (`Local`, not `Enterprise`) holds only when the modifier is passed explicitly; the default is Enterprise.

## S3 Same-user read

A second process (`credreader cred svc AMS-SPIKE-u1`, the sentinel passed on stdin for comparison) read the entry with the same target name: `MATCH`. As expected, any process of the same user in the same logon session can read the secret.

## S4 DPAPI round trip (`windows` crate `CryptProtectData`, `CryptUnprotectData`, flags 0, fixed entropy)

| Check | Result |
|---|---|
| 100 KiB of pseudo-random bytes protected (blob 102,630 bytes), written to a file, read back, unprotected with the same entropy | equal; protect 8.0 ms, unprotect 7.3 ms |
| one byte flipped in the middle of the blob | fails with `0x8007000D` (`ERROR_INVALID_DATA`) |
| wrong entropy | fails with `0x8007000D` |
| second process of the same user unprotects the file (SHA-256 of the result compared) | `MATCH` |
| `CRYPTPROTECT_LOCAL_MACHINE` | not used |

## S5 Feature names and build

- The `windows` 0.101.0 features that were accepted and sufficient for this crate: `Win32_Foundation`, `Win32_Security_Credentials` (`CredReadW`, `CredFree`, `CREDENTIALW`), `Win32_Security_Cryptography` (`CryptProtectData`, `CryptUnprotectData`, `CRYPT_INTEGER_BLOB`), `Win32_System_Memory` (declared; `VirtualQuery` for S6 needs it), `Win32_System_Threading`, `Win32_System_Diagnostics_Debug`, `Win32_System_ProcessStatus`. `CredWriteW` was not called (the store crate writes); it lives in the same module.
- Call shapes that compiled in 0.101.0: `CryptProtectData(&input, None, Some(&entropy), None, None, 0, &mut out)` and `LocalFree(Some(HLOCAL(ptr.cast())))`; the optional parameters are `Option` values and the functions return `Result`.
- Clean release build of a small program that calls `CryptProtectData`, `CryptUnprotectData` and `CredReadW` through the `windows` crate (4 features): 34.3 s, executable 137,216 bytes. A program that uses `windows-dpapi` 0.2.0 (`encrypt_data`, `decrypt_data`, `Scope::User`; it brings `winapi` 0.3, `anyhow` and `log`): 4.0 s, executable 156,160 bytes. The `windows` crate is already a planned dependency, so its compile time is shared.

## S6 Memory after drop (self-scan of committed readable memory, 3 sentinels)

The scanner walks `VirtualQuery` regions and counts exact byte matches; each needle is stored XOR-masked, so the scanner's own data cannot match. Sentinel A lives in a `SecretString` built from a `String` made by `format!` (capacity 52, length 45); B is a plain `String` (control); C is an exact-capacity `String` (45 of 45) moved into a `SecretString`.

| Moment | A (`SecretString` from a String with spare capacity) | B (plain String) | C (`SecretString` from an exact-capacity String) |
|---|---|---|---|
| all alive | 2 | 1 | 1 |
| after one `expose_secret()` | 2 | 1 | 1 |
| after dropping the two `SecretString`s | **1** | 1 | **0** |
| after dropping the plain `String` | 1 | **1** | 0 |

What this shows: `SecretString` zeroes its own buffer on drop (C goes to 0). Converting a `String` with spare capacity into the boxed string reallocates and leaves the old, unwiped copy behind (A keeps 1 occurrence), and a plain `String` keeps its bytes after drop (B stays at 1). Exposing the secret once did not create a copy. The statement the document may make: zeroization wipes the secret's own final buffer; it does not remove copies made before the value reached the `SecretString` (parsers, `String` growth, the clipboard, UI strings). No claim is made about the page file or about memory of other processes.

## S7 Redaction adversarial suite

Policy: sensitive key names (`token`, `secret`, `password`, `authorization`, `apikey` (underscores and dashes removed), `bearer`, `cookie`, `passwd`), all values inside `env` and `headers` maps, URL user-info, `Bearer` and `Basic` values, private key blocks, the prefixes `ghp_`, `gho_`, `ghs_`, `github_pat_`, `sk-`, `xoxb-`, `xoxp-`, `AKIA`, secret-looking query parameters, and `key=value` pairs in free text. Key names are normalized by lower-casing and removing `_`, `-`, U+200B to U+200D, U+2060 and U+FEFF.

Position-classified cases (the pass condition):

| Fixture | Sinks checked | Sentinel found |
|---|---|---|
| nested JSON with `env.API_KEY` and `headers.Authorization = "Bearer <s>"` | view model rows, raw view text, log field, diagnostics JSON | 0 of 4 (non-secret field `command=node` kept) |
| arguments `--token=<s>`, `--token <s>`, `--api-key <s>` | argument list renderer (`run --token=[redacted] --token [redacted] --api-key [redacted] --name demo`), log field, error text built from the redacted arguments | 0 of 3 |
| URL `https://user:<s>@host/path?x=1` and `?...&access_token=<s>` | URL renderer | 0 of 2 |
| clipboard payload builder, accessible-name builder (strings only) | 2 | 0 of 2 |
| fake I/O error with the secret in a path and in `token=` | error-to-code mapping (`io_other`) | 0 of 1 |

Total: 12 sink outputs, **0** contain sentinel bytes.

Pattern-only misses and edge cases (documented false negatives are marked):

| Case | Result |
|---|---|
| the same arguments joined into free text and passed through the pattern engine | `--token=<s>` is caught by the key=value pattern; `--token <s>` and `--api-key <s>` **leak** (expected false negative: error text must be built from the redacted argument list, never from a raw join) |
| secret wrapped over two lines (`token: <first half>` newline `<second half>`) | scanned line by line: the second half leaks; scanned with lines joined: no fragment leaks (output `token: [redacted]`) |
| secret split over two array items after `--token` | first item hidden, the second item **leaks** as a fragment (expected false negative) |
| key `Authorization` written with a Cyrillic capital A (U+0410) | value **leaks** (expected false negative; no confusables table) |
| key `api<ZWSP>_key` | caught after normalization |
| zero-width space inside the value of `token` | caught (position-based) |
| bare secret in free text with no key and no known prefix | **leaks** (expected false negative) |
| `ghp_` prefix in free text, private key block, `Basic` credentials | all redacted |
| error text passed through the pattern engine with the secret inside a path (`C:\Users\<s>\cfg`) | **leaks**; the error-to-code mapping drops the text, so the mapping is the control |
| `format!("{:?} {}", SensitiveText)` | prints `[redacted] [redacted]`; `reveal` requires a `RevealGrant` |

Compile-fail tests (`trybuild`, 5 cases, all fail to compile as required): `ViewModelRow::new(&String)` (E0308), `ViewModelRow::new(&SecretString)` (E0308), `serde_json::to_string(&SensitiveText)` (`Serialize` not implemented), `SafeField::Text("note", "raw text")` (E0308), forging `RedactedText("forged".to_string())` (private field). Two more at the logging sink: `log_event` with a raw `&str` or `String` field (S8).

Pass condition held: zero sentinel bytes in all position-classified outputs, every pattern-only miss listed.

## S8 Logging (`tracing-appender` 0.2.6)

| # | Check | Result |
|---|---|---|
| 1 | `RollingFileAppender::builder().rotation(DAILY).filename_prefix("ams").filename_suffix("log").max_log_files(8).build(dir)` wrapped in a non-blocking writer, `WorkerGuard` kept in a named binding | file `ams.YYYY-MM-DD.log` (UTC date); line shape `INFO secrets_logging::logging: code="startup" fields=pid=1 read_only=true mode=readonly root="%USERPROFILE%\\.codex"` after the timestamp |
| 2 | `Rotation::MINUTELY`, `max_log_files(3)`, one event per minute for 7 minutes (396 s) | file count 1, 2, 3, 3, 3, 3, 3: the oldest file is removed when the fourth file is created; the count did not dip below 3 in this run; names are `ams.2026-12-15-13-41.log` onward |
| 3a | 1,000,000 events from 4 threads, default queue (128,000 lines, lossy) | callers finished in 1.17 s (slowest single call 13.3 ms); `ErrorCounter::dropped_lines()` = 644,074; lines in the file = 355,926; lines plus dropped = 1,000,000 exactly; file 27 MiB; 209,000 lines/s written |
| 3b | same with backpressure (`lossy(false)`) | callers finished in 4.54 s (slowest call 18.2 ms); dropped 0; 1,000,000 lines; file 78 MiB; 203,000 lines/s |
| 4a | process logs 1,000 events and exits normally (guard dropped) | all 1,000 lines in the file, last `seq=999` |
| 4b | process emitting without pause killed with `TerminateProcess` after about 400 ms | last progress report 220,000 events, 154,235 lines in the file: the lost tail is up to about 66,000 events (estimate, because progress reports lag) |
| 5 | `icacls` of the log directory against its parent | the entry sets are equal (inherited, 10 entries; the file has 9); no `Everyone`, `Users` or `Authenticated Users` entry on the directory or the file |
| 6 | typed fields: `log_event(code, &[SafeField])` | compile-fail for a raw `&str` and a raw `String` field (both E0308) |
| 6b | `FormatFields` wrapper as a net, three deliberately unsafe calls: `token = %<s>`, `detail = "calling with Bearer <s>"`, `note = %<s>` | the first two are rewritten and counted as defects (defect counter 2); the third (bare secret under an innocent key) **passes through** (expected false negative) |

## S9 Panic hook

Hook installed with `std::panic::set_hook` logging `code="panic"`, file, line, thread and an 8-character incident id; the payload and any backtrace are never read. Run with `RUST_BACKTRACE=1` and the sentinel in the environment.

| Mode | Exit | Observed |
|---|---|---|
| panic in a worker thread named `worker-1` | 0 | the main thread printed `UI-ALIVE join_is_err=true incident=Some(<id>)`; log line `code="panic" file=...panicproc.rs line=16 thread=worker-1 incident_id=<id>`; stderr 0 bytes |
| panic in the main thread after an `info!` event | 101 | the earlier event `before_panic` and the panic record are both in the log (the guard was dropped during unwinding and flushed); stderr 0 bytes |
| `panic!("contains {sentinel}")` | 101 | the sentinel appears in neither the log nor stderr nor stdout; no `backtrace` text in stderr or log |

AMS code writes no backtrace even with `RUST_BACKTRACE=1`, because the default hook is replaced.

## S10 Diagnostics bundle

Fixture: model with planted sentinels in (a) a path (`C:\Users\<s>\.codex\config.toml`, where the sentinel is the user-profile directory name), (b) a free-text warning (`... token = <s> ...`), (c) a nested value (`{"env": {"API_KEY": "<s>"}}`).

| Check | Result |
|---|---|
| typed `DiagnosticsReport` built and exported | path field became `%USERPROFILE%\.codex\config.toml`; the warning is represented only by the code `warning_present`; the nested value is absent; export wrote 329 bytes through the atomic create (no-clobber move); 0 sentinel bytes in the file |
| an extra field `extra_debug` containing `Authorization: Bearer <s>` added after the allowlist | export returned `Unredacted("diagnostics_unredacted")`, no file and no temp file left |
| a bare sentinel under the innocent key `extra_note` | the final net lets it through (**expected false negative**): the typed allowlist, not the net, is the primary control |
| zip with `zip` 9.9.0 (`SimpleFileOptions::default()`), then `ZipArchive::extract` into a second directory | archive 345 bytes; 0 sentinel bytes in the archive and in the unpacked file; the unpacked file equals the original |

## Procedure corrections made while running

- Credential target-name layout and size limit as in S1; use the `persistence` modifier on every entry.
- The memory test uses direct reads of committed regions with a masked needle instead of `procdump` (no extra tool needed); `Win32_System_Memory` is the feature that provides `VirtualQuery`.
- `tracing-appender` 0.2.6: the dropped-line counter is `NonBlocking::error_counter().dropped_lines()`; `NonBlockingBuilder::lossy(false)` selects backpressure.
- `Get-FileHash` and other PowerShell cmdlets could not be relied on from child processes of the test harness; the checks that needed hashing use Rust.
- The rolling file name uses the UTC date, which differs from the local date near midnight.
- The `zip` crate is declared with `default-features = false` and `deflate` only.

## Recommendation status (AMS-Q)

| AMS-Q | Status | Evidence and change |
|---|---|---|
| AMS-Q30 store (no storage in the MVP, later Credential Manager Local plus DPAPI) | **confirmed by proof S1, S2, S3, S4, S5** for the later design, with two changes | (1) persistence must be passed explicitly, the default is Enterprise (S2); (2) the size limit is 1,280 ASCII characters for the store crate because of UTF-16 encoding, so anything over about 1,200 characters goes to DPAPI (S1); the service/user delimiter collision is real and must be forbidden; a second process of the same user can read both stores (S3, S4). "No storage in the MVP" is a product statement and needs no proof |
| AMS-Q30 types (`SensitiveText` over `secrecy`, `RedactedText` as the only sink input) | **confirmed by proof S6, S7** | compile-fail cases for `String`, `SecretString` and `Serialize`; the type boundary works; S6 gives the honest statement of what zeroization achieves (own buffer only; build `SecretString` from exact-capacity buffers to avoid the reallocation copy) |
| AMS-Q30 placement (one policy, applied twice, position first, patterns second) | **confirmed by proof S7**, with limits | 12 of 12 position-classified sink outputs clean; false negatives are listed (lookalike keys, bare secrets, fragments of split values); error text must be built from codes and redacted argument lists |
| AMS-Q50 logging | **confirmed by proof S8**, one number changed | `tracing` stack works; daily rotation and `max_log_files` retention work (the minute test kept exactly n files including the current one, so `max_log_files(8)` keeps seven full days plus the current day, as proposed; the documented dip below the maximum did not occur in this run); the default non-blocking queue is lossy under a flood (64 percent of 1,000,000 events dropped from 4 threads, counted exactly); backpressure keeps all lines at 4 times the caller time; a hard kill loses the queued tail; ACL is inherited with no broad group. Typed fields: compile-fail confirmed. The `FormatFields` net works but cannot catch a bare secret |
| AMS-Q50 crashes | **confirmed by proof S9** | the hook logs code, location, thread and incident id only; no payload, no backtrace; main-thread panic flushes through the guard |
| AMS-Q50 diagnostics | **confirmed by proof S10** | typed allowlist, path tokens, codes instead of free text, fail-closed final check, atomic write, zip round trip clean |
| AMS-Q17 | not in this spike | |

## Gate GT-06 (the part fed by SPK-9) and the Phase 0 secret policy line: proposed exit evidence

| Evidence item | Holds | Missing |
|---|---|---|
| 1. TST-S5 suite exists and passes for view models, clipboard payload, log lines, diagnostics file (export when built); accessibility-tree coverage after AMS-Q17 | partly | S7 and S10 cover view-model strings, clipboard and accessible-name strings, log lines and the diagnostics file; the toolkit behaviour for clipboard and accessibility is not tested; export is not built |
| 2. Compile-fail test: a plain `String` cannot reach a sink that takes `RedactedText` | **yes** | none (S7 `string_to_sink`) |
| 3. Closed decisions for AMS-Q30 and AMS-Q50 and the owner's yes or no on "no secret storage in MVP" | no | decision records and owner confirmation |
| 4. Log retention and rotation numbers confirmed by the owner, S8 results recorded | partly | S8 results recorded here; the owner confirmation of 8 files is open |
| 5. Document of residual risk (false negatives, same-user readability) in the secret policy | partly | the evidence is in S3, S4, S6, S7 (listed false negatives); the policy text is written by the folding step |
