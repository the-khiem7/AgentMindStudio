---
baseline_schema: "3.1.0"
pack: "agentmindstudio"
document: "roadmap"
status: "active"
updated: "2026-12-19"
code_ref: "a877e2d"
---

# AgentMindStudio (AMS) - Roadmap and gates

Milestones from research to MVP release and beyond. Status: Phase 0 is done (2026-12-17); Phase 1 (read-only foundation) is built and its exit criteria that run on the reference host pass, with the owner-run checks listed in the Phase 1 exit status below; Phase 2 (safe mutation engine) is done and Phase 3 (writable adapters) is done, with the Kiro real-client check deferred (Phase 3 exit status below); Phase 4 (skills command center) and Phase 5 (MVP hardening and release) are done; Phase 6 (additional client adapters) is built and proved at file level; Phase 7 (portable setup file of MCP servers) is built and waits for acceptance (Phase 7 exit status below); Phase 8 is planned. The product workspace sits at the repository root; the Phase 0 proof workspaces stay under `spikes/`. The MVP is Phases 0 to 5. Phases 6 to 8 are post-MVP. Reasons for choices live in `agentmindstudio.hallucination.md`; requirements live in `agentmindstudio.introduction.md`.

## Conventions

- Phases are sequential unless a dependency line says otherwise. A phase is complete only when its exit criteria are shown with fixtures and a release-form build.
- "Supported" means discover, parse, validate, plan, write, re-read and restore are all verified; reading alone is not write support.
- The gates table below is the single owner of gate status. Phases cite gates and do not restate their state.
- Status words: planned, implemented, verified, supported. Entry order: read adapters may start once the read foundation passes its boundary suite; mutation starts only after the read-only vertical slice exits and the mapped entry suites pass for that operation; mutating skills workflows also need GT-08; instruction mutation stays out of MVP.

## Phase 0 - Research and foundation spikes

Status: done (2026-12-17, product owner exit decision; every Phase 0 gate passed or passed for Phase 0, deferred and blocked items keep their named place). Depends on: nothing. Goal: remove the decisions that could force a redesign and produce first evidence for every technical choice before product code is written.

Spike status words: done (every procedure ran and passed), partial (some procedures ran, others not run or blocked), blocked (nothing can run on the reference host), in progress (proofs are being run now). A proof row in the blocked table is `deferred` when it needs a virtual machine the reference host cannot run (see the blocked-by-host table). The reference host is defined in the introduction, section 2.

| Spike | Status | Questions closed | Questions still open |
|---|---|---|---|
| SPK-1 Slint licence, renderer, shell, components | partial | AMS-Q1, AMS-Q2, AMS-Q25 | AMS-Q4, AMS-Q16, AMS-Q23, AMS-Q26, AMS-Q27, AMS-Q60 |
| SPK-2 Toolchain, workspace, check command | partial | AMS-Q3, AMS-Q8, AMS-Q42, AMS-Q43, AMS-Q59 | none |
| SPK-3 Platform primitives | partial | AMS-Q5, AMS-Q9 (real `NetPort` added, AMS-D48), AMS-Q33, AMS-Q34, AMS-Q41, AMS-Q57 | AMS-Q6, AMS-Q61, AMS-Q71 |
| SPK-4 Metadata store, snapshots | done | AMS-Q28, AMS-Q29, AMS-Q31, AMS-Q32 | none |
| SPK-5 Adapter contract, errors, UI boundary | done | AMS-Q7, AMS-Q10, AMS-Q11, AMS-Q12, AMS-Q13, AMS-Q14 | none |
| SPK-6 Parsers, fingerprint, path tokens | done | AMS-Q20, AMS-Q21, AMS-Q22 | none |
| SPK-7 Client probes | partial | AMS-Q56 | AMS-D78, AMS-Q19 |
| SPK-8 Skills runner | partial | AMS-Q35, AMS-Q37, AMS-Q39, AMS-Q69 (fourth pass: AMS-D68) | - (AMS-Q38 closed by AMS-D110, AMS-Q72 closed by AMS-D99) |
| SPK-9 Secrets, logging, accessibility in Slint | partial | AMS-Q30, AMS-Q50 | AMS-Q17, AMS-Q63 |
| SPK-10 Slint design exploration | partial | AMS-Q15 (direction only), AMS-Q24, AMS-Q65 and AMS-Q66 (AMS-D66), AMS-Q67 (AMS-D65, proven by RK1 to RK7) | AMS-Q58, AMS-Q64, AMS-Q68 |
| SPK-11 Packaging, signing, update | partial | AMS-Q52, AMS-Q53, AMS-Q54 | AMS-Q55 (AMS-Q62 closed by AMS-D113) |
| SPK-12 Security entry suite | done | none new (re-confirms AMS-Q28, AMS-Q30, AMS-Q33, AMS-Q34, AMS-Q41, AMS-Q50) | none |

Evidence paths (under `docs/spikes/`, code under `spikes/`):

- SPK-1: `spk-01-slint-foundation/README.md` sections 14 to 16, `accessibility.md` section 9, `widget-inventory.md`, `headless.md` (second pass: P1.6 custom grid keys, P1.7 Markdown transform, `@tr()`); code `spikes/hello-window/` and `spikes/design-studio/`. Partial: P1.5 blocked; P1.8 (the clipboard half ran in SPK-9, `rfd` and open in explorer not run) and P1.10 not run; P1.9 single instance passes without a window (AMS-D69; the elevated start and raising the first window not run); P1.14 headless debug stack check passes (window path not run); P1.2 and P1.4 partial.
- SPK-2: `spk-02-toolchain-workspace/README.md` sections 10 to 13; code `spikes/toolchain-skeleton/`. P2 to P13b pass (second pass: P9 and P9b fixtures verifier, P10 `insta`, P11 `assert_fs`, P12 and P13b edge exclusivity and `cargo-deny` wrappers); P1 (install path) partial because the toolchain was already present. Section 14 (2026-12-16): headless debug stack check, 0 overflows in 252 renders.
- SPK-3: `spk-03-platform-primitives/results.md` (section "Second pass": P13 ports, P14 `ModeGate`, P15 rename fallback with ACL copy, P16 case-sensitive directory); code `spikes/platform-store/crates/platform-primitives` and `slint-bridge`. P1 to P4, P6 to P18 pass; P5 partial (registry value 0 blocked). Third pass (section "Third pass"): P17 real `NetPort` and P18 single instance, no window (AMS-D48, AMS-D69).
- SPK-4: `spk-04-metadata-store/results.md`; code `spikes/platform-store/crates/metadata-store`. H1 to H8, H10 to H12 pass (H8 measured at 100,000 files on 2026-12-16; H11 content-reference guard; H12 settings); H9 partial (daylight saving untestable). The entity diagram of the first three schema steps is in `agentmindstudio.sourcecode.md` section 6.5 and in `spk-04-metadata-store/er-diagram.md`.
- SPK-5: `spk-05-adapter-contract/spk-05-adapter-contract.md` section 9A and `spk-05-error-model-and-ui-boundary.md` section 5A; code `spikes/adapter-contract/`. P5-1 to P5-6 and P5-8 to P5-16 pass or partial as recorded; P5-7 (optional) blocked.
- SPK-6: `spk-06-parsers-roundtrip/` (three documents); code `spikes/adapter-contract/crates/ams-proofs`. P6-1 to P6-11 pass; P6-12 moved to SPK-7.
- SPK-7: `spk-07-client-probes/README.md` sections 3 to 13, scripts in `scripts/`; fixtures in `fixtures/clients/`. Section 8 proofs blocked or partial.
- SPK-8: `spk-08-skills-runner/README.md` sections 11 to 13, `procedure.md` and `results.md` (second pass: cancel, redaction, Kilo and Copilot targets, text parsers, `update`, malicious package suite; third pass: package gate, cap survey, runner contract test, private repository, archive and well-known sources); code `spikes/skills-runner/` (`src/gate.rs`, `tests/gate.rs`, `tests/gate_runner.rs`, `tests/contract.rs`, `src/bin/gt08b.rs`). Fourth pass (2026-12-16, AMS-D68): `update --prune` and `--discover`, Notion sources (flow after `ntn` against a loopback mock), symlink mode with link creation denied (emulated), and the contract test and gate as step `skills-runner` of `cargo xtask check` of `spikes/toolchain-skeleton/` (`cargo xtask skills`). Partial: the real Notion service (blocked), a real standard user without Developer Mode (deferred), the non-fast check (needs `cargo-deny`), the Git Credential Manager and SSH paths not run.
- SPK-9: secrets and logging `spk-09-secrets-logging/results.md` (S1 to S10 pass), Slint accessibility `spk-01-slint-foundation/accessibility.md` section 9 (A1, A4, A8 pass; A2, A7 partial; A6 blocked) and `spk-09-secrets-logging/slint-a11y.md` (second pass, headless: A3 cards, A5 focus return and A9 disabled actions pass); clipboard `spk-09-secrets-logging/clipboard.md` (P2, P4a, P4b, P5 pass, P3 partial; AMS-D67; code `spikes/clipboard-probe/`); code `spikes/platform-store/crates/secrets-logging`, `spikes/hello-window/uia-probe/`.
- SPK-10: `spk-10-slint-design/` (README, tokens, screens, diff-and-preview, components, proofs); code `spikes/design-studio/`. Results are in `spk-10-slint-design/results.md`, screen captures in `shots/` and keyboard-walk transcripts in `evidence/`. Proof 1 (sketches compile), 3 (keyboard walk, 22 of 22, now headless) and 8 (enumeration tests TST-54 to TST-56) pass; proofs 2, 4, 5, 6 and 7 are partial; proof 7.4 (text spacing) passes after the text fixes (AMS-D66; word spacing not testable); proof 9 is decided and built (AMS-D46). The second pass (2026-12-16, headless: AMS-D50) fixed the layout defects and the focus return, built the own controls, scaled the size tokens and re-rendered 61 images; the per-screen review table in `results.md` is accepted (AMS-D64) and the raw diff pane is decided and proven (AMS-D65; RK1 to RK7 in the section "Raw diff keyboard scroll").
- SPK-12: `spk-12-security-suite/README.md` (TST-S7 as one suite, plus TST-S5 and TST-S2 parts: 22 of 22 parts pass in one `cargo test` run of about 10 s, non-elevated, 2026-12-16); code `spikes/security-suite/` (own workspace, path dependencies on the proof crates of SPK-2, SPK-3, SPK-4, SPK-5, SPK-8 and SPK-9). Not in the suite: the compile-fail checks, the product workspace re-run and the parts listed under GT-06 missing.
- SPK-11: `spk-11-packaging-signing/README.md` sections 11 to 13; code `spikes/hello-window/packaging/`, `spikes/hello-window/wix/`, `spikes/update-check/`.

Product questions answered in this phase with the owner: AMS-Q36, AMS-Q40, AMS-Q44, AMS-Q45, AMS-Q46, AMS-Q47, AMS-Q48, AMS-Q49, AMS-Q51 (open at Phase 0 exit; AMS-Q44 is closed by AMS-D79 and AMS-Q49 by AMS-D80 in Phase 2).

### Phase 0 exit rule

Phase 0 closes when the research is written, every proof has run and every Phase 0 gate passes. Remaining on the first two parts:

- Research: written for all eleven spikes. Open questions with missing proof or input are listed in the spike table and in the hallucination document.
- Proofs still to run, grouped in the blocked-by-host table below and in "Proofs not yet run on the reference host". The rows marked `deferred` (they need a virtual machine) are accepted as open for Phase 0 exit and move to GT-09 and GT-10 (AMS-D63). No `still Phase 0` item remains; the exit status table lists the gate states.
- Gates: GT-02 and GT-05 are passed; GT-01, GT-03, GT-04, GT-06, GT-07 and GT-08 are passed for Phase 0 (only deferred or blocked items remain). The status of each gate and what still blocks exit are in the Phase 0 exit status table below. GT-09 and GT-10 belong to Phase 5.
- The Slint licence, renderer, storage engine and skills-runner direction are closed decisions (AMS-D22, AMS-D34, AMS-D43, AMS-D42); the adapter interface and compatibility states are approved (AMS-D31); secret and snapshot policies are decided (AMS-D44, AMS-D30).
- At least one valid and one failure fixture exists for each of the fifteen surface-by-artifact read capabilities (155 fixture files in 16 manifests), with six rows marked unverified because the client is absent (AMS-D27).
- GT-07 (open design gate): the per-screen proposals are accepted (AMS-D64), the raw diff pane is decided and proven (AMS-D65), and text spacing and text size are decided and proven (AMS-D66), and the drop-down passes the high-contrast check with the own `AmsCombo` (AMS-D46).
- No unresolved question can change the storage or transaction model: none of the open questions does.

### Phase 0 exit status

Phase 0 is not done. Review date 2026-12-17. The table is a summary; the classified lists are in the gate details.

| Gate | Status | Items deferred, and to where |
|---|---|---|
| GT-01 | passed for Phase 0 | Phase 1 (elevated start, raising the first window, geometry, tray, proxy setting AMS-Q71, debug window with `/STACK`), Phase 2 (partial states 1176 and 1177), GT-10 (TST-49), VM (long paths, GPU-less) |
| GT-02 | passed | none |
| GT-03 | passed for Phase 0 | blocked: Kiro IDE, Copilot CLI and Chat, client launches with a scratch home |
| GT-04 | passed for Phase 0 | Phase 1 (adapter output comparison), VM (TST-40 link fixtures) |
| GT-05 | passed | none |
| GT-06 | passed for Phase 2 | GT-09 (clipboard history effect), Phase 4 (TST-S3), Phase 5 (TST-S4, conditional) |
| GT-07 | passed for Phase 0 | VM (screen reader, UI Automation `expanded` of the combo box, apply-review placement, real-display captures); Revise tasks DR-1 to DR-8 in Phases 1, 2 and 4 |
| GT-08 | passed for Phase 0 | Phase 4 (product gateway, private sources, GitHub prune of a deleted skill), Phase 1 (check stack of the product workspace), VM (standard user without Developer Mode, AMS-D63), blocked (real Notion account) |

Phase 0 exit: done on 2026-12-17 by the product owner's decision. No still Phase 0 item remained, and every other open item is deferred or blocked with a named place.

The last two still Phase 0 items passed on 2026-12-16: the conflict drop-down in the high-contrast token set (the fluent ComboBox failed, the own AmsCombo passes; AMS-D46) and the full cargo xtask check without --fast (exit 0, 192.1 s cold, with cargo-deny 0.22.3 and cargo-nextest 0.9.154; SPK-2 section 15).

### Proofs blocked by the reference host

State deferred: the row needs a virtual machine and the reference host cannot run one. No hypervisor is enabled (no Hyper-V management service, no Windows Sandbox, no third-party hypervisor), enabling one needs administrator rights and a reboot, and the free disk (22.7 GB on the system drive, 4.7 GB on the data drive) is below what a Windows 11 VM needs (about 40 GB plus a 6 GB image). The unblock step stays as written. State locked: any other row that cannot run on the reference host. Deferred rows may stay open at Phase 0 exit (AMS-D63).

