---
baseline_schema: "3.1.0"
pack: "agentmindstudio"
document: "roadmap"
status: "draft"
updated: "2026-12-15"
code_ref: "256c8ee"
---

# AgentMindStudio (AMS) - Roadmap and gates

Milestones from research to MVP release and beyond. Status: all planned; the repository holds no code. The MVP is Phases 0 to 5. Phases 6 to 8 are post-MVP. Reasons for choices live in `agentmindstudio.hallucination.md`; requirements live in `agentmindstudio.introduction.md`.

## Conventions

- Phases are sequential unless a dependency line says otherwise. A phase is complete only when its exit criteria are shown with fixtures and a release-form build.
- "Supported" means discover, parse, validate, plan, write, re-read and restore are all verified; reading alone is not write support.
- The gates table below is the single owner of gate status. Phases cite gates and do not restate their state.
- Status words: planned, implemented, verified, supported. Entry order: read adapters may start once the read foundation passes its boundary suite; mutation starts only after the read-only vertical slice exits and the mapped entry suites pass for that operation; mutating skills workflows also need GT-08; instruction mutation stays out of MVP.

## Phase 0 - Research and foundation spikes

Status: planned. Depends on: nothing. Goal: remove the decisions that could force a redesign and produce first evidence for every technical choice before product code is written.

Spikes (each records its evidence in the gates table and closes its open questions through the product owner):

| Spike | Subject | Open questions |
|---|---|---|
| SPK-1 | Slint licence, backend and renderer, shell lifecycle, component inventory, Markdown and clipboard helpers, table feasibility | AMS-Q1, AMS-Q2, AMS-Q4, AMS-Q16, AMS-Q23, AMS-Q25, AMS-Q26, AMS-Q27 |
| SPK-2 | Rust toolchain and workspace skeleton, one check command, test stack, task runner, dependency policy | AMS-Q3, AMS-Q8, AMS-Q42, AMS-Q43 |
| SPK-3 | Platform primitives: bounded filesystem, atomic replace and locks, argument-array process execution, job objects, concurrency and cancellation, read-only enforcement, limits | AMS-Q5, AMS-Q6, AMS-Q9, AMS-Q33, AMS-Q34, AMS-Q41, AMS-Q57 |
| SPK-4 | Metadata store, schema steps with checksums, snapshot format, app-data layout, hashes, identifiers, time | AMS-Q28, AMS-Q29, AMS-Q31, AMS-Q32 |
| SPK-5 | Adapter contract proof with two structurally different adapters, error model, UI to service boundary | AMS-Q7, AMS-Q10, AMS-Q11, AMS-Q12, AMS-Q13, AMS-Q14 |
| SPK-6 | Parser and writer round trips (JSON, JSONC, TOML, YAML front matter, Markdown), fingerprint rules, path tokens | AMS-Q20, AMS-Q21, AMS-Q22 |
| SPK-7 | Client probes on the reference host, version evidence, VS Code profile resolution, fresh fixtures | AMS-Q18, AMS-Q19, AMS-Q56 |
| SPK-8 | Skills runner compatibility in an isolated sandbox, gateway parsing, prerequisites, optional direct fetch | AMS-Q35, AMS-Q37, AMS-Q39, AMS-Q38 |
| SPK-9 | Secrets, redaction, diagnostics and logging, accessibility support in Slint | AMS-Q30, AMS-Q50, AMS-Q17 |
| SPK-10 | Native Slint design exploration of the flows, diff rendering, apply review placement | AMS-Q15, AMS-Q24 |
| SPK-11 | Packaging, signing and update feasibility, uninstall behaviour | AMS-Q52, AMS-Q53, AMS-Q54, AMS-Q55 |

Product questions answered in this phase with the owner: AMS-Q36, AMS-Q40, AMS-Q44, AMS-Q45, AMS-Q46, AMS-Q47, AMS-Q48, AMS-Q49, AMS-Q51.

Exit criteria:

- GT-01, GT-02, GT-03, GT-04, GT-05 and the Phase 1 part of GT-06 are passed.
- GT-07 (open design gate) has an accepted design direction for the first read-only screens.
- The Slint licence, renderer, storage engine and skills-runner direction are recorded as closed decisions in the hallucination document by the product owner.
- The adapter interface and compatibility states are approved.
- At least one valid and one failure fixture exists for each of the fifteen surface-by-artifact read capabilities, or the row is explicitly marked unverified because the client is absent.
- Secret and snapshot policies are documented.
- No unresolved question can change the storage or transaction model.

## Phase 1 - Read-only foundation

Status: planned. Depends on: Phase 0. Goal: useful visibility without changing any user configuration.

Deliverables: application scaffold; platform ports (paths, bounded filesystem, argument-array process); adapter registry and client detection; read-only adapters for the five surfaces; bounded path discovery with custom paths; parsers for JSON, JSONC, TOML, YAML front matter and Markdown; normalized inventory; metadata schema and repositories populated from observations (no secrets, no snapshot bytes); redaction and sensitive-field classification; effective-layer and shadowing analysis; Overview, Clients, Inventory, Coverage, structured detail and redacted raw views; metadata-only diagnostics export with no content and no secrets; credential-store and release-packaging ports only when a use case needs them.

Exit criteria:

- GT-06 (read foundation boundary suite) passes.
- The app detects all five surfaces on a Windows test matrix.
- A malformed config cannot crash the scan (TST-37).
- Every displayed item shows source path, scope, ownership and adapter confidence.
- Read-only mode performs no mutation, no package install and no network call, and its process-launch behaviour matches the decision on AMS-Q18 (TST-48).
- The first read-only vertical slice (discover, parse, normalize, display for one locally present source) is demonstrated on fixtures that pass verification.

## Phase 2 - Safe mutation engine

Status: planned. Depends on: Phase 1 and the write-related entry suites of GT-06. Goal: transactional writes before broad sync.

Deliverables: file fingerprints and external-change detection; snapshot creation, retention, restore preview and verification; declarative sync plan with field diffs; endpoint and provenance identity, alias links, collisions and intentional-difference classification; raw and semantic diff UI; conflict actions and lossy-conversion warnings; the seven operations; atomic replace and multi-file orchestration; post-write adapter re-read; audit history and one-click rollback; Raw Config through the same pipeline; failure-injection tests.

Exit criteria:

- Every write has a snapshot and an audit record.
- Injected failures leave the original config intact or automatically restored (TST-43).
- Reapplying an applied plan changes nothing (TST-36).
- Rollback restores the exact pre-operation state.
- A documented recovery path exists for every mutating feature.
- The entry suites TST-S1, TST-S2 and TST-S6 pass.

## Phase 3 - MVP writable adapters

Status: planned. Depends on: Phase 2. Goal: end-to-end inventory and manual MCP/skill sync across the five surfaces with read-only instruction intelligence.

Deliverables: global MCP write for both Copilot surfaces and the three other harnesses; user-scope skill write per surface capability; preserved read-only instruction views; coverage matrix of missing MCP, skill and instruction bindings; portable MCP structure separated from per-client credential overrides in comparison and plans; enable/disable where supported; source-target compatibility matrix with plain-language conversion text; restart/reload guidance per client; fixtures for formatting, comments, unknown-field preservation and precedence.

Exit criteria:

- FR-SYNC-12 is met on the supported target combinations, and each write-capable capability row is verified per INV-7 with round-trip tests (TST-41, TST-42).
- Journeys B, C, D, F and G (TST-30, TST-31, TST-32, TST-34, TST-35) pass.
- Instruction sources expose no mutation action (TST-28, TST-54).

## Phase 4 - Skills command center

Status: planned. Depends on: Phase 2 and GT-08. Goal: expose the skills command family without a terminal.

Deliverables: per FR-MKT-1 to FR-MKT-13 plus: prerequisite and exact runner identity detection; gateway with timeouts and failure taxonomy; staged mutation converted to a reviewed target plan; find, list, add/use preview, staging fetch, inspection (files, manifest, symlinks, executable content), target and scope selection, exact command and telemetry display, sanitized streamed progress and cancellation, contract-change detection even on a zero exit, re-scan and validate after install, rollback of incomplete installs, update, remove and init.

