---
baseline_schema: "3.1.0"
pack: "agentmindstudio"
document: "sourcecode"
status: "draft"
updated: "2026-12-15"
code_ref: "256c8ee"
---

# AgentMindStudio (AMS) - Architecture, safety model and verification scenarios

Target architecture of a Rust + Slint Windows desktop product. Status: planned. No code exists. Crate names, libraries and mechanisms are open questions in `agentmindstudio.hallucination.md`; this document fixes responsibilities, boundaries, invariants and test scenarios only.

## 1. Architecture intent

### 1.1 Layers and responsibilities

| Layer | Responsibility | Authority |
|---|---|---|
| UI (Slint) | Screens, view models, user intent events. Receives only redacted, pre-formatted view data. | No filesystem, process or network authority. |
| Application services | Scan, inventory, compare, plan, apply, restore, skills workflow, diagnostics. Orchestrates domain and ports. | Calls ports; owns the transaction service. |
| Domain | Entities, identity rules, drift and compatibility classification, operation state machine, capability rows. | Pure; no IO. |
| Adapters (one per client) | Discover, parse, validate, normalize, compare, plan write, render candidate bytes, validate output, post-write check, reload guidance. | Pure: no filesystem or process authority. Receive immutable observations and bytes, return candidate bytes and verification results. |
| Platform ports (Windows implementation first) | Application paths, bounded filesystem, atomic write and locking, argument-array process execution, credential store (only when a use case needs it), packaging. | The only layer that touches the OS. |
| Persistence | Local metadata store plus filesystem snapshot store. | Records observations and operations; never a competing live config; never a secret vault. |

### 1.2 Principles

- Stable core, replaceable edges: shell details stay outside the domain model; platform behaviour sits behind ports; clients are added as adapters, with no client conditionals in shared services.
- Parse, normalize, preserve: client-native formats parse into a normalized comparison model; unknown and client-only fields (and comments and formatting where the format has them) survive round trips; capability declarations prevent lossy writes; live files are authoritative.
- Guard every mutation: the pipeline of section 2 is the only write path, including Raw Config and skills workflows.
- Core owns effects, adapters transform: discover, read, normalize, compare and plan are side-effect free; the transaction service alone does snapshot, recheck, atomic replace, audit and recovery.
- Skills gateway: the skills workflow sits behind a gateway abstraction so the UI never depends on human-oriented CLI text and the backend can be swapped; rules are in `AMS-D13`.
- Shared sources keep their consuming surfaces: a shared path deduplicates parse and write but not capability.
- Compatibility fidelity (exact, convertible, partial, unsupported, blocked) is computed separately from blockers (policy, permissions, version, malformed source, missing secret prerequisites).
- Adapter contract is explicitly versioned: minor additive, major breaking; the registry rejects unsupported contract versions.
- Adapter errors are structured and secret-safe (stable codes in INV-13).
- Capabilities are rows, not adapter-wide booleans (see `AMS-D11`).
- The adapter declaration rule and shared-source facts live in the introduction, section 5.

### 1.3 Normalized model (target)

Installation, Surface, Source (resolved path with consumers), Layer, Artifact, Logical asset, Alias, Binding, Credential binding, Capability row, Observation, Plan, Operation, Snapshot, Audit record, Installed content and content reference, Intentional difference. Definitions are in the introduction, section 3.

### 1.4 Execution flows

Read-only scan: known roots (plus custom roots) are resolved through the path layer; bounded reads feed the adapter; the adapter returns normalized artifacts, relations and warnings; the application records observations (hash, parse status, safe error codes, versions) in the store; the UI shows redacted view models. A malformed or unreadable source yields a parse state and a safe code and never stops the scan. The scan is cancellable. Read-only mode performs no write and no process or network call (TST-48).

Reviewed write: select operation and targets; adapters produce a plan with preconditions (observed hashes); the semantic and raw diff is shown; the user confirms; the transaction service runs the pipeline of section 2; the result and reload guidance are shown; the audit record persists.

Skills workflow: gateway request; isolated staging; verified output; inspection of content; a normal reviewed plan for promotion into target roots; no script runs as an install side effect.

### 1.5 Do not implement as shortcuts

