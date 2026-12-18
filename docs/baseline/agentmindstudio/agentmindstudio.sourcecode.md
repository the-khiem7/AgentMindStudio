---
baseline_schema: "3.1.0"
pack: "agentmindstudio"
document: "sourcecode"
status: "active"
updated: "2026-12-19"
code_ref: "a877e2d"
---

# AgentMindStudio (AMS) - Architecture, safety model and verification scenarios

Target architecture of a Rust + Slint Windows desktop product. Status: the read-only foundation of Phase 1 is implemented in the product workspace (section 7); the write path of Phase 2 onwards is planned. Nine spike workspaces under `spikes/` prove the mechanisms (section 6). Stack and mechanism choices are closed decisions AMS-D22 to AMS-D77 in `agentmindstudio.hallucination.md`; this document fixes responsibilities, boundaries, invariants, test scenarios, the Phase 0 code evidence and the product workspace.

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
- Plan time: before a target is read, the row of the surface must be verified and the version the last scan detected for that surface must lie inside its verified range; an unknown or different version is refused with `AMS-ADP-002` (AMS-D88). A plan for a file several surfaces read names the read-only siblings (AMS-D89).
- Skill folders: the target is a folder observed through the folder port as a tree of files with a tree fingerprint (AMS-D91); the plan lists every file, the whole tree is snapshotted, one staged rename puts the new folder in place, and the folder is read back before the old one is removed. An install may create a missing skill root one level deep (AMS-D92).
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
| INV-18 | Redaction applies to UI, logs, diagnostics, exports, crash reports, clipboard and accessible names. The redaction policy lives in one central component, not in each renderer. The clipboard sink copies only `RedactedText` with the three Windows privacy formats, clears only while the sequence number is the app's own, and retries on contention (`AMS-D67`). Placement is one policy in core, applied at adapter output and again at every sink constructor (`AMS-D44`). |
| INV-19 | Secret-classification false negatives are an accepted Medium residual risk; mitigate by metadata-only diagnostics, never normalizing credential values, redacting known structures and adversarial redaction tests before any export. |
| INV-20 | The store keeps only credential presence and reference category. If AMS ever manages secret values it uses an operating-system credential store behind a dedicated interface. |
| INV-21 | A reveal control, if ever approved, is a distinct advanced interaction and never reveals several values merely to compare them. |
| INV-22 | Secret names may be portable; values and bindings are client-specific. Remote MCP tests never reuse discovered credentials automatically; the user picks a declared credential dependency. |
| INV-23 | Paths: lexical containment under an adapter-declared or user-approved root; reject `..`, absolute and alternate-root escapes. |
| INV-24 | Existing-path reads additionally resolve the real path and reject symlink/junction/reparse-point escape. Recursive mutation is unavailable. A same-user link swap after validation is an accepted Medium residual risk for read-only discovery; writes add identity re-checks. |
| INV-25 | Every text read has a positive per-call byte limit and a hard ceiling without loading the whole file first. Ceiling value is in `AMS-D37`. |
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
- A second process of the same user can read a Credential Manager entry and a DPAPI blob (SPK-9 S3, S4); the MVP stores no secret (AMS-D44).
- Zeroization clears only the live buffer of a secret; copies left by reallocation or a plain String remain (SPK-9 S6).
- The default log queue drops lines under a flood and a hard kill loses the queued tail (SPK-9 S8, AMS-Q63).

### 4.4 Reopening triggers

Reopen this model when any of these occur: a new mutating capability or recursive filesystem operation; a new external process, package manager, repository host, network call or MCP test; secret values proposed for storage or transport; diagnostics, clipboard, content export, profile bundle, signing, installer or update channel; a material change in platform filesystem or process behaviour; a Critical or High finding, a bypass, a failed mapped test or an unsupported recovery state.

## 5. Verification scenarios

### 5.1 Fixture rules

- One fixture set per supported read capability (surface by artifact). Each has at least one positive and one failure case and an expected normalized output. A verifier cross-checks that every read-supported row of the surface matrix has a manifest.
- Each manifest records: provenance category (sanitized local shape plus official example; sanitized synthetic from the official contract; official-example-derived when the client is absent), sanitization date, source client version and documentation review date, whether the format supports comments, expected parse state per case, and scenario tags.
- Fixtures contain no real secret. Credential-bearing values are placeholders referencing names (environment-variable style or input style); hosts use the reserved invalid domain. An automated scan over every fixture file reports zero hits. Fixtures authorize read/parse work only; they do not prove byte-exact round trips or write preservation.
- The fixture verifier fails on: a missing manifest for a read-supported row, a missing scenario or activation variant, a missing expected output, a secret scan hit.
- Fixtures are synthetic and built from probes on the reference host (GT-03, GT-04).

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

### 5.8 Update check scenario

| Id | Scenario and expected result |
|---|---|
| TST-60 | Update check (FR-UPD-1 to FR-UPD-3): a saved latest-release response is evaluated with no network for these cases: current older than latest gives `update_available` with the release page address; current equal gives `up_to_date`; current newer gives `ahead`; a release candidate is older than its release; a draft, a prerelease, a non-semver tag and an empty object are ignored; a page address outside the repository's `releases/` path is rebuilt from the tag; an invalid current version gives an error and makes no request. A code search finds no timer, thread or start-up call that reaches the check. In read-only mode no request happens until the user presses "Check for updates". Reference implementation: `spikes/update-check/` (6 unit tests pass). |

### 5.9 Setup file scenarios (Phase 7; `AMS-D137`, import wording amended by `AMS-D139`)

Every scenario runs on sandbox profiles under `%TEMP%` with `AMS_NO_WINDOW` and a timeout; none starts a client or reads the real profile.

| Id | Scenario and expected result |
|---|---|
| TST-61 | Secret block: one positive control per position (header value, env value, argument after a sensitive flag, address credential, query secret, token shape, private-key block, user-profile path) refuses the export with `AMS-SET-005` or `AMS-SET-006` and writes no file; negative controls (reference-form env and header values, plain arguments) export. |
| TST-62 | A finding names server, field and rule and never the planted value, its length or a part of it, in the view, the accessibility tree, the log, the journal, the audit record and a diagnostics export. |
| TST-63 | Tamper: one changed byte of content, or an edited `sha256`, gives `AMS-SET-002`; nothing is shown as importable. |
| TST-64 | Truncated: a file cut at every eighth of its length gives `AMS-SET-004`. |
| TST-65 | Wrong format number (0, 2, missing, a string) gives `AMS-SET-001`, checked before the checksum. |
| TST-66 | Oversized: 262,145 bytes and 65 servers give `AMS-SET-003`, the file is not read past the limit; the exact limits pass. |
| TST-67 | Import over a changed target config: the target is edited after the plan was built; apply is refused by the external-change rule and the target is byte identical. |
| TST-68 | Restore after import returns the target to its bytes before the plan and records the restore (one server per plan, `AMS-D139`). |
| TST-69 | An unconfirmed plan, a cancelled export and a read of a file change no byte of any client file, the store or the filesystem. |
| TST-70 | TST-S5 on the two sheets: a canary secret in the source config is absent from every text, accessible name and accessibility-tree node. |
| TST-71 | Round trip: export on sandbox A, import on sandbox B into each of the six writable clients; the servers are equal by portable fields, secrets are named and carry no value. |
| TST-72 | A name conflict is shown in the plan, the target entry is kept by default and replaced only by an explicit choice for that server. |
| TST-73 | Output rules: an existing file is refused (`AMS-SET-007`) unless confirmed; failure injection in the write leaves no partial file and the old file intact (`AMS-SET-009`); a relative path, a wrong extension, a client or data folder and a reserved name are refused (`AMS-SET-008`). |
| TST-74 | A client with an unproved or unread version and the read-only clients cannot be picked and show their reason (`AMS-ADP-002`, read only, not detected). |
| TST-75 | The source file is read only: hash unchanged, nothing written beside it, a reparse point refused (`AMS-SET-010`), a file changed after the read refused at plan time (`AMS-SET-012`). |
| TST-76 | Named secrets appear in the credential binding view with hidden values; the new target entry holds no credential (`CredentialsNotCopied`). |
## 6. Phase 0 spike workspaces and what they prove

Each workspace is a standalone Cargo workspace or package with its own `Cargo.lock`, built on the reference host (rustc 1.100.1, cargo 1.100.1, `stable-x86_64-pc-windows-msvc`, Visual Studio Build Tools 2022 with MSVC 14.44.35207). Results and procedures are under `docs/spikes/spk-NN-*/`.