Exit criteria:

- FR-MKT-13 is met: a new user can find, inspect, install, list, use, update, remove and initialize skills without a terminal, and no skill script runs merely because a package was previewed or installed.
- A failure leaves no untracked partial target directory.
- TST-S3 (malicious package suite) and Journey E (TST-33) pass.

## Phase 5 - MVP hardening and private release

Status: planned. Depends on: Phases 3 and 4. Goal: a release-form build the owner can use daily.

Deliverables: accessibility verification of every flow (GT-09); performance test with large skill inventories and a cold-start measurement; release-form build verification including clean exit and no elevation (GT-10); recovery guide for every mutating feature; supported-client and version matrix with known limitations; pilot measurement of MET-1 to MET-6 where feasible; decision on AMS-Q38 (MCP connection test) executed or deferred.

Exit criteria:

- All seven journeys (TST-29 to TST-35) pass on the release-form build.
- GT-09 and GT-10 are passed.
- No unresolved Critical or High security finding; upgrade and uninstall preserve user-owned configuration.
- Known limitations are published in the supported-client matrix.

## Phase 6 - Additional client adapters (post-MVP)

Status: planned. Depends on: Phase 5. Goal: Claude Code, Cursor and Cline adapters (global config, MCP, instruction/rule, skill), deprecated-path warnings without silent moves, per-version fixtures, documented global-scope coverage per adapter. Exit: each write-capable adapter passes the full transaction and round-trip suite; unsupported features remain visible and do not disappear during unrelated writes; the core domain and transaction model are unchanged.

## Phase 7 - Optional profiles and portable bundles (post-MVP)

Status: planned. Depends on: Phase 5. Goal: validate the need first (FR-PROF-1), then create, rename, duplicate and delete profiles; versioned manifest, content, checksums, provenance and declared secret dependencies; staged import through a normal plan. Exit: exported bundles contain no detected secret by default; older bundle versions upgrade by an explicit testable path; import never directly overwrites active config. Requires TST-S5.

## Phase 8 - Public release hardening (post-MVP)

Status: planned. Depends on: Phase 5. Goal: signed installers and binaries; integrity-checked update workflow with rollback; accessibility and keyboard review; performance test with large skill inventories; external security review of process execution and file operations; published supported-client matrix; opt-in privacy-preserving crash reporting. Exit: no unresolved Critical or High findings; upgrade and uninstall preserve user-owned configuration; a recovery path exists for every mutating feature. Requires AMS-Q53 and AMS-Q54 closed.

## Backlog beyond Phase 8

Automatic sync for selected clients and assets (FR-AUTO-1); hooks, agents, prompts, plugins, model/provider settings and permissions as artifact kinds; macOS then Linux; encrypted cloud or Git sync and team policy (FR-TEAM-1); project-scope discovery.

## Gates

### Gate model

Each gate has an owner, what it blocks, dependencies, evidence, a pass condition and invalidation triggers. States: planned, in progress, blocked, passed, failed, superseded. A gate reopens when any of its listed triggers occurs. A completion record states: gate, previous state, new state, review date, owner, environment and versions, artifacts, verification evidence, limitations, confirmation that no invalidation trigger fired, and the roadmap and architecture sections affected. Owner for every gate: the product owner until reassigned.

### Gates table

| Gate | State | Blocks | Depends on |
|---|---|---|---|
| GT-01 Platform foundation primitives | planned | Phase 1 | SPK-2, SPK-3 |
| GT-02 Adapter and capability contract proof | planned | Phase 1 adapters | GT-01 |
| GT-03 Client surface probes on the reference host | planned | adapters, fixtures | SPK-7 |
| GT-04 Fixture pack and secret scan | planned | Phase 1 adapters | GT-03 |
| GT-05 Metadata schema and operation journal | planned | Phase 1 persistence | SPK-4 |
| GT-06 Security entry suites | planned | read foundation, first write, snapshots, skills, exports | GT-01 |
| GT-07 UI design and flow acceptance (open design gate) | planned | production screens | SPK-1, SPK-10 |
| GT-08 Skills runner compatibility evidence | planned | Phase 4 | SPK-8 |
| GT-09 Accessibility verification | planned | Phase 5 exit | GT-07 |
| GT-10 Release-form build verification | planned | Phase 5 exit | Phase 3 |

