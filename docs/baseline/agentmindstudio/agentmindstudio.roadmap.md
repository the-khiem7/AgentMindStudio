---
baseline_schema: "3.1.0"
pack: "agentmindstudio"
document: "roadmap"
status: "active"
updated: "2026-12-15"
code_ref: "41c24fd"
---

# AgentMindStudio (AMS) - Roadmap and gates

Milestones from research to MVP release and beyond. Status: Phase 0 is in progress (research written, most proofs run, gates GT-02 and GT-05 passed); Phases 1 to 8 are planned and the repository holds no product code, only spike workspaces under `spikes/`. The MVP is Phases 0 to 5. Phases 6 to 8 are post-MVP. Reasons for choices live in `agentmindstudio.hallucination.md`; requirements live in `agentmindstudio.introduction.md`.

## Conventions

- Phases are sequential unless a dependency line says otherwise. A phase is complete only when its exit criteria are shown with fixtures and a release-form build.
- "Supported" means discover, parse, validate, plan, write, re-read and restore are all verified; reading alone is not write support.
- The gates table below is the single owner of gate status. Phases cite gates and do not restate their state.
- Status words: planned, implemented, verified, supported. Entry order: read adapters may start once the read foundation passes its boundary suite; mutation starts only after the read-only vertical slice exits and the mapped entry suites pass for that operation; mutating skills workflows also need GT-08; instruction mutation stays out of MVP.

## Phase 0 - Research and foundation spikes

Status: in progress. Depends on: nothing. Goal: remove the decisions that could force a redesign and produce first evidence for every technical choice before product code is written.

Spike status words: done (every procedure ran and passed), partial (some procedures ran, others not run or blocked), blocked (nothing can run on the reference host), in progress (proofs are being run now). The reference host is defined in the introduction, section 2.

| Spike | Status | Questions closed | Questions still open |
|---|---|---|---|
| SPK-1 Slint licence, renderer, shell, components | partial | AMS-Q1, AMS-Q2 | AMS-Q4, AMS-Q16, AMS-Q23, AMS-Q25, AMS-Q26, AMS-Q27, AMS-Q60 |
| SPK-2 Toolchain, workspace, check command | partial | AMS-Q3, AMS-Q8, AMS-Q42, AMS-Q43 | AMS-Q59 |
| SPK-3 Platform primitives | partial | AMS-Q5, AMS-Q33, AMS-Q34, AMS-Q41, AMS-Q57 | AMS-Q6, AMS-Q9, AMS-Q61 |
| SPK-4 Metadata store, snapshots | done | AMS-Q28, AMS-Q29, AMS-Q31, AMS-Q32 | none |
| SPK-5 Adapter contract, errors, UI boundary | done | AMS-Q7, AMS-Q10, AMS-Q11, AMS-Q12, AMS-Q13, AMS-Q14 | none |
| SPK-6 Parsers, fingerprint, path tokens | done | AMS-Q20, AMS-Q21, AMS-Q22 | none |
| SPK-7 Client probes | partial | AMS-Q56 | AMS-Q18, AMS-Q19 |
| SPK-8 Skills runner | partial | AMS-Q35 | AMS-Q37, AMS-Q38, AMS-Q39 |
| SPK-9 Secrets, logging, accessibility in Slint | partial | AMS-Q30, AMS-Q50 | AMS-Q17, AMS-Q63 |
| SPK-10 Slint design exploration | partial | AMS-Q15 (direction only), AMS-Q24 | AMS-Q58, AMS-Q64 |
| SPK-11 Packaging, signing, update | partial | AMS-Q52, AMS-Q53, AMS-Q54 | AMS-Q55, AMS-Q62 |

Evidence paths (under `docs/spikes/`, code under `spikes/`):