| Workspace | Spike | What it proves |
|---|---|---|
| `spikes/hello-window/` | SPK-1, SPK-9 (Slint part), SPK-11 | Slint 1.19.1 window with the About dialog and `AboutSlint`; renderer selection, first-frame time, clean exit, high DPI emulation, theming; UI Automation tree and live region probes; portable zip and per-user MSI packaging |
| `spikes/gpu-probe/` | SPK-1 (hybrid GPU) | Standalone Slint window with a 5,000-line list; reads the OpenGL renderer string or the wgpu adapter, records the first frame and the frame gap, and a `run-probe.ps1` script samples per-process GPU memory and engine counters; `gpu-probe-nv` exports `NvOptimusEnablement` to prove the export, never shipped |
| `spikes/toolchain-skeleton/` | SPK-2 | The eight-crate layout, pinned toolchain, `cargo xtask check` (steps fmt, clippy, nextest, doc tests, deny, `fixtures`, layering), `cargo xtask fixtures` (the fixtures verifier and secret scan, `xtask/src/fixtures.rs` and `secrets.rs`), layering test, cargo-deny policy with `[bans] deny` wrappers for `windows` and `slint`, `scripts/fixtures-fault-demo.ps1` |
| `spikes/platform-store/` | SPK-3, SPK-4, SPK-9 | Crates `platform-primitives` (bounded filesystem, atomic replace, locks, processes, limits, read-only mode; the ports `FsPort`, `RunPort`, `NetPort` with `RealFs`, `RealRun`, `RealNet` (`ureq` 3.6.0, rustls), the single-instance module `src/single_instance.rs` with the test program `crates/single-instance-app`, the fakes `FakeFs`, `FakeRun`, `FakeNet`, the wrappers `Counting` and `Gated` and `ModeGate` in `src/ports.rs`, the shared test bodies in `src/port_bodies.rs`, the rename fallback with ACL copy in `src/aclswap.rs`, case-sensitive directory support in `src/casefs.rs`), `metadata-store` (SQLite runner, snapshots with an ordinal column, layout, hashes, identifiers, time, the step `0003_content_reference.sql`, the typed settings API in `src/settings.rs`), `secrets-logging` (Credential Manager, DPAPI, redaction, `tracing`, panic hook, diagnostics) and `slint-bridge` (progress coalescing) |
| `spikes/adapter-contract/` | SPK-5, SPK-6 | Adapter traits, registry and validator, Codex (TOML) and Kilo (JSONC) adapters, error model, UI to service boundary, format-preserving writers, front matter splitter, fingerprint, path tokens; `xtask` checks `purity`, `clippy-copies`, `ui-deps` |
| `spikes/skills-runner/` | SPK-8 | Pinned `skills` 1.11.0 CLI launched from Rust with an argument array, cleared environment, job object, byte limits and a staged profile; `src/runner.rs` (staging, environment allowlist, job object, cancel flag), `src/redact.rs` (path roots, `url_userinfo`, `add_secret`), `src/parsers.rs`, `src/gate.rs` (the package gate: `pre_check`, `check_staged_candidates`, `post_check`, `update_plan`, `Caps::PROPOSED`), `src/bin/gt08.rs` (the proofs: `cancel`, `redact`, `targets`, `update`, `malicious`, `capture`), `src/bin/gt08b.rs` (`survey`, `private`, `archive`, `real-archive`), `tools/` (local authenticated git, archive and well-known servers on 127.0.0.1), `tests/captures.rs` over 21 files in `captures/`, `tests/gate.rs` (23), `tests/gate_runner.rs` (8), `tests/gate_update.rs` (5), `tests/contract.rs` (4); `cargo test --release` runs 68 tests; `tools/pass4-*.ps1`, `notionmock.mjs` and `symlink-shim.cjs` are the fourth-pass probes |
| `spikes/clipboard-probe/` | SPK-9 | The clipboard behaviour probe (`arboard` 3.7.0 and `windows-sys` 0.101.0 pinned, no window): redacted copy, the three privacy formats, sequence-checked auto-clear, contention with a second-process holder |
| `spikes/security-suite/` | SPK-12 | Own Cargo workspace with path dependencies on the proof crates of SPK-2, SPK-3, SPK-4, SPK-5, SPK-8 and SPK-9; TST-S7 as one `cargo test` run (parts S7-01 to S7-18, 22 parts with the TST-S5 and TST-S2 parts, about 10 s, non-elevated) in `tests/s7_fs.rs`, `s7_process.rs`, `s7_store.rs`, `s7_adapters.rs`, `s7_fixtures.rs` and `s5_s2_existing_parts.rs`; copies of the SPK-3 child programs in `src/bin/` |
| `spikes/update-check/` | SPK-11 | The notify-only update check (AMS-D25) |
| `spikes/design-studio/` | SPK-10, SPK-1, SPK-9 | Patchbay design sources (`ui/*.slint`, 14 files with `controls.slint`), a gallery host with a headless snapshot hook, the headless test harness (section 6.4) and tests (contrast, enumeration, `similar` inline API, keyboard walk, accessibility tree, layout, diff scroll, own controls, Markdown and `@tr()`, text spacing and text size in `tests/text_spacing.rs`); proofs partial |

### 6.1 Check command and lint policy

- The single check entry point is `cargo xtask check [--fast]`: fmt, clippy with `-D warnings`, nextest, doc tests, the `skills-runner` step (the runner contract test and the gate tests of `spikes/skills-runner/`, also `cargo xtask skills`; it fails with `package version drifted` when the pin changes), `cargo deny --locked check` (skipped by `--fast`), `fixtures` and the layering test. `cargo xtask fixtures [--root <dir>]` runs the fixtures verifier and the secret scan alone (AMS-D49; on the real `fixtures/` folder 16 manifests, 123 cases, 155 case files, 102 parsed, 171 scanned, 0 findings). Tools: `cargo-nextest` 0.9.154, `cargo-deny` 0.22.3 and `cargo-insta` 1.49.0 installed with `cargo install --locked`; `cargo-about` 0.9.3 with `--features cli`. On the reference host the cold run takes 226 to 446 s depending on load, the warm run 8.8 s to 10.0 s (10.0 s with the `fixtures` step and 22 tests) and warm `--fast` 4.8 s. A missing `insta` snapshot fails the nextest step with exit 100; the check runs with `INSTA_UPDATE=no`.
- Intended workspace values: `license = "Apache-2.0"` (`AMS-D23`), edition 2024, `rust-version = "1.95"`, `rust-toolchain.toml` pinning 1.100.1 with rustfmt and clippy.
- `[workspace.lints.rust] unsafe_code = "forbid"` for every crate except two. `ams-ui` declares `unsafe_code = "deny"` because Slint-generated code contains `#[allow(unsafe_code)]`, which is error `E0453` under `forbid`; `ams-platform` declares its own table. Generated Slint code also uses `unwrap` and `panic`, so the UI crate wraps the generated module in a narrow `#[allow(...)]`.
- `[workspace.lints.cargo] unused_dependencies = "allow"` only while crates are placeholders (Cargo 1.100 warns for every declared but unused dependency); remove it once crates have code.
- `deny.toml` corrections found by running it: `external-default-features` is `"allow"` (the Slint graph gave 104 `default-feature-enabled` errors); `allow-wildcard-paths = true` (6 `wildcard` errors from path dependencies between members); `[graph] exclude = ["ams-ui", "ams-proofs", "xtask"]` so the ban list covers only the pure adapter crates (the ban list matched Slint, `proptest` and a wasm-only edge of `tokio`); `licenses` allow list needs only `LicenseRef-Slint-Royalty-free-2.0` for the Slint `OR` expression. Accepted keys in 0.22.3: `[graph]`, `[advisories] version = 2`, `[licenses] version = 2`, `[licenses.private]`, `[bans.workspace-dependencies]`, `[[bans.features]]`, `[sources]`. Two `[bans] deny` entries enforce exclusivity a second time next to `cargo xtask layering`: `windows@0.101.0` with `wrappers = ["ams-platform"]` and `slint` with `wrappers = ["ams-ui"]` (the version suffix keeps the transitive `windows` 0.62.2 out of the ban); an injected edge fails with `error[banned]` and `warning[unmatched-wrapper]`. On the skeleton the final run reports 0 errors, 15 `duplicate` warnings and 2 `license-not-encountered` warnings (609 packages in `Cargo.lock`).
- Per-crate `clippy.toml` in the four pure crates bans filesystem, process, environment, clock and network entry points and `std::collections::HashMap`; the copies stay identical (`xtask clippy-copies`). `anyhow::Context::with_context` is banned workspace-wide.
- Debug stack: `-C link-arg=/STACK:8000000` stays in the debug rustflags of `.cargo/config.toml` as insurance (it reserves address space only; AMS-D69). The Slint Windows guide reports a stack overflow of debug Slint windows on the 1 MiB default. The headless check found none: the design studio built with `opt-level = 0` for every crate ran 252 renders on the main thread with the stack from 8 KiB to 7,813 KiB and 0 overflows, the main thread needs at most about 235 KiB (Windows gives at least that), and the 26 passing headless tests need a test-thread stack of 128 to 132 KiB or more (`RUST_MIN_STACK`; `/STACK` does not apply to test threads). The debug window with the winit event loop was not run, so the larger reserve stays until a window run shows the headroom.
- Fixtures verifier tests build throw-away trees with `assert_fs` (`TempDir`, `child(..).write_str(..)`): 19 tests in `xtask`, 3 in `ams-domain`, 22 under nextest in 2.1 s; `insta` snapshots `name_snapshot` (`ams-domain`) and `report_snapshot` (`xtask`). New xtask dependencies, pinned with `=`: `serde_json` 1.0.157, `toml` 1.2.3, `regex` 1.13.2, `jsonc-parser` 0.34.2, `serde_yaml_ng` 0.10.0; dev-dependency `assert_fs` 1.1.4.

