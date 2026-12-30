---
baseline_schema: "3.1.0"
pack: "agentmindstudio"
document: "hallucination"
status: "active"
updated: "2026-12-19"
code_ref: "a877e2d"
---

# AgentMindStudio (AMS) - Decisions, open questions and rejected options

The why of the product: closed decisions with reasons and rejected alternatives, open questions with options and a recommendation, and rejected assumptions. AMS-D1 to AMS-D21 are the founding decisions. AMS-D22 to AMS-D69 record the product decisions and the Phase 0 spike results accepted as decisions, AMS-D70 to AMS-D78 what the Phase 1 build settled, AMS-D79 and AMS-D80 what the design of the mutation engine settled, AMS-D81 to AMS-D87 what building and integrating it settled; each names the proof ids and the spike folder under `docs/spikes/` as evidence. A question stays open when a spike marked its recommendation unconfirmed or partial; its entry states the evidence so far and what proof or input is missing.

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
| AMS-D10 | Schema/capability gate for unknown client versions | closed | AMS-D78 |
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
| AMS-D24 | Distribution: public GitHub repository, unsigned, a SHA-256 file per release zip | closed | AMS-Q53, AMS-D17, AMS-D41 |
| AMS-D25 | Updates are notify-only | closed | AMS-Q54, AMS-D17 |
| AMS-D26 | UI design direction is Patchbay | closed | AMS-Q15, AMS-Q58, AMS-D46 |
| AMS-D27 | Installed-client probe matrix and unverified surfaces | closed | AMS-Q56, AMS-D2 |
| AMS-D28 | Comment above a removed JSON or JSONC property is kept and flagged | closed | AMS-D40 |
| AMS-D29 | Two Kilo config sources both present blocks writes | closed | AMS-D40 |
| AMS-D30 | Snapshot format, snapshot retention with a total size cap and log retention | closed | AMS-Q29, AMS-D7 |
| AMS-D31 | Adapter contract, capability data, purity and delivery | closed | AMS-Q10, AMS-Q11, AMS-Q12, AMS-Q13, AMS-D11 |
| AMS-D32 | Error model, UI to service boundary and error catalogue | closed | AMS-Q7, AMS-Q14 |
| AMS-D33 | Toolchain, workspace layout, check command and dependency policy | closed | AMS-Q3, AMS-Q8, AMS-Q42, AMS-Q43, AMS-Q59 |
| AMS-D34 | Renderer is winit with FemtoVG | closed | AMS-Q2, AMS-Q60 |
| AMS-D35 | Bounded filesystem, atomic replace and locks | closed | AMS-Q33 |
| AMS-D36 | Process execution, concurrency and read-only enforcement | closed; the clause "runtime `ModeGate` is not built" reversed by AMS-D48 | AMS-Q5, AMS-Q34, AMS-Q41, AMS-D48 |
| AMS-D37 | Limits and timeouts policy | closed | AMS-Q57, AMS-Q61 |
| AMS-D38 | Linked config files and skill folders are read-only and never written through | closed | AMS-D35 |
| AMS-D39 | Endpoint fingerprint and path tokens | closed | AMS-Q20, AMS-Q22, AMS-D8 |
| AMS-D40 | Parsers, format-preserving writers and write policy | closed | AMS-Q21, AMS-D28, AMS-D29 |
| AMS-D41 | Release artefact is a portable zip | closed | AMS-Q52, AMS-D113 |
| AMS-D42 | Skills runner wraps the official CLI | closed | AMS-Q35, AMS-D13 |
| AMS-D43 | Metadata store engine, layout, hashes, identifiers and time | closed | AMS-Q28, AMS-Q31, AMS-Q32 |
| AMS-D44 | Secret handling, redaction, logging, crashes and diagnostics | closed | AMS-Q30, AMS-Q50, AMS-Q63 |
| AMS-D45 | Raw diff engine and renderer | closed | AMS-Q24, AMS-Q64 |
| AMS-D46 | Check box, switch, progress bar and combo box are own components | closed | AMS-D26, AMS-Q16 |
| AMS-D47 | Render on the default GPU and never export a high-performance GPU request | closed | AMS-D34 |
| AMS-D48 | Platform ports as generic traits with fake and real implementations; runtime `ModeGate` | closed | AMS-Q9, AMS-Q41, AMS-D35, AMS-D36 |
| AMS-D49 | Fixtures verifier, snapshot and temporary-tree test tools, `windows` and `slint` edge exclusivity | closed | AMS-Q59, AMS-Q42, AMS-Q43, AMS-Q8, AMS-D33 |
| AMS-D50 | UI proofs run headless on the Slint testing backend | closed | AMS-Q17, AMS-Q42, AMS-D49 |
| AMS-D51 | The app gates skills packages before and after the runner | closed | AMS-D42, AMS-D53, AMS-D58, AMS-D59, AMS-D61, AMS-D62 |
| AMS-D52 | Kilo and Copilot read skills from the shared agents folder and are shown as its readers | closed | AMS-D42, AMS-D51 |
| AMS-D53 | Gateway output parsing, redaction and cancel | closed | AMS-Q37, AMS-Q39, AMS-D13, AMS-D42 |
| AMS-D54 | Snapshot index rows carry an ordinal column | closed | AMS-D30, AMS-D43 |
| AMS-D55 | Landmark types deferred; the page behind a sheet is disabled | closed | AMS-Q17, AMS-Q58, AMS-D46 |
| AMS-D56 | Markdown preview is a transform to the Slint styled-text subset | closed | AMS-Q25, AMS-D45 |
| AMS-D57 | Lesson: first-pass facts the second pass disproved | lesson | AMS-D35, AMS-D36, AMS-D54, AMS-D42, AMS-Q65 |
| AMS-D58 | Skills package caps | closed | AMS-D51, AMS-Q69 |
| AMS-D59 | A skill script hook is shown and confirmed, never blocked and never run | closed | AMS-D51, AMS-D58 |
| AMS-D60 | The pinned runner contract test is a `cargo test` and a step of the product check | closed | AMS-D53, AMS-D33 |
| AMS-D61 | Private repository sources: no credential in a URL or on the command line | closed | AMS-D51, AMS-D53, AMS-Q39 |
| AMS-D62 | Archive and well-known sources: what the runner accepts and what the gate adds | closed | AMS-D51, AMS-D58, AMS-Q39 |
| AMS-D63 | Phase 0 exits with the virtual-machine proofs deferred | closed | AMS-Q70, AMS-Q60, AMS-Q66, AMS-Q68 |
| AMS-D64 | Per-screen design review of the Patchbay proposals | closed | AMS-D26, AMS-D55, AMS-D65, AMS-Q16, AMS-Q65, AMS-Q66 |
| AMS-D65 | The raw diff pane is a focusable, keyboard-scrollable region | closed | AMS-Q67, AMS-Q17, AMS-D45, AMS-D64 |
| AMS-D66 | Text spacing and the largest text size: wrap and grow, word spacing a toolkit limit, 2.25 maximum | closed | AMS-Q65, AMS-Q66, AMS-Q17, AMS-D64 |
| AMS-D67 | Clipboard copy: redacted text only, three privacy formats, sequence-checked auto-clear, retry on contention | closed | AMS-Q26, AMS-D44 |
| AMS-D68 | Skills runner update flags, Notion sources and link fallback: what the gate does | closed | AMS-D42, AMS-D51, AMS-D58, AMS-D59, AMS-D62 |
| AMS-D69 | Single instance by named mutex and named pipe; the debug stack reserve stays | closed | AMS-Q4, AMS-Q3, AMS-D33, AMS-D48 |
| AMS-D70 | Retention of recorded scan runs | closed | AMS-D30, AMS-D43 |
| AMS-D71 | Per-user proxy setting of the network port | closed | AMS-Q71, AMS-D48, AMS-Q73 |
| AMS-D72 | Phase 1 navigation and mode | closed | AMS-D64, AMS-D5 |
| AMS-D73 | Adapter confidence of an inventory item | closed | AMS-D27 |
| AMS-D74 | Which Codex global instruction file is selected | closed | - |
| AMS-D75 | Where the application service lives | closed | AMS-D33, AMS-D48 |
| AMS-D76 | Starting `ams` without a window for tests and scripts | closed | AMS-Q4, AMS-D69 |
| AMS-D77 | Redaction of the raw view | closed | AMS-D44, AMS-Q30 |
| AMS-D78 | Client versions in read-only mode come from files only | closed | AMS-Q18, AMS-D10 |
| AMS-D79 | Drift between bindings has seven types, alias difference included | closed | AMS-Q44, AMS-D8 |
| AMS-D80 | The operation vocabulary is closed at seven; create, duplicate, edit and enable map onto it | closed | AMS-Q49, AMS-D11 |
| AMS-D81 | What the AMS lock files coordinate and what guards a write | closed | AMS-D35, AMS-D37 |
| AMS-D82 | Write-side discovery observes plain-file sources only | closed, amended by AMS-D91 | AMS-D38, AMS-D48, AMS-D91 |
| AMS-D83 | Journal and snapshot times are seconds | closed | AMS-D43 |
| AMS-D84 | Five transitions added to the operation state machine | closed | AMS-D43 |
| AMS-D85 | Raw Config text that starts from the redacted view | closed | AMS-D77, AMS-D37 |
| AMS-D86 | Sweep of stray AMS temporary files next to a target | closed | AMS-D35 |
| AMS-D87 | Stored codes of the audit history and the start-up classification | closed | AMS-D43, AMS-D84 |
| AMS-D88 | The verified range of a write row is the exact observed version; the plan-time version gate | closed | AMS-D10, AMS-D11, AMS-Q77 |
| AMS-D89 | The sibling surfaces of a shared source stay read-only and are named in the plan | closed | AMS-D11, AMS-D88 |
| AMS-D90 | The Copilot rows, the Kilo skill rows and the other sibling surfaces declare no write | closed | AMS-D27, AMS-D88 |
| AMS-D91 | Folder targets are observed by the folder port | closed | AMS-D82, AMS-D38, AMS-D58 |
| AMS-D92 | A missing skill root is created one level deep by an install | closed | AMS-D91 |
| AMS-D93 | Empty sub-folders are not part of a skill tree | closed | AMS-D91 |
| AMS-D94 | A skill whose folder name differs from its manifest name is refused | closed | AMS-D91, AMS-D58 |
| AMS-D95 | A partial recovery never overwrites a third state | closed | AMS-D81, AMS-D91 |
| AMS-D96 | Disable is offered only where the row declares it, and a skill is never disabled | closed | AMS-D80, AMS-D88 |
| AMS-D97 | A client update re-runs the write proof before its version becomes writable | closed | AMS-Q77, AMS-D88 |
| AMS-D98 | The profile backup records every link as a link and never suggests deleting one | closed | AMS-Q78, AMS-D38 |
| AMS-D99 | Skills install mode is copy only, a symlink install is refused, and the runner flag allowlist | closed | AMS-Q72, AMS-D68, AMS-D42 |
| AMS-D100 | The skills runner telemetry is off by default and the choice is shown before the first run | closed | AMS-D51, AMS-D99 |
| AMS-D101 | Private, SSH and Notion skill sources are deferred | closed | AMS-D61, AMS-D62, AMS-D68 |
| AMS-D102 | The first real skill install: one harmless test skill in the shared agents folder, through the application, after the owner's yes per run | closed | AMS-D52, AMS-D99, AMS-D91, AMS-D98 |
| AMS-D103 | An update of an installed skill is its stored source added again, for every source kind | closed | AMS-D68, AMS-D99 |
| AMS-D104 | A skill removal is a reviewed folder plan, never a runner call | closed | AMS-D91, AMS-D99 |
| AMS-D105 | The runner output is shown after the run, line by line, through the redactor | closed | AMS-D51, AMS-D52 |
| AMS-D106 | Package text is scrubbed by the central redactor inside the core | closed | AMS-D51, AMS-D105 |
| AMS-D107 | `use` of a skill is a preview that is discarded | closed | AMS-D51, AMS-D59 |
| AMS-D108 | A skill folder is restored from the Activity list through a reviewed skill plan | closed | AMS-D82, AMS-D91, AMS-D95 |
| AMS-D109 | Phase 5 closes with the virtual-machine rows of GT-09 and GT-10 deferred | closed | AMS-D63, AMS-Q60, AMS-Q62 |
| AMS-D110 | MCP connection testing is deferred to Phase 6 | closed | AMS-Q38, AMS-Q39 |
| AMS-D111 | The release window of TST-49 is opened once, in a remote session | closed | AMS-D109 |
| AMS-D112 | Pushing and publishing wait for a separate go and a leak audit | closed | AMS-D24, AMS-D41 |
| AMS-D113 | The release build links the C runtime statically and the zip carries the release notes | closed | AMS-Q62, AMS-D41, AMS-D109 |
| AMS-D114 | The release build carries no local path, and the upgrade check of the first release uses one build twice | closed | AMS-D41, AMS-D112, AMS-D113 |
| AMS-D115 | Surfaces the three new clients declare | closed | AMS-D27, AMS-D88, AMS-D89 |
| AMS-D116 | Layers inside one Claude Code file are shown read-only and only the user scope is written | closed | AMS-D3, AMS-D38 |
| AMS-D117 | A write to the Claude Code user file edits only its mcpServers text under a hash precondition | closed | AMS-D88, AMS-D116 |
| AMS-D118 | Cline older MCP locations are read-only deprecated sources | closed | AMS-D10, AMS-Q21 |
| AMS-D119 | Client state that lives outside files is reported as not readable | closed | AMS-D3 |
| AMS-D120 | Phase 6 proves the new clients at file level and runs a client-load check only with a yes per run | closed | AMS-D97, AMS-D115 |
| AMS-D121 | A deprecated Cline location is reported with WriteUnsupported and the subject `deprecated-location` | closed | AMS-D118 |
| AMS-D122 | Cursor skill and rule paths map to the shared-skills runner label | closed | AMS-D52, AMS-D115 |
| AMS-D123 | Folder sources are observed one level deep; nested skills and rules are a known limit | closed | AMS-D91, AMS-D93 |
| AMS-D124 | The client-overwrites-file warning keeps the FieldsNotCarried kind and is shown for Claude Code and Cline only | closed | AMS-D117 |
| AMS-D125 | Inventory marks local, managed and project Claude Code items read_only false, layer user; writes stay refused by their rows | closed | AMS-D116 |
| AMS-D126 | The Cursor skill row is verified on layout proof only | closed | AMS-D115, AMS-D119 |
| AMS-D127 | Cline path variables other than CLINE_DIR are not expressible by single-token templates | closed | AMS-D118 |
| AMS-D128 | The three MCP write rows declare restore_snapshot | closed | AMS-D88, AMS-D117 |
| AMS-D129 | The three new clients on the Clients, Inventory and Coverage screens | closed | AMS-D115, AMS-D118, AMS-D119, AMS-D125, AMS-D130 |
| AMS-D130 | Display facts of a source declared in the adapter descriptor | closed | AMS-D116, AMS-D118, AMS-D129 |
| AMS-D131 | Kilo shows its proved MCP write row on the Clients and Coverage screens | closed | AMS-D27, AMS-D73, AMS-D129 |
| AMS-D132 | Phase 7 shrinks to one setup file of MCP servers; profiles and skill content go to the Backlog | closed | AMS-Q85, AMS-D73 |
| AMS-D133 | The setup file is one versioned JSON file with a SHA-256 checksum over its canonical content | closed | AMS-D132 |
| AMS-D134 | Export is blocked on any detected plaintext secret or user-profile path, names the finding and never shows the value | closed | AMS-D44, AMS-D77, AMS-D133 |
| AMS-D135 | Import reads the file as a read-only source and applies only through the Add plan, with snapshot and Restore | closed | AMS-D6, AMS-D88, AMS-D133 |
| AMS-D136 | Six clients can receive an import; the others show a reason | closed | AMS-D88, AMS-D115, AMS-D135 |
| AMS-D137 | The setup file scenarios TST-61 to TST-76 | closed | AMS-D134, AMS-D135, AMS-D136 |
| AMS-D138 | What the Export sheet and the Import sheet show | closed | AMS-D135, AMS-D136, AMS-D137 |
| AMS-D139 | An import is a queue of one-server Add plans; a multi-server single write is Backlog | closed | AMS-D135, AMS-D137 |
| AMS-D140 | The setup file sheets: one-scroll Export, four-step Import with a queue line, the entry points and the conflict choices | closed | AMS-D135, AMS-D138, AMS-D139 |
| AMS-D141 | Release 0.3.0 carries the setup file and is published as one exe with a .sha256 file | closed | AMS-D140 |
| AMS-Q4 | Application shell and lifecycle | open | AMS-D69 |
| AMS-Q6 | Process model | open | AMS-D36 |
| AMS-Q16 | Slint component set and enforcing the component API rules | open | AMS-D26, AMS-D46, AMS-D50 |
| AMS-Q17 | Accessibility implementation and test method in Slint | open | AMS-D50, AMS-D55, AMS-Q65, AMS-Q66, AMS-Q67 |
| AMS-Q19 | How to resolve the active VS Code profile paths | open | - |
| AMS-Q23 | Table, matrix and large-list implementation | open | - |
| AMS-Q64 | Semantic differ and side-by-side scroll sync | open | AMS-D45 |
| AMS-Q26 | UI platform helpers (clipboard, open in explorer, file dialogs, notifications) | open | AMS-D67 |
| AMS-Q27 | Localization | open | - |
| AMS-Q36 | Which roots Raw Config and custom paths may open | open | - |
| AMS-Q40 | File watching versus recheck-only drift detection | open | - |
| AMS-Q45 | Client and surface status vocabulary | open | - |
| AMS-Q46 | Is an empty file a distinct parse state or a warning | open | - |
| AMS-Q47 | Which success metrics become release criteria | open | - |
| AMS-Q48 | Product gaps the requirements leave open | open | - |
| AMS-Q51 | How the effective view is produced when only global scope is read | open | - |
| AMS-Q55 | Uninstall behaviour and data retention | open | AMS-D41 |
| AMS-Q58 | Apply-review placement | open | AMS-D26, AMS-D55 |
| AMS-Q60 | Renderer fallback on a GPU-less host and a remote session | open | AMS-D34 |
| AMS-Q61 | Parse-time or size cap for editable formats | open | AMS-D37, AMS-D40 |
| AMS-Q63 | Log queue policy | open | AMS-D44 |
| AMS-Q68 | Snapshots at display scale other than 1.0 | open | AMS-D50 |
| AMS-Q73 | Automatic proxy detection (WPAD) and a run behind a real proxy | open | AMS-D71 |
| AMS-Q74 | How unknown top-level keys of a Kiro `mcp.json` are reported | open | - |
| AMS-Q75 | Following a Windows appearance change while AMS runs | open | AMS-Q17, AMS-D66 |
| AMS-Q76 | Which folders a custom scan folder may name | open | AMS-Q36, AMS-D3 |
| AMS-Q86 | A test-only switch that redirects or disables the profile scan, for a real-window check of the setup sheets | open | AMS-D140 |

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
- Phase 2 state (decided by product owner, 2026-12-17): the shipped descriptors declare no write table until the per-row proof of Phase 3; the engine and integration tests use registries whose rows carry a verified write table, so no real write is reachable before that proof. [user]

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

### AMS-D24: Distribution is a public GitHub repository, unsigned, with a SHA-256 file next to each release zip

- Decision: the product is published in a public GitHub repository and release artefacts are published on GitHub Releases. Builds are not code-signed. Users see the Windows "Unknown publisher" prompt once (SPK-11 P2). Each GitHub release attaches the zip and one `<zip name>.sha256` file with its SHA-256 hash; the zip itself holds no checksum file. Closes AMS-Q53.
- Amended: 2026-12-18, product owner: every release attaches a `.sha256` file (it replaces the earlier rule that no checksum file is published). The release notes inside the 0.1.0 zip were written before this amendment and still say no checksum file is published; the GitHub release text of 0.1.0 says the `.sha256` file was added at publish time. [user]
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
- Evidence: `docs/spikes/spk-10-slint-design/README.md` section 1. SPK-10 proofs are partial (`docs/spikes/spk-10-slint-design/results.md`: sketches compile, keyboard walk 22 of 22 after fixes, 129 contrast pairs pass, TST-54 to TST-56 pass; the second pass of 2026-12-16 re-ran them headless, fixed the layout defects and re-rendered 61 images) and GT-07 (screens, accessibility and redaction acceptance) is open; this decision fixes the direction only.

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

- Decision: a snapshot is a plain per-operation directory of byte-exact copies with opaque names, a manifest written last, hash verification on restore, links recorded and not followed, entry files read-only, verbatim paths for long targets. Retention keeps every snapshot younger than 30 days and at least the last 20 per target; FR-SAFE-4 still applies (the last known-good snapshot is never removed automatically). A total cap of 5 GiB bounds all snapshots: when a new snapshot would pass it, the oldest snapshots beyond the last 3 per target are pruned first (never the last known-good one), the prune plan is computed before apply, and the apply review warns with the bytes that would be freed. Daily log files are kept for 14 days (`max_log_files(15)`: the 14 previous days plus the current one). Closes AMS-Q29.
- Decided by: product owner, 2026-12-15 (retention and logs), 2026-12-17 (total cap)
- Why: enough for rollback on a personal tool with bounded disk use; the total cap bounds the disk when large skill folders are snapshotted, at about 100 MiB per snapshot for 10,000 files (SPK-4 H8). [user]
- What breaks if ignored: unbounded snapshots fill the disk (SPK-4 H8: about 100 MiB per operation for a 10,000-file skill folder, so 20 retained operations of such a folder are about 2 GiB; estimate from the H8 arithmetic of 5 GiB for 50 operations).
- Evidence: SPK-4 H7 (54 files restored byte-exact, 2 links not followed, 4 fault injections refused, orphan detection) and H8 in `docs/spikes/spk-04-metadata-store/results.md`; H8 at 100,000 files was measured on 2026-12-16: 236 to 340 s to snapshot 1.00 GiB, 22.1 MiB manifest, verified restore 281 s (index ordering: AMS-D54); SPK-9 S8 (`max_log_files(n)` keeps n files including the current day) in `docs/spikes/spk-09-secrets-logging/results.md`. Archive, deduplication and compression are deferred.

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
- Evidence: P1 to P8 in `docs/spikes/spk-02-toolchain-workspace/README.md` sections 10 to 12. Second pass (section 13, P9 to P13b, 2026-12-16): fixtures verifier, `insta`, `assert_fs`, exclusivity of the `windows` and `slint` edges and `cargo-deny` wrappers confirmed (AMS-D49); the step list of `cargo xtask check` now includes `fixtures`. The `/STACK` link argument in a debug Slint build is covered for the headless path only (section 14 of that document, AMS-D69); the window path was not run.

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
- Evidence: `docs/spikes/spk-03-platform-primitives/results.md` P1 to P8 and the recommendation status. Second pass (P15, P16): the rename fallback with an ACL copy and case-sensitive directory detection are confirmed (fallback keeps the DACL, explicit ACE and creation time, loses the named stream, so `ReplaceFileW` stays primary and the fallback needs the stream loss accepted; a directory is asked for its case flag before two names differing by case are treated as one entry). Unconfirmed: long paths with `LongPathsEnabled` = 0, the partial states 1176 and 1177, a failing ACL write in the fallback.