- SPK-1: `spk-01-slint-foundation/README.md` sections 14 to 16, `accessibility.md` section 9, `widget-inventory.md`; code `spikes/hello-window/`. Partial: P1.5 blocked, P1.8, P1.9, P1.10 not run, P1.2 and P1.4 partial, P1.6 and P1.7 partial.
- SPK-2: `spk-02-toolchain-workspace/README.md` sections 10 to 12; code `spikes/toolchain-skeleton/`. P2 to P8 pass; P1 (install path) partial because the toolchain was already present.
- SPK-3: `spk-03-platform-primitives/results.md`; code `spikes/platform-store/crates/platform-primitives` and `slint-bridge`. P1 to P4, P6 to P12 pass; P5 partial (registry value 0 blocked).
- SPK-4: `spk-04-metadata-store/results.md`; code `spikes/platform-store/crates/metadata-store`. H1 to H8, H10 pass (H8 at 100,000 files is an extrapolation); H9 partial (daylight saving untestable).
- SPK-5: `spk-05-adapter-contract/spk-05-adapter-contract.md` section 9A and `spk-05-error-model-and-ui-boundary.md` section 5A; code `spikes/adapter-contract/`. P5-1 to P5-6 and P5-8 to P5-16 pass or partial as recorded; P5-7 (optional) blocked.
- SPK-6: `spk-06-parsers-roundtrip/` (three documents); code `spikes/adapter-contract/crates/ams-proofs`. P6-1 to P6-11 pass; P6-12 moved to SPK-7.
- SPK-7: `spk-07-client-probes/README.md` sections 3 to 13, scripts in `scripts/`; fixtures in `fixtures/clients/`. Section 8 proofs blocked or partial.
- SPK-8: `spk-08-skills-runner/README.md` sections 11 to 13 and `procedure.md`; code `spikes/skills-runner/`.
- SPK-9: secrets and logging `spk-09-secrets-logging/results.md` (S1 to S10 pass), Slint accessibility `spk-01-slint-foundation/accessibility.md` section 9 (A1, A4, A8 pass; A2, A5, A7 partial; A3, A9 not run; A6 blocked); code `spikes/platform-store/crates/secrets-logging`, `spikes/hello-window/uia-probe/`.
- SPK-10: `spk-10-slint-design/` (README, tokens, screens, diff-and-preview, components, proofs); code `spikes/design-studio/`. Results are in `spk-10-slint-design/results.md`, screen captures in `shots/` and keyboard-walk transcripts in `evidence/`. Proof 1 (sketches compile), 3 (keyboard walk, 22 of 22 after fixes) and 8 (enumeration tests TST-54 to TST-56) pass; proofs 2, 4, 5, 6 and 7 are partial; proof 9 is decided (AMS-D46).
- SPK-11: `spk-11-packaging-signing/README.md` sections 11 to 13; code `spikes/hello-window/packaging/`, `spikes/hello-window/wix/`, `spikes/update-check/`.

Product questions answered in this phase with the owner: AMS-Q36, AMS-Q40, AMS-Q44, AMS-Q45, AMS-Q46, AMS-Q47, AMS-Q48, AMS-Q49, AMS-Q51 (all still open).

### Phase 0 exit rule

Phase 0 closes when the research is written, every proof has run and every Phase 0 gate passes. Remaining on the first two parts:

- Research: written for all eleven spikes. Open questions with missing proof or input are listed in the spike table and in the hallucination document.
- Proofs still to run, grouped in the blocked-by-host table below and in "Proofs not yet run on the reference host".
- Gates: GT-01, GT-03, GT-04, GT-06, GT-07 and GT-08 are not passed (gates table); GT-02 and GT-05 are passed. GT-09 and GT-10 belong to Phase 5.
- The Slint licence, renderer, storage engine and skills-runner direction are closed decisions (AMS-D22, AMS-D34, AMS-D43, AMS-D42); the adapter interface and compatibility states are approved (AMS-D31); secret and snapshot policies are decided (AMS-D44, AMS-D30).
- At least one valid and one failure fixture exists for each of the fifteen surface-by-artifact read capabilities (155 fixture files in 16 manifests), with six rows marked unverified because the client is absent (AMS-D27).
- GT-07 (open design gate) has no accepted design yet: the direction is Patchbay (AMS-D26), the proofs are partial and its missing list is in the gate details.
- No unresolved question can change the storage or transaction model: none of the open questions does.

### Proofs blocked by the reference host