| Proof | Needs | Unblock step | State |
|---|---|---|---|
| SPK-1 P1.5 renderer fallback without a GPU and in a remote session | A VM without GPU acceleration or a remote desktop session | Start a Windows VM with a basic display adapter, or open an RDP loop-back session from a second account, then run `spikes/hello-window/scripts/run-renderer.ps1` | deferred |
| SPK-1 A6 and SPK-10 proof 6.3 high contrast | Windows contrast themes switched on | In a throwaway Windows profile or VM, switch Settings, Accessibility, Contrast themes to Aquatic, Desert, Dusk and Night sky and re-run the UIA and render probes | deferred |
| SPK-1 A2 and SPK-10 proof 4 Narrator and NVDA transcripts for the coverage grid and the apply sheet | A screen reader driven interactively with a listener; NVDA is system software, a Narrator session speaks on the shared desktop | Install NVDA in a VM and run Narrator and NVDA on the gallery window (`spikes/design-studio/`) while a person records the announcements, or record events with Accessibility Insights | deferred |
| SPK-1 P1.4, A7 and SPK-10 proof 7 real display scale 100, 150, 200 percent and Windows text size 150 and 225 percent | Changing system display and text-size settings | Change them in a throwaway VM and re-run the capture scripts at each setting; the headless snapshot panics at a scale other than 1.0 (AMS-Q68), so the real window is the only capture path | deferred |
| SPK-2 P1 install path (rustup, Build Tools) and SPK-11 P1 clean-machine run | A clean Windows VM without the toolchain and without the Visual C++ redistributable | Create the VM, run the documented install steps, then start the portable zip with the static-CRT build | deferred |
| SPK-3 P5 long paths with `LongPathsEnabled` = 0 | Elevation to change the registry value | In a throwaway VM set the value to 0 and run the two registry-0 combinations | deferred |
| SPK-3 P6 partial states 1176 and 1177 | A way to make the second rename of a replace fail | No method was found on the reference host (states not reachable); restore from snapshot is proven (SPK-4 H7). Define the method before the proof is retried | blocked |
| SPK-3 P3 cloud placeholder tag | A folder managed by a cloud-files provider | Provide a synced folder in a test account and run the reparse tag survey on it | blocked |
| SPK-4 H9 daylight-saving display | A time zone with daylight saving | Set the time zone in a VM and run the time proof around a change | deferred |
| SPK-8 standard user without Developer Mode (symlink mode, junction creation) | A Windows session without Developer Mode and without elevation; the reference host has Developer Mode on (`AllowDevelopmentWithoutDevLicense` 1), so file links and junctions both work | In a throwaway VM with Developer Mode off, run `spikes/skills-runner/tools/pass4-symlink.ps1` without the shim | deferred |
| SPK-8 Notion sources against the real service | A Notion account; `ntn login` needs a browser window or a token in `NOTION_API_TOKEN` for a test workspace | Sign in with `ntn login` in a user-driven window or provide a test-workspace token, then run `pass4-notion.ps1` without the mock | blocked |
| SPK-7 Kiro IDE version and path behaviour | The Kiro IDE install path | Locate or install the IDE, run the version check once | blocked |
| SPK-7 Copilot CLI footprint | Copilot CLI installed (system software) | Install it with a throwaway `COPILOT_HOME` and probe the three rows | blocked |
| SPK-7 Copilot Chat extension, personal skill and instruction folders | The extension installed in a throwaway VS Code user-data directory | Install `GitHub.copilot-chat` into the throwaway directory and use Chat Diagnostics | blocked |
| SPK-7 VS Code profile inheritance for MCP | The editor launched with two profiles | Launch with a throwaway user-data directory holding two profiles | blocked |
| SPK-7 Codex empty-override behaviour | An authenticated model session | Create an empty override in a throwaway `CODEX_HOME` and ask the client which files it loaded | blocked |
| SPK-7 Kilo `.json` against `.jsonc` precedence and the older skills root | The extension host launched | Launch a throwaway home with conflicting keys and ask which skills it sees | blocked |
| SPK-7 reload behaviour per client | Each client launched | Launch each client with a scratch home and record when an edit takes effect | blocked |
| SPK-7 TST-40 file symbolic link fixture | Developer Mode or elevation | Enable Developer Mode in a VM, then run `spk-07-client-probes/scripts/reparse-proof.ps1` and the Rust harness | deferred |
| SPK-5 P5-7 `cargo semver-checks` (optional) | The tool and a tagged baseline revision | Install `cargo-semver-checks` in a scratch folder and run it with `--baseline-rev` once the contract crate has a first tagged commit | blocked |

Proofs of SPK-11 that the decisions made unnecessary: standard-user MSI run and the `HKLM` entry (P3), MSIX virtualization (P6), the Artifact Signing chain (P7) and the Velopack feed and rollback (P5) no longer block anything, because no MSI, MSIX, signing or self-update ships (AMS-D24, AMS-D25, AMS-D41). The SPK-1 P1.1 Qt build is dropped for the same reason: the Qt backend of Slint is rejected (AMS-D34), so its build proof decides nothing.

### Proofs not yet run on the reference host

These need no unblock step; they were outside the passes that ran (2026-12-15 and the headless second pass of 2026-12-16):

- SPK-1: P1.8 helpers `rfd` and open in explorer (the clipboard ran in SPK-9), the elevated start, raising the first window, P1.10 tray, geometry persistence, closing the main window with the About window open, a `.po` catalogue build for `@tr()`.
- SPK-2: a debug Slint window with the `/STACK` argument (the headless path ran).
- SPK-3: the per-user Windows proxy setting for the network port (AMS-Q71).
- SPK-8: the Git Credential Manager sign-in and SSH source paths, a GitHub `--prune` of a really deleted skill, the non-fast `cargo xtask check` (needs `cargo-deny`).
- SPK-10: the Windows UI Automation properties computed by AccessKit (heading level, dialog flag, inherited live setting) re-read on the second-pass build; the Narrator and NVDA transcripts are in the blocked table.
- SPK-11: the hash test of client fixtures before and after a package operation (needs the write path), the in-app purge.

Proofs that ran in the second pass and left this list: SPK-1 the Markdown transform on four fixture skill files and a 200 KB file, the custom grid with arrow keys, `@tr()` in a build; SPK-2 the fixtures verifier, `insta`, `assert_fs`, the Slint testing backend (in SPK-10), exclusivity of the `windows` and `slint` edges, `cargo-deny` wrappers; SPK-3 the same bodies against a fake and the real ports, `ModeGate`, the rename fallback with an ACL copy, case-sensitive directory detection; SPK-4 H8 at 100,000 files, the content-reference guard, settings in the database; SPK-8 cancel with staging rollback, path redaction, `update` with an upstream change, the text parsers, the search endpoint, the malicious package suite; SPK-8 third pass (2026-12-16) the package gate with tests, the cap survey, the runner contract test, the private repository and the archive and well-known sources; SPK-12 the TST-S7 parts as one suite; SPK-9 A3, A5, A9; SPK-10 text spacing and text size (pass after the fixes, AMS-D66) and the side-by-side scroll sync; SPK-8 fourth pass (2026-12-16) `update --prune` and `--discover`, Notion flow against a mock, symlink denial, the runner tests in `cargo xtask check --fast`; SPK-3 third pass (2026-12-16) the real `NetPort` and single instance; SPK-2 section 14 the headless debug stack; SPK-9 the clipboard behaviour.
## Phase 1 - Read-only foundation

Status: done (started and closed 2026-12-17 by the product owner's exit decision; every exit criterion passed). Depends on: Phase 0 (done). Goal: useful visibility without changing any user configuration.

Deliverables: application scaffold; platform ports (paths, bounded filesystem, argument-array process); adapter registry and client detection; read-only adapters for the five surfaces; bounded path discovery with custom paths; parsers for JSON, JSONC, TOML, YAML front matter and Markdown; normalized inventory; metadata schema and repositories populated from observations (no secrets, no snapshot bytes) with the ER diagram added to the pack; redaction and sensitive-field classification; effective-layer and shadowing analysis; Overview, Clients, Inventory, Coverage, structured detail and redacted raw views; the fixtures verifier inside `cargo xtask check`; metadata-only diagnostics export with no content and no secrets; credential-store and release-packaging ports only when a use case needs them.

Design review tasks (AMS-D64), built with the screens of this phase:

- DR-1 Clients screen: draw the owner chip "you" as a chip, not a large circle, and remove the empty space in the layer cards; keep the segmented client picker.
- DR-2 Inventory screen: give the tree pane a wider minimum so first-column labels and row text are not cut to "...".
- DR-3 Settings screen: keep Mode, Theme and Add a folder at their natural width instead of the full panel width.
- DR-4 Breadcrumb: cover all eleven routes (it covers six, so Coverage, Skills, Activity and Settings show "Overview"). Minor, same pass: do not elide "Intentional override" in the Coverage legend text and place the legend close to the grid.
- DR-5 Text spacing (AMS-D66): done in the design studio (cells, chips and the banner wrap and grow with the line height; 0 collisions at the WCAG 1.4.12 values on nine routes); still to build in the product screens, with the same box-collision check at those values. Word spacing is a documented toolkit limit.
- DR-6 Text size 2.25 (AMS-D66): done in the design studio (banner in two rows, list rows wrap, two-column pages become one column, the Coverage matrix reflows to its list, Compare scrolls sideways; 0 collisions at 1.5 and 2.25); still to build in the product screens, with the same check at 1.5 and 2.25. 2.25 is the largest supported text scale.

Platform tasks from the Phase 0 results, built with the application scaffold:

- Application shell (AMS-Q4, AMS-D69): single instance from the proven module, refuse an elevated start, raise and focus the first window on a second start, geometry persistence, one shutdown path; run the first debug Slint window with and without the `/STACK` argument and record the stack headroom.
- Network port (AMS-D48, AMS-Q71): read the per-user Windows proxy setting for `RealNet`, with the environment variables as an override and a clear message for an unsupported script address; treat HTTP 403 and 429 of the update check as "try later".
- Clipboard (AMS-D67): the copy helper with the privacy formats, sequence-checked auto-clear and the 10 ms retry for up to 3 s off the UI thread.
- Check stack (AMS-D60, AMS-D68): the product workspace calls the runner contract test and the gate tests in `cargo xtask check`, as the skeleton does.

Exit criteria:

- GT-06 (read foundation boundary suite) passes.
- The app detects all five surfaces on a Windows test matrix.
- A malformed config cannot crash the scan (TST-37).
- Every displayed item shows source path, scope, ownership and adapter confidence.
- Read-only mode performs no mutation, no package install and no network call, and its process-launch behaviour matches the decision on AMS-D78 (TST-48).
- The first read-only vertical slice (discover, parse, normalize, display for one locally present source) is demonstrated on fixtures that pass verification.

### Phase 1 deliverables status

Code state c953d0b, reference host, rustc 1.100.1, Slint 1.19.1. Full `cargo xtask check` exit 0 (`agentmindstudio.sourcecode.md` section 7.2).

| Deliverable | State | Evidence |
|---|---|---|
| Application scaffold and shell | done | `ams-bin` shell, `ui_entry` |
| Platform ports | done | `ams-platform`, GT-06 S7-01 to S7-09 |
| Registry and client detection | done | `ams-registry`, `RealProbe` (P21) |
| Five read-only adapters | done | `fixtures_read.rs` |
| Bounded discovery, custom paths | done | AMS-Q76 open |
| Parsers | done | `ams-adapter-api` |
| Normalized inventory | done | `ams-core` |
| Metadata schema, ER diagram | done | steps 0005-0007 |
| Redaction, sensitive fields | done | AMS-D77 |
| Effective layer, shadowing | done | `analysis.rs` |
| Read screens | done | vertical slice |
| Fixtures verifier in check | done | `fixtures` step |
| Diagnostics export | partial | no screen entry |
| Credential store, packaging ports | not needed | no use case |
| DR-1 to DR-6 | done | `ams-ui` tests |
| Shell tasks (AMS-Q4) | done | real window run |
| Network port, proxy | done | AMS-D71, AMS-Q73 |
| Clipboard helper | done | real test ignored |
| Check stack | done | `skills-runner` step |

- Read screens: Overview, Clients, Inventory with structured detail and the redacted raw view, Coverage, Settings and About; the vertical slice `crates/ams-bin/tests/vertical_slice.rs` drives them with the real service.
- Diagnostics export: `AppService::diagnostics_preview` and `export_diagnostics` write the metadata-only zip (`service_read.rs` `the_diagnostics_export_is_metadata_only`); the UI service trait has no export call yet, so no screen offers it.
- Shell tasks: the elevated refusal, single instance, raising the first window on a second start, geometry persistence and one shutdown path are built and tested headless; the real-window test passed and the debug window ran with and without the larger stack reserve (AMS-D69); tray and two logon sessions of one user are not built.
- Detection facts are metadata only (AMS-D78).

### Phase 1 exit status

| Exit criterion | Result |
|---|---|
| GT-06 boundary suite | pass |
| Five surfaces detected | pass (sandbox and real profile) |
| TST-37 malformed config | pass |
| Four facts on every item | pass |
| TST-48 read-only mode | pass |
| Vertical slice on fixtures | pass |
| Real window (shell tasks) | pass |

- GT-06: TST-S7 parts S7-01 to S7-18 pass in the product workspace (section GT-06 below); the TST-S5 accessibility-tree check on the product's redacted views passes in the vertical slice.
- Five surfaces: `the_five_surfaces_are_detected_and_every_item_shows_the_four_facts` (sandbox profile under `%TEMP%` from the fixtures, 5 of 5 detected, 10 detected-client rows, 20 sources, 34 items recorded). On the reference host's real profile (`owner_checks::real_profile`, metadata only, 239 s including the build, run once with the product owner's approval) 5 of 5 surfaces were detected: Copilot CLI detected and not configured, confidence unknown, 1 of 5 sources found; Copilot in VS Code detected, unverified, confidence unknown, 4 of 6; Codex ready, verified, 3 of 4; Kiro ready, verified, 4 of 4; Kilo ambiguous (both config files present), partial, confidence unknown, 6 of 7; 26 MCP, 387 skill and 3 instruction bindings and 4 diagnostics. No config, skill or instruction file changed during the run; the only files that changed were the clients' own state and log databases and session leases written by clients that were already running. Other Windows versions (the test matrix) need a VM (AMS-D63).
- TST-37: `tst_37_a_malformed_config_cannot_crash_the_scan`: malformed configs of all five surfaces, a binary file, a folder where a file is expected, a file where a folder is expected, a 17 MiB file over the read limit and a file held open exclusively; the scan completes with all five surfaces, 7 `AMS-ADP-005` findings and an `AMS-CORE-007`, every screen still answers, 0 writes.
- Four facts: in the vertical slice every one of 62 inventory rows names source path, scope, owner and adapter confidence in its accessible label, and every one of 26 layer rows on the Clients screen names path, scope, owner and confidence; the detail of every row carries the same four.
- TST-48: `tst_48_read_only_mode_changes_nothing_installs_nothing_and_starts_no_process` with a spy on every port of the full service: 282 reads, 39 probe calls, 0 writes, 0 locks, 0 process calls (so no package install and no client start) and 0 network calls over scan, details, raw views, coverage, settings, a custom folder and a second scan; the profile digest is unchanged; the update check is the one network call and only when asked. The process-launch half matches AMS-D78 (versions from files only).
- Vertical slice: 2,781 strings read through the testing backend (no window, no OS input); none of 9 planted credential values reached a rendered string, an accessible label, a view model, the log or the database (321,176 bytes searched).
- Real window: `owner_checks::real_window` passed in 4.09 s; the debug window ran with the 8,000,000-byte stack reserve and with the 1 MiB default (AMS-D69).

Phase 1 exit: done on 2026-12-17 by the product owner's decision. GT-06 is passed for Phase 1.

- Open, not blocking: the diagnostics export has no screen entry yet (the service writes the metadata-only zip); the test matrix of other Windows versions waits for a VM (AMS-D63); GT-06 moves to passed for Phase 1 at the owner's review; open questions AMS-Q73 to AMS-Q76 (automatic proxy detection, Kiro top-level keys, live appearance changes, custom folder roots) and the earlier open questions of the hallucination document, none of which blocks a Phase 1 exit criterion.

## Phase 2 - Safe mutation engine