### AMS-D36: Process execution, concurrency and read-only enforcement

- Decision: processes run through `std::process::Command` wrapped by `process-wrap` 11.1.0 `JobObject` with bounded reader threads, an environment allowlist, no shell and no free text into `.cmd` shims. Concurrency is threads and channels with a cooperative `CancelToken` and progress coalesced to 20 Hz through `Weak::upgrade_in_event_loop`; tokio is deferred. Read-only mode is enforced by capability types (compile-fail tests) plus a tree-hash test; the runtime `ModeGate` is not built. Closes AMS-Q34, AMS-Q5, AMS-Q41.
- Decided by: product owner, 2026-12-15
- Why: P9 killed the process tree on timeout in 507 ms, on cancel in 211 ms and on an output cap in 30 ms; P11 per-file events took 61.6 s with a queue of 2,569 against 7.5 s and 21 when coalesced; abort of blocking tasks does not work; P12 left the tree hash unchanged with 0 process and 0 network calls. [user]
- What breaks if ignored: a child process tree outlives a timeout; per-file UI events flood the event loop.
- Evidence: P9, P11, P12 in `docs/spikes/spk-03-platform-primitives/results.md`. `std` quotes `&` in an argument and returns `InvalidInput` only for a newline. AMS-Q6 (process model) stays open; the ports and the runtime `ModeGate` are AMS-D48.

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
- Evidence: SPK-11 P1, P3 to P5, P8 in `docs/spikes/spk-11-packaging-signing/README.md` section 11. The probe zip also held a checksum file; the release package omits it (AMS-D24). The build links the C runtime statically (AMS-D113).

### AMS-D42: Skills runner wraps the official CLI

- Decision: the skills backend wraps the official `skills` CLI pinned to 1.11.0, run as `node <absolute cli.mjs>` from an AMS-owned runner folder installed with `npm install --prefix <runner> skills@1.11.0 --ignore-scripts --no-audit --no-fund`. Calls use an argument array, a cleared and allowlisted environment, a job object and byte-limited pipes; mutations run in a staged profile and are converted into a reviewed plan. Node 22.20 or later is a user prerequisite that AMS detects and shows; Node is not bundled. Typed results sit behind the gateway trait with JSON for `add` and `ls`, the error code read from stderr and a filesystem check after every mutation. Closes AMS-Q35.
- Decided by: product owner, 2026-12-15
- Why: the contract checks of SPK-8 section 11 passed from Rust and the real profile entry counts (53 shared agents root, 59 Kiro root) were unchanged. [user]
- What breaks if ignored: an unpinned runner changes output shape; an unisolated one writes the real profile.
- Rejected: bundling Node (the user chose a prerequisite). [user]
- Evidence: `docs/spikes/spk-08-skills-runner/README.md` sections 11 to 13 and `spikes/skills-runner/`. Observed: the `add --agent codex kiro-cli kilo github-copilot` network run wrote only the shared agents and Kiro roots, with no Kilo or Copilot folder; the cause is found (AMS-D52). Second pass (`docs/spikes/spk-08-skills-runner/results.md`): cancel and rollback, redaction, text parsers, `update` and the hostile package suite ran (AMS-D51, AMS-D52, AMS-D53). Private repositories and archive and well-known sources were proven in the third pass (AMS-D61, AMS-D62); the fourth pass is AMS-D68. The real Notion service is unproven (AMS-Q39 stays open).

### AMS-D43: Metadata store engine, layout, hashes, identifiers and time

- Decision: SQLite through `rusqlite` 0.44.0 `bundled` (SQLite 3.55.0) with hand-written SQL behind repository traits. An own schema step runner with a SHA-256 checksum per step, `BEGIN IMMEDIATE` per step, stop on checksum mismatch and on a newer database, read-only checks before the WAL pragma, line endings normalized before hashing. Pragmas: WAL, `synchronous=FULL`, `foreign_keys=ON`, `busy_timeout=5000`, `trusted_schema=OFF`, STRICT tables, one writer connection, `application_id`. Layout: `directories` 6.0.0 `data_local_dir()` only (never roaming), settings in the database, an injected `AppPaths`, a portable marker read only by `main`; the library adds a `data` level, so the root is the parent of `data_local_dir()`. Hash: SHA-256 (`sha2` 0.11.3) with the algorithm name stored, BLAKE3 only on a measured need. Identifiers: UUID v7 through `ContextV7` with the integer `seq` as order authority, UUID v5 for reproducible domain keys. Time: `INTEGER` UTC milliseconds, `time` 0.3.55. Closes AMS-Q28, AMS-Q31, AMS-Q32.
- Decided by: product owner, 2026-12-15
- Why: H4 ran 200 forced kills with 0 damaged databases, FULL costs about 0.55 ms per commit; H5 accepted 18 of 18 allowed transitions and rejected 92 of 92 invalid ones; H10 produced 1,000,000 strictly increasing unique v7 ids. [user]
- What breaks if ignored: a checksum drift or a newer database opened silently; v7 ids alone do not give a stable order (H10.2b).
- Rejected: the rusqlite-based schema-upgrade crate compared in SPK-4 (fails INV-31); `refinery` 0.10.0 is the second choice. [agent]
- Evidence: H1 to H10 in `docs/spikes/spk-04-metadata-store/results.md`. Second pass (H8, H11, H12): the 100,000-file snapshot is measured, the content-reference half of the deletion guard (step 3 `content_reference`, `ON DELETE RESTRICT` on both sides plus the trigger `installed_content_retained`; every connection must go through `configure` so `foreign_keys` is on) and the settings API over the `setting` table (5 declared settings, 7 invalid values refused, unknown key refused) pass; settings needed before the database opens (data root, portable marker) stay outside it. Unconfirmed: daylight-saving display, SHA-256 against the NFR-2 scan budget (no budget set). The ER diagram is not yet in this pack.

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

### AMS-D46: Check box, switch, progress bar and combo box are own components

- Decision: `CheckBox`, `Switch`, `ProgressIndicator` and `ComboBox` are replaced by own components (`AmsCheckBox`, `AmsSwitch`, `AmsProgress`, `AmsCombo`) styled from the `Tokens`; every drop-down uses `AmsCombo`. The design then has 44 building blocks plus 6 globals (`Tokens`, `Nav`, `Sample`, `StateWords`, `MarkWords` and `Probe`, a test probe that mirrors the scroll offset of each raw pane).
- Decided by: product owner, 2026-12-15
- Why: the stock widgets take the Windows accent colour (`#F5B203` in dark and high contrast, `#8F5100` in light on the reference host, whose accent is `#FFB900`) instead of `Tokens.accent` (`#5BC0F8` dark, `#0A5C9E` light), ignore the high-contrast token set, and the fluent accent cannot be set from `.slint` in 1.19.1, so the stock widgets break the Patchbay palette and its contrast checks. [user]
- What breaks if ignored: a check box and a switch in a colour the contrast tests never covered, a state that is not visible in the high-contrast set, and a drop-down whose border and list edge are 1.35:1 and 1.34:1 against the high-contrast background (needs 3:1) and whose expanded state stays false while open.
- Rejected: keeping the fluent `ComboBox` (the earlier choice of this entry, because it has no accent). It failed the high-contrast check: border `#242424` at 1.35:1, grey list edge 1.34:1, open list text indistinguishable from the grey `#2C2C2C` list, focus drawn inside the box in the style palette instead of `Tokens.focus`, and `expanded` stayed false after Space. [user]
- Built and tested for the combo box on 2026-12-16 (`ui/controls.slint` `AmsCombo` on the Plan conflict selector and the Inventory client filter; `tests/combobox_hc.rs`, suite 37 tests green): text 20.8 to 21.0:1, border 21.00:1, focus ring 16.75:1 (`#00FFFF`, 3 px, outside a 2 px gap), open list text 19.56:1 and edge 21.00:1, `expanded` true while open and false after Escape or Return, no pixel of the focus ring matches the Windows accent, colours only from the tokens. Closed, Up, Down, Home and End change the value; in the list Up, Down, Home, End, Space, Return and Escape work. Limits: Alt+Down and F4 are implemented and not tested; the Windows UI Automation mapping of `expanded` cannot be read headless (deferred with the screen-reader row, AMS-D63); the list has no scroll, which holds for the five and six items used.
- Built and tested on 2026-12-16 (`ui/controls.slint`: `AmsCheckBox`, `AmsSwitch`, `AmsProgress`; `tests/controls.rs`, 3 tests pass): role, label, checked state or value, Space and Enter and the default action, drawn tick and knob so state does not rest on colour, and a fill pixel equal to `Tokens.accent` in dark (91,192,248), light (10,92,158) and high contrast (255,255,0).
- Evidence: SPK-10 proof 9 in `docs/spikes/spk-10-slint-design/results.md` (`CheckBox` fill sampled; `Switch` and `ProgressIndicator` read the same accent in the fluent sources and were not sampled). The estimate in SPK-1 was about 12 custom components; SPK-10 designed 38 and counted 40 after compile, 43 with the three controls and 44 with `AmsCombo`. The combo box result is in `docs/spikes/spk-10-slint-design/results.md`, section "ComboBox in high contrast" (commits 0924a9b and c4d71c9).
### AMS-D48: Platform ports as generic traits with fake and real implementations; runtime ModeGate

- Decision: platform behaviour is expressed as traits in the application layer (`FsPort`, `RunPort`, `NetPort`) taken by generics in services (forwarding impls for `&P` and `Arc<P>`; `Box<dyn LockGuard>` is the only trait object), with a `cfg(windows)` implementation (`RealFs`, `RealRun` over the job-object runner) and fakes (`FakeFs`, `FakeRun`, `FakeNet`). Each security test body (TST-44, TST-45, TST-46, TST-48) is one generic function run unchanged against the fake and the real implementation, and each has a negative control that makes the body fail. A runtime `ModeGate` wraps the ports: it starts read-only, refuses `write_new`, `replace`, `lock_exclusive`, `run` and `get` with `ReadOnly` before the wrapped implementation is reached, lets `read`, `list` and scans through, allows writes only after `allow_writes(&WriteAuthority)`, and `deny_writes()` takes effect for every thread. Capability types with the tree-hash test remain the primary enforcement of AMS-D36; the gate is defence in depth. Closes AMS-Q9.
- Decided by: product owner, 2026-12-16
- Why: P13.1 to P13.4 pass with the fake and with the real ports (8 runs); P13.5 shows a fake or real implementation without the lexical check fails the TST-44 body (a read that climbs out of the root returns `NotFound` or `Io(-1)` instead of the stable `Escape`); P14.1 shows 0 calls reaching the wrapped implementation and an unchanged tree digest in read-only mode over both stacks; P14.2 wrote 35 files from 4 writer threads in 300 ms, called `deny_writes()`, and 0 writes landed in the next 300 ms. [user]
- What breaks if ignored: a body that cannot fail proves nothing, and a fake that accepts what the real filesystem refuses hides escapes; the gate is only as strong as the rule that no raw implementation escapes the composition root, and a write already inside the inner call at the flip is allowed to finish.
- Evidence: P13 and P14 in `docs/spikes/spk-03-platform-primitives/results.md` section "Second pass"; code `spikes/platform-store/crates/platform-primitives/src/ports.rs` and `port_bodies.rs`, tests `p13_ports.rs` and `p14_modegate.rs`. Third pass (2026-12-16, P17, same document, section "Third pass"; code `RealNet` in `ports.rs`, test `tests/p17_net.rs`, `ureq` 3.6.0 with rustls 0.23.49): the same `NetPort` bodies pass unchanged against the fake `ScriptedNet` (19 assertions in `net_contract`) and the real `RealNet` over a 127.0.0.1 listener and the GitHub Releases API (41,783 bytes in 491 ms, then 148 ms). `RealNet` defaults: connect timeout 5 s, total timeout 15 s including redirects, body cap 1 MiB checked against `Content-Length` and then while reading, `https` only, user info refused, at most 3 redirects followed by hand with a scheme and origin check at every hop, a cross-origin redirect refused unless `follow_cross_origin` is set, proxy by `ProxyMode` (`FromEnv` default, `Direct`, `Explicit`). Windows reports a refused loopback connection only after about 2 s, so a connect timeout below 2 s reports `Timeout`. The unauthenticated GitHub API allows 60 requests per hour per address and one run got `Http(403)`, so the update check treats 403 and 429 as "try later". Limits: TLS certificate failures were not exercised (mapped to `Network`), only GET exists, the `https` to `http` downgrade is proven only against a plain-`http` listener on a non-loopback name, and the per-user Windows proxy setting is not read (AMS-Q71); the fake filesystem is case-sensitive while NTFS is not (no body depends on case); `FakeRun` understands only the `echo-args` helper; `RealFs::list` hides only lock files, so a crashed replace can leave a `.ams-tmp-*` file that the caller must clean up.

### AMS-D49: Fixtures verifier, snapshot and temporary-tree test tools, `windows` and `slint` edge exclusivity

- Decision: `cargo xtask fixtures [--root <dir>]` verifies every manifest under `fixtures/clients/` and runs the secret scan over every file; it is also the step `fixtures` of `cargo xtask check`. It fails with a finding code per condition: `matrix-missing`, `dir-unlisted`, `case-dir-missing`, `case-no-files`, `file-missing`, `file-unlisted`, `scenario-missing`, `case-tags-missing`, `case-tag-unknown`, `case-id-duplicate`, `expected-missing`, `expected-field`, `no-positive-case`, `no-failure-case`, `unparseable-unmarked`, `manifest-field`, `manifest-identity`, `manifest-unreadable`, `unknown-row`, `stray-file` and `secret:<rule>` (rules `bearer-header`, `connection-string-url`, `credential-key-value`, `long-token-run`, `private-key`, `real-user-path`, `vendor-token`). The test stack is nextest, `insta` snapshots (a missing snapshot fails the nextest step with exit 100 until accepted; `INSTA_UPDATE=no` in the check) and `assert_fs` trees for verifier tests; UI tests use the Slint testing backend (AMS-D50). The exclusivity of the `windows` crate (only `ams-platform`) and the `slint` crate (only `ams-ui`) is enforced twice: by `cargo xtask layering` and by `cargo-deny` `[bans] deny` entries `windows@0.101.0` with `wrappers = ["ams-platform"]` and `slint` with `wrappers = ["ams-ui"]` (the version suffix keeps the transitive `windows` 0.62.2 out of the ban). Closes AMS-Q59.
- Decided by: product owner, 2026-12-16
- Why: P9 on the real `fixtures/` folder reports `16 manifests, 123 cases, 155 case files, 102 parsed, 171 scanned, 0 findings` (exit 0) with 19 unit tests; P9b shows a clean copy exit 0, five secret-shaped lines give exit 1 with seven rule hits, and a removed manifest, an unlisted case directory, an unlisted file and a file broken but marked valid give `matrix-missing`, `dir-unlisted`, `file-unlisted`, `unparseable-unmarked`; P12 and P13b fail on `ams-domain -> windows`, `ams-store -> windows` and `ams-core -> slint` with the crate pair named and pass after the revert; P10 fails the check with a diff when a stored snapshot is edited; P4 repeat exits 0 on every step in 10.0 s warm. [user]
- What breaks if ignored: a fixture added without a manifest entry, a case with no scenario, or a secret-shaped line passes unnoticed; a domain or core crate gains a `windows` or `slint` dependency with only one control watching.
- Rules fixed by the first run on the real fixtures (32 findings, no real secret among them; the verifier rules changed, the fixtures did not): the scenario vocabulary accepts the assumption ids `ASM-<n>`; instruction fixtures have no `malformed` parse state, so their failure fixtures are marked by a warning finding such as `warning: invalid front matter`, which also counts as the failure mark for an unparseable file; the manifest field `secret_policy` is free text and the key of a placeholder reference (`${AMS_FAKE_TOKEN_A:-fake-default}`) is not a credential carrier, so the key-value rule skips both; a byte-order mark is stripped before parsing.
- Evidence: P4, P9 to P13b in `docs/spikes/spk-02-toolchain-workspace/README.md` sections 11 to 13; code `xtask/src/fixtures.rs`, `xtask/src/secrets.rs` and `scripts/fixtures-fault-demo.ps1` in `spikes/toolchain-skeleton/`. Limits: the required scenario table (by artefact and client) is written from the scenario list of the pack and the SPK-7 coverage statement, so a scenario added to the pack needs an edit in `required_tags`; `TST-37` to `TST-39` are accepted as tags but not required per row; `TST-11` is a property of the manifest `surfaces`; the generated link fixtures of `TST-40` do not exist yet and are not checked; the verifier checks that expected outputs exist and are well formed, not that adapter output equals them; the secret scan is heuristic, so zero hits is evidence and not proof. Not run: a debug Slint window with the `/STACK` argument.

### AMS-D50: UI proofs run headless on the Slint testing backend

- Decision: UI proofs (keyboard walks, focus checks, sheet traps, accessibility-tree reads, layout checks, diff scroll, screenshots) run headless with `cargo test` on `i-slint-backend-testing` 1.19.1 using the software renderer (`TestingBackend` with `renderer_name: "software"`), `WindowEvent` key events, `ElementHandle` reads and `Window::take_snapshot`. Tests and render scripts never drive real operating-system input and never create, show or focus a window or bring one to the front. The render script installs the testing backend before any window exists.
- Decided by: product owner, 2026-12-16
- Why: tests can run while the developer works, and CI has no desktop. [user]
- What breaks if ignored: a test that sends keys or takes the foreground steals the developer's input and cannot run on a machine with no desktop.
- Rejected: the first-pass method of keys sent with `SendKeys` to a shown gallery window and focus read through UI Automation (the window appeared for a moment, 252 renders took 320 s, and it cannot run in CI). [user]
- Evidence: `docs/spikes/spk-10-slint-design/results.md` second pass item 1: 26 tests, 0 failed, about 12 s of test time; keyboard walk 22 of 22 steps; 12 of 12 focus-return cases; 61 renders in about 8 s; `docs/spikes/spk-01-slint-foundation/headless.md` and `docs/spikes/spk-09-secrets-logging/slint-a11y.md`. The headless run exposed two defects that are fixed (the apply sheet kept its acknowledgements from the previous opening; the raw diff pane has no tab stop, AMS-Q67). Limits that stay outside headless: the UI Automation properties AccessKit computes (landmark type, heading level, dialog flag, inherited live setting) and Narrator and NVDA speech need a Windows UI Automation client on a real window; GPU frame pacing and working set need the real renderer (first-pass numbers stand: median 16.4 ms, p95 19.6 ms, 135 to 150 MB); display scale other than 1.0 panics the testing-backend snapshot (AMS-Q68); contrast themes and the animation setting are system settings. Layout numbers depend on the installed fonts (the reference host has Segoe UI Variable and Cascadia Mono). The testing backend lists only items inside the viewport, so tests that read a whole page use a tall window (1,700 to 3,200 logical px); TST-56 then scans 31,807 strings over 231 trees.

### AMS-D51: The app gates skills packages before and after the runner