### 6.2 Crate versions actually used (from the `Cargo.lock` files)

| Area | Crates and versions |
|---|---|
| UI | `slint` and `slint-build` 1.19.1 (`=1.19.1` pinned equal), `i-slint-backend-winit` 1.19.1, `winit` 0.30.13, `femtovg` 0.28.0, `accesskit` 0.25.2, `accesskit_windows` 0.35.3, `accesskit_winit` 0.34.3, `arboard` 3.7.0 (pulled in by the backend) |
| Windows API | `windows` 0.101.0 (some workspaces also resolve 0.62.2 transitively), `embed-manifest` 1.5.1 |
| Filesystem and process | `cap-std` 4.0.3, `cap-fs-ext` 4.0.3, `tempfile` 3.27.0, `dunce` 1.0.5, `process-wrap` 11.1.0 (`std`, `creation-flags`, `kill-on-drop`, `job-object`), `fd-lock` 4.0.4, `crossbeam-channel` 0.5.17 |
| Store and hashing | `rusqlite` 0.44.0 (`bundled`, SQLite 3.55.0), `sha2` 0.11.3, `blake3` 1.8.9, `directories` 6.0.0, `time` 0.3.55, `uuid` 1.29.3 |
| Parsers | `jsonc-parser` 0.34.2 (`cst`), `toml_edit` 0.25.21, `serde_json` 1.0.157 (`preserve_order`), `saphyr` 0.4.1, `pulldown-cmark` 0.13.6, `similar` 3.3.0 (the SPK-2 skeleton also resolves 2.7.0), `json-strip-comments` 3.1.3 |
| Identity | `url` 2.5.9 (with `idna` 1.1.0), `unicode-normalization` 0.1.26, `semver` 1.0.28 |
| Errors and tests | `thiserror` 2.0.21 (1.0.69 transitively), `anyhow` 1.0.105, `serde` 1.0.230, `proptest` 1.12.0, `insta` 1.49.0, `assert_fs` 1.1.4, `i-slint-backend-testing` 1.19.1, `trybuild` 1.0.127, `cargo_metadata` 0.23.1, `regex` 1.13.2 |
| Secrets and logging | `keyring-core` 1.1.0, `windows-native-keyring-store` 1.1.0, `secrecy` 0.10.3, `zeroize` 1.9.2, `tracing` 0.1.45, `tracing-subscriber` 0.3.24, `tracing-appender` 0.2.6, `zip` 9.9.0 (`deflate` only) |
| Network | `ureq` 3.6.0 (rustls) in the update check; `tokio` 1.54.2 appears in the SPK-3 crate list and in lock files and is not a product choice (`AMS-D36`) |
| Tools (installed outside the workspaces) | `cargo-deny` 0.22.3 and `cargo-nextest` 0.9.154 (both installed with `cargo install --locked --root <scratch folder>` for the full `cargo xtask check`, which passed with exit 0 in 192.1 s cold: fmt 0.2 s, clippy 51.1 s, nextest 22 tests 60.1 s, doc tests 25.8 s, skills runner 68 tests 41.8 s, cargo-deny 2.0 s with 17 warnings and no failure, fixtures 0 findings, layering OK; SPK-2 `README.md` section 15), `cargo-insta` 1.49.0, `cargo-about` 0.9.3, `cargo-wix` 0.3.9 with WiX 3.14.1.8722, Velopack `vpk` 1.2.161 (evaluated, rejected by `AMS-D25`), skills CLI 1.11.0 (`AMS-D42`) |

### 6.3 Design exploration method and the design-studio crate (SPK-10)

- Method: the sketches are hand-written Slint sources compiled by `build.rs` with the fluent style, shown by a gallery host (`src/main.rs`) that reads `AMS_GALLERY_*` environment variables (route, state, colour set, sheet, phase, window size, text scale, synthetic diff size, frame timing, snapshot file) and a snapshot hook (`Window::take_snapshot` saved as PNG through `image`; since the second pass it installs the testing backend with the software renderer before any window exists, so nothing is shown). PowerShell scripts under `spikes/design-studio/scripts/` drive the renders (61 images in about 8 s headless; the first pass made 252 images in 320 s with a shown window), the first-pass keyboard walks (keys through `SendKeys`, focus read through UI Automation; replaced by the headless walk, AMS-D50), the real-renderer 5,000-line diff benchmark and UIA reads. `slint-viewer` is not used: the compile loop takes about 1.5 minutes per `.slint` change, a clean release build about 4 minutes. `cargo run --release --example uia_tree` prints the UIA 3 properties a screen reader uses (landmark type, live setting, heading level, dialog flag).
- Test hooks: `i-slint-backend-testing` needs `SLINT_EMIT_DEBUG_INFO=1` at build time (set in `.cargo/config.toml` of the crate); the enumeration tests (TST-54 to TST-56) compile the sources again through `slint::slint!` and list buttons and accessible strings at run time, because Slint has no run-time list of a component's callbacks.
- Host settings read by `src/host.rs` (read only): high contrast (`SPI_GETHIGHCONTRAST`), client-area animation and text size. Standard widgets follow `Palette.color-scheme`, which the host sets from `Tokens.scheme-override`.
- Crate versions from its `Cargo.lock`: `slint` and `slint-build` 1.19.1 (features `std`, `backend-winit`, `renderer-femtovg`, `renderer-software`, `accessibility`, `compat-1-2`), `i-slint-backend-winit` 1.19.1, `image` 0.25.10 (PNG only), `similar` 3.3.0 (feature `inline`), `i-slint-backend-testing` 1.19.1 (feature `renderer-software`, a regular dependency because the gallery host uses it), `i-slint-core` 1.19.1, dev-dependencies `pulldown-cmark` 0.13.6 and `uiautomation` 0.26.0, `windows` 0.101.0 (0.62.2 also resolves transitively).
- Component inventory: 44 building blocks (40 counted after compile plus `AmsCheckBox`, `AmsSwitch`, `AmsProgress` and `AmsCombo` in `ui/controls.slint`, AMS-D46, built and tested), plus 6 globals (`Tokens`, `Nav`, `Sample`, `StateWords`, `MarkWords` and the test-only `Probe`) and 11 screens; the three that carry risk are the coverage grid, the diff list and the sheet focus trap.

### 6.4 Headless UI test harness (SPK-10, SPK-1, SPK-9)

- Rule: UI proofs run on the Slint testing backend and never use real operating-system input or bring a window to the front (AMS-D50). Everything runs with `cargo test` in `spikes/design-studio/` (36 tests, 0 failed, including the text spacing and text size checks of AMS-D66; the first 26 ran in about 12 s of test time after the build; the first build with the headless dependencies takes a few minutes).
- Code: `src/headless.rs` (platform setup with `TestingBackend` and `renderer_name: "software"`, `open`, key helpers that send Shift and Control as their own key events, `focused` through `WindowInner::focus_item` reported as the nearest accessible element, tree helpers), `src/gallery.rs` (the gallery configuration shared with the host binary), tests `tests/keyboard_walk.rs` (22 steps in 4 tests), `a11y.rs` (focus return in 12 invoker and closer combinations, the `spk9_*` cards and disabled-action checks, landmarks in the headless tree), `layout.rs`, `diff_scroll.rs`, `controls.rs` (3 tests), `spk1_markdown_tr.rs`, `enumeration.rs` (TST-54 to TST-56), `contrast.rs`, `similar_inline.rs`; transcripts in `docs/spikes/spk-10-slint-design/evidence/headless-*.txt`.
- Reading the tree: `ElementHandle` needs `SLINT_EMIT_DEBUG_INFO=1` at build time; the backend lists only items inside the viewport, so tests that read a whole page use a tall window (1,700 to 3,200 logical px). Layout numbers depend on the installed fonts and the scale factor 1.0 (a snapshot at another scale panics, AMS-Q68).
- Not covered headless: the UI Automation properties AccessKit computes (landmark type, heading level, dialog flag, inherited live setting), screen-reader speech, GPU frame pacing and working set, contrast themes and animation settings, real display scales.

### 6.5 Metadata store entity diagram (schema steps 0001 to 0009)

