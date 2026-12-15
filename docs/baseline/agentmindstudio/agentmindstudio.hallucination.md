---
baseline_schema: "3.1.0"
pack: "agentmindstudio"
document: "hallucination"
status: "draft"
updated: "2026-12-15"
code_ref: "256c8ee"
---

# AgentMindStudio (AMS) - Decisions, open questions and rejected options

The why of the product: closed decisions with reasons and rejected alternatives, open questions with options and a recommendation, and rejected assumptions. Closed decisions below are the product owner's founding decisions, recorded on 2026-12-15 from the project brief. Every stack and mechanism choice is open until the Phase 0 spikes in gentmindstudio.roadmap.md produce evidence; no option listed under an open question is chosen.

## Entry index

| Entry | About | Status | Related |
|---|---|---|---|
| AMS-D1 | Windows first, platform behaviour behind ports | closed | - |
| AMS-D2 | MVP harnesses and surfaces | closed | - |
| AMS-D3 | Global/user scope only | closed | - |
| AMS-D4 | Live client files are authoritative | closed | - |
| AMS-D5 | Manual, reviewed mutations | closed | - |
| AMS-D6 | Credential bindings are per client and preserved | closed | - |
| AMS-D7 | Metadata store plus filesystem snapshots | closed | AMS-Q28, AMS-Q29, AMS-D19 |
| AMS-D8 | MCP identity is endpoint evidence plus aliases | closed | - |
| AMS-D9 | Source-control-style semantic diff for conflicts and drift | closed | - |
| AMS-D10 | Schema/capability gate for unknown client versions | closed | AMS-Q18 |
| AMS-D11 | Adapter and capability contract semantics | closed | AMS-Q10, AMS-Q13 |
| AMS-D12 | Structured UI first, Raw Config through the same pipeline | closed | - |
| AMS-D13 | Skills workflow behind a gateway with a pinned runner | closed | AMS-Q35, AMS-Q37 |
| AMS-D14 | Rust and Slint, new repository, fresh design and fixtures | closed | AMS-Q1, AMS-Q15 |
| AMS-D15 | Instructions and rules are read-only in MVP | closed | - |
| AMS-D16 | One baseline pack; ADR and spike discipline | closed | - |
| AMS-D17 | Private MVP distribution is manual | closed | AMS-Q52, AMS-Q53, AMS-Q54 |
| AMS-D18 | Local-first, no account | closed | - |
| AMS-D19 | Store integrity rules | closed | AMS-D7, AMS-Q28 |
| AMS-D20 | Status language and what supported means | closed | - |
| AMS-D21 | Rejected product assumptions | lesson | AMS-D8, AMS-D3 |
| AMS-Q1 | Slint licence and its distribution consequences | open | - |
| AMS-Q2 | Slint backend and renderer | open | - |
| AMS-Q3 | Rust toolchain, MSVC and build baseline | open | - |
| AMS-Q4 | Application shell and lifecycle | open | - |
| AMS-Q5 | Concurrency, cancellation and progress model | open | - |
| AMS-Q6 | Process model | open | - |
| AMS-Q7 | UI to service messaging and authority enforcement | open | - |
| AMS-Q8 | Repository and crate structure | open | - |
| AMS-Q9 | How platform ports are expressed | open | - |
| AMS-Q10 | Adapter contract in Rust and its versioning | open | AMS-D11 |
| AMS-Q11 | Enforcing adapter purity | open | - |
| AMS-Q12 | How adapters are delivered | open | - |
| AMS-Q13 | Where capability data lives and how validity is enforced | open | AMS-D11 |
| AMS-Q14 | Error model across layers | open | - |
| AMS-Q15 | Visual design and exploration method (open design gate) | open | AMS-D14 |
| AMS-Q16 | Slint component set and enforcing the component API rules | open | - |
| AMS-Q17 | Accessibility implementation and test method in Slint | open | - |
| AMS-Q18 | May version detection launch client processes in read-only mode | open | AMS-D10 |
| AMS-Q19 | How to resolve the active VS Code profile paths | open | - |
| AMS-Q20 | Fingerprint normalization and identity-bearing arguments | open | - |
| AMS-Q21 | Parsers and format-preserving writers | open | - |
| AMS-Q22 | Path tokens and environment overrides | open | - |
| AMS-Q23 | Table, matrix and large-list implementation | open | - |
| AMS-Q24 | Diff engine and renderer | open | - |
| AMS-Q25 | Markdown and skill preview in Slint | open | - |
| AMS-Q26 | UI platform helpers (clipboard, open in explorer, file dialogs, notifications) | open | - |
| AMS-Q27 | Localization | open | - |
| AMS-Q28 | Storage engine, driver, schema upgrade tool and schema design | open | AMS-D7, AMS-D19 |
| AMS-Q29 | Snapshot format, layout and retention numbers | open | AMS-D7 |
| AMS-Q30 | Secret handling types and redactor placement | open | - |
| AMS-Q31 | AMS app-data layout, own settings and test isolation | open | - |
| AMS-Q32 | Hash algorithm, identifiers and time types | open | - |
| AMS-Q33 | Bounded filesystem, atomic replace and locking on Windows | open | - |
| AMS-Q34 | Process execution layer | open | - |
| AMS-Q35 | Skills runner: wrap the official CLI or something else | open | AMS-D13 |
| AMS-Q36 | Which roots Raw Config and custom paths may open | open | - |
| AMS-Q37 | Gateway output parsing and prerequisite detection | open | - |
| AMS-Q38 | Is MCP connection testing in MVP | open | AMS-Q39 |
| AMS-Q39 | Network, download and staging if AMS fetches skills itself | open | AMS-Q35 |
| AMS-Q40 | File watching versus recheck-only drift detection | open | - |
| AMS-Q41 | How read-only mode is enforced technically | open | - |
| AMS-Q42 | Test stack and the single check entry point | open | - |
| AMS-Q43 | Task runner, dependency policy, fixture verifier and spike automation | open | - |
| AMS-Q44 | Are there seven drift types | open | - |
| AMS-Q45 | Client and surface status vocabulary | open | - |
| AMS-Q46 | Is an empty file a distinct parse state or a warning | open | - |
| AMS-Q47 | Which success metrics become release criteria | open | - |
| AMS-Q48 | Product gaps the requirements leave open | open | - |
| AMS-Q49 | How duplicate, export, create and edit map onto the operation vocabulary | open | - |
| AMS-Q50 | Diagnostics, logging and crash reporting stack | open | - |
| AMS-Q51 | How the effective view is produced when only global scope is read | open | - |
| AMS-Q52 | Private-MVP artifact form and build pipeline | open | AMS-D17 |
| AMS-Q53 | Code signing approach for public release | open | AMS-D17 |
| AMS-Q54 | Auto-update mechanism and policy | open | AMS-D17 |
| AMS-Q55 | Uninstall behaviour and data retention | open | - |
| AMS-Q56 | Which clients are installed on this machine for the probe matrix | open | - |
| AMS-Q57 | Default timeouts, output limits and read ceilings | open | - |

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

