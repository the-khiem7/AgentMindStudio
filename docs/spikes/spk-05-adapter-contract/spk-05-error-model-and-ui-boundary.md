# SPK-5 - Error model and the Slint to service boundary

Status: desk research written 2026-12-15, then proven hands-on on 2026-12-15 on the reference host (toolchain and crate versions in `spk-05-adapter-contract.md`, section 9A; Slint 1.19.1 for P5-14 and P5-15). Results of P5-8 to P5-16 are in section 5A. Companion of `spk-05-adapter-contract.md`. Code sketch: `spikes/adapter-contract/crates/ams-adapter-api/src/error.rs`, `crates/ams-viewmodel`, `crates/ams-service-api`. This document recommends; the product owner decides.

## 1. Questions answered

| Question | Subject |
|---|---|
| AMS-Q14 | Error model across layers (error derive crate, developer context crate, code enum plus message catalogue, redaction types) |
| AMS-Q7 | UI to service messaging and authority enforcement |

Related but owned elsewhere: AMS-Q30 (redactor placement, SPK-9), AMS-Q5 and AMS-Q6 (concurrency and process model, SPK-3), AMS-Q16 and AMS-Q23 (Slint components and tables, SPK-1 and SPK-10). Where this document depends on them it says so.

## 2. Error model (AMS-Q14)

### 2.1 Requirements taken from the pack

- INV-13: adapter errors are structured and secret-safe; fifteen stable codes; fields carry only bounded non-secret metadata; raw source, headers, environment values and tokens never appear in messages or generic logs.
- INV-15: every actionable error answers four questions (what failed, what was protected or restored, the cause if known, the safe next action) and shows no stack trace, command environment, token or config content.
- INV-33: logs and errors take stable codes plus pre-redacted fields; raw exceptions are developer-only and transient.
- AMS-D11: errors are structured and secret-safe.

### 2.2 Options

| Option | Fit |
|---|---|
| `thiserror` enum per crate, each variant mapped to a stable code (recommended) | Typed, no runtime cost, derive keeps `Display` next to the variant |
| `anyhow` everywhere | Loses the type, so no exhaustive code mapping; `{:?}` prints the whole chain, which can carry values |
| `anyhow` at the edge only (recommended in combination) | Fine in the binary and the task runner, where the error is turned into a code and exit status |
| `miette` | Built to render source snippets with labels; that is the opposite of INV-33. Rejected |
| `snafu` or hand-written enums | Not evaluated in this spike; no reason found to prefer them |
| Code enum plus message catalogue for user text (recommended in combination) | Keeps English text out of the enums and in one file (AMS-Q27 recommendation: English only for MVP, strings in one place) |
| Redaction wrapper types (`Redacted<T>`, `SafeText`) | Required as a second line of defence; placement belongs to SPK-9 |

Crate versions on crates.io on 2026-12-15: thiserror 2.0.21 (MIT OR Apache-2.0, MSRV 1.77), anyhow 1.0.105 (MIT OR Apache-2.0, MSRV 1.68), miette 7.6.0 (last release 2025-04-27).

### 2.3 Recommended structure

