---
baseline_schema: "3.1.0"
pack: "agentmindstudio"
document: "hallucination"
status: "active"
updated: "2026-12-15"
code_ref: "41c24fd"
---

# AgentMindStudio (AMS) - Decisions, open questions and rejected options

The why of the product: closed decisions with reasons and rejected alternatives, open questions with options and a recommendation, and rejected assumptions. AMS-D1 to AMS-D21 are the founding decisions. AMS-D22 to AMS-D46 record the product decisions and the Phase 0 spike results accepted as decisions; each names the proof ids and the spike folder under `docs/spikes/` as evidence. A question stays open when a spike marked its recommendation unconfirmed or partial; its entry states the evidence so far and what proof or input is missing.

## Entry index

| Entry | About | Status | Related |
|---|---|---|---|
| AMS-D1 | Windows first, platform behaviour behind ports | closed | - |
| AMS-D2 | MVP harnesses and surfaces | closed | AMS-D27 |
| AMS-D3 | Global/user scope only | closed | - |
| AMS-D4 | Live client files are authoritative | closed | - |
| AMS-D5 | Manual, reviewed mutations | closed | - |
| AMS-D6 | Credential bindings are per client and preserved | closed | - |
| AMS-D7 | Metadata store plus filesystem snapshots | closed | AMS-D19, AMS-D30, AMS-D43 |
| AMS-D8 | MCP identity is endpoint evidence plus aliases | closed | AMS-D39 |
| AMS-D9 | Source-control-style semantic diff for conflicts and drift | closed | - |
| AMS-D10 | Schema/capability gate for unknown client versions | closed | AMS-Q18 |
| AMS-D11 | Adapter and capability contract semantics | closed | AMS-D31 |
| AMS-D12 | Structured UI first, Raw Config through the same pipeline | closed | - |
| AMS-D13 | Skills workflow behind a gateway with a pinned runner | closed | AMS-D42, AMS-Q37 |
| AMS-D14 | Rust and Slint, new repository, fresh design and fixtures | closed | AMS-D22, AMS-D26 |
| AMS-D15 | Instructions and rules are read-only in MVP | closed | - |
| AMS-D16 | One baseline pack; ADR and spike discipline | closed | - |
| AMS-D17 | Private MVP distribution is manual | partly reversed by AMS-D24, AMS-D25 | AMS-D24, AMS-D25, AMS-D41 |
| AMS-D18 | Local-first, no account | closed | - |
| AMS-D19 | Store integrity rules | closed | AMS-D7, AMS-D43 |
| AMS-D20 | Status language and what supported means | closed | - |
| AMS-D21 | Rejected product assumptions | lesson | AMS-D8, AMS-D3 |
| AMS-D22 | UI toolkit licence is the Slint Royalty-free License 2.0 | closed | AMS-Q1, AMS-D23 |
| AMS-D23 | Product code licence is Apache-2.0 | closed | AMS-D22 |
| AMS-D24 | Distribution: public GitHub repository, unsigned, no checksum file | closed | AMS-Q53, AMS-D17, AMS-D41 |
| AMS-D25 | Updates are notify-only | closed | AMS-Q54, AMS-D17 |
| AMS-D26 | UI design direction is Patchbay | closed | AMS-Q15, AMS-Q58, AMS-D46 |
| AMS-D27 | Installed-client probe matrix and unverified surfaces | closed | AMS-Q56, AMS-D2 |
| AMS-D28 | Comment above a removed JSON or JSONC property is kept and flagged | closed | AMS-D40 |
| AMS-D29 | Two Kilo config sources both present blocks writes | closed | AMS-D40 |
| AMS-D30 | Snapshot format, snapshot retention and log retention | closed | AMS-Q29, AMS-D7 |
| AMS-D31 | Adapter contract, capability data, purity and delivery | closed | AMS-Q10, AMS-Q11, AMS-Q12, AMS-Q13, AMS-D11 |
| AMS-D32 | Error model, UI to service boundary and error catalogue | closed | AMS-Q7, AMS-Q14 |
| AMS-D33 | Toolchain, workspace layout, check command and dependency policy | closed | AMS-Q3, AMS-Q8, AMS-Q42, AMS-Q43, AMS-Q59 |
| AMS-D34 | Renderer is winit with FemtoVG | closed | AMS-Q2, AMS-Q60 |
| AMS-D35 | Bounded filesystem, atomic replace and locks | closed | AMS-Q33 |
| AMS-D36 | Process execution, concurrency and read-only enforcement | closed | AMS-Q5, AMS-Q34, AMS-Q41 |
| AMS-D37 | Limits and timeouts policy | closed | AMS-Q57, AMS-Q61 |
| AMS-D38 | Linked config files and skill folders are read-only and never written through | closed | AMS-D35 |
| AMS-D39 | Endpoint fingerprint and path tokens | closed | AMS-Q20, AMS-Q22, AMS-D8 |
| AMS-D40 | Parsers, format-preserving writers and write policy | closed | AMS-Q21, AMS-D28, AMS-D29 |
| AMS-D41 | Release artefact is a portable zip | closed | AMS-Q52, AMS-Q62 |
| AMS-D42 | Skills runner wraps the official CLI | closed | AMS-Q35, AMS-D13 |
| AMS-D43 | Metadata store engine, layout, hashes, identifiers and time | closed | AMS-Q28, AMS-Q31, AMS-Q32 |
| AMS-D44 | Secret handling, redaction, logging, crashes and diagnostics | closed | AMS-Q30, AMS-Q50, AMS-Q63 |
| AMS-D45 | Raw diff engine and renderer | closed | AMS-Q24, AMS-Q64 |
| AMS-D46 | Check box, switch and progress bar are own components | closed | AMS-D26 |
| AMS-D47 | Render on the default GPU and never export a high-performance GPU request | closed | AMS-D34 |
| AMS-Q4 | Application shell and lifecycle | open | - |
| AMS-Q6 | Process model | open | AMS-D36 |
| AMS-Q9 | How platform ports are expressed | open | AMS-D36 |
| AMS-Q16 | Slint component set and enforcing the component API rules | open | AMS-D26, AMS-D46 |
| AMS-Q17 | Accessibility implementation and test method in Slint | open | - |
| AMS-Q18 | May version detection launch client processes in read-only mode | open | AMS-D10 |
| AMS-Q19 | How to resolve the active VS Code profile paths | open | - |
| AMS-Q23 | Table, matrix and large-list implementation | open | - |
| AMS-Q64 | Semantic differ and side-by-side scroll sync | open | AMS-D45 |
| AMS-Q25 | Markdown and skill preview in Slint | open | - |
| AMS-Q26 | UI platform helpers (clipboard, open in explorer, file dialogs, notifications) | open | - |
| AMS-Q27 | Localization | open | - |
| AMS-Q36 | Which roots Raw Config and custom paths may open | open | - |
| AMS-Q37 | Gateway output parsing and prerequisite detection | open | AMS-D13, AMS-D42 |
| AMS-Q38 | Is MCP connection testing in MVP | open | AMS-Q39 |
| AMS-Q39 | Network, download and staging if AMS fetches skills itself | open | AMS-D42, AMS-Q38 |
| AMS-Q40 | File watching versus recheck-only drift detection | open | - |
| AMS-Q44 | Are there seven drift types | open | - |
| AMS-Q45 | Client and surface status vocabulary | open | - |
| AMS-Q46 | Is an empty file a distinct parse state or a warning | open | - |
| AMS-Q47 | Which success metrics become release criteria | open | - |
| AMS-Q48 | Product gaps the requirements leave open | open | - |
| AMS-Q49 | How duplicate, export, create and edit map onto the operation vocabulary | open | - |
| AMS-Q51 | How the effective view is produced when only global scope is read | open | - |
| AMS-Q55 | Uninstall behaviour and data retention | open | AMS-D41 |
| AMS-Q58 | Apply-review placement | open | AMS-D26 |
| AMS-Q59 | Fixtures verifier and the unused parts of the test stack | open | AMS-D33 |
| AMS-Q60 | Renderer fallback on a GPU-less host and a remote session | open | AMS-D34 |
| AMS-Q61 | Parse-time or size cap for editable formats | open | AMS-D37, AMS-D40 |
| AMS-Q62 | C runtime linkage of the release build | open | AMS-D41 |
| AMS-Q63 | Log queue policy | open | AMS-D44 |

## Closed decisions

### AMS-D1: Windows first, platform behaviour behind ports

- Decision: Windows is the first and only MVP platform; path resolution, process execution, credential storage, atomic write and packaging sit behind interfaces so macOS can be added later without replacing the domain or adapter model. Linux only if demanded.
- Decided by: product owner, 2026-12-15
- Why: the product owner works on Windows and wants a later macOS path without a domain change. [user]

### AMS-D2: MVP harnesses and surfaces

- Decision: The MVP harnesses are GitHub Copilot, Codex, Kiro and Kilo Code. Copilot CLI and Copilot in VS Code are two distinct surfaces, both in the writable MVP, each with its own sources, capabilities, fixtures and bindings. Other clients arrive as later adapters. Surfaces are modelled explicitly and a common source is recorded only when verified.
- Decided by: product owner, 2026-12-15
- Why: the two Copilot surfaces read different sources, so one surface cannot stand for both. [user]