- Decision: Metadata and operation state live in a local database; snapshot bytes live on the filesystem under an application-owned root with an index record in the database. The database engine and driver are open (AMS-Q28).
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

- Decision: Whatever backend runs skills operations sits behind a gateway so the UI never depends on human-oriented CLI text. The runner version is pinned in product source and changed only after an isolated compatibility spike. Child processes use an argument array and the exact version and output shape are verified. Mutations run in isolated staging, then convert into a separately reviewed filesystem plan. Failures map to stable error codes. Whether the backend is the official skills CLI or something else is open (AMS-Q35).
- Decided by: product owner, 2026-12-15
- Why: the runner contract is not under AMS control and exit codes alone are not trustworthy. [user]

### AMS-D14: Rust and Slint, new repository, fresh design and fixtures

- Decision: The product is built with Rust and Slint as a new local git repository with no remote. The UI is designed fresh and natively in Slint. Fixtures are not carried in; scenarios become requirements and the product probes the clients on this machine and builds its own fixtures.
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

- Decision: The private MVP ships as a portable or simple manual Windows build. Signing and auto-update are deferred until public distribution, and auto-update ships only after update rollback and schema-upgrade behaviour are tested. The mechanism is open (AMS-Q52, AMS-Q53, AMS-Q54).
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
## Open questions

### AMS-Q1: Slint licence and its distribution consequences