| Proof | Needs | Unblock step |
|---|---|---|
| SPK-1 P1.5 renderer fallback without a GPU and in a remote session | A VM without GPU acceleration or a remote desktop session | Start a Windows VM with a basic display adapter, or open an RDP loop-back session from a second account, then run `spikes/hello-window/scripts/run-renderer.ps1` |
| SPK-1 A6 and SPK-10 proof 6.3 high contrast | Windows contrast themes switched on | In a throwaway Windows profile or VM, switch Settings, Accessibility, Contrast themes to Aquatic, Desert, Dusk and Night sky and re-run the UIA and render probes |
| SPK-1 A2 and SPK-10 proof 4 Narrator and NVDA transcripts for the coverage grid and the apply sheet | A screen reader driven interactively with a listener; NVDA is system software, a Narrator session speaks on the shared desktop | Install NVDA in a VM and run Narrator and NVDA on the gallery window (`spikes/design-studio/`) while a person records the announcements, or record events with Accessibility Insights |
| SPK-1 P1.4, A7 and SPK-10 proof 7 real display scale 100, 150, 200 percent and Windows text size 150 and 225 percent | Changing system display and text-size settings | Change them in a throwaway VM and re-run the capture scripts at each setting |
| SPK-2 P1 install path (rustup, Build Tools) and SPK-11 P1 clean-machine run | A clean Windows VM without the toolchain and without the Visual C++ redistributable | Create the VM, run the documented install steps, then start the portable zip with the static-CRT build |
| SPK-3 P5 long paths with `LongPathsEnabled` = 0 | Elevation to change the registry value | In a throwaway VM set the value to 0 and run the two registry-0 combinations |
| SPK-3 P6 partial states 1176 and 1177 | A way to make the second rename of a replace fail | No method was found on the reference host (states not reachable); restore from snapshot is proven (SPK-4 H7). Define the method before the proof is retried |
| SPK-3 P3 cloud placeholder tag | A folder managed by a cloud-files provider | Provide a synced folder in a test account and run the reparse tag survey on it |
| SPK-4 H9 daylight-saving display | A time zone with daylight saving | Set the time zone in a VM and run the time proof around a change |
| SPK-7 Kiro IDE version and path behaviour | The Kiro IDE install path | Locate or install the IDE, run the version check once |
| SPK-7 Copilot CLI footprint | Copilot CLI installed (system software) | Install it with a throwaway `COPILOT_HOME` and probe the three rows |
| SPK-7 Copilot Chat extension, personal skill and instruction folders | The extension installed in a throwaway VS Code user-data directory | Install `GitHub.copilot-chat` into the throwaway directory and use Chat Diagnostics |
| SPK-7 VS Code profile inheritance for MCP | The editor launched with two profiles | Launch with a throwaway user-data directory holding two profiles |
| SPK-7 Codex empty-override behaviour | An authenticated model session | Create an empty override in a throwaway `CODEX_HOME` and ask the client which files it loaded |
| SPK-7 Kilo `.json` against `.jsonc` precedence and the older skills root | The extension host launched | Launch a throwaway home with conflicting keys and ask which skills it sees |
| SPK-7 reload behaviour per client | Each client launched | Launch each client with a scratch home and record when an edit takes effect |
| SPK-7 TST-40 file symbolic link fixture | Developer Mode or elevation | Enable Developer Mode in a VM, then run `spk-07-client-probes/scripts/reparse-proof.ps1` and the Rust harness |
| SPK-5 P5-7 `cargo semver-checks` (optional) | The tool and a tagged baseline revision | Install `cargo-semver-checks` in a scratch folder and run it with `--baseline-rev` once the contract crate has a first tagged commit |

Proofs of SPK-11 that the decisions made unnecessary: standard-user MSI run and the `HKLM` entry (P3), MSIX virtualization (P6), the Artifact Signing chain (P7) and the Velopack feed and rollback (P5) no longer block anything, because no MSI, MSIX, signing or self-update ships (AMS-D24, AMS-D25, AMS-D41). The SPK-1 P1.1 Qt build is dropped for the same reason: the Qt backend of Slint is rejected (AMS-D34), so its build proof decides nothing.

### Proofs not yet run on the reference host

These need no unblock step; they were outside the pass that ran:

- SPK-1: P1.8 helpers (`arboard`, `rfd`), P1.9 single instance and elevated start, P1.10 tray, geometry persistence, the Markdown transform on the three real skill files and the 200 KB file, closing the main window with the About window open, a custom grid with arrow-key navigation, `@tr()` in a build.
- SPK-2: the fixtures verifier, `insta`, `assert_fs`, the Slint testing backend, exclusivity of the `windows` and `slint` edges, `cargo-deny` wrappers on the product graph, a debug Slint window with the `/STACK` argument.
- SPK-3: the same test bodies against a fake and the real implementation (TST-44 to TST-46, TST-48), the runtime `ModeGate`, the rename fallback with an ACL copy, case-sensitive directory detection.
- SPK-4: H8 measured at 100,000 files, the content-reference half of the deletion guard, settings in the database.
- SPK-8: cancel in the middle of a clone with staging rollback, path redaction in runner messages, `update` with a real upstream change, private repositories, archive and well-known sources, the text parsers of `find`, `check`, `update`, `remove`, `use`, the search endpoint, the malicious package suite.
- SPK-9 (Slint part): A3 cards with Enter and Space, A5 focus return after a dialog, A9 disabled actions.
- SPK-10: proof 7.4 text spacing needs spacing tokens first; the side-by-side diff scroll sync is not measured until the Compare page gives the diff more than one row; the per-screen review (Keep, Revise or Discuss) and the Narrator and NVDA transcripts are in the GT-07 missing list.
- SPK-11: the hash test of client fixtures before and after a package operation (needs the write path), the in-app purge.

## Phase 1 - Read-only foundation

Status: planned. Depends on: Phase 0. Goal: useful visibility without changing any user configuration.

Deliverables: application scaffold; platform ports (paths, bounded filesystem, argument-array process); adapter registry and client detection; read-only adapters for the five surfaces; bounded path discovery with custom paths; parsers for JSON, JSONC, TOML, YAML front matter and Markdown; normalized inventory; metadata schema and repositories populated from observations (no secrets, no snapshot bytes) with the ER diagram added to the pack; redaction and sensitive-field classification; effective-layer and shadowing analysis; Overview, Clients, Inventory, Coverage, structured detail and redacted raw views; the fixtures verifier inside `cargo xtask check`; metadata-only diagnostics export with no content and no secrets; credential-store and release-packaging ports only when a use case needs them.

Exit criteria:

- GT-06 (read foundation boundary suite) passes.
- The app detects all five surfaces on a Windows test matrix.
- A malformed config cannot crash the scan (TST-37).
- Every displayed item shows source path, scope, ownership and adapter confidence.
- Read-only mode performs no mutation, no package install and no network call, and its process-launch behaviour matches the decision on AMS-Q18 (TST-48).
- The first read-only vertical slice (discover, parse, normalize, display for one locally present source) is demonstrated on fixtures that pass verification.

## Phase 2 - Safe mutation engine

Status: planned. Depends on: Phase 1 and the write-related entry suites of GT-06. Goal: transactional writes before broad sync.

Deliverables: file fingerprints and external-change detection; snapshot creation, retention (AMS-D30), restore preview and verification; declarative sync plan with field diffs; endpoint and provenance identity, alias links, collisions and intentional-difference classification; raw and semantic diff UI; conflict actions and lossy-conversion warnings (including the kept-comment flag of AMS-D28); the seven operations; atomic replace and multi-file orchestration; post-write adapter re-read; audit history and one-click rollback; Raw Config through the same pipeline; failure-injection tests.

Exit criteria:

- Every write has a snapshot and an audit record.
- Injected failures leave the original config intact or automatically restored (TST-43).
- Reapplying an applied plan changes nothing (TST-36).
- Rollback restores the exact pre-operation state.
- A documented recovery path exists for every mutating feature.
- The entry suites TST-S1, TST-S2 and TST-S6 pass.

## Phase 3 - MVP writable adapters

Status: planned. Depends on: Phase 2. Goal: end-to-end inventory and manual MCP/skill sync across the five surfaces with read-only instruction intelligence.

Deliverables: global MCP write for both Copilot surfaces and the three other harnesses; user-scope skill write per surface capability; preserved read-only instruction views; coverage matrix of missing MCP, skill and instruction bindings; portable MCP structure separated from per-client credential overrides in comparison and plans; enable/disable where supported; source-target compatibility matrix with plain-language conversion text; restart/reload guidance per client; fixtures for formatting, comments, unknown-field preservation and precedence. The Copilot rows stay `unverified` until an install exists (AMS-D27).

Exit criteria:

- FR-SYNC-12 is met on the supported target combinations, and each write-capable capability row is verified per INV-7 with round-trip tests (TST-41, TST-42).
- Journeys B, C, D, F and G (TST-30, TST-31, TST-32, TST-34, TST-35) pass.
- Instruction sources expose no mutation action (TST-28, TST-54).

## Phase 4 - Skills command center

Status: planned. Depends on: Phase 2 and GT-08. Goal: expose the skills command family without a terminal.

Deliverables: per FR-MKT-1 to FR-MKT-13 plus: prerequisite (Node 22.20 or later) and exact runner identity detection; gateway with timeouts and failure taxonomy; staged mutation converted to a reviewed target plan; find, list, add/use preview, staging fetch, inspection (files, manifest, symlinks, executable content), target and scope selection, exact command and telemetry display, sanitized streamed progress and cancellation, contract-change detection even on a zero exit, re-scan and validate after install, rollback of incomplete installs, update, remove and init.

Exit criteria:

- FR-MKT-13 is met: a new user can find, inspect, install, list, use, update, remove and initialize skills without a terminal, and no skill script runs merely because a package was previewed or installed.
- A failure leaves no untracked partial target directory.
- TST-S3 (malicious package suite) and Journey E (TST-33) pass.

## Phase 5 - MVP hardening and release

Status: planned. Depends on: Phases 3 and 4. Goal: a release-form build the developer can use daily and publish.

Deliverables: accessibility verification of every flow (GT-09); performance test with large skill inventories and a cold-start measurement; release-form build verification including clean exit and no elevation (GT-10); recovery guide for every mutating feature; supported-client and version matrix with known limitations; the About dialog with the `AboutSlint` widget, the AMS licence and third-party notices; the portable zip built by `cargo xtask package` with the Slint Royalty-free licence text and no checksum file (AMS-D41, AMS-D24); the notify-only update check (FLOW-18, FR-UPD-1 to FR-UPD-3, AMS-D25) with its acceptance test TST-60; release notes that state the build is unsigned; pilot measurement of MET-1 to MET-6 where feasible; decision on AMS-Q38 (MCP connection test) executed or deferred.

Exit criteria:

- All seven journeys (TST-29 to TST-35) pass on the release-form build.
- The update check passes TST-60: the five outcomes (update available, up to date, ahead, no release, error) from saved responses, a foreign page address rebuilt from the tag, no request at start-up or from a timer, no request in read-only mode until the user presses the action.
- GT-09 and GT-10 are passed.
- No unresolved Critical or High security finding; upgrade and uninstall preserve user-owned configuration.
- Known limitations are published in the supported-client matrix.

## Phase 6 - Additional client adapters (post-MVP)

Status: planned. Depends on: Phase 5. Goal: Claude Code, Cursor and Cline adapters (global config, MCP, instruction/rule, skill), deprecated-path warnings without silent moves, per-version fixtures, documented global-scope coverage per adapter. Exit: each write-capable adapter passes the full transaction and round-trip suite; unsupported features remain visible and do not disappear during unrelated writes; the core domain and transaction model are unchanged.