- No recursive drive or profile scan.
- No client conditionals in shared services.
- No write capability inferred from filesystem permissions.
- No whole-file deserialize-and-resave to change one unrelated field without a proven preservation strategy.
- No raw exception or file content stored in the metadata store.
- No production mutation of active client roots by the skills runner.

## 2. Mutation pipeline

Order: discover, parse, plan, semantic diff, confirm, snapshot, recheck, atomic write, reparse, audit, recover if needed.

- A plan is valid only for the exact source hashes it holds; a changed fingerprint aborts the write and forces a rescan.
- Every affected path is snapshotted and indexed before the first write; if verification fails, restore the snapshot where possible and report partial recovery explicitly.
- Multi-file operations record per-path progress; interruption becomes recovery_required (state machine in the introduction, section 3.7).
- Write time: lock where possible; recheck the fingerprint immediately before replace; same-directory temporary file; flush; atomic replace; reparse and validate through the adapter; abort and rescan on mismatch.
- Idempotence: reapplying an applied plan yields no change.
- Rollback is itself fingerprint-checked, re-parsed, verified and audited.

## 3. Invariants

Each is a testable requirement.

| Id | Invariant |
|---|---|
| INV-1 | Live reads: every scan reads current client files. Nothing is cached as an authoritative copy; stored observations carry a hash and time. |
| INV-2 | Explicit writes: no write occurs without a user-selected domain operation, a dry-run and an explicit confirmation. No background write, no auto-remediation. |
| INV-3 | Preview before write: the user sees the semantic changes, raw diff, exact surfaces, layers and resolved paths, preserved credential bindings, compatibility/loss warnings, snapshot location and rollback behaviour before Apply. |
| INV-4 | Mutation pipeline in the order of section 2. |
| INV-5 | Rollback: every affected path is snapshotted and indexed before the first write; failures restore or report partial recovery. |
| INV-6 | Preserve, do not regenerate: unknown and client-only fields, comments and formatting survive; capability declarations prevent lossy writes. |
| INV-7 | A write capability exists only when its capability row is verified: non-empty verified client range, verified schema confidence, at least one explicit mutation operation, and proven unknown-field and credential-binding preservation. Never infer writability from filesystem permissions. A supported claim requires restore and round-trip tests. |
| INV-8 | Instruction/rule sources are never written in MVP, by any path including Raw Config. Capability rows for instructions cannot declare a mutation. |
| INV-9 | Core owns effects, adapters transform; adapters have no filesystem or process authority. |
| INV-10 | No client conditionals in shared services: adding a client is adding an adapter and data, not editing core. |
| INV-11 | The metadata store is never a competing live config source and never a secret vault. |
| INV-12 | Surfaces are modelled even when they share a source. |
| INV-13 | Adapter errors are structured and secret-safe. Stable codes: contract mismatch, version unverified, source not found, source unreadable, source malformed, schema unsupported, artifact unsupported, write unsupported, write blocked, lossy write blocked, preservation unproven, validation failed, external change, secret redaction failed, internal adapter failure. Fields carry only bounded non-secret metadata; raw source, headers, environment values and tokens never appear in messages or generic logs. |
| INV-14 | Platform ports: path resolution, process, credential and atomic-write behaviour live behind interfaces so Windows rules do not leak into the domain. |
| INV-15 | Every actionable error answers four questions: what failed; what was protected or restored; the cause if known; the safe next action. No raw stack traces, command environments, tokens or config content in default dialogs. Example: "Kilo configuration changed after this plan was created. Nothing was written. Rescan the target and review a new plan." |
| INV-16 | Safety defaults: first launch read-only; raw views redacted; writes need dry-run plus confirmation; marketplace installs need source and file preview; telemetry choice visible before first runner execution; continuous sync off; project scanning off; managed layers and unpreservable shapes not writable; snapshots on. |
| INV-17 | Secret values are never displayed, logged, exported, copied or persisted by default. Differences are communicated without disclosure ("value differs, redacted"; "different bindings, values redacted"). |
| INV-18 | Redaction applies to UI, logs, diagnostics, exports, crash reports, clipboard and accessible names. The redaction policy lives in one central component, not in each renderer. Placement is `AMS-Q30`. |
| INV-19 | Secret-classification false negatives are an accepted Medium residual risk; mitigate by metadata-only diagnostics, never normalizing credential values, redacting known structures and adversarial redaction tests before any export. |
| INV-20 | The store keeps only credential presence and reference category. If AMS ever manages secret values it uses an operating-system credential store behind a dedicated interface. |
| INV-21 | A reveal control, if ever approved, is a distinct advanced interaction and never reveals several values merely to compare them. |
| INV-22 | Secret names may be portable; values and bindings are client-specific. Remote MCP tests never reuse discovered credentials automatically; the user picks a declared credential dependency. |
| INV-23 | Paths: lexical containment under an adapter-declared or user-approved root; reject `..`, absolute and alternate-root escapes. |
| INV-24 | Existing-path reads additionally resolve the real path and reject symlink/junction/reparse-point escape. Recursive mutation is unavailable. A same-user link swap after validation is an accepted Medium residual risk for read-only discovery; writes add identity re-checks. |
| INV-25 | Every text read has a positive per-call byte limit and a hard ceiling without loading the whole file first. Ceiling value is `AMS-Q57`. |
| INV-26 | Write time: locks where possible, pre-write fingerprint recheck, same-directory temporary file, flush, atomic replace, post-write reparse; abort and rescan on mismatch; a stale plan never overwrites an external edit. Gated (Critical). |
| INV-27 | MCP connection tests are separate from save. A local test needs exact command, arguments, environment names, working directory, timeout, output limit and stable result codes. A remote test needs explicit endpoint review, scheme and redirect policy, size limits, no automatic credential reuse and redacted results, with guards against SSRF, redirect abuse and exfiltration. Persist only stable result codes and redacted metadata. Gated (Critical). |
| INV-28 | Recursive deletion is allowed only inside application-created staging or snapshot children whose resolved parent and identity are verified immediately before deletion; literal targets only; never follows reparse points; shared installed content cannot be deleted while a retained reference exists. Gated (Critical). |
| INV-29 | Downloaded repositories and packages are untrusted code acquisition: fetch into a fresh application-owned staging directory outside active roots; pin the runner; record source, resolved revision and content checksums; preview manifests, full file list, executable and script indicators and reparse points; reject escaping links before plan creation and again before apply; never run lifecycle or bundled scripts as an install side effect. Gated (Critical). |
| INV-30 | Processes: executable plus argument array, never a shell command string; the UI has no arbitrary process API; explicit working directory and explicit minimal environment (undeclared parent variables must not leak); mandatory positive timeout; per-stream output limits; cancellation and limit breaches terminate the child; stdout, stderr and even a zero exit are untrusted until the semantic contract validates. Critical/High. |
| INV-31 | Persistence: the schema accepts no raw credential or snapshot-content columns; ordered, checksummed, transactional schema steps; startup stops on checksum mismatch. High. |
| INV-32 | Snapshots: application-owned root, opaque operation index, restrictive permissions where supported, exact target mapping, hashes, verified restore; snapshot bytes never enter diagnostics or exports by default. High, gated. |
| INV-33 | Logs and errors take stable codes plus pre-redacted fields; raw exceptions are developer-only and transient, not persisted by default. Content diagnostics and all exports stay unavailable until a central redactor and adversarial tests exist. High. |
| INV-34 | Export (diagnostics with content, profile bundles) is metadata-only by default and fails closed when secret scanning or provenance verification cannot complete. Critical, gated. |
| INV-35 | Crash recovery: the operation journal and interrupted-state classification exist before writes; write, snapshot and recovery execution stay unavailable until failure-injection tests prove exact or explicitly partial recovery. High, gated. |
| INV-36 | Cross-harness shared paths: dedupe by resolved path across harnesses (for example the shared user skill root), with every consumer attached. |
| INV-37 | Spikes and tests that invoke mutating tools never run against real user roots; every repeatable mutation probe uses an isolated home, package cache and working directory. |