- Options: Royalty-free desktop licence terms; GPL; commercial licence; check what each implies for a closed or private build and for later public release
- Recommendation: Read the current Slint licence options in SPK-1 and record the one that fits private MVP and public release before any UI code is written.

### AMS-Q2: Slint backend and renderer

- Options: winit backend with femtovg, Skia or software renderer; Qt backend; compare start time, text quality, accessibility bridge support, binary size and GPU-less behaviour on Windows
- Recommendation: Decide in SPK-1 from measured results on this machine, including a high-DPI and a remote-session check.

### AMS-Q3: Rust toolchain, MSVC and build baseline

- Options: MSVC toolchain with a pinned stable Rust via a toolchain file; MSRV policy; GNU toolchain; Cargo.lock committed; vendoring
- Recommendation: Decide in SPK-2; MSVC is the Windows default, confirm the build tools install and CI reproducibility there.

### AMS-Q4: Application shell and lifecycle

- Options: Single-instance via named mutex or crate; native dialogs via a dialog crate or Slint-only dialogs; tray or no tray; clean shutdown signal; refuse or warn when elevated; window state persistence
- Recommendation: Decide in SPK-1; cover cold start, clean exit, elevation and second launch behaviour.

### AMS-Q5: Concurrency, cancellation and progress model

- Options: tokio multi-thread or current-thread; smol; plain threads with channels; rayon for parsing; cancellation tokens, atomics or channels; one running operation at a time; progress feeding a Slint model through the event-loop handle
- Recommendation: Decide in SPK-3 with a scan that stays responsive and cancellable under a large skill folder.

### AMS-Q6: Process model

- Options: Single process with threads; separate worker executable for risky work (skills operations, MCP tests); helper process per mutating operation
- Recommendation: Decide in SPK-3 after the process and filesystem primitives are measured; weigh crash isolation against complexity.

### AMS-Q7: UI to service messaging and authority enforcement

- Options: Slint properties, models and callbacks behind a thin presenter; message channels between UI and a service thread; command/query objects; crate dependency graph that keeps filesystem and process APIs out of the UI crate
- Recommendation: Decide in SPK-5; the rule to enforce is that the UI has no filesystem or process authority.

### AMS-Q8: Repository and crate structure

- Options: Single crate with modules; Cargo workspace (domain, application, adapters, platform, persistence, ui); one crate per client adapter; a tooling crate for repeatable tasks
- Recommendation: Decide in SPK-2; prefer the split that lets the dependency graph enforce INV-9 and the UI authority rule.

### AMS-Q9: How platform ports are expressed

- Options: Traits in the application layer plus cfg-gated implementation modules or crates; feature flags; generics versus trait objects
- Recommendation: Decide in SPK-3; keep path normalization, case rules, reparse points, locking and credential details behind the ports.

### AMS-Q10: Adapter contract in Rust and its versioning

- Options: One trait with associated types; several narrower traits (discover, parse, normalize, plan, render); enum descriptors plus plain functions; contract version constant plus registry check
- Recommendation: Decide in SPK-5 by proving two structurally different adapters (TST-50).

### AMS-Q11: Enforcing adapter purity

- Options: Adapter crates that depend on no filesystem, process, network or environment API, checked by a dependency lint; inputs as owned immutable structs; deterministic-output tests; clippy disallowed methods; a sandboxed host
- Recommendation: Decide in SPK-5; a dependency-graph rule is the strongest option to evaluate first.

### AMS-Q12: How adapters are delivered

- Options: Compiled in with a registry; Cargo features per client; dynamic libraries; WASM components; data-driven descriptors with Rust code only for parsing; user-supplied adapters not in MVP
- Recommendation: Decide in SPK-5; evaluate against INV-10 and the wish for data-driven compatibility rules.

### AMS-Q13: Where capability data lives and how validity is enforced

- Options: Static Rust tables checked by tests; serde structs loaded from embedded TOML or JSON and validated at startup; builder with type-state; build-time generation
- Recommendation: Decide in SPK-5; whichever is chosen, a missing row must mean unknown and INV-7 must be machine-checked.

### AMS-Q14: Error model across layers

- Options: Enums with stable codes via an error-derive crate; a developer-only context crate; a code enum plus a message catalogue; redaction types so secrets cannot be formatted
- Recommendation: Decide in SPK-5 together with Q30; codes must match INV-13 and INV-15.