## Phase 7 - Optional profiles and portable bundles (post-MVP)

Status: planned. Depends on: Phase 5. Goal: validate the need first (FR-PROF-1), then create, rename, duplicate and delete profiles; versioned manifest, content, checksums, provenance and declared secret dependencies; staged import through a normal plan. Exit: exported bundles contain no detected secret by default; older bundle versions upgrade by an explicit testable path; import never directly overwrites active config. Requires TST-S5.

## Phase 8 - Release hardening (post-MVP)

Status: planned. Depends on: Phase 5. Goal: external security review of process execution and file operations; accessibility and keyboard review repeated; performance test with large skill inventories; published supported-client matrix; opt-in privacy-preserving crash reporting; a revisit of paid or foundation code signing and of an installer when the audience grows (AMS-D24 reopening trigger). Exit: no unresolved Critical or High findings; upgrade and uninstall preserve user-owned configuration; a recovery path exists for every mutating feature.

## Backlog beyond Phase 8

Automatic sync for selected clients and assets (FR-AUTO-1); hooks, agents, prompts, plugins, model/provider settings and permissions as artifact kinds; macOS then Linux; encrypted cloud or Git sync and team policy (FR-TEAM-1); project-scope discovery; self-update (rejected for now, AMS-D25).

## Gates

### Gate model

Each gate has an owner, what it blocks, dependencies, evidence, a pass condition and invalidation triggers. States: planned, in progress, blocked, passed, failed, superseded. A gate reopens when any of its listed triggers occurs. A completion record states: gate, previous state, new state, review date, owner, environment and versions, artifacts, verification evidence, limitations, confirmation that no invalidation trigger fired, and the roadmap and architecture sections affected. Owner for every gate: the product owner until reassigned. Review date of the states below: 2026-12-15, reference host, rustc 1.100.1, Slint 1.19.1.

### Gates table

| Gate | State | Blocks | Depends on |
|---|---|---|---|
| GT-01 Platform foundation primitives | in progress | Phase 1 | SPK-2, SPK-3 |
| GT-02 Adapter and capability contract proof | passed | Phase 1 adapters | GT-01 |
| GT-03 Client surface probes on the reference host | in progress | adapters, fixtures | SPK-7 |
| GT-04 Fixture pack and secret scan | in progress | Phase 1 adapters | GT-03 |
| GT-05 Metadata schema and operation journal | passed | Phase 1 persistence | SPK-4 |
| GT-06 Security entry suites | in progress | read foundation, first write, snapshots, skills, exports | GT-01 |
| GT-07 UI design and flow acceptance (open design gate) | in progress | production screens | SPK-1, SPK-10 |
| GT-08 Skills runner compatibility evidence | in progress | Phase 4 | SPK-8 |
| GT-09 Accessibility verification | planned | Phase 5 exit | GT-07 |
| GT-10 Release-form build verification | planned | Phase 5 exit | Phase 3 |

### Gate details

Each gate lists its pass condition, then what holds and what is missing.

- GT-01: pass condition is TST-44 to TST-49 passing on the reference host with the chosen Rust toolchain and Slint build, non-elevated, including a clean exit of the window application. Invalidation: a major toolchain, Slint or Windows platform change.
  - Holds: TST-44 (SPK-3 P1 to P5), TST-45 (P6 to P8), TST-46 (P9), TST-48 (P12), TST-47 (SPK-4 H2), clean exit and `cargo xtask check` exit 0 from a clean copy at a short path and at a path with spaces (SPK-1 P1.3, SPK-2 P7), all non-elevated; decisions AMS-D33 to AMS-D37 recorded.
  - Missing: the same tests run unchanged against a fake and the real implementation (AMS-Q9), `LongPathsEnabled` = 0 rows (blocked), partial states 1176 and 1177 (blocked), TST-49 on a release-form build of the product (no product exists), the GPU-less run (AMS-Q60, blocked), single instance and elevated start (not run).
- GT-02: passed on 2026-12-15 (previous state planned). Pass condition is TST-50: two structurally different adapters through one registry with no per-client conditionals, deterministic output, a capability validator that rejects invalid write rows, instruction rows that cannot declare write, and secret-free serialized errors. Invalidation: an adapter contract major version change.
  - Holds: P5-1 to P5-6 (Codex TOML and Kilo JSONC adapters, rules V01 to V17 each fired alone, mutation check on V02, V06, V07, V08, 1000 repeated calls identical, a third adapter registered with no core edit); the trait set and version rule accepted (AMS-D31); error serialization sentinel test (P5-10, P5-12, P5-13, P5-16).
  - Limitations: `BoundedName` does not filter a secret-shaped identifier (P5-9) and `McpArtifact.transport` can hold a credential before the fingerprint split (AMS-D32); P5-7 semver check blocked and optional; the candidate envelope is real only for inserts.