Status: done (started and closed 2026-12-17 by the product owner's exit decision; every exit criterion passed on a sandbox profile). Depends on: Phase 1 and the write-related entry suites of GT-06. Goal: transactional writes before broad sync.

Deliverables: file fingerprints and external-change detection; snapshot creation, retention (AMS-D30), restore preview and verification; declarative sync plan with field diffs; endpoint and provenance identity, alias links, collisions and intentional-difference classification; raw and semantic diff UI; conflict actions and lossy-conversion warnings (including the kept-comment flag of AMS-D28); the seven operations; atomic replace and multi-file orchestration; post-write adapter re-read; audit history and one-click rollback; Raw Config through the same pipeline; failure-injection tests.

Design review task (AMS-D64, AMS-D65):

- DR-7 Compare raw diff pane: build the focusable, keyboard-scrollable pane of AMS-D65 in the production Compare screen (one tab stop; Up and Down by line, Page Up and Page Down by viewport, Home and End; side-by-side panes in sync; visible focus ring; no trap) and test it on a 5,000-line diff.

Exit criteria:

- Every write has a snapshot and an audit record.
- Injected failures leave the original config intact or automatically restored (TST-43).
- Reapplying an applied plan changes nothing (TST-36).
- Rollback restores the exact pre-operation state.
- A documented recovery path exists for every mutating feature.
- The entry suites TST-S1, TST-S2 and TST-S6 pass.

### Phase 2 deliverables status

Code state 67891ff, reference host, rustc 1.100.1, Slint 1.19.1. Full `cargo xtask check` exit 0, 771 tests (`agentmindstudio.sourcecode.md` section 7.2). Every write test runs on a sandbox profile under `%TEMP%` with a test registry whose Codex and Kilo MCP rows carry a verified write table; the shipped descriptors stay read-only (AMS-D80), so no real client file is writable in this phase.

| Deliverable | State | Evidence |
|---|---|---|
| Fingerprints, external change | done | AMS-D81 |
| Snapshot, retention, restore | done | `tx_snapshot.rs` |
| Declarative plan, field diffs | done | `engine_pipeline.rs` |
| Identity, aliases, collisions | partial | `engine_drift.rs` |
| Raw and semantic diff UI | done | DR-7 |
| Conflict actions, loss warnings | partial | Plan screen |
| The seven operations | done | AMS-D80 |
| Atomic replace, multi-file | done | `tx_write.rs` |
| Post-write re-read | done | `engine_failure.rs` |
| Audit history, rollback | done | Activity, Restore |
| Raw Config in the pipeline | done | AMS-D85 |
| Failure-injection tests | done | TST-43 below |
| Write side in the service | done | `writeside.rs` |
| DR-7 raw diff pane | done | `writekeys.rs` |

- Identity, aliases, collisions: drift classification with the seven types, alias links and intentional differences runs in `ams-core` (`engine_drift.rs`, 8 tests) and a plan review names the drift it fixes (`a_plan_review_names_the_drift_it_fixes`); alias links and intentional differences are not stored in the database yet and no screen offers "link as one" or "mark intentional".
- Conflict actions, loss warnings: the five sync conflict actions are offered on the Plan screen and the kept-comment, fields-not-carried and credentials-not-copied warnings need their acknowledgement; the diff-screen actions (keep both, rename, use left or right endpoint, link, keep separate) exist as `conflict::diff_outcome` in `ams-core` without a screen.
- The seven operations: six run end to end; uninstall content is refused with `AMS-ENG-014` until a content-reference store exists (AMS-Q55; Phase 4 removes a skill through a reviewed folder plan, AMS-D104).
- Write side in the service: `ams_app::app::WriteSide` over `FileDiscover`, `FileWrite`, `FileSnapshots`, `SqliteJournal` and `SystemClockIds`, with the `ItemResolver`, path tokens in the journal and the snapshot index, and the read-only gates; the product entry passes it to the window (`run_writable`).
- DR-7: the focusable raw diff pane in the production Compare screen: Up and Down by line, Page Up and Page Down by viewport, Home and End, side-by-side panes in sync, a focus ring, no trap; on a 5,000-row diff a key takes 0.20 ms median (`crates/ams-ui/src/tests/writekeys.rs`: `raw_pane_keys_scroll_the_side_by_side_panes_in_sync`, `raw_pane_keys_scroll_the_unified_pane`, `raw_pane_keys_hold_on_a_5000_line_diff_and_are_timed`, `the_focused_pane_draws_the_focus_ring_and_loses_it_with_focus`, `every_new_route_walks_by_tab_without_a_trap_and_names_its_controls`).
- Contract fixes: a read-only error of the snapshot store (`AMS-SNP-006`) and the engine (`AMS-ENG-027`) with its user text; the drift types on the plan review; the stray temporary file sweep (AMS-D86); acknowledged warnings stored as stable codes (AMS-D87).

### Phase 2 exit status

| Exit criterion | Result |
|---|---|
| Every write: snapshot and audit | pass |
| TST-43 injected failures | pass |
| TST-36 reapply changes nothing | pass |
| Rollback restores exact state | pass |
| Recovery path per feature | pass |
| TST-S1, TST-S2, TST-S6 | pass |
| Headless UI walk | pass |
| A client writable in this release | needs-owner-yes |

- Every write: `every_write_has_a_snapshot_and_an_audit_record` runs disable, update, remove, add, remove everywhere (two files), Raw Config and restore: 7 operations, 7 snapshot folders with a manifest, 7 index rows, 7 succeeded audit records with a snapshot, every journal path token present in its snapshot index, 0 resolved paths in 8 journal path rows; failed operations also leave a snapshot and an audit record (TST-43 cases).
- TST-43: `tst_43_a_failure_at_every_write_step_of_every_path_leaves_the_originals`: 12 cases (6 write points x 2 files, disk-full error 112), originals hash-equal in all 12, each ended as recovered, 0 temporary files left, 0 recovery required; three snapshot failure points write nothing; an outside edit before the apply and inside the write of the second file is never overwritten and the first file is restored; permission loss on either file; a file held with no sharing; a reparse swap after the replace (partial recovery, the swapped file kept); a failed rollback reported as partial recovery and restored later from Activity. Crash (`crash_write.rs`): a child process killed between two files, after the second temporary file and during the snapshot; each next start shows 1 operation as recovery required with `AMS-ENG-016`, recovery restores both files hash-equal, the stray temporary file is gone after the next write and the orphan snapshot folder is removed.
- TST-36: `tst_36_reapplying_an_applied_plan_changes_nothing`: the second apply reports no change, both files byte-identical, 0 new snapshots, 0 new audit rows; the same request again is `AMS-ENG-019`.
- Rollback: `rollback_restores_the_exact_pre_operation_bytes_and_is_itself_audited`: 2 paths hash-equal and byte-equal to the pre-operation files, the restore is one audit record with `restore_snapshot`, the restored operation and its own snapshot (2 snapshots), both records kept; a restore over a newer change needs its acknowledgement and can be restored in turn.
- Recovery path: `agentmindstudio.useguide.md` section 5b lists the path of every mutating feature.
- TST-S1 (write safety): reparse swap, lock contention (`a_second_writer_on_the_same_file_waits_then_reports_locked`, the held file), stale fingerprint and external-change injection (the outside-edit cases), same-root atomic replace (`tx_write.rs` stages and no temporary file left). TST-S2 (snapshot): read-only copies with opaque names, path tokens in the index, integrity and corrupt copies, retention with the cap (`the_total_cap_prunes_older_snapshots_and_the_review_says_so` and the three prune tests of `tx_snapshot.rs`), wrong target, restore verification. TST-S6 (failure injection): crash between files, disk full, permission loss, failed post-parse (`AMS-ENG-012`), rollback failure. The GT-06 state change to passed for Phase 2 is the product owner's review.
- Headless UI walk: `ui_write_walk.rs` on the Slint testing backend: read-only first launch with the reason beside the inert action, the Settings switch, Plan with the drift type and the resolved path, Compare with the semantic diff and only Review plan, the review with Apply inert until the files are acknowledged, Apply with the progress to "1 of 1 file(s) verified", Activity with the operation and Restore back to the original bytes; no window, no OS input.
- A client writable: the shipped Codex and Kilo descriptors stay read-only in Phase 2 (AMS-D80 note); making a row writable is Phase 3 with TST-41 and TST-42.

Phase 2 exit: done on 2026-12-17 by the product owner's decision. GT-06 is passed for Phase 2 (TST-S1, TST-S2, TST-S6). AMS-D81 to AMS-D87 are accepted. The Phase 2 build is internal: it is not released, because no client's write row is proved yet (Phase 3).

## Phase 3 - MVP writable adapters

Status: done (started and closed 2026-12-17 by the product owner's exit decision; the Kiro real-client check is deferred until no Kiro agent runs on the reference host and runs only with the product owner's yes). Depends on: Phase 2. Goal: end-to-end inventory and manual MCP/skill sync across the five surfaces with read-only instruction intelligence.

Deliverables: global MCP write for both Copilot surfaces and the three other harnesses; user-scope skill write per surface capability; preserved read-only instruction views; coverage matrix of missing MCP, skill and instruction bindings; portable MCP structure separated from per-client credential overrides in comparison and plans; enable/disable where supported; source-target compatibility matrix with plain-language conversion text; restart/reload guidance per client; fixtures for formatting, comments, unknown-field preservation and precedence. The Copilot rows stay `unverified` until an install exists (AMS-D27).

Exit criteria:

- FR-SYNC-12 is met on the supported target combinations, and each write-capable capability row is verified per INV-7 with round-trip tests (TST-41, TST-42).
- Journeys B, C, D, F and G (TST-30, TST-31, TST-32, TST-34, TST-35) pass.
- Instruction sources expose no mutation action (TST-28, TST-54).

### Phase 3 deliverables status

Code state 8dce38c, reference host, rustc 1.100.1, Slint 1.19.1. Full `cargo xtask check` exit 0, 946 tests (`agentmindstudio.sourcecode.md` section 7.2). Every write test runs on a sandbox profile under `%TEMP%` built from the fixtures, through the real ports, the real store and the registry the product ships; no client program was started and the real profile was not touched. The shipped descriptors now declare three MCP write rows and two skill write declarations, each for one client version (AMS-D88).

| Deliverable | State | Evidence |
|---|---|---|
| MCP write, Codex, Kiro, Kilo | done | write rows below |
| MCP write, both Copilot surfaces | blocked | AMS-D27, AMS-D90 |
| User-scope skill write | partial | `folder_engine.rs` |
| Read-only instruction views | done | TST-28, TST-54 |
| Coverage matrix with actions | done | `phase3.rs` |
| Portable structure and overrides | done | `compare_view` |
| Enable and disable where supported | done | AMS-D96 |
| Compatibility matrix and text | done | TST-42 |
| Restart and reload guidance | done | `reload_guidance` |
| Fixtures for the write proofs | done | TST-41 |

- MCP write, Copilot: no Copilot client is installed on the reference host, so no write row can be verified; both rows stay unverified and the matrix shows the reason "not verified on this computer" and no action (AMS-D27, AMS-D90).
- User-scope skill write: the engine installs, updates, removes and restores a skill folder for the two verified skill roots (AMS-D91 to AMS-D95), but the service has no skill request and no screen offers it before Phase 4; the Kilo skill declarations and the skill declarations of the other surfaces are unverified.
- Coverage matrix with actions: `ams_app::app::WriteSide::coverage_actions` fills the capability of the five clients from the verified rows and the detected versions, so a row shows Add, Enable, Disable or Remove only where the row allows it; the answer does not depend on the mode.
- Portable structure and overrides: `compare_view` gives the portable fields of an item, the credential bindings of each client by name with a hidden value, and the class and sentence of each target from the compatibility matrix.
- Restart and reload guidance: `reload_guidance` reads the row of each client touched by an operation; Codex CLI needs a new session, Kiro CLI reloads by itself and the Kilo row states no reload behaviour, so the guidance says "Restart the client" and "not verified" and never "nothing to do" (the same rule as the apply review).
- Enable and disable: the matrix offers them only for an entry whose file states the flag (the three fixture clients state none for `local-tool` in Codex or Kiro, so only Kilo shows Disable there).

### Phase 3 write rows

The verified client range of a row is the exact version read on the reference host (AMS-D88); a write is planned only when the version a scan detects for that surface lies inside it.

| Surface | Version range | Operations | Proof |
|---|---|---|---|
| `codex-cli` MCP | 0.125.0 to 0.125.0 | add, update, disable, remove, restore | TST-41, TST-42 |
| `kiro-cli` MCP | 3.10.3 to 3.10.3 | add, update, disable, remove, restore | TST-41, TST-42 |
| `kilo-vscode` MCP | 7.8.40 to 7.8.40 | add, update, disable, remove, restore | TST-41, TST-42 |

| Skill declaration | Version range | Operations | Proof |
|---|---|---|---|
| `codex-cli` skills | 0.125.0 to 0.125.0 | install, update, remove, restore | TST-41 layout, folder engine |
| `kiro-cli` skills | 3.10.3 to 3.10.3 | install, update, remove, restore | TST-41 layout, folder engine |

- Files: the Codex row writes `$CODEX_HOME/config.toml` (TOML, comments kept), the Kiro row `$KIRO_HOME/settings/mcp.json` (JSON), the Kilo row `$HOME/.config/kilo/kilo.jsonc` or `kilo.json` (JSONC, comments kept; two files at once block the write). The Codex skill root is `$HOME/.agents/skills` and the Kiro skill root `$KIRO_HOME/skills`.
- Preservation proved per row: unknown fields, credential bindings and comments survive every edit (`unknown_fields_and_the_sibling_object_survive_every_edit_textually`, `no_credential_value_reaches_a_plan_or_an_error`); a file the adapter cannot edit safely, mixed line endings and two Kilo config sources block every write.
- Reload behaviour per row: Codex `new_session`, Kiro `automatic`, Kilo `unknown`.
- Unverified rows, and why: `codex-desktop` and `codex-ide` (same file as `codex-cli`, their version was not read), `kiro-ide`, `kilo-cli` and `kilo-jetbrains` (no install located), both Copilot surfaces (no install), every skill declaration of a surface other than the two above (the Kilo declaration says the documented root `.kilo/skills` is absent on the reference host); every instruction row is read-only by rule (INV-8).

### Phase 3 exit status

| Exit criterion | Result |
|---|---|
| FR-SYNC-12 on supported combinations | pass |
| Write rows verified per INV-7, TST-41, TST-42 | pass |
| Journeys B, C, D, F, G on the headless UI | pass |
| TST-28, TST-54 no instruction mutation | pass |
| Copilot and sibling surfaces: reason, no write | pass |
| Full `cargo xtask check` at the code state | pass |
| A real client loads what AMS writes | Codex: pass (2026-12-17); Kiro: deferred while Kiro agents run on the reference host |
| A real profile write by the release build | needs-owner-yes |
| Phase 3 exit decision | done (2026-12-17, product owner) |

- FR-SYNC-12: `fr_sync_12_a_portable_mcp_moves_between_every_pair_of_writable_clients` runs the 6 ordered pairs of Codex, Kiro and Kilo: the coverage cell is Missing and offers Add, the plan is not blocked, the target keeps every line it held, the source file is untouched, and a restore returns the exact bytes. `fr_sync_12_a_portable_skill_moves_between_the_two_verified_skill_roots` runs 2 combinations (Codex root to Kiro root and back): install (2 files), update, rollback to the exact tree, remove; 8 tree records and 8 succeeded audit records in the real store, 0 resolved paths in the journal. Journey B, second test, shows a target that already holds the name with its own credential binding keeping that binding while the structure follows the source.
- INV-7, TST-41 and TST-42: `every_write_capable_row_of_the_shipped_registry_is_verified_per_inv_7` checks the 3 rows (non-empty range, verified schema, explicit operations, preservation of unknown fields and credential bindings, proof test TST-41, registry validator clean); TST-41 runs in the full check as `tst41_*_fixtures` and `tst41_*_random_edits` for each row (6 tests) and TST-42 as the 9 tests of `compat_matrix.rs`; the plan-time version gate has 8 tests (inside, outside and unknown for each row, the skill rows, Raw Config).
- Journeys: B (TST-30) adds `portable-docs` from Codex to Kilo: the review says the credential is not copied and names `kilo-cli` and `kilo-jetbrains`, the Kilo comment and every earlier line stay, `AMS_FAKE_TOKEN_P` is not in the Kilo file, one succeeded operation with a snapshot and an audit record, the restore returns the exact bytes. C (TST-31): the activation words differ (Codex always; Kiro always, file match, manual, description match), 77 mutation requests on instruction items are all refused, and the headless coverage, detail and raw pages show no action. D (TST-32): an edit after the plan makes Apply stop with `AMS-ENG-005` and "Rescan the target and review a new plan", the edit is not overwritten, a new plan applies. F (TST-34): `trip_hooks` fails the write of the second of three files with disk full after its temporary file was written; the three files are byte-identical, the operation is Recovered, 0 recovery required, 0 temporary files. G (TST-35): a Kilo-only server shows Missing in both Copilot cells with the reason and no action, offers Add for Codex and Kiro, viewing changes nothing (profile digest equal) and a manual Add changes only the Codex file. Each journey also runs headless on the real screens (no window, no operating-system input).
- TST-28 and TST-54: `instruction_sources_expose_no_mutation_action_at_any_layer`: 7 pure instruction sources (each row read-only, no operation offered, Raw Config refused) and 3 config-file rows that also list instruction references (raw-writable as config files, guarded by the engine, INV-8); 77 mutation requests on instruction items through the service are refused; `assert_no_mutation` finds no entry named Plan a change, Edit as Raw Config, Apply, Add, Enable, Disable, Remove, Sync or Restore on the instruction pages.
- Copilot and siblings: 7 MCP rows without a write table offer no operation and refuse a Raw Config plan; the Coverage capability of both Copilot clients is Unverified with "not verified on this computer"; Codex 0.126.0 against the 0.125.0 range turns the Codex capability to Unverified with both numbers in the reason and the plan to `AMS-ADP-002`.
- Check: two full runs exit 0 without `--fast`: 945 tests at the first integration (315.7 s, cold build of the workspace) and 946 tests at 8dce38c (113.5 s).
- Owner-run checks (each ignored by default, each needs the owner's yes per run). Run on 2026-12-17, each after a profile backup and checked with `profile-diff` and a full file listing of `%USERPROFILE%\.codex\`: `real_write_rows` (Codex, Kiro and Kilo writable for their proved versions, both Copilot clients unverified, the app stays read-only) and `codex_loads_an_ams_planned_config` (pass in 0.52 s; 0 files changed in `%USERPROFILE%\.codex\` or the other listed folders, no process left). The tool now records every symbolic link and junction as a link entry (kind and target) and `profile-diff` compares them by kind and target, so an unchanged link is not listed (AMS-D98). The Kiro check waits until no Kiro agent runs on the reference host. Take `cargo xtask profile-backup <dest>` first and `cargo xtask profile-diff <dest>` after, and stop any leftover client process.
  - `cargo test -p ams-contract-tests --test owner_run codex_loads_an_ams_planned_config -- --ignored --nocapture`: starts `codex mcp list` with `CODEX_HOME` set to a sandbox under `%TEMP%` and the rest of the environment inherited, 30 s timeout and a kill guard. It may create or touch files under `%USERPROFILE%\.codex\` (Codex resolves its profile from the known-folder API). Rollback: delete new files and restore changed ones from the backup; `Get-Process codex -ErrorAction SilentlyContinue | Stop-Process`.
  - `cargo test -p ams-contract-tests --test owner_run kiro_loads_an_ams_planned_config -- --ignored --nocapture`: starts `kiro-cli mcp list` with `KIRO_HOME` set to a sandbox, same limits. It may touch `%USERPROFILE%\.kiro\`, `%LOCALAPPDATA%\kiro-cli\` and `%APPDATA%\kiro-cli\` and may leave a background helper. Rollback as above, `Stop-Process` on `kiro-cli`.
  - `$env:AMS_OWNER_CLIENT_EXE = '<client exe>'; $env:AMS_OWNER_CLIENT_ARGS = '<arguments>'; cargo test -p ams-platform --test folder_engine_real -- --ignored a_real_client_lists_the_installed_skill`: installs a skill into a sandbox profile and starts the named client with `HOME`, `USERPROFILE`, `CODEX_HOME`, `KIRO_HOME` and `XDG_CONFIG_HOME` pointing at the sandbox, 60 s limit. It may touch the real profile if the client ignores the variables. Rollback as above; the sandbox is deleted by the test.
  - `cargo test -p agentmindstudio --test owner_checks -- --ignored --nocapture real_write_rows`: reads the real profile in metadata-only mode, prints one line per client with its verified state, writes nothing outside a scratch database under `%TEMP%`; nothing to roll back. `real_profile` (Phase 1, read only) and `real_window` (opens a window and takes the foreground) remain as before.

## Phase 4 - Skills command center

Status: done (closed 2026-12-17 by the product owner's exit decision; built and verified on sandboxes, and the one real install into the shared agents folder passed). Depends on: Phase 2 and GT-08. Goal: expose the skills command family without a terminal. Decisions: copy mode only and the runner flag allowlist (AMS-D99), telemetry off with the choice shown first (AMS-D100), private, SSH and Notion sources deferred (AMS-D101), the first real install is one harmless test skill in the shared agents folder after the owner's yes per run (AMS-D102).

Deliverables: per FR-MKT-1 to FR-MKT-13 plus: prerequisite (Node 22.20 or later) and exact runner identity detection; gateway with timeouts and failure taxonomy; staged mutation converted to a reviewed target plan; find, list, add/use preview, staging fetch, inspection (files, manifest, symlinks, executable content), target and scope selection, exact command and telemetry display, sanitized streamed progress and cancellation, contract-change detection even on a zero exit, re-scan and validate after install, rollback of incomplete installs, update, remove and init.

Design review task (AMS-D64):

- DR-8 Skills screen: size the Discover, Installed, Initialize control to its content instead of the page width, and let the list cards show the full warning text (wrap, or a detail line that is not cut).

Exit criteria:

- FR-MKT-13 is met: a new user can find, inspect, install, list, use, update, remove and initialize skills without a terminal, and no skill script runs merely because a package was previewed or installed.
- A failure leaves no untracked partial target directory.
- TST-S3 (malicious package suite) and Journey E (TST-33) pass.

### Phase 4 deliverables status

Code state 38865c9, reference host, rustc 1.100.1, Slint 1.19.1, Node 22 and the pinned runner `skills` 1.11.0 installed offline into a sandbox. Full `cargo xtask check` exit 0 (`agentmindstudio.sourcecode.md` section 7.2 holds the step times). Every Phase 4 test runs on a sandbox profile and a sandbox AMS data folder under `%TEMP%`, the runner is installed from the local package cache with `--offline`, every source is a fake on 127.0.0.1 that the test starts and stops (a git server, an archive and well-known server, a search endpoint), no client program started, and the real profile and the real skill roots were not written.

| Deliverable | State | Evidence |
|---|---|---|
| Prerequisite and exact runner identity (Node 22.20 or later, `skills` 1.11.0) | done | `skills_contract`, `skills_wiring` |
| Gateway with timeouts and the failure taxonomy | done | `skills_gateway`, `failure.rs` (`AMS-SKL-001` to `AMS-SKL-025`) |
| Staged mutation converted to a reviewed target plan | done | AMS-D51, `skills_flow` |
| Find, list, add, preview, staging fetch, inspection | done | `skills_exit` flow test |
| Target and scope selection | partial | user scope and the two verified roots only |
| Exact command and telemetry display | done | AMS-D100, `skills_e2e` |
| Sanitized progress and cancellation | done | AMS-D105 (shown after the run), `skills_flow` cancel test |
| Contract-change detection on a zero exit | done | `skills_engine`, `skills_flow` |
| Re-scan and validate after install | done | folder write verify, Installed view reads the folders live |
| Rollback of incomplete installs | done | `skills_exit` failure injection |
| Update, remove, init | done | AMS-D103, AMS-D104 |
| Use (one-time) | done | AMS-D107 |
| Restore of a skill snapshot | partial | AMS-D108 |
| DR-8 Skills screen controls and warning text | done | `skillscollisions`, `skillsstates` in `ams-ui` |
| Redaction of package text in the core | done | AMS-D106 |

- Target and scope selection: the screen offers the user scope and the targets whose row is verified (Codex CLI, Kiro CLI); the project scope and every other surface are listed with their reason and offer no write (AMS-D90, AMS-D99).
- Restore of a skill snapshot: the skills service restores an install, update or remove from the Activity list byte for byte (`a_skill_snapshot_is_restored_from_activity_byte_for_byte`: the update undone, 3 files byte-exact, and a removed folder restored); the Restore button of the Activity screen still routes only file operations and answers a skill folder operation with `AMS-ENG-006`, so the screen routing is deferred to Phase 5 with the recovery guide.
- Re-scan and validate: the folder write re-reads and verifies the installed tree before it reports success; the Installed view reads the folders on every open, and the inventory of the main scan shows the skill after Scan now (the application does not rescan by itself).
- DR-8: the Discover, Installed and Initialize control is sized to its content and the cards show the whole warning text; the collision checks run at the WCAG 1.4.12 values and at text sizes 1.5 and 2.25, and the contrast checks run in the three colour sets.
- Activity wording: the audit rows of a skill folder operation read "Add binding", "Update binding" and "Remove binding" (the operation names of the engine); a skill wording for these rows is open work of Phase 5.

### Phase 4 exit status

Code state 38865c9. The table is the single owner of the Phase 4 exit result. Phase 4 is done (2026-12-17, product owner exit decision).

| Exit criterion | Result |
|---|---|
| FR-MKT-13: find, inspect, install, list, use, update, remove, initialize without a terminal; no skill script runs | pass (headless flow, process spy) |
| A failure leaves no untracked partial target folder | pass (injection at fetch, staging, gate, plan, write and verify) |
| TST-S3 malicious package suite | pass |
| Journey E (TST-33) | pass |
| GT-08 missing list | pass for Phase 4; deferred items classified below |
| Redaction of package text in view, log and database | pass |
| Restore of a skill snapshot from Activity | pass on the service; screen routing deferred to Phase 5 |
| Full `cargo xtask check` at the code state | pass |
| First real install into the shared agents folder (AMS-D102) | pass (2026-12-17): `ams-owner-check-skill` installed and removed through the application; profile diff showed only `$HOME/.agents/skills/ams-owner-check-skill/SKILL.md` while it existed and no change after the removal |
| A real client loads an AMS-installed skill | deferred (runs only with the product owner's yes; Kiro waits until no Kiro agent runs) |
| Runner installed into the real AMS data folder, or any real network source | deferred (each run needs the product owner's yes) |
| Phase 4 exit decision | done (2026-12-17, product owner) |

- FR-MKT-13: `fr_mkt_13_the_headless_flow_runs_no_process_but_the_runner_and_git_and_no_skill_script` drives the Skills screen on the real engine: the runner install after its exact command, a search against the fake endpoint (1 hit), the inspection of a package with a script hook and two script files (shown with the hook text redacted, then discarded, which is the one-time use of AMS-D107), an install, the Installed list, an update after an upstream change, the hook package with its own confirmation, the creation of a new skill, and the removal of the three skills; the skill root and the staging area end as they began. A node preload (`NODE_OPTIONS`) wraps the whole `child_process` family and logged 24 records: only `node <runner>\node_modules\skills\bin\cli.mjs` starts (6 runs: find, 4 add, init) and `git` as the child of the 4 git fetches (3 git calls each, 12 in all); the telemetry variables read 1 and 1 on all 6 runs; no `.ps1`, `.js` script, `powershell`, `pwsh`, `cmd` or `npm` start; the sentinel file that the planted scripts would write does not exist.
- A failure leaves no untracked partial target folder: `a_failure_at_every_step_leaves_no_partial_target_folder_and_no_staging` injects 18 failure steps: the fetch (a closed port and a missing repository), the staging (the scratch location is a file), the gate (a traversal name from a git source), the plan (the target name is a file), the write (after the lock, after the first staged file, after the staged tree is built, before the move, after the move), the verify (the staged copy and the installed copy), and for an update the 7 points that include the move aside. After each, the skill root is byte-identical (hash of every file), holds no `.ams-` work folder, no skill is listed or recorded, and the staging folder is empty.
- TST-S3: `tst_s3_the_malicious_package_suite_is_blocked_or_confirmed_as_decided`: S3-1 (5 name forms from local sources and a traversal name from a git source), S3-2 (a junction, a directory symlink and a file symlink to a decoy folder; the decoy is unchanged), S3-3 (a 9 MiB file and a 512 MiB file), S3-4 (20,000 files and a tree 14 levels deep), S3-5 (a hook: confirmed on its own, refused without it with `AMS-SKL-017`, the script installed as a file and never run), the review threshold (301 files: confirmed on its own), S3-6 (two skills of one name in one source, a name already installed, `Twin` against `twin` in the source and against the installed set). Every blocked case has no plan (`AMS-SKL-017`), the finding sentences carry none of the raw names, and the skill root, the decoy folder and `%TEMP%` hold nothing new. Takes 12 s alone.
- Journey E: the flow above is TST-33: the telemetry setting is asked before the first run, the source and target are chosen, the exact command is confirmed, the skill is staged, installed through the reviewed plan, verified, and is in the skill inventory after Scan now, with no terminal. `skills_e2e` runs the same screens on the planted profile of the fixtures.
- Redaction: `package_text_is_scrubbed_by_the_central_redactor_in_the_core` and `a_secret_planted_in_a_hook_reaches_no_view_log_database_or_manifest` plant a token, a bearer header, a private key block and a user path in a hook; none is in any view model (preview, plans, installed list, history), progress line, log file, database file, state file or snapshot manifest (the log is small: 289 bytes; the database, 2 manifests and 7 AMS files were scanned). The installed `SKILL.md` keeps the text, since it is the package content the user reviewed (AMS-D106).
- Full check: `cargo xtask check` without `--fast` exit 0 in 146.5 s on a warm build (the run before it, after a code change in the engine, took 285.8 s: clippy 39.4 s, nextest 198.0 s; fmt 1.8 s, clippy 5.4 s, nextest 104.2 s with 1107 tests and 17 skipped, doc tests 8.9 s, skills runner 23.5 s, deny 1.5 s with 19 duplicate-crate warnings and no error, fixtures 0 findings, layering ok for 17 crates for the warm run) with `cargo-nextest` 0.9.154 and `cargo-deny` 0.22.3 installed prebuilt. The first run of the step found one failure, a race in the fake HTTP server of the platform tests (a socket accepted from a non-blocking listener stayed non-blocking, so a request that was not in yet was dropped and the search returned no hit under load); the server now reads on a blocking socket. A later run found a second race, in the process runner: a reader that reaches its cap closes its pipe, a child that writes more can then end by itself before the run loop looks at the flag, and the run was reported as a normal exit with cut output (a contract change) instead of the output limit; the runner now reports the output limit in that case. `cargo xtask skills` also runs `skills_wiring`, `skills_e2e` and `skills_exit`; the full check runs them in its nextest step (the 12 tests are listed by `cargo nextest list --workspace`), so a failure fails the check.
- GT-08 missing list at Phase 4 (`gt_08_source_rules_deferred_sources_copy_only_and_a_skill_deleted_upstream` and the gateway tests): the gate in the product gateway, the staging promotion through the reviewed plan, the diff preview and the review UI, the confirmed script-hook flag (AMS-D59): pass. The `https` default and the confirmation for `http` and private addresses (AMS-D62): pass (4 forms refused without the confirmation). The allowlist and the copy-only mode (AMS-D99): pass (link mode refused with `AMS-SKL-006`, no `--discover`, `--prune`, `--symlink`, `--all`, `--bypass-audit` or `--no-lockfile` in the shown command). Archive and well-known sources: pass in `skills_gateway`. The contract test and the gate in `cargo xtask check` (AMS-D60): pass. Deferred by AMS-D101 to the day a credential flow can be proved against a fake: the Git Credential Manager sign-in path, SSH sources and keys, a token header and a private GitHub repository with a real credential (7 source forms refused). A GitHub `--prune` of a skill deleted upstream: deferred to Phase 5; today the update of such a skill fails with `AMS-SKL-019` and leaves the folder, and the removal is its own reviewed plan. Blocked, needs an account: Notion against the real service (AMS-D101). Deferred, VM (AMS-D63): symlink mode as a standard user without Developer Mode (no link install exists, AMS-D99).
- Owner-run checks of Phase 4 (each ignored by default, none run):
  - The one real install (AMS-D102): `$env:AMS_OWNER_SKILL_NAME = '<unique name>'; cargo test -p agentmindstudio --test skills_e2e -- --ignored --nocapture real_install`. Run after `cargo xtask profile-backup <dest>` and the owner's yes right before the run; check with `cargo xtask profile-diff <dest>`. It changes only `%USERPROFILE%\.agents\skills\<name>\SKILL.md` (a name, a one-line description, a short body: no script, no hook, no executable file) while it exists, removes it through the application, and prints the plan, the file list and the removal result. Kiro agents that read the shared folder through junctions can see the folder until it is removed. The runner, the data folder and the package source are a sandbox under `%TEMP%`, the runner runs with telemetry off and a staged home, and nothing uses the network. It refuses a name that exists in the three skill folders, as a junction target name, inside a folder a junction points to, or as a Kiro agent file name (`the_owner_run_name_check_refuses_every_taken_name_and_follows_no_junction` runs on a fake profile). Rollback: delete that one folder, then run the profile diff.
  - The earlier check of a real client with a sandbox home (`a_real_client_lists_the_installed_skill`, Phase 3) stays as it was and needs its own yes.
## Phase 5 - MVP hardening and release

Status: done (step A 2026-12-17, step B 2026-12-18, closed 2026-12-18 by the product owner's exit decision). Depends on: Phases 3 and 4. Goal: a release-form build the developer can use daily and publish.

Deliverables: accessibility verification of every flow (GT-09); performance test with large skill inventories and a cold-start measurement; release-form build verification including clean exit and no elevation (GT-10); recovery guide for every mutating feature; supported-client and version matrix with known limitations; the About dialog with the `AboutSlint` widget, the AMS licence and third-party notices; the portable zip built by `cargo xtask package` with the Slint Royalty-free licence text and no checksum file inside the zip (AMS-D41; a `.sha256` file is attached to each GitHub release, AMS-D24); the notify-only update check (FLOW-18, FR-UPD-1 to FR-UPD-3, AMS-D25) with its acceptance test TST-60; release notes that state the build is unsigned; pilot measurement of MET-1 to MET-6 where feasible; MCP connection test deferred to Phase 6 (AMS-D110). Phase 5 may close with the virtual-machine rows of GT-09 and GT-10 deferred (AMS-D109); the release window of TST-49 is opened once in a remote session (AMS-D111); pushing and publishing wait for a separate go and a leak audit (AMS-D112).

Exit criteria:

- All seven journeys (TST-29 to TST-35) pass on the release-form build.
- The update check passes TST-60: the five outcomes (update available, up to date, ahead, no release, error) from saved responses, a foreign page address rebuilt from the tag, no request at start-up or from a timer, no request in read-only mode until the user presses the action.
- GT-09 and GT-10 are passed.
- No unresolved Critical or High security finding; upgrade and uninstall preserve user-owned configuration.
- Known limitations are published in the supported-client matrix.

Progress of Phase 5 (step A, 2026-12-17; the phase is not done):

- Decisions: AMS-D109 to AMS-D113 (virtual-machine rows deferred, MCP connection test to Phase 6, release window once in a remote session, push and publish wait for a go and a leak audit, static C runtime).
- Activity restores a skill folder through a reviewed skill plan and rows read Install skill, Update skill, Remove skill and Restore skill (AMS-D108); the application scans and reads the inventory again after a skill apply. Tests: `skillsrestore` (5 headless tests), `a_skill_folder_operation_uses_skill_wording_and_a_file_operation_keeps_its_own`, and the wording asserts of `a_skill_snapshot_is_restored_from_activity_byte_for_byte`.
- About dialog: the `AboutSlint` widget, the Apache-2.0 licence, the version and the notice file names, with the details as one keyboard-scrollable tab stop (`about` tests, 4).
- `cargo xtask package` (release build 6 min 54 s cold, 2 min 16 s with a warm cache on the reference host): `ams.exe` 43,877,376 bytes, zip 17,006,685 bytes (6 files). Release-form checks pass from a path with a space: `--version` and an `AMS_NO_WINDOW=1` start exit 0, only the log is written (to the sandbox data folder), nothing beside the exe, `asInvoker` manifest, 22 system DLL imports and no C runtime import.
- Owner-run, not run: `tst_49_the_release_window_opens_and_closes_cleanly` (AMS-D111).
- Full `cargo xtask check`: exit 0 in 295 s (nextest 1,118 passed, 18 skipped).
- Open after step A: accessibility verification of every flow (GT-09), journeys TST-29 to TST-35 on the release-form build, the performance and cold-start measurements, the recovery guide, the supported-client matrix, the update check acceptance TST-60, and the pilot measurements.

Progress of Phase 5 (step B, 2026-12-18; the phase is not done):

- Local paths (AMS-D114): `ams.exe` of step A held the user profile path 1,171 times, its 8.3 short form 31 times and the workspace path 3 times. The package build now remaps every local root for rustc and the C compiler and links a neutral PDB path; `cargo xtask package-verify` scans the exe and the 5 text files for 21 patterns (user name, profile, workspace, Cargo home, rustup home, toolchain, each with its short and `/` forms) and finds 0 hits. Symbols were already stripped by the release profile.
- Final package: `ams.exe` 43,853,312 bytes, zip 17,004,873 bytes (6 files), release build 2 min 15 s with a warm cache on the reference host. Release-form checks pass from a path with a space: `--version` and an `AMS_NO_WINDOW=1` start exit 0, only the log is written, nothing beside the exe, `asInvoker`, 22 system DLL imports and no C runtime import (TST-49 no-window half).
- TST-49 with a window passed on 2026-12-18 in a remote session (AMS-D111): the packaged exe showed its window after 1,101 ms and closed with exit 0 after 5,254 ms, with no elevation.
- Release-profile tests: `cargo xtask release-tests` builds in the release profile with the flags of the package build; only the UI crate adds its element debug info for the headless queries (`AMS_UI_DEBUG_INFO=1`, never set by the package build). Results: `agentmindstudio` 40 passed (`phase3_exit` 17, `release_form` 6, `service_read` 8, `skills_e2e` 2, `skills_exit` 6, `vertical_slice` 1; 3 owner-run ignored), `ams-ui` 149 passed (2 ignored), `ams-platform` update tests 13 passed (1 real-network test ignored).
- Journeys on the release build: A (TST-29, `tst_29_journey_a_the_first_inventory_lists_everything_and_changes_no_source`): 5 clients detected, 26 layers, 15 MCP, 9 skill and 11 instruction rows, no write, lock, process or request, the profile digest unchanged. B, C, D, F and G (TST-30 to TST-32, TST-34, TST-35): the 17 tests of `phase3_exit`, each through the service and on the headless screens; TST-54: 77 mutation requests on instruction items, all refused. E (TST-33): the 6 tests of `skills_exit` with the pinned runner offline in a sandbox.
- TST-60 on the release build: the five outcomes from saved responses through the service and the Settings page (update available "Version 9.9.9 is available.", up to date, ahead, no release for a draft, a prerelease and a non-version tag, and an error from HTTP 500 shown with its code); each case makes 0 requests across 6 page changes before the press, in read-only mode, exactly 1 after it and none afterwards. A foreign `html_url` is rebuilt as `https://github.com/o/r/releases/tag/v9.9.9`. The code search finds 6 call sites, every one behind the press. The platform tests cover the version order, the release candidate, the invalid current version (no request) and the ignored shapes.
- Performance on the release build, on the reference host (`perf_a_large_skill_inventory_on_the_release_build`, ignored by default): 2,000 skills with 25 files each (50,000 files, 188 MB) under `%TEMP%`, written in 14.8 s and deleted after the run. Scan to the first Overview 721 ms; Coverage of skills 54 ms to load and 9 ms for one software-rendered frame; Inventory of skills 101 ms and 6 ms; 6,009 skill rows (the shared folder is bound per client); peak working set of the test process 47 MB (14 MB before the scan). Cold start of the packaged exe with `AMS_NO_WINDOW=1` (process start to exit): median 83 ms of 5 (83, 83, 83, 84, 84 ms).
- Upgrade and uninstall on a sandbox profile: `package-verify` unzips the zip as version A into an app folder, starts it without a window with the sandbox as profile and data folder, unzips the same zip over it as version B and starts it again, then deletes the app folder: the 3 client files and the 3 data files (database, snapshot manifest and copy) are byte-identical each time and the data folder stays. `release_form`: databases of 1 to 8 schema steps reach step 9 with their rows kept; a second service over the data folder of a first one that ran a scan and one write keeps 1 history row, 1 snapshot, 29 profile files and 9 steps. B is the same binary as A; an upgrade between two released versions is a Phase 8 item (AMS-D114).
- Documents: the recovery guide for every mutating feature and the supported-client matrix with its known limitations (`agentmindstudio.useguide.md` sections 5b and 5c), the release notes of the zip (unsigned build, how to check SmartScreen, upgrade and removal, the limitations) and the README.
- Full `cargo xtask check` without `--fast`: exit 0 in 390.3 s after the debug build was cleared (fmt 1.8 s, clippy 122.5 s, nextest 192.4 s with 1,125 passed and 20 skipped, doc tests 10.0 s, skills runner 60.3 s, deny 2.0 s, fixtures 0 findings, layering ok for 17 crates), with `cargo-nextest` 0.9.154 and `cargo-deny` 0.22.3 installed prebuilt. `cargo xtask package` and `cargo xtask package-verify` exit 0.
- Owner-run, not run: `real_profile_upgrade_keeps_history_snapshots_and_client_files` (`release_form`) is skipped by the product owner's decision of 2026-12-18 (the sandbox run covers it); `public_github_call_answers_for_a_real_repository` (`ams-platform` update tests, one real request) waits until the project has a public repository with a release.

GT-09 accessibility, headless on the release-profile UI (`ams-ui` 149 tests):

| Test | Covered headless | Needs a screen reader or a Windows setting |
|---|---|---|
| TST-53 | pass | none |
| TST-54 | pass | none |
| TST-55 | pass | none |
| TST-56 | pass | none |
| TST-57 | pass | none |
| TST-58 | pass | none |
| TST-59 | partial | screen reader, high contrast, display scale |

- TST-53: `keyboard` (skip link, every route moves focus to its heading, the About sheet traps Tab and returns focus), `writekeys`, `skillskeys` and `phase3::the_new_actions_and_the_apply_sheet_are_walked_by_keyboard_alone` (navigation, coverage cells, comparison, the apply review, focus return to each invoker).
- TST-54: `enumeration::tst_54_no_route_offers_a_mutation_of_a_client_file`, `phase3::instructions_are_never_offered_a_write`, `writeflow::an_instruction_item_offers_no_plan_and_no_raw_config`.
- TST-55: `a11y::coverage_states_have_glyph_word_and_accessible_name` and the state table of `enumeration`.
- TST-56: `enumeration::tst_56_a_planted_secret_never_reaches_a_rendered_string_or_accessible_name`, `writeredact`, `skillsredact`, `phase3::a_planted_secret_reaches_no_rendered_string_or_accessible_label_of_the_changed_routes`, `a11y::redacted_bindings_say_so_in_every_name`.
- TST-57: `phase3::in_read_only_mode_no_action_runs_and_the_reason_is_beside_the_buttons`, `phase3::a_service_that_mis_states_a_capability_still_offers_nothing_on_a_closed_row`, `phase3::a_closed_row_adds_no_tab_stop_to_the_coverage_page`.
- TST-58: `writeflow::the_review_lists_everything_inv_3_names` and `writeflow::apply_is_inert_until_every_warning_and_the_files_are_acknowledged`, `skillsflow::a_hook_needs_its_own_confirmation_before_apply_does_anything`.
- TST-59 headless half: the accessibility tree of every flow (`a11y`, `states`, `writestates`, `skillsstates`), keyboard-only passes with matrix arrow keys and focus restore, contrast pairs in the dark, light and high-contrast sets (`contrast`, `writecontrast`, `skillscontrast`, `controls::high_contrast_uses_system_black_and_white_for_the_own_controls`), and text size 1.5 and 2.25 and WCAG 1.4.12 spacing without collisions (`collisions`, `writecollisions`, `skillscollisions`). Deferred with AMS-D109 (each needs a screen reader or a Windows setting change, which this phase does not make): Narrator and NVDA transcripts of table headers, redaction labels, errors and apply warnings; a real Windows contrast theme; a real display scale and text size other than 100 percent; whether clipboard history skips an AMS copy (also needs the owner's yes for the clipboard).

Security review of the Critical and High items of the threat model (`agentmindstudio.sourcecode.md` sections 3 and 4), 2026-12-18:

| Item | Grade | Status |
|---|---|---|
| INV-26 write time | Critical | mitigated with test |
| INV-27 MCP connection tests | Critical | not shipped (AMS-D110) |
| INV-28 recursive deletion | Critical | mitigated with test |
| INV-29 package acquisition | Critical | mitigated with test |
| INV-30 processes | Critical/High | mitigated with test |
| INV-31 persistence | High | mitigated with test |
| INV-32 snapshots | High | mitigated with test |
| INV-33 logs and errors | High | mitigated with test |
| INV-34 export | Critical | mitigated with test |
| INV-35 crash recovery | High | mitigated with test |
| Local paths in the release exe | High | mitigated with test |

- INV-26: `tx_write` (fingerprint recheck at replace time, outside edits before and inside the write, held and locked files, links never written through, a failure at every step), `p6_p7_replace`, TST-S1 in `service_write`.
- INV-27: the capability is absent, so it carries no exposure (section 4.1); TST-S4 blocks it in Phase 6.
- INV-28: `h11_content_guard`, `s7_14_deletion_guard_snapshots_and_shared_content`, the folder engine tests of `folder_engine` and `folder_engine_real` (literal targets, verified parents, no reparse point followed).
- INV-29: TST-S3 `tst_s3_the_malicious_package_suite_is_blocked_or_confirmed_as_decided` and `skills_gateway` (staging outside the active roots, pinned runner, preview, escaping links refused twice, scripts never run).
- INV-30: `gt06_s7_process` (argument preservation, separate streams, environment allowlist, timeout, cancellation, output limit) and `p9_process`.
- INV-31: `s7_10_schema_has_no_secret_or_snapshot_content_columns`, `s7_11_step_idempotence`, `s7_12_checksum`, `s7_13_rollback_and_reopen`, and the upgrade tests of `release_form`.
- INV-32: `tx_snapshot` (opaque read-only copies, a corrupt copy refused, verified restore) and TST-S2 in `service_write`; `the_diagnostics_export_is_metadata_only` keeps snapshot bytes out of the export.
- INV-33: `s7_redaction`, `shell_logging`, the log and database scans of `vertical_slice` and `skills_exit`.
- INV-34: `the_diagnostics_export_is_metadata_only`; content export does not exist.
- INV-35: TST-S6 in `service_write` and `engine_failure`, and the three kill tests of `crash_write`.
- Local paths: AMS-D114, the scan of `package-verify`.
- Accepted residual risks stay as listed in section 4.3 (all Medium or below). No Critical or High item is open, so nothing stops Phase 5.

Phase 5 deliverables:

| Deliverable | Status |
|---|---|
| Accessibility verification of every flow (GT-09) | done headless; VM rows deferred |
| Performance and cold-start measurement | done |
| Release-form verification, clean exit, no elevation (GT-10) | done; clean-VM run deferred |
| Recovery guide for every mutating feature | done |
| Supported-client and version matrix with known limitations | done |
| About dialog with `AboutSlint`, licence and notices | done (step A) |
| Portable zip by `cargo xtask package`, no checksum file | done |
| Notify-only update check with TST-60 | done |
| Release notes that state the build is unsigned | done |
| Pilot measurement of MET-1 to MET-6 | not done |
| MCP connection test deferred to Phase 6 | done (AMS-D110) |

- Pilot measurement: MET-1 to MET-6 need real users and real profiles over time; nothing in this phase may write a real profile, so the pilot needs the owner's go.
- Still open from Phase 4 and not an exit criterion: the GitHub `--prune` of a skill deleted upstream.

Phase 5 exit status:

| Criterion | Status |
|---|---|
| Seven journeys TST-29 to TST-35 on the release-form build | pass |
| Update check TST-60 | pass |
| GT-09 passed | pass (accepted 2026-12-18 by the product owner; screen reader, contrast theme, real scale and text size and clipboard history rows deferred, AMS-D109) |
| GT-10 passed | pass (accepted 2026-12-18 by the product owner; clean-machine row deferred, AMS-D109) |
| No unresolved Critical or High security finding | pass |
| Upgrade and uninstall preserve user-owned configuration | pass |
| Known limitations published in the supported-client matrix | pass |

- GT-09: every headless row passes on the release-profile UI; the screen-reader, contrast-theme, display-scale and clipboard-history rows are deferred by AMS-D109. Passing the gate with those rows deferred is the owner's call.
- GT-10: TST-49 (window and no-window halves), TST-29 to TST-35 and TST-60 pass on the release-form build; the clean-VM run (no Visual C++ redistributable) is deferred by AMS-D109. Passing the gate with it deferred is the owner's call.
- Upgrade and uninstall: pass on a sandbox with the same build twice; the real-profile run is the owner-run test above, and the upgrade from the published 0.1.0 zip to 0.2.0 passed on a sandbox profile (2026-12-18; store, snapshot and settings compatibility after a first start by the released 0.1.0 exe, with the write made by the 0.2.0 service code, not bytes written by 0.1.0 code; see the use guide). The upgrade from 0.2.0 to 0.3.0 was checked on a sandbox profile on 2026-12-30: the published 0.2.0 exe started without a window, a store at schema step 9 with one reviewed Codex write, its snapshot and the dark theme was made through the application service of this source (the 0.2.0 exe has no window-free write, and the store schema is unchanged since 0.2.0, so no new schema step ran), the 0.3.0 exe then started on the same data folder and exited 0, and the history row, the snapshot, the theme and a restore to the exact old bytes were read back through the service, which proves store, snapshot and settings compatibility and not bytes written by 0.2.0 code or a check in a window.

## Phase 6 - Additional client adapters (post-MVP)

Status: built and proved at file level; the client-load checks (owner-run) and the screens for the three clients are open. Depends on: Phase 5. Goal: Claude Code, Cursor and Cline adapters (global config, MCP, instruction/rule, skill), deprecated-path warnings without silent moves, per-version fixtures, documented global-scope coverage per adapter. Exit: each write-capable adapter passes the full transaction and round-trip suite; unsupported features remain visible and do not disappear during unrelated writes; the core domain and transaction model are unchanged.

### Phase 6 research and spikes

| Spike | Status | Questions closed | Questions still open |
|---|---|---|---|
| SPK-13 Claude Code, Cursor and Cline: installs, global configuration facts, metadata-only probes, synthetic fixtures | partial | AMS-Q79, AMS-Q80, AMS-Q81, AMS-Q82, AMS-Q83, AMS-Q84 (decisions AMS-D115 to AMS-D120) | none |

- SPK-13 (2026-12-18): `docs/spikes/spk-13-new-clients/README.md`; facts in introduction sections 5.8 to 5.10. Installed on the reference host: Cursor 3.34.23 (winget, user scope, 8.09 GB to 7.35 GB free on the system drive) and the Cline extension 4.1.30 (`code --install-extension`, 7.35 GB to 7.27 GB); Claude Code 2.1.341 was already present as a VS Code extension and no CLI was installed. Fixtures: `fixtures/clients/claude-code/`, `cursor/`, `cline/` (99 cases, 124 files, 9 manifests). No client was launched and no cargo command ran.
- Partial because the client-load checks, the reload behaviour, same-name precedence inside Cursor, and the versions of the CLI surfaces are not exercised (README section 9). File-level TST-41 proofs are not blocked.
- Proposed rows (none writable before its proof, AMS-D88 and AMS-D90): `claude-code-vscode` MCP, `cursor-editor` MCP and `cline-vscode` MCP as write candidates; skills as candidates for Claude Code and Cursor, unverified for Cline (no root on the host); every instruction row read-only.

### Phase 6 build and exit status

Decisions: `AMS-D115` to `AMS-D120` (surfaces, layers, the Claude Code file rule, Cline older locations, state outside files, file-level proof) and `AMS-D121` to `AMS-D130` (what the build settled). Facts and rows per client: introduction section 5.11.

| Deliverable | Status | Evidence |
|---|---|---|
| Claude Code adapter (`ams-adapter-claude-code`) | done | rows, read and compat tests below |
| Cursor adapter (`ams-adapter-cursor`) | done | same |
| Cline adapter (`ams-adapter-cline`) with deprecated-location warnings and no silent move | done | same; the older file is byte identical after a write |
| Per-version fixtures, `fixtures/clients/{claude-code,cursor,cline}` | done | 25 manifests, 222 cases, 0 findings in `cargo xtask fixtures` |
| Documented global-scope coverage per adapter | done | introduction 5.8 to 5.11, use guide 5c and 5d |
| A journey per new client (detect, read, plan, apply, verify, roll back) | done | `crates/ams-bin/tests/phase6_journeys.rs`, 7 tests |
| Client-load check per client | open | three ignored owner-run tests, one per client (`AMS-D120`) |
| The three clients on the Clients, Inventory and Coverage screens | done | `AMS-D129`, `AMS-D130`; `crates/ams-bin/tests/p6_screens.rs` (15 tests and the ignored `evidence` render), `crates/ams-ui/src/tests/p6.rs` (10 tests) |

| Exit criterion | Status |
|---|---|
| Each write-capable adapter passes the full transaction and round-trip suite | met: TST-41 79 tests (26, 27 and 26), plus the journeys that apply, verify and restore on a sandbox profile |
| Unsupported features stay visible and do not disappear during unrelated writes | met at file level: unknown members, the other layers and the rest of the Claude Code state file are byte identical after a write; the not-readable state is listed on the Clients screen and in the Coverage footnote (`AMS-D129`) |
| The core domain and transaction model are unchanged | met: the engine and the journal are untouched; three descriptors gained `restore_snapshot` (`AMS-D128`); the view layer gained three `ClientId` variants and additive fields (`AMS-D129`); a source declaration gained three optional display facts (`AMS-D130`) |

- Full check on the reference host, 2026-12-18: `cargo xtask check` exit 0, 1295 tests run and passed, 26 skipped (ignored owner-run), doctests 1 passed, 3 slow (two of them in the snapshot store, one random-edit run of Cline), 314.0 s in total; TST-42: 27 tests (9 per client) beside the 9 of the shared matrix.
- No client program was started and no real client file was read or written in Phase 6.
## Phase 7 - Portable setup file of MCP servers (post-MVP)

Status: built, waiting for acceptance; shrunk to one setup file of MCP servers (`AMS-D132`, which closes `AMS-Q85`); the design decisions are closed (`AMS-D133` to `AMS-D140`); core, sketch and UI are built and the full `cargo xtask check` passes on the UI head (Phase 7 exit status below). The real-window check of the sheets and the real import and export on a real profile are not run (listed there). The 0.2.0 release does not contain Phase 7; release 0.3.0 does. One test, `skills_gateway use_prints_the_prompt`, failed in 1 of 3 nextest runs and passed in the 2 re-runs, cause not found (see Risks). Depends on: Phase 5 and the MCP write rows of Phases 3 and 6. Goal: export selected MCP servers to one versioned `.amssetup.json` file with secrets replaced by declared names, and import such a file as a read-only source into the existing Add plan, so a setup can move to a machine without the source client or be handed to another person. Not in this phase: named profiles and their create, rename, duplicate, delete and switch, skill and instruction content, provenance beyond the tool name and version, a staging area and an upgrade path between format versions (one format version exists). These stay in the Backlog. No store schema step, no new dependency (`sha2` and `serde_json` are pinned) and no engine rule changes: an import is an Add plan.

Exit: an export of a config that holds a plaintext secret or a user-profile path is refused for every position, with a finding that names server and field and never the value, and no file is written (TST-61, TST-62); a file that is tampered, truncated, of another format number or oversized is refused with its stable code `AMS-SET-001` to `AMS-SET-004` (TST-63 to TST-66); an import writes only through a confirmed Add plan with snapshot, is refused over a changed target, and Restore returns the target bytes (TST-67 to TST-69); a name conflict is never overwritten silently (TST-72); only the six proved MCP rows receive an import and every other client shows its reason (TST-74); the round trip on sandbox profiles gives the same servers (TST-71); the screens and the accessibility tree hold no secret value (TST-70, TST-S5). Gates: TST-S5 blocks the Export action (it ships only after TST-61, TST-62 and TST-70 pass); TST-S1, TST-S2 and TST-S6 already hold for the Add plan and are re-run unchanged in TST-67 and TST-68; TST-S7 bounded read is re-proved for the file in TST-66 and TST-75; TST-53, TST-55 and TST-59 apply to the two sheets. Every test runs on sandbox profiles under `%TEMP%` with no client started. Estimate: 5 steps and about 40 tests.

| Step | Work | Status |
|---|---|---|
| 1 | Need check and the owner decision on `AMS-Q85` | done (`AMS-D132`) |
| 2 | Decisions: file format, export rule, import rule, receiving clients, tests, screens (`AMS-D133` to `AMS-D138`) | done |
| 3 | Core: format, scanner, ports, platform file port, view and service API, service wiring, journeys (sub-steps below) | built; narrow tests green; the full check passes (an import is one Add plan per server, `AMS-D139`) |
| 4 | Sketch of the Export sheet and the Import sheet on the design board, from `AMS-D138`; no code | done (the owner picks are `AMS-D140`) |
| 5 | UI: the two sheets, the controller, the headless tests, the screenshots (sub-steps below) | built (`AMS-D140`); 31 headless tests in `p7.rs`; the use guide has the section; the full check passes |

Step 3 sub-steps, each owned by one worker, with disjoint files (a shared file gets one line from one owner only):

- 3.1 Format and scanner: owns `crates/ams-core/src/setup/` (`mod.rs`, `error.rs` with `AMS-SET-001` to `AMS-SET-012` and their four-part texts, `format.rs` strict parse and limits, `canon.rs` canonical bytes and SHA-256, `scan.rs` secret and user-path scan over `Redactor`, `ports.rs` the `SetupFilePort` trait, `fakes.rs`), the one `pub mod setup;` line in `crates/ams-core/src/lib.rs`, and `crates/ams-core/tests/setup_format.rs` and `setup_scan.rs` (TST-61, TST-63 to TST-66 at unit level). First, no dependency.
- 3.2 Platform file port: owns `crates/ams-platform/src/setupfile.rs` (bounded read of at most 262,145 bytes with no reparse follow, create-new and atomic replace write, output path validator), its one `mod` line in `lib.rs`, and `crates/ams-platform/tests/setupfile.rs` (the file halves of TST-66, TST-73 and TST-75). After 3.1.
- 3.3 View and service API: owns `crates/ams-view/src/setup.rs` (redacted setup view types, `SafeText` only) and `crates/ams-service-api/src/setup.rs` (the `SetupService` trait with a not-available default, as `skills.rs` and `write.rs` do), their `mod` lines, and `WritePlanRequest::AddFromSetup` in `crates/ams-view/src/write.rs`. After 3.1, in parallel with 3.2.
- 3.4 Service wiring and journeys: owns `crates/ams-bin/src/app/setup.rs` and its `mod` line, the smallest edit of the existing Add plan builder in `crates/ams-core/src/plan.rs` and `ops.rs` that lets an in-memory read-only source stand for an inventory item (more than that goes to the coordinator first), `crates/ams-bin/tests/setup_journeys.rs` and `tests/common/setup.rs` (TST-62, TST-67 to TST-69, TST-71, TST-72, TST-74, TST-76). After 3.2 and 3.3.
- Step 3 exit: narrow `cargo test -p <crate>` per sub-step; one full `cargo xtask check` by the coordinator at the end; `agentmindstudio.sourcecode.md` 7.3 and 5.9 updated with the real file names and counts.

Step 5 sub-steps:

- 5.1 Slint: owns `crates/ams-ui/ui/setup.slint` (both sheets and their states), plus one import line in `app.slint` and the two action buttons in the Inventory part of `screens.slint`.
- 5.2 Controller and conversion: owns `crates/ams-ui/src/setupctl.rs` and `crates/ams-ui/src/convert_setup.rs`, their `mod` lines in `lib.rs`, the smallest wiring edit in `controller.rs` and the wiring of the service into the UI entry of `ams-bin`.
- 5.3 Headless tests and screenshots: owns `crates/ams-ui/src/tests/p7.rs` and `fakesetup.rs` (states, keyboard route and focus return, 200% and 400% scaling, redaction of the screen and the accessibility tree, TST-70) and the ignored evidence render. After 5.1 and 5.2.
- Step 5 exit: the sheets pass TST-53, TST-55, TST-59 and TST-70 on the testing backend; the use guide gains one section for the setup file (what it holds, what blocks an export, the six clients, Restore after an import).

### Phase 7 exit status

Review date 2026-12-19, on the UI head. Phase 7 is built and waits for acceptance. The table is the single owner of the Phase 7 exit result; every test ran on sandbox profiles under `%TEMP%` with no client started and no window.

| Exit criterion | Result |
|---|---|
| The exported file holds no detected secret | pass: TST-61 has one positive control per position (header value, env value, argument after a sensitive flag, address credential, query secret, token shape, private-key block, user-profile path) refused with `AMS-SET-005` or `AMS-SET-006` and no file written, and a negative twin for each reference form that exports; TST-62 finds server, field and rule and never the value; `crates/ams-core/tests/setup_scan.rs` 25 tests, `tst61_tst62_a_blocked_export_names_server_and_field_writes_no_file_and_shows_no_value` through the service |
| Format version check and the explicit upgrade path | pass for what exists: format 1 is the only format, so no older format exists and no upgrade path is built; the refusal of an unknown number (0, 2, missing, a string) is `AMS-SET-001`, checked before the checksum (TST-65), and that refusal is the tested path (`tamper_truncated_wrong_format_and_oversized_files_are_refused_with_their_codes`; `crates/ams-core/tests/setup_format.rs` 25 tests); an upgrade path between format versions is Backlog |
| An import never writes straight into active config | pass: an import is one Add plan per server (`AMS-D139`), each with its review, snapshot and Restore point; `three_plans_apply_one_by_one_each_with_its_own_review_and_restore_point`, `apply_waits_for_the_review_acknowledgement`, `tst69_an_unconfirmed_plan_and_a_read_change_no_byte_anywhere` (TST-69); the source file is read only (TST-75, `crates/ams-platform/tests/setupfile.rs` 13 tests) |
| Only proved client versions are writable | pass: `tst74_only_the_six_proved_rows_are_writable_in_the_shipped_registry` (six rows) and `tst74_read_only_clients_and_unproved_versions_cannot_be_picked_and_show_their_reason` (`AMS-ADP-002`, read only, not detected) |
| Tamper, truncated, oversized and changed-config refusal | pass: one changed byte or an edited checksum gives `AMS-SET-002` (TST-63); a file cut at every eighth gives `AMS-SET-004` (TST-64); 262,145 bytes and 65 servers give `AMS-SET-003` and the exact limits pass (TST-66); a target edited after the plan is refused by the external-change rule and stays byte identical (TST-67); a setup file changed after the read is refused at plan time with `AMS-SET-012` (TST-75) |
| Round trip, export then import | pass: TST-71 `tst71_export_then_import_gives_the_same_servers_with_the_secrets_named` into the clients the sandbox registry makes writable (Codex and Kilo), equal by portable fields, secrets named and without value; Restore returns the target bytes (TST-68); a name conflict keeps the target unless overwrite is chosen for that server (TST-72) |
| Accessibility tree and sheets free of secret values | pass: TST-70 `no_secret_value_reaches_a_rendered_string_or_an_accessible_name_in_any_state` (canary secret absent from every text, accessible name and tree node) and the TST-S5 sheet checks `every_control_of_the_sheets_has_an_accessible_name_and_disabled_ones_stay_in_the_tree` and `the_page_behind_each_sheet_is_disabled_not_hidden`; `crates/ams-ui/src/tests/p7.rs` 31 tests |
| Keyboard, focus, text scale 2.25 and narrow layout | pass on the Slint testing backend: `escape_closes_each_sheet_and_focus_returns_to_the_button_that_opened_it`, `the_keyboard_walk_stays_inside_each_sheet_and_wraps`, `space_toggles_a_server_and_the_arrow_keys_move_the_conflict_choice`, `the_stepper_cannot_skip_a_step_and_each_step_heading_takes_focus`, `text_size_2_25_and_the_narrow_layout_leave_nothing_clipped_or_overlapping`, `wcag_text_spacing_adds_no_overlap_on_the_sheets` (TST-53, TST-55, TST-59); no real window |
| Full `cargo xtask check` | pass: exit 0, all stages, 1435 nextest tests, on the UI head |
| Pack check | 0 FAIL |
| Phase 7 acceptance | built, waiting for acceptance |

Not run, with the reason and where each moves:

- Real window check of the sheets: not run. The debug exe finds the profile through the known-folder API, so a start scans the real profile, including client files that must not be touched while agents run. It needs a test-only switch that redirects or disables the scan, and a new yes from the owner; recorded as `AMS-Q86` and moves to a later step of Phase 7 or to Phase 8.
- Real import apply into a real client and real export from a real profile: not run; each run needs its own yes from the owner.
- Clipboard: not used by the sheets.
- Native file chooser: not built (`AMS-Q26`); the sheets take a typed path.
- Release-form build with Phase 7: 0.2.0 does not contain it; 0.3.0 does (source prepared, the build and its release checks are a later step). The 0.3.0 release runs the release checks again (GT-10, TST-49 and the journeys of Phase 5).
- One flaky test: `skills_gateway use_prints_the_prompt` failed in 1 of 3 nextest runs and passed in the 2 re-runs; cause not found (Risks).

Limits of the Phase 7 slice: MCP servers only; no skills and no profiles; one plan per server and no merge; no link from the Coverage screen; no row for the export in Activity (Backlog).
## Phase 8 - Release hardening (post-MVP)

Status: planned. Depends on: Phase 5. Goal: external security review of process execution and file operations; accessibility and keyboard review repeated; performance test with large skill inventories; published supported-client matrix; opt-in privacy-preserving crash reporting; a revisit of paid or foundation code signing and of an installer when the audience grows (AMS-D24 reopening trigger); the first upgrade between two different released versions, unzipped over each other on a sandbox profile (AMS-D114). Exit: no unresolved Critical or High findings; upgrade and uninstall preserve user-owned configuration; a recovery path exists for every mutating feature.

## Backlog beyond Phase 8

Automatic sync for selected clients and assets (FR-AUTO-1); hooks, agents, prompts, plugins, model/provider settings and permissions as artifact kinds; macOS then Linux; encrypted cloud or Git sync and team policy (FR-TEAM-1); project-scope discovery; self-update (rejected for now, AMS-D25); named profiles and profile switching (FR-PROF-1), skill and instruction content in a portable file, provenance beyond the tool version, a signed file and an upgrade path between setup format versions (FR-PROF-2 and FR-PROF-3 beyond the Phase 7 slice, AMS-D132); from the Phase 7 build: a Coverage link to the setup sheets, an Activity row for an export, a merge of a setup file into an existing entry, and a test-only switch that redirects or disables the profile scan so the sheets can be checked in a real window (AMS-Q86).

## Gates

### Gate model

Each gate has an owner, what it blocks, dependencies, evidence, a pass condition and invalidation triggers. States: planned, in progress, blocked, passed, failed, superseded. `passed for Phase 0` means only deferred or blocked items remain; each is re-checked at the gate and phase named beside it. A gate reopens when any of its listed triggers occurs. A completion record states: gate, previous state, new state, review date, owner, environment and versions, artifacts, verification evidence, limitations, confirmation that no invalidation trigger fired, and the roadmap and architecture sections affected. Owner for every gate: the product owner until reassigned. Review date of the states below: 2026-12-17 (GT-02 and GT-05 were passed on 2026-12-15; GT-07 and GT-08 were set to passed for Phase 0 on 2026-12-17), reference host, rustc 1.100.1, Slint 1.19.1.

### Gates table

| Gate | State | Blocks | Depends on |
|---|---|---|---|
| GT-01 Platform foundation primitives | passed for Phase 0 | Phase 1 | SPK-2, SPK-3 |
| GT-02 Adapter and capability contract proof | passed | Phase 1 adapters | GT-01 |
| GT-03 Client surface probes on the reference host | passed for Phase 0 | adapters, fixtures | SPK-7 |
| GT-04 Fixture pack and secret scan | passed for Phase 0 | Phase 1 adapters | GT-03 |
| GT-05 Metadata schema and operation journal | passed | Phase 1 persistence | SPK-4 |
| GT-06 Security entry suites | passed for Phase 2 | read foundation, first write, snapshots, skills, exports | GT-01 |
| GT-07 UI design and flow acceptance (open design gate) | passed for Phase 0 | production screens | SPK-1, SPK-10 |
| GT-08 Skills runner compatibility evidence | passed for Phase 4 on sandboxes | Phase 4 exit | SPK-8 |
| GT-09 Accessibility verification | passed for Phase 5, virtual-machine and Windows-setting rows deferred | Phase 5 exit | GT-07 |
| GT-10 Release-form build verification | passed for Phase 5, clean-machine row deferred | Phase 5 exit | Phase 3 |

### Gate details

Each gate lists its pass condition, then what holds and what is missing.

- GT-01: pass condition is TST-44 to TST-49 passing on the reference host with the chosen Rust toolchain and Slint build, non-elevated, including a clean exit of the window application. Invalidation: a major toolchain, Slint or Windows platform change.
  - Holds: TST-44 (SPK-3 P1 to P5, P13.1), TST-45 (P6 to P8, P13.2, P15 rename fallback), TST-46 (P9, P13.3), TST-48 (P12, P13.4, P14 `ModeGate`), TST-47 (SPK-4 H2), the same TST-44, TST-45, TST-46 and TST-48 bodies run unchanged against a fake and the real implementation with negative controls (AMS-D48), case-sensitive directory detection (P16), clean exit and `cargo xtask check` exit 0 from a clean copy at a short path and at a path with spaces (SPK-1 P1.3, SPK-2 P7) and again with the `fixtures` step (P4 repeat, warm 10.0 s), exclusivity of the `windows` and `slint` edges by `cargo xtask layering` and `cargo-deny` wrappers (P12, P13b), all non-elevated; decisions AMS-D33 to AMS-D37, AMS-D48 and AMS-D49 recorded. Third pass (2026-12-16): the real `NetPort` `RealNet` passes the same bodies as the fake (loopback listener and the GitHub Releases API; AMS-D48, SPK-3 P17); single instance by named mutex and named pipe passes without a window (AMS-D69, SPK-3 P18: second start exits 0 in 75 ms, 5 simultaneous starts give 1 primary, a killed primary leaves no stale lock, a hung primary is bounded at 3,089 ms); the headless debug stack check shows no overflow in 252 renders at stack sizes from 8 KiB to 7,813 KiB (SPK-2 section 14).
  - Missing, classified at Phase 0 exit:
    - deferred, VM (AMS-D63): `LongPathsEnabled` = 0 rows; the GPU-less run (AMS-Q60).
    - deferred to Phase 2 (GT-06 TST-S1 and TST-S6, exit criterion TST-43): partial states 1176 and 1177, because they need the write path (a second rename of a replace that fails) and no method exists on the reference host; restore from snapshot is proven (SPK-4 H7).
    - deferred to Phase 1 (application scaffold, AMS-Q4, AMS-D69): the elevated start refusal, raising and focusing the first window, geometry persistence, tray and two logon sessions of one user, all built in the app shell (the elevated run is re-checked at GT-10); the per-user Windows proxy setting of the network port (AMS-Q71); the debug Slint window with the winit event loop, run with and without the `/STACK` argument. The headless stack check found no overflow, so `-C link-arg=/STACK:8000000` stays in the debug rustflags as insurance until that window run (`agentmindstudio.sourcecode.md` section 6.1).
    - deferred to GT-10 (Phase 5): TST-49 on a release-form build of the product, because no product exists.
    - still Phase 0: none.
  - Phase 0 status: passed for Phase 0, because only deferred items remain. They are re-checked at this gate in the phase named beside each.
- GT-02: passed on 2026-12-15 (previous state planned). Pass condition is TST-50: two structurally different adapters through one registry with no per-client conditionals, deterministic output, a capability validator that rejects invalid write rows, instruction rows that cannot declare write, and secret-free serialized errors. Invalidation: an adapter contract major version change.
  - Holds: P5-1 to P5-6 (Codex TOML and Kilo JSONC adapters, rules V01 to V17 each fired alone, mutation check on V02, V06, V07, V08, 1000 repeated calls identical, a third adapter registered with no core edit); the trait set and version rule accepted (AMS-D31); error serialization sentinel test (P5-10, P5-12, P5-13, P5-16).
  - Limitations: `BoundedName` does not filter a secret-shaped identifier (P5-9) and `McpArtifact.transport` can hold a credential before the fingerprint split (AMS-D32); P5-7 semver check blocked and optional; the candidate envelope is real only for inserts.
- GT-03: pass condition is that each of the fifteen read rows (five surfaces by three artifacts) has been probed on the reference host with source, format, ownership, precedence and reload evidence and a recorded client version, or is explicitly marked unverified because the client is absent. The probe records metadata only: no config bytes, no child names, no resolved user paths, no auth state. Unknowns listed in the introduction (section 5.6) are recorded as unknown. A new client version or a changed path or format reopens the gate for that row.
  - Holds: nine rows observed with versions (Codex 0.125.0, Kiro CLI 3.10.3, VS Code 1.142.0, Kilo 7.8.40); six rows marked unverified (AMS-D27); home semantics for Kiro CLI and Codex CLI observed; versions re-checked.
  - Missing, classified at Phase 0 exit:
    - blocked, software not installed: Kiro IDE probes (unblock: locate or install the IDE and run the version check once); Copilot CLI probes (unblock: install it with a throwaway `COPILOT_HOME`); Copilot Chat probes (unblock: install `GitHub.copilot-chat` into a throwaway VS Code user-data directory).
    - blocked, installed client launched with a scratch home or session (the blocked-by-host table keeps the state `blocked` and its unblock steps; each needs a person present for the window launch or the sign-in): reload evidence per client; VS Code profile inheritance for MCP; Kilo `.json` against `.jsonc` precedence and the older skills root; Codex empty-override behaviour.
    - still Phase 0: none.
  - Phase 0 status: passed for Phase 0, because only blocked items remain. They are re-checked at this gate when their software or session is available, and again when the Phase 1 adapters read the same rows.
- GT-04: pass condition is a fixture set for every read-supported row with the scenarios of `agentmindstudio.sourcecode.md` section 5, a verifier that fails on the conditions listed there, and a secret scan with zero hits. Invalidation: new client versions or a scenario added by a new finding.
  - Holds: 16 manifests and 155 fixture files covering TST-1 to TST-27 and TST-37 to TST-39 as listed in SPK-7 section 7; the verifier `cargo xtask fixtures`, also a step of `cargo xtask check`, reports 16 manifests, 123 cases, 155 case files, 102 parsed, 171 scanned and 0 findings, with 19 unit tests and a fault demonstration in which every injected condition fails with its finding code (SPK-2 P9, P9b; AMS-D49); the secret scan runs as an automated step with zero hits.
  - Missing, classified at Phase 0 exit:
    - deferred, VM (AMS-D63): generated link fixtures for TST-40.
    - deferred to Phase 1 (read-only adapters; exit criterion: the first vertical slice runs on fixtures that pass verification): comparing expected outputs with adapter output, because no adapter exists in a product yet.
    - still Phase 0: none. The review that moves the gate to passed is the status change recorded in the Phase 0 exit status table, so no separate item remains.
  - Phase 0 status: passed for Phase 0, because only deferred items remain. The adapter-output comparison is re-checked at this gate in Phase 1 and the link fixtures at GT-10.
- GT-05: passed on 2026-12-15 (previous state planned). Pass condition is TST-47 and TST-52. Invalidation: a schema change that touches secrets, snapshots or the operation state machine.
  - Holds: 11 runner checks (open plus two steps in 34 to 43 ms), 200 forced kills with 0 damaged databases, 18 of 18 allowed and 92 of 92 invalid transitions as expected, 4 of 4 interrupted states classified, deletion guard on snapshots and, since 2026-12-16, on installed content (H11: `content_reference` with `ON DELETE RESTRICT` and the trigger `installed_content_retained`), settings in the database through a typed API (H12), H8 measured at 100,000 files (verified restore passes, AMS-D54), deny-list scan of columns; decisions AMS-D43, AMS-D30 and AMS-D54 recorded.
  - Limitations: the ER diagram is in the pack (`agentmindstudio.sourcecode.md` section 6.5) and draws the `snapshot_entry.ordinal` column of AMS-D54, which is not yet in a step file (the proof code still orders by the numeric part of `entry_key`; the first production schema step adds it with a test); the retention numbers for large skill folders (50 GiB at 50 operations of a 100,000-file folder) need the product owner; the binding half of the content guard needs `foreign_keys` on every connection (`foreign_key_check` is the detector).
- GT-06: pass condition is the suites of `agentmindstudio.sourcecode.md` section 4.2 passing for the capability they block. TST-S7 blocks Phase 1; TST-S1, TST-S2 and TST-S6 block Phase 2; TST-S3 blocks Phase 4; TST-S4 blocks MCP connection tests; TST-S5 blocks diagnostics with content and exports. Invalidation: the reopening triggers in section 4.4 of that document.
  - Holds: TST-S7 as one suite in a spike workspace (SPK-12, 2026-12-16, `spikes/security-suite/`, one `cargo test` run of about 10 s, non-elevated, 22 of 22 parts pass): lexical traversal and Unicode and space roots, junction escape (12 probes, a 3,000-iteration swap race, 0 leaks), bounded read, argument preservation, separate streams, environment allowlist, timeout (508 to 514 ms), cancellation (215 to 218 ms), output limit (1 MiB, under 35 ms), schema without secret or snapshot-content columns, step idempotence, checksum, rollback and reopen, deletion guard on snapshots and content, state transitions and interrupted-state classification (18 allowed, 92 rejected), adapter safe errors, the fixture secret scan as an automated step, read-only purity through the runtime `ModeGate`. Parts of other suites in the same run: TST-S5 view-model, log, clipboard-string, diagnostics-file and runner-message redaction (S5-01 to S5-03); TST-S2 integrity, path mapping, wrong target, orphan detection and restore verification (S2-01). Outside the suite: TST-S1 parts reparse swap, lock contention, same-root atomic replace and rename fallback with ACL copy (SPK-3 P1, P6, P8, P15); TST-S2 100,000-file restore (SPK-4 H8); TST-S5 clipboard behaviour (SPK-9 `clipboard.md`, AMS-D67): redacted copy read back with the sentinel absent, auto-clear only while the sequence number still equals the app's own copy (a later user copy kept), retry on contention every 10 ms (success after 281 ms and 2,479 ms against holders of 300 ms and 2,500 ms), and the three privacy formats written (4-byte DWORD 0 each); TST-S3 as code: the app-side package gate (AMS-D51) with 24 gate tests plus 8 tests that run the real runner, the six malicious cases blocked and a benign package passing (SPK-8 third pass, `spikes/skills-runner/`).
  - Holds, Phase 1 run (2026-12-17, product workspace, code state c953d0b, inside the full `cargo xtask check`): TST-S7 parts S7-01 to S7-18 pass against the product crates (`agentmindstudio.sourcecode.md` section 7.2 lists the files): validator table and 5 escape forms refused, junction escape 12 probes and a swap race with 764 junction swaps and 0 leaks, bounded read, timeout 513 ms, cancellation 213 ms with a 2 ms kill-to-wait, output limit 1 MiB, schema deny-list over 17 tables and 87 columns of steps 0001 to 0007, 18 allowed and 92 rejected transitions, 16 adapter catalogue codes, the fixture secret scan with 6 findings on a planted copy and 0 values printed, and the `ModeGate` runtime half in the same run as the compile-fail half (`p12_readonly`); the TST-S5 accessibility-tree check on the product's redacted views passes in the vertical slice. The state change to passed for Phase 1 is the product owner's review.  - Missing, classified at Phase 0 exit:
    - deferred to Phase 1 (TST-S7 blocks Phase 1; its exit criterion is that GT-06 passes): the same TST-S7 run in the product workspace once its crates exist; one job that runs the `ModeGate` runtime half and the compile-fail half of read-only purity; the TST-S5 accessibility-tree check on the product's redacted views, because the first screens with real data are built there.
    - deferred to Phase 2 (TST-S1, TST-S2 and TST-S6 are its exit criteria): TST-S1 injection of a stale fingerprint and of an external change; TST-S6 failure injection; TST-S2 permissions in a product and the retention numbers for large skill folders (AMS-D30, SPK-4 H8), asked of the developer before the snapshot work starts.
    - deferred to Phase 4 (TST-S3 is its exit criterion): TST-S3 code in the product, including the gate blocking `ScriptHook` unless the confirmed flag of AMS-D59 is set.
    - Phase 4: TST-S3 passes in the product through the real service (see the Phase 4 exit status).
    - deferred to Phase 6 (MCP connection testing, AMS-D110): TST-S4, the MCP test gateway.
    - Phase 7 (TST-S5 blocks the Export action): TST-61, TST-62 and TST-70 pass on the two setup sheets and through the service (see the Phase 7 exit status); the real-window half is not run (AMS-Q86).
    - deferred to GT-09 (needs a UI check): whether Windows clipboard history actually skips an item carrying the history exclusion format; reading history needs the WinRT `Clipboard.GetHistoryItemsAsync` API or the Win+V panel. The formats are written (AMS-D67); the effect stays unconfirmed.
    - still Phase 0: none.
  - Phase 0 status: passed for Phase 0, because only deferred items remain. Deferred items are re-checked at GT-06 in the named phase.
- GT-07: pass condition is an accepted native Slint design for the flows in `agentmindstudio.useguide.md`, with the accessibility criteria A11Y-1 to A11Y-7 shown to be achievable in the chosen Slint version and the redaction rule shown to hold in the component API. The design direction is Patchbay (AMS-D26); screens, accessibility and redaction are open until this gate.
  - Holds: SPK-1 theme switch, About dialog, UIA tree and table gap (A1, A8), live region event (A2), no keyboard trap in the raw editor (A4); headless (AMS-D50): the Markdown transform on four fixture skill files and a 200 KB file, the custom grid keys, `@tr()` in a build (AMS-D56). SPK-10: the sketches compile in Slint 1.19.1 (proof 1); 61 headless renders of the screens at 1280 x 800 and scale 1.0 (the first pass made 252 renders of 11 routes, 7 states and 3 colour sets); keyboard walk 22 of 22 steps with the grid roving focus, the sheet Tab trap and focus return to the invoker in 12 of 12 cases; layout fixed (page scrolls, semantic list 372 px high at 1280 x 800, error-panel buttons 44 px); the own check box, switch and progress bar built with the accent pixel equal to `Tokens.accent` in dark, light and high contrast (AMS-D46); 129 contrast pairs pass, tightest 3.02, token hex values found in rendered pixels (proof 6); sharp rendering at scale 1.0, 1.15, 1.5 and 2.0 from the first pass (proof 7.1); 5,000-line diff median frame gap 16.4 ms, p95 19.6 ms (first pass, real renderer) and 7 rows laid out with a median 1.9 ms per notch on the CPU (headless); side-by-side scroll sync equal at all 12 notches; TST-54 to TST-56 pass over 231 trees and 31,807 strings; cards, focus return and disabled actions pass (SPK-9 A3, A5, A9); text spacing and text size (AMS-D66): 0 collisions on nine routes at the WCAG 1.4.12 values (before 137), at text size 1.5 (before 106) and at 2.25 (before 108); the drop-down in the high-contrast set (AMS-D46): the fluent `ComboBox` failed (border 1.35:1, list edge 1.34:1, `expanded` stayed false) and the own `AmsCombo` passes (text 20.8 to 21.0:1, border 21.00:1, focus ring 16.75:1, open list text 19.56:1 and edge 21.00:1, `expanded` true while open and false after Escape or Return; `tests/combobox_hc.rs`), `cargo test` 37 tests green; component count 44 building blocks plus 6 globals; the page behind a sheet reports disabled (0 enabled controls outside four sheets) and landmark types are deferred with a recorded reason (AMS-D55).
  - Proofs still partial, failed or not run: screen reader (blocked by the host), Windows contrast themes (blocked), real display scale changes (blocked), the Windows UI Automation properties computed by AccessKit not re-read in the second pass; word spacing cannot be tested in Slint 1.19.1 (toolkit limit, AMS-D66).
  - Accepted: the per-screen proposal table of SPK-10 (AMS-D64) and the raw diff pane as a focusable, keyboard-scrollable region, proven by RK1 to RK7 and keyboard-walk step S23 (`cargo test` 34 of 34; 5,000 lines: layout median 2.76 ms, p95 4.59 ms; AMS-D65). The Revise items are tasks DR-1 to DR-8 in Phases 1, 2 and 4.
  - Missing, classified at Phase 0 exit:
    - deferred, VM (AMS-D63): the Windows UI Automation mapping of `expanded` for `AmsCombo` (it cannot be read headless), read with the screen-reader row. Open, not blocking: Alt+Down and F4 on `AmsCombo` are implemented and untested.
    - still Phase 0: none.
    - deferred, VM (AMS-D63): a screen reader read of the raw diff pane, Narrator and NVDA transcripts for the coverage grid and the apply sheet; the apply-review placement decision (AMS-Q58) after a screen-reader session; real-display captures at scales other than 1.0 and the real Windows text-size setting (AMS-Q68); Windows contrast themes.
    - deferred to Phase 1 (tasks DR-1 to DR-6 build the accepted screens with the same collision checks), Phase 2 (DR-7) and Phase 4 (DR-8); the semantic differ (AMS-Q64) with the Compare screen in Phase 2.
  - Phase 0 status: passed for Phase 0, because only deferred items remain. AMS-Q65 and AMS-Q66 are closed (AMS-D66). The deferred items are re-checked at this gate in the phase named beside each.
- GT-08: pass condition is TST-51 for the chosen runner or backend and pinned version, including the hazards in FR-MKT-12 and the isolated sandbox rule. Invalidation: a pin, invocation, output shape, command set, runtime or gateway contract change.
  - Holds: from Rust with timeouts, exit code, JSON keys, staged files and "nothing written outside staging" asserted: `--version` 1.11.0, empty `ls`, `add` of a fixture folder with `--copy`, `ls`, `use`, `check`, `remove`, unknown command, missing source, timeout tree kill, output limit, a network `add` to four agents; real profile entry counts unchanged (53 and 59). Second pass (SPK-8 `results.md`, AMS-D51 to AMS-D53): cancel in the middle of a clone with staging rollback (24 to 82 ms, 0 processes left, next run clean); path redaction (13 strings, 0 leaks, the raw text held 4 leak kinds); the cause of the missing Kilo and Copilot targets (shared agents folder readers); text parsers of `find`, `check`, `update`, `remove`, `use` and the search endpoint on 21 captures (14 integration and 7 unit tests); `update` with an upstream change (applies to GitHub-tracked skills only); the malicious package suite characterized (the runner blocks only link entries and overwrites silently).
  - Holds, third pass (2026-12-16, `docs/spikes/spk-08-skills-runner/results.md`, AMS-D58 to AMS-D62): the app-side package gate as code (`src/gate.rs`; 24 gate tests plus 8 tests that run the real runner) blocking the six malicious cases and passing a benign package; the cap survey of 22 public skills and the caps it set (AMS-D58); the runner contract test, 4 tests in 1.5 s, failing on a version edited to 1.12.0 (AMS-D60); private repository over HTTPS with a credential helper or a URL credential, 5 cases, no credential in any redacted output, lock file or server log (AMS-D61); archive and well-known sources, 14 local scenarios and 7 direct downloads, nothing written outside staging, three gaps the gate closes (AMS-D62). `cargo test --release` in `spikes/skills-runner/`: 63 tests.
  - Holds, fourth pass (2026-12-16, SPK-8 `results.md`, AMS-D68): `update --discover` installs every new skill with no selection (8 skills and 590 files in one run), so the gate reviews each one; `update --prune` is project scope only and a skipped prune exits 0 with `[SKILLS_SKILL_SKIPPED]` (5 update tests in `tests/gate_update.rs`); the runner silently copies when it cannot link while its JSON still says `symlink`, so the app verifies the result type with `lstat` after install; Notion sources need the signed-in `ntn` CLI and the flow after `ntn` ran against a loopback mock; the check command now runs the runner contract and gate tests (the full `cargo xtask check` without `--fast` also passed with exit 0 in 192.1 s cold: fmt 0.2 s, clippy 51.1 s, nextest 22 tests 60.1 s, doc tests 25.8 s, skills runner 68 tests 41.8 s, cargo-deny 2.0 s with 17 warnings and no failure, fixtures 0 findings, layering OK, with `cargo-deny` 0.22.3 and `cargo-nextest` 0.9.154; `cargo xtask check --fast` 20 s warm, 14 + 14 + 4 + 23 + 8 + 5 tests; with the pin edited to 1.12.0 it fails with `package version drifted`).
  - Missing, classified at Phase 0 exit:
    - deferred to Phase 4 (GT-08 blocks it): the gate in the product gateway with promotion from staging to the real roots, the diff preview and the review UI, the confirmed script-hook flag (AMS-D59) and the `https` default with a confirmation for `http` and private addresses (AMS-D62); the Git Credential Manager sign-in path (it can open a window); SSH sources and keys; a token header (`http.extraHeader`) and a private GitHub repository with a real credential (AMS-D61), all run through the product gateway with the user's own credential helper; the allowlist and the copy-only install mode are settled by AMS-D99, and private, SSH and Notion sources are deferred by AMS-D101; a GitHub `--prune` of a skill that was really deleted upstream (only a forged entry ran and it is refused).
    - blocked, needs an account: Notion sources against the real service (unblock: a Notion workspace and either `ntn login` in a user-driven window or a test-workspace token in `NOTION_API_TOKEN`; the blocked-by-host table keeps the row).
    - deferred, VM (AMS-D63): symlink mode as a standard user without Developer Mode (the reference host has Developer Mode on, so both file links and junctions can be created; the denial was emulated).
    - deferred to Phase 1 (application scaffold): the contract test and the gate called from `cargo xtask check` in the product workspace (AMS-D60); re-checked at GT-08.
    - still Phase 0: none. The full `cargo xtask check` without `--fast` passed (SPK-2 section 15, exit 0, 192.1 s cold).
  - Phase 0 status: passed for Phase 0, because only deferred and blocked items remain. They are re-checked at GT-08 in the named phase.
  - Phase 4 status: passed for Phase 4 on sandboxes. Every item of the missing list above is pass or classified in the Phase 4 exit status (private, SSH and Notion sources by AMS-D101, the GitHub prune of a deleted skill to Phase 5, the standard-user symlink check to the VM); the owner-run real install and the real-client load check wait for the owner's yes.
- GT-09: pass condition is TST-53 to TST-59 on the release-form build. Status 2026-12-18: TST-53 to TST-58 and the headless half of TST-59 pass on the release-profile UI (Phase 5 step B); deferred, VM (AMS-D109): Narrator and NVDA, Windows contrast themes, real display scale and text size, the clipboard-history effect. The gate waits for the owner's acceptance with those rows deferred.
- GT-10: pass condition is TST-49 on the release-form build plus TST-29 to TST-35 and TST-60. Status 2026-12-18: TST-49 passes with a window (remote session, 1,101 ms to the window, exit 0 after 5,254 ms) and without one on the final package, and TST-29 to TST-35 and TST-60 pass on the release build; the hash test of client files runs in TST-29 and the upgrade checks. Deferred, VM (AMS-D109): the clean-machine run without the Visual C++ redistributable. The gate waits for the owner's acceptance with that row deferred.

## Risks

| Risk | Impact | Mitigation |
|---|---|---|
| Slint accessibility support is insufficient for grid navigation, landmarks, hiding the page behind a sheet or live announcements | Accessibility criteria cannot be met: no UIA landmarks, no heading level, the page behind a modal sheet stays in the tree (disabled, not hidden), an assertive panel passes its setting to every descendant, word spacing cannot be tested or set because Slint has no word-spacing property (AMS-D66) | Custom grid with list semantics plus a plain-table alternative; landmarks deferred and the page disabled (AMS-D55); AMS-Q17, AMS-Q58; Narrator and NVDA run in a VM; GT-07; follow upstream issues 14965, 15057 and 15291; re-test at each Slint minor release |
| `StandardTableView` exposes no row, cell or header elements in Slint 1.19.1; `StyledText` has an empty UIA name; no high-contrast signal | Screen readers read a flat list; A11Y-7 fails by default | Custom components with `accessible-label`, own high-contrast token set read from the Windows flag, in-window overlay panels instead of `PopupWindow` |
| 44 custom building blocks plus 6 globals against an estimate of 12 (SPK-1); the design estimate was 38 and 40 were counted after compile, with 4 more from AMS-D46 (built) | The UI effort is underestimated; the grid, the diff list and the sheet focus trap carry the risk and the focus trap needed the most fixes (SPK-10 proofs 3 and 5) | Count in `docs/spikes/spk-10-slint-design/components.md` and `results.md`; most are under 60 lines; review at GT-07 |
| Standard Slint widgets take the Windows accent (`#F5B203` on the reference host) and ignore the high-contrast token set | Broken Patchbay palette and contrast checks on check box, switch and progress bar | Replaced by own components, built and tested with the accent pixel equal to `Tokens.accent` in all three sets (AMS-D46); the fluent `ComboBox` failed the high-contrast check and is replaced by `AmsCombo` (AMS-D46) |
| Format-preserving writers cannot round-trip a client format | Writes damage hand-maintained files | SPK-6 and TST-41 gate each write capability; envelope check and model comparison on every write |
| `toml_edit` renders CRLF as LF, adds a missing final newline, drops a value's trailing comment on replacement and accepts TOML 1.1 input | A Codex `config.toml` write changes unrelated bytes or breaks a client parser | `restore()` for EOL, final newline and BOM, decor-preserving replacement, mixed EOL blocked (AMS-D40); the client parser's TOML version is unverified |
| `serde_json::Value` changes large numbers; the CST parser accepts comments in a JSON-only file | A write alters a number or accepts an invalid file | `serde_json` validation before the CST edit; `Value` never writes (AMS-D40) |
| Parse and render of a hostile 16 MiB JSONC file takes about 7 s | A worker is held for seconds | AMS-Q61 (cap for editable formats), cancellable scan |
| Client formats or paths change faster than adapters; vendor documentation moved during Phase 0 | Wrong reads or writes | GT-03 re-probe, schema/capability gate (AMS-D10), refreshed documentation list |
| Copilot CLI and Copilot Chat are not installed on the reference host | Their rows rest on documentation only | Rows stay `unverified` (AMS-D27); no write capability without a verified row (INV-7) |
| Skills runner contract drifts or needs a second runtime | Skills workflow unreliable or heavy to install | Pinned 1.11.0, gateway abstraction, GT-08, Node 22.20 or later shown as a prerequisite (AMS-D42); captured-output contract test on every pin change (AMS-D53, AMS-D60) |
| The skills runner blocks only link entries, overwrites an installed skill silently and installs 512 MiB or 20,000 files without a limit (the lock write then fails) | A hostile or careless package overwrites a skill, fills the disk or leaves an untracked folder | App-side gate before and after the runner and rollback of installed-but-untracked results (AMS-D51); caps (AMS-D58); script hooks shown and confirmed (AMS-D59) |
| Skills runner environment isolation differs per client | `kiro-cli mcp list` fails in the runner's minimal environment; the Codex CLI ignores `USERPROFILE` and reads the real profile | Per-client environment allowlist; Codex home from `CODEX_HOME` first (AMS-D39) |
| Secret false negatives in redaction | Leak in diagnostics or export | Metadata-only defaults, position-based classification first, TST-S5 before any content export |
| A second process of the same user reads Credential Manager and DPAPI secrets | Stored secrets give no isolation from other same-user software | No secret storage in the MVP (AMS-D44) |
| Zeroization clears only the live buffer | Copies of a secret remain in memory | Exact-capacity buffers; accepted residual risk |
| The default `tracing-appender` queue drops lines under a flood (64 percent of 1,000,000 events from 4 threads) and a hard kill loses the queued tail | Missing log lines | AMS-Q63 |
| Windows lock and atomicity differences | Lost or torn writes | Advisory locks, fingerprint just before replace, fail closed, `ReplaceFileW` only, TST-S1; a read-only attribute on a target is a conflict |
| `MoveFileExW` and `persist` fail with OS error 5 while any other handle is open | No rename fallback for existing targets | `ReplaceFileW` primary; rename only for new files (AMS-D35) |
| Long paths with `LongPathsEnabled` = 0 are unproven | Failures on machines with the registry value 0 | Manifest and verbatim paths; the registry-0 proof is in the blocked table |
| Cold `cargo xtask check` takes 226 to 446 s and a Skia build 216 s on the reference host | Slow first build and CI | Warm run 8.8 s, `--fast` 4.8 s; Skia is not shipped (AMS-D34); Cargo cache in CI |
| Snapshot cost is dominated by per-file `sync_all` (5.98 ms per file for 10,000 files in 59.8 s; measured for 100,000 files: 236 to 340 s, 1.00 GiB, verified restore 281 s) and about 100 MiB per operation for a 10,000-file folder (50 GiB at 50 operations of a 100,000-file folder) | Slow apply on large skill folders; disk use | Retention of AMS-D30; progress and cancellation; archive and deduplication deferred; one flush pass or hard links not measured |
| The unsigned build shows the "Unknown publisher" prompt | Users hesitate to run it | Documented in the release notes; paid signing revisited when the audience grows (AMS-D24) |
| The per-user MSI writes its Add/Remove Programs entry under `HKLM` | Uninstall entry needs machine-wide registration | No MSI is shipped (AMS-D41); reopen only with a standard-user run |
| The update check uses the unauthenticated GitHub API (the response showed 54 requests remaining before the runs) | A check can fail when the limit is hit | User-triggered only; the error shows a stable code and "Nothing was changed" |
| Static versus dynamic C runtime unresolved | Users without the Visual C++ redistributable cannot start a default-CRT build | AMS-D113 links the C runtime statically (the release exe has no VCRUNTIME import); the clean-VM run is deferred (AMS-D109) and listed in the release notes |
| Two Kilo config sources, linked config files and skill folders are common on real hosts | Silent wrong-file writes or writes through a link | AMS-D29 and AMS-D38 block the write and show the state |
| The test skills_gateway use_prints_the_prompt failed once in 1 of 3 nextest runs of the Phase 7 UI full check and passed in the 2 re-runs; no change touched that code and the cause is not found | A full check can fail without a code change, so one red run cannot yet be told from a real regression | Re-run on a failure; if it fails again, investigate with the captured output (keep the nextest log of the failing run); no cause is claimed until then |

## Next action

Phase 5 is done (2026-12-18, product owner exit decision): every exit criterion passes on the release-form build, and GT-09 and GT-10 are passed with their virtual-machine and Windows-setting rows deferred (AMS-D109). The build is internal and not released. Pushing, publishing and Phase 6 each start on a separate go from the product owner, and a push follows a leak audit.

1. Needs the owner's go: pushing the repository and publishing the first release (after a leak audit); then the one real GitHub update check. Needs the owner's yes per run: the pilot measurement of MET-1 to MET-6.
2. Open in Phase 2, not blocking an exit criterion: storing alias links and intentional differences and the diff-screen conflict actions on a screen; the pinned checksum of step 0008.
3. Deferred from Phase 3: the Kiro real-client load check (`kiro_loads_an_ams_planned_config`) runs only when no Kiro agent runs on the reference host, after a profile backup, and only with the product owner's yes.
4. Open from Phase 4: the GitHub `--prune` of a skill deleted upstream (the Activity restore of a skill folder and its wording are done, AMS-D108).
5. Answer AMS-Q73 to AMS-Q76 (automatic proxy detection, Kiro top-level keys, live appearance changes, custom folder roots) when their phase needs them.
6. The `blocked` rows of the blocked-by-host table run when their software or account is available; the `deferred` rows wait for a virtual machine (GT-09, GT-10).
7. Phase 6 research (SPK-13) is recorded and its six questions are decided (AMS-D115 to AMS-D120). Step B builds the adapters for Claude Code, Cursor and Cline; a write to a real client file or a real client run needs the product owner's yes per run.
8. Phase 7 is built and waits for acceptance (Phase 7 exit status). The real-window check of the sheets needs a test-only switch for the profile scan and a new yes (AMS-Q86); a real import or export on a real profile needs a yes per run.