### AMS-Q15: Visual design and exploration method (open design gate)

- Options: Hand-built Slint prototypes with the live preview; wireframes in an external tool; paper flows from the useguide; palette, typography, spacing, density, dark/light and high-contrast theming; whether the apply review is a side sheet or a dialog
- Recommendation: Run SPK-10 after Phase 0 foundations and accept the design at GT-07; the flows and accessibility criteria in the useguide are the contract.

### AMS-Q16: Slint component set and enforcing the component API rules

- Options: Standard widgets with one built-in style; fully custom components; mixed; a shared design-system module; separate components with no mutation callbacks for the instruction screen; view-model structs that carry only redacted strings; tests that enumerate a component callbacks
- Recommendation: Decide in SPK-1 and SPK-10; check which of the needed controls exist (navigation, breadcrumb, table or matrix, tabs, toggle group, badges, alert, dialog, side sheet, tooltip, progress, collapsible, toast, radio group, checkbox, search). TST-54 and TST-56 must be expressible.

### AMS-Q17: Accessibility implementation and test method in Slint

- Options: Slint accessibility properties over the platform bridge to UI Automation; manual checks with Narrator and NVDA; Accessibility Insights for Windows; keyboard-only scripts; custom grid navigation code
- Recommendation: Probe in SPK-9 what the chosen Slint version supports (grid or table roles, live regions, focus restore); workarounds may be needed for a skip link and announcements.

### AMS-Q18: May version detection launch client processes in read-only mode

- Options: Run version commands through the process layer with strict limits; read file-version resources or extension manifests; registry lookups; skip version detection in read-only mode and show unknown
- Recommendation: Product question: read-only mode promises no process launch while version evidence is wanted. Recommendation: decide with the owner in Phase 0; prefer metadata-only detection first and treat a version query as an explicit, user-visible action.

### AMS-Q19: How to resolve the active VS Code profile paths

- Options: Read VS Code profile metadata files; call the editor command line; probe candidate profile directories; accept a user-chosen profile path; mark unresolved as unknown
- Recommendation: Probe in SPK-7 on this machine; never guess from the default profile.

### AMS-Q20: Fingerprint normalization and identity-bearing arguments

- Options: url-normalizing crate; written path and command normalization rules as code and tests; SHA-256 via a hashing crate; a documented rule for which arguments identify a server
- Recommendation: Decide in SPK-6 with fresh fixtures; write the rule down as a specification in the introduction.

### AMS-Q21: Parsers and format-preserving writers

- Options: JSON with a comment-aware CST editor; JSONC CST editors; TOML via a format-preserving editor; YAML front matter via a maintained YAML crate or a front-matter splitter; Markdown via pulldown-cmark or comrak; byte-range patching of the original text; hand-written minimal editors
- Recommendation: Decide in SPK-6 with round-trip fixtures (TST-41). A valid parse is not a safe write, and a byte-order mark before front matter must be handled.

### AMS-Q22: Path tokens and environment overrides

- Options: Known-folder APIs via the windows crate or a directories crate; an own token resolver with an injected environment snapshot (keeps adapters pure)
- Recommendation: Decide in SPK-6; environment overrides are part of each client contract.

### AMS-Q23: Table, matrix and large-list implementation

- Options: StandardTableView; ListView with a custom row; a custom grid; a paged model
- Recommendation: Decide in SPK-1 and SPK-10; arrow-key cell navigation and per-cell accessible names are required.

### AMS-Q24: Diff engine and renderer

- Options: Line-diff crates (similar, imara-diff, diffy); an own semantic differ over normalized models; styled-line Slint models; syntax highlighting via syntect or tree-sitter, or none
- Recommendation: Decide in SPK-10; marks need symbols and text, and redaction must happen before rendering.

### AMS-Q25: Markdown and skill preview in Slint

- Options: Convert Markdown to styled Slint text with pulldown-cmark; plain text with light structure; open in the default editor; an embedded web view is not an option for this product
- Recommendation: Decide in SPK-1; check what rich text the chosen Slint version offers.

### AMS-Q26: UI platform helpers (clipboard, open in explorer, file dialogs, notifications)

- Options: arboard or the Slint clipboard; opener or ShellExecute via the windows crate; a dialog crate; in-app notifications only
- Recommendation: Decide in SPK-1; the clipboard payload is redacted by default (INV-18).