### AMS-D3: Global/user scope only

- Decision: AMS manages global/user configuration only. It never scans repositories or drives for project-scope configuration; discovery covers known client roots plus explicit custom global roots.
- Decided by: product owner, 2026-12-15
- Why: a drive-wide scan is slow, invasive and unnecessary for global management. [user]

### AMS-D4: Live client files are authoritative

- Decision: Live client files are the source of truth. The metadata store records observations and operations, never enforces a canonical copy and never auto-reconciles files.
- Decided by: product owner, 2026-12-15
- Why: a competing copy would drift from the files the clients actually read. [user]

### AMS-D5: Manual, reviewed mutations

- Decision: All MVP mutations and synchronization are manual, one-time and reviewed (dry-run, explicit confirmation). Automatic sync for selected clients and assets is deferred.
- Decided by: product owner, 2026-12-15
- Why: automatic sync creates ownership and loop conflicts and needs evidence from manual use first. [user]

### AMS-D6: Credential bindings are per client and preserved

- Decision: Credential bindings (environment values, headers, token references, credential profiles) may differ per client, are compared separately from structure, and are preserved by default unless the user explicitly replaces them. They are excluded from the endpoint fingerprint and never normalized across clients.
- Decided by: product owner, 2026-12-15
- Why: the same MCP legitimately uses a different credential per client. [user]

### AMS-D7: Metadata store plus filesystem snapshots

- Decision: Metadata and operation state live in a local database; snapshot bytes live on the filesystem under an application-owned root with an index record in the database. The engine, driver and layout are in AMS-D43.
- Decided by: product owner, 2026-12-15
- Why: bytes and metadata have different integrity and size needs. [user]
- Rejected: storing config documents in the database; storing snapshot bytes as database blobs; one denormalized inventory JSON column; inferring recovery only from filesystem snapshots [user]

### AMS-D8: MCP identity is endpoint evidence plus aliases

- Decision: MCP identity is the endpoint fingerprint plus aliases, never the name alone. Same name with different endpoint is a conflict; different name with the same endpoint is a linkable alias. Linking changes AMS metadata only. Duplicates are never merged automatically.
- Decided by: product owner, 2026-12-15
- Why: names are client-local labels and collide or diverge across clients. [user]

### AMS-D9: Source-control-style semantic diff for conflicts and drift

- Decision: Drift and conflict resolution use a source-control-style semantic diff with a raw view, never a silent repair.
- Decided by: product owner, 2026-12-15
- Why: users need to see what changes and why before accepting it. [user]

### AMS-D10: Schema/capability gate for unknown client versions

- Decision: An unknown or unverified client or schema version warns and allows reads. A write is blocked only when the adapter cannot parse, preserve, validate or safely round-trip the observed format. Raw Config stays available with an advanced warning plus a snapshot.
- Decided by: product owner, 2026-12-15
- Why: clients update faster than adapters, and a strict version gate would make the tool useless between releases. [user]
- Rejected: a strict version gate; always allow writes [user]

### AMS-D11: Adapter and capability contract semantics

- Decision: Core owns effects and adapters are pure transformers. Shared sources keep their consuming surfaces. Capabilities are rows per (surface, artifact, scope, schema evidence, version evidence); a missing row means unknown. Compatibility fidelity is separate from blockers. Errors are structured and secret-safe. The contract is explicitly versioned (minor additive, major breaking; the registry rejects unsupported versions). Partial conversion is never writable by default.
- Decided by: product owner, 2026-12-15
- Why: these rules keep writes provably safe and let a client be added without editing core. [user]
- Rejected: one adapter interface per client; adapter-wide read/write booleans; adapters writing files directly; treating an unknown version as unsupported; partial conversion writable by default [user]

### AMS-D12: Structured UI first, Raw Config through the same pipeline

- Decision: The structured UI is primary. Raw Config is an advanced escape hatch that passes through validation, diff, snapshot, confirmation, external-change detection, audit and rollback, never around them. Visual management of MCP, skills, instructions and related config is required; raw file editing alone is not enough.
- Decided by: product owner, 2026-12-15
- Why: power users need an escape hatch, but it must not weaken the safety pipeline. [user]

### AMS-D13: Skills workflow behind a gateway with a pinned runner

- Decision: Whatever backend runs skills operations sits behind a gateway so the UI never depends on human-oriented CLI text. The runner version is pinned in product source and changed only after an isolated compatibility spike. Child processes use an argument array and the exact version and output shape are verified. Mutations run in isolated staging, then convert into a separately reviewed filesystem plan. Failures map to stable error codes. The backend is the wrapped official skills CLI (AMS-D42).
- Decided by: product owner, 2026-12-15
- Why: the runner contract is not under AMS control and exit codes alone are not trustworthy. [user]

### AMS-D14: Rust and Slint, new repository, fresh design and fixtures

- Decision: The product is built with Rust and Slint as a new local git repository with no remote. The UI is designed fresh and natively in Slint. Fixtures are synthetic and built from probes of the clients on the reference host (GT-03, GT-04); scenarios become requirements.
- Decided by: product owner, 2026-12-15
- Why: the product owner chose the stack and a clean start. [user]

### AMS-D15: Instructions and rules are read-only in MVP

- Decision: Instruction/rule support is read-only in MVP: inventory, activation and precedence classification, coverage and semantic diff, and no create, edit, sync, remove, convert or Raw Config write by any path.
- Decided by: product owner, 2026-12-15
- Why: instruction semantics differ per client and equivalence cannot be implied. [user]

### AMS-D16: One baseline pack; ADR and spike discipline

- Decision: All product intent, domain, capabilities, invariants and design live in this single baseline pack; there is no separate product-intent layer. Gate status has one owner: the gates table in the roadmap. Accepted architecture decisions that deserve a standalone record may later be written as ADRs from this journal. Spikes record their evidence where the roadmap points.
- Decided by: product owner, 2026-12-15
- Why: one place for current truth avoids drift between layers. [user]

### AMS-D17: Private MVP distribution is manual

- Decision: The private MVP ships as a portable or simple manual Windows build. Signing and auto-update are deferred until public distribution, and auto-update ships only after update rollback and schema-upgrade behaviour are tested. Reversed in part: AMS-D24 (public GitHub distribution, unsigned), AMS-D25 (notify-only updates, no auto-update) and AMS-D41 (portable zip artefact) fix the mechanism.
- Decided by: product owner, 2026-12-15
- Why: public distribution machinery has no value before the product is usable. [user]

### AMS-D18: Local-first, no account

- Decision: The MVP needs no account and no cloud backend. Telemetry is off by default; the runner telemetry state is shown before first runner use and the user chooses.
- Decided by: product owner, 2026-12-15
- Why: the product handles configuration that can reference credentials. [user]

### AMS-D19: Store integrity rules

- Decision: The store follows these rules: foreign keys on; a retained-content deletion guard; no secret or snapshot-content columns; ordered, checksummed, transactional schema steps with startup stopping on checksum drift; operation state machine and interrupted-state classification as in the introduction; profiles are not in the first schema.
- Decided by: product owner, 2026-12-15
- Why: the store is a control-plane graph with safety invariants, not CRUD. [user]

### AMS-D20: Status language and what supported means

- Decision: Use planned, implemented, verified and supported. Supported means discover, parse, validate, plan, write, re-read and restore all verified; reading alone is not write support. A phase is complete only when its exit criteria are shown with fixtures and a release-form build. Stale documentation is a defect.
- Decided by: product owner, 2026-12-15
- Why: unclear status language lets a read-only capability be mistaken for a safe write path. [user]


### AMS-D21: Rejected product assumptions

- Decision: Do not reintroduce these assumptions. Each was held at some point and is disproven by client behaviour or product analysis. Decided by: product owner, 2026-12-15.
- Believed: all client configuration is one mcp.json file. Disproved: configuration is split across several files and directories per client. [user]
- Believed: everything under the user's home directory is safe to synchronize. Disproved: auth, sessions, histories, caches, logs, databases and managed policy are not portable. [user]
- Believed: the same MCP name means the same definition. Disproved: names are client-local labels (AMS-D8). [user]
- Believed: a valid parse means a safe write. Disproved: formatting, comments, external changes, policy and semantic validation also matter. [user]
- Believed: skills are always directly portable. Disproved: clients add front matter, invocation, precedence or path requirements. [user]
- Believed: installing a skill is harmless content copying. Disproved: a package is untrusted code acquisition (INV-29). [user]
- Believed: global config always lives in one dot-folder named after the client. Disproved: Kilo and Cline show split roots. [user]
- Believed: the app can manage enterprise policy like user settings. Disproved: managed layers are never overwritten as user config. [user]
- Believed: a structural MCP match requires identical credentials across clients. Disproved: credentials differ per client by design (AMS-D6). [user]
- Believed: global management requires recursively scanning the drive for projects. Disproved: known client roots plus custom global roots are enough (AMS-D3). [user]
- Believed: every surface of one harness always reads one shared source. Disproved: Copilot CLI and Copilot in VS Code read different MCP sources (AMS-D2). [user]

### AMS-D22: UI toolkit licence is the Slint Royalty-free License 2.0

