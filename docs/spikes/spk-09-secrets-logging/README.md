# SPK-9 - Secrets, redaction, logging and diagnostics (desk research)

Status: research complete and hands-on proofs S1 to S10 run on 2026-12-15 on the reference host (Windows 11 Pro 23H2 (build 22631) x64, 8-core AMD Ryzen 7 6800H laptop CPU, integrated AMD Radeon GPU, 24 GB RAM) with rustc 1.100.1: all ten pass; two statements in section 3 were corrected by the proofs (the Credential Manager store crate defaults to Enterprise persistence and counts the size limit in UTF-16, so 1,280 ASCII characters), and the redaction false negatives are listed in `results.md`. Results, numbers and per-recommendation status are in `results.md`; the proof code is in `spikes/platform-store/`. Where a proof contradicts a statement below, the recommendation table in section 8 and `results.md` take precedence. Tags: **documented**, **source-read**, **inference**. Date of research: 2026-12-15. Crate versions are the crates.io `max_stable_version` on that date.

Scope note: the roadmap lists AMS-Q17 (accessibility implementation and test method in Slint) under SPK-9. The Slint accessibility part is out of scope for this document. **AMS-Q17 is not answered here** and remains open for the SPK-9 remainder. The one overlap is that accessible names and the clipboard are redaction sinks (section 4).

Companion files: `proof-procedure.md` (proofs S1 to S10) and `results.md` (results of the runs).

## 1. Questions answered

| Id | Question | Section |
|---|---|---|
| AMS-Q30 | Secret handling types and redactor placement | 3, 4 |
| AMS-Q50 | Diagnostics, logging and crash reporting stack | 5, 6, 7 |

Gate served: part of GT-06 (TST-S5 redaction) and the Phase 0 exit line "Secret and snapshot policies are documented". Fixed rules: INV-18 (redaction in UI, logs, diagnostics, exports, crash reports, clipboard and accessible names; one central policy), INV-33 (logs and errors take stable codes plus pre-redacted fields; no raw exception persisted by default; content diagnostics and exports stay unavailable until a central redactor and adversarial tests exist), INV-31 (no credential column in the store), INV-16 (raw views redacted by default). The introduction says that for credentials AMS keeps only presence and a reference category, never a value.

## 2. Does AMS need to store secrets at all?

The pack's own statements say no for the MVP: persistence "never a secret vault"; credential bindings keep "only presence and a reference category"; MCP connection tests (the likely first need for a secret in use) are separate, gated and deferred (AMS-Q38, INV-27 "no automatic credential reuse"); the skills runner runs under the user's own environment. The candidates that could change this are an optional token for private skill sources (AMS-Q39) and a future connection test.