### AMS-Q27: Localization

- Options: Slint translation macro with gettext catalogues; English only for MVP; a string table in Rust
- Recommendation: Raise early because it changes how strings are stored. Recommendation: English-only for MVP with all strings kept in one place; confirm with the owner.

### AMS-Q28: Storage engine, driver, schema upgrade tool and schema design

- Options: Engine: SQLite (bundled), another embedded store, flat files. Driver: rusqlite, sqlx, diesel, sea-orm. Schema upgrades: refinery, schema-upgrade crates built on rusqlite, an own runner with a checksum per step. Query style: hand-written SQL or a builder. Schema content: the entity list of the introduction as relational tables, simplified, or redesigned from its must-answer questions; keep an ER diagram in this pack
- Recommendation: Decide in SPK-4; the integrity rules in AMS-D19 are fixed.

### AMS-Q29: Snapshot format, layout and retention numbers

- Options: Plain copies per operation; archive per operation; content-addressed store with deduplication; compression; restrictive ACLs on the snapshot root; retention by count and age with the last known-good snapshot always kept
- Recommendation: Decide format in SPK-4; retention numbers need the product owner. Snapshots must restore byte-exact.

### AMS-Q30: Secret handling types and redactor placement

- Options: No secret storage in MVP; Windows Credential Manager via a keyring crate or the windows crate; DPAPI; secrecy and zeroize types; newtype wrappers for secret-bearing strings; redact at adapter output or at the presenter boundary; a central redaction component; an own secret pattern scanner or an external one
- Recommendation: Decide in SPK-9; INV-18 requires one central policy; false negatives are an accepted residual risk.

### AMS-Q31: AMS app-data layout, own settings and test isolation

- Options: ProjectDirs-style locations; portable mode next to the executable; environment override for tests; per-test temporary directories; settings in the metadata database, a TOML settings file, or both
- Recommendation: Decide in SPK-4; tests never touch real user roots (INV-37).

### AMS-Q32: Hash algorithm, identifiers and time types

- Options: sha2, ring or blake3 with SHA-256 kept for compatibility; streaming hashing; uuid v4/v7 or ulid; time or chrono; monotonic ordering for the journal
- Recommendation: Decide in SPK-4; hashing must be bounded and cancellable on large skill folders.

### AMS-Q33: Bounded filesystem, atomic replace and locking on Windows

- Options: Capability-based directories crate; std filesystem with canonicalization plus a path-simplifying crate; an own root type; reparse-point inspection via the windows crate; temp-file persist crates; ReplaceFileW or MoveFileExW; exclusive locks via a lock crate, LockFileEx or a lock file; fsync policy
- Recommendation: Decide in SPK-3 against TST-44 and TST-45; locks are advisory, so fingerprint immediately before replace.

### AMS-Q34: Process execution layer

- Options: std Command with threads; tokio process; a command-group crate or Windows job objects to kill process trees; a wait-timeout crate; bounded readers; careful handling of npm-style .cmd shims so no shell string is composed
- Recommendation: Decide in SPK-3 against TST-46.

### AMS-Q35: Skills runner: wrap the official CLI or something else

- Options: Wrap the official skills CLI (needs Node.js and npm on the machine); bundle a pinned Node and the package; call npx differently; a documented library if one appears; fetch skill sources directly (git, archive) with AMS-owned logic; reimplement the installer (cost and parity risk)
- Recommendation: Decide in SPK-8 after the compatibility spike; a Node requirement is a product-level cost, so ask the owner before choosing a wrapper.

### AMS-Q36: Which roots Raw Config and custom paths may open

- Options: Adapter-declared roots only; adapter roots plus user-approved custom roots recorded in settings; an explicit allow-list per surface
- Recommendation: Recommendation: adapter-declared roots plus custom roots the user approves once and AMS records; confirm with the owner.

### AMS-Q37: Gateway output parsing and prerequisite detection

- Options: Typed results behind a trait; a parser per runner version; structured output where offered plus guarded text parsing; contract tests per version; process-layer version queries; PATH search; none if the runner is native
- Recommendation: Decide in SPK-8; the UI must never depend on CLI text.

### AMS-Q38: Is MCP connection testing in MVP