- Decision: use Slint under the Slint Royalty-free License 2.0. Every release package carries the licence text (`LICENSES/LicenseRef-Slint-Royalty-free-2.0.md`) and an About dialog shows the `AboutSlint` widget. Closes AMS-Q1.
- Decided by: product owner, 2026-12-15
- Why: it is free for a desktop application and keeps the product's own licence free to choose (AMS-D23); the obligation is an About dialog with `AboutSlint`, proved by SPK-1 P1.11 and P1.12. [user]
- What breaks if ignored: a package without the licence text or without the About attribution breaks the licence terms. cargo-about finds no licence text for the Slint crates ("has no license file"), so the text is copied by hand into the package (SPK-2 P6, SPK-11 P1).
- Rejected: GPL-3.0-only and the commercial `Software-3.0` licence (the three options in the Slint 1.19.1 manifest expression); the user chose Royalty-free. [user]
- Evidence: SPK-1 P1.11 and P1.12 in `docs/spikes/spk-01-slint-foundation/README.md` sections 14 and 15. `cargo deny` 0.22.3 accepts the `OR` expression with only `LicenseRef-Slint-Royalty-free-2.0` on the allow list (SPK-2 P6).

### AMS-D23: Product code licence is Apache-2.0

- Decision: the AMS source is licensed under Apache-2.0. `LICENSE` at the repository root holds the standard Apache License 2.0 text and the workspace manifest intends `license = "Apache-2.0"`.
- Decided by: product owner, 2026-12-15
- Why: the user chose Apache-2.0 for the product code. [user]
- What breaks if ignored: a manifest with no `license` field makes cargo-about warn that the local package has no licence (SPK-2 P6) and leaves the public repository without stated terms.
- Related: AMS-D22 (the toolkit licence leaves this choice free).

### AMS-D24: Distribution is a public GitHub repository, unsigned, no checksum file

- Decision: the product is published in a public GitHub repository and release artefacts are published on GitHub Releases. Builds are not code-signed. Users see the Windows "Unknown publisher" prompt once (SPK-11 P2). No `SHA256SUMS` file is published. Closes AMS-Q53.
- Decided by: product owner, 2026-12-15
- Why: the audience is a few known users, so a paid certificate or foundation signing is not worth its cost. [user]
- What breaks if ignored: a package that is expected to be signed makes the prompt look like a defect; the release notes state that builds are unsigned.
- Rejected for now: paid code signing (Authenticode with an OV or EV certificate, Artifact Signing) and signing through a foundation; audience is a few known users. Revisit when the audience grows (reopening trigger in `agentmindstudio.sourcecode.md` section 4.4: signing, installer or update channel). [user]
- Evidence: SPK-11 P2 (Mark-of-the-Web: dialog "Open File - Security Warning", Publisher "Unknown Publisher", buttons Run and Cancel; the same file started with `CreateProcess` runs without a prompt) and P7 (the sign, timestamp and verify command chain works with a test certificate, so a later switch to signing needs no new mechanism) in `docs/spikes/spk-11-packaging-signing/README.md` section 11.

### AMS-D25: Updates are notify-only

- Decision: a user-triggered "Check for updates" action compares the running version with the latest GitHub Release and opens the release page after the user confirms. No background network call and no self-update exist. Closes AMS-Q54.
- Decided by: product owner, 2026-12-15
- Why: builds are unsigned, users are few and an update rollback is costly to build and prove. [user]
- What breaks if ignored: a start-up or timer-driven request breaks the read-only promise of no network call (TST-48) and the local-first rule (AMS-D18).
- Rejected: Velopack self-update (unsigned builds, few users, rollback cost). [user] In SPK-11 P5 a local apply took 31.6 s and rollback, the feed over HTTP and the Rust client crate were not run.
- Evidence: `spikes/update-check/` and SPK-11 section 11.1: one HTTPS GET to `https://api.github.com/repos/<owner>/<repo>/releases/latest`, 10 s timeout, 1 MiB body limit, drafts and prereleases ignored, `semver` comparison, release page URL accepted only under `https://github.com/<owner>/<repo>/releases/`; 6 unit tests pass; the unauthenticated API limit is a constraint for repeated checks, not for a user-triggered one. Supersedes the "auto-update" part of AMS-D17.

### AMS-D26: UI design direction is Patchbay