The diagram below is drawn from the product step files `crates/ams-store/src/steps/0001_core.sql` to `0009_folder_targets.sql` (SQLite 3.55.0 through `rusqlite` 0.44.0). Steps 0001 to 0003 are the schema proven in SPK-4 (the proof diagram and constraint notes are in `docs/spikes/spk-04-metadata-store/er-diagram.md`); step 0004 adds `snapshot_entry.ordinal` (AMS-D54) with `UNIQUE (snapshot_id, ordinal)`, backfilled from the key digits, and restore reads `ORDER BY ordinal`; steps 0005 to 0007 hold the Phase 1 scan observations and the custom folders; step 0008 holds the Phase 2 operation journal: five more allowed transitions (AMS-D84), the kind, snapshot and restored operation of an operation, per-path progress, the known-good flag of a snapshot and the audit history; step 0009 holds the Phase 3 skill folder targets, two tables that belong to a folder as a unit (the tree fingerprints of an operation and the tree fingerprint of a snapshot), while the files of a folder keep their rows in `operation_path` and `snapshot_entry` (AMS-D91). Notation: `PK` primary key, `FK` foreign key, `UK` unique. Solid lines are foreign keys, all `ON DELETE RESTRICT`; the dotted line is a trigger-enforced rule with no foreign key. Every table is `STRICT`. Checksums (SHA-256 of the step text with LF line endings, pinned in a test): 0005 `ff8d7ea51c80968c3e9d8f0f2782004954783f1b219bd37f329dd16db15007b6`, 0006 `205490f5187c223d42d96b90f487bcba009480763ce72887189e36ae50fb566f`, 0007 `2a04cbfa5e4ea4557b584fed58df65d527c5002cc25f1efcc64994b9947b260d`, 0008 `0607b8ce09eb1381c2d699aef834b6c145e746962e66edb3b6113628ab408e75` (computed from the step file, not yet pinned in a test), 0009 `6e3789fcea3fab3eb16cda7cbb33e5d1c37f18da7469239bff3a40209dfc5679` (same computation).

```mermaid
erDiagram
    ams_schema_steps {
        INTEGER step PK "step number"
        TEXT name
        TEXT algo "CHECK = sha256"
        BLOB checksum "CHECK length 32, SHA-256 of the step text with LF line endings"
        INTEGER applied_at "UTC milliseconds"
        TEXT product "product version that applied the step"
    }
    operation_transition {
        TEXT from_state PK
        TEXT to_state PK
    }
    operation {
        INTEGER seq PK "order authority"
        BLOB id UK "CHECK length 16, UUID v7"
        BLOB plan_id "CHECK length 16"
        TEXT state "CHECK in 11 states"
        TEXT reason_code "nullable, stable code"
        INTEGER recovery_attempts "default 0"
        INTEGER created_at "seconds since the epoch (AMS-D83)"
        INTEGER updated_at
        TEXT kind "step 0008: CHECK one of 7 operations or raw_edit"
        BLOB snapshot_id "step 0008: nullable, length 16"
        BLOB restores_id "step 0008: nullable, length 16, the operation a restore restores"
    }
    operation_path {
        BLOB operation_id PK, FK "step 0008: operation(id) RESTRICT"
        INTEGER idx PK "CHECK >= 0"
        TEXT path_token "path token, 1 to 1024"
        TEXT adapter_id "max 64"
        TEXT source_id "max 128"
        TEXT display "tokenized display path, max 400"
        INTEGER before_length "nullable, null when absent"
        BLOB before_digest "nullable, length 32"
        INTEGER after_length "nullable"
        BLOB after_digest "nullable, length 32"
        TEXT progress "CHECK pending, snapshotted, written, verified, rolled_back, rollback_failed"
    }
    audit_history {
        INTEGER seq PK "step 0008"
        BLOB operation_id FK "operation(id) RESTRICT"
        BLOB plan_id "length 16"
        TEXT kind "CHECK one of 7 operations or raw_edit"
        TEXT adapters "id@major.minor list, max 400"
        BLOB snapshot_id "nullable, length 16"
        BLOB restores_id "nullable, length 16"
        TEXT result "CHECK succeeded, no_change, failed, recovered, partial_recovery"
        TEXT codes "stable AMS- codes only, max 400"
        INTEGER recorded_at "seconds"
    }
    audit_path {
        INTEGER audit_seq PK, FK "step 0008: audit_history(seq) RESTRICT"
        INTEGER idx PK
        TEXT path_token "path token"
        INTEGER before_length "nullable"
        BLOB before_digest "nullable, length 32"
        INTEGER after_length "nullable"
        BLOB after_digest "nullable, length 32"
    }
    snapshot {
        INTEGER seq PK "order authority"
        BLOB id UK "CHECK length 16"
        BLOB operation_id FK "operation(id) RESTRICT"
        INTEGER created_at "seconds (AMS-D83)"
        INTEGER verified "CHECK 0 or 1"
        INTEGER known_good "step 0008: CHECK 0 or 1"
    }
    snapshot_entry {
        BLOB snapshot_id PK, FK "snapshot(id) RESTRICT"
        TEXT entry_key PK "opaque name of the stored file"
        INTEGER ordinal UK "step 0004, AMS-D54: creation order; UNIQUE with snapshot_id"
        TEXT target_token "path token, never an absolute path"
        TEXT kind "CHECK file or link"
        INTEGER byte_length "CHECK >= 0"
        TEXT algo "CHECK = sha256"
        BLOB digest "CHECK length 32"
    }
    setting {
        TEXT key PK
        TEXT kind "CHECK bool, int, enum, path_token"
        TEXT value "typed by kind, never a secret"
    }
    note_count {
        INTEGER id PK
        INTEGER n
    }
    installed_content {
        INTEGER seq PK "order authority"
        BLOB id UK "CHECK length 16"
        BLOB fingerprint "CHECK length 32"
        TEXT kind "CHECK = skill"
        INTEGER created_at
    }
    binding {
        INTEGER seq PK "order authority"
        BLOB id UK "CHECK length 16"
        TEXT target_token "path token"
        INTEGER created_at
    }
    content_reference {
        BLOB installed_id PK, FK "installed_content(id) RESTRICT"
        BLOB binding_id PK, FK "binding(id) RESTRICT"
    }
    scan_run {
        INTEGER seq PK "order authority; step 0005"
        BLOB id UK "CHECK length 16, UUID v7"
        TEXT state "CHECK completed, cancelled, failed"
        TEXT reason_code "nullable, GLOB AMS-*, max 32"
        INTEGER started_at "UTC milliseconds"
        INTEGER finished_at "CHECK >= started_at"
    }
    detected_client {
        BLOB scan_run_id PK, FK "scan_run(id) RESTRICT"
        TEXT surface_id PK "code a-z0-9_, max 40"
        TEXT version "nullable, charset 0-9A-Za-z.+_-, max 64"
        TEXT detection_state "CHECK detected, not_found, unreadable, unsupported_version"
    }
    source {
        INTEGER seq PK "step 0006"
        BLOB scan_run_id FK "scan_run(id) RESTRICT; UNIQUE with source_key"
        TEXT source_key UK "adapter source id, max 100"
        TEXT surface_id "code"
        TEXT path_token "tokenized path, no drive, backslash, scheme or .."
        TEXT scope "CHECK user, project, workspace, profile, managed, runtime_state, plugin_provided"
        TEXT ownership "code a-z_, max 32"
        TEXT format "CHECK json, jsonc, toml, markdown_front_matter, markdown"
        TEXT confidence "CHECK verified, compatible, unverified, unknown"
        TEXT read_state "CHECK present, not_found, unreadable, too_large"
        TEXT parse_state "CHECK valid, empty, malformed, unreadable, not_found, unsupported_schema"
        INTEGER byte_length "nullable, CHECK >= 0"
        TEXT algo "nullable, CHECK = sha256; null exactly when fingerprint is null"
        BLOB fingerprint "nullable, CHECK length 32; required when read_state is present"
        TEXT adapter_version "nullable, charset, max 64"
    }
    observed_item {
        INTEGER seq PK
        INTEGER source_seq FK "source(seq) RESTRICT; UNIQUE with kind and identity"
        TEXT artefact_kind "CHECK mcp_server, skill, instruction"
        TEXT identity "max 200, no :// and no @"
        BLOB fingerprint "CHECK length 32"
    }
    observed_item_alias {
        INTEGER item_seq PK, FK "observed_item(seq) RESTRICT"
        TEXT alias PK "max 200, no :// and no @"
    }
    source_diagnostic {
        INTEGER seq PK
        INTEGER source_seq FK "source(seq) RESTRICT"
        TEXT code "AMS- followed by A-Z0-9-, max 32"
        INTEGER line "nullable, >= 1"
        INTEGER column_no "nullable, >= 1, needs line"
    }
    custom_folder {
        INTEGER seq PK "step 0007"
        BLOB id UK "CHECK length 16"
        TEXT path_token UK "tokenized path"
        INTEGER enabled "CHECK 0 or 1"
        INTEGER added_at
    }
    operation_tree {
        BLOB operation_id PK, FK "step 0009: operation(id) RESTRICT; one row per folder operation"
        TEXT folder_path "path token of the skill folder, 1 to 1024"
        TEXT folder_name "1 to 100"
        TEXT adapter_id "max 64"
        TEXT source_id "max 128"
        BLOB before_digest "nullable, length 32, tree fingerprint before; null when the folder did not exist"
        BLOB after_digest "nullable, length 32, tree fingerprint planned; null when the plan removes the folder"
        INTEGER before_files "CHECK >= 0, and 0 when before_digest is null"
        INTEGER after_files "CHECK >= 0, and 0 when after_digest is null"
    }
    snapshot_tree {
        BLOB snapshot_id PK, FK "step 0009: snapshot(id) RESTRICT; only for a snapshot of a folder"
        TEXT folder_path "path token of the folder the copies came from"
        BLOB digest "CHECK length 32, tree fingerprint the copies must have"
        INTEGER file_count "CHECK >= 0"
        INTEGER byte_count "CHECK >= 0"
        INTEGER link_count "CHECK >= 0, links recorded and not copied"
    }
    operation ||--o{ snapshot : "operation_id"
    operation ||--o| operation_tree : "operation_id"
    snapshot ||--o| snapshot_tree : "snapshot_id"
    operation ||--o{ operation_path : "operation_id"
    operation ||--o{ audit_history : "operation_id"
    audit_history ||--o{ audit_path : "audit_seq"
    snapshot ||--o{ snapshot_entry : "snapshot_id"
    installed_content ||--o{ content_reference : "installed_id"
    binding ||--o{ content_reference : "binding_id"
    operation_transition ||..o{ operation : "trigger operation_state_guard on state"
    scan_run ||--o{ detected_client : "scan_run_id"
    scan_run ||--o{ source : "scan_run_id"
    source ||--o{ observed_item : "source_seq"
    observed_item ||--o{ observed_item_alias : "item_seq"
    source ||--o{ source_diagnostic : "source_seq"
```