- GT-03: pass condition is that each of the fifteen read rows (five surfaces by three artifacts) has been probed on the reference host with source, format, ownership, precedence and reload evidence and a recorded client version, or is explicitly marked unverified because the client is absent. The probe records metadata only: no config bytes, no child names, no resolved user paths, no auth state. Unknowns listed in the introduction (section 5.6) are recorded as unknown. A new client version or a changed path or format reopens the gate for that row.
  - Holds: nine rows observed with versions (Codex 0.125.0, Kiro CLI 3.10.3, VS Code 1.142.0, Kilo 7.8.40); six rows marked unverified (AMS-D27); home semantics for Kiro CLI and Codex CLI observed; versions re-checked.
  - Missing: reload evidence per client (not exercised), VS Code profile inheritance, Kilo key precedence and older skills root, Codex empty override, Kiro IDE and Copilot probes (all in the blocked table).
- GT-04: pass condition is a fixture set for every read-supported row with the scenarios of `agentmindstudio.sourcecode.md` section 5, a verifier that fails on the conditions listed there, and a secret scan with zero hits. Invalidation: new client versions or a scenario added by a new finding.
  - Holds: 16 manifests and 155 fixture files covering TST-1 to TST-27 and TST-37 to TST-39 as listed in SPK-7 section 7; an ad hoc secret scan with zero hits; every case directory is listed in a manifest and every manifest parses.
  - Missing: the verifier (AMS-Q59), the secret scan as an automated step, generated link fixtures for TST-40.
- GT-05: passed on 2026-12-15 (previous state planned). Pass condition is TST-47 and TST-52. Invalidation: a schema change that touches secrets, snapshots or the operation state machine.
  - Holds: 11 runner checks (open plus two steps in 34 to 43 ms), 200 forced kills with 0 damaged databases, 18 of 18 allowed and 92 of 92 invalid transitions as expected, 4 of 4 interrupted states classified, deletion guard on snapshots, deny-list scan of columns; decisions AMS-D43 and AMS-D30 recorded.
  - Limitations: the ER diagram is not yet in the pack (Phase 1 persistence deliverable); H8 at 100,000 files is an extrapolation; the content-reference half of the deletion guard has no table yet.
- GT-06: pass condition is the suites of `agentmindstudio.sourcecode.md` section 4.2 passing for the capability they block. TST-S7 blocks Phase 1; TST-S1, TST-S2 and TST-S6 block Phase 2; TST-S3 blocks Phase 4; TST-S4 blocks MCP connection tests; TST-S5 blocks diagnostics with content and exports. Invalidation: the reopening triggers in section 4.4 of that document.
  - Holds in the spikes (not yet as one suite): TST-S7 parts lexical traversal, junction escape, bounded read (SPK-3 P1 to P4), argument preservation, separate streams, environment allowlist, timeout, cancellation and output limit (P9), schema without secret or snapshot-content columns, step idempotence, checksum, rollback and reopen, deletion guard, interrupted-state classification (SPK-4 H2, H5), adapter safe errors (SPK-5). TST-S5 parts: view-model, log, clipboard-string and diagnostics-file redaction (SPK-9 S7, S10). TST-S2 parts: integrity, wrong target and orphan detection (H7). TST-S1 parts: reparse swap, lock contention, same-root atomic replace (P1, P6, P8).
  - Missing: TST-S7 fixture secret scan as an automated check, TST-S7 re-run as one suite in the product workspace; TST-S1 stale-fingerprint and external-change injection; TST-S2 permissions and restore verification in a product; TST-S5 accessibility-tree and clipboard behaviour of the toolkit; TST-S3, TST-S4, TST-S6 (Phase 2 and later).
- GT-07: pass condition is an accepted native Slint design for the flows in `agentmindstudio.useguide.md`, with the accessibility criteria A11Y-1 to A11Y-7 shown to be achievable in the chosen Slint version and the redaction rule shown to hold in the component API. The design direction is Patchbay (AMS-D26); screens, accessibility and redaction are open until this gate.
  - Holds: SPK-1 theme switch, About dialog, UIA tree and table gap (A1, A8), live region event (A2), no keyboard trap in the raw editor (A4). SPK-10: the sketches compile in Slint 1.19.1 (proof 1); 252 renders of 11 routes, 7 states and 3 colour sets (proof 2); keyboard walk 22 of 22 steps after fixes, grid roving focus and sheet Tab trap (proofs 3 and 5.3); 129 contrast pairs pass, tightest 3.02, token hex values found in rendered pixels (proof 6); sharp rendering at scale 1.0, 1.15, 1.5 and 2.0 (proof 7.1); 5,000-line diff median frame gap 16.4 ms, p95 19.6 ms (proof 7.5); TST-54 to TST-56 pass over 231 trees and 28,557 strings (proof 8); component count 43 building blocks plus 5 globals (AMS-D46).
  - Proofs still partial or not run: screen reader (blocked by the host), Windows contrast themes (blocked), real display scale changes (blocked), text spacing (needs tokens), side-by-side scroll sync.
  - Missing: (1) the per-screen Keep, Revise or Discuss review of the render set and the owner acceptance; (2) a fix or a recorded deferral for each of four accessibility findings: no landmarks (`LandmarkType` is 0 on all 161 elements), the page behind a sheet staying in the UIA tree and enabled, focus not returning to the invoker, and text size 2.25 clipping because `row-h`, `cell-h` and `button-h` do not scale; (3) Narrator and NVDA transcripts for the coverage grid and the apply sheet (blocked by the host, in the blocked table); (4) the layout defects found in proof 2: page content taller than 800 logical px with no page scroll (Overview, Compare, Plan), the Compare and Plan diff list squeezed to one row, and the four error-panel buttons stretched to about 120 px; (5) the apply-review placement decision (AMS-Q58) after the fixes of finding 2; (6) the three replacement components of AMS-D46 built and checked in the high-contrast set; (7) the semantic differ and scroll sync (AMS-Q64).