## 4. Threat model

### 4.1 Gate model

Capabilities that are absent carry no exposure; each risky capability is gated and must not ship as supported until its entry suite passes. Entry order: read adapters may start once the read foundation passes its boundary suite; mutation starts only after the read-only vertical slice exits and the mapped entry suites pass for that operation; mutating skills workflows additionally need runner compatibility evidence (GT-08); instruction mutation stays out of MVP regardless.

### 4.2 Entry suites

| Suite | Content | Blocks |
|---|---|---|
| TST-S1 write safety | Reparse swap, lock contention, stale fingerprint, same-root atomic replace, external-change injection. | First write |
| TST-S2 snapshot | Permissions, path mapping, integrity, retention, wrong target, restore verification. | Snapshot support |
| TST-S3 malicious package | Malicious repository, lifecycle script, executable, deceptive manifest, escaping link. | Mutating skills workflow |
| TST-S4 MCP test gateway | Command injection, environment leak, SSRF/redirect, timeout, response limit, credential isolation. | MCP connection tests |
| TST-S5 redaction | Nested secrets, argument/header/token values, UI accessibility tree, clipboard, diagnostics, export. | Diagnostics with content, exports |
| TST-S6 failure injection | Crash between files, disk full, permission loss, failed post-parse, rollback failure. | Multi-file mutation |
| TST-S7 boundary (read foundation) | Lexical traversal and Unicode/space roots, junction escape, bounded read, argument preservation and separate streams and non-inherited secret environment, timeout and cancellation and output limit, schema excludes secrets and snapshot content, schema step idempotence and checksum and rollback and reopen, shared-content deletion guard, adapter safe-error and state-transition and interrupted-state classification and fixture secret scan. | Read-only foundation |