`ams_schema_steps`, `setting` and `custom_folder` have no relationship to another table. `ams_schema_steps` is created by the runner before step 1 and holds one row per applied step.

| Table | Step | Purpose |
|---|---|---|
| `ams_schema_steps` | runner (before step 1) | One row per applied schema step: number, name, SHA-256 of the step text, time and product version. A changed step text, or a step number the product does not know, stops the open (`SchemaChecksumMismatch`, `SchemaNewerThanProduct`). |
| `operation_transition` | 0001, 0008 | The allowed state changes of an operation (`from_state`, `to_state`): 18 from step 0001 and 5 from step 0008 (AMS-D84). Read by the trigger `operation_state_guard`. |
| `operation` | 0001 | The journal of one mutation operation: state (11 values), stable `reason_code`, recovery attempts, times. At startup the states `snapshotting`, `applying`, `verifying` and `recovering` become `recovery_required` with reason `AMS-ENG-016` (AMS-D87; the store proof wrote `process_interrupted`). Step 0008 adds the kind, the snapshot and the operation a restore restores. |
| `snapshot` | 0001 | One snapshot per operation: its id, owning operation and whether it was verified. The files live outside the database in a per-operation folder. |
| `snapshot_entry` | 0001 | The index of a snapshot: one row per stored file or recorded link, with a path token, length and SHA-256 digest. It holds no file content. |
| `setting` | 0001 | Non-secret settings with a kind (`bool`, `int`, `enum`, `path_token`) that restricts the value. Values needed before the database opens (data root, portable marker) are not stored here. |
| `note_count` | 0002 | A one-column test table that gives the runner a second step to apply. Product steps do not need it. |
| `installed_content` | 0003 | Installed content (kind `skill`) identified by id and a 32-byte fingerprint. It is what the deletion guard protects. |
| `binding` | 0003 | A place that uses installed content, identified by a path token. |
| `content_reference` | 0003 | One row per binding that retains installed content. Both sides are `RESTRICT`, so a reference is released by deleting its row before either side can be deleted. |
| `snapshot_entry.ordinal` | 0004 | Creation order of the entries of one snapshot (AMS-D54); restore reads and verifies them `ORDER BY ordinal`. |
| `scan_run` | 0005 | One recorded scan: id, how it ended (`completed`, `cancelled`, `failed`), a stable reason code and the times. Written once in one `BEGIN IMMEDIATE` transaction after the scan; pruned by the retention rule of AMS-D70. |
| `detected_client` | 0005 | The detection result per surface of one run, with the version text when metadata gave one. |
| `source` | 0006 | One observed source of one run: tokenized path, scope, ownership code, format, adapter confidence, read and parse state, length and SHA-256 of the bytes read. The bytes themselves are never stored. |
| `observed_item` | 0006 | One MCP server, skill or instruction found in a source: kind, normalized name and a 32-byte fingerprint. |
| `observed_item_alias` | 0006 | Client-native names of an observed item. |
| `source_diagnostic` | 0006 | A stable code with an optional line and column per source. No message text and no excerpt. |
| `custom_folder` | 0007 | The custom scan folders the user added, as path tokens (`$HOME/...`, `$APPDATA/...`), with an enabled flag. |
| `operation_path` | 0008 | One row per file of an operation: the path token (the same text as `snapshot_entry.target_token` of its snapshot), the adapter and source, the length and SHA-256 before and after (null when absent) and how far the path got. Recovery reads it after a crash. |
| `snapshot.known_good` | 0008 | Set after the operation that made the snapshot was verified; retention never removes the last known-good snapshot of a target (AMS-D30). |
| `audit_history` | 0008 | One audit record per finished operation, recovery or restore: kind, adapters with contract version, snapshot, the operation a restore restores, result and stable codes (acknowledged warnings as `AMS-WRN-NNN`, AMS-D87). No message text. |
| `audit_path` | 0008 | The paths of an audit record with the hashes before and after. |

Keys, constraints and triggers:

- Row identity: tables that hold domain rows have `seq INTEGER PRIMARY KEY` (the order authority, because a UUID v7 across restarts is not one) and `id BLOB NOT NULL UNIQUE CHECK (length(id) = 16)` (the identifier other tables refer to). Foreign keys point at `id`, not at `seq`.
- Foreign keys: `snapshot.operation_id` to `operation.id`, `snapshot_entry.snapshot_id` to `snapshot.id`, `content_reference.installed_id` to `installed_content.id`, `content_reference.binding_id` to `binding.id`. They hold only while `PRAGMA foreign_keys` is on, so every connection goes through the `configure` step of the runner; `PRAGMA foreign_key_check` is the detector.
- Trigger `operation_state_guard` (before update of `operation.state`): a changed state must exist as a pair in `operation_transition`, otherwise the update aborts with `invalid_operation_transition`; a same-state update is allowed. Trigger `installed_content_retained` (before delete on `installed_content`): aborts with `content_retained` while any `content_reference` row names the content, also when `foreign_keys` is off on the connection.
- `CHECK` constraints: id and plan id are 16 bytes; digest and fingerprint are 32 bytes; `algo` is `sha256`; `verified` is 0 or 1; `byte_length >= 0`; `snapshot_entry.kind` is `file` or `link`; `operation.state` is one of the 11 states; `setting.kind` is one of four non-secret kinds.
- No column holds a credential value or snapshot content. The reviewed exceptions of the deny-list scan (part S7-10 of the GT-06 suite, `crates/ams-store/tests/gt06_s7_store.rs`) are `snapshot_entry.target_token`, `binding.target_token`, `source.path_token` and `custom_folder.path_token` (path tokens, bounded by `CHECK` constraints) and `setting.value` (restricted by `kind`). The run of 2026-12-17 saw 17 tables, 87 columns and 18 `BLOB` columns, each an identifier, a digest, a fingerprint or a checksum.
- Observation rows refer to their run: `detected_client` and `source` by `scan_run.id`, the rows below a source by `source.seq` (they have no identity outside the run). A run is write-once; pruning deletes the children first in one transaction. The latest observation set is the newest run with state `completed`.
- `PRAGMA application_id` is `0x414D5301` on a database AMS created. Pragmas on every connection: WAL, `synchronous` FULL, `foreign_keys` ON, `trusted_schema` OFF, `busy_timeout` 5000 ms.

## 7. Product workspace

The product Cargo workspace sits at the repository root (`Cargo.toml`, `resolver = "3"`, `exclude = ["spikes"]`). The Phase 0 workspaces under `spikes/` stay unchanged as evidence; the product crates hold copies of the code those proofs settled, adapted to the layering below. Workspace values: edition 2024, `rust-version = "1.95"`, `license = "Apache-2.0"`, `version = "0.2.0"`, `publish = false`, toolchain 1.100.1 in `rust-toolchain.toml`, `Cargo.lock` committed, every third-party crate pinned with `=` in `[workspace.dependencies]` to the version of the spike lock files (section 6.2) and declared there before the crate that uses it (`unused_workspace_dependencies` is allowed for that reason).

### 7.1 Crates and allowed edges