- GT-08: pass condition is TST-51 for the chosen runner or backend and pinned version, including the hazards in FR-MKT-12 and the isolated sandbox rule. Invalidation: a pin, invocation, output shape, command set, runtime or gateway contract change.
  - Holds: from Rust with timeouts, exit code, JSON keys, staged files and "nothing written outside staging" asserted: `--version` 1.11.0, empty `ls`, `add` of a fixture folder with `--copy`, `ls`, `use`, `check`, `remove`, unknown command, missing source, timeout tree kill, output limit, a network `add` to four agents; real profile entry counts unchanged (53 and 59).
  - Missing: cancel in the middle of a clone with staging rollback, path redaction in runner messages, explanation of why a Kilo and a Copilot target produced no files, text parsers of the other commands, the malicious package suite (TST-S3).
- GT-09: pass condition is TST-53 to TST-59 on the release-form build. Not started; SPK-1 and SPK-10 accessibility evidence feeds it.
- GT-10: pass condition is TST-49 on the release-form build plus TST-29 to TST-35 and TST-60. Not started; the portable zip runs from a path with a space with exit 0 and no files outside its folder (SPK-11 P1); the clean-VM run and the hash test of client fixtures are missing.

## Risks

| Risk | Impact | Mitigation |
|---|---|---|
| Slint accessibility support is insufficient for grid navigation, landmarks, hiding the page behind a sheet or live announcements | Accessibility criteria cannot be met: no UIA landmarks, no heading level, the page behind a modal sheet stays reachable, an assertive panel passes its setting to every descendant | Custom grid with list semantics plus a plain-table alternative; fix targets in AMS-Q58 and AMS-Q17; Narrator and NVDA run in a VM; GT-07; follow upstream issues 14965, 15057 and 15291 |
| `StandardTableView` exposes no row, cell or header elements in Slint 1.19.1; `StyledText` has an empty UIA name; no high-contrast signal | Screen readers read a flat list; A11Y-7 fails by default | Custom components with `accessible-label`, own high-contrast token set read from the Windows flag, in-window overlay panels instead of `PopupWindow` |
| 43 custom building blocks plus 5 globals against an estimate of 12 (SPK-1); the design estimate was 38 and 40 were counted after compile, with 3 more from AMS-D46 | The UI effort is underestimated; the grid, the diff list and the sheet focus trap carry the risk and the focus trap needed the most fixes (SPK-10 proofs 3 and 5) | Count in `docs/spikes/spk-10-slint-design/components.md` and `results.md`; most are under 60 lines; review at GT-07 |
| Standard Slint widgets take the Windows accent (`#F5B203` on the reference host) and ignore the high-contrast token set | Broken Patchbay palette and contrast checks on check box, switch and progress bar | Replaced by own components (AMS-D46); the fluent `ComboBox` stays and is checked in the high-contrast set |
| Format-preserving writers cannot round-trip a client format | Writes damage hand-maintained files | SPK-6 and TST-41 gate each write capability; envelope check and model comparison on every write |
| `toml_edit` renders CRLF as LF, adds a missing final newline, drops a value's trailing comment on replacement and accepts TOML 1.1 input | A Codex `config.toml` write changes unrelated bytes or breaks a client parser | `restore()` for EOL, final newline and BOM, decor-preserving replacement, mixed EOL blocked (AMS-D40); the client parser's TOML version is unverified |
| `serde_json::Value` changes large numbers; the CST parser accepts comments in a JSON-only file | A write alters a number or accepts an invalid file | `serde_json` validation before the CST edit; `Value` never writes (AMS-D40) |
| Parse and render of a hostile 16 MiB JSONC file takes about 7 s | A worker is held for seconds | AMS-Q61 (cap for editable formats), cancellable scan |
| Client formats or paths change faster than adapters; vendor documentation moved during Phase 0 | Wrong reads or writes | GT-03 re-probe, schema/capability gate (AMS-D10), refreshed documentation list |
| Copilot CLI and Copilot Chat are not installed on the reference host | Their rows rest on documentation only | Rows stay `unverified` (AMS-D27); no write capability without a verified row (INV-7) |
| Skills runner contract drifts or needs a second runtime | Skills workflow unreliable or heavy to install | Pinned 1.11.0, gateway abstraction, GT-08, Node 22.20 or later shown as a prerequisite (AMS-D42) |
| Skills runner environment isolation differs per client | `kiro-cli mcp list` fails in the runner's minimal environment; the Codex CLI ignores `USERPROFILE` and reads the real profile | Per-client environment allowlist; Codex home from `CODEX_HOME` first (AMS-D39) |
| Secret false negatives in redaction | Leak in diagnostics or export | Metadata-only defaults, position-based classification first, TST-S5 before any content export |
| A second process of the same user reads Credential Manager and DPAPI secrets | Stored secrets give no isolation from other same-user software | No secret storage in the MVP (AMS-D44) |
| Zeroization clears only the live buffer | Copies of a secret remain in memory | Exact-capacity buffers; accepted residual risk |
| The default `tracing-appender` queue drops lines under a flood (64 percent of 1,000,000 events from 4 threads) and a hard kill loses the queued tail | Missing log lines | AMS-Q63 |
| Windows lock and atomicity differences | Lost or torn writes | Advisory locks, fingerprint just before replace, fail closed, `ReplaceFileW` only, TST-S1; a read-only attribute on a target is a conflict |
| `MoveFileExW` and `persist` fail with OS error 5 while any other handle is open | No rename fallback for existing targets | `ReplaceFileW` primary; rename only for new files (AMS-D35) |
| Long paths with `LongPathsEnabled` = 0 are unproven | Failures on machines with the registry value 0 | Manifest and verbatim paths; the registry-0 proof is in the blocked table |
| Cold `cargo xtask check` takes 226 to 446 s and a Skia build 216 s on the reference host | Slow first build and CI | Warm run 8.8 s, `--fast` 4.8 s; Skia is not shipped (AMS-D34); Cargo cache in CI |
| Snapshot cost is dominated by per-file `sync_all` (5.98 ms per file, 10,000 files in 59.8 s) and about 100 MiB per operation for a 10,000-file folder | Slow apply on large skill folders; disk use | Retention of AMS-D30; progress and cancellation; archive and deduplication deferred |
| The unsigned build shows the "Unknown publisher" prompt | Users hesitate to run it | Documented in the release notes; paid signing revisited when the audience grows (AMS-D24) |
| The per-user MSI writes its Add/Remove Programs entry under `HKLM` | Uninstall entry needs machine-wide registration | No MSI is shipped (AMS-D41); reopen only with a standard-user run |
| The update check uses the unauthenticated GitHub API (the response showed 54 requests remaining before the runs) | A check can fail when the limit is hit | User-triggered only; the error shows a stable code and "Nothing was changed" |
| Static versus dynamic C runtime unresolved | Users without the Visual C++ redistributable cannot start a default-CRT build | AMS-Q62; static-CRT build adds 179 KB and runs on the reference host; clean-VM run is blocked |
| Two Kilo config sources, linked config files and skill folders are common on real hosts | Silent wrong-file writes or writes through a link | AMS-D29 and AMS-D38 block the write and show the state |