### 4.3 Accepted residual risks

- Same-user link swap after validation (Medium, read-only discovery).
- Secret false negatives (Medium).
- Windows lock and atomicity differences across filesystems and tools: treat locks as advisory, fingerprint immediately before replace, fail closed.

### 4.4 Reopening triggers

Reopen this model when any of these occur: a new mutating capability or recursive filesystem operation; a new external process, package manager, repository host, network call or MCP test; secret values proposed for storage or transport; diagnostics, clipboard, content export, profile bundle, signing, installer or update channel; a material change in platform filesystem or process behaviour; a Critical or High finding, a bypass, a failed mapped test or an unsupported recovery state.

## 5. Verification scenarios

### 5.1 Fixture rules

- One fixture set per supported read capability (surface by artifact). Each has at least one positive and one failure case and an expected normalized output. A verifier cross-checks that every read-supported row of the surface matrix has a manifest.
- Each manifest records: provenance category (sanitized local shape plus official example; sanitized synthetic from the official contract; official-example-derived when the client is absent), sanitization date, source client version and documentation review date, whether the format supports comments, expected parse state per case, and scenario tags.
- Fixtures contain no real secret. Credential-bearing values are placeholders referencing names (environment-variable style or input style); hosts use the reserved invalid domain. An automated scan over every fixture file reports zero hits. Fixtures authorize read/parse work only; they do not prove byte-exact round trips or write preservation.
- The fixture verifier fails on: a missing manifest for a read-supported row, a missing scenario or activation variant, a missing expected output, a secret scan hit.
- Fixtures are built fresh from probes on this machine (GT-03, GT-04); none are carried in from elsewhere.

### 5.2 MCP scenarios (run for each of the five surfaces)

| Id | Scenario and expected result |
|---|---|
| TST-1 | Empty or minimal: a config that exists but declares nothing. Parse state "empty"; zero artifacts; no blocking warning. |
| TST-2 | Representative valid: two scopes (user plus a closer project, workspace or profile layer). User layer: "collision" (remote, endpoint ONE), "primary-alias" (remote, endpoint SHARED), "local-tool" (local command with two safe arguments and an environment credential reference). Closer layer: "collision" (remote, endpoint TWO) and "secondary-alias" (remote, endpoint SHARED). Five normalized artifacts with layer, transport, endpoint or command, credential reference names. |
| TST-3 | Name collision (same name, different endpoint): relation "name collision"; never auto-merged; link-aliases unavailable; resolution offers keep both, rename, replace-endpoint with preview. |
| TST-4 | Linked alias (different names, same endpoint): relation "linked alias" candidate; the user may link as one logical MCP without rewriting either file. |
| TST-5 | Credential binding difference (the alias pair with different credential references): a separate relation on top of the alias link; preserved by default; never reported as repairable structural drift; shown as "bindings differ, values redacted". |
| TST-6 | Unknown/client-only field on one server: listed as an unknown field and preserved on a round trip. |
| TST-7 | Comment preservation for formats that allow comments (TOML for Codex, JSONC for Kilo and VS Code): a comment above the first server survives a no-op round trip and a one-field edit. Not applicable to JSON-only formats. |
| TST-8 | Local (command-based) server with a command, two arguments and a credential in an environment map: transport "local"; fingerprint from command plus identity-bearing arguments; credential captured as a name only. |
| TST-9 | Malformed config (unterminated or invalid JSON/JSONC/TOML): parse state "malformed"; safe error code; the rest of the scan continues; nothing is modified. |
| TST-10 | Credential reference forms: environment-variable-style name for Codex, Kiro, Copilot CLI and Kilo; input-style placeholder for VS Code. Only the reference name is normalized, with the form noted; resolved values are never read into output. |
| TST-11 | Shared source across surfaces (Codex three, Kiro two, Kilo three): parsed once, attached to all consuming surfaces. |
| TST-12 | Duplicate or shadowed definitions: the same name in the user and a closer layer; the shadowed one stays visible. |