### Gate details

- GT-01: pass condition is TST-44 to TST-49 passing on the reference host with the chosen Rust toolchain and Slint build, non-elevated, including a clean exit of the window application. Invalidation: a major toolchain, Slint or Windows platform change.
- GT-02: pass condition is TST-50: two structurally different adapters through one registry with no per-client conditionals, deterministic output, a capability validator that rejects invalid write rows, instruction rows that cannot declare write, and secret-free serialized errors. Invalidation: an adapter contract major version change.
- GT-03: pass condition is that each of the fifteen read rows (five surfaces by three artifacts) has been probed on the reference host with source, format, ownership, precedence and reload evidence and a recorded client version, or is explicitly marked unverified because the client is absent. The probe records metadata only: no config bytes, no child names, no resolved user paths, no auth state. Unknowns listed in the introduction (section 5.6) are recorded as unknown. A new client version or a changed path or format reopens the gate for that row.
- GT-04: pass condition is a fixture set for every read-supported row with the scenarios of `agentmindstudio.sourcecode.md` section 5, a verifier that fails on the conditions listed there, and a secret scan with zero hits. Invalidation: new client versions or a scenario added by a new finding.
- GT-05: pass condition is TST-47 and TST-52. Invalidation: a schema change that touches secrets, snapshots or the operation state machine.
- GT-06: pass condition is the suites of `agentmindstudio.sourcecode.md` section 4.2 passing for the capability they block. TST-S7 blocks Phase 1; TST-S1, TST-S2 and TST-S6 block Phase 2; TST-S3 blocks Phase 4; TST-S4 blocks MCP connection tests; TST-S5 blocks diagnostics with content and exports. Invalidation: the reopening triggers in section 4.4 of that document.
- GT-07: pass condition is an accepted native Slint design for the flows in `agentmindstudio.useguide.md`, with the accessibility criteria A11Y-1 to A11Y-7 shown to be achievable in the chosen Slint version and the redaction rule shown to hold in the component API. The visual design itself is open until this gate.
- GT-08: pass condition is TST-51 for the chosen runner or backend and pinned version, including the hazards in FR-MKT-12 and the isolated sandbox rule. Invalidation: a pin, invocation, output shape, command set, runtime or gateway contract change.
- GT-09: pass condition is TST-53 to TST-59 on the release-form build.
- GT-10: pass condition is TST-49 on the release-form build plus TST-29 to TST-35.

## Risks

| Risk | Impact | Mitigation |
|---|---|---|
| Slint accessibility support is insufficient for grid navigation or live announcements | Accessibility criteria cannot be met | SPK-9 probe before design acceptance; GT-07 |
| Format-preserving writers cannot round-trip a client format | Writes damage hand-maintained files | SPK-6 and TST-41 gate each write capability |
| Client formats or paths change faster than adapters | Wrong reads or writes | GT-03 re-probe, schema/capability gate (AMS-D10) |
| Skills runner contract drifts or needs a second runtime | Skills workflow unreliable or heavy to install | AMS-Q35, GT-08, gateway abstraction |
| Secret false negatives in redaction | Leak in diagnostics or export | Metadata-only defaults, TST-S5 before any content export |
| Windows lock and atomicity differences | Lost or torn writes | Advisory locks, fingerprint just before replace, fail closed, TST-S1 |

## Next action

Phase 0, SPK-2 then SPK-1:

1. Install and pin the MSVC Rust toolchain on the reference host, create a Cargo workspace skeleton with one placeholder crate and the single check command, commit it, and record the result against AMS-Q3 and AMS-Q42.
2. Build a minimal Slint window on that skeleton and measure the candidate renderers (SPK-1), recording the licence terms found against AMS-Q1; bring both results to the product owner to close the questions.