- Options: Out of MVP; process layer plus a dedicated MCP client with explicit preview; allowed only after TST-S4
- Recommendation: Product question. Recommendation: defer until after the other MVP capabilities unless the owner asks for it; it stays gated either way (INV-27).

### AMS-Q39: Network, download and staging if AMS fetches skills itself

- Options: HTTP client choice (reqwest, ureq, hyper); git via gix or git2; archive crates with path-traversal checks; TLS and redirect policy; size limits
- Recommendation: Only needed if Q35 drops the CLI wrapper; decide in SPK-8.

### AMS-Q40: File watching versus recheck-only drift detection

- Options: notify with a debouncer; polling with hashes; recheck at plan and apply time only (no watcher in MVP)
- Recommendation: Recommendation: recheck at scan, plan and apply in MVP and add a debounced watcher as the P1 drift epic; confirm in Phase 1.

### AMS-Q41: How read-only mode is enforced technically

- Options: A capability token handed to services; separate read-only service implementations; a compile-time feature; a runtime flag checked in the platform layer
- Recommendation: Decide in SPK-3; TST-48 must be able to prove it.

### AMS-Q42: Test stack and the single check entry point

- Options: cargo test and nextest; insta snapshots; proptest; assert_fs and tempfile; clippy with warnings denied; cargo deny and audit; Slint testing backend for UI tests
- Recommendation: Decide in SPK-2; define one command that is the equivalent of build, lint and test.

### AMS-Q43: Task runner, dependency policy, fixture verifier and spike automation

- Options: cargo xtask; just; PowerShell scripts; CI workflow files; Cargo aliases; fixtures as files plus TOML or JSON manifests with a Rust harness; golden files; secret scanning by regex set or an external scanner; cargo vet or deny; spikes as xtask commands or integration tests; build scripts that do not depend on the PowerShell execution policy
- Recommendation: Decide in SPK-2; evidence for each gate must be reproducible by one command.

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

### AMS-Q50: Diagnostics, logging and crash reporting stack

- Options: tracing with a redacting layer; log plus an env logger; rotating file logs; a panic hook that writes a code only; opt-in crash reports via a hosted service, a minidump crate or an own mechanism
- Recommendation: Decide in SPK-9; no raw exception is persisted by default (INV-33).

### AMS-Q51: How the effective view is produced when only global scope is read

- Options: Compute from global layers only and label closer project layers as not read; allow an explicit, user-selected read of a named project file for explanation only; show precedence rules without a computed winner
- Recommendation: Product question. Recommendation: global layers only, with a visible "project layers not read" label and precedence documented per client; confirm with the owner.

### AMS-Q52: Private-MVP artifact form and build pipeline

- Options: Portable zip of the executable; cargo-dist; MSI via cargo-wix; Inno Setup; NSIS; MSIX; plain release build plus script
- Recommendation: Decide in SPK-11; AMS-D17 fixes that the private MVP is portable or simple and manual.

### AMS-Q53: Code signing approach for public release

- Options: Authenticode with signtool and an OV or EV certificate; Azure Trusted Signing; a third-party signing service; MSIX signing
- Recommendation: Decide before the public-release phase; not needed for the private MVP.

### AMS-Q54: Auto-update mechanism and policy

- Options: self_update; Velopack; WinSparkle; MSIX auto-update; a custom signed feed; none
- Recommendation: Decide before the public-release phase; needs downgrade behaviour for the metadata database and opt-in only.

### AMS-Q55: Uninstall behaviour and data retention

- Options: Uninstaller removes only AMS binaries and optionally AMS data; never touches client config; a documented recovery guide
- Recommendation: Decide in SPK-11; the requirement is that upgrade and uninstall preserve user-owned configuration.

### AMS-Q56: Which clients are installed on this machine for the probe matrix

- Options: Probe whatever is installed; install the missing MVP clients for probing; accept official-example-derived fixtures for absent clients
- Recommendation: Decide in Phase 0; a surface with no real install stays marked as unverified.

### AMS-Q57: Default timeouts, output limits and read ceilings

- Options: Per-operation timeouts for scans, process calls and downloads; per-stream output limits; a hard text-read ceiling (16 MiB was the working figure)
- Recommendation: Decide in SPK-3 from measurements; every limit is positive and mandatory.