| Crate | Role | May depend on (normal and build) |
|---|---|---|
| `ams-domain` | Domain entities and rules; pure | nothing |
| `ams-view` | Redacted, pre-formatted UI data: the read view models of Phase 1; `ClientId` has eight clients in matrix order (`ClientId::COUNT`), the three of Phase 6 last (`AMS-D129`) | nothing |
| `ams-service-api` | The UI's `Service` trait (implemented for `Arc<S>` too), commands, events and the cancel token | `ams-view` |
| `ams-adapter-api` | Adapter traits, capability rows, error model, path tokens, shared front-matter, Markdown and MCP JSON readers | nothing (serde, thiserror and the pure parsers only) |
| `ams-adapter-codex`, `ams-adapter-kilo`, `ams-adapter-kiro`, `ams-adapter-copilot-cli`, `ams-adapter-copilot-vscode`, `ams-adapter-claude-code`, `ams-adapter-cursor`, `ams-adapter-cline` | Adapters of the eight clients (MCP servers, skills, instructions) with embedded TOML descriptors; the last three (Phase 6) each carry one verified MCP write row and a `write` module for it | `ams-adapter-api` and a pure parser |
| `ams-registry` | Registry and capability validator, metadata-only detection over a `MetadataProbe`, custom paths; names no client | `ams-adapter-api` |
| `ams-core` | Read service (discover, read, parse, normalize, effective-layer and shadowing analysis), inventory, fingerprint, the traits of the ports and their fakes (`ports`, `link`, `process`, `mode`), snapshot entry types, the central redactor | domain, view, service API, adapter API, registry |
| `ams-platform` | Windows implementations: bounded filesystem with `LinkPort`, metadata probe and long-path resolver, atomic replace, locks, job-object runner, network with the per-user proxy, update check, clipboard, logging, diagnostics export, single instance, host environment and appearance, window helpers | `ams-core`, `ams-registry` |
| `ams-store` | SQLite runner, steps 0001 to 0009 (`src/steps/*.sql`), settings, snapshot index, scan observations, custom folders, the operation journal and audit history (`SqliteJournal`) | `ams-core` |
| `ams-ui` | Slint screens, controller, window hosting (geometry, second-start raise) and the `headless` feature (test driver over the Slint testing backend) | `ams-view`, `ams-service-api` |
| `ams-contract-tests` | Test harness for the adapter contract and the fixture-driven read tests; not linked into the app | `ams-adapter-api`, `ams-service-api`, `ams-view`; dev: the adapters, the registry and the core |
| `ams-bin` (package `agentmindstudio`, library `ams_app`, binary `ams`) | Wiring: builds the registry from the eight adapters, the application service `ams_app::app::AppService` (AMS-D75) with its write side `WriteSide`, the process life cycle and the window entry | every product crate |