- Decision: the visual design direction is Patchbay (a binding is a plug, a client is a socket panel, coverage is the panel, a sync plan is a route set up before power is applied). Closes AMS-Q15 for the direction; the apply-review placement moves to AMS-Q58.
- Decided by: product owner, 2026-12-15
- Why: it fits the coverage matrix, which is the primary screen, and the safe apply flow. [user]
- What breaks if ignored: a direction that gives the matrix no identity (Ledger) or has no story for cross-client flows (Strata) leaves the main screen undesigned.
- Rejected: Ledger (the five-column comparison looks like a spreadsheet) and Strata (explains one client's layers and says nothing about portability); both compared in SPK-10. [agent]
- Evidence: `docs/spikes/spk-10-slint-design/README.md` section 1. SPK-10 proofs are partial (`docs/spikes/spk-10-slint-design/results.md`: sketches compile, 252 renders, keyboard walk 22 of 22 after fixes, 129 contrast pairs pass, TST-54 to TST-56 pass) and GT-07 (screens, accessibility and redaction acceptance) is open; this decision fixes the direction only.

### AMS-D27: Installed-client probe matrix and unverified surfaces

- Decision: Copilot CLI and Copilot Chat in VS Code are not installed on the reference host. Their surfaces are verified against vendor documentation only and their adapter rows stay `unverified` until an install exists; their fixtures are official-example-derived. Closes AMS-Q56.
- Decided by: product owner, 2026-12-15
- Why: no install exists to observe, so documentation is the only available evidence and it must not be reported as observed behaviour. [user]
- What breaks if ignored: an unverified row treated as verified lets a write capability row (INV-7) rest on no real-client evidence.
- Installed versions on the reference host (SPK-7 section 3 and 11.3): Kiro CLI 3.10.3, Codex CLI 0.125.0, VS Code 1.142.0, Kilo extension 7.8.40 (an older 7.8.14 folder is also present), Claude Code extension 2.1.341. Not installed or not located: Copilot CLI, Copilot Chat extension (VS Code lists no `GitHub.copilot-chat`), Kiro IDE binary (user data exists), Kilo CLI and JetBrains plugin. Of the fifteen read rows nine are observed and six are not verifiable: Copilot CLI MCP, skill and instruction; Copilot in VS Code skill and instruction; Kilo instruction.
- Evidence: `docs/spikes/spk-07-client-probes/README.md` sections 3, 4, 11.3 and 12.

### AMS-D28: A comment above a removed JSON or JSONC property is kept and flagged

- Decision: when a write removes a property, comments attached above it stay in the file and the apply review flags them as "comment kept, its entry was removed".
- Decided by: product owner, 2026-12-15
- Why: AMS never deletes user text silently. [user]
- What breaks if ignored: removing comments with the property loses user notes that the diff did not show.
- Evidence: SPK-6 case C6 (the comment lines stay orphaned inside the object, the previous property loses its trailing comma, two hunks) in `docs/spikes/spk-06-parsers-roundtrip/spk-06-parsers-roundtrip.md` section 7.1.

### AMS-D29: Two Kilo config sources both present is a conflict that blocks writes

- Decision: when `kilo.jsonc` and `kilo.json` are both present, the adapter reports an ambiguity state that carries both paths, the UI shows it as a conflict, and writes are blocked for that target until the user resolves it.
- Decided by: product owner, 2026-12-15
- Why: AMS makes no silent choice of the wrong file. [user]
- What breaks if ignored: the adapter reads one file silently with no warning (SPK-5 and SPK-6 C12), and a write may go to the file the client merges second.
- Evidence: both files exist on the reference host and Kilo documents that it reads and deep-merges both; the key-level merge precedence is not stated (SPK-7 section 4). The contract needs a closed `Ambiguous` parse state or warning code (SPK-5 section 9A, TST-39).

### AMS-D30: Snapshot format and retention, log retention

- Decision: a snapshot is a plain per-operation directory of byte-exact copies with opaque names, a manifest written last, hash verification on restore, links recorded and not followed, entry files read-only, verbatim paths for long targets. Retention keeps every snapshot younger than 30 days and at least the last 20 per target; FR-SAFE-4 still applies (the last known-good snapshot is never removed automatically). Daily log files are kept for 14 days (`max_log_files(15)`: the 14 previous days plus the current one). Closes AMS-Q29.
- Decided by: product owner, 2026-12-15
- Why: enough for rollback on a personal tool with bounded disk use. [user]
- What breaks if ignored: unbounded snapshots fill the disk (SPK-4 H8: about 100 MiB per operation for a 10,000-file skill folder, so 20 retained operations of such a folder are about 2 GiB; estimate from the H8 arithmetic of 5 GiB for 50 operations).
- Evidence: SPK-4 H7 (54 files restored byte-exact, 2 links not followed, 4 fault injections refused, orphan detection) and H8 in `docs/spikes/spk-04-metadata-store/results.md`; SPK-9 S8 (`max_log_files(n)` keeps n files including the current day) in `docs/spikes/spk-09-secrets-logging/results.md`. Archive, deduplication and compression are deferred.

### AMS-D31: Adapter contract, capability data, purity and delivery

- Decision: the contract is three narrow dyn-compatible synchronous traits (`Reader`, `Planner`, `Applier`) with bytes in and candidate bytes out. Capability data is an embedded TOML descriptor parsed with `deny_unknown_fields` and validated at startup and in CI by rules V01 to V17; a missing row is `Lookup::Unknown`. The contract version rule is: `major` equal and `minor` not newer. Purity is layered: direct-dependency allowlist, closure check, `cargo-deny` bans scoped to the pure crates through `[graph] exclude` with `allow-wildcard-paths = true`, per-crate clippy disallowed lists kept identical by `xtask clippy-copies`. Adapters are compiled-in crates registered through `register()`. Closes AMS-Q10, AMS-Q11, AMS-Q12, AMS-Q13; accepts GT-02 item 5 (trait set and version rule) as proved by SPK-5.
- Decided by: product owner, 2026-12-15
- Why: a third adapter registered with no core edit and every registry rule fired alone (P5-4, P5-6). [user]
- What breaks if ignored: per-client conditionals or an adapter with OS access break INV-9 and INV-10.
- Rejected: dynamic libraries (desk reasoning, not tried; not needed for MVP); WASM kept as an upgrade path. [agent]
- Evidence: P5-1 to P5-6, P5-2a to P5-2c, P5-8 in `docs/spikes/spk-05-adapter-contract/spk-05-adapter-contract.md` sections 9A and 10.1. Residuals: the candidate envelope is derived per edit kind only for inserts (other kinds return a whole-file stub); P5-7 (`cargo semver-checks`) is blocked.

### AMS-D32: Error model, UI to service boundary and error catalogue

- Decision: errors are `thiserror` enums per crate with stable `AMS-<LAYER>-<NNN>` codes (the 15 adapter codes `AMS-ADP-001` to `AMS-ADP-015` in INV-13 order), no free `String` in a variant, parser errors reduced to position plus a closed kind, user text from a four-part catalogue with an exhaustive match, `anyhow` only in the binary and `xtask`, `anyhow::Context::with_context` banned by clippy. `BoundedName` is built only from keys and static identifiers, never values. Typed `Deserialize` on client files is banned. The UI talks to a service thread through a bounded command channel with closed `Command` and `Event` enums, events delivered with `Weak::upgrade_in_event_loop` through a coalescer, a confirm token minted by the service and usable once; UI authority is enforced by a direct-dependency allowlist (`xtask ui-deps`) plus clippy disallowed methods (`std::fs::read`, `slint::Image::load_from_path`). The code scheme and the four-part texts of the 15 codes are approved. Closes AMS-Q14, AMS-Q7.
- Decided by: product owner, 2026-12-15
- Why: P5-11 showed `serde_json` and `toml_edit` quote the secret value in a type error, and P5-9 showed `BoundedName` bounds length and charset but cannot tell a key from a value. [user]
- What breaks if ignored: a secret value reaches a warning or log line through a parser error or a secret-shaped identifier.
- Evidence: P5-8 to P5-16 in `docs/spikes/spk-05-adapter-contract/spk-05-error-model-and-ui-boundary.md` section 5A and 6.1. Unconfirmed: frame time under the coalesced load (the software renderer has no rendering notifier and no budget exists); `SharedString` sendability; `McpArtifact.transport` can still hold a credential inside a URL or argument and must be split by the fingerprint rules or marked redacted before it leaves the adapter (INV-17).

### AMS-D33: Toolchain, workspace layout, check command and dependency policy

- Decision: MSVC target; an exact stable toolchain pinned in `rust-toolchain.toml` (1.100.1 with rustfmt and clippy), edition 2024, `rust-version = "1.95"`, `Cargo.lock` committed, no vendoring, and an explicit `rustup toolchain install` step because toolchain auto-install is deprecated. Workspace: eight product crates (`ams-domain`, `ams-view`, `ams-core`, `ams-adapters`, `ams-platform`, `ams-store`, `ams-ui`, `ams-bin` with package `agentmindstudio` and binary `ams`) plus `xtask`, the graph enforced by a layering test and per-crate clippy `disallowed-*` lists. `ams-ui` declares `unsafe_code = "deny"` because Slint-generated code contains `#[allow(unsafe_code)]`, an error under `forbid`. One entry command: `cargo xtask check [--fast]` runs fmt, clippy `-D warnings`, nextest, doc tests, `cargo deny --locked check` (skipped by `--fast`) and the layering test. The `deny.toml` keeps `external-default-features = "allow"` (104 errors from the Slint graph otherwise) and adds `allow-wildcard-paths = true` (6 errors from path dependencies between members). cargo-about runs at release and is installed with `--features cli`. Closes AMS-Q3, AMS-Q8, AMS-Q42, AMS-Q43.
- Decided by: product owner, 2026-12-15
- Why: P4 injected formatting, clippy, test, licence, forbidden-edge and disallowed-call faults and the check command failed at the right step each time; P7 passed from a clean copy at a short path and at a path with spaces. [user]
- What breaks if ignored: `unsafe_code = "forbid"` on the UI crate does not compile (`E0453`); the desk `deny.toml` fails on the real graph.
- Evidence: P1 to P8 in `docs/spikes/spk-02-toolchain-workspace/README.md` sections 10 to 12. Not shown: the `/STACK` link argument in a debug Slint build, `insta` snapshots, `assert_fs`, `i-slint-backend-testing`, the fixtures verifier and exclusivity of the `windows` and `slint` edges (follow-up AMS-Q59).

### AMS-D34: Renderer is winit with FemtoVG

- Decision: use the winit backend with the FemtoVG renderer as the default and the software renderer compiled in; Skia and Qt are not shipped. Closes AMS-Q2.
- Decided by: product owner, 2026-12-15
- Why: on the reference host FemtoVG shows the first frame in 796 to 1,013 ms (median 925 ms) at 159 MB working set, and Skia costs +10.6 MB of executable and about +80 MB of working set (241 to 242 MB) for no measured gain; the software renderer runs at 24.5 MB. [user]
- What breaks if ignored: a heavier renderer for no gain, or a renderer that fails on a machine without GPU acceleration.
- Rejected: Skia (size and memory above; if it is ever added it must request an explicit graphics API with `require_opengl()` or `require_d3d()`, because Skia selected without one renders on the CPU on the reference host) and Qt (needs a Qt installation; not built). [agent]
- Evidence: SPK-1 P1.1 to P1.3 in `docs/spikes/spk-01-slint-foundation/README.md` section 14. Unconfirmed: automatic fallback to software on a failed GL start and the remote-session behaviour (P1.5 blocked; follow-up AMS-Q60), non-Latin text in the software renderer.
- Hybrid-GPU evidence: with no preference set, FemtoVG, Skia OpenGL and Skia Direct3D 12 render on the integrated AMD GPU with zero NVIDIA dedicated memory and zero NVIDIA engine use; FemtoVG on the integrated GPU shows the first frame in 473 ms at 144 MB working set with a frame gap median of 16.28 ms and p95 of 17.33 ms (median of 5 runs, release build, 60 Hz display). Forcing the NVIDIA GPU by per-app preference or an `NvOptimusEnablement` export works, but the first frame rises to about 1.15 s with no frame-gap gain. Skia with no explicit graphics API falls back to CPU rendering. The decision still holds. Evidence: `docs/spikes/spk-01-slint-foundation/hybrid-gpu.md` and section 17 of the SPK-1 README.

### AMS-D47: Render on the default GPU and never export a high-performance GPU request

- Decision: the product renders on the default GPU of Windows, which on a hybrid laptop is the integrated GPU, and never exports `NvOptimusEnablement` or `AmdPowerXpressRequestHighPerformance` from any build. Users who want the discrete GPU set it in the Windows per-app graphics setting, which the use guide documents. The product has no code for GPU selection.
- Decided by: product owner, 2026-12-15
- Why: on the reference host the integrated GPU renders at the display refresh rate (FemtoVG frame gap median 16.28 ms, p95 17.33 ms), shows the first frame in 473 ms against about 1.15 s on the NVIDIA GPU, and leaves the discrete GPU asleep, so power use is lower (battery use was not measured) and the frame gap is the same on both GPUs. The export forces the NVIDIA GPU for every user and costs 0.7 s of start time and 37 to 115 MB of NVIDIA dedicated memory for no visible gain. [user]
- What breaks if ignored: a slower start and a woken discrete GPU on every hybrid laptop with no smoothness gain, and users unable to choose the integrated GPU for AMS.
- Rejected: exporting `NvOptimusEnablement` or `AmdPowerXpressRequestHighPerformance` (forces the discrete GPU for everyone); a GPU choice setting inside AMS (the Windows per-app setting and the user's driver profile already override the default and every renderer follows them). [agent]
- Evidence: `docs/spikes/spk-01-slint-foundation/hybrid-gpu.md` G1 to G5, median of 5 runs, release build, Slint 1.19.1. The per-app preference and the export both worked for OpenGL and Direct3D 12 (a `gpu-probe-nv` binary existed only to prove the export). Battery use was not measured.
### AMS-D35: Bounded filesystem, atomic replace and locks

- Decision: reads and writes go through a `cap-std` 4.0.3 `Dir` with link following off, plus an AMS component validator (rejects `~digit` components, trailing dot or space and stream names, length limit 255), a reparse-tag check that refuses every tag outside {symlink, mount point} and a read that fails with OS error 363 ("unclassifiable, refuse"), and a final path comparison. Atomic replace is: same-directory temporary file, `sync_all`, fingerprint recheck, `ReplaceFileW` without ignore flags; `MoveFileExW` write-through only creates new files. A read-only attribute on a target is reported as a conflict and never cleared. Locks are taken only on AMS-owned, empty lock files with `std::fs::File::try_lock`; the fingerprint recheck is the real guard. Long paths use the manifest plus verbatim paths. A directory flush call is allowed, no durability claim is made. Closes AMS-Q33.
- Decided by: product owner, 2026-12-15
- Why: P1 to P8 gave 0 sentinel leaks in every variant and 10,000 swap iterations; `ReplaceFileW` keeps the DACL, creation time and stream and `MoveFileExW` and `persist` fail with OS error 5 whenever another handle is open. [user]
- What breaks if ignored: string containment checks let a junction escape the root; a rename fallback loses the DACL.
- Evidence: `docs/spikes/spk-03-platform-primitives/results.md` P1 to P8 and the recommendation status. Unconfirmed: long paths with `LongPathsEnabled` = 0, case-sensitive directory detection, the rename fallback with an ACL copy, the partial states 1176 and 1177.

### AMS-D36: Process execution, concurrency and read-only enforcement

- Decision: processes run through `std::process::Command` wrapped by `process-wrap` 11.1.0 `JobObject` with bounded reader threads, an environment allowlist, no shell and no free text into `.cmd` shims. Concurrency is threads and channels with a cooperative `CancelToken` and progress coalesced to 20 Hz through `Weak::upgrade_in_event_loop`; tokio is deferred. Read-only mode is enforced by capability types (compile-fail tests) plus a tree-hash test; the runtime `ModeGate` is not built. Closes AMS-Q34, AMS-Q5, AMS-Q41.
- Decided by: product owner, 2026-12-15
- Why: P9 killed the process tree on timeout in 507 ms, on cancel in 211 ms and on an output cap in 30 ms; P11 per-file events took 61.6 s with a queue of 2,569 against 7.5 s and 21 when coalesced; abort of blocking tasks does not work; P12 left the tree hash unchanged with 0 process and 0 network calls. [user]
- What breaks if ignored: a child process tree outlives a timeout; per-file UI events flood the event loop.
- Evidence: P9, P11, P12 in `docs/spikes/spk-03-platform-primitives/results.md`. `std` quotes `&` in an argument and returns `InvalidInput` only for a newline. AMS-Q6 (process model) and AMS-Q9 (ports) stay open.

### AMS-D37: Limits and timeouts policy

- Decision: every limit is positive and mandatory. Text read ceiling 16 MiB per file and 1 MiB per call by default; directory scan 50,000 entries per root (a guard, not a performance need) at depth 32; hash buffer 1 MiB with a cancel check per buffer; version probe 5 s with 64 KiB stdout and stderr caps; general process 30 s with 1 MiB caps; skills runner operation 120 s with 4 MiB stdout and 1 MiB stderr; lock wait 5 s then report busy; cancellation target 250 ms; progress at most 20 updates per second. Closes AMS-Q57.
- Decided by: product owner, 2026-12-15
- Why: P10 measured 100,000 files scanning in 0.9 s (std) and 2.6 s (cap-std) at 20 MiB peak working set, cancellation in 13 microseconds for scans, 2 ms for a process tree and up to 67 ms for an 8 MiB hash buffer, so the numbers are policy and not derived from a failure. [user]
- What breaks if ignored: an unbounded read or process holds a worker indefinitely; a hostile 16 MiB JSONC file would take about 7 s to parse (SPK-6 P6-8), so a parse-time or size cap for editable formats is still needed (AMS-Q61).
- Evidence: `docs/spikes/spk-03-platform-primitives/README.md` section 10 and `results.md` P10.

### AMS-D38: Linked config files and skill folders are shown read-only and never written through

- Decision: a config file or skill directory that is a symlink or junction is displayed read-only as a "linked source" through a dedicated, explicit non-following read, and a write through a link is blocked.
- Decided by: product owner, 2026-12-15
- Why: `cap-std` refuses even links that stay inside the root, and 41 of 53 entries in the shared agents skill root, 45 of 59 in the Kiro skill root and the global Codex `AGENTS.md` are reparse points on the reference host. [user]
- What breaks if ignored: a write through a link changes a file outside the declared root.
- Evidence: SPK-3 P1 to P3 and SPK-7 sections 5 and 11.2. File symbolic links could not be generated in the SPK-7 shell proof without elevation or Developer Mode.

### AMS-D39: Endpoint fingerprint and path tokens

- Decision: the fingerprint specification is rules R1 to R10 (remote) and L1 to L7 (local) of the introduction section 3.2, versioned (`fp_version = 1`), a pure function of its input and an injected `EnvSnapshot`, using `url` 2.5.9 plus the R7 percent step, SHA-256 over `"ams.endpoint.v1\n" + canonical`. The `CRED_PARAMS`, `CRED_FLAGS` and launcher tables are versioned data. Version stripping is on, credential-looking server arguments are dropped, the transport sub-kind is excluded, and `%USERPROFILE%` and `%APPDATA%` arguments are not mapped to tokens (they are lower-cased as written). Path tokens use a resolver with an injected environment snapshot; tokenize uses the longest prefix. The Codex home is resolved from `CODEX_HOME` first and then the known-folder profile, never from `USERPROFILE`. Closes AMS-Q20, AMS-Q22.
- Decided by: product owner, 2026-12-15
- Why: F1 to F35, the four hash vectors and six properties at 10,000 cases each pass, and the Codex CLI opened the real profile `.codex` folder when only the profile variables were redirected (SPK-7 11.1). [user]
- What breaks if ignored: a false merge of two different servers, or a staging environment that still reads the real profile.
- Evidence: P6-9 to P6-11 in `docs/spikes/spk-06-parsers-roundtrip/spk-06-fingerprint-and-path-tokens.md` section 4. Spec corrections found by implementing: L3 keeps the token as written and lower-cases the remainder; a `%NAME%` match whose name is exactly two hex digits is a percent escape; control characters are escaped as lower-case `\u00xx`; Docker options `-i`, `-t`, `-it`, `--rm`, `--init` dropped and `-e`, `--env` dropped with value; for `pnpm` and `yarn` only `dlx` is processed. The launcher table stays a proposal until real configurations are seen.

### AMS-D40: Parsers, format-preserving writers and write policy

- Decision: JSON is read strictly with `serde_json` (never used to write) and written by `jsonc-parser` 0.34.2 CST edits after the file passed `serde_json` validation; JSONC uses `jsonc-parser` with explicit strict options; TOML uses `toml_edit` with `ams_adapter_api::text::restore` (dominant EOL, final-newline state, BOM) and decor-preserving value replacement, writing TOML 1.0 syntax; YAML front matter uses an own splitter plus `saphyr` 0.4.1 `MarkedYaml` (marker index counts characters, converted to bytes), rejects duplicate keys and any alias token before parsing, with a 64 KiB cap measured from the opening `---` to the end of the closing delimiter; Markdown is read with `pulldown-cmark` 0.13.6 and has no writer (a BOM-prefixed file is recognised by the splitter, not by `pulldown-cmark`). Safety method: exact fixed-segment envelope check, model comparison and idempotence. A mixed-EOL TOML file and a dotted-key reorder block the write (`AMS-ADP-010`). New files are written with LF and 2-space indent. Closes AMS-Q21.
- Decided by: product owner, 2026-12-15
- Why: 10,000 generated cases per format passed no-op identity, one-hunk add and set, idempotence and strict re-parse; the envelope check rejected every injected fault without false rejection. The positional line diff misplaced an insertion (J5), so the check matches fixed segments. [user]
- What breaks if ignored: `toml_edit` renders CRLF as LF and adds a missing final newline; `serde_json::Value` re-serialisation changes large numbers (`1.2345678901234568e+29`); the CST parser accepts comments in a JSON-only file although `allow_comments` is false.
- Evidence: P6-1 to P6-8 in `docs/spikes/spk-06-parsers-roundtrip/spk-06-parsers-roundtrip.md` sections 6.1, 7.1 and 7.2. Performance on the reference host, release build, 1 MiB: JSONC parse and render 465 ms, TOML 225 ms. `toml_edit` 0.25.21 accepts TOML 1.1 input syntax (T10): whether a client's parser rejects it is unverified (AMS-D27).

### AMS-D41: Release artefact is a portable zip

- Decision: the release artefact is a portable zip built by `cargo xtask package` that holds `ams.exe`, `THIRD-PARTY-NOTICES.txt`, `LICENSES/LicenseRef-Slint-Royalty-free-2.0.md` and a `README.txt` (data folder and how to delete it). No MSI, Velopack or MSIX package is shipped for now. Closes AMS-Q52.
- Decided by: product owner, 2026-12-15
- Why: P1 built the zip, ran it from a path with a space with exit code 0 and left no file outside its folder. [user]
- Rejected for now: a per-user MSI (the Add/Remove Programs entry landed under `HKLM`, and a standard-user run was not tested) and Velopack and MSIX (AMS-D25; MSIX virtualization unproven). [user]
- Evidence: SPK-11 P1, P3 to P5, P8 in `docs/spikes/spk-11-packaging-signing/README.md` section 11. The probe zip also held a checksum file; the release package omits it (AMS-D24). Whether the build links the C runtime statically is open (AMS-Q62).

### AMS-D42: Skills runner wraps the official CLI

- Decision: the skills backend wraps the official `skills` CLI pinned to 1.11.0, run as `node <absolute cli.mjs>` from an AMS-owned runner folder installed with `npm install --prefix <runner> skills@1.11.0 --ignore-scripts --no-audit --no-fund`. Calls use an argument array, a cleared and allowlisted environment, a job object and byte-limited pipes; mutations run in a staged profile and are converted into a reviewed plan. Node 22.20 or later is a user prerequisite that AMS detects and shows; Node is not bundled. Typed results sit behind the gateway trait with JSON for `add` and `ls`, the error code read from stderr and a filesystem check after every mutation. Closes AMS-Q35.
- Decided by: product owner, 2026-12-15
- Why: the contract checks of SPK-8 section 11 passed from Rust and the real profile entry counts (53 shared agents root, 59 Kiro root) were unchanged. [user]
- What breaks if ignored: an unpinned runner changes output shape; an unisolated one writes the real profile.
- Rejected: bundling Node (the user chose a prerequisite). [user]
- Evidence: `docs/spikes/spk-08-skills-runner/README.md` sections 11 to 13 and `spikes/skills-runner/`. Observed: the `add --agent codex kiro-cli kilo github-copilot` network run wrote only the shared agents and Kiro roots, with no Kilo or Copilot folder (reason not found). Text parsers for `find`, `check`, `update`, `remove` and `use`, the search endpoint and private repositories are unproven (AMS-Q37, AMS-Q39 stay open).

### AMS-D43: Metadata store engine, layout, hashes, identifiers and time

- Decision: SQLite through `rusqlite` 0.44.0 `bundled` (SQLite 3.55.0) with hand-written SQL behind repository traits. An own schema step runner with a SHA-256 checksum per step, `BEGIN IMMEDIATE` per step, stop on checksum mismatch and on a newer database, read-only checks before the WAL pragma, line endings normalized before hashing. Pragmas: WAL, `synchronous=FULL`, `foreign_keys=ON`, `busy_timeout=5000`, `trusted_schema=OFF`, STRICT tables, one writer connection, `application_id`. Layout: `directories` 6.0.0 `data_local_dir()` only (never roaming), settings in the database, an injected `AppPaths`, a portable marker read only by `main`; the library adds a `data` level, so the root is the parent of `data_local_dir()`. Hash: SHA-256 (`sha2` 0.11.3) with the algorithm name stored, BLAKE3 only on a measured need. Identifiers: UUID v7 through `ContextV7` with the integer `seq` as order authority, UUID v5 for reproducible domain keys. Time: `INTEGER` UTC milliseconds, `time` 0.3.55. Closes AMS-Q28, AMS-Q31, AMS-Q32.
- Decided by: product owner, 2026-12-15
- Why: H4 ran 200 forced kills with 0 damaged databases, FULL costs about 0.55 ms per commit; H5 accepted 18 of 18 allowed transitions and rejected 92 of 92 invalid ones; H10 produced 1,000,000 strictly increasing unique v7 ids. [user]
- What breaks if ignored: a checksum drift or a newer database opened silently; v7 ids alone do not give a stable order (H10.2b).
- Rejected: the rusqlite-based schema-upgrade crate compared in SPK-4 (fails INV-31); `refinery` 0.10.0 is the second choice. [agent]
- Evidence: H1 to H10 in `docs/spikes/spk-04-metadata-store/results.md`. Unconfirmed: daylight-saving display, SHA-256 against the NFR-2 scan budget (no budget set), settings-in-database beyond the deny-list scan, the content-reference half of the deletion guard (no such table in the first step). The ER diagram is not yet in this pack.

### AMS-D44: Secret handling, redaction, logging, crashes and diagnostics

- Decision: no secret storage in the MVP. A later design uses Windows Credential Manager through `keyring-core` 1.1.0 and `windows-native-keyring-store` 1.1.0 with persistence `Local` passed explicitly (the default is Enterprise), at most 1,280 ASCII characters per entry, larger blobs through DPAPI, and a forbidden service and user delimiter collision. Secret types are `SensitiveText` over `secrecy` 0.10.3 and `zeroize`; `RedactedText` is the only sink input; no `Serialize` on secrets. One redaction policy lives in core, applied at adapter output and again at every sink constructor, position-based classification first and `regex` patterns second; an external scanner is a developer and CI tool only. Logging uses `tracing` 0.1.45, `tracing-subscriber` 0.3.24 and `tracing-appender` 0.2.6 with daily rotation and retention from AMS-D30, a non-blocking writer with its guard held, stable codes and typed safe fields, and a redacting `FormatFields` wrapper as a safety net. The panic hook logs code, location, thread and incident id only; no minidumps or remote reports in the MVP. Diagnostics are a typed allowlist report with path tokens, no logs by default, a fail-closed final redaction check and a user preview. Closes AMS-Q30, AMS-Q50.
- Decided by: product owner, 2026-12-15
- Why: S3 and S4 showed a second process of the same user reads both Credential Manager and DPAPI secrets, so storing a secret adds a bug class without a protection gain; S7 left 12 of 12 position-classified sink outputs clean; S10 failed closed on a planted bearer secret. [user]
- What breaks if ignored: a plain `String` reaching a sink (compile-fail case proved) or a secret in a log, diagnostic file or clipboard.
- Evidence: S1 to S10 in `docs/spikes/spk-09-secrets-logging/results.md`. Accepted residual risks: false negatives (lookalike keys, bare secrets, fragments of split values), same-user readability, zeroization clears only the live buffer. The default `tracing-appender` queue is lossy under a flood: 64 percent of 1,000,000 events from 4 threads were dropped and counted exactly; `lossy(false)` keeps all lines at 4.54 s against 1.17 s caller time; the choice is AMS-Q63.

### AMS-D45: Raw diff engine and renderer

- Decision: the raw text diff uses `similar` 3.3.0 with feature `inline` (`TextDiff::iter_inline_changes`, `iter_strings_lossy`) and is rendered as styled-line rows in a virtualised `ListView`; each row is a horizontal layout with one `Text` per segment so a changed word gets its own background without rich text; no syntax highlighting in the MVP. Redaction happens before the diff text exists in the view model. Closes AMS-Q24; the own semantic differ and the side-by-side scroll sync move to AMS-Q64.
- Decided by: product owner, 2026-12-15
- Why: scrolling a 5,000-line diff on the reference host gave a median frame gap of 16.4 ms and p95 19.6 ms (max 70.1 ms, 790 frames), working set 135 MB after start and 150 MB after scrolling, and the pane's UIA subtree stayed at 44 elements because rows are virtualised (SPK-10 proof 7.5). [user]
- What breaks if ignored: a `StyledText` diff row has no per-word background and an empty UIA name; a non-virtualised list grows the accessibility tree with the line count.
- Rejected: `imara-diff` 0.2.0 (no word-level helper) and `diffy` 0.5.2 (stored-patch apply is not needed because rollback restores byte-exact snapshots, AMS-D30). [agent]
- Evidence: proof 7.5 and the `similar_inline` test in `docs/spikes/spk-10-slint-design/results.md`; `spikes/design-studio/scripts/bench-diff.ps1`.

### AMS-D46: Check box, switch and progress bar are own components

- Decision: `CheckBox`, `Switch` and `ProgressIndicator` are replaced by own components styled from `Tokens.accent`; the fluent `ComboBox` stays. The design then has 43 building blocks plus 5 globals (`Tokens`, `Nav`, `Sample`, `StateWords`, `MarkWords`).
- Decided by: product owner, 2026-12-15
- Why: the stock widgets take the Windows accent colour (`#F5B203` in dark and high contrast, `#8F5100` in light on the reference host, whose accent is `#FFB900`) instead of `Tokens.accent` (`#5BC0F8` dark, `#0A5C9E` light), ignore the high-contrast token set, and the fluent accent cannot be set from `.slint` in 1.19.1, so the stock widgets break the Patchbay palette and its contrast checks. [user]
- What breaks if ignored: a check box and a switch in a colour the contrast tests never covered, and a state that is not visible in the high-contrast set.
- Evidence: SPK-10 proof 9 in `docs/spikes/spk-10-slint-design/results.md` (`CheckBox` fill sampled; `Switch` and `ProgressIndicator` read the same accent in the fluent sources and were not sampled). The estimate in SPK-1 was about 12 custom components; SPK-10 designed 38 and counted 40 after compile.
## Open questions

### AMS-Q4: Application shell and lifecycle

- Options: Single-instance via named mutex or crate; native dialogs via a dialog crate or Slint-only dialogs; tray or no tray; clean shutdown signal; refuse or warn when elevated; window state persistence
- Recommendation: No tray; own single-instance module; refuse an elevated start; persist window geometry; one shutdown path.
- Evidence so far: one shutdown path exits 0 from the Quit button, window close and minimized close (SPK-1 P1.3, 25 timer-driven exits).
- Missing: single instance, elevated start, geometry persistence and tray proofs (SPK-1 P1.9 and P1.10, not run); closing the main window with the About window open.

### AMS-Q6: Process model

- Options: Single process with threads; separate worker executable for risky work (skills operations, MCP tests); helper process per mutating operation
- Recommendation: Single process; the skills runner is already a child under a job object. Weigh crash isolation against complexity.
- Evidence so far: SPK-3 P9 shows a runner child under a job object works.
- Missing: this is a design choice with no proof that distinguishes the options.

### AMS-Q9: How platform ports are expressed

- Options: Traits in the application layer plus cfg-gated implementation modules or crates; feature flags; generics versus trait objects
- Recommendation: Traits in the application layer, a `cfg(windows)` implementation crate, generics in services.
- Evidence so far: SPK-3 P12 used fake process and network ports.
- Missing: the same test bodies run unchanged against both a fake and the real implementation (TST-44 to TST-46, TST-48).

### AMS-Q16: Slint component set and enforcing the component API rules

- Options: Standard widgets with one built-in style; fully custom components; mixed; a shared design-system module; separate components with no mutation callbacks for the instruction screen; view-model structs that carry only redacted strings; tests that enumerate a component callbacks
- Recommendation: Standard widgets for basics (the fluent `ComboBox`, `LineEdit`, `TextEdit`, `ListView`, `ScrollView`), own components for the rest (including check box, switch and progress bar, AMS-D46), a design-system module, redaction by crate graph.
- Evidence so far: the sketches compile (SPK-10 proof 1: 13 files, 11 kinds of fix, no construct dropped) with 40 building blocks and 5 globals, 43 after AMS-D46; the crate-graph half is shown (SPK-2 P4 fault e, SPK-5 P5-15); TST-54 (Instructions offers only "Copy redacted summary" and "Open source location"), TST-55 (6 states, glyph paths distinct) and TST-56 (231 trees, 28,557 strings, no value-like string) pass (SPK-10 proof 8).
- Missing: the three replacement components and a check of the remaining standard widgets in the high-contrast set; run-time enumeration lists buttons, not callbacks, because Slint has no run-time list of a component's callbacks; the screen review of GT-07.

### AMS-Q17: Accessibility implementation and test method in Slint

- Options: Slint accessibility properties over the platform bridge to UI Automation; manual checks with Narrator and NVDA; Accessibility Insights for Windows; keyboard-only scripts; custom grid navigation code
- Recommendation: Slint accessibility properties with a custom grid that has list semantics plus a plain-table alternative, own high-contrast detection and token set, UIA-tree tests in the check command and a manual pass per Slint minor release; fix or defer, with a recorded reason, the findings below.
- Evidence so far (Slint 1.19.1): SPK-1 UIA tree, live region event, no keyboard trap in the raw editor. SPK-10: keyboard walk 22 of 22 passes after fixes; the grid cell is a `ListItem` with a full sentence name and `PositionInSet` 1 to 24 of 24; live settings polite (1) and assertive (2) exist; high-contrast flag read by `SystemParametersInfoW(SPI_GETHIGHCONTRAST)` is implemented and reads false on the reference host.
- Findings to fix or defer: `LandmarkType` is 0 on all 161 elements (no landmarks for NVDA D or Narrator landmark navigation); headings have no level; the page behind a sheet stays in the UIA tree and enabled, and Slint 1.19.1 cannot hide a subtree; focus returns to the main region and not to the invoker; an assertive panel passes its setting to every descendant; the reason of a disabled button is a separate text and not its description; a conflict `ComboBox` reports no expanded state; text size 2.25 clips because `row-h`, `cell-h` and `button-h` do not scale with `text-scale`; text spacing cannot be tested because no spacing tokens exist.
- Missing: Narrator and NVDA transcripts (blocked by the host), Windows contrast themes (blocked), real display scale changes (blocked).

### AMS-Q18: May version detection launch client processes in read-only mode

- Options: Run version commands through the process layer with strict limits; read file-version resources or extension manifests; registry lookups; skip version detection in read-only mode and show unknown
- Recommendation: Metadata-only detection first (file-version resources, package manifests, registry uninstall entries, extension folder names), with the evidence kind shown next to the version; a version command is a separate, visible "Check version" action started by the user with SPK-3 limits.
- Evidence so far: on the reference host the metadata values matched the command output for Kiro CLI 3.10.3, Codex 0.125.0, VS Code 1.142.0 and Kilo 7.8.40 (SPK-7 section 6); each client launch needs its own environment allowlist (the minimal list that isolates the skills runner makes `kiro-cli mcp list` fail with `error: home directory not found`).
- Missing: this is a product question (read-only mode promises no process launch); no proof decides it.

### AMS-Q19: How to resolve the active VS Code profile paths

- Options: Read VS Code profile metadata files; call the editor command line; probe candidate profile directories; accept a user-chosen profile path; mark unresolved as unknown
- Recommendation: List every candidate `mcp.json` (default plus one per profile that has one), label each by profile name, keep "active" unknown unless the user picks one, never merge candidates.
- Evidence so far: `%APPDATA%\Code\User\globalStorage\storage.json` lists `userDataProfiles` and `profileAssociations` but not the profile a running window uses; one extra profile exists on the reference host and has no `mcp.json`.
- Missing: whether a profile without its own `mcp.json` inherits the default one (needs the editor launched with two profiles, SPK-7 section 11.4).

### AMS-Q23: Table, matrix and large-list implementation

- Options: StandardTableView; ListView with a custom row; a custom grid; a paged model
- Recommendation: A custom grid for the matrix with a plain-table alternative; `StandardTableView` only for plain lists.
- Evidence so far: `StandardTableView` exposes no row, cell or header elements (SPK-1 P1.6, A8). The custom grid is built (SPK-10): roving focus with Tab entering at one cell, arrows, Home, End, Ctrl+Home and Ctrl+End pass (proof 3 steps 7 and 8), each cell is a `ListItem` with `PositionInSet` and `SizeOfSet`, narrow layouts fall back to a list with surface headings at 640 logical px.
- Missing: a screen reader reading the cells (blocked by the host); at 320 logical px the banner clips the breadcrumb and chips.

### AMS-Q25: Markdown and skill preview in Slint

- Options: Convert Markdown to styled Slint text with pulldown-cmark; plain text with light structure; open in the default editor; an embedded web view is not an option for this product
- Recommendation: A `pulldown-cmark` transform, then `StyledText::from_markdown`, with an `accessible-label` on the element.
- Evidence so far: `StyledText::from_markdown` accepts bold, italic, inline code, strikethrough, `<u>`, list and link, and returns the error `Markdown headings are not supported` for a heading (SPK-1 P1.7).
- Missing: the transform on the three real skill files and the 200 KB file.

### AMS-Q26: UI platform helpers (clipboard, open in explorer, file dialogs, notifications)

- Options: arboard or the Slint clipboard; opener or ShellExecute via the windows crate; a dialog crate; in-app notifications only
- Recommendation: `arboard`, `rfd`, `windows` calls and in-app notices; the clipboard payload is redacted by default (INV-18).
- Evidence so far: none (SPK-1 P1.8 not run); `arboard` 3.7.0 is already pulled in by the Slint backend.
- Missing: a run of each helper.

### AMS-Q27: Localization

- Options: Slint translation macro with gettext catalogues; English only for MVP; a string table in Rust
- Recommendation: English only for the MVP, `@tr()` for every UI literal, strings built in Rust go through one `strings` module.
- Evidence so far: none; risk is low (Slint supports `@tr()` behind the `gettext` feature).
- Missing: a run of `@tr()` in a build, and confirmation of English-only.

### AMS-Q36: Which roots Raw Config and custom paths may open

- Options: Adapter-declared roots only; adapter roots plus user-approved custom roots recorded in settings; an explicit allow-list per surface
- Recommendation: Recommendation: adapter-declared roots plus custom roots the user approves once and AMS records; confirm with the owner.

### AMS-Q37: Gateway output parsing and prerequisite detection

- Options: Typed results behind a trait; a parser per runner version; structured output where offered plus guarded text parsing; contract tests per version; process-layer version queries; PATH search; none if the runner is native
- Recommendation: Typed results behind a trait, JSON for `add` and `ls`, guarded text parsing elsewhere, the code read from stderr, a filesystem check after every mutation; the UI never depends on CLI text.
- Evidence so far: the JSON key lists of `add` and `ls`, the stderr code on a JSON failure and filesystem verification were confirmed (SPK-8 section 11, AMS-D42).
- Missing: text parsers for `find`, `check`, `update`, `remove` and `use` (only exit code and first line were read).

### AMS-Q38: Is MCP connection testing in MVP

- Options: Out of MVP; process layer plus a dedicated MCP client with explicit preview; allowed only after TST-S4
- Recommendation: Product question. Recommendation: defer until after the other MVP capabilities unless the owner asks for it; it stays gated either way (INV-27).

### AMS-Q39: Network, download and staging if AMS fetches skills itself

- Options: HTTP client choice (reqwest, ureq, hyper); git via gix or git2; archive crates with path-traversal checks; TLS and redirect policy; size limits
- Recommendation: No direct fetching while the CLI wrapper is kept (AMS-D42); the search endpoint is a candidate.
- Evidence so far: `ureq` 3.6.0 with rustls works for the update check (SPK-11 11.1).
- Missing: the skills search endpoint was not called.

### AMS-Q40: File watching versus recheck-only drift detection

- Options: notify with a debouncer; polling with hashes; recheck at plan and apply time only (no watcher in MVP)
- Recommendation: Recommendation: recheck at scan, plan and apply in MVP and add a debounced watcher as the P1 drift epic; confirm in Phase 1.

### AMS-Q44: Are there seven drift types

- Options: Seven (including alias difference) versus six without alias difference
- Recommendation: Recommendation: seven, with alias difference included; confirm with the owner.

### AMS-Q45: Client and surface status vocabulary

- Options: Ready; Detected, not configured; Partially readable; Unsupported or unverified version; Permission blocked; Not detected, versus a shorter list (detected, not installed, partially configured, unsupported version, permission blocked)
- Recommendation: Recommendation: the six-term list in the introduction; confirm with the owner and keep it the single list used by screens and tests.

### AMS-Q46: Is an empty file a distinct parse state or a warning

- Options: A distinct "empty" parse state that raises only a warning; treat empty instruction files as malformed
- Recommendation: Recommendation: distinct empty state plus a warning "empty instruction ignored", never a failure; confirm with the owner.

### AMS-Q47: Which success metrics become release criteria

- Options: Adopt MET-1 to MET-6 as targets; adopt a subset; replace after pilot use
- Recommendation: Recommendation: keep them as hypotheses until a pilot can measure them, and decide release criteria at the end of Phase 4.

### AMS-Q48: Product gaps the requirements leave open

- Options: (a) meaning of "tool policy" in the MCP list; (b) how aliases persist and display when one side is later renamed; (c) Raw Config validation per format; (d) stable result codes for MCP tests; (e) which skills commands map to which gateway operations and the exact semantics of "use" when the backend cannot do it safely
- Recommendation: Recommendation: answer (a) to (e) in Phase 1 design reviews before the related screens are built, recording each answer as a decision.

### AMS-Q49: How duplicate, export, create and edit map onto the operation vocabulary

- Options: Map create and duplicate onto AddBinding and UpdateBinding; defer skill export to the portable-bundle phase; add new operations
- Recommendation: Recommendation: map create, edit and duplicate onto the existing operations and defer export; confirm before Phase 3.

### AMS-Q51: How the effective view is produced when only global scope is read

- Options: Compute from global layers only and label closer project layers as not read; allow an explicit, user-selected read of a named project file for explanation only; show precedence rules without a computed winner
- Recommendation: Product question. Recommendation: global layers only, with a visible "project layers not read" label and precedence documented per client; confirm with the owner.

### AMS-Q55: Uninstall behaviour and data retention

- Options: Uninstaller removes only AMS binaries and optionally AMS data; never touches client config; a documented recovery guide
- Recommendation: Uninstall removes binaries only, data is kept, an in-app purge exists, client configuration is never touched.
- Evidence so far: the marker data folder survived MSI upgrade and uninstall, Velopack update and uninstall, and deleting the portable folder (SPK-11 P4, P5, P8); the release artefact is the portable zip (AMS-D41), which writes nothing outside its folder.
- Missing: the in-app purge (not built), the hash test of client fixtures before and after (needs the write path), the recovery guide.

### AMS-Q58: Apply-review placement

- Options: A modal in-window side sheet (560 px wide, full window below 720 px, focus trap, Cancel before Apply, initial focus on Cancel); a dialog; a `PopupWindow`; a separate window
- Recommendation: Keep the in-window side sheet and fix the two failures below; not a `PopupWindow` (upstream issue 15057: the rest of the window is not hidden from assistive technology while a popup is open).
- Evidence so far (SPK-10 proofs 3 and 5): the modal side sheet passes the Tab trap in all four sheets (apply, restore, confirm link, About) after fixes, Escape works before execution and does nothing while applying, Cancel comes first in focus order. It fails screen-reader isolation: the page behind stays in the UIA tree, enabled and not offscreen, so a review cursor can reach it. It fails focus return: Escape, Cancel and Close land on the main region, not on the invoker.
- Fix targets: make the page behind inert for assistive technology (Slint 1.19.1 has no property that hides a subtree; removing the page's interactive parts while the sheet is open also removes the evidence the sheet shows), and restore focus to the invoker (the `invoker` pattern in `docs/spikes/spk-10-slint-design/proofs.md` proof 5).
- Missing: a screen-reader session on the sheet (blocked by the host) and the fixes above. Split from AMS-Q15 when AMS-D26 closed the design direction.

### AMS-Q59: Fixtures verifier and the unused parts of the test stack

- Options: A verifier in `xtask` over `fixtures/clients/` manifests that fails on a case with no manifest entry, a manifest case with no directory, a missing scenario or a secret scan hit; `insta` snapshots; `assert_fs`; the Slint testing backend (`i-slint-backend-testing`)
- Recommendation: Build the verifier as an `xtask` command in Phase 1 and run it inside `cargo xtask check`; add `insta`, `assert_fs` and the testing backend when the first test needs them.
- Evidence so far: two ad hoc checks ran (every case directory is in a manifest and every manifest parses; the secret scan returned zero hits) (SPK-7 section 9); nextest ran the proptest tests of `ams-domain`.
- Missing: the verifier, and a run of `insta`, `assert_fs` and the testing backend. Split from AMS-Q42 and AMS-Q43 when AMS-D33 closed them.

### AMS-Q60: Renderer fallback on a GPU-less host and a remote session

- Options: Automatic software fallback on a failed GL start; an explicit setting or environment switch; software renderer by default in a remote session
- Recommendation: Automatic fallback if a run on a basic display adapter shows it works, otherwise a documented switch (`SLINT_BACKEND=winit-software`).
- Evidence so far: the default selection on the reference host picks the GL renderer; the software renderer runs at 24.5 MB (SPK-1 P1.2). Skia selected without a graphics API falls back to CPU rendering when no GPU surface is usable (SPK-1 section 17).
- Missing: a run on a Windows VM with a basic display adapter or an RDP loop-back session (SPK-1 P1.5, blocked). Split from AMS-Q2 when AMS-D34 closed it.

### AMS-Q61: Parse-time or size cap for editable formats

- Options: A smaller read ceiling for formats AMS edits (JSON, JSONC, TOML) than the 16 MiB general ceiling; a parse-time budget that cancels the parse; both
- Recommendation: A smaller size cap for edited formats plus the cancellable parse budget; the number comes from a measurement against real configuration sizes (some KiB).
- Evidence so far: JSONC parse and render takes 465 ms at 1 MiB and about 7 s extrapolated at 16 MiB; TOML 225 ms and about 3.6 s (SPK-6 P6-8).
- Missing: a decision on the number. Follow-up of AMS-D37.

### AMS-Q62: C runtime linkage of the release build

- Options: Static CRT (`-C target-feature=+crt-static`, +179 KB, no `VCRUNTIME140.dll` import); default dynamic CRT with the Visual C++ redistributable as a user prerequisite
- Recommendation: Static CRT if a clean-VM run shows it starts without the redistributable; the Skia combination is not needed (AMS-D34).
- Evidence so far: the static build runs with the FemtoVG renderer on the reference host (SPK-11 P1; exe 15,568,896 bytes against 15,389,696).
- Missing: a run on a machine without the Visual C++ redistributable (SPK-11 P1, blocked).

### AMS-Q63: Log queue policy

- Options: The `tracing-appender` default lossy queue (128,000 lines); backpressure with `lossy(false)`
- Recommendation: Backpressure for the audit-relevant log and a counted drop (`error_counter().dropped_lines()`) reported at shutdown if the lossy queue is kept.
- Evidence so far: with 1,000,000 events from 4 threads the lossy queue finished in 1.17 s and dropped 644,074 lines, `lossy(false)` finished in 4.54 s and dropped none (SPK-9 S8 3a and 3b); a hard kill loses the queued tail either way.
- Missing: a decision on whether dropped log lines are acceptable for a personal tool.

### AMS-Q64: Semantic differ and side-by-side scroll sync

- Options: An own semantic differ over the normalized MCP and skill models that speaks in fields; side-by-side panes over one model with hatched padding and bound scroll positions, or unified only
- Recommendation: Own semantic differ plus the raw `similar` diff of AMS-D45; side-by-side with bound scroll positions after the Compare page layout gives the diff more than one row.
- Evidence so far: the raw diff scrolls smoothly at 5,000 lines in the unified pane (AMS-D45).
- Missing: no proof covers the semantic differ itself; the two-pane scroll sync was not measured because the Compare diff `ListView` is squeezed to one row at 1280 x 800 logical px (SPK-10 proof 2). Split from AMS-Q24 when AMS-D45 closed it.