1. One small crate with no dependencies, `ams-diag` (name proposed), holds the vocabulary every layer shares: `CodeId`, `Layer`, the `Coded` trait (`fn code(&self) -> CodeId`), `BoundedName`, `SafeField`. In the sketch `BoundedName` and `ErrorCode` live in `ams-adapter-api` for brevity; they move here.
2. Each crate defines its own `thiserror` enum: `AdapterError` (15 INV-13 codes), `PlatformError`, `StoreError`, `ServiceError`. A crate never returns another crate's error type in its public API; conversion happens with `From` at the crate that calls down.
3. Codes have the form `AMS-<LAYER>-<NNN>` (`ADP`, `PLT`, `STO`, `SVC`, `OPS`, `GWY`). The adapter set is `AMS-ADP-001` to `AMS-ADP-015` in the order of INV-13 (table in section 3). Codes are append only and never reused. A test asserts uniqueness and that `as_str` is injective.
4. No variant carries a free `String`. Allowed field types: integers, `&'static str` from a closed set, `BoundedName` (at most 64 characters from `[A-Za-z0-9_.@/-]`, anything else replaced), `ParseDiag { line, column, kind }`, a relative tokenized path type. Rust has no way for a test to inspect field types, so this rule is enforced by code review plus the sentinel test in section 5.
5. Display text is built from the code and the allowed fields only. It is a developer message, not the dialog text.
6. User text comes from a catalogue in the service crate: `fn present(&dyn Coded, &SafeContext) -> UserFacingError { code, what_failed, what_was_protected, cause, next_action }`. A `match` over every code without a wildcard arm makes a missing four-part text a compile error. The example in INV-15 ("Kilo configuration changed after this plan was created. Nothing was written. Rescan the target and review a new plan.") maps to `AMS-ADP-013` (external change).
7. `anyhow` appears only in `ams-app` (binary), `xtask` and test helpers, never in a library crate's public signature. There `.context("static text")` is allowed and `.with_context(|| format!(...))` is not, because a formatted context can embed a path or a value. Whether `anyhow::Context::with_context` can be put on a clippy `disallowed-methods` list is not verified (trait method paths); proof P5-8.
8. Warnings are not errors: a malformed source yields a parse state plus `SafeWarning { code, subject, diag }` and the scan continues (TST-9, TST-37). `Err` is for contract faults and failed operations.
9. Panics: workspace lints deny `unwrap_used`, `expect_used` and `panic`. The service thread wraps each command in `catch_unwind`, drops the panic payload (its message can contain values) and reports `AMS-SVC-001` internal failure with the operation id. Final crash reporting is SPK-9 (AMS-Q50).

### 2.4 Parser errors must be dropped, not formatted

Two facts found in documentation make this a hard rule:

- `toml_edit::TomlError`'s `Display` prints the offending source line with a caret and the message ("TOML parse error at line 1, column 10 | 1 | 00:32:00.a999999 ..."). The type also exposes a span (https://docs.rs/toml_edit/latest/toml_edit/struct.TomlError.html, read 2026-12-15). A line of a Codex `config.toml` can be a credential binding, so the adapter must read the span and discard the error.
- serde errors are built from `serde::de::Unexpected`, whose `Str(&str)` variant carries the unexpected text (https://docs.rs/serde/latest/serde/de/enum.Unexpected.html, read 2026-12-15). Typed deserialization that fails on a wrong type can therefore embed a value in `to_string()`.

Rule: an adapter converts a parser error into `ParseDiag { line, column, kind }` using only position data and a `kind` chosen from a closed list ("toml syntax", "jsonc syntax", "front matter unterminated", ...), then drops the error. Adapters should avoid typed `Deserialize` on client documents altogether and walk the parsed tree, as the sketch does, so there is no serde error type to leak. The line and column are converted from a byte offset by a helper that reads the source bytes already in memory. Line and column of a malformed file are not secret.

### 2.5 Redaction types

`Redacted<T>` (Debug prints a fixed marker, no `Display`, no `Serialize`) and `SafeText` (a string that passed the central redactor) are the two wrappers the sketch uses. `secrecy` 0.10.3 (Apache-2.0 OR MIT, last release 2024-10-09) is a candidate for the first; the decision belongs to SPK-9. The error rule above does not depend on it: errors hold no value types.

## 3. Adapter error catalogue (INV-13)

| Code id | Enum variant | INV-13 name | Typical source |
|---|---|---|---|
| AMS-ADP-001 | ContractMismatch | contract mismatch | descriptor major version differs |
| AMS-ADP-002 | VersionUnverified | version unverified | client version outside verified range (warning by AMS-D10) |
| AMS-ADP-003 | SourceNotFound | source not found | absent client or root (valid empty state, TST-38) |
| AMS-ADP-004 | SourceUnreadable | source unreadable | permission, lock, too large |
| AMS-ADP-005 | SourceMalformed | source malformed | parse failure (TST-9) |
| AMS-ADP-006 | SchemaUnsupported | schema unsupported | unknown file-level schema |
| AMS-ADP-007 | ArtifactUnsupported | artifact unsupported | artifact kind not modelled |
| AMS-ADP-008 | WriteUnsupported | write unsupported | no write table in the row |
| AMS-ADP-009 | WriteBlocked | write blocked | policy, permission, managed layer |
| AMS-ADP-010 | LossyWriteBlocked | lossy write blocked | unpreservable shape (INV-6) |
| AMS-ADP-011 | PreservationUnproven | preservation unproven | INV-7 evidence missing |
| AMS-ADP-012 | ValidationFailed | validation failed | candidate does not reparse or violates a rule |
| AMS-ADP-013 | ExternalChange | external change | hash differs from the plan precondition |
| AMS-ADP-014 | SecretRedactionFailed | secret redaction failed | redactor could not classify a field |
| AMS-ADP-015 | InternalAdapterFailure | internal adapter failure | a defect; `site` is a static string |

The sketch implements eight of the fifteen variants; the other seven are enum cases of `ErrorCode` with no payload variant yet.

## 4. UI to service boundary (AMS-Q7)

### 4.1 Requirement

The UI has no filesystem, process or network authority (sourcecode section 1.1) and receives only redacted, pre-formatted view data. Every write passes the pipeline of section 2 of the same document; Raw Config included.

### 4.2 Options

| Option | Result |
|---|---|
| Slint callbacks call application services directly through a thin presenter | Slint callbacks run on the UI thread, so any scan or parse blocks animation. Slint's documentation says to "perform the minimum amount of work in the main thread and delegate the actual logic to another thread" (https://docs.slint.dev/latest/docs/rust/slint/, read 2026-12-15). Rejected as the transport; the presenter idea survives as the conversion layer inside the UI crate |
| Message channels between the UI thread and a service thread (recommended) | UI sends intents, service sends view models back by `invoke_from_event_loop` or `Weak::upgrade_in_event_loop` |
| Command and query objects | Adopted as the shape of the messages: a closed `Command` enum (UI to service) and a closed `Event` enum (service to UI). Queries are answered by pushed snapshots, so the UI never pulls state across the boundary |
| Crate graph that keeps filesystem and process APIs out of the UI crate | Adopted as the enforcement, section 4.5 |

### 4.3 Threads and ownership

| Thread | Owns | Notes |
|---|---|---|
| UI (main) | Slint components, `VecModel`/`ModelRc`, the `Weak` handle | The event loop must run on the main thread and components must be created on it (Slint docs, same page) |
| Service | Platform ports, store, registry, adapters, transaction service, current operation | One thread, one command at a time for mutations. Scans fan out to workers (SPK-3 decides rayon, threads or tokio, AMS-Q5) |
| Workers | Bounded reads, hashing, parsing | Report to the service through a channel; check a `CancelToken` between sources |

Slint facts used (https://docs.rs/slint/latest/slint/struct.Weak.html, read 2026-12-15): `Weak<T>` implements `Send`; its `upgrade` returns a component only on the thread that created it; `upgrade_in_event_loop` queues a closure that runs on the UI thread with a strong handle, and does not run if the component is gone. Consequence: the service captures a `Weak<MainWindow>` and sends owned view-model data inside a `Send` closure. `ModelRc` and `VecModel` are built and mutated inside that closure, on the UI thread.

Not verified: whether `SharedString` is `Send`. The sketch avoids the question: view models use `String` and `Arc<[Row]>`, and the UI crate converts to `SharedString` and `ModelRc` inside the closure.

### 4.4 What crosses

Service to UI (`Event`): `Progress`, `Inventory(InventoryView)`, `PlanReady(PlanView)`, `Applied`, `Failed(UserFacingError)`.
UI to service (`Command`): `ScanAll`, `Cancel`, `OpenDetail`, `BuildPlan`, `ConfirmApply { plan, token }`, `SubmitRawEdit { item, text }`, `Shutdown`.

| Crosses | Does not cross |
|---|---|
| Owned, immutable view-model structs: strings already redacted and formatted, badge enums, counts | Domain entities, adapter types, `serde_json::Value`, parsed documents |
| Opaque ids (`ItemKey`, `PlanId`, `OpId`) the UI echoes back | Filesystem paths as values; the display form is a tokenized string (`$HOME/...`), and actions use an `ItemKey` |
| A `ConfirmToken` minted by the service when it renders the plan review | Any ability to apply without a reviewed plan (INV-2, INV-3, TST-58) |
| User-typed text for Raw Config as `String`, validated and diffed by the service | Credential values, tokens, resolved secrets (INV-17) |
| `UserFacingError` with a code and four catalogue texts | Raw exceptions, stack traces, parser messages (INV-15, INV-33) |

All text-bearing fields use `SafeText`, constructible only by the central redactor (placement: AMS-Q30). The clipboard payload and accessible names are produced from the same view-model strings, so a redaction miss cannot differ between the screen and the accessibility tree (INV-18, TST-56).

Read-only mode (AMS-Q41, SPK-3): the service rejects every mutating `Command` when the mode is read-only, in one place. The UI also hides the controls, but the rule does not depend on it.

### 4.5 Enforcing "the UI has no authority"

1. Crate graph: `ams-ui` may depend on `slint`, `ams-viewmodel` and `ams-service-api`, and nothing else from AMS. `xtask` checks the direct dependency allowlist of `ams-ui`. The transitive closure cannot be forbidden the way it is for adapters, because Slint itself links OS crates; the guard is the direct list.
2. Clippy in `ams-ui`: `disallowed-methods` for `std::fs::*`, `std::process::Command::new`, `std::env::*`, `std::net::*`, and `slint::Image::load_from_path` (a documented read-from-disk API, https://docs.slint.dev/latest/docs/rust/slint/, read 2026-12-15). Whether Slint's own `@image-url` embedding is acceptable is not a runtime question: images are compiled in.
3. `ams-service-api` exports a `ServiceHandle` with `try_send(Command)` and no other capability. There is no generic "run this closure on the service".
4. `ams-viewmodel` has no dependency, so it cannot carry an OS type.
5. A test enumerates the `Command` enum and asserts that no variant carries a path, a command line or a secret type (written as an exhaustive `match` in a test; a new variant fails to compile until classified).

### 4.6 Back pressure, coalescing, cancellation

- Command channel: bounded `std::sync::mpsc::sync_channel` (capacity 64 proposed); the UI uses `try_send` and shows a busy state on failure. The UI thread never blocks on the service.
- Events to the UI go through the Slint event-loop queue, which the documentation describes as an internal queue (no bound is documented). Progress is therefore coalesced on the service side: an `AtomicU64` "latest progress" cell and at most one pending UI closure, refreshed at roughly 30 Hz. Inventory snapshots carry a `generation`; the UI drops older generations.
- Cancellation: `Command::Cancel { op }` flips the operation's `CancelToken`; workers check it between sources and the service reports `Failed` or a cancelled `Progress` end state. A running mutation is not cancellable once the pipeline has passed the snapshot step; the service finishes or recovers (state machine in the introduction, section 3.7).
- One running mutating operation at a time is assumed here; AMS-Q5 confirms.
- Large lists: the service sends an `Arc<[InventoryRow]>` snapshot and the UI replaces the model contents; incremental diffs are an optimization for SPK-1 and SPK-10 to size (AMS-Q23).

### 4.7 If the process model changes

If SPK-3 chooses a separate worker executable for risky work (AMS-Q6), `Command` and `Event` are plain owned enums and can gain `serde` derives with no redesign, because they never held handles or references. The UI-to-service channel itself stays in process.

## 5. Proof procedures

Each procedure ran on 2026-12-15; results in section 5A.

| Id | Procedure | Expected result |
|---|---|---|
| P5-8 | Add a clippy rule for `anyhow::Context::with_context` in a scratch crate and call it | the lint fires, or the rule is replaced by a code-review rule |
| P5-9 | Sentinel test. Build every `AdapterError` variant (and every `SafeWarning`) from inputs containing the literal `AMS_SENTINEL_SECRET_7f3a`, then check `to_string()`, `format!("{e:?}")` and `serde_json::to_string` | no output contains the sentinel; test fails if a variant gains a `String` field fed from input |
| P5-10 | Parser-error test: feed a TOML file `token = "AMS_SENTINEL_SECRET_7f3a" !` and a JSONC file with a stray token through both adapters | `ReadOutput.warnings` holds code and line/column only; no output contains the sentinel |
| P5-11 | Typed-deserialize leak check: `serde_json::from_str::<u32>("\"AMS_SENTINEL_SECRET_7f3a\"")`, print the error | confirm whether the value appears; the result decides whether typed `Deserialize` on client files is banned outright |
| P5-12 | Code uniqueness test over every layer enum | no duplicate or reused code |
| P5-13 | Catalogue completeness: exhaustive `match` over all codes in `present()` | compiles; deleting an arm breaks the build |
| P5-14 | Boundary smoke on Slint (needs SPK-1 skeleton): a worker thread sends 10 000 `Progress` events at full speed through the coalescer while the UI animates | UI frame time stays within the SPK-1 budget; at most about 30 UI closures per second queued |
| P5-15 | Authority tests: `cargo run -p xtask -- ui-deps` fails when `ams-ui` gains `ams-platform`; clippy fails on `std::fs::read` in `ams-ui` | both fail as expected; revert |
| P5-16 | Confirm-token test: send `ConfirmApply` with a stale or missing token | service rejects with a coded error; nothing is written (TST-32, TST-58) |

## 5A. Proof results (reference host, 2026-12-15)

Host and toolchain as in `spk-05-adapter-contract.md`, section 9A (Windows 11 Pro 23H2 build 22631 x64, 8-core AMD Ryzen 7 6800H, 24 GB RAM, display scale 100%; rustc 1.100.1). Tests are in `spikes/adapter-contract/crates/ams-proofs/tests/p5_errors.rs`; the Slint smoke test is `spikes/adapter-contract/crates/ams-ui`.

| Proof | Command | Outcome | Observed |
|---|---|---|---|
| P5-8 | `cd scratch-probes; cargo clippy -- -D warnings` with `disallowed-methods = [{ path = "anyhow::Context::with_context" }, ...]` | pass | `error: use of a disallowed method anyhow::Context::with_context` on the formatted-context call; the `.context("static text")` call in the same crate is not flagged. Trait method paths work in `disallowed-methods` (anyhow 1.0.105). |
| P5-9 | `cargo test -p ams-proofs --test p5_errors` | partial | Every one of the 8 implemented `AdapterError` variants was built. The four variants with only integers, positions and `&'static str` fields cannot carry the sentinel. The four variants with a `BoundedName` field print the sentinel when the sentinel is passed as the name: `BoundedName::new("AMS_SENTINEL_SECRET_7f3a")` keeps it unchanged, because the sentinel is within 64 characters of `[A-Za-z0-9_.@/-]`. The type bounds length and charset; it cannot tell a key from a value. With client files that hold the sentinel as an environment value, a header value or a token (Codex `env`, Kilo `environment` and `headers`), neither the `ReadOutput` Debug text nor `serde_json::to_string(&warnings)` contains it; only key names appear (`API_KEY`, `Authorization`). Seven of the 15 codes still have no variant (`SafeWarning` carries the code). |
| P5-10 | same | pass | TOML `token = "AMS_SENTINEL_SECRET_7f3a" !` gives one warning `{"code":"SourceMalformed","subject":null,"diag":{"line":1,"column":36,"kind":"toml syntax"}}`; JSONC with a stray `?` after a value gives `{"line":2,"column":35,"kind":"jsonc syntax"}`. Neither the warning JSON nor the Debug output contains the sentinel. Control: `toml_edit::TomlError`'s `Display` does contain the whole source line with the sentinel; jsonc-parser's `ParseError` text ("Unexpected token on line 2 column 35") did not quote source in this case, but the adapter drops it anyway. |
| P5-11 | same | pass (leak confirmed) | `serde_json::from_str::<u32>("\"AMS_SENTINEL_SECRET_7f3a\"")` fails with `invalid type: string "AMS_SENTINEL_SECRET_7f3a", expected u32 at line 1 column 26`. `toml_edit::de::from_str` on `n = "AMS_SENTINEL_SECRET_7f3a"` prints the source line, a caret under the value, and the same `invalid type: string "...", expected u32`. Both leak the value. Typed `Deserialize` on client files is banned outright. |
| P5-12 | test `p5_12_codes_are_unique_stable_and_in_inv13_order` | pass | 15 codes `AMS-ADP-001` to `AMS-ADP-015`, unique, numbered in INV-13 order; an exhaustive `match` fails to compile when a variant is added until the list is updated. |
| P5-13 | test `p5_13_...`; deletion check | pass | `present(ErrorCode)` returns the four texts for all 15 codes with no wildcard arm. Deleting the `ExternalChange` arm gives `error[E0004]: non-exhaustive patterns: ErrorCode::ExternalChange not covered`; restored, it builds. The INV-15 example sentence maps to `AMS-ADP-013`. |
| P5-14 | `cargo run -p ams-ui --release` (3 runs) | partial | A real window (480x160 px at scale factor 1, software renderer, winit backend, Slint 1.19.1) animated by `animation-tick()`. Service thread produced 74.9 to 80.4 million progress events in 3.0 s at full speed through the coalescer; 92 UI closures were posted (about 30.7 per second) and 91 or 92 applied, so one closure carried about 0.8 to 0.9 million events. UI timer (4 ms interval) gaps: idle baseline mean 4.28 to 4.55 ms, p99 4.61 to 8.15 ms, max 4.75 to 9.21 ms; under the coalesced load mean 4.28 to 4.42 ms, p99 4.68 to 4.99 ms, max 5.34 to 16.43 ms; control with one closure per event for 10 000 events: mean 4.28 to 4.39 ms, p99 4.67 to 6.19 ms, max 5.02 to 18.44 ms. Not proven: frame time. `set_rendering_notifier` returns `Unsupported` with the software renderer, so frames were not counted, and the SPK-1 frame budget does not exist yet. Other builds ran on the host during the measurement. A first run in a debug build showed a 422 ms stall at window creation; the first 500 ms are excluded from the figures. |
| P5-15 | `cargo run -p xtask -- ui-deps`; clippy on `ams-ui` | pass | Baseline `ui-deps: ok`. With `ams-registry` added to `ams-ui` (stand-in for `ams-platform`): `ams-ui: direct dependency ams-registry (Normal) is not on the UI allowlist`, exit 1. With `std::fs::read` and `slint::Image::load_from_path` added to the UI crate: two `error: use of a disallowed method` (`std::fs::read`, `slint::Image::load_from_path`), exit 1. All reverted; both pass. Slint's generated code uses `unwrap` and `panic`; the crate lints (`unwrap_used`, `expect_used`, `panic` deny) needed the generated module wrapped in `#[allow(...)]`, limited to that module. |
| P5-16 | tests `p5_16_confirm_token_rules`, `p5_16_read_only_mode_rejects_every_mutation_in_one_place` | pass | A made-up token, a stale token (plan 1 after plan 2 was shown), a right plan with another plan's token and a replayed token each fail with `AMS-SVC-002` and the simulated write counter stays 0 (1 after the one valid confirmation). In read-only mode `BuildPlan` and `ConfirmApply` fail with `AMS-SVC-003` in one place; `ScanAll` still works. |

Additional proof from section 4.5, item 5: the exhaustive `match` over `Command` (`classify`) compiles; every variant carries only opaque ids, a plan intent of ids, the confirm token, or user-typed raw text.

Changes and findings:

1. `BoundedName` is not secret-safe by itself (P5-9). Recommended change: construct it only from keys, identifiers and static ids (never from a value), enforced by review and by the sentinel test that drives real client files through the adapters, not by a type. An optional tightening is a second constructor `BoundedName::from_key(&str)` that is the only one adapters call, so a grep finds misuse.
2. `McpArtifact.transport` (`url`, `args`) still carries the raw URL and argument text, which can hold a credential (`?token=...`, `--token abc`). It is internal data, not an error, but INV-17 says normalized artifacts hold credential names only. Recommended change: split credential-bearing URL parts and arguments with the fingerprint rules (SPK-6 R6, R8, L6) before the artifact leaves the adapter, or mark the fields as `Redacted<String>` until the central redactor (SPK-9) handles them. Not proven here.
3. The service simulation used codes `AMS-SVC-002` and `AMS-SVC-003`; they are placeholders for the service layer's own enum.
## 6. Recommendation summary

| Question | Recommendation | Confidence |
|---|---|---|
| AMS-Q14 | `thiserror` enum per crate with stable `AMS-<LAYER>-<NNN>` codes; no free string in variants; parser errors reduced to position plus closed kind; user text from a four-part catalogue with an exhaustive match; `anyhow` only in the binary and `xtask`; redaction wrappers decided in SPK-9 | high on structure, medium on the lint-based parts (P5-8, P5-11) |
| AMS-Q7 | Service thread with bounded command channel and event delivery through `upgrade_in_event_loop`; closed `Command` and `Event` enums; owned redacted view models with opaque ids; confirm token minted by the service; UI authority enforced by direct-dependency allowlist plus clippy | high on the shape, medium on queue behaviour under load (P5-14) |

### 6.1 Status after the proofs

| Question | Status | Proof | Detail |
|---|---|---|---|
| AMS-Q14 | confirmed, changed in one detail | P5-8, P5-9, P5-10, P5-11, P5-12, P5-13 | `thiserror` enums with stable codes, no free `String`, parser errors reduced to position plus closed kind, exhaustive catalogue, lint on `with_context`. Change: `BoundedName` only receives keys (finding 1 above); typed `Deserialize` on client files is banned (P5-11 confirmed the leak for serde_json and toml_edit). The `Redacted<T>` and `SafeText` decision stays with SPK-9. |
| AMS-Q7 | confirmed on shape, frame cost unconfirmed | P5-14, P5-15, P5-16 | Bounded command channel, closed `Command` and `Event` enums, `Weak::upgrade_in_event_loop` delivery with a coalescer (about 30 closures per second under a producer of about 25 million events per second), confirm token minted by the service and single use, UI authority by direct-dependency allowlist plus clippy. Unconfirmed: frame time against the SPK-1 budget, because the software renderer offers no rendering notifier and no budget exists; timer gaps stayed near the 4 ms timer interval. Also unproven: `SharedString` sendability (the design avoids it). |
## 7. Proposed gate exit evidence (GT-02 and Phase 0 exit)

1. P5-9, P5-10, P5-12 and P5-13 pass; the sentinel never appears. Holds for P5-10, P5-12, P5-13; P5-9 is partial (the sentinel does not appear for client values, but a `BoundedName` fed a secret-shaped name prints it; finding 1).
2. P5-15 and P5-16 pass. Holds.
3. A one-page error-code catalogue file exists and the product owner approves the code scheme and the four-part texts for the first ten codes. Not yet: the catalogue exists as `ams-proofs/src/catalogue.rs` (all 15 codes, four texts each); approval is a product decision.
4. P5-14 result recorded against the SPK-1 frame budget. Partial: timer-gap numbers recorded; no frame-time measurement and no SPK-1 budget to compare with.
## 8. Sources (all read 2026-12-15)

- Slint Rust API, threading and event loop: https://docs.slint.dev/latest/docs/rust/slint/
- Slint `Weak`: https://docs.rs/slint/latest/slint/struct.Weak.html
- toml_edit `TomlError`: https://docs.rs/toml_edit/latest/toml_edit/struct.TomlError.html
- serde `Unexpected`: https://docs.rs/serde/latest/serde/de/enum.Unexpected.html
- Crate metadata (crates.io API): thiserror 2.0.21, anyhow 1.0.105, miette 7.6.0, secrecy 0.10.3, slint 1.19.1.