- Decision: AMS gates every skills package itself, on the source folder before the runner call and on the staged result after it, because the runner is not a security boundary. The gate: blocks path traversal in names, absolute and drive-letter names and Windows reserved device names (`con`, `prn`, `aux`, `nul`, `com1` to `com9`, `lpt1` to `lpt9`), and a name that sanitizes to a fallback; blocks link entries (junctions, directory symlinks and any reparse point that is not AMS's own, scanned in source and staged result); caps total size, per-file size and file count; refuses a name collision inside the source and against the installed set (shared root and every client root), including a pair that differs only by case; keys everything by the folder name the runner created (one path segment under the skills root) and keeps raw names (the JSON `name`, the lock key) out of the UI; flags executable files, `hooks` and `scripts` keys, `allowed-tools` shell patterns and command lines in the body for review; treats "installed but untracked" (exit 1 while the JSON says `installed`) as a failed mutation and rolls the staging back. `update` is a GitHub-source operation only; for local and git sources AMS treats update as add-again of the stored source, an explicit user action with a diff preview of the staged result against the installed folder and a warning when the installed folder was edited locally. A remote source (GitHub, git URL, well-known, archive) has no readable source folder before the runner, so the same structural checks run on each staged skill folder before anything is promoted to the real roots, and a lock entry is required per source kind (a plain git URL writes none in 1.11.0). Cap values: AMS-D58; script hooks: AMS-D59; private sources: AMS-D61; archive and well-known sources: AMS-D62.
- Decided by: product owner, 2026-12-16
- Why: the runner blocks only link entries and overwrites silently (SPK-8 item 6): a name with five parent-directory segments installed at `.agents/skills/pwned-traversal` with the raw name as lock key; a second source with an installed name replaced the body with exit 0 and no code; `Twin` after `twin` made one folder and two lock keys; a 512 MiB file was copied in full (536,871,527 staged bytes); 20,000 files were copied and the lock write failed with `EMFILE` (exit 1, JSON still `installed`); the `SKILLS_SYMLINK_OUTSIDE_SKILL` code is a warning on a successful install; package scripts, `hooks` and `curl | sh` lines were copied verbatim and never executed. `update` of a local git source changed nothing and a GitHub-sourced update replaced a locally edited `SKILL.md` without a prompt or backup (item 5). [user]
- What breaks if ignored: a hostile or merely careless package overwrites an installed skill, fills the disk, or leaves an installed-but-untracked folder; a raw name reaches the UI or a path.
- Evidence: SPK-8 `results.md` items 5 and 6 and section 8 in `docs/spikes/spk-08-skills-runner/`; the decoy folder outside staging was unchanged and no `pwned` entry appeared in `%TEMP%`. Third pass (2026-12-16, `results.md` section 1, code `spikes/skills-runner/src/gate.rs`): the gate is code with 24 gate tests plus 8 tests that run the real runner; the six malicious cases are blocked and a benign package passes with no finding; no raw name appears in any UI string. `--prune` and `--discover` were not run.

### AMS-D52: Kilo and Copilot read skills from the shared agents folder and are shown as its readers

- Decision: Kilo, GitHub Copilot and the other shared-root readers (Codex, Gemini CLI, Cursor, Amp, OpenCode and the rest of the 24 agents the runner classifies that way) read skills from the shared `%USERPROFILE%\.agents\skills` folder. AMS shows them as readers of that folder in one shared target whose confirmation text names every reader, and not as targets of their own. Clients with their own roots (Kiro `%USERPROFILE%\.kiro\skills`, Claude `%USERPROFILE%\.claude\skills`, Antigravity `%USERPROFILE%\.gemini\config\skills`) get their own plan line. AMS does not use the runner's agent list as its client list: it runs the runner with one shared-root reader to produce the canonical copy and builds its own per-client plan from the SPK-7 facts and the adapter contract. A skill visible to Kilo only is written by AMS to `%USERPROFILE%\.kilo\skills\<name>` through the atomic-write layer from the staged copy. A contract test re-runs the target table on every runner pin change.
- Decided by: product owner, 2026-12-16
- Why: in `skills` 1.11.0 `getAgentBaseDir` returns the canonical folder for every agent whose `skillsDir` is `.agents/skills` (24 of 79 agents; only `antigravity` and `antigravity-cli` opt out), so the `globalSkillsDir` values `.kilo/skills` and `.copilot/skills` are dead data on a global install; `add -g --agent <id>` with every agent home pre-created wrote `.agents\skills\demo-skill` for `kilo`, `github-copilot`, `codex`, `gemini-cli` and `cursor`, `.kiro\skills` for `kiro-cli`, `.claude\skills` for `claude-code` and `.gemini\config\skills` for `antigravity`; Copilot CLI documents both `~/.copilot/skills` and `~/.agents/skills`, and the Kilo documentation (read 2026-12-15) says it discovers `~/.agents/skills/<name>/SKILL.md` by default. [user]
- What breaks if ignored: a "Kilo only" or "Copilot only" request is not expressible through the runner, and an uninstall from the shared folder silently affects every reader.
- Evidence: SPK-8 `results.md` item 3 in `docs/spikes/spk-08-skills-runner/`; the reader set changes between runner releases (`globalReadsCanonical` was added for two agents in this version).

### AMS-D53: Gateway output parsing, redaction and cancel

- Decision: typed results behind the gateway trait: JSON for `add` and `ls` and for the search endpoint `https://skills.sh/api/search?q=` (requires the `skills` array and the five fields `id`, `source`, `skill_id`, `name` and `installs`, ignores extra keys, a missing key is a contract error); guarded text parsers for `find`, `check`, `update`, `remove` and `use` that read redacted text, strip ANSI and cursor codes, tolerate the ASCII glyph fallback and return a contract error when an anchor line is missing (updates listed with exit 0 is a contract error); the error code read from stderr; a filesystem check after every mutation because exit code, JSON status and filesystem can disagree. Runner messages are redacted before they leave the gateway: roots are registered with a token in every spelling a Windows path takes (as printed, canonical, 8.3 short form, forward slashes, JSON-escaped double backslashes, case-insensitive), then a generic pass replaces any remaining drive path, UNC path or user-name path segment; `Gateway::skills*` is the only way to run the CLI and returns redacted text only. Cancel sets a flag polled every 5 ms and calls `TerminateJobObject` on the job holding Node and its git children; nothing is read from staging until the process ended with exit 0 and the filesystem check passed; the UI shows "cancelled" at once and wipes the staging in the background. A contract test runs the captured outputs against the pinned CLI on every pin change. Closes AMS-Q37.
- Decided by: product owner, 2026-12-16
- Why: 21 captured outputs of real runs parse in 14 integration tests and 7 unit tests (`cargo test --release`); 13 strings from 6 runs plus one AMS-side error string have 0 leaks over 13 substitutions while the raw text of one run held 4 leak kinds; the cancel request returned in 24 to 82 ms over three runs with 0 processes left and an empty staging home; the lock file never appeared. [user]
- What breaks if ignored: the UI depends on CLI text and breaks on a runner update; a message shows the user's profile path or a sentinel user name.
- Evidence: SPK-8 `results.md` items 1, 2, 4 and 7 in `docs/spikes/spk-08-skills-runner/`; code `spikes/skills-runner/` (`src/runner.rs`, `src/redact.rs`, `src/parsers.rs`, `captures/`). Limits: each parser matches one pinned version; the cancel was measured on a clone of one large public repository only, not during the copy step; the partial clone was 119 to 132 MB on disk after the kill and wiping took 67 to 1,222 ms. AMS-Q39 keeps archive, well-known and private-repository sources.

### AMS-D54: Snapshot index rows carry an ordinal column

- Decision: `snapshot_entry` rows carry an integer `ordinal` column (creation order) and restore reads and verifies entries ordered by it; the entry key text is opaque and is never an ordering source.
- Decided by: product owner, 2026-12-16
- Why: ordering by key text broke above 9,999 entries: keys `e0001`, `e0002` and so on gain digits from the 10,000th entry (`e10000`, `e100000`), text order differs from creation order, and the verified restore of a 100,000-file snapshot failed with `IndexMismatch` (the 54-file restore of H7 could not show it). The proof code was fixed with `ORDER BY CAST(substr(entry_key, 2) AS INTEGER)`; after it the restore of all 100,000 files passed with every hash equal (281.0 s). [user]
- What breaks if ignored: a restore of a large snapshot fails verification or restores in a different order than the manifest.
- Rejected: fixed-width keys wide enough for the entry limit (the second option named in the SPK-4 finding; the ordinal column does not depend on a width choice). [agent]
- Evidence: SPK-4 H8 in `docs/spikes/spk-04-metadata-store/results.md`; test `tests/h8_100k.rs`; fix in `snapshot.rs`.

### AMS-D55: Landmark types deferred; the page behind a sheet is disabled

- Decision: landmark types are deferred until the Slint Windows accessibility adapter supports them; until then the shell uses named groups, the Skip link and heading focus on each route change. While a sheet is open, the page behind it is disabled: every interactive part (buttons, navigation items, breadcrumb crumbs, grid cells, segmented options, cards, list rows, check boxes, switches, combo boxes, line and text inputs) reports itself disabled and is not a focus stop. The invoker takes focus again when the sheet closes, with a 60 ms fallback timer that focuses the main region when no invoker took it. Re-test both on every Slint minor release.
- Decided by: product owner, 2026-12-16
- Why: Slint 1.19.1 maps `banner`, `navigation`, `main` and `region` to the AccessKit roles Banner, Navigation, Main and Region and the headless tree holds all five landmark elements with those roles and labels, but `accesskit_windows` 0.35.3 maps them to the UI Automation Group control type and contains no landmark-type code, so UI Automation clients see a named group (`LandmarkType` 0 on all 161 elements). Slint builds each accessibility node from the element's own properties only (disabled from `accessible-enabled`, hidden from the element's own visibility, no modal or inert flag, no `Dialog` role), so the page subtree cannot be hidden without hiding it on screen. [user]
- What breaks if ignored: waiting on landmarks blocks the design; hiding the page by removing its interactive parts removes the evidence the sheet is meant to keep visible.
- Rejected: removing the page's interactive parts while `Nav.modal` is true (also removes the evidence the sheet shows); `PopupWindow` for the sheet (upstream issue 15057, AMS-Q58). [agent]
- Evidence: SPK-10 `results.md` second pass item 3 and SPK-9 `slint-a11y.md`: 0 controls outside the four sheets (apply, restore, confirm, About) report enabled and 19 to 28 stay in the tree as disabled; focus returns to the invoker in 12 of 12 cases (6 invokers by Escape and Cancel or Close) and a sheet open from the start returns to "Page content". A screen reader's review cursor can still read the disabled page controls as unavailable; whether Narrator or NVDA announces the disabled state or the reason is unverified. Upstream issues: 15291 (landmarks).

### AMS-D56: Markdown preview is a transform to the Slint styled-text subset

- Decision: a skill or instruction preview runs `pulldown-cmark` 0.13.6 events through a transform to a safe subset, then `StyledText::from_markdown`: heading to a bold paragraph; fenced or indented code to non-breaking-space-indented plain lines joined by hard breaks, characters escaped; table rows to plain rows with escaped bars; block quote, image and HTML block to escaped text; horizontal rule to a line of dash characters; link kept as `[text](url)` with `)` and spaces percent-encoded in the target; soft break to a space. A leading YAML front matter block is stripped before the transform and shown as key and value lines, and a byte-order mark is removed. The styled text sits in a labelled element because `StyledText` has an empty accessible name. Link targets pass an allowlist before anything is opened. Above about 200 KB the styled text is built off the UI thread or in chunks. Closes AMS-Q25.
- Decided by: product owner, 2026-12-16
- Why: `StyledText::from_markdown` of Slint 1.19.1 rejects headings, fenced code, block quotes, horizontal rules, images and HTML blocks with one message line per occurrence, so one heading fails the whole document and the front matter reads as a rule plus text; all four fixture skill files tried (93 to 216 bytes: Kilo valid, Kilo shell-placeholder, Copilot VS Code user-invocable flags, Kiro BOM-prefixed) are rejected as they are and accepted after the transform; a generated 205,296-byte file with headings, nested lists, tables, fences, quotes, rules and links fails raw with 1,580 messages in 5 kinds, the transform takes 5 to 9 ms to 204,522 bytes, `from_markdown` on the result takes 4 to 9 ms and is accepted, the first software render of the whole text in a 720 x 480 `ScrollView` takes 73 to 234 ms and a wheel notch with a render has a median of 3 to 5 ms. [user]
- What breaks if ignored: a skill file with one heading shows no preview; raw Markdown with HTML or images reaches the element unfiltered.
- Evidence: `docs/spikes/spk-01-slint-foundation/headless.md` (P1.7, `tests/spk1_markdown_tr.rs`). Limits: the fixture files contain no headings, tables or fences, so the four-file proof exercised the front matter and bold only and the generated file carries the unsupported blocks; the GPU renderers and a preview with images were not measured; the link allowlist is not built. `@tr()` compiles in a build and returns the source strings with no catalogue (AMS-Q27 stays open).

### AMS-D57: Lesson: first-pass facts the second pass disproved