### 5.3 Skill scenarios

| Id | Scenario and expected result |
|---|---|
| TST-13 | Valid skill: a directory with a manifest whose front matter has a valid name, a description, a license and an extension block. One skill with name, description, activation (on demand; VS Code reports auto-and-manual), source root and the unknown extension field preserved. |
| TST-14 | Malformed skill: front matter with an invalid name (spaces or uppercase) and no description. Parse state "malformed"; warning; the scan continues. |
| TST-15 | Directory name equals manifest name (required by VS Code): a mismatch is reported as a validation state. |
| TST-16 | Duplicate same-name skills in different roots: both listed; no invented winner; classified name collision or possible duplicate. |
| TST-17 | Byte-order mark before front matter: flagged or tolerated (ASM-10). |

### 5.4 Instruction scenarios (read-only)

| Id | Scenario and expected result |
|---|---|
| TST-18 | Kiro activation set: four steering files (always; file-match with a glob; manual; auto with name and description) produce four instructions with the matching activation. |
| TST-19 | Kiro malformed: a file-match steering file without the pattern gives warning "missing activation field". |
| TST-20 | Codex override selection: a base global file and an override file in one directory; both listed; base not selected (precedence 0), override selected (precedence 1); both always-on. |
| TST-21 | Codex empty instruction file: warning "empty instruction ignored". |
| TST-22 | Copilot CLI personal instructions: the main file plus an additional file with the dedicated suffix; both user-scope, always-on. |
| TST-23 | Copilot CLI empty additional file: warning "empty instruction ignored". |
| TST-24 | Copilot VS Code activation set: three profile files (apply-to-all with glob `**`; apply-to a glob; semantic with description only); activations all files / file-match(pattern) / semantic(description). |
| TST-25 | Copilot VS Code malformed front matter: warning "invalid front matter". |
| TST-26 | Kilo ordered and glob references: an instruction array lists a file, a glob and a missing file; two instructions in array order (reference order 0 and 1) plus warning "missing referenced instruction"; the comment is preserved. |
| TST-27 | Kilo malformed config (broken JSONC): parse state malformed. |
| TST-28 | No mutation: for any instruction fixture the capability row declares read-only and a test asserts no write operation is exposed for instructions. |

### 5.5 Cross-cutting and acceptance scenarios