- Dev-dependency edges are checked on their own: `ams-store` may use `ams-platform` in its tests; `ams-contract-tests` may use the adapters, the registry and the core; `ams-bin` uses `ams-ui` with the `headless` feature in its tests.
- Layer rules in code: no `windows`, `windows-sys`, `cap-std`, `cap-fs-ext`, `process-wrap` or `ureq` outside `ams-platform`; `rusqlite` only in `ams-store` (it re-exports `Connection` for the wiring crate); `slint`, `slint-build` and `i-slint-backend-testing` only in `ams-ui` (the testing backend is an optional dependency behind `headless`). Adapters may depend directly only on `ams-adapter-api`, `serde`, `serde_json`, `toml_edit`, `jsonc-parser`, `saphyr` and `thiserror`.
- The traits of the ports live in `ams-core` because services take them as generics (AMS-D48); `ams-platform` implements them and the shared test bodies (`port_bodies`) run against the fakes and the real implementations. The application service takes every outside effect as a field of `ams_app::app::Ports` (open a root, the metadata probe, the long-path resolver, the process port, the update check, the browser, the clock), so the product passes `real_ports()` and the tests pass spies.
- `unsafe` code exists only in `ams-platform` (module-level `allow(unsafe_code)` on the Win32 modules) and, for generated code, in `ams-ui`.
- Snapshot code is split along the same line: `ams_platform::snapshot` copies and restores files, `ams_store::snapshot` records and reads the index rows.
- The write side (`ams_app::app::WriteSide`, Phase 2): the engine of `ams-core` over the real ports, built at the first switch to Standard mode and never before (INV-16): `FileDiscover` rebuilt for every call from the host environment of the last scan, `FileWrite` with its lock folder `$AMS_DATA/locks` (AMS-D81), `FileSnapshots` in `$AMS_DATA/snapshots` with the retention policy and the 5 GiB cap (orphan folders removed when the engine is built), `SqliteJournal` in the same database, `SystemClockIds`, and an `ItemResolver` that turns the item keys of the last scan into binding targets and reads the portable definition again through the adapter. The journal, the audit history and the snapshot index store path tokens (`$HOME/...`, `$CODEX_HOME/...`) and never a resolved path; the snapshot index rows of `FileSnapshots::entries` are tokenized with the same text before `SqliteJournal::record_snapshot`. One `ModeGate` guards the write port and the snapshot store, so a switch back to read-only stops a write at the next call. Raw Config text is unredacted here before the plan (AMS-D85). The history reads the journal in either mode.
- Screens of the three Phase 6 clients (`AMS-D129`, `AMS-D130`): `ams_app::app::phase6` builds what the Clients, Inventory and Coverage screens say about Claude Code, Cursor and Cline from the registry, the detected versions and the last scan: the access of a declaration (written when a verified write row's range holds the detected version, blocked when it does not, read-only without a write row or when deprecated, INV-7), one layer card per MCP declaration (a declaration whose `inside` names a per-key part, such as `projects.<path>.mcpServers`, owns the items of the file that carry an entry), the version chip and line, the cell notes, the Binding access row and the footnote. The five earlier clients take none of these lines, so their views keep their content. `ams-ui` draws them in `layers.slint` (chips and note), `screens.slint` (detail rows, plan warning, deprecated block, footnote), `controls.slint` (`WrapTabs`) and `grid.slint` (column version line, cell note, sideways `ScrollView` with a 100 px minimum column); `headless.rs` adds `select_layer_named`, `snapshot_png`, `set_text_scale` and `set_dark`.
- The process life cycle (`ams_app::shell::run`): parse the command line, refuse an elevated start, take the per-user instance name or forward to the first instance, open the log, run the entry, one shutdown path. The product entry `ui_entry` opens the service on the real profile and runs the window with the Windows appearance and the saved geometry; with `AMS_NO_WINDOW=1` the shell runs `headless_entry` instead and creates no window and no event loop on any path (AMS-D76).

### 7.2 Check command

`cargo xtask check [--fast]` runs, in order, with the wall time of each step printed at the end: `fmt`, `clippy` (`--workspace --all-targets --locked -D warnings`), `nextest` (`--workspace --locked`, `INSTA_UPDATE=no`), `doctest`, `skills-runner` (`cargo test --release --locked` in `spikes/skills-runner/`, the contract, capture, gate and update tests), `deny` (skipped by `--fast`), `fixtures` (verifier and secret scan over `fixtures/`) and `layering` (the edge rules above, `purity`, `ui-deps` and `clippy-copies`). `cargo xtask layering`, `purity`, `ui-deps`, `clippy-copies`, `skills` and `fixtures` run alone. The rule functions take plain data, so the xtask tests feed them synthetic graphs.

- Needs `cargo-nextest` 0.9.154 and `cargo-deny` 0.22.3 on `PATH`.
- Result on the reference host, 2026-12-17, full check without `--fast`, exit 0, warm build: fmt 0.8 s, clippy 2.0 s, nextest 99.3 s, doctest 4.7 s, skills-runner 10.2 s, deny 1.5 s (advisories, bans, licenses and sources ok), fixtures 0.5 s, layering 0.5 s, total 119.5 s; an earlier warm run of the same tests took 75.0 s (nextest 55.9 s). The first run of the day from an empty target folder took 184.1 s for clippy and 203.8 s for nextest.
- Tests: nextest 493 run, 493 passed, 10 skipped (ignored by default): `agentmindstudio` 51, `ams-adapter-api` 27, `ams-adapter-copilot-cli` 1, `ams-adapter-copilot-vscode` 2, `ams-adapter-kiro` 1, `ams-contract-tests` 136, `ams-core` 24, `ams-domain` 3, `ams-platform` 135, `ams-store` 37, `ams-ui` 46, `ams-view` 3, `xtask` 27; the skills runner 68 tests in its own workspace.
- GT-06 TST-S7 suite in the product workspace (the parts of SPK-12): S7-01 to S7-03 and S7-18 in `crates/ams-platform/tests/gt06_s7_fs.rs`, S7-04 to S7-09 in `crates/ams-platform/tests/gt06_s7_process.rs` (with the helper programs `echo-args` and `spawner` of that crate), S7-10 to S7-15 in `crates/ams-store/tests/gt06_s7_store.rs`, S7-16 in `crates/ams-contract-tests/tests/gt06_s7_adapters.rs`, S7-17 in the `fixtures` tests of `xtask`. Each prints one `PART` line with its evidence (`--nocapture`).
- Phase 2 result on the reference host, 2026-12-17, full check without `--fast`, exit 0, code state 67891ff, warm build: fmt 1.1 s, clippy 27.7 s, nextest 99.6 s, doctest 6.6 s, skills-runner 10.1 s, deny 1.4 s (advisories, bans, licenses and sources ok), fixtures 0.5 s, layering 0.5 s, total 147.6 s. nextest 771 run, 771 passed, 12 skipped: `agentmindstudio` 77, `ams-adapter-api` 27, `ams-adapter-copilot-cli` 1, `ams-adapter-copilot-vscode` 2, `ams-adapter-kiro` 1, `ams-contract-tests` 229, `ams-core` 88, `ams-domain` 3, `ams-platform` 174, `ams-store` 49, `ams-ui` 87, `ams-view` 6, `xtask` 27.
- Phase 2 product tests in `crates/ams-bin/tests/` on a sandbox profile under `%TEMP%` built from the fixtures, through the real ports and the real store, with a test registry whose Codex and Kilo MCP rows carry a verified write table (`tests/common/write.rs`; the shipped descriptors stay read-only): `service_write.rs` (19 tests: read-only gates, every write with a snapshot and an audit record, TST-36, rollback, Raw Config, TST-43 failure injection at every write step of both files and during the snapshot, outside edits, permission loss, a held file, a reparse swap, a failed rollback, the stray temporary file, the snapshot cap, the drift types of a review), `crash_write.rs` (3 tests: a child process, the same test binary started with one ignored test selected, is killed between two files, after the second temporary file and during the snapshot; the next start shows recovery required and the recovery action restores every file), `ui_write_walk.rs` (the headless walk through Settings, Inventory, Plan, Compare, the review, Apply, Activity and Restore against the real service).
- Phase 3 result on the reference host, 2026-12-17, full check without `--fast`, exit 0, code state 8dce38c, warm build: fmt 1.6 s, clippy 1.5 s, nextest 90.0 s, doctest 7.6 s, skills-runner 10.2 s, deny 1.4 s (advisories, bans, licenses and sources ok), fixtures 0.6 s, layering 0.5 s, total 113.5 s; the first run after the integration, with a cold build of the whole workspace, took 315.7 s (clippy 126.5 s, nextest 166.8 s). nextest 946 run, 946 passed, 16 skipped (ignored by default): `agentmindstudio` 94, `ams-adapter-api` 29, `ams-adapter-copilot-cli` 1, `ams-adapter-copilot-vscode` 2, `ams-adapter-kiro` 1, `ams-contract-tests` 268, `ams-core` 129, `ams-domain` 3, `ams-platform` 210, `ams-service-api` 2, `ams-store` 56, `ams-ui` 109, `ams-view` 11, `xtask` 31; the skills runner contract and gate tests ran in their own workspace (step `skills-runner`).
- Phase 4 result on the reference host, 2026-12-17, full check without `--fast`, exit 0, code state 36588e7, warm build: fmt 1.8 s, clippy 5.4 s, nextest 104.2 s, doctest 8.9 s, skills-runner 23.5 s, deny 1.5 s (advisories, bans, licenses and sources ok, 19 duplicate-crate warnings), fixtures 0.6 s (16 manifests, 123 cases, 0 findings), layering 0.6 s (17 crates), total 146.5 s; the run before it took 285.8 s. nextest 1107 run, 1107 passed, 17 skipped (ignored by default), with `cargo-nextest` 0.9.154 and `cargo-deny` 0.22.3.
- Phase 4 product tests in `crates/ams-bin/tests/`: `skills_wiring.rs` (4 tests), `skills_e2e.rs` (2 tests and the ignored owner-run real install), and `skills_exit.rs` (6 tests: the headless flow with a spy on every process the runner starts, the failure injection at every step, the malicious package suite, the restore from Activity, the redaction scan of the view, log, database and manifests, and the GT-08 source rules). They run on a sandbox profile and a sandbox data folder under `%TEMP%`, with the pinned runner installed offline into a sandbox folder, a local git server and a fake search endpoint on 127.0.0.1 (`tests/common/skills.rs`, `Lab`). The spy is a node preload that `NODE_OPTIONS` hands to the runner: it wraps the `child_process` functions and logs the runner start, the telemetry variables and every child, so a skill script that started would be in the log. The folder-write seam of `WriteHooks` fails the guarded write at a chosen step.
- Phase 6 tests (`AMS-D115` to `AMS-D129`), counted in the full check of 2026-12-18 (1295 tests run, 1295 passed, 26 skipped): TST-41 in `crates/ams-contract-tests/tests/claude_code_rows.rs` (26), `cursor_rows.rs` (27) and `cline_rows.rs` (26), each with the fixture cases, the preservation cases, the random-edit suite (10,000 scripts), the file-hash precondition and, for Claude Code, the rule that every byte outside the text of `mcpServers` is unchanged; TST-42 in `claude_code_compat.rs`, `cursor_compat.rs` and `cline_compat.rs` (9 each); the read suites `claude_code_read.rs` (20), `cursor_read.rs` (15) and `cline_read.rs` (17); and `crates/ams-bin/tests/phase6_journeys.rs` (7 tests, one write journey per client plus read-only and stale-write checks, on a sandbox profile through the read service and the engine, with a restore that returns the exact earlier bytes). Ignored: one owner-run client-load test per client (`claude_code_owner_run.rs`, `cursor_owner_run.rs`, `cline_owner_run.rs`) and three tests that state the wanted behaviour for nested skills and rules (`AMS-D123`).
- Phase 6 result on the reference host, 2026-12-18, full check, exit 0: fmt 2.1 s, clippy 38.5 s, nextest 245.6 s, doctest 8.5 s, skills-runner 15.9 s, deny 2.0 s (advisories, bans, licenses and sources ok), fixtures 0.9 s (25 manifests, 222 cases, 270 case files, 0 findings), layering 0.6 s (20 crates), total 314.0 s.
- Phase 6 screens (`AMS-D129`, `AMS-D130`), full check on the reference host, 2026-12-18, exit 0, working tree over a778944: fmt 2.1 s, clippy 1.4 s, nextest 102.3 s, doctest 8.8 s, skills-runner 33.9 s, deny 1.8 s, fixtures 0.9 s, layering 0.6 s (20 crates), total 151.7 s; nextest 1321 run, 1321 passed, 27 skipped (ignored owner-run and evidence). New: `crates/ams-bin/tests/p6_screens.rs` (15 tests on the real service over a sandbox profile built from the fixtures, with one generated project-only server, and the ignored `evidence` render: `cargo test -p agentmindstudio --test p6_screens evidence -- --ignored`, PNG files to the folder named by `AMS_P6_SHOTS`), `crates/ams-ui/src/tests/p6.rs` (10 headless tests: tab roles, chips and their accessible names, the tab wrap at text size 2.25, the eight columns with version lines, the sideways scroll at 980 px, the list sentences, light and dark renders), and two parse tests in `ams-adapter-api`; existing tests updated for the eight clients: `service_read.rs`, `vertical_slice.rs` (a client with no file shows its not-detected page), `ams-ui` `a11y.rs`, `collisions.rs` (cell height 102 at line height 1.5), `keyboard.rs`, `states.rs`. A one-off run of `gt06_s7_process` `s7_08_cancellation` failed under the parallel load of one earlier full check and passed alone and in the next full check.
- Phase 5 release commands: `cargo xtask package` builds with the static C runtime and every local folder remapped (AMS-D114), then runs `package-verify`: the local-path scan of every packaged file, the imports, the `asInvoker` manifest, the starts without a window, a cold-start median of 5, and the upgrade and uninstall check on a sandbox profile. `cargo xtask release-tests [<test args>]` runs `service_read`, `vertical_slice`, `phase3_exit`, `skills_exit`, `skills_e2e` and `release_form` of `agentmindstudio`, the `ams-ui` library tests and the `ams-platform` update tests in the release profile with the package flags, plus `AMS_UI_DEBUG_INFO=1` so the release UI keeps the element debug info the headless queries need. `crates/ams-bin/tests/release_form.rs`: TST-29, TST-60 (5 outcomes through the service and the Settings page, the rebuilt page address, the code search), the two upgrade tests, the ignored large-inventory measurement and the ignored real-profile upgrade.
- Phase 3 product tests: `crates/ams-bin/tests/phase3_exit.rs` (17 tests) on a sandbox profile under `%TEMP%` built from the fixtures, through the real ports, the real store and the registry the product ships. The sandbox gives the verified clients a detected version the way a scan reads it: an npm package manifest for the Codex CLI, an extension folder name for Kilo in VS Code, and a Kiro CLI the metadata probe pretends is on `PATH` (`tests/common/mod.rs` `Profile::install_client_versions`, `Counts::fake_kiro_cli`); no client program starts. The suite holds the INV-7 check of every write row, FR-SYNC-12 (6 MCP target combinations and 2 skill root combinations, each rolled back to the exact bytes), journeys B (2 tests), C, D, F and G each through the service and on the headless interface, TST-28 and TST-54 (7 pure instruction sources, 77 refused requests, Raw Config included) and the Copilot and sibling surfaces. Beside it: `crates/ams-contract-tests/tests/engine_version_gate.rs` (8 tests, the version gate on the three MCP rows and the two skill rows), `engine_shared_source.rs` (2), `write_rows.rs` (TST-41: a fixture proof and a random-edit proof for each of the three rows, plus the preservation and block cases), `compat_matrix.rs` (TST-42, 9 tests) and `skill_writes.rs`; `crates/ams-core/tests/folder_engine.rs` (28), `crates/ams-platform/tests/folder_write.rs` (20) and `folder_engine_real.rs` (17, one owner-run) for the folder engine; `xtask/src/profile.rs` (4 tests) for the profile backup and diff. The sandbox suites of Phase 2 now run on the same registry rule: a test registry gives the Codex CLI, Kiro CLI and Kilo in VS Code rows a write table with a wide range, and the sandbox installs those versions.
- Phase 1 product tests in `crates/ams-bin/tests/`: `vertical_slice.rs` (the real service and the real screens on the testing backend), `service_read.rs` (five surfaces, TST-37, TST-48, settings, geometry, update check, export, short-name roots), `binary.rs` (starts `ams.exe` only through one helper that sets `AMS_NO_WINDOW=1`, a sandbox `AMS_DATA_DIR` and an own `AMS_INSTANCE_KEY`; a test fails when another file starts the binary), `owner_checks.rs` (ignored: the real-profile detection run and the real-window test).
- Tests that need the product owner and are ignored by default: `owner_checks.rs` `real_profile` and `real_window` (both passed once on the reference host on 2026-12-17), the public-internet tests of `ams-platform` (`p17_net`), the real clipboard test, the browser test of `window.rs` and the 100,000-file snapshot test of `ams-store`. Phase 3 adds the owner-run tests that read the real profile or start a real client: `owner_checks.rs` `real_write_rows` (read-only), `owner_run.rs` (starts the Codex CLI and the Kiro CLI against a sandbox home) and `folder_engine_real.rs` `a_real_client_lists_the_installed_skill`; their commands, effects and rollback are in the roadmap, Phase 3 exit status.
- `deny.toml` keeps the rules of section 6.1 and adds the licence `CDLA-Permissive-2.0` (the root certificate data of `webpki-roots` behind `RealNet`) and `process-wrap` as a wrapper of the banned `windows@0.101.0` edge.
- Clippy: every crate has a `clippy.toml`. The pure crates (`ams-domain`, `ams-view`, `ams-adapter-*`) share one copy with the full list of banned filesystem, environment, process, network, clock, thread and unordered-collection entry points; `ams-core`, `ams-registry` and `ams-service-api` share a second copy; `ams-ui` has its own list; all copies allow `unwrap`, `expect`, `panic` and printing in tests. `xtask clippy-copies` fails when the copies in a group differ.

### 7.3 Setup file module outline (Phase 7; core built in step 3, sheets built in step 5; `AMS-D133` to `AMS-D140`)

No new crate, no store step and no new package: `sha2` and `serde_json` were already pinned, `ams-core` now names `serde` directly (the strict reader refuses a repeated member) and `ams-bin` names `toml_edit` (it reads the value maps of a Codex file for the export scan), both already in the lock file. The layering rules of 7.1 hold unchanged.

Built files and their tests (step 3, narrow runs green):

| Place | Files | Tests |
|---|---|---|
| `crates/ams-core/src/setup/` | `mod.rs`, `error.rs`, `canon.rs`, `format.rs`, `scan.rs`, `ports.rs`, `fakes.rs`; one `pub mod setup;` line in `lib.rs` | `tests/setup_format.rs` 25 (TST-63 to TST-66, member rules, canonical form, codes), `tests/setup_scan.rs` 25 (TST-61, TST-62 at unit level) |
| `crates/ams-platform/src/setupfile.rs` | `RealSetupFile`, `validate_output`, a write hook for failure injection | `tests/setupfile.rs` 13 (TST-66, TST-73, TST-75 file halves) |
| `crates/ams-view/src/setup.rs`, `crates/ams-service-api/src/setup.rs` | view types, `SetupService` with a not-available default, `WritePlanRequest::AddFromSetup` | 1 unit test of the default |
| `crates/ams-bin/src/app/setup.rs` | `SetupSide` (export preview and export, import read, per-client cells, the targets of `AMS-D136`, the import plan through the engine), `SetupOptions`; a raw-server reader and the setup hook in `writeside.rs` | `tests/setup_journeys.rs` 14 (TST-61 to TST-63 through the service, TST-64 to TST-69, TST-71 into Codex and Kilo, TST-72, TST-74, TST-76) |
| `crates/ams-ui/ui/setup.slint` | `ExportSheet`, `ImportSheet`, `StepStrip`, `QueueLine`, the `SetupStore` and `SetupActions` globals; two `SheetKind` values in `data.slint`; the two buttons in `screens.slint` (Inventory heading row, Clients block of a client with no config); `in-sheet` on `WrapTabs` | covered by `p7.rs` |
| `crates/ams-ui/src/setupctl.rs`, `convert_setup.rs` | `SetupController` (export flow, import stepper, the queue of one-server plans: plan, review, acknowledge, confirm, apply, next, stop at the first refusal), the `FilePicker` port, redacted conversion to the Slint structs; `WriteController::restore_operation` for the Restore button | `src/tests/p7.rs` 31 and one ignored render (`fakesetup.rs`: fake setup service, a write service that refuses the n-th plan, a fake chooser) |
| `crates/ams-bin/src/app/mod.rs`, `lib.rs` | `AppService` owns the `SetupSide` over the real file port (`setup_service()`); the UI entry calls `ams_ui::run_complete` with no file chooser | `tests/setup_journeys.rs` and the headless journey of the sheets over the real service |

Step 5 limits: the product lends no native file chooser (`AMS-Q26`), so Browse is absent and the path is typed; the Inventory buttons sit in the heading row; the Clients entry shows for a detected client whose config does not exist yet (health Not configured). The renders of every state in light and dark are in `docs/spikes/spk-10-slint-design/shots/` (`*-p7-*.png`). Tests of the sheets live in `src/tests/p7.rs` beside the other headless suites because they read the generated window types.

Limits of the first build, each a decision for a later step: an import plans one server per Add plan (`AMS-D139`); a reference is only the four forms of `AMS-D134`, so Kilo's own `{env:NAME}` form, a bare variable name in Codex `env_http_headers` and a Codex `bearer_token_env_var` are not exported as secret names (the first two block the export); the compatibility cell of a server for a client is the worst class of the matrix over every source client; the round trip is run into the clients the sandbox registry makes writable (Codex and Kilo) and the six proved rows are checked in the shipped registry.

Planned shape of the whole slice:

| Place | Content | Step |
|---|---|---|
| `crates/ams-core/src/setup/` | `format.rs` strict parse of format 1 and the limits; `canon.rs` canonical bytes and `SHA256("ams.setup.v1\n" + canonical)`; `scan.rs` the secret, reference and user-path scan over `Redactor`; `error.rs` `SetupError`; `ports.rs` `SetupFilePort` (bounded read, create-new write) and `fakes.rs` | 3.1 |
| `crates/ams-platform/src/setupfile.rs` | the real `SetupFilePort`: read of at most 262,145 bytes with no reparse follow, atomic same-folder write with an overwrite flag, output path validator | 3.2 |
| `crates/ams-view/src/setup.rs`, `crates/ams-service-api/src/setup.rs` | redacted view types and the `SetupService` trait (not-available default); `WritePlanRequest::AddFromSetup` in `write.rs` | 3.3 |
| `crates/ams-bin/src/app/setup.rs` | the service: export preview and export, import read, the per-client compatibility, the plan through `WriteSide` | 3.4 |
| `crates/ams-ui/ui/setup.slint`, `src/setupctl.rs`, `src/convert_setup.rs` | the Export and Import sheets and their controller | 5.1, 5.2 |

Error codes of the layer `SET` (stable; each has the four-part user text of INV-13 written in step 3.1, and none carries a path, a value or file text):

| Code | Meaning |
|---|---|
| `AMS-SET-001` | Unknown format: the `format` number is missing, not an integer or not 1 |
| `AMS-SET-002` | Bad checksum: the content does not match `sha256` |
| `AMS-SET-003` | Too large: more than 262,144 bytes, more than 64 servers or a field over its limit |
| `AMS-SET-004` | Malformed: not JSON, truncated, wrong shape, unknown member or duplicate server name |
| `AMS-SET-005` | Export blocked: a plaintext secret was found (server and field named, no value) |
| `AMS-SET-006` | Export blocked: a path under the user profile was found (server and field named) |
| `AMS-SET-007` | The output file exists and the overwrite was not confirmed |
| `AMS-SET-008` | The output path is refused (relative, wrong extension, a client or data folder, a reserved name) |
| `AMS-SET-009` | The output file could not be written; no partial file remains |
| `AMS-SET-010` | The setup file cannot be opened or read, or it is a reparse point |
| `AMS-SET-011` | No server is selected |
| `AMS-SET-012` | The setup file changed on disk after it was read; read it again |

An import that reaches the plan uses the existing codes of the plan and the engine (`AMS-ADP-002` for a version outside the proved range, the external-change refusal for a changed target).