- Believed: (1) Slint `Text` has no line-height property, so text spacing (proof 7.4) could not be tested until tokens existed. Disproved: Slint 1.19.1 `Text` has `letter-spacing` and `line-height-factor` and has no word-spacing property; tokens `letter`, `line-factor` and `space-scale` were added and proof 7.4 ran and failed (AMS-Q65). (2) A case-sensitive directory flag needs elevation (the documentation says so), so the proof was written to stop if the host refused. Disproved: `fsutil file setCaseSensitiveInfo <empty dir> enable` and `SetFileInformationByHandle(FileCaseSensitiveInfo)` both succeeded with a standard token on an empty directory the user owns (SPK-3 P16.2); the rule stays "ask the directory". (3) The 100,000-file snapshot is an extrapolation of about 598 s and 1.0 GiB. Disproved: measured 236 to 340 s, 1.00 GiB, verified restore 281 s, the per-file cost was 0.39 to 0.57 times that of the 10,000-file run, and the size held; only the 100,000-file run found the ordering defect of AMS-D54. (4) The runtime `ModeGate` is not built (AMS-D36). Disproved as a scope limit: it was built and proved as defence in depth (AMS-D48). (5) The Kilo and Copilot runner targets produced no files for an unknown reason. Disproved: the runner treats the shared agents folder as their root (AMS-D52).
- Why it looked reasonable: each rested on documentation or a first-pass reading (the runner's documentation table lists `~/.kilo/skills/` and `~/.copilot/skills/`; the first pass had no spacing tokens to raise and had run only 10,000 files). [agent]
- Evidence: SPK-10 `results.md` item 4, SPK-3 `results.md` P16.2, SPK-4 `results.md` H8, SPK-8 `results.md` item 3.
### AMS-D58: Skills package caps

- Decision: a skills package is blocked above 160 MiB total, 8 MiB per file, 7,000 files or directory depth 12; a package above 2 MiB or 300 files needs an explicit confirmation in the apply review. The refusal and confirmation texts show the cap. Closes AMS-Q69.
- Decided: 2026-12-16, product decision.
- Why: a survey of 22 real public skills from 13 sources (the most installed of 965 distinct skills found with 12 search queries) measured total bytes p50 33,550, p90 491,104, p99 36,729,159 (the maximum at n=22); files p50 7, p90 75, p99 1,631; largest file p50 8,055, p90 44,929, p99 1,026,602; depth p50 2, maximum 6. The block caps are p99 x 4 (146,916,636 bytes, 6,524 files, 4,106,408 bytes rounded up to 8 MiB for documents and images) and twice the maximum depth; they stay far below the runner's failure points (a 512 MiB file copied in full, a lock write failure at 20,000 files). The confirmation thresholds are p90 x 4 (1,964,416 bytes rounded to 2 MiB; 300 files) and flag 1 skill of 22. One skill (4.5 percent) holds 99.6 percent of the bytes and 1,631 of 2,153 files, so the sample is two-tier on purpose. [user]
- What breaks if ignored: a package of hundreds of MiB or tens of thousands of files is copied without a limit and leaves an untracked install.
- Evidence: SPK-8 `results.md` section 2 (third pass) in `docs/spikes/spk-08-skills-runner/`; values in `Caps::PROPOSED` in `spikes/skills-runner/src/gate.rs`. Limits: the sample is the most installed set, not a random sample of the registry, and more samples would move p99; the runner's own archive limits are tighter and apply first (AMS-D62). The survey ran once and install counts change daily.

### AMS-D59: A skill script hook is shown and confirmed, never blocked and never run

- Decision: a package with a script hook (a `hooks` or `scripts` key in the `SKILL.md` front matter) is not blocked. The apply review shows the hook file and its content and needs a separate explicit confirmation for the hook, besides the confirmation of the operation. The hook is never run by the app. Executable files, `allowed-tools` shell patterns and command lines in the body stay flags for review (AMS-D51).
- Decided: 2026-12-16, product decision.
- Why: 1 of the 22 surveyed skills has a `hooks` entry that runs a gate script (a front-end design skill with 904,653 installs), so blocking would cut real use; installing it without showing the hook would break the rule that no mutation is silent (FR-MKT-6) and that no skill script runs because a package was previewed or installed (FR-MKT-13). The gate flagged 6 of 22 skills (27 percent) with caps off, so the review must let the user continue past a flag. [user]
- What breaks if ignored: blocking makes popular skills uninstallable through AMS; a silent install lets a hook arrive unreviewed.
- Rejected: block every package that declares a hook (the gate's first behaviour in the third pass: code `ScriptHook` blocked); it cuts real use. [user]
- Evidence: SPK-8 `results.md` sections 1 (finding 3) and 2 in `docs/spikes/spk-08-skills-runner/`. The code in `spikes/skills-runner/src/gate.rs` still blocks `ScriptHook`; moving it to a confirmed flag is Phase 4 work. The runner never executes package content (S3-5 in the second pass).

### AMS-D60: The pinned runner contract test is a `cargo test` and a step of the product check

- Decision: the contract test of the pinned runner (`skills` 1.11.0) runs with `cargo test --release` in the skills workspace now (`spikes/skills-runner/`) and joins `cargo xtask check` in the product workspace; it also runs on every pin change.
- Decided: 2026-12-16, product decision.
- Why: `tests/contract.rs` (4 tests, offline, 1.5 s) pins the version (package and `--version` print exactly `1.11.0`), the key sets of `add --json` and `ls -g --json`, the lock file keys and version 3, the staging layout, the exit codes and error codes, the agent-to-folder table of AMS-D52 and two text anchors; a copy of the runner whose package version was edited to `1.12.0` failed it with `package version drifted`. The 21-capture parser tests of AMS-D53 are the second half and run in the same `cargo test`. [user]
- What breaks if ignored: a runner update changes an output shape or a target folder and the UI breaks without a failing test.
- Evidence: SPK-8 `results.md` section 3 (third pass). The check stack of `spikes/toolchain-skeleton/` can call it as `cargo test --release --manifest-path spikes/skills-runner/Cargo.toml --test contract --test captures`; the call is a step `skills-runner` of `cargo xtask check` in the skeleton and a subcommand `cargo xtask skills` since the fourth pass (SPK-8 `results.md`, fourth pass item 4): `check --fast` passes in 20 s warm, and with the runner folder edited to 1.12.0 the step fails with `package version drifted` and `check` exits 1; the same step runs 14 + 14 + 4 + 23 + 8 + 5 tests.

### AMS-D61: Private repository sources: no credential in a URL or on the command line

- Decision: AMS never passes a credential on the command line, in a source URL or in the runner environment, and never stores one. A source URL with user info (`scheme://user:password@host`) is rejected by the add dialog, and user info is stripped from any URL before it is displayed, logged or stored (replaced by `<credentials>`). A known secret value in runner output is replaced by `<secret>`. A private repository over HTTPS is served by a git credential helper the user configured, which holds the credential; AMS runs git with `GIT_TERMINAL_PROMPT=0` and treats `SKILLS_GIT_AUTH_FAILED` as "not found or not authorized", because the same code covers missing, wrong and absent credentials. Closes AMS-Q39 together with AMS-D62.
- Decided: 2026-12-16, product decision.
- Why: on a local HTTPS repository behind basic authentication with a synthetic user and password (5 cases, 1.11.0, `--copy --agent codex`): without credentials the add fails with `SKILLS_GIT_AUTH_FAILED` in 365 to 404 ms and installs nothing; with a credential in the URL it installs (594 to 596 ms) but the raw JSON `source` field holds `http://<user>:<password>@...`, and a wrong password in the URL appears in 4 places of the raw output (JSON `error`, two stderr lines); with a `store` credential helper in the staged `.gitconfig` and a plain URL it installs (682 to 688 ms) and the raw output holds no credential; a wrong password through the helper fails and leaks nothing. After redaction (the `url_userinfo` pass) 0 occurrences of the user or password remained in any case, and none in the lock file or the server log (which records only `none`, `bad` and `ok`). A password in the process arguments is visible to other processes of the same user (not measured). [user]
- What breaks if ignored: the runner echoes a URL credential into its error text and JSON `source`, so a credential reaches the UI, a log or a diagnostics export.
- Evidence: SPK-8 `results.md` section 4 (third pass) in `docs/spikes/spk-08-skills-runner/`; code `spikes/skills-runner/` (`tools/authgit.mjs`, `src/redact.rs` `url_userinfo` and `add_secret`, `src/bin/gt08b.rs private`). Limits: in 1.11.0 a plain git URL install writes no lock file (a lock is required per source kind, AMS-D51). The system `credential.helper` of the reference host is `manager` (Git Credential Manager) and can open a window; the staged runs set `GIT_CONFIG_NOSYSTEM=1` and `GCM_INTERACTIVE=never`, so until the Git Credential Manager sign-in path is run, a private repository that only the user's own helper can serve fails with `SKILLS_GIT_AUTH_FAILED`. Not covered: SSH sources and keys, a token header (`http.extraHeader`), GitHub private repositories (no real credential was used), archive credentials. Deferred by AMS-D101: private-repository and SSH sources are not offered in Phase 4, and the add dialog refuses a source URL that names a user.

### AMS-D62: Archive and well-known sources: what the runner accepts and what the gate adds

- Decision: AMS passes archive and well-known sources to the runner only inside staging and gates the staged candidate before promotion (AMS-D51). The gate adds what `skills` 1.11.0 does not do: it blocks reserved device names written as files inside a staged skill folder, flags hooks, scripts, command lines and executables in an archive skill, and applies the caps of AMS-D58. AMS sets `SKILLS_DOWNLOAD_MAX_BYTES`, `SKILLS_EXTRACT_MAX_BYTES` and `SKILLS_EXTRACT_MAX_FILES` in the child environment from its own caps for `download` sources. A failed archive or well-known install is reported as "the source could not be installed" with no retry using other flags. A source URL is accepted over `https` by default; `http` and a host that resolves to a private address need an explicit confirmation. Closes AMS-Q39 together with AMS-D61.
- Decided: 2026-12-16, product decision.
- Why: what 1.11.0 accepts (source read, then local runs): a `github.com` URL with an `archive/`, `raw/` or `releases/download/` path, `raw.githubusercontent.com`, `codeload.github.com`, `objects.githubusercontent.com` and `gitlab.com` `-/archive/` or `-/raw/` URLs are `download` sources (limits: download 10 MiB, extracted 25 MiB, 1,000 files, overridable by the three environment variables; a real GitHub archive URL installed 1 skill in 1.8 to 2.8 s with lock `sourceType` `download`); any other `http(s)` URL or a bare domain is `well-known` (index `/.well-known/agent-skills/index.json` or `/.well-known/skills/index.json`, schema 0.2.0 or the unversioned `files` list, `sha256:` digest, index 1 MiB, archive 50 MiB unpacked and 1,000 files, fixed; `--json` refused by the CLI); zip (including zip64) and tar.gz are detected by content. 14 local scenarios: a zip or tar.gz with a `..` entry, a backslash `..` entry, a drive-letter entry, 1,100 entries, a symlink entry or a 60 MiB expansion installed nothing and wrote nothing outside the staging root (0 `evil-*` files, 0 in the system temp folder); a wrong digest gave `SKILLS_WELLKNOWN_DIGEST_MISMATCH` after one retry; files named `CON` and `nul.txt` were written inside the skill folder with exit 0 and a lock entry; a skill with a `hooks` key, a `curl | sh` line and `scripts/run.ps1` installed unchanged with exit 0. A rejected archive on the well-known path reports `SKILLS_DOWNLOAD_HTTP_ERROR` (HTTP 404), so a traversal archive cannot be told from a missing one. A direct `downloadSource` call returns `SKILLS_ARCHIVE_UNSAFE_PATH` and `SKILLS_ARCHIVE_TOO_MANY_FILES` and drops a tar symlink entry silently. A user-typed URL is fetched from wherever it points, including loopback and private addresses. [user]
- What breaks if ignored: a device-named file is promoted to a real skills root; a hook or script arrives unreviewed; a hostile URL reaches a private network address.
- Evidence: SPK-8 `results.md` section 5 (third pass) in `docs/spikes/spk-08-skills-runner/`; code `spikes/skills-runner/tools/archsrv.mjs`, `tools/dlprobe.mjs`, `src/bin/gt08b.rs archive` and `real-archive`. Limits: Notion sources, `update --prune` and `--discover` were not run; the `https` default and the `http` and private-address confirmation are rules from the findings and are not yet tested in code.

### AMS-D63: Phase 0 exits with the virtual-machine proofs deferred

- Decision: the proofs marked `deferred` in the blocked-by-host table of the roadmap (the 8 rows that need a virtual machine) are accepted as open for Phase 0 exit. They move to the Phase 5 gates GT-09 and GT-10, keep their unblock steps, and are re-opened if the renderer fallback (AMS-Q60) or the text size and display scale results (AMS-Q66, AMS-Q68) could change the design. Closes AMS-Q70.
- Decided: 2026-12-16, product decision.
- Why: no deferred row can change the storage or transaction model; the reference host has no hypervisor enabled (no Hyper-V management service, no Windows Sandbox, no third-party hypervisor), enabling one needs administrator rights and a reboot, and free disk is 22.7 GB on the system drive and 4.7 GB on the data drive, below what a Windows 11 VM needs (about 40 GB plus a 6 GB image). [user]
- What breaks if ignored: Phase 0 waits on hardware and setup that do not change the core design.
- Rejected: requiring every deferred row before Phase 0 exits (needs a hypervisor, administrator rights, a reboot and about 46 GB of free disk). [user]
- Evidence: the blocked-by-host table and its `deferred` state in `agentmindstudio.roadmap.md`. Limits: this decision does not cover GT-07, which still needed AMS-Q65 and AMS-Q66 when it was written (both closed by AMS-D66). The standard-user symlink row of SPK-8 (a session without Developer Mode, which the reference host has on) is a deferred row under the same rule.

### AMS-D64: Per-screen design review of the Patchbay proposals

- Decision: the per-screen proposal table in `docs/spikes/spk-10-slint-design/results.md` (second pass, item 7) is accepted as written, for all 11 routes and the four groups below it. Keep: Overview, Coverage, Compare (its one Discuss is closed by AMS-D65), Plan, Activity, Raw Config, Instructions, the apply review sheet, the restore, confirm and About sheets, and the page states. Revise: Clients (the owner chip "you" draws as a large circle; the layer cards carry empty space), Inventory (the tree pane needs a wider minimum so first-column labels do not collapse to "..."), Skills (the Discover, Installed, Initialize control stretches across the page; the list cards cut the warning text), Settings (Mode, Theme and Add a folder keep their natural width), and, shared by all screens, the breadcrumb (it covers only six routes, so Coverage, Skills, Activity and Settings show "Overview") and text spacing at the WCAG values. Every Revise and Discuss item is a named task (DR-1 to DR-8) in the phase that builds the screen; the list is in the roadmap (Phases 1, 2 and 4) and the verdict per screen is in section 8 of the use guide. The two tasks that depend on open questions (DR-5 on AMS-Q65, DR-6 on AMS-Q66) wait for them and are not decided work.
- Decided: 2026-12-17, product decision.
- Why: the proposals follow the proof results: the observed defects of proof 2, the keyboard walk of proof 3, the text spacing failure of proof 7.4 and the second pass fixes of items 2 and 3 in `results.md`. [user]
- What breaks if ignored: GT-07 keeps waiting on a review, and production screens are built from sketches with known layout defects.
- Evidence: `docs/spikes/spk-10-slint-design/results.md`, second pass item 7 (table) and items 2 to 4 (defects and fixes). Limits: the review accepts the proposals, not the open accessibility questions; AMS-Q65, AMS-Q66 and the screen-reader proofs stay open at GT-07. Update: AMS-Q65 and AMS-Q66 are closed by AMS-D66, and DR-5 and DR-6 no longer wait.

### AMS-D65: The raw diff pane is a focusable, keyboard-scrollable region

- Decision: the raw diff pane of the Compare screen is one focusable region with a single tab stop and no focus trap (Tab and Shift+Tab leave it). When focused, Up and Down scroll by one line, Page Up and Page Down by one viewport, Home goes to the first line and End to the last line. In the side-by-side layout the two panes stay in sync, so a key on either pane moves both. A visible focus ring (the focus token) shows when the pane has focus, and its accessible name says it is a scrollable diff. Closes AMS-Q67.
- Decided: 2026-12-17, product decision.
- Why: A11Y-1 needs the raw view operable by keyboard; the first pass keyboard walk (step 10) found no tab stop on the raw diff, so a keyboard user could not scroll it (no trap, but no keyboard scrolling). Rows are virtualised and the pane's UIA subtree stays at 44 elements, so a focusable pane adds one element. [user]
- What breaks if ignored: a keyboard-only user cannot read a raw diff longer than the pane, and A11Y-1 fails for the Compare screen.
- Evidence: confirmed by RK1 to RK7 and keyboard-walk step S23 in the design studio (`spikes/design-studio/`, `cargo test` 34 of 34), reported in `docs/spikes/spk-10-slint-design/results.md`, section "Raw diff keyboard scroll" (commits b9958bc and 87cf442). Up, Down, Page Up, Page Down, Home and End scroll one shared offset, so both side-by-side panes stay in sync; Tab and Shift+Tab leave the pane (no trap); the focus ring uses the focus token; the accessible label is "Raw diff, N lines". 5,000 lines over 550 key presses: layout median 2.76 ms, p95 4.59 ms; with a software render 14.51 ms and 18.74 ms. Limits: a screen reader read is blocked by the host (the deferred VM rows, AMS-D63); raw diffs inside sheets stay non-focusable on purpose.
### AMS-D66: Text spacing and the largest text size

- Decision: text spacing is met by wrapping and growing. Table cells, chips and the banner wrap and grow with the line height, so the WCAG 1.4.12 values for letter spacing (0.12 em), line height (1.5) and paragraph spacing (2 em) cause no clipping, elision or overlap. Word spacing is a toolkit limit of Slint 1.19.1 (`Text` has no word-spacing property); it is documented and not tested. Text scale 2.25 is the largest supported text size: the banner becomes two rows, list rows wrap and grow, two-column pages become one column, the Coverage matrix reflows to its list at large text or letter spacing, and Compare scrolls sideways. DR-5 and DR-6 no longer wait on questions: they are done in the design studio and still to build in the product screens of their phase. Closes AMS-Q65, AMS-Q66.
- Decided: 2026-12-17, product decision.
- Why: the collisions came from fixed widths and heights, which are design choices. Headless box-collision counts over nine routes went from 137 to 0 (WCAG spacing), 106 to 0 (text size 1.5) and 108 to 0 (text size 2.25), and 36 headless tests pass. [user]
- What breaks if ignored: at large text or increased spacing, cells elide to "Pres...", chips and the banner clip, list rows overlap and Compare is wider than the window, so A11Y-7 fails.
- Rejected: accepting the failure as a documented limitation for all four spacing properties, because the redesign removed the collisions for the three testable ones. [user]
- Evidence: `docs/spikes/spk-10-slint-design/results.md`, section "Text spacing and size fixes" (commits 332ba77, dfea3f6, 691299b), `tokens.md` and `components.md`; code `spikes/design-studio/ui/` (`tokens.slint`: `kl` = max(1, `line-factor`), `kh` = `k` x `kl`, `text-load`, `banner-two-rows` and `stack-columns` at `text-load` >= 1.25) and `tests/text_spacing.rs` (`text_spacing_wcag_1_4_12` and `text_size_225_percent` gate on 0; `line_height_alone_keeps_the_matrix`: 72 px cell = 48 x 1.5; `compare_scrolls_sideways_at_large_text`). Limits: boxes are accessible elements, so a clipped glyph inside an element is seen only through the shots, which were read for each affected route; the real Windows text-size setting and real-display scales stay deferred (AMS-D63, AMS-Q68); word spacing cannot be tested in 1.19.1.

### AMS-D67: Clipboard copy: redacted text only, privacy formats, sequence-checked auto-clear, retry on contention

- Decision: every AMS copy builds its string only from `RedactedText` and writes it with `arboard` 3.7.0 `set()` and the three Windows privacy options: exclude from monitor processing (`ExcludeClipboardContentFromMonitorProcessing`), not in clipboard history (`CanIncludeInClipboardHistory`), not uploaded to the cloud clipboard (`CanUploadToCloudClipboard`). Auto-clear is optional (timeout configurable, 30 s proposed, off for non-sensitive copies): the sequence number from `GetClipboardSequenceNumber` is recorded right after the copy and the clipboard is cleared at the timeout only while the number still equals it (equality, never "+1", because one copy raises it by several steps). When another process holds the clipboard, the copy retries every 10 ms for up to 3 s off the UI thread, then shows a non-blocking "clipboard busy, try again" message. The product saves and restores nothing of the user's clipboard. Whether Windows clipboard history skips an item that carries the history format is unconfirmed (it needs a UI check) and is deferred to GT-09.
- Decided: 2026-12-17, product decision.
- Why: P2 read back a sentinel copy with the sentinel absent and `[REDACTED]` present; P3 wrote all three formats (4-byte DWORD 0 each) and history is enabled on the reference host (`EnableClipboardHistory` = 1); P4a cleared an untouched clipboard and P4b left a later user copy intact (sequence 24 after AMS's copy, 29 after the user's); P5 with a second-process holder showed `arboard` gives up after about 27 ms, and a 10 ms retry loop succeeded after 281 ms (300 ms holder) and 2,479 ms (2,500 ms holder). [user]
- What breaks if ignored: a secret value reaches Windows clipboard history or the cloud clipboard; the auto-clear erases something the user copied later; a brief contention shows a copy failure.
- Evidence: `docs/spikes/spk-09-secrets-logging/clipboard.md` (commits 166d534, 2b20f9a); code `spikes/clipboard-probe/` (`arboard` 3.7.0 and `windows-sys` 0.101.0 pinned, no window; the holder is a second process with an invisible message-only window). Lesson: two `OpenClipboard(NULL)` callers in one process do not exclude each other, so a one-process holder tests nothing; contention is tested with a second process that owns an owner window. Limits: the redactor in the probe is a stand-in for the AMS policy; the effect on clipboard history is unconfirmed. Does not close AMS-Q26 (file dialogs, open in explorer, notifications are not run).

### AMS-D68: Skills runner update flags, Notion sources and link fallback: what the gate does

- Decision: the app gate treats the runner's behaviour found in the fourth pass as follows. (1) `update --discover` installs every new skill found in a tracked git source with no selection step (8 skills and 590 files from one run, also into client folders the original add did not use), so the gate lists the new folders and lock keys against the snapshot taken before the run and reviews each one (hooks, scripts, command lines, names, caps on the sum of the run) before anything is promoted. (2) `update --prune` works in project scope only (the global lock has no portable content hash) and a skipped prune exits 0 with `[SKILLS_SKILL_SKIPPED]`, so the gate compares tree and lock before and after, allows a change only to the pruned skill, and shows a skipped skill as kept because it could not be verified. (3) When the runner cannot create a link it silently copies, while its JSON still says `mode` `symlink` and the exit code is 0, so the app verifies the result type with `lstat` after every install and records the real form (copy or junction) from disk. (4) A Notion source needs the Notion CLI `ntn` on the path and signed in (the runner has no Notion code of its own and no unauthenticated path), is gated as a `download` source, and an update is shown with a diff preview because `update` reinstalls a changed Notion skill without review. (5) The check command runs the runner contract and gate tests: step `skills-runner` of `cargo xtask check` and subcommand `cargo xtask skills` (AMS-D60).
- Decided: 2026-12-17, product decision.
- Why: D3 installed 8 new skills (593 files) in one `--discover` run; B1 and B2 showed a prune refuses an edited copy and exits 0; D4 and D8 showed forged lock entries are refused; case C of the link probe produced a full copy with JSON `mode` `symlink` and no warning; N7b and N7c showed `check` exits 1 for a changed Notion page and `update -g -y` reinstalls it. [user]
- What breaks if ignored: unreviewed skills land in client folders; a failed prune looks like success; a copy is mistaken for a link and drifts on update; a Notion update replaces a skill unseen.
- Evidence: `docs/spikes/spk-08-skills-runner/results.md`, fourth pass (commits b52feb5, d5ded75, 0c314ba); code `spikes/skills-runner/` (`tests/gate_update.rs` 5 tests, `tools/pass4-*.ps1`, `notionmock.mjs`, `symlink-shim.cjs`) and `spikes/toolchain-skeleton/xtask`. `cargo xtask check --fast` passes in 20 s warm (283 s cold). Limits: the Notion flow after `ntn` ran against a loopback mock, not the real service (blocked: needs an account); symlink behaviour was emulated with a preload that fails `fs.symlink` with EPERM, because the reference host has Developer Mode on and creates both file links and junctions (a standard user without Developer Mode is deferred, AMS-D63); the non-fast check needs `cargo-deny`; a GitHub `--prune` of a really deleted skill was not run (only a forged entry, which is refused; deferred to Phase 4). The runner links agent folders with junctions only, so symlink mode needs no link privilege. The allowlist and the install mode are settled by AMS-D99. A Notion source is deferred by AMS-D101: the gateway offers no Notion source in Phase 4, and the rule of this decision applies when it returns.

### AMS-D69: Single instance by named mutex and named pipe; the debug stack reserve stays

- Decision: single instance is an own module (no crate, no lock file): a per-user named mutex `Local\AgentMindStudio.<key>.<first 8 bytes of SHA-256 of the user SID, hex>` picks the primary; a named pipe created with `FILE_FLAG_FIRST_PIPE_INSTANCE`, `PIPE_REJECT_REMOTE_CLIENTS` and a descriptor that allows only the user's SID carries the second start's arguments (4-byte length, UTF-8 arguments joined by NUL, current directory first, at most 64 KiB); the second start waits for `OK` and exits 0, retries a missing or busy pipe up to a 3 s limit and then exits with code 3 (the product shows a message such as "AMS is already running but does not respond"). Debug builds keep `-C link-arg=/STACK:8000000` in the rustflags of `.cargo/config.toml` (it reserves address space only): the Phase 1 window does not need it, and it stays as insurance for larger screens. Settles the single-instance part of AMS-Q4 only.
- Decided: 2026-12-17, product decision.
- Why: P18 (no window, Slint testing backend): a second process exited 0 in 75 ms after the primary received its arguments intact (spaces, non-ASCII); five starts at once gave 1 primary and 4 secondaries with 4 forwards in 115 ms; a primary killed with `TerminateProcess` left no stale lock (next start primary after 17 ms); a hung primary bounded the second start at 3,089 ms with exit code 3; 70,000-byte lists are refused before sending. The headless stack check (P1.14) ran 252 renders on the main thread with the stack set from 8 KiB to 7,813 KiB and 0 overflows. [user]
- What breaks if ignored: a lock file needs a liveness check after a crash; without the pipe flush the first run lost the `OK` for a quick second client (exit code 4); a debug window that overflows 1 MiB fails only when the window path runs.
- Evidence: SPK-3 `results.md` section P18 and SPK-1 `README.md` P1.9 and P1.14; code `spikes/platform-store/crates/platform-primitives/src/single_instance.rs` and `crates/single-instance-app` (`cargo test --release -p single-instance-app -- --nocapture --test-threads=1`, 6 of 6 three times); SPK-2 `README.md` section 14 (`scripts/stack-check.ps1`; the 26 passing headless tests need a test-thread stack of 128 to 132 KiB or more; Windows gives a main thread at least about 235 KiB). Limits: raising and focusing the first window, refusing an elevated start, two logon sessions of one user (`Local\` is per session; `Global\` with an explicit descriptor only if one instance per user across sessions is wanted) and a second process as another user are not shown; the debug Slint window with the winit event loop was not run in Phase 0.
- Evidence, Phase 1 window (2026-12-17, reference host): a debug build of `ams.exe` with the 8,000,000-byte reserve (0x7A1200) and a copy set to the 1 MiB default with `editbin` both showed the window in about 0.85 s, ran 5 s at about 150 MB working set and closed with exit 0, with no panic and no stack overflow in the log. The real-window test `owner_checks::real_window` passed in 4.09 s: the window opened with sandbox data, came to the front on a simulated second start, saved its geometry at close and closed, with no process left.

### AMS-D70: Retention of recorded scan runs

- Decision: a recorded scan run is kept when it started within the last 30 days, or is among the newest 20 runs, or is the newest completed run (the last known-good observation set is never removed); older runs are pruned with their children in one transaction after each new run (`ams_store::scan::Retention::DEFAULT`, `prune_scan_runs`).
- Decided: 2026-12-17, Phase 1 build; awaits the product owner's review.
- Why: AMS-D30 sets 30 days and at least 20 per target for snapshots and logs and names no number for scan runs, so the runs follow the snapshot rule. [agent]
- Evidence: `crates/ams-store/tests/b4_observation.rs` B4.6 (28 runs pruned to 20, then to 1 with the newest completed kept, children gone, a second prune changes nothing); the application service prunes after each recorded run.

### AMS-D71: Per-user proxy setting of the network port

- Decision: `RealNet` takes its proxy from the per-user Internet Options values (`ProxyEnable`, `ProxyServer`, `ProxyOverride`); a fixed `ProxyServer` becomes `ProxyMode::Explicit` with the bypass list; the proxy environment variables (`HTTP_PROXY`, `HTTPS_PROXY`, `NO_PROXY`) override it; a script address (`AutoConfigURL`) is refused with `AMS-PLT-001` (a SOCKS-only setting with `AMS-PLT-002`), because AMS does not run proxy scripts. Closes AMS-Q71.
- Decided: 2026-12-17, Phase 1 build; awaits the product owner's review.
- Why: the recommendation of AMS-Q71; the update check is the only network call and must reach GitHub behind a corporate fixed proxy. [agent]
- Evidence: `crates/ams-platform/src/netproxy.rs`, `tests/p19_proxy_update.rs` (the per-user setting sends the request through the proxy, the bypass list skips it, a closed proxy is a network error and not a hang, a script address stops the client with the clear message). Missing pieces moved to AMS-Q73.

### AMS-D72: Phase 1 navigation and mode

- Decision: the Phase 1 window has Overview, Clients, Inventory (with structured detail and the redacted raw view), Coverage, Settings and About; Compare, Plan, Skills and Activity have no navigation entry until the phase that builds them. Read-only is the only mode: `set_mode(Standard)` returns `AMS-APP-005` and the Settings page keeps showing read-only.
- Decided: 2026-12-17, Phase 1 build; awaits the product owner's review.
- Why: an entry to a screen with no function is a dead end, and no write path exists before Phase 2 (AMS-D5). [agent]
- Evidence: `crates/ams-ui/src/lib.rs` module text; `tst_54_no_route_offers_a_mutation_of_a_client_file` in `crates/ams-ui/src/tests/enumeration.rs`; `tst_48_read_only_mode_changes_nothing_installs_nothing_and_starts_no_process` in `crates/ams-bin/tests/service_read.rs`.

### AMS-D73: Adapter confidence of an inventory item

- Decision: the confidence of an item is the lowest `read_confidence` among the capability rows of the surfaces that consume its source (a missing row counts as `unknown`); a layer row shows the lowest confidence of the adapter's rows for that artifact kind and a client the lowest of all its rows. The view has three words, so `compatible` is shown as `unverified`.
- Decided: 2026-12-17, Phase 1 build; awaits the product owner's review.
- Why: the weakest consumer decides how far a shared source can be trusted, and `compatible` is not a verification against the client itself (AMS-D27). [agent]
- Evidence: `confidence_of` in `crates/ams-core/src/scan.rs`; `view_confidence` and `adapter_confidence` in `crates/ams-bin/src/app/model.rs` with the test `compatible_is_shown_as_unverified`.

### AMS-D74: Which Codex global instruction file is selected

- Decision: of `$CODEX_HOME/AGENTS.override.md` and `$CODEX_HOME/AGENTS.md`, the first non-empty file in that order is selected; an empty or whitespace-only override leaves the base selected; every other file is listed with `selected: false`.
- Decided: 2026-12-17, Phase 1 build; awaits the product owner's review.
- Why: the documented Codex rule reads the override first and skips an empty file; the empty-override behaviour of the client itself is still a blocked probe (GT-03), so the fixture case `empty-override-with-base` records the expected result. [agent]
- Evidence: `crates/ams-adapter-codex/src/lib.rs`; fixture cases `override-selected`, `empty-override-with-base`, `whitespace-only` under `fixtures/clients/codex/instruction/`.

### AMS-D75: Where the application service lives

- Decision: the application service (`ams_app::app::AppService`) lives in the wiring crate `ams-bin`; it maps the core inventory to the view models and to the store rows there, and takes every outside effect as a field of `Ports`. No new crate.
- Decided: 2026-12-17, Phase 1 build; awaits the product owner's review.
- Why: it is the only crate the layering lets depend on the core, the store, the platform and the view at once; a separate application crate would need a new edge set for the same code. [agent]
- Evidence: `crates/ams-bin/src/app/`; `cargo xtask layering` ok over 17 crates.

### AMS-D76: Starting `ams` without a window for tests and scripts

- Decision: `AMS_NO_WINDOW=1` makes the shell run the headless entry (build the registry, open the log, exit 0) instead of the window, on every path including the second-start forward; every test that starts `ams.exe` goes through one helper that sets `AMS_NO_WINDOW=1`, a sandbox `AMS_DATA_DIR` and an own `AMS_INSTANCE_KEY`, and a test fails when another file starts the binary.
- Decided: 2026-12-17, product decision.
- Why: once `ams` opened the window, the binary test that started it with no arguments showed the real window for up to 30 s; tests must never show a window or take the foreground. [user]
- Rejected: a hidden `--no-window` option; dropping the no-argument start from the binary test - the switch was chosen. [user]
- Evidence: `crates/ams-bin/src/shell.rs` (`Options::no_window`); `crates/ams-bin/tests/binary.rs` (`the_binary_is_started_only_through_the_no_window_helper`); `crates/ams-bin/tests/shell.rs` (`no_window_runs_the_headless_entry_and_never_the_window`, `no_window_on_a_second_start_only_forwards_and_opens_nothing`).

### AMS-D77: Redaction of the raw view

- Decision: the raw view runs the central redactor over the whole text (private-key blocks, address credentials, token shapes, sensitive query and key-value pairs) and then a structural pass over the lines: the value of a sensitive key is replaced, every value inside an `env`, `headers`, `http_headers`, `env_http_headers`, `environment` or `secrets` map is replaced whatever its key (a credential by position), the value after a sensitive flag in an argument list is replaced, and a value over several lines is replaced as a whole. When the result still changes under the final check, the view shows a fixed sentence instead of the text.
- Decided: 2026-12-17, Phase 1 build; awaits the product owner's review.
- Why: the first vertical-slice run showed `--api-key <value>` inside a TOML `args` list in the raw view; key names alone miss credentials whose key looks harmless. [agent]
- Evidence: `crates/ams-bin/src/app/raw.rs` (7 unit tests); the vertical slice finds none of 9 planted values in any rendered string or accessible label.

### AMS-D78: Client versions in read-only mode come from files only

- Decision: in read-only mode AMS reads client versions only from files on disk (file-version resources, package manifests, extension folder names) and never starts a client process; a version that is not in a file stays unknown; a later "Check version" action that the user presses is allowed, run through the process port with the SPK-3 limits. Closes AMS-Q18.
- Decided: 2026-12-17, product decision.
- Why: read-only mode promises no process launch, and the metadata values matched the command output on the reference host for Kiro CLI 3.10.3, Codex 0.125.0, VS Code 1.142.0 and Kilo 7.8.40 (SPK-7 section 6); each client launch would also need its own environment allowlist (the minimal list that isolates the skills runner makes `kiro-cli mcp list` fail with `error: home directory not found`). [user]
- Rejected: run version commands during the scan with strict limits; registry lookups as a version source - the owner chose files only. [user]
- Evidence: `MetadataProbe` has no method that starts a process (PATH lookup, file-version resource, small file read, folder listing); TST-48 in `crates/ams-bin/tests/service_read.rs` counts 0 process calls with a spy on the process port over a scan, every detail, raw view and coverage view; the real-profile run on the reference host detected 5 of 5 surfaces this way.

### AMS-D79: Drift between bindings has seven types, alias difference included

- Decision: drift has seven types: missing binding, structural difference, version drift, name collision, alias difference, credential binding difference and unsupported field. Closes AMS-Q44.
- Decided by: product owner, 2026-12-17
- Why: alias difference is the state in which two names share one endpoint and a link is offered; the recommendation of the open question named it. [user]
- Rejected: six types without alias difference [user]

### AMS-D80: The operation vocabulary is closed at seven; create, duplicate, edit and enable map onto it

- Decision: the engine's operation type is exactly the seven operations of the introduction: add binding, update binding, disable binding, remove binding, uninstall content, remove everywhere and restore snapshot. Create and duplicate are add binding; edit and enable are update binding; export is deferred. Raw Config is a separate plan kind that runs the same pipeline and is not an operation. Remove everywhere is an explicit fan-out of remove binding with every target listed in the plan review. Uninstall content is typed and refused with a stable code until the content-reference store of Phase 4. Closes AMS-Q49.
- Decided by: product owner, 2026-12-17
- Why: a small closed vocabulary keeps every write reviewable. [user]
- Rejected: new operations for create, duplicate and export; Raw Config as an eighth operation [user]

### AMS-D81: What the AMS lock files coordinate and what guards a write

- Decision: the guarded write takes an exclusive lock on an empty AMS-owned file in `$AMS_DATA/locks` (one file per target, named by a digest of the lower-case path); that lock only coordinates AMS instances and is never taken in a client folder. The guard against another writer is the fingerprint recheck under the lock and again immediately before `ReplaceFileW`; a changed fingerprint writes nothing (`AMS-PRT-011`, the engine reports `AMS-ENG-005`). When the lock folder cannot be used the write goes on with the recheck as the only guard.
- Decided: 2026-12-17, product decision (accepted by the product owner on 2026-12-17).
- Why: clients do not honour advisory locks, and a lock file in a client folder would be a file AMS creates there; the recheck right before the replace closes the window to the time of one fingerprint read. [agent]
- Evidence: `crates/ams-platform/tests/tx_write.rs` (`a_changed_fingerprint_at_replace_time_writes_nothing`, `an_outside_edit_inside_the_write_sequence_is_caught_by_a_recheck`, `a_second_writer_on_the_same_file_waits_then_reports_locked`); `crates/ams-bin/tests/service_write.rs` `tst_43_a_file_edited_from_outside_is_never_overwritten`.

### AMS-D82: Write-side discovery observes plain-file sources only

- Decision: the discovery port of the engine resolves and reads only the sources an adapter declares with the shape `file`; folder sources (skill roots) carry no write target in Phase 2 and are not observed by it. The read service keeps scanning folders for the inventory.
- Decided: 2026-12-17, product decision (accepted by the product owner on 2026-12-17).
- Why: the seven operations of Phase 2 write MCP configuration files; a folder write needs the content-reference store and the package gate of Phase 4. [agent]
- Evidence: `crates/ams-platform/src/filediscover.rs`, `crates/ams-platform/tests/tx_discover.rs`.

### AMS-D83: Journal and snapshot times are seconds

- Decision: the operation journal, the audit history and the snapshot index store times as whole seconds since the epoch from the injected clock (`ClockIds::now`); scan runs and settings keep their UTC milliseconds.
- Decided: 2026-12-17, product decision (accepted by the product owner on 2026-12-17).
- Why: one clock feeds the engine, the retention rule (30 days) and the history, and the history shows minutes; a second unit inside one operation record would invite a wrong comparison. [agent]
- Evidence: `crates/ams-store/src/journal.rs` (`record_snapshot` takes the clock, in seconds), `crates/ams-core/src/retention.rs`.

### AMS-D84: Five transitions added to the operation state machine

- Decision: step 0008 adds five allowed transitions to the 18 of step 0001: `confirmed` to `succeeded` (a reapplied plan that changes nothing, TST-36), `snapshotting`, `applying` and `verifying` to `recovering` (a failure inside the process after a side effect began starts the automatic restore at once, without a start-up), and `recovery_required` to `failed` (a recovery that cannot start). `OpState::can_go` and the trigger table agree.
- Decided: 2026-12-17, product decision (accepted by the product owner on 2026-12-17).
- Why: without them the engine would have to pass through `failed` or a fake start-up to restore a file it just wrote, and an idempotent reapply would need a snapshot it does not use. [agent]
- Evidence: `crates/ams-store/src/steps/0008_operation_journal.sql` part 1; `crates/ams-store/tests/b2_journal.rs`.

### AMS-D85: Raw Config text that starts from the redacted view

- Decision: the Raw Config editor starts from the redacted view, so a credential value shows as `[redacted]`. Before a plan is built the service puts the original line back for every line the user left exactly as the view showed it (matched in order against the view of the current file, line for line); a marker on any other line, a marker the user typed, or a view whose line count differs from the file is refused with `AMS-ENG-028` and nothing is planned. The engine checks again and refuses any marker it cannot match to the original text, so a marker never reaches a client file.
- Decided: 2026-12-17, product decision (accepted by the product owner on 2026-12-17).
- Why: writing the marker would destroy the value without the user seeing it, and revealing values to edit them would break the redaction rule of the raw view (AMS-D77). [agent]
- Evidence: `crates/ams-core/src/rawedit.rs` (unit tests in both directions), `crates/ams-bin/src/app/writeside.rs` `unredact`, `crates/ams-bin/tests/service_write.rs` `raw_config_puts_the_hidden_values_back_and_refuses_a_marker_it_cannot_restore` (three planted values kept byte for byte, two refused edits with the file hash and the snapshot count unchanged).

### AMS-D86: Sweep of stray AMS temporary files next to a target

- Decision: at the start of a write, under the AMS lock of its target, the guarded write removes the files in the target folder named `.ams-tmp-<pid>-<number>` whose process is no longer running; any other name, a live process (this one included), a link or a folder is left alone, and no other folder is touched.
- Decided: 2026-12-17, product decision (accepted by the product owner on 2026-12-17).
- Why: a process killed between the temporary write and the replace leaves the file behind, and only the next write to the same folder can know the name is its own pattern. [agent]
- Evidence: `crates/ams-platform/tests/tx_write.rs` `a_write_removes_only_the_stray_temporary_files_of_a_dead_ams_process`; `crates/ams-bin/tests/crash_write.rs` `tst_43_a_kill_with_a_temporary_file_written_is_recovered_and_the_temp_file_swept` (one stray file after the kill, none after the next write).

### AMS-D87: Stored codes of the audit history and the start-up classification

- Decision: every code the journal stores has the shape `AMS-XXX-NNN`; the warnings a user acknowledged are stored as `AMS-WRN-001` (comment kept) to `AMS-WRN-008` (changed since the plan); the start-up classification of the product stores `AMS-ENG-016` through `SqliteJournal::open`, and the store proof's `process_interrupted` is no longer written by the product.
- Decided: 2026-12-17, product decision (accepted by the product owner on 2026-12-17).
- Why: the database journal refuses any other text (INV-31), and the warning names the engine first stored made every write with a warning fail at the audit step on the real store while the in-memory fake accepted them; the fake now applies the same rule. [agent]
- Evidence: `crates/ams-core/src/plan.rs` `warning_code`; `crates/ams-core/src/txfakes.rs` `FakeJournal::audit`; `crates/ams-bin/tests/crash_write.rs` (the code `AMS-ENG-016` shown after a kill).
### AMS-D88: The verified range of a write row is the exact observed version, and a write is planned only for a detected version inside it

- Decision: the verified client range of each write row is the one version read on the reference host and proved by TST-41, with min equal to max: Codex CLI 0.125.0, Kiro CLI 3.10.3, Kilo in VS Code 7.8.40; the two skill declarations use the Codex CLI and Kiro CLI ranges. After the range-presence check, `Engine::gate` compares the version the last scan detected for the target surface with the range (`ams_registry::range::client_range_status`); a version outside the range, no detected version, or a version text without a number is refused with `EngineError::VersionUnverified` (`AMS-ADP-002`, review warning kind unverified version). The same gate guards Raw Config, restore and the skill folder declarations (`range_status`), and `offered_operations` offers nothing when it fails. The version comes from the scan (an npm package manifest, an extension folder name or the file version of an executable found on `PATH`), never from user input. This refines AMS-D10 for writes: reads still warn and allow, and Raw Config is refused outside the range too, which narrows what AMS-D10 allowed for it; the Phase 2 state of AMS-D11 (shipped descriptors declare no write table) ends here.
- Decided: 2026-12-17, product decision (accepted by the product owner on 2026-12-17).
- Why: a proof covers the files of one version, and the next client release can change a key or a default AMS has no evidence for; INV-7 asks for a non-empty verified client range. [agent]
- What breaks if ignored: a client update turns a proved write into an unproved one on the user's real file with no sign.
- Evidence: `crates/ams-core/src/engine.rs` `gate`; `crates/ams-core/src/versions.rs`; `crates/ams-contract-tests/tests/engine_version_gate.rs` (8 tests: inside, outside and unknown for each of the three rows and the two skill rows, Raw Config, the offered operations, and the version of a sibling surface does not unlock the target); `crates/ams-bin/tests/phase3_exit.rs` `a_copilot_target_and_every_sibling_surface_show_the_unverified_reason_and_offer_no_write` (Codex 0.126.0 against 0.125.0 is refused with `AMS-ADP-002` and both numbers in the reason).

### AMS-D89: The sibling surfaces of a shared source stay read-only and are named in the plan

- Decision: a file that several surfaces of one client read (`config.toml` for `codex-desktop`, `codex-cli` and `codex-ide`; `mcp.json` for `kiro-ide` and `kiro-cli`; the Kilo config for `kilo-cli`, `kilo-vscode` and `kilo-jetbrains`) is written through the one surface that holds the verified row, and the application resolves the target to that surface. The other surfaces keep read-only rows. Every plan for such a file carries the warning `AMS-WRN-009` (shared source) with the sentence of `ams_registry::compat::shared_source_note`, which names the siblings and says the change reaches them too; it needs no acknowledgement.
- Decided: 2026-12-17, product decision (accepted by the product owner on 2026-12-17).
- Why: the bytes are the same for every surface, the proof covers the version of one of them, and the user should know who else reads what they change. [agent]
- What breaks if ignored: a write through a sibling surface rests on a version nobody read, or the user changes a file for a client they did not pick without being told.
- Evidence: `crates/ams-contract-tests/tests/engine_shared_source.rs`; `crates/ams-bin/src/app/writeside.rs` (`has_write_row` in the resolver); `crates/ams-bin/tests/phase3_exit.rs` `journey_b_a_portable_mcp_reaches_kilo_with_its_own_credential_binding_untouched`.

### AMS-D90: The Copilot rows, the Kilo skill rows and the other sibling surfaces declare no write

- Decision: the rows of Copilot CLI and Copilot in VS Code declare no write table and no verified skill declaration; the Kilo skill declarations stay unverified with their reason (the documented root `.kilo/skills` is absent on the reference host and the older `.kilocode/skills` root is the observed one); the sibling surfaces of a verified source (`codex-desktop`, `codex-ide`, `kiro-ide`, `kilo-cli`, `kilo-jetbrains`) and the skill declarations of the surfaces whose version was not read are unverified too. The Coverage matrix shows their cells with the reason "not verified on this computer" and offers no write; a request for such a target is refused by the engine with `AMS-ENG-006`.
- Decided: 2026-12-17, product decision (accepted by the product owner on 2026-12-17).
- Why: no install of the Copilot clients exists to observe (AMS-D27), and a row for a surface whose version was not read cannot name a verified range. [agent]
- What breaks if ignored: a write row rests on vendor documentation only, which INV-7 and AMS-D27 forbid.
- Evidence: `crates/ams-contract-tests/tests/write_rows.rs` `instruction_rows_never_write_and_copilot_rows_stay_read_only_and_unverified` and `the_sibling_surfaces_of_a_shared_source_stay_read_only`; `crates/ams-bin/tests/phase3_exit.rs` `a_copilot_target_and_every_sibling_surface_show_the_unverified_reason_and_offer_no_write` (7 MCP rows without a write table, none offers an operation or accepts a Raw Config plan).

### AMS-D91: Folder targets are observed by the folder port, amending AMS-D82

- Decision: a skill folder is observed and written through the folder port (`FolderPort::resolve_root`, `observe`, `write`, `settle`), not through the file discovery of AMS-D82, which stays plain-file only. The port observes one skill folder as a tree of files with length and SHA-256 each and one tree fingerprint, records a link in or above the folder and never follows it (AMS-D38), and applies the caps of AMS-D58 while it reads. A plan lists every file to add, change or remove and is valid only for the tree fingerprint it holds (INV-26). The write is one staged rename per folder: the new tree is built next to the skill root, read back, the old folder is renamed aside, the staged folder is renamed into place, read back again, and the old folder is removed last; a failure puts the old folder back. Journal and snapshot hold one path row per file plus a tree record (step 0009).
- Decided: 2026-12-17, product decision (accepted by the product owner on 2026-12-17). Amends AMS-D82: folder sources carry a write target where an adapter declares a verified skill write.
- Why: a folder is not one file, so the fingerprint, the recheck and the snapshot are per tree, and observing it through file discovery would hide the files a client reads. [agent]
- What breaks if ignored: a plan made from a partial read of the folder overwrites files it never listed.
- Evidence: `crates/ams-platform/src/folderwrite.rs`; `crates/ams-platform/tests/folder_write.rs` (20 tests, a crash at every step settles to the exact old or new tree); `crates/ams-platform/tests/folder_engine_real.rs` (17 tests, 1 owner-run); `crates/ams-core/tests/folder_engine.rs` (28 tests); `crates/ams-bin/tests/phase3_exit.rs` `fr_sync_12_a_portable_skill_moves_between_the_two_verified_skill_roots`.

### AMS-D92: A missing skill root is created one level deep by an install

- Decision: when the declared skill root of a verified skill row does not exist, an install may create that one folder, only when its parent exists and neither is a link; an update or a removal never does, and two missing levels are refused (`root-missing`). The plan shows the new folder (`FolderPlan::new_root`, shown as "<root> (new folder)") and the journal keeps a row for the root itself. A failed write removes the root it created; a rollback or a recovery removes it when the install is undone and the root is empty, and leaves a root that holds anything else.
- Decided: 2026-12-17, product decision (accepted by the product owner on 2026-12-17).
- Why: the first skill of a user has no root yet, and refusing it would make the install unusable exactly when it is first needed; one level keeps AMS from building a path of folders in a profile it does not own. [agent]
- What breaks if ignored: an empty folder AMS made stays behind after a rollback, or a root the user filled in is removed with the skill.
- Evidence: `crates/ams-core/tests/folder_engine.rs` (5 tests on the fake port); `crates/ams-platform/tests/folder_engine_real.rs` `an_install_creates_the_missing_root_one_level_and_a_restore_removes_it_again`, `a_root_two_levels_deep_is_not_created`, `a_failed_write_and_a_crash_leave_no_root_behind`, `a_root_somebody_filled_in_stays_when_the_install_is_rolled_back`; `crates/ams-bin/tests/phase3_exit.rs` `a_skill_into_a_missing_root_creates_that_one_folder_and_the_rollback_removes_it`.

### AMS-D93: Empty sub-folders are not part of a skill tree

- Decision: a skill tree is its files. An empty sub-folder has no fingerprint, is not listed in a plan, and an update that replaces the folder does not carry it over; the manifest file named by the declaration must be in the tree.
- Decided: 2026-12-17, product decision (accepted by the product owner on 2026-12-17).
- Why: the fingerprint, the snapshot and the candidate hold files, and a folder with no file has no content a client reads. [agent]
- What breaks if ignored: a tree that looks equal differs in an invisible folder, and a plan could never be empty.
- Evidence: `crates/ams-platform/tests/folder_engine_real.rs` `an_empty_sub_folder_is_not_part_of_a_tree_and_an_update_does_not_keep_it`.

### AMS-D94: A skill whose folder name differs from the name in its manifest is refused

- Decision: an install or an update is refused at planning (`name-mismatch`) when the `name` in the front matter of the manifest differs from the folder name, and a folder name that breaks the name rules (`bad-name`), a package past a cap (AMS-D58), a file outside the paths the declaration lists (`path-not-declared`) or a tree without its manifest (`no-skill-file`) is refused with its reason before any journal row, snapshot or write exists.
- Decided: 2026-12-17, product decision (accepted by the product owner on 2026-12-17).
- Why: the clients read the folder name and the manifest name as the skill's identity, and a mismatch is a skill they may load under a different name or skip. [agent]
- What breaks if ignored: AMS installs a skill the client does not list under the name the user chose.
- Evidence: `crates/ams-core/tests/folder_engine.rs` `names_paths_and_undeclared_files_are_refused_at_planning`.

### AMS-D95: A partial recovery never overwrites a third state

- Decision: recovery of a folder operation restores only a folder that still holds the tree the operation planned or the tree it replaced; a folder that holds neither (someone edited it, or a write stopped half way) is left as it is, the operation ends as partial recovery and Activity says which path was not restored.
- Decided: 2026-12-17, product decision (accepted by the product owner on 2026-12-17).
- Why: the same rule as AMS-D81 for files: the recheck is the only guard against another writer, and a restore is a write. [agent]
- What breaks if ignored: a recovery after a crash destroys an edit the user made while AMS was not running.
- Evidence: `crates/ams-core/tests/folder_engine.rs` `a_recovery_never_overwrites_a_folder_someone_else_changed`.

### AMS-D96: Disable is offered only where the row declares it, and a skill is never disabled

- Decision: enable and disable are offered only for a row whose write table lists the operation and only for an entry whose file states the flag; a skill folder has no disabled field, so no skill target offers it, and a client whose row does not declare it is never given a removal in its place. A target without an off switch is classified partial for a disabled entry and not written switched on by default.
- Decided: 2026-12-17, product decision (accepted by the product owner on 2026-12-17).
- Why: a removal is not a disable, and a flag AMS invents is a field the client may not read. [agent]
- What breaks if ignored: a "disabled" skill or entry is still read by the client, or an entry is lost where the user asked for a switch.
- Evidence: `crates/ams-core/tests/folder_engine.rs` `disabling_is_offered_only_where_the_row_declares_it_and_never_for_a_skill`; `crates/ams-contract-tests/tests/compat_matrix.rs` `partial_a_target_without_an_off_switch_is_not_written_switched_on_by_default`.

### AMS-D97: A client update re-runs the write proof before its version becomes writable

- Decision: when a client of a verified write row updates, its new version is not writable until TST-41 has run on that exact version and an AMS release widens the row's range to it. Patch releases are not accepted automatically. Until then the plan-time version gate (AMS-D88) refuses writes with `AMS-ADP-002` and shows the detected and the proved version. Closes AMS-Q77.
- Decided: 2026-12-17, product decision.
- Why: each row has one observed version, and no vendor states what a patch release may change in the configuration files; re-running the proof takes about 10 s per row. [user]
- What breaks if ignored: a patch release that changes the file shape is written with the older rules and damages a hand-maintained config.
- Rejected: accepting the patch releases of a proved minor version; accepting the whole minor line with a warning on the first write. [user]
- Evidence: AMS-D88 and its version-gate tests (`crates/ams-contract-tests/tests/engine_version_gate.rs`); the TST-41 suites per row in `crates/ams-contract-tests/tests/write_rows.rs`.

### AMS-D98: The profile backup records every link as a link and never suggests deleting one

- Decision: `cargo xtask profile-backup` records every symbolic link and junction it meets, whether a listed item or an entry inside a backed-up folder, as a link entry with its kind (file symlink, directory symlink, junction) and its target text. It does not follow the link and does not copy the target; a link whose target is missing is still a link entry. `profile-diff` compares link entries by kind and target, reports nothing for an unchanged link, and reports a link that changed, appeared or went away on its own `link` line with the old and the new target text. The rollback hint names no path for deletion unless the backup recorded it as absent and the run created it; for a link it prints the `New-Item -ItemType SymbolicLink` or `Junction` command with the recorded target, and it says nothing destructive for a path the tool cannot classify. Closes AMS-Q78.
- Decided: 2026-12-17, product decision.
- Why: the backup must never lead to deleting a user's link. A link recorded as absent made `profile-diff` list an existing link as new, and its hint ("a new file is deleted by hand") would have deleted a link the backup never touched. [agent]
- What breaks if ignored: a rollback by the printed hint deletes a link the user keeps, or a copy of a link target puts the contents of another folder into the backup.
- Rejected: copying the link target into the backup; skipping links and saying so in the report. [agent]
- Evidence: `xtask/src/profile.rs` tests `links::an_unchanged_link_is_recorded_with_kind_and_target_and_not_reported`, `a_changed_target_is_reported_as_a_link_with_old_and_new_target`, `a_removed_link_and_an_added_link_are_reported_as_links`, `a_dangling_link_is_still_a_link_entry`, `a_junction_target_folder_is_neither_listed_nor_copied`, `the_hint_never_suggests_deleting_or_overwriting_a_link` and `a_path_the_tool_cannot_classify_gets_no_delete_hint`, each on a sandbox under `%TEMP%` with a fake profile (`HOME`, `APPDATA`, `CODEX_HOME`, `KIRO_HOME`, `COPILOT_HOME`), with the junction and file-symlink variants of each case run on the reference host (Developer Mode on).

### AMS-D99: Skills install mode is copy only, a symlink install is refused, and the runner flag allowlist

- Decision: the gateway installs every skill in copy mode. It passes `--copy` on every `add`, never passes `--symlink`, and refuses a request that asks for a link install. After every install the app checks the installed form with `lstat` (AMS-D68) and any link in the staged result is refused by the package gate. The gateway passes only these runner arguments, as an argument array: commands `add`, `use`, `update`, `remove`, `list`, `find`, `check`, `init` and `--version`; flags `-g`, `-y`, `--json`, `--copy`, `--agent`, `--skill`, `--list`, `--no-telemetry`, `--no-config`, `--no-gitignore`, `-q` and `--source`. It never passes `--discover`, `--prune`, `--symlink`, `--all`, `--rename`, `--metadata`, `--subagent`, `--full-depth`, `--no-lockfile` or `--bypass-audit`. New skills of a tracked source are found with `add <source> --list` and installed one by one through the normal gated path; a skill deleted upstream is shown as a review item with the local-change warning first and removed with `remove -g <name>` after a confirmation. Closes AMS-Q72.
- Decided: 2026-12-17, product decision.
- Why: link mode makes an installed skill depend on a folder the runner owns (the shared `.agents/skills` folder), so a client that reads through a junction sees every later write to it; a copy is a folder the engine can plan, snapshot and roll back byte for byte (AMS-D91 to AMS-D96). With 1.11.0 the runner copies silently while its JSON still says `symlink` when a link cannot be created (AMS-D68), so the install form can only be trusted from disk. `--discover` installs every new skill of a tracked source with no selection step (8 skills and 590 files in one run), and `--prune` cannot remove anything in global scope (SPK-8 fourth pass); `--no-config` and `--no-gitignore` keep the runner from reading or writing outside the staged profile, and `--no-lockfile` would hide the lock entry the gate requires. [user]
- What breaks if ignored: a link install exposes the shared folder to every reader that follows a junction and cannot be rolled back byte for byte; `--discover` lands unreviewed skills in client folders.
- Rejected: allowing `update --discover` and `update --prune` behind the gate; leaving the runner's default link mode. [user]
- Evidence: SPK-8 `results.md` fourth pass items 1, 3 and 5 in `docs/spikes/spk-08-skills-runner/`; AMS-D68; the allowlist is code in `crates/ams-core/src/skills/command.rs` with its tests.

### AMS-D100: The skills runner telemetry is off by default and the choice is shown before the first run

- Decision: the gateway runs the runner with telemetry off. It sets `DISABLE_TELEMETRY=1` and `DO_NOT_TRACK=1` in the cleared child environment (the two variables the 1.11.0 source reads) and passes `--no-telemetry` where the command accepts it. Before the first runner run the app shows the telemetry state and the exact command, and the user chooses; turning telemetry on is a setting the user sets, never a default. A test fails when a telemetry variable is missing from the child environment.
- Decided: 2026-12-17, product decision.
- Why: INV-16 makes the telemetry choice visible before it takes effect, and a runner that reports installs to a third party by default breaks the rule that the user sees what leaves the machine. [user]
- What breaks if ignored: the runner reports each install to a remote service without the user having seen a choice.
- Evidence: the 1.11.0 source reads `DISABLE_TELEMETRY` and `DO_NOT_TRACK` (also `SKILLS_API_URL` and `SKILLS_DOWNLOAD_URL`, which the tests point at 127.0.0.1); tests in `crates/ams-platform/tests/skills_gateway.rs`.

### AMS-D101: Private, SSH and Notion skill sources are deferred

- Decision: Phase 4 offers local folder, public git (HTTP or HTTPS), archive and well-known sources. Private-repository sources, SSH sources and Notion sources are deferred: the add dialog does not offer them, a source URL with user info or an SSH form is refused, and the credential rules of AMS-D61 and the Notion rule of AMS-D68 apply when they return.
- Decided: 2026-12-17, product decision.
- Why: each of the three needs a credential flow (a credential helper that can open a window, SSH keys, a signed-in Notion CLI) that cannot be proved against fake sources on the loopback address, and no real credential or account is used in this phase. [user]
- What breaks if ignored: a half-proved credential path ships and a credential reaches a command line or a log.
- Evidence: AMS-D61, AMS-D62 and AMS-D68 list what was and was not proved; `docs/spikes/spk-08-skills-runner/results.md`.

### AMS-D102: The first real skill install: one harmless test skill in the shared agents folder, through the application, after the owner's yes per run

- Decision: the first install into a real profile is one small harmless test skill: one `SKILL.md` with a name, a one-line description and a short body, no script, no hook and no executable file, under a name that no existing skill and no Kiro agent uses. It is served from a fake source on 127.0.0.1 and written through the application's own write path (the skills service, the reviewed folder plan, the snapshot and the audit record, not a runner shell call) into the shared `%USERPROFILE%\.agents\skills` folder, the Codex CLI root. The order is a profile backup (`cargo xtask profile-backup`), the install, a profile diff that shows only the new folder, the removal through the application, a second profile diff, and a last confirmation asked right before the run. The test takes the name from `AMS_OWNER_SKILL_NAME` and refuses to run when the name exists in `%USERPROFILE%\.agents\skills`, `%USERPROFILE%\.kiro\skills` or `%USERPROFILE%\.codex\skills` (no junction is followed, and each junction's target name and the names inside every folder a junction there points to are read), or as a Kiro agent file name. The runner, the data folder and the source are a sandbox. The Kiro CLI root is not written by a real run; Kiro agents see the new folder through the shared location until it is removed, which is accepted for this one test skill.
- Decided: 2026-12-17, product decision (amended the same day: the shared folder now, with a unique name, instead of waiting).
- Why: the shared folder is the only Codex CLI root, and a name that nothing else uses makes the test skill invisible to every existing Kiro agent configuration while still proving the real write path, the snapshot and the audit record on a real profile. [user]
- What breaks if ignored: a name that an agent already lists changes what a running Kiro agent loads, and a runner shell call proves the runner, not the application's write path.
- Rejected: waiting until no Kiro agent runs on the reference host, with a fixed test name (the first version of this decision); a Kiro agent seeing the harmless test skill while it exists is accepted. [user]
- Evidence: AMS-D52 (agent-to-folder table), AMS-D98 (backup records links), the profile backup tool in `xtask/src/profile.rs`; the owner-run test `real_install_one_harmless_skill_through_the_app_and_remove_it_again` in `crates/ams-bin/tests/skills_e2e.rs` (not run; the refusal logic runs in `the_owner_run_name_check_refuses_every_taken_name_and_follows_no_junction`).

### AMS-D103: An update of an installed skill is its stored source added again, for every source kind

- Decision: the update of an installed skill fetches the source AMS recorded at install time with `add` into a staging profile, for every source kind (a local folder, a git address, an archive, a well-known address), gates the result, and shows a diff against the installed folder with the local-edit warning before a reviewed update plan replaces the folder. The runner's own `update` command is never called. An update of a skill that its source no longer holds fails with `AMS-SKL-019` and leaves the installed folder and the record as they were; a skill AMS did not install has no record and offers no update. This applies AMS-D68 to every source kind.
- Decided: 2026-12-17, implementation decision of Phase 4, accepted by the product owner on 2026-12-17.
- Why: `update` works only for GitHub-tracked skills and needs a lock file with a source hash that AMS never writes into a real root (SPK-8 fourth pass), while an add of the stored source behaves the same for every kind and goes through the same gate. [agent]
- What breaks if ignored: an update of a local or archive skill has no path, and a runner `update` writes a lock file next to a client folder.
- Evidence: `an_update_is_an_add_again_with_a_diff_and_a_local_edit_warning` in `crates/ams-core/tests/skills_engine.rs`; `skills_exit` (`fr_mkt_13_*`, `gt_08_*`).

### AMS-D104: A skill removal is a reviewed folder plan, never a runner call

- Decision: removing an installed skill plans a remove of its folder through the folder engine (a diff of every file that goes, a snapshot first, an audit record, the install record dropped after the verified write). The runner's `remove` command is not called for an installed skill, and the plan is the same reviewed plan an install uses.
- Decided: 2026-12-17, implementation decision of Phase 4, accepted by the product owner on 2026-12-17.
- Why: a runner `remove` works on its own lock and on the folders it knows, so it cannot give a reviewed plan, a snapshot or a restore. [agent]
- What breaks if ignored: a removal with no snapshot cannot be restored from the Activity list (AMS-D108).
- Evidence: `a_remove_is_a_reviewed_folder_plan_that_drops_the_record` in `skills_engine.rs`; the flow test `fr_mkt_13_*` removes three skills this way.

### AMS-D105: The runner output is shown after the run, line by line, through the redactor

- Decision: the gateway collects the runner's stdout and stderr with a cap, and the service emits them as progress lines after the process has ended, at most 200 lines, each through the path and secret redactors. Nothing is streamed from the live process.
- Decided: 2026-12-17, implementation decision of Phase 4, accepted by the product owner on 2026-12-17.
- Why: the redactor works on whole lines and on a registered set of roots, so a half line from a running child could carry a path or a token that the rules cannot yet match. [agent]
- What breaks if ignored: a streamed partial line reaches the screen before the redactor can see the whole value.
- Evidence: `staged_run` in `crates/ams-core/src/skills/service.rs`; `package_text_is_scrubbed_by_the_central_redactor_in_the_core` in `skills_engine.rs` plants a token and a user path in the runner output.

### AMS-D106: Package text is scrubbed by the central redactor inside the core

- Decision: every text that comes from a package or from the runner (hook content, a description, file names, findings, plan rows, the source and command shown, streamed lines) passes the gateway's path redactor and then the central secret redactor inside the skills engine of `ams-core`, before it becomes a view model. The application shell holds no scrub of its own.
- Decided: 2026-12-17, implementation decision of Phase 4, accepted by the product owner on 2026-12-17.
- Why: INV-18 asks for one central redactor, and a scrub kept in the shell would leave every other shell and test harness to remember it. [agent]
- What breaks if ignored: a token, a bearer header, a private key block or a user path inside a hook reaches a screen, a log line or a database row.
- Evidence: `package_text_is_scrubbed_by_the_central_redactor_in_the_core` (view model, plans and lines) and `a_secret_planted_in_a_hook_reaches_no_view_log_database_or_manifest` (log files, database, state file and snapshot manifests).

### AMS-D107: `use` of a skill is a preview that is discarded

- Decision: the one-time use of FR-MKT-2 is the preview of a staged package that the user discards: the package is fetched into staging, its files, manifest, hooks and flags are shown, and discarding removes the staging folder and writes nothing to a client folder. There is no runner `use` call.
- Decided: 2026-12-17, implementation decision of Phase 4, accepted by the product owner on 2026-12-17.
- Why: a preview already shows everything a one-time look needs and writes nothing, and the runner `use` command stays in the gateway allowlist (AMS-D99) without a screen that calls it. [agent]
- What breaks if ignored: a one-time use writes a client folder or leaves a staging folder.
- Evidence: `fr_mkt_13_*` previews a package with a hook and two scripts, discards it, finds no staging and no client folder, and the script sentinel absent. Answers the `use` part of AMS-Q48 for the Skills screen; the other gaps of AMS-Q48 stay open.

### AMS-D108: A skill folder is restored from the Activity list through a reviewed skill plan

- Decision: the skills service offers `plan_restore(operation)`, which turns an earlier install, update or remove of the Activity list into a reviewed skill plan that the folder engine restores byte for byte; after it the installed record follows the restored folder. The Restore button of an Activity row that changed a skill folder opens that plan on the apply sheet (the row carries a skill flag), and a file row still goes through the file restore. Rows of skill operations read Install skill, Update skill, Remove skill and Restore skill. After a skill apply the application scans the clients again and reads the inventory again, so the inventory and the Installed list agree.
- Decided: 2026-12-17, implementation decision of Phase 4, accepted by the product owner on 2026-12-17.
- Why: the file restore of the write service refuses a folder operation with `AMS-ENG-006`, and a folder restore needs the skill plan review (hooks, package size) that the apply sheet already shows. [agent]
- What breaks if ignored: a user restores a skill snapshot and gets a refusal.
- Evidence: `a_skill_snapshot_is_restored_from_activity_byte_for_byte` (update undone, 3 files byte-exact; a removed folder restored, and the rows read Update skill, Install skill, Restore skill and Remove skill); `restore_of_a_skill_row_opens_a_reviewed_skill_plan_and_never_the_file_restore` and `the_application_scans_and_reads_the_inventory_again_after_a_skill_apply` (headless UI).

### AMS-D109: Phase 5 closes with the virtual-machine rows of GT-09 and GT-10 deferred

- Decision: Phase 5 may close with the rows of GT-09 and GT-10 that need a virtual machine left deferred, each with its reason: no hypervisor is enabled on the reference host, enabling one needs administrator rights and a reboot, and the free disk is below what a Windows 11 virtual machine needs (AMS-D63). Every other row of GT-09 and GT-10 is run on the release-form build. The deferred rows keep their unblock steps and are listed in the known limitations of the release notes. Extends AMS-D63.
- Decided: 2026-12-17, product decision.
- Why: no deferred row can change the storage or transaction model, and the rows cannot run on the reference host. [agent]
- What breaks if ignored: Phase 5 waits on hardware and setup that the reference host cannot provide.
- Evidence: AMS-D63 and the blocked-by-host table of the roadmap.

### AMS-D110: MCP connection testing is deferred to Phase 6

- Decision: the optional MCP "Test connection" (FR-MCP-4) is not built in the MVP; it is deferred to Phase 6. It stays unavailable, and when built it sits behind a separate explicit confirmation (INV-27). Closes AMS-Q38.
- Decided: 2026-12-17, product decision.
- Why: it needs the process layer plus a dedicated MCP client with an explicit preview of the command, working directory, network target and environment-variable names, and no MVP flow depends on it. [agent]
- What breaks if ignored: a connection test that starts a configured server ships without the preview and confirmation that INV-27 requires.
- Rejected: building the process layer plus a dedicated MCP client with explicit preview in the MVP; allowing it only after TST-S4. [agent]
- Evidence: FR-MCP-4 in the introduction; the Phase 5 deliverable "decision on AMS-Q38" of the roadmap.

### AMS-D111: The release window of TST-49 is opened once, in a remote session

- Decision: the windowed release-form check (TST-49) opens the release window once, in a remote desktop session, for at most 10 s with sandbox data, and closes it. It is prepared as an ignored test with its exact command; no automated run opens it, and every other check runs without a window.
- Decided: 2026-12-17, product decision.
- Why: a visible window takes the foreground of the person using the host, and a remote session shows it without that. [agent]
- What breaks if ignored: a test raises a window over the user's work, or GT-10 is passed without the windowed run.
- Evidence: the owner-run test `tst_49_release_window` of the `agentmindstudio` package.

### AMS-D112: Pushing and publishing wait for a separate go and a leak audit

- Decision: the repository is not pushed and no release is published until a separate go; before that go a leak audit of the tree, the history and the zip is run (secrets, personal paths, names). Phase 5 builds the package and does not publish it. Applies to AMS-D24 and AMS-D41.
- Decided: 2026-12-17, product decision.
- Why: a public repository and a release cannot be recalled once copied, so what they contain is checked first. [agent]
- What breaks if ignored: a personal path or a credential reaches a public history.
- Evidence: the Phase 5 deliverables of the roadmap.

### AMS-D113: The release build links the C runtime statically and the zip carries the release notes

- Decision: `cargo xtask package` builds the release binary with `-C target-feature=+crt-static` and the `/STACK:8000000` link argument, passed for that one build through `CARGO_ENCODED_RUSTFLAGS` so no other build of the workspace changes. The zip holds `ams.exe`, `LICENSE`, `LICENSES/LicenseRef-Slint-Royalty-free-2.0.md`, a generated `THIRD-PARTY-NOTICES.txt`, `README.txt` and `RELEASE-NOTES.txt` (unsigned build, AMS-D24, and the known limitations), and no checksum file (AMS-D41). The binary embeds a manifest that asks for `asInvoker`. The run on a machine without the Visual C++ redistributable stays a known limitation in the release notes and the supported-client matrix (AMS-D109). Closes AMS-Q62.
- Decided: 2026-12-17, product decision.
- Why: the release then needs no Visual C++ redistributable, which the reference host cannot test without a virtual machine; the measured cost was 179 KB in SPK-11 P1. [user]
- What breaks if ignored: the exe imports `VCRUNTIME140.dll` and does not start on a machine without the redistributable.
- Rejected: the default dynamic C runtime with the Visual C++ redistributable as a user prerequisite. [user]
- Evidence: `cargo xtask package` (release build 6 min 54 s on the reference host): ams.exe 43,877,376 bytes, zip 17,006,685 bytes; `dumpbin /dependents` lists 22 system DLLs and no `VCRUNTIME`, `MSVCP` or `api-ms-win-crt` import. The zip unpacked into a path with a space runs `--version` and an `AMS_NO_WINDOW=1` start with exit 0, writes only its log into the sandbox data folder and nothing beside the exe.

### AMS-D114: The release build carries no local path, and the upgrade check of the first release uses one build twice

- Decision: `cargo xtask package` remaps the workspace root, the Cargo home, the rustup home, the toolchain folder and the user profile (each also in its 8.3 short form) to neutral prefixes for rustc (`--remap-path-prefix`) and for the MSVC C compiler of the build scripts (`/d1trimfile:`), and links with `/PDBALTPATH:%_PDB%`; `cargo xtask package-verify` fails when the exe or any packaged text file holds the user name or one of those folders, read from the environment at run time. The upgrade check of the first release unzips the same build twice over a sandbox profile and proves the database step upgrade in-process from a database of the first steps; an upgrade between two different released versions is first checked when a second version is released (Phase 8).
- Decided: 2026-12-18, product decision.
- Why: the release audit found the user profile path about 1,200 times (panic locations and debug paths of the registry sources and of the C sources of `aws-lc-sys`), its short form and the workspace path (the PDB path) in `ams.exe`; a published binary cannot be recalled (AMS-D112). The version comes from the workspace manifest and a start without a window opens no store, so a second build with a bumped version would add a build and prove nothing the in-process check does not. [user]
- What breaks if ignored: a published exe tells every reader the build account name and folder layout; a release passes an upgrade check that never ran.
- Rejected: an optional build-time version suffix for a real version B; editing the workspace version during a package run. [user]
- Evidence: before the fix 1,171 hits of the profile path, 31 of its short form and 3 of the workspace path in `ams.exe`; after it 0 hits in all 6 packaged files (21 patterns). `cargo xtask package-verify`: version A and B unzipped and started, 3 client files and 3 data files unchanged, the app folder deleted and the data folder kept; `release_form` upgrade tests: databases of 1 to 8 steps reach step 9.

### AMS-D115: Surfaces the three new clients declare

- Decision: only the surface that has a real install is declared: `claude-code-vscode` 2.1.341, `cursor-editor` 3.34.23 and `cline-vscode` 4.1.30; the CLI, JetBrains, desktop and older-CLI surfaces stay unverified siblings; a CLI is installed only when a write row needs its version (AMS-D88); the separate Cursor terminal client is decided when the Phase 6 scope is fixed. Closes AMS-Q79.
- Decided: 2026-12-18, product decision (accepted by the product owner on 2026-12-18).
- Why: a row is verified only for a version that was read and proved, and no CLI of these clients is installed. [user]
- What breaks if ignored: a client file is written beyond what was proved or a state AMS does not own is touched.
- Rejected: the other options listed with AMS-Q79 in the research report. [user]
- Evidence: SPK-13 sections 3 and 5.2. Limits: nothing was written to a real client file in Phase 6 step A. Result: the three client-load checks ran with the yes per run, each against a sandbox profile on the reference host; each client listed or logged the planned server, and a profile diff afterwards showed no change to the real profile.

### AMS-D116: Layers inside one Claude Code file are shown read-only and only the user scope is written

- Decision: each `projects.<path>.mcpServers` of `~/.claude.json` is shown as a read-only per-project layer named by the project path token, and the managed file `managed-mcp.json` as a read-only organization layer; only the user scope is written. No repository is scanned. Closes AMS-Q80.
- Decided: 2026-12-18, product decision (accepted by the product owner on 2026-12-18).
- Why: the data sits in a global file, so AMS-D3 does not exclude it, and a write to a project or managed layer is not proved. [user]
- What breaks if ignored: a client file is written beyond what was proved or a state AMS does not own is touched.
- Rejected: the other options listed with AMS-Q80 in the research report. [user]
- Evidence: fixtures `claude-code/mcp` `valid-layers`, `local-scope-only`, `managed-layer`. Limits: nothing was written to a real client file in Phase 6 step A. Result: the three client-load checks ran with the yes per run, each against a sandbox profile on the reference host; each client listed or logged the planned server, and a profile diff afterwards showed no change to the real profile.

### AMS-D117: A write to the Claude Code user file edits only its mcpServers text under a hash precondition

- Decision: a write to `~/.claude.json` edits only the text of the `mcpServers` object, with a precondition on the file hash, and is refused when the file changed since the scan; the plan warns that the client overwrites this file; no row is declared before the write is proved on a copy under TST-41. Closes AMS-Q81.
- Decided: 2026-12-18, product decision (accepted by the product owner on 2026-12-18).
- Why: the client also overwrites the file (an account object, caches, trust state) and copies an unparsable file to a backup folder, so a wider edit could damage state AMS does not own. [user]
- What breaks if ignored: a client file is written beyond what was proved or a state AMS does not own is touched.
- Rejected: the other options listed with AMS-Q81 in the research report. [user]
- Evidence: SPK-13 section 5.1 (61,783 B and 28 top-level keys on the reference host). Limits: nothing was written to a real client file in Phase 6 step A. Result: the three client-load checks ran with the yes per run, each against a sandbox profile on the reference host; each client listed or logged the planned server, and a profile diff afterwards showed no change to the real profile.

### AMS-D118: Cline older MCP locations are read-only deprecated sources

- Decision: the `transport` shape of extension 4.1.30 is read and written; the two older locations (VS Code storage, `Documents\Cline\MCP`) are read as read-only deprecated sources with a warning, and an older file is never written or moved; the older flat shape stays a recalled fixture until a real older file or a vendor page confirms it. Closes AMS-Q82.
- Decided: 2026-12-18, product decision (accepted by the product owner on 2026-12-18).
- Why: the installed extension copies from both older locations itself, and a silent move by AMS could lose a file the user keeps. [user]
- What breaks if ignored: a client file is written beyond what was proved or a state AMS does not own is touched.
- Rejected: the other options listed with AMS-Q82 in the research report. [user]
- Evidence: SPK-13 sections 5.3 and 6.3. Limits: nothing was written to a real client file in Phase 6 step A. Result: the three client-load checks ran with the yes per run, each against a sandbox profile on the reference host; each client listed or logged the planned server, and a profile diff afterwards showed no change to the real profile.

### AMS-D119: Client state that lives outside files is reported as not readable

- Decision: Cursor User Rules (in `state.vscdb`), the skill sync of Cursor and the per-rule and per-skill toggles of Cline and Claude Code are reported as "state not readable"; AMS never opens a client state database. Closes AMS-Q83.
- Decided: 2026-12-18, product decision (accepted by the product owner on 2026-12-18).
- Why: the stores are binary application state AMS does not own, and reading them would exceed the metadata-only rule. [user]
- What breaks if ignored: a client file is written beyond what was proved or a state AMS does not own is touched.
- Rejected: the other options listed with AMS-Q83 in the research report. [user]
- Evidence: fixtures `cursor/instruction` `user-rules-not-files`, `cline/instruction` `toggle-state-not-a-file`, `claude-code/mcp` `disabled-toggle`. Limits: nothing was written to a real client file in Phase 6 step A. Result: the three client-load checks ran with the yes per run, each against a sandbox profile on the reference host; each client listed or logged the planned server, and a profile diff afterwards showed no change to the real profile.

### AMS-D120: Phase 6 proves the new clients at file level and runs a client-load check only with a yes per run

- Decision: Phase 6 proves each write row at file level under TST-41; a client-load check per client runs only with the product owner's yes per run, as for the Kiro check, and the per-version re-run rule of AMS-D97 applies. Closes AMS-Q84.
- Decided: 2026-12-18, product decision (accepted by the product owner on 2026-12-18).
- Why: a load check starts a real client that can write outside its sandbox, and Claude Code would load the real signed-in profile. [user]
- What breaks if ignored: a client file is written beyond what was proved or a state AMS does not own is touched.
- Rejected: the other options listed with AMS-Q84 in the research report. [user]
- Evidence: SPK-13: nothing was launched; Cursor 3.34.23 and the Cline extension 4.1.30 stay installed for the local stdio connection test. Limits: nothing was written to a real client file in Phase 6 step A. Result: the three client-load checks ran with the yes per run, each against a sandbox profile on the reference host; each client listed or logged the planned server, and a profile diff afterwards showed no change to the real profile.

### AMS-D121: A deprecated Cline location is reported with WriteUnsupported and the subject `deprecated-location`

- Decision: an older Cline MCP file that exists is reported as an info diagnostic with the existing error code `WriteUnsupported` (AMS-ADP-008) and the subject `deprecated-location`; no new error code is added.
- Decided: 2026-12-18, product decision.
- Why: the error catalogue already carries a code for a source that is read and never written, and a new code would widen the catalogue for one warning. [agent]
- What breaks if ignored: a deprecated file is shown without a warning, or a new code has to be kept in every catalogue test.
- Evidence: `crates/ams-bin/tests/phase6_journeys.rs` (Cline journey), `cline_rows.rs`.

### AMS-D122: Cursor skill and rule paths map to the shared-skills runner label

- Decision: the skill and rule sources of Cursor use the runner label of the shared skills folder; no `RunnerAgent::Cursor` is added in this phase.
- Decided: 2026-12-18, product decision.
- Why: Cursor reads the shared folder like the other shared-folder readers (AMS-D52), and a new runner agent changes the pinned runner contract. [agent]
- What breaks if ignored: the runner contract test (AMS-D60) needs a new variant for a client with no runner of its own.
- Evidence: `crates/ams-bin/src/app/skills.rs` (`agent_of`).

### AMS-D123: Folder sources are observed one level deep; nested skills and rules are a known limit

- Decision: a folder source of Cursor, Claude Code and Cline lists the entries one level below the root; a skill or rule in a deeper folder is not observed. This is a documented limit for a later phase, and the three `#[ignore]` tests that state the wanted behaviour stay.
- Decided: 2026-12-18, product decision.
- Why: the folder port and the skill tree rules (AMS-D91, AMS-D93) are one level deep, and a deeper walk needs its own bounds and proof. [agent]
- What breaks if ignored: a nested rule is missing from the inventory without a note, so the limit is stated in the use guide.
- Evidence: fixtures `cursor/skill` `nested-skill-dirs`, `cursor/instruction` `nested-rules`, `claude-code/instruction` `nested-rules`, `cline/instruction` `nested-rules`.

### AMS-D124: The client-overwrites-file warning keeps the FieldsNotCarried kind and is shown for Claude Code and Cline only

- Decision: the plan warning that the client rewrites the file keeps the engine kind `FieldsNotCarried` (AMS-WRN-002); Claude Code and Cline show it, Cursor does not.
- Decided: 2026-12-18, product decision.
- Why: no source says Cursor rewrites `mcp.json`, and a new kind changes the warning catalogue and the stored audit codes (AMS-D87). [agent]
- What breaks if ignored: Cursor plans carry a warning no source supports.
- Evidence: `claude_code_rows.rs`, `cline_rows.rs`, `cursor_rows.rs`, the journeys in `phase6_journeys.rs`.

### AMS-D125: Inventory marks local, managed and project Claude Code items read_only false, layer user; writes stay refused by their rows

- Decision: the inventory shows `read_only` false and the layer `user` for the local, managed and project items of Claude Code; the write is refused because the row of each of those sources is read-only (AMS-D116). This is a known limit.
- Decided: 2026-12-18, product decision.
- Why: the inventory flag follows links and instructions (AMS-D38), not the row, and a per-row flag changes the core domain. [agent]
- What breaks if ignored: a screen that trusts the flag offers an action the engine then refuses.
- Evidence: `journey_claude_code_the_other_layers_and_the_unverified_version_offer_no_write`.

### AMS-D126: The Cursor skill row is verified on layout proof only

- Decision: the Cursor skill row is declared verified on the folder layout proof under TST-41; the skill-sync setting of Cursor cannot be detected from files, so a synced skill is not distinguished.
- Decided: 2026-12-18, product decision.
- Why: the setting lives in client state AMS does not read (AMS-D119). [agent]
- What breaks if ignored: a user reads the row as proof that Cursor loaded the skill.
- Evidence: `cursor_rows.rs` (skill layout test).

### AMS-D127: Cline path variables other than CLINE_DIR are not expressible by single-token templates

- Decision: only `CLINE_DIR` replaces the Cline configuration folder; other variables the client may honour are a known limit.
- Decided: 2026-12-18, product decision.
- Why: a source template holds one token and the other variables compose several path parts. [agent]
- What breaks if ignored: a profile that sets such a variable is read at the default location without a note.
- Evidence: `cline_read.rs` (`cline-dir-override`).

### AMS-D128: The three MCP write rows declare restore_snapshot

- Decision: `claude-code-vscode`, `cursor-editor` and `cline-vscode` declare `restore_snapshot` beside their other operations; a restore writes the whole snapshot and asks for the changed-since-plan acknowledgement when the file moved on since AMS wrote it.
- Decided: 2026-12-18, product decision.
- Why: the engine refuses a restore on a row without the operation, so History could not roll back a write to these clients, and a recovery path must exist for every mutating feature. [agent]
- What breaks if ignored: a write to these clients has no rollback in the product.
- Rejected: no restore operation with an inverse edit as the rollback, because the product restore is the audited path. [agent]
- Evidence: the three journeys in `phase6_journeys.rs` restore the exact earlier bytes; `claude_code_rows.rs`, `cursor_rows.rs`, `cline_rows.rs` list the operations.

### AMS-D129: The three new clients on the Clients, Inventory and Coverage screens

- Decision: the three clients are shown on the Clients, Inventory and Coverage screens as drawn in the approved sketch, with nine display choices: (1) the client tab strip wraps to a second row at large text (four tabs per row when the page reflows); (2) a version outside the verified range shows the chip "Version unverified. Writes blocked" in the warning colour and the layer turns read-only; (3) a cell of a read-only layer keeps the state Present and adds a sub-note such as "local layer, read-only", so coverage gains no state; (4) a binding in a deprecated location shares the Name collision warning colour and shape, and the legend entry reads "Name collision, deprecated location" with no new state; (5) Sync and the Coverage actions list a read-only or deprecated binding greyed with the reason ("this binding is shown and never written or moved"); (6) an older-location binding counts in the binding totals of Inventory; (7) the coverage matrix keeps a column at least 100 px wide (times the text factor) and scrolls sideways when the eight columns do not fit; (8) Cursor has a single layer and gets no extra block; (9) the Skills and Instructions tabs of Coverage use the same eight columns, version lines and footnote, with no separate drawing.
- Decided: 2026-12-18, product decision.
- Why: `ClientId` gains `ClaudeCode`, `Cursor` and `Cline` (eight columns, `ClientId::COUNT`); every new field of the view models is additive and empty for the five earlier clients, so their screens keep their layers, rows and cells; the strings are built from the registry rows, write ranges, detections and the scan, never from stored samples. [agent]
- What breaks if ignored: a write row for a client without a column cannot be seen or reviewed, and a deprecated or read-only binding would read as writable.
- Rejected: keep the three clients off the screens and run their journeys only at the read-service and engine level, because a write row that no screen shows cannot be reviewed before it is applied. [agent]
- Evidence: `crates/ams-bin/src/app/phase6.rs`; `crates/ams-bin/tests/p6_screens.rs` (15 tests); `crates/ams-ui/src/tests/p6.rs` (10 tests); `crates/ams-view/src/read.rs` (`ClientId`, `LayerView`, `ClientView`, `CoverageCell`, `CoverageColumn`).

### AMS-D130: Display facts of a source declared in the adapter descriptor

- Decision: a source declaration carries three optional display facts, all with serde defaults: `label` (the layer name, such as `Local layer` or `Older location: Documents`), `deprecated` (a location the client replaced: read-only, never written or moved) and `inside` (the part of the file the declaration reads, such as `mcpServers`); Claude Code and Cline set them, and a descriptor without them parses as before.
- Decided: 2026-12-18, product decision.
- Why: the Clients screen names the local, project and older-location layers from the descriptor instead of from code that knows each adapter, and the read core keeps one scope per file (AMS-D125). [agent]
- What breaks if ignored: a screen that hard-codes source ids of one client drifts from the descriptor when a source is added.
- Rejected: hard-code the facts in the application service by adapter source id, because the descriptor already owns every other fact of a source. [agent]
- Evidence: `crates/ams-adapter-api/src/model.rs` (`descriptor_new_fields_default_so_old_descriptors_still_parse`, `source_display_facts_parse_when_given`); the existing contract tests pass unchanged.
### AMS-D131: Kilo shows its proved MCP write row on the Clients and Coverage screens

- Decision: the Kilo card chip and the Kilo Coverage column header read the proved MCP write row, as for Claude Code, Cursor and Cline: inside the verified range (7.8.40) the chip is Ready, the version line reads "Verified for 7.8.40" and the column reads "verified 7.8.40"; outside the range or with no version read they stay Unverified and writes stay blocked. The three instruction rows stay unverified (AMS-D27) and the card says so on its note line. Layer rows keep the lowest confidence of their rows (AMS-D73).
- Decided: 2026-12-19, product decision.
- Why: the lowest confidence over all rows of Kilo is unknown because of the instruction rows, so the chip read Unverified at 7.8.40 although its MCP write row is proved for that version. [agent]
- What breaks if ignored: a proved write row of Kilo reads as unproved.
- Rejected: add Kilo to the clients with access lines, because that also changes its write gating and its Inventory screens. [agent]
- Evidence: `crates/ams-bin/src/app/phase6.rs` (`shows_proved`, `column_state`); `crates/ams-bin/src/app/clients.rs`; `crates/ams-bin/tests/p6_screens.rs` (3 Kilo tests).

### AMS-D132: Phase 7 shrinks to one setup file of MCP servers; profiles and skill content go to the Backlog

- Decision: Phase 7 builds one portable setup file that holds selected MCP servers, an export of it and an import of it through the existing Add plan, and nothing else. No named profiles, no create, rename, duplicate or delete of profiles, no profile switching, no skill content, no instruction content, no provenance record beyond the tool name and version, no staging area and no upgrade path between format versions (one format version exists). FR-PROF-1 and the parts of FR-PROF-2 and FR-PROF-3 beyond this slice move to the Backlog. Closes AMS-Q85.
- Decided: 2026-12-19, product decision.
- Why: client-to-client sync with plan, snapshot and Restore already covers one machine; the two uncovered cases are a machine with no source client and a setup handed to another person, and both need only MCP server definitions. The shrunk slice needs no store schema and about 5 steps and 40 tests (estimates recorded in the closed question), against about 14 to 18 steps and 150 to 200 tests for the full phase. [agent]
- What breaks if ignored: a full profile model is built for a need nobody ranked (ASM-2), with a store schema, a bundle scanner and an upgrade path to maintain.
- Rejected: build Phase 7 as written (named profiles, versioned bundle with checksums and provenance, staged import, upgrade path for older bundle versions), and drop Phase 7 with FR-PROF-1 to FR-PROF-3 in the Backlog: the user chose the shrink. [user]
- Evidence: the evidence recorded with AMS-Q85 before it closed (client-to-client sync with Restore covers one machine; no store schema; one `format` number); `agentmindstudio.introduction.md` FR-PROF-1 to FR-PROF-3; `agentmindstudio.roadmap.md` Phase 7.

### AMS-D133: The setup file is one versioned JSON file with a SHA-256 checksum over its canonical content

- Decision: the file is UTF-8 JSON, extension `.amssetup.json` (default name `ams-setup.amssetup.json`), with exactly these members and no others: `format` (integer, 1), `tool` (`name` `AgentMindStudio` and `version`, the AMS version that wrote it), `sha256` (64 lowercase hex characters) and `servers` (an array). Each server holds `name`, `transport` (`local` or `remote`, the two endpoint forms of the portable view), `enabled` (boolean), for `local` a `command` and `args` (an array of strings), for `remote` a `url`, and `secrets` (an array of `{field, ref}` where `field` is `env.<KEY>` or `header.<NAME>` and `ref` is the variable name the client config pointed to). The portable fields are the ones `compare_view` shows (transport, endpoint or command, arguments, enabled flag); the file adds nothing else. It holds no secret value, no authentication state, no history, no log, no source file path, no layer, no host or user name and no time. The checksum is the hex of `SHA256("ams.setup.v1\n" + canonical)` where `canonical` is the whole object without the `sha256` member, keys sorted bytewise, no whitespace, servers sorted bytewise by name, `args` in their original order; it detects damage and edits, it does not prove who wrote the file (anyone can recompute it). Limits: file at most 262,144 bytes (256 KiB), at most 64 servers, name at most 128 characters, at most 64 arguments of at most 2,048 bytes each, `url` at most 2,048 bytes, at most 32 secrets per server, JSON nesting at most 6, no duplicate server name (compared as given), no unknown member at any level.
- Decided: 2026-12-19, product decision.
- Why: one flat, strict shape has one parser and no upgrade path; unknown members are refused so content that was never scanned cannot ride along; sorted canonical bytes make the checksum and the round trip reproducible; the portable fields are what AMS already compares (`compare_view`), so no new model exists. The limits fit 64 servers of ordinary size (about 4 KiB each) inside 256 KiB. [agent]
- What breaks if ignored: a loose reader accepts members nobody scanned for secrets; a checksum over pretty-printed text changes with editor whitespace.
- Rejected: a profile manifest with provenance and per-file checksums, because the slice has one file (AMS-D132); a signature, because the audience has no key distribution and the plan shows every field before it writes. [agent]
- Evidence: planned: `crates/ams-core/src/setup/` and the tests TST-63 to TST-66 and TST-71 (`agentmindstudio.sourcecode.md` 5.9); reuses `sha2` and `serde_json` with `preserve_order` already pinned in the workspace.

### AMS-D134: Export is blocked on any detected plaintext secret or user-profile path, names the finding and never shows the value

- Decision: the user picks the servers (from the MCP inventory) and an output path, then the export scans every selected server before any byte is written. It is blocked when the scan finds in a selected server: a value in an `env` or `headers` map (any key spelled `env`, `headers`, `http_headers`, `env_http_headers`, `environment` or `secrets`) that is not a reference, in `command`, `args` or `url`: a value after a sensitive flag, a token shape, a private-key block, an address credential or a sensitive query value (the central redactor rules), or any path under the user profile folder. A reference is a whole value of the form `${NAME}`, `${env:NAME}`, `$NAME` or `%NAME%`, with at most one leading `Bearer `, `Basic ` or `Token ` word, where `NAME` matches `[A-Za-z_][A-Za-z0-9_]{0,127}`; its name goes into `secrets` and its text is not written. A finding names the server, the field and the rule (`AMS-SET-005` secret, `AMS-SET-006` user path) and never the value, the length or any part of it, on the screen, in the accessibility tree, in a log, in the journal, in the audit record or in a diagnostics export. One blocked server blocks the whole export (no partial file) and the sheet lists every finding at once. Other absolute paths pass with a warning on the sheet and on import ("absolute path on the source machine, may not exist on the target"). The output path is typed or pasted into a path field (a native file dialog stays open under AMS-Q26 and may only add a Browse button); it must be absolute, end in `.amssetup.json`, name no folder of a client or of AMS data and no reserved name, and pass the platform path validator (`AMS-SET-008`). The write is atomic (same-folder temporary file, flush, replace) with no partial file on failure (`AMS-SET-009`). An existing file at the path is refused (`AMS-SET-007`) unless the user confirms the overwrite on the sheet, which names the file and says it is replaced; no client file is read for writing or changed by an export. Export is allowed in both modes, because it changes no client state (INV-16 gates client writes; the diagnostics export is gated the same way).
- Decided: 2026-12-19, product decision.
- Why: FR-PROF-2 requires the block; by-position classification comes first because a secret has no fixed shape (AMS-D77, AMS-D44); a value that is only a reference carries no secret, so such servers export and the secret is named, which is what "declared names" means; a user-profile path leaks a user name into a file made to be handed on. A strict block means a local server with a literal `env` value (for example a log level) is refused until the user changes it to a reference in the client; this is accepted for the first format. [agent]
- What breaks if ignored: a token reaches a file that is mailed or committed; a finding that prints the value leaks the secret into a screenshot or a log.
- Rejected: replace a detected secret with a placeholder silently, because the user then hands on a file different from the source without being told; export the rest and skip the blocked servers, because a partial file reads as complete. [agent]
- Evidence: planned: `crates/ams-core/src/setup/scan.rs` over `ams_core::redact::Redactor`; tests TST-61, TST-62, TST-70, TST-73, TST-75.

### AMS-D135: Import reads the file as a read-only source and applies only through the Add plan, with snapshot and Restore

- Decision: (the one-plan wording below is amended by AMS-D139: one Add plan per server) the import reads the file with a bounded read of at most 262,144 bytes plus one byte (so a larger file is refused without being read to the end), follows no reparse point, writes nothing beside it and keeps its SHA-256 as the source hash. Checks run in this order and stop at the first failure: size (`AMS-SET-003`), JSON syntax and top-level shape (`AMS-SET-004`, which includes every truncated file), `format` number (`AMS-SET-001` for a missing, non-integer or different number; the number is read before the checksum because a later format may hash differently), checksum (`AMS-SET-002`), then limits and member rules (`AMS-SET-003` for counts, `AMS-SET-004` for shape and duplicates). A file that cannot be opened or read is `AMS-SET-010`. The sheet then lists every server with its transport, its secret names and, for each client, the class and sentence of the compatibility matrix (exact, convertible, partial, unsupported, blocked) and the plain-language list of fields not carried. The user picks servers and one target client per plan; AMS builds one Add plan per target client holding the chosen servers (one file write, one snapshot, one Restore point), through the same pipeline as a client-to-client add: version gate per target (AMS-D88, `AMS-ADP-002` for a version outside the proved range), fingerprint of the target file as precondition, semantic diff, confirm token, snapshot, recheck, atomic write, reparse, audit. A target file changed after the plan was built is refused by the existing external-change rule and nothing is written; a setup file changed on disk after it was read is refused with `AMS-SET-012` at plan time. A server whose name exists on the target is shown in the plan as a conflict with the existing conflict choices; the default is keep target, and overwrite happens only when the user picks it for that server in the review, with the diff shown; nothing is overwritten silently. Secrets named in the file are not stored: the new target entry has no credential binding (the existing `CredentialsNotCopied` warning), and the plan and the credential binding view list each name as "needs a binding in the target client" with a hidden value. A plan that is not confirmed writes nothing. Nothing is applied in Read-only mode (the existing mode gate); reading and showing a file is allowed in both modes. No other kind of content is accepted: the file cannot make AMS write a skill, an instruction or any path.
- Decided: 2026-12-19, product decision.
- Why: FR-PROF-3 asks for import through a normal dry-run plan and never straight into active config; reusing the Add plan reuses every safety rule already proved (TST-S1, TST-S2, TST-S6) and adds no write path; one plan per target client keeps one file, one snapshot and one Restore per plan. [agent]
- What breaks if ignored: an import that writes on its own path skips the version gate, the fingerprint precondition and Restore; an overwrite on a name clash loses the target's own entry.
- Rejected: a staging area with a separate stored copy, because a plan already holds the exact hashes and the file is read-only; applying to several clients in one plan, because it would touch several files under one snapshot and the engine's unit is one target. [agent]
- Evidence: planned: `crates/ams-core/src/setup/`, `crates/ams-bin/src/app/setup.rs`; tests TST-63 to TST-69, TST-72, TST-74, TST-76. Existing: `WritePlanRequest::AddBinding`, `ConflictChoice`, `WarningKind::CredentialsNotCopied`, `compare_view`.

### AMS-D136: Six clients can receive an import; the others show a reason

- Decision: a target is offered as writable only where the client has a proved MCP write row and the detected version lies inside it: Codex CLI 0.125.0, Kiro CLI 3.10.3, Kilo 7.8.40, Claude Code in VS Code 2.1.341, Cursor 3.34.23 and Cline in VS Code 4.1.30 (AMS-D88, AMS-D115). Copilot CLI and Copilot in VS Code (no write row) show "Read only: no verified write row" and cannot be picked; a writable client whose detected version is outside its range or not read shows "Unverified version: writes blocked" (`AMS-ADP-002`); an absent client shows "Not detected". The list is read from the registry rows and the last scan, not from a hard-coded set, so a row added later appears without a change to the sheet.
- Decided: 2026-12-19, product decision.
- Why: a write is allowed only for the exact observed version of a proved row (AMS-D88); naming the reason per client keeps the read-only ones visible instead of missing. [agent]
- What breaks if ignored: an import offered to a client with no proved row writes into a file whose structure was never round-trip tested.
- Evidence: planned: `crates/ams-bin/src/app/setup.rs` reading `ClientView` access and version; TST-74; existing rows in `crates/ams-contract-tests/tests/write_rows.rs`.

### AMS-D137: The setup file scenarios TST-61 to TST-76

- Decision: the suite is TST-61 secret block with a positive control for each position (header value, env value, argument after a sensitive flag, address credential, query secret, token shape, private-key block) and negative controls (reference-form env and header values, plain arguments) that export; TST-62 a finding names server and field and never the planted value in the view, accessibility tree, log, journal, audit record and diagnostics; TST-63 tamper (one changed byte of content, an edited `sha256`) gives `AMS-SET-002`; TST-64 truncated files (cut at every eighth of the length) give `AMS-SET-004`; TST-65 wrong format number (0, 2, missing, a string) gives `AMS-SET-001`; TST-66 oversized (262,145 bytes, 65 servers, the exact limits pass) gives `AMS-SET-003` and an oversized file is not read past the limit; TST-67 import over a changed target config is refused and the file is byte identical; TST-68 restore after import returns the target to its bytes before the plan; TST-69 a plan that is not confirmed, a cancelled export and a read of a file change no byte of any client file, the store or the filesystem outside the sandbox; TST-70 redaction of the screen and the accessibility tree (TST-S5) with a canary secret in the source config; TST-71 round trip, export on sandbox A and import on sandbox B into each of the six writable clients gives the same servers by portable fields, with the secrets named and no value; TST-72 a name conflict is shown and the target entry is kept unless overwrite is chosen; TST-73 output rules (existing file refused unless confirmed, atomic write with failure injection leaves no partial file and the old file intact, path rules and user-profile path block); TST-74 an unproved or unreadable client version and the read-only clients cannot be picked and show their reason; TST-75 the source file is read only (hash unchanged, nothing written beside it, a reparse point refused with `AMS-SET-010`); TST-76 named secrets appear in the credential binding view with hidden values and the target entry holds no credential. Every test runs on sandbox profiles under `%TEMP%` with `AMS_NO_WINDOW` and a timeout, through the real ports and the real store; none starts a client or touches the real profile.
- Decided: 2026-12-19, product decision.
- Why: the controls match what the other write suites prove (TST-41, TST-43, TST-S5) and each positive block case has a negative twin so a scanner that blocks everything fails. [agent]
- What breaks if ignored: an export test with only blocked cases passes a scanner that refuses every file.
- Evidence: planned: `crates/ams-core/tests/setup_format.rs`, `setup_scan.rs`, `crates/ams-platform/tests/setupfile.rs`, `crates/ams-bin/tests/setup_journeys.rs`, `crates/ams-ui/src/tests/p7.rs`; scenario table in `agentmindstudio.sourcecode.md` 5.9.

### AMS-D138: What the Export sheet and the Import sheet show

- Decision: both sheets are modal sheets over the Inventory screen (MCP kind), opened from an action row there ("Export setup file", "Import setup file"); Import also opens from the Clients screen empty state of a client with no servers. Export shows: the MCP servers as a checklist (name, transport, source client and layer, a secrets-needed count), the output path field with the extension rule, the overwrite confirmation, the findings list when blocked (server, field, rule, no value), the absolute-path warnings, and the result (file name and size, the SHA-256 shown as text, "no secret values written"). Import shows: the path field, the read result, the format number and tool version, the checksum state, each server with transport, secret names and a per-client compatibility cell (class plus sentence plus fields not carried), the target client picker with the reason for each client that cannot be picked (AMS-D136), the conflict list with the choice per server, the secrets-needed list, then the plan review the engine already shows (exact paths, snapshot, rollback, warnings), the apply result and a Restore entry on Activity. States of each sheet: loading (a progress line, Cancel), empty (no MCP servers, or no file chosen), error (the stable code and the four-part text), blocked (export findings; import in Read-only mode shows "Switch to Standard mode to apply" and still reads and shows), ready (Export or Review plan enabled). Keyboard: every control reachable by Tab in reading order, Esc closes and returns focus to the action that opened the sheet, Enter activates the default action only when ready, the checklist and the per-client cells move with arrow keys and Space toggles, focus lands on the first finding when blocked. Text size: usable at 200% and 400% scaling and with increased text spacing (TST-59), long names and paths wrap or ellipsize with the full text in the accessible name, status never by colour alone (icon, text and accessible name). Redaction: no secret value, no value length, no raw file text on the sheets or in accessible names (TST-70). No sketch is drawn here; step 4 draws it.
- Decided: 2026-12-19, product decision.
- Why: the Inventory screen already holds the MCP list and the Add plan review, so the sheets reuse its selection and review; states and keyboard rules repeat TST-53, TST-55 and TST-59 so the sheets pass the same checks. [agent]
- What breaks if ignored: a sheet that shows a finding's value, or that cannot be used by keyboard, fails TST-S5 or TST-53.
- Evidence: planned: `crates/ams-ui/ui/setup.slint`, `crates/ams-ui/src/setupctl.rs`, `crates/ams-ui/src/tests/p7.rs`.

### AMS-D139: An import is a queue of one-server Add plans; a multi-server single write is Backlog

- Decision: amends the wording of AMS-D135 on `one Add plan per target client holding the chosen servers (one file write, one snapshot, one Restore point)`. The engine plans one artifact per target file (`Item::Add` holds one artifact and the adapter planner takes one add intent), so an import of several servers is a queue of Add plans, one per server: each has its own review, confirm token, snapshot, write and Restore point. `WritePlanRequest::AddFromSetup` keeps the list of picks; the service plans the first pick and the caller applies it and sends the rest again, so each plan is built over the file as the earlier plan left it. The sheet shows the queue as n of m and stops at the first refusal; a Restore returns one server at a time. Every other rule of AMS-D135 holds unchanged (the checks in order, the version gate, the fingerprint precondition, the conflict choices, no stored secret, Read-only mode, no write on an unconfirmed plan). TST-67, TST-68 and TST-69 are proved for one server per plan.
- Decided: 2026-12-19, build decision.
- Why: the engine write path is proved for the six rows; a chain of several artifacts over evolving candidate bytes would change that path and leave the post-write check with the last plan output only, a risk the slice does not justify. [agent]
- What breaks if ignored: a worker reads AMS-D135 literally and changes the engine and the adapter planners to hold several artifacts in one write.
- Rejected: a chained plan of several servers in one write (engine change, weaker verification); one server per plan with the sheet looping silently, because the user must see each review. [agent]
- Evidence: `crates/ams-bin/src/app/setup.rs` (`create_import_plan` plans the first pick), `crates/ams-bin/tests/setup_journeys.rs`; a multi-server single write is a Backlog item.

### AMS-D140: The setup file sheets: one-scroll Export, four-step Import with a queue line, the entry points and the conflict choices

- Decision: the Export sheet is one scroll (server checklist, output path, findings when blocked, result). The Import sheet is a stepper of four steps (File, Servers, Targets, Review) with a queue line "Plan n of m" on the Review step; a step opens only through Next, and Back goes one step at a time, so a step cannot be skipped. Entry points: Inventory has two secondary buttons, "Export setup file" and "Import setup file", for the MCP servers kind only and in both modes; the Clients page of a detected client that has no config yet (health Not configured, the case of "a client with no servers") shows an info block with "Import setup file" and that client is the preselected target. No Coverage link and no Activity row for an export are built. The conflict choices of a server are Keep target (default), Overwrite and Add as a renamed copy (named as the server plus -copy); merge and skip are not offered. The only new components are StepStrip (the four steps and the focusable step heading) and QueueLine (the text "Plan n of m" and m segments); every other part reuses the Inventory, apply review and Skills parts. The Review step shows the engine review of the plan (warnings, the exact file, snapshot, rollback) with its acknowledgements, Cancel takes the first focus, Apply stays inert until every warning that needs it and the file list are acknowledged, and Apply is inert with the words "Switch to Standard mode to apply" in Read-only mode (no plan is built then). A refused plan stops the queue and the plans applied before it stay applied; every applied plan lists a Restore button that opens the restore review. Focus: the step heading takes focus on every step, the first finding takes focus when an export is blocked, Escape closes a sheet and focus returns to the button that opened it. The file chooser is a port (FilePicker) that the host may lend; the product lends none yet (AMS-Q26 stays open), so the path field is the only way to name a file and no Browse button is shown.
- Decided: 2026-12-19, product decision on the sketched options.
- Why: Export has one decision (pick, check, save), so one list and one tab order keep every finding visible beside the servers; Import has five decisions and a long Review at 225 percent text, so one decision per screen keeps the page short and the queue its own step; two buttons in the action row need no new component. Merge needs a field-level rule that a one-server plan does not have. [agent]
- What breaks if ignored: a stepper that can be skipped reaches the Review without a target; an Apply offered before the acknowledgements breaks INV-3; a button disabled by colour or by absence hides its reason.
- Rejected: Export in two steps and Export with findings on the server rows (the findings would be far from the summary at large text); Import in one scroll (over two screens tall at 225 percent) and Import as a servers-by-clients grid (needs two layouts); a strip under the Inventory tabs for the two buttons (a new component, always on screen); a Coverage entry link and an Activity row for an export (outside AMS-D138); a merge choice. [user]
- Evidence: crates/ams-ui/ui/setup.slint, crates/ams-ui/src/setupctl.rs, crates/ams-ui/src/convert_setup.rs, crates/ams-ui/src/tests/p7.rs (31 tests) and akesetup.rs; light and dark renders of every state in docs/spikes/spk-10-slint-design/shots/ (*-p7-*.png). The two Inventory buttons sit in the heading row of the page, not under the filter row, so the row adds no height to the list at 225 percent text (collisions.rs stays green). WrapTabs gained an in-sheet switch so its choices stay usable while a sheet is open.

### AMS-D141: Release 0.3.0 carries the setup file and is published as one exe with a .sha256 file

- Decision: version 0.3.0 is the first release with the setup file of MCP servers (Phase 7). The GitHub release publishes `ams-0.3.0-windows-x64.exe` and `ams-0.3.0-windows-x64.exe.sha256`, not a zip; `cargo xtask package` still builds and verifies the zip, whose notes and readme say so. The release notes state what was not run: the setup file sheets in a real window, a real import into a client, a native file chooser (the sheets take a typed path), a clean machine without the Visual C++ redistributable and the other deferred virtual-machine rows. No upgrade check from 0.2.0 to 0.3.0 is claimed in the source; the packaging step records its result.
- Decided: 2026-12-19, release step 1 (source, notes and the full check; no push, no tag).
- Why: the 0.2.0 notes claimed only what was run, and the same rule holds for 0.3.0; an exe with a hash file is what the release page offers, so the shipped text must not tell the reader to unzip it. [agent]
- What breaks if ignored: a release note that claims an upgrade check or a window check that was not run, or tells the reader to unzip a single exe.
- Rejected: claiming the 0.2.0 to 0.3.0 upgrade in the source before the packaging step runs it. [agent]
- Evidence: `Cargo.toml` version, `xtask/package/RELEASE-NOTES.txt`, `xtask/package/README.txt`, the full `cargo xtask check` of this commit (stage results in the Phase 7 exit status of the roadmap are from the UI head).

## Open questions
### AMS-Q4: Application shell and lifecycle

- Options: Single-instance via named mutex or crate; native dialogs via a dialog crate or Slint-only dialogs; tray or no tray; clean shutdown signal; refuse or warn when elevated; window state persistence
- Recommendation: No tray; own single-instance module; refuse an elevated start; persist window geometry; one shutdown path.
- Evidence, Phase 1 build (2026-12-17): the elevated start refusal, the second-start hand-over that brings the first window to the front, geometry persistence (restored only when it fits the virtual screen) and one shutdown path are built and tested headless (`crates/ams-ui/src/tests/host.rs`, `crates/ams-bin/tests/shell.rs`); the real-window test `real_window_restores_its_geometry_and_comes_to_the_front_on_a_second_start` passed on the reference host in 4.09 s (run once with the product owner's approval, AMS-D69); tray and two logon sessions of one user are not built.
- Evidence so far: one shutdown path exits 0 from the Quit button, window close and minimized close (SPK-1 P1.3, 25 timer-driven exits). The single-instance module is decided and proven without a window (AMS-D69; SPK-3 P18).
- Missing: elevated start refusal, raising and focusing the first window (needs a visible window), geometry persistence and tray proofs (SPK-1 P1.10, not run); closing the main window with the About window open; two logon sessions of one user (`Local\` is per session). All are Phase 1 work in the application scaffold; the elevated run is re-checked at GT-10.

### AMS-Q6: Process model

- Options: Single process with threads; separate worker executable for risky work (skills operations, MCP tests); helper process per mutating operation
- Recommendation: Single process; the skills runner is already a child under a job object. Weigh crash isolation against complexity.
- Evidence so far: SPK-3 P9 shows a runner child under a job object works.
- Missing: this is a design choice with no proof that distinguishes the options.

### AMS-Q16: Slint component set and enforcing the component API rules

- Options: Standard widgets with one built-in style; fully custom components; mixed; a shared design-system module; separate components with no mutation callbacks for the instruction screen; view-model structs that carry only redacted strings; tests that enumerate a component callbacks
- Recommendation: Standard widgets for basics (`LineEdit`, `TextEdit`, `ListView`, `ScrollView`), own components for the rest (including check box, switch, progress bar and combo box, AMS-D46), a design-system module, redaction by crate graph.
- Evidence so far: the sketches compile (SPK-10 proof 1: 13 files, 11 kinds of fix, no construct dropped) with 40 building blocks and 5 globals, 43 after AMS-D46; the crate-graph half is shown (SPK-2 P4 fault e, SPK-5 P5-15); TST-54 (Instructions offers only "Copy redacted summary" and "Open source location"), TST-55 (6 states, glyph paths distinct) and TST-56 (231 trees, 28,557 strings, no value-like string) pass (SPK-10 proof 8).
- Second pass (2026-12-16, headless, AMS-D50): the three replacement components are built and tested (AMS-D46; 43 building blocks and 6 globals); TST-56 now scans 31,807 strings over 231 trees; the per-screen proposal in `docs/spikes/spk-10-slint-design/results.md` is Keep for 10 rows (Compare with one Discuss), Revise for Clients, Inventory, Skills and Settings, and Revise (shared) for the breadcrumb and text spacing.
- High-contrast check of the drop-down (2026-12-16): the fluent `ComboBox` failed and `AmsCombo` passes (AMS-D46); the other standard widgets are not checked in the high-contrast set.
- Missing: run-time enumeration lists buttons, not callbacks, because Slint has no run-time list of a component's callbacks; the Revise items of the accepted proposal table are tasks of the production phases (AMS-D64).

### AMS-Q17: Accessibility implementation and test method in Slint

- Options: Slint accessibility properties over the platform bridge to UI Automation; manual checks with Narrator and NVDA; Accessibility Insights for Windows; keyboard-only scripts; custom grid navigation code
- Recommendation: Slint accessibility properties with a custom grid that has list semantics plus a plain-table alternative, own high-contrast detection and token set, UIA-tree tests in the check command and a manual pass per Slint minor release; fix or defer, with a recorded reason, the findings below.
- Evidence so far (Slint 1.19.1): SPK-1 UIA tree, live region event, no keyboard trap in the raw editor. SPK-10: keyboard walk 22 of 22 passes after fixes; the grid cell is a `ListItem` with a full sentence name and `PositionInSet` 1 to 24 of 24; live settings polite (1) and assertive (2) exist; high-contrast flag read by `SystemParametersInfoW(SPI_GETHIGHCONTRAST)` is implemented and reads false on the reference host.
- Second pass (headless, AMS-D50; SPK-10 `results.md` second pass, SPK-9 `slint-a11y.md`): fixed: focus returns to the invoker in 12 of 12 cases; the page behind a sheet reports disabled (0 enabled controls outside four sheets); `row-h`, `cell-h`, `button-h` and eight more tokens scale with `text-scale` (grid cell 108.0 px and button 99.0 px at 2.25); a disabled action reports `accessible-enabled` false with its reason in the description and as visible text; cards toggle on Enter, Space and the accessible actions. Spacing tokens `letter`, `line-factor` and `space-scale` exist (the first pass wrongly said Slint has no line-height property, AMS-D57).
- Decided: landmark types are deferred and the page behind a sheet is disabled, not hidden (AMS-D55).
- Findings still open: headings have no UIA level and the dialog flag and inherited live setting were not re-read in the second pass (they need a Windows UIA client on a real window); an assertive panel passes its setting to every descendant; a conflict `ComboBox` reports no expanded state (stays false while the popup is open); WCAG text spacing and text size 2.25 now leave 0 collisions on all nine routes tested, with word spacing a documented toolkit limit (AMS-D66, closing AMS-Q65 and AMS-Q66); the raw diff pane is decided to be a focusable, keyboard-scrollable region and its keyboard proof passed (AMS-D65).
- Missing: Narrator and NVDA transcripts (blocked by the host), Windows contrast themes (blocked), real display scale changes (blocked), a snapshot at display scale other than 1.0 (AMS-Q68).

### AMS-Q19: How to resolve the active VS Code profile paths

- Options: Read VS Code profile metadata files; call the editor command line; probe candidate profile directories; accept a user-chosen profile path; mark unresolved as unknown
- Recommendation: List every candidate `mcp.json` (default plus one per profile that has one), label each by profile name, keep "active" unknown unless the user picks one, never merge candidates.
- Evidence so far: `%APPDATA%\Code\User\globalStorage\storage.json` lists `userDataProfiles` and `profileAssociations` but not the profile a running window uses; one extra profile exists on the reference host and has no `mcp.json`.
- Missing: whether a profile without its own `mcp.json` inherits the default one (needs the editor launched with two profiles, SPK-7 section 11.4).

### AMS-Q23: Table, matrix and large-list implementation

- Options: StandardTableView; ListView with a custom row; a custom grid; a paged model
- Recommendation: A custom grid for the matrix with a plain-table alternative; `StandardTableView` only for plain lists.
- Evidence so far: `StandardTableView` exposes no row, cell or header elements (SPK-1 P1.6, A8). The custom grid is built (SPK-10): roving focus with Tab entering at one cell, arrows, Home, End, Ctrl+Home and Ctrl+End pass (proof 3 steps 7 and 8), each cell is a `ListItem` with `PositionInSet` and `SizeOfSet`, narrow layouts fall back to a list with surface headings at 640 logical px.
- Second pass: the grid keys and the roving tab stop (Tab enters at one cell, the next Tab leaves, Shift+Tab returns, Right, Down, End, Home, Ctrl+End, Ctrl+Home, Up at the top, Enter opens the comparison) pass headless (SPK-10 steps S7 to S9; `docs/spikes/spk-01-slint-foundation/headless.md` P1.6); `StandardTableView` was not retested.
- Missing: a screen reader reading the cells (blocked by the host); at 320 logical px the banner clips the breadcrumb and chips.

### AMS-Q26: UI platform helpers (clipboard, open in explorer, file dialogs, notifications)

- Options: arboard or the Slint clipboard; opener or ShellExecute via the windows crate; a dialog crate; in-app notifications only
- Recommendation: `arboard`, `rfd`, `windows` calls and in-app notices; the clipboard payload is redacted by default (INV-18).
- Evidence so far: the clipboard is decided and proven without a window (AMS-D67; SPK-9 `clipboard.md`, `arboard` 3.7.0 pinned); `arboard` is also pulled in by the Slint backend.
- Missing: a run of `rfd` (file dialogs), the open-in-explorer call and notifications (SPK-1 P1.8, not run; they open windows); whether Windows clipboard history skips an item that carries the history exclusion format (deferred to GT-09).

### AMS-Q27: Localization

- Options: Slint translation macro with gettext catalogues; English only for MVP; a string table in Rust
- Recommendation: English only for the MVP, `@tr()` for every UI literal, strings built in Rust go through one `strings` module.
- Evidence so far: `@tr()` (plain, plural and context forms) compiles with `slint!` on 1.19.1 and returns the source strings with no catalogue loaded (`docs/spikes/spk-01-slint-foundation/headless.md`); the SPK-10 sketch uses plain string literals in 0 of its 14 `.slint` files, so the `@tr()` rule has to be applied when production screens are written.
- Missing: a catalogue build (no `.po` file or `gettext` feature was built) and confirmation of English-only.

### AMS-Q36: Which roots Raw Config and custom paths may open

- Options: Adapter-declared roots only; adapter roots plus user-approved custom roots recorded in settings; an explicit allow-list per surface
- Recommendation: Recommendation: adapter-declared roots plus custom roots the user approves once and AMS records; confirm with the owner.

### AMS-Q40: File watching versus recheck-only drift detection

- Options: notify with a debouncer; polling with hashes; recheck at plan and apply time only (no watcher in MVP)
- Recommendation: Recommendation: recheck at scan, plan and apply in MVP and add a debounced watcher as the P1 drift epic; confirm in Phase 1.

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
- Fixed in the second pass (headless, AMS-D50, AMS-D55): focus returns to the invoker in 12 of 12 cases through the `Nav.invoker` handshake; the page behind the sheet reports disabled (0 enabled controls outside the four sheets) but stays in the tree because Slint 1.19.1 has no property that hides a subtree.
- Missing: a screen-reader session on the sheet (blocked by the host), which decides whether a disabled page behind the sheet is acceptable or whether the sheet needs another form. Split from AMS-Q15 when AMS-D26 closed the design direction.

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

### AMS-Q63: Log queue policy

- Options: The `tracing-appender` default lossy queue (128,000 lines); backpressure with `lossy(false)`
- Recommendation: Backpressure for the audit-relevant log and a counted drop (`error_counter().dropped_lines()`) reported at shutdown if the lossy queue is kept.
- Evidence so far: with 1,000,000 events from 4 threads the lossy queue finished in 1.17 s and dropped 644,074 lines, `lossy(false)` finished in 4.54 s and dropped none (SPK-9 S8 3a and 3b); a hard kill loses the queued tail either way.
- Missing: a decision on whether dropped log lines are acceptable for a personal tool.

### AMS-Q64: Semantic differ and side-by-side scroll sync

- Options: An own semantic differ over the normalized MCP and skill models that speaks in fields; side-by-side panes over one model with hatched padding and bound scroll positions, or unified only
- Recommendation: Own semantic differ plus the raw `similar` diff of AMS-D45; side-by-side with bound scroll positions after the Compare page layout gives the diff more than one row.
- Evidence so far: the raw diff scrolls smoothly at 5,000 lines in the unified pane (AMS-D45). The Compare page layout is fixed (semantic list 372 px high at 1280 x 800), and the side-by-side scroll sync passes headless: on Compare, Raw, side by side, 400 synthetic lines, the right pane's `content-y` equals the left's at all 12 notches (-120 to -1,440 px), scrolling the right pane moves both, both stop at the same end position, and 25 rows are laid out per pane (SPK-10 second pass item 4). Row height is 32 px at 100 percent text.
- Missing: no proof covers the semantic differ itself; GPU frame pacing of the side-by-side panes. Split from AMS-Q24 when AMS-D45 closed it.

### AMS-Q68: Snapshots at display scale other than 1.0

- Options: keep the headless snapshots at scale 1.0 and take one real-window capture per scale in a throwaway session; work around the testing backend by sizing the window to the scaled size; wait for an upstream fix and re-test at each Slint patch release
- Recommendation: keep headless snapshots at 1.0, take one real-window capture per scale in a throwaway session (the first-pass 200 percent crop stands), and re-test the testing backend at each Slint release.
- Evidence so far: at a scale factor other than 1.0 the testing backend of Slint 1.19.1 sizes the snapshot buffer from the unscaled window and the software renderer panics (`buffer of size 1024000 with 1280 pixels per line is too small to handle a window of size 2560x1600`); layout, keys and the tree work at any scale (SPK-10 `results.md` second pass item 1).
- Missing: a real-display capture at 150 and 200 percent (blocked in the blocked-by-host table) or an upstream fix.

### AMS-Q73: Automatic proxy detection (WPAD) and a run behind a real proxy

- Options: keep the fixed per-user setting and the environment variables only (AMS-D71); read the "Automatically detect settings" flag (`DefaultConnectionSettings` under the Internet Settings connections key) and tell the user that automatic detection is not followed; resolve WPAD through WinHTTP (`WinHttpGetProxyForUrl`).
- Recommendation: read the flag and show a clear message when it is on and no fixed proxy is set; no script execution.
- Evidence so far: `netproxy.rs` reads `ProxyEnable`, `ProxyServer`, `ProxyOverride` and `AutoConfigURL` and not the automatic detection flag; on the reference host `ProxyEnable` is 0 and the WinHTTP setting is direct access.
- Missing: a run behind a real per-user proxy and on a network that answers WPAD (none on the reference host).

### AMS-Q74: How unknown top-level keys of a Kiro `mcp.json` are reported

- Options: ignore them (today); list them as unknown fields of the source; a warning note on the source.
- Recommendation: list them as unknown fields of the source, so a later writer knows they exist and must keep them.
- Evidence so far: the shared MCP JSON reader lists unknown members of a server and flags a repeated top-level key (`DuplicateKey`), but an unrelated top-level key (fixture `kiro/mcp/cases/unknown-field`) is not reported anywhere in the inventory.

### AMS-Q75: Following a Windows appearance change while AMS runs

- Options: read the appearance once at start (today); poll the registry values; listen for `WM_SETTINGCHANGE` and `WM_SYSCOLORCHANGE` in the window procedure.
- Recommendation: listen for the setting-change messages once the window integration needs a native hook; until then read at start.
- Evidence so far: `ams_platform::hostenv::read_appearance` reads `AppsUseLightTheme`, the high-contrast `Flags`, `TextScaleFactor` and `MinAnimate` at start and the mapping is unit-tested; the real Windows switches (contrast theme, text size) were not changed on the reference host, and the high-contrast system colours are not mapped onto the tokens.
- Missing: a run with a Windows contrast theme and a changed text size (VM or a person at the machine, AMS-D63).

### AMS-Q76: Which folders a custom scan folder may name

- Options: only folders below the profile or the roaming data folder (today, stored as `$HOME/...` or `$APPDATA/...`); any absolute folder on a local drive, stored as a new path token form; any folder including network shares.
- Recommendation: decide together with AMS-Q36; keep the profile-only rule for Phase 1.
- Evidence so far: `add_custom_folder` refuses a folder outside the profile with `AMS-APP-006`, a relative path, `..`, a reserved name and a duplicate; the store's path tokens cannot hold a drive letter (`custom_folder.path_token` CHECK).

### AMS-Q86: A test-only switch that redirects or disables the profile scan, for a real-window check of the setup sheets

- Options: a test-only environment switch read by the debug build that points the scan at a sandbox profile; a test-only switch that disables the scan and starts with an empty inventory; no switch, and the sheets stay proved on the Slint testing backend only.
- Recommendation: the redirect to a sandbox profile, compiled into debug builds only, so a window shows real sheets over fixture data and no real client file is read.
- Evidence so far: the sheets pass keyboard, focus, text scale 2.25 and narrow layout on the testing backend (`crates/ams-ui/src/tests/p7.rs`); the debug exe finds the profile through the known-folder API, so a start scans the real profile, including client files that must not be touched while agents run.
- Missing: the switch itself, one real window run of the Export and Import sheets over a sandbox, and a new yes from the owner for the run.