## Next action

Phase 0, to close the exit rule (research written, every proof run, every Phase 0 gate passes):

1. Close the SPK-10 gaps listed under GT-07 (review of the render set per screen, the four accessibility findings fixed or deferred with a reason, the three replacement components, the layout defects of proof 2, text-size scaling of `row-h`, `cell-h`, `button-h`), re-run proofs 3, 5 and 7, record the results in `docs/spikes/spk-10-slint-design/results.md`, then fold them into this pack: decide the apply-review placement (AMS-Q58) and GT-07.
2. Run the proofs that need no unblock step (list "Proofs not yet run on the reference host"), starting with the ones that gate decisions: SPK-1 P1.9 and P1.10 (AMS-Q4), P1.8 (AMS-Q26), SPK-3 fake-and-real test bodies (AMS-Q9), the runtime `ModeGate`, SPK-8 cancel mid-clone and path redaction (GT-08).
3. Build the fixtures verifier as an `xtask` command, wire it into `cargo xtask check` and run the secret scan with it (GT-04, AMS-Q59).
4. Prepare the throwaway Windows VM (basic display adapter, contrast themes, Developer Mode, no Visual C++ redistributable, DST time zone, standard user) and run the rows of the blocked-by-host table that need it; install Narrator and NVDA runs in the same VM (GT-01, GT-03, GT-07).
5. Re-run the TST-S7 parts as one suite in a workspace and record the result against GT-06; add the ER diagram of the first schema step to this pack (GT-05 limitation).
6. When every gate for Phase 0 passes, start Phase 1 with the product workspace from `spikes/toolchain-skeleton/` (AMS-D33), the adapter crates from `spikes/adapter-contract/` and the platform and store crates from `spikes/platform-store/`.