Recommendation: **no secret storage in the MVP.** Define the `SecretStore` trait and its Windows implementation only when a concrete use case lands, so the design in section 3 is a ready answer, not MVP scope. This also removes the most dangerous bug class (AMS holding a user's tokens). Confidence: high. Product owner confirmation needed (it matches Phase 1: "credential-store and release-packaging ports only when a use case needs them").

## 3. Windows secret stores, if a use case appears (AMS-Q30, part 1)

### 3.1 Credential Manager

Documented facts:

- A credential has a target name (up to 32,767 characters, case-insensitive), a user name (up to 513 characters), a comment (up to 256 characters) and a blob of **at most 2,560 bytes** (`CRED_MAX_CREDENTIAL_BLOB_SIZE`, 5*512) [K1].
- Persistence types: session, local machine, enterprise. Enterprise persists for all later logon sessions on this computer and is "visible to other logon sessions of this same user on this same computer and to logon sessions for this user on other computers" [K1]. Local machine persistence stays on this computer.
- `CredWrite` creates a credential or replaces one with the same target name and type [K2].
- The `keyring` crate 4.2.0 (2026-08-29) is now a thin layer: applications are told to depend on `keyring-core` 1.1.0 and a specific store crate instead [K3], [K4]. The Windows store is `windows-native-keyring-store` 1.1.0 (MIT or Apache-2.0, rust-version 1.88, 2026-05-24) [K5].
- Its documentation says: each entry is a generic credential; the default persistence is **Enterprise** unless a `persistence` modifier of `Session`, `Local` or `Enterprise` is given at creation; service and user names are joined with a delimiter (default `.`) so different pairs can collide; and "operating on the same entry from different threads does not reliably sequence the operations", so one entry must not be accessed from several threads at once [K5].
- Credentials are protected by the user's logon; any process running as that user in that logon session can ask for a generic credential (inference: it is the design of the store, not a documented boundary against same-user malware; S6 records what a second process can read).

Consequences for AMS: set persistence to **Local** explicitly; use an AMS-specific target-name prefix and forbid the delimiter inside service names; serialize access to each entry on one thread; reject secrets over 2,560 bytes (or store those as in 3.2); never log the target name together with a value; and accept that the store gives confidentiality against other users and offline disk access, not against same-user code.

### 3.2 DPAPI

`CryptProtectData` encrypts a blob under a key derived from the user's logon credentials; normally only that user, on that computer, can decrypt it (roaming profile users can decrypt on other computers); `CRYPTPROTECT_LOCAL_MACHINE` makes any user on the machine able to decrypt, so AMS must not use it; optional entropy binds the blob to an application secret; the function adds a MAC against tampering; the prompt-structure flow is deprecated and scheduled for removal in April 2027, so AMS passes `NULL` [K6]. It has no 2,560-byte limit, so a DPAPI-protected file in the AMS data directory suits larger secrets. Options for calling it: the `windows` crate 0.101.0 (`CryptProtectData` and `CryptUnprotectData` in the cryptography module; confirm feature name in S5), or `windows-dpapi` 0.2.0 (MIT or Apache-2.0, 140,500 downloads, 2026-03-12 [A1]), a small crate that adds one more dependency to audit for two function calls.

### 3.3 Comparison

| Option | Size limit | Same-user process can read | Roams | Dependency cost | Fit |
|---|---|---|---|---|---|
| No storage (MVP) | n/a | n/a | n/a | none | **Recommended now** |
| Credential Manager via `keyring-core` + `windows-native-keyring-store`, persistence Local | 2,560 bytes | yes (inference) | no with Local | two crates, small | Tokens and passwords later |
| Credential Manager via `windows` crate `CredWriteW` and `CredReadW` | 2,560 bytes | yes | no with Local | already planned dependency | Possible; more unsafe code than the store crate |
| DPAPI-protected file in `%LOCALAPPDATA%` | none | yes (same user) | no (machine-bound unless roaming profile) | `windows` crate | Large or structured secrets |
| Own encryption with a key in the database | none | yes | n/a | crypto code | Rejected: the key would sit next to the data |

Recommendation (AMS-Q30, store): none now. When needed, `keyring-core` plus `windows-native-keyring-store` with `Local` persistence for values up to 2,560 bytes; DPAPI through the `windows` crate for anything larger; both behind one `SecretStore` trait that returns `SecretString` and never exposes target names to UI or logs. Confidence: medium (the Windows APIs are documented; the keyring crate family is new in its split form and S1 to S4 must prove its behaviour).

## 4. Secret types and the central redactor (AMS-Q30, part 2)

### 4.1 Where secret-like text enters AMS

AMS does not hold secrets deliberately, but it **reads client files that contain them**: environment values, header values, tokens and passwords inside MCP definitions and settings. Those bytes exist in memory in parsed documents (SPK-6), and flow toward six sinks: UI text, clipboard, accessible names, logs, diagnostics and exports, and crash output (INV-18).

### 4.2 Options for types

| Option | What it prevents | What it does not |
|---|---|---|
| `secrecy` 0.10.3 `SecretString` and `SecretBox<T>` | Documented goals: explicit access through `ExposeSecret`, no accidental leak through debug logging, zeroization on drop through `zeroize`; no `Serialize` unless a marker trait is implemented; `forbid(unsafe_code)`, no `mlock` [S1] | Does not decide **which** strings are secrets; zeroization does not reach copies already made by the parser, the clipboard or the UI toolkit; last release 2024-10-09 [A1] |
| `zeroize` 1.9.2 directly | Memory wiping for chosen buffers | No formatting protection |
| `secrets` 1.3.0 (mlock and guard pages) | Stronger memory protection [S1 mentions it as the alternative] | libc and `std` dependency, heavier, little benefit for text that is also shown redacted in the UI |
| Own newtypes: `SensitiveText` (value found in a sensitive position or matching a pattern: `Debug` and `Display` print a fixed marker, no `Serialize`, no `Clone` unless needed, explicit `reveal(&RevealGrant)`), and `RedactedText` (a string proven safe to emit: only the redactor can construct it) | A compile-time rule: sinks accept `RedactedText` and stable codes, not `String` | The classification can still be wrong (false negatives remain, as the pack accepts) |

Recommendation: **own newtypes as the model, `secrecy` and `zeroize` as the implementation of `SensitiveText` internals.** Concretely:

- `SensitiveText` wraps a `SecretString`; `Debug` and `Display` print `[redacted]`; there is no `Serialize`; `reveal` needs a `RevealGrant` that only the explicit "reveal" user action creates (FR-RAW-1: "explicitly reveal sensitive values only if needed"), is time-bounded and is never available to logging or diagnostics.
- `RedactedText` is the only type the presenter, clipboard helper, accessible-name builder, logger field helper, diagnostics writer and exporter accept. Its constructor is private to the redaction module, so "unredacted string reaches a sink" fails to compile, which is the structural half of TST-S5.
- Slint property values are strings, so the type boundary ends at the view-model layer: the presenter builds view models from `RedactedText` only, and the one conversion to the toolkit string type lives in one function that takes `RedactedText`. A grep-style lint (`deny` test) forbids that conversion anywhere else. That conversion point is where the accessible-name rule also lands (the accessibility method itself stays open under AMS-Q17).

### 4.3 Redactor placement

Options named by the pack: at adapter output, or at the presenter boundary; plus a central component.

Recommendation: **one policy, applied twice.** The policy (a `RedactionPolicy` value: sensitive key names, value patterns, URL user-info rule, header names, length and entropy hints, per-surface path rules loaded from the capability data) lives in a core crate and has one engine. It is invoked (1) at the adapter output boundary, where structural knowledge is best (a field known to be an environment value or header becomes `SensitiveText` even if its content looks harmless), and (2) at every sink constructor of `RedactedText`, where free text (error messages, command lines, paths, raw views) is scanned again. Adapters never contain their own patterns (adapter purity, AMS-Q11); they receive classification data from the policy. Residual risk, accepted by the pack: false negatives for unknown secret shapes. Mitigation: metadata-only defaults for diagnostics and exports (INV-33), reveal gated by user action, and TST-S5 adversarial tests (nested secrets, argument and header values, accessibility tree, clipboard, diagnostics, export).

Pattern engine: the `regex` crate 1.13.2 (MIT or Apache-2.0) with a small curated set (private key blocks, bearer and basic authorization values, URL user-info, well-known token prefixes, long base64 or hex runs in sensitive keys). Do not invent a large pattern list in the MVP: rely first on **position-based** classification (key names and known field positions) and use patterns as the second net.

External scanners (for the fixture secret scan of GT-04 and a CI check, not for runtime): `gitleaks` v8.30.1 (MIT, released 2026-03-21) and `trufflehog` v3.100.1 (AGPL-3.0, 2026-11-23) per the GitHub API [G1]. AGPL-3.0 makes `trufflehog` unsuitable to bundle; running either as a developer tool is a separate licensing question for the owner. Evaluate `gitleaks` in SPK-2 or GT-04; not studied further here.

Confidence: high that placement must be central policy with typed sinks; medium on pattern details (needs S7 with adversarial fixtures).

## 5. Logging stack (AMS-Q50, part 1)

Documented facts:

- `tracing` 0.1.45 and `tracing-subscriber` 0.3.24 (both MIT) are current; `tracing-appender` 0.2.6 (MIT, 2026-12-15) provides rolling files and a non-blocking writer [A1].
- `RollingFileAppender::builder()` supports `rotation` (the default is never), a filename prefix and suffix, `max_log_files` (default none; "keeps the last n log files", candidates must match prefix or suffix, "exact number can dip below the maximum, so to retain m files specify m + 1"), and `build(dir)` returns a `Result` rather than panicking [N1].
- `tracing_appender::non_blocking` writes on a dedicated worker thread through a fixed-capacity queue; when the queue is full, new lines are **dropped** unless the builder is configured for backpressure; the returned `WorkerGuard` flushes on drop and must be bound to a named variable (not `_`) [N2].
- `tracing-appender` depends on `time` and `crossbeam-channel` [A1].
- The `FormatFields` trait in `tracing-subscriber` formats event and span fields to a `Writer`; it is the extension point to wrap or replace field formatting [N3].

Options:

| Option | Fit |
|---|---|
| `tracing` + `tracing-subscriber` `fmt` layer + `tracing-appender` daily rotation with `max_log_files`, non-blocking writer | Structured fields, spans around operations, one dependency family; rotation and retention built in; log lines can be dropped under load (acceptable for logs; audit and journal live in the database, never in logs) |
| `log` 0.4.35 + `fern` 0.7.1 or `flexi_logger` 0.32.1 (MSRV 1.91) | Simpler API; weaker structured fields; no span context for cancellable operations |
| Custom writer | Not needed |

Recommendation: **`tracing` family**. Configuration proposal (to confirm in S8): daily rotation, prefix `ams`, suffix `log`, `max_log_files(8)` (so seven full days plus the current one, using the documented m + 1 rule), directory `%LOCALAPPDATA%\AgentMindStudio\logs\` (SPK-4 layout), default level `info` (debug only through an explicit setting, still redacted), no ANSI colours in files, `WorkerGuard` stored in the application state and flushed at clean exit (TST-49). The pack requires logs to carry **stable codes plus pre-redacted fields** (INV-33): provide macros or helper functions `log_event(code, fields: &[SafeField])` where `SafeField` can only be built from `RedactedText`, numbers, booleans and enums. A `FormatFields` wrapper that scans string values with the central redactor is **defence in depth**, not the primary control: if it ever alters a value the test suite reports the call site as a bug. Raw error text from third-party libraries (I/O errors that embed paths, parser errors that quote content) is mapped to stable codes before it reaches a log call; paths appear as tokens. Confidence: high for the stack, medium for the exact rotation numbers (owner may prefer a different retention).

Log files hold user-identifying metadata (operation codes, tokens for paths, versions) but no content or secrets by construction. They are created under the per-user local data directory and inherit its access rights (inference; verify with `icacls` in S8).

## 6. Panic and crash handling (AMS-Q50, part 2)

Options:

| Option | What it records | Risk to INV-33 and INV-18 |
|---|---|---|
| Default panic output to stderr | Message, location, optional backtrace | Message may contain content; stderr is usually lost for a window application |
| `std::panic::set_hook` that logs a stable code (`panic`), the source location (file and line) and the thread name, never the payload text or backtrace by default | Enough to find the site | Low |
| `human-panic` 2.0.8 style report files | Writes a report file for the user | Report content must be audited; adds a dependency |
| Minidump writers (`crash-handler`, `minidumper` 0.11.0 [A2]; Windows MSVC x86_64 supported by that project) | Process memory snapshot | **High**: a minidump of a process that parses client files may contain secrets, paths and file content; cannot be redacted afterwards |
| Hosted crash service (`sentry` 0.49.6, MIT) | Remote report | Network call, consent, redaction obligations; Phase 8 line "opt-in privacy-preserving crash reporting" in the roadmap |

Recommendation: **MVP: panic hook that writes a single log record with a stable code, location and a short random incident id, then lets the process end through the normal path where possible; no minidump, no remote reporting.** The incident id is also shown in the UI so the user can quote it. Opt-in crash reports belong to Phase 8 and need their own design review: a minidump is excluded unless the owner accepts memory-content exposure with explicit consent, because redaction cannot be applied to memory. The startup recovery path (operations in interrupted states become `recovery_required`) is AMS's crash story for data, independent of reporting. Confidence: high.

## 7. Diagnostics bundle without secrets (AMS-Q50, part 3)

Pack rules: Phase 1 delivers a **metadata-only** diagnostics export with no content and no secrets; "content diagnostics and all exports stay unavailable until a central redactor and adversarial tests exist" (INV-33, TST-S5); snapshot bytes never enter diagnostics (INV-32).

Design:

1. The bundle is built from a typed `DiagnosticsReport` struct whose fields are an allowlist: product and adapter versions, OS version and build, toolchain-independent build id, schema step number, counts of installations, sources and observations by parse-status code, operation counts by state, the most recent stable error codes with counts, timing summaries, capability evidence per surface (code values), setting names with non-secret values, and path **tokens** instead of resolved user paths (`%USERPROFILE%` style tokens, SPK-6 rules, AMS-Q22), because resolved paths carry the user's name.
2. No raw log files in the default bundle. An optional "include logs" choice is available only once logs are proven pre-redacted by S7 and TST-S5; it then copies the rolled files after running the redactor over every line and storing the result separately (the originals are never modified).
3. Output is one UTF-8 JSON file, plus a plain-text summary, optionally zipped (the `zip` crate 9.9.0, MIT, rust-version 1.89 [A1], only if a single archive is wanted; a folder works too). Zipping adds no confidentiality; it is a convenience.
4. Before writing: run the redactor over the serialized JSON as a final net; if any match is found, **fail the export with a stable code and write nothing**, rather than writing a partially redacted file (fail closed).
5. The user sees a preview of exactly what will be exported before it is written and chooses the destination (a save dialog, SPK-1 AMS-Q26); AMS never uploads it.
6. The export uses the same bounded file writer and atomic replace as everything else (SPK-3); the bundle itself is a normal file the user can inspect.

Confidence: high for the metadata-only allowlist design; medium for "include logs" until S7.

## 8. Recommendation summary

| AMS-Q | Recommendation | Confidence | Proof status (2026-12-15) |
|---|---|---|---|
| AMS-Q30 store | No secret storage in MVP; later Credential Manager (`keyring-core` 1.1.0 + `windows-native-keyring-store` 1.1.0, persistence **Local**, serialized per entry, 2,560-byte limit) and DPAPI via `windows` crate for larger blobs | high (no storage now), medium (later design) | **confirmed** by proof S1, S2, S3, S4, S5 with changes: persistence must be explicit (default is Enterprise); limit is 1,280 ASCII characters (UTF-16) |
| AMS-Q30 types | `SensitiveText` over `secrecy` 0.10.3 `SecretString` and `zeroize`; `RedactedText` as the only sink input; no `Serialize` on secrets | high | **confirmed** by proof S6, S7 |
| AMS-Q30 placement | One policy and engine in core; classify at adapter output and again at every sink constructor; position-based classification first, `regex` patterns second; external scanner only as a developer and CI tool | medium-high | **confirmed** by proof S7 (false negatives listed in results.md) |
| AMS-Q50 logging | `tracing` 0.1.45 + `tracing-subscriber` 0.3.24 + `tracing-appender` 0.2.6, daily rotation, `max_log_files(8)`, non-blocking writer with guard held, stable codes and typed safe fields, redacting `FormatFields` wrapper as a safety net | high / medium (numbers) | **confirmed** by proof S8 (default queue is lossy under a flood: 64 percent dropped at 1,000,000 events from 4 threads) |
| AMS-Q50 crashes | Panic hook logs code, location, incident id only; no minidumps or remote reports in MVP; opt-in design deferred to Phase 8 | high | **confirmed** by proof S9 |
| AMS-Q50 diagnostics | Typed allowlist report, path tokens, no logs by default, fail-closed final redaction check, user preview, JSON plus summary | high | **confirmed** by proof S10 |
| AMS-Q17 | Not answered (excluded from this task) | n/a | not in this spike |

## 9. What still needs hands-on proof

| Id | Proof | Settles | Outcome |
|---|---|---|---|
| S1 | `keyring-core` + `windows-native-keyring-store` write, read, delete round trip with persistence Local, 2,560-byte limit and 2,561-byte failure, delimiter collision, concurrent access | AMS-Q30 later store | pass (two corrections) |
| S2 | Inspect the entry in Credential Manager UI and `cmdkey /list` (target names only, never print values); confirm persistence label | persistence choice | pass |
| S3 | A second process as the same user reads the entry (shows the same-user limit) | documented residual risk | pass |
| S4 | Credential Manager versus DPAPI file round trip, entropy parameter, tamper test (flip one byte, decryption must fail) | AMS-Q30 | pass |
| S5 | `windows` crate feature name for `CryptProtectData` and `CredWriteW`; build check | dependency recipe | pass |
| S6 | Leak test: store a sentinel, run the process under a memory scan for the sentinel after drop (documents what `zeroize` achieves and does not) | honest statement of memory protection | pass |
| S7 | Redaction adversarial suite (TST-S5 seed): nested secrets, URL user-info, header and argument values, unicode lookalikes, split across lines, values in error text, clipboard payload, accessible-name strings, diagnostics JSON, log lines | AMS-Q30 placement | pass (pattern-only misses listed) |
| S8 | Rolling log: rotation at midnight (simulate by constructing the appender with a fixed clock where possible, or by `Rotation::MINUTELY` in the test), `max_log_files` count after N rotations, ACL of the log directory, guard flush at clean exit, drop counter under a flood | AMS-Q50 logging | pass |
| S9 | Panic hook: panic in a worker thread and in the UI thread, log record content, incident id shown, process exit path; no payload text in the log | AMS-Q50 crashes | pass |
| S10 | Diagnostics build from a fixture with planted secrets: export fails closed on a planted secret in a field that slipped past the allowlist, succeeds otherwise; byte-compare shows no sentinel | AMS-Q50 diagnostics | pass |

## 10. Proposed gate exit evidence

1. TST-S5 suite exists and passes for UI view models, clipboard payload, log lines, diagnostics file and (when built) export, using the planted-secret fixtures; accessibility-tree coverage is added when AMS-Q17 closes.
2. A compile-fail test shows a plain `String` cannot be passed to a sink function that takes `RedactedText`.
3. Written closed decisions for AMS-Q30 and AMS-Q50 and the owner's yes or no on "no secret storage in MVP".
4. Log retention and rotation numbers confirmed by the owner, S8 results recorded.
5. A document of the residual risk (false negatives, same-user readability of Credential Manager and DPAPI data) in the pack's secret policy.

Status after the proofs of 2026-12-15 (details in `results.md`): item 2 holds (compile-fail test for a plain `String` and for `SecretString`, plus `Serialize` and raw log fields); item 1 holds in part (view-model strings, clipboard and accessible-name strings, log lines and the diagnostics file are covered, toolkit behaviour for clipboard and accessibility and the export are not); item 4 holds in part (S8 results recorded, the owner's confirmation of 8 files is open); item 5 holds in part (evidence for the residual-risk document is in S3, S4, S6 and S7); item 3 is open (decision records, the owner's yes or no on "no secret storage in the MVP").

## 11. Sources (all read 2026-12-15)

- [K1] https://learn.microsoft.com/en-us/windows/win32/api/wincred/ns-wincred-credentialw
- [K2] https://learn.microsoft.com/en-us/windows/win32/api/wincred/nf-wincred-credwritew
- [K3] https://docs.rs/keyring/4.2.0/keyring/
- [K4] https://raw.githubusercontent.com/hwchen/keyring-rs/master/README.md
- [K5] https://docs.rs/windows-native-keyring-store/1.1.0/windows_native_keyring_store/
- [K6] https://learn.microsoft.com/en-us/windows/win32/api/dpapi/nf-dpapi-cryptprotectdata
- [S1] https://docs.rs/secrecy/0.10.3/secrecy/
- [N1] https://docs.rs/tracing-appender/0.2.6/tracing_appender/rolling/struct.Builder.html
- [N2] https://docs.rs/tracing-appender/0.2.6/tracing_appender/non_blocking/index.html
- [N3] https://docs.rs/tracing-subscriber/0.3.24/tracing_subscriber/fmt/trait.FormatFields.html
- [G1] GitHub REST API, https://api.github.com/repos/gitleaks/gitleaks and https://api.github.com/repos/trufflesecurity/trufflehog (licence, latest release)
- [A2] https://raw.githubusercontent.com/EmbarkStudios/crash-handling/main/README.md (supported targets table lists x86_64 pc-windows-msvc)
- [A1] crates.io API, https://crates.io/api/v1/crates/{name}, values on 2026-12-15: keyring 4.2.0, keyring-core 1.1.0, windows-native-keyring-store 1.1.0, windows-dpapi 0.2.0, windows 0.101.0, secrecy 0.10.3 (2024-10-09), zeroize 1.9.2, secrets 1.3.0, tracing 0.1.45, tracing-subscriber 0.3.24, tracing-appender 0.2.6, log 0.4.35, fern 0.7.1, flexi_logger 0.32.1, human-panic 2.0.8, minidumper 0.11.0, crash-handler 0.8.1, sentry 0.49.6, regex 1.13.2, zip 9.9.0; dependency list from the crates.io API dependency endpoint of tracing-appender 0.2.6