| Id | Scenario and expected result |
|---|---|
| TST-29 | Journey A, first inventory: a Windows user with at least two supported clients runs a read-only scan; the app lists clients, layers, MCP servers, skills and instructions without modifying any source. |
| TST-30 | Journey B, safe MCP sync: a portable MCP in Codex and a compatible Kilo target with a different credential binding; the user reviews and confirms; the target structure is written, validated, auditable and restorable; its credential binding is neither copied nor replaced. |
| TST-31 | Journey C, instruction comparison: an instruction whose activation cannot be represented in Kiro; the user compares; the app shows the semantic difference and offers no write or sync. |
| TST-32 | Journey D, external edit conflict: after plan approval another app edits the target; on Apply the app blocks the stale write and asks for a rescan. |
| TST-33 | Journey E, skill installation: the runner prerequisite present and a valid skills.sh source; the user previews, picks a target, picks the telemetry preference, confirms; the skill is staged, installed, validated and added to the inventory with no terminal. |
| TST-34 | Journey F, automatic recovery: a multi-file operation fails after its first temporary output is prepared; active config remains at the pre-operation state and the UI reports the recovery result. |
| TST-35 | Journey G, coverage gap: one MCP configured in Kilo and missing from Copilot; the coverage matrix shows the missing Copilot binding and offers a manual sync, changing nothing automatically. |
| TST-36 | Idempotent plan: applying the same plan twice changes nothing the second time. |
| TST-37 | A malformed source does not crash the scan: mixed valid and malformed sources; the scan completes with warnings. |
| TST-38 | Absent client: Copilot absent on the host gives status "Not detected" with no error; an absent Kilo skills root is a valid empty state. |
| TST-39 | Kilo both config extensions present: ambiguity reported; no silent pick. |
| TST-40 | Reparse-point instruction file (Codex global `AGENTS.md` as symlink/junction): reported as a reparse point, not followed outside the root. |
| TST-41 | Round trip and write preservation, for every write candidate: read, normalize, render with no change and expect no diff; apply one supported change and expect only that field to differ; comments and unknown fields survive. |
| TST-42 | Compatibility matrix: examples of exact, convertible, partial, unsupported and blocked for every adapter pair in scope. |
| TST-43 | Failure injection: file locked after planning; fingerprint changes before commit; disk full or permission denied during temporary write; crash between files; post-write validation fails; rollback itself hits a recoverable error. |

### 5.6 Platform and integration scenarios (foundation spikes)

| Id | Scenario and expected result |
|---|---|
| TST-44 | Bounded read/write under a declared root whose path has spaces and non-ASCII characters; a `..` escape attempt: round trip succeeds; escape rejected. |
| TST-45 | Same-directory temporary write, flush, atomic replace of the target, exclusive lock contention and cleanup: replace succeeds; a second exclusive lock fails; release and reacquire work. |
| TST-46 | Child process with an argument array: spaces and non-ASCII arguments preserved, a non-zero exit code preserved, stdout and stderr separate, only allowlisted environment passes (a secret sentinel is absent), timeout kills the child, cancellation kills the child. |
| TST-47 | Metadata store: open, apply schema steps, a transaction rollback leaves zero rows, close and reopen preserves, a malformed database file is rejected. |
| TST-48 | Read-only mode purity: in read-only mode no client file is created or changed and nothing is tested through a process or network call. |
| TST-49 | Release-form build runs the same probes without elevation; the app exits cleanly (window lifecycle and shutdown test). |
| TST-50 | Adapter contract proof: two structurally different adapters (one shared TOML source with three consumer surfaces; one shared JSONC source with three) pass through one registry with no per-client conditionals; repeated calls are deterministic; the capability validator rejects invalid write rows; instruction rows cannot declare write; errors serialize without secrets. |
| TST-51 | Skills runner isolated run for each candidate runner and version: exact version detection, root command discovery, structured listing where offered, local source discovery, install into a sandbox, inventory after install, one-time use, removal, unknown-command diagnostics, all timeout-guarded; temporary sandbox with isolated home and package cache; cleanup only of verified temporary children. |
| TST-52 | Metadata schema: clean and idempotent creation; a checksum mismatch stops startup; foreign keys on; strict typing; no credential or snapshot-content column; retained content cannot be deleted; valid and invalid operation transitions; interrupted-state classification; representative metadata survives close and reopen. |

### 5.7 UI acceptance tests

| Id | Test |
|---|---|
| TST-53 | Keyboard route and focus-return tests for navigation, coverage cells, comparison and apply review. |
| TST-54 | Contract test that the instruction comparison renders no mutation affordance (no apply, edit, sync, remove or raw-write entry). |
| TST-55 | State-table check that all six coverage states render icon plus text plus accessible name. |
| TST-56 | Redaction tests: differing values stay hidden in semantic and raw views, in accessible names, copy payloads and diagnostics. |
| TST-57 | Capability test: unavailable conflict actions are disabled with a visible reason. |
| TST-58 | Apply review test: exact paths, credential preservation, snapshot, rollback and warnings are all present before Apply enables. |
| TST-59 | Accessibility pass: automated scan of every flow where tooling exists, keyboard-only pass including matrix arrow keys and focus restore, screen-reader pass for table headers, redaction labels, errors and apply warnings, high-contrast check, 200% and 400% scaling plus text-spacing check, secret-free accessibility tree and clipboard. Not run until a production UI exists. |
