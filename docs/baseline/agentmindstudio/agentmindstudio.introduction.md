---
baseline_schema: "3.1.0"
pack: "agentmindstudio"
document: "introduction"
status: "active"
updated: "2026-12-19"
code_ref: "a877e2d"
---

# AgentMindStudio (AMS) - Introduction

Product charter, domain model, capabilities, client surfaces and constraints of AgentMindStudio, a Rust + Slint desktop product for Windows. Status words used everywhere in this pack: planned (not built), implemented (code exists), verified (evidence exists), supported (discover, parse, validate, plan, write, re-read and restore all verified). The product workspace at the repository root holds the Phase 1 read-only foundation (implemented and verified on the reference host; see the roadmap Phase 1 exit status). The Phase 0 spikes (workspaces under `spikes/`, results under `docs/spikes/`) produced evidence for the technical choices; the decisions drawn from it are AMS-D22 to AMS-D69 in the hallucination document, and AMS-D70 to AMS-D77 record what the Phase 1 build settled. Statements below are requirements or assumptions unless a decision or a proof is cited.

Where each topic lives: decisions, open questions and rejected options in `agentmindstudio.hallucination.md`; architecture, safety invariants, threat model and test scenarios in `agentmindstudio.sourcecode.md`; user flows, screens, diff behaviour and accessibility in `agentmindstudio.useguide.md`; phases, gates and next action in `agentmindstudio.roadmap.md`.

## 1. Product

### 1.1 Purpose, problem, promise

- Vision: give an AI-heavy developer one trustworthy desktop workspace to see what every AI client uses, reuse a capability across compatible clients, and safely understand or reverse every change.
- AMS is a local-first desktop control plane for understanding and deliberately changing global (user-level) AI development configuration across several AI harnesses.
- Problem 1: MCP servers, skills, instructions, rules and related settings are scattered across files and folders that are hard to inspect safely.
- Problem 2: moving to another AI client means rebuilding the same setup by hand.
- Problem 3: each client has different schemas, precedence rules and storage locations; even one client's global configuration can be split over several files and directories.
- Problem 4: the `skills` command-line family (`npx skills ...`) is CLI-centric and lacks a desktop workflow for find, list, install, use, update, remove and init.
- Promise: before any write the user can answer (1) what does each supported client currently have, (2) how and why do two clients differ, (3) exactly what will change and how can it be restored.
- Success condition: a developer can reconcile or move a configuration intentionally without learning every client file format, while keeping client-specific differences and a reliable recovery path.
- Position: a safe local configuration control plane, not a universal converter and not a file copier. The differentiator is trustworthy visibility and controlled portability: see every layer, understand effective behaviour, preview compatibility, apply intentionally, recover confidently.
- Sync is never raw file copying. It needs a normalized inventory, client-specific semantics preserved through per-client adapters, a preview of every change, secret protection and rollback.
- Desired outcomes: cut time to configure a new AI client from hours to minutes; make hidden configuration layers visible; prevent silent data loss, malformed config and secret exposure; make reusable AI capabilities portable assets rather than client-owned files; let users manage skills safely without remembering CLI syntax.

### 1.2 Actors

| Actor | Description | Phase |
|---|---|---|
| Multi-client AI developer (primary) | Uses several AI coding clients, experiments with MCP servers and skills, wants portability without hand-editing JSON, JSONC, TOML, YAML or Markdown. Jobs: understand what is installed and active; reuse a capability in another client; install or remove a skill safely; diagnose why a client does not see a configuration; roll back an unsuccessful change. | MVP |
| Skill or configuration curator (secondary) | Maintains a personal or team-approved collection of reusable skills, instructions and MCP templates. | MVP |
| Team administrator (future) | Defines approved sources, policies and bundles. Not in MVP, but the domain model must already distinguish managed (policy) layers from writable user layers. | Post-MVP |

### 1.3 MVP boundary

- Platform: Windows-first desktop application, single local user, local-only data, no elevation. Path resolution, process execution, credential storage, atomic write and packaging sit behind portable interfaces so macOS can be added later without replacing the domain or adapter model. Linux only if demanded.
- Scope: global/user configuration only. Never scan repositories or drives for project-scope configuration. Discovery is limited to known client roots plus explicit custom global roots the user adds.
- MVP harnesses: GitHub Copilot, Codex, Kiro, Kilo Code. Other clients (Claude Code, Cursor, Cline) arrive later through adapters.
- Copilot is two distinct surfaces in the writable MVP: Copilot CLI and Copilot in VS Code. Each has its own sources, capabilities, fixtures and bindings; only their user/global sources are managed.
- Surfaces modelled per harness: Codex (desktop app, CLI, IDE extension); Kiro (IDE, CLI); Kilo (CLI, VS Code extension, JetBrains plugin); Copilot CLI; Copilot in VS Code.
- Artifact types: MCP servers and Agent Skills are readable and writable; instructions/rules are read-only (inventory, activation and precedence classification, coverage, semantic diff).
- Core actions: detect, inventory, compare, and manually apply reviewed one-time MCP/skill synchronization with dry-run, conflict handling, snapshot, verification and rollback; UI workflows for the supported skills-CLI commands; a structured editor for common fields plus an advanced Raw Config editor that passes through the same safety pipeline; local metadata and audit history.
- Structured UI is primary; Raw Config is an advanced escape hatch.
- Local-first: no account and no cloud backend required.
- Licences: the UI toolkit is Slint under the Slint Royalty-free License 2.0, so every release package carries its text and an About dialog shows the `AboutSlint` widget (`AMS-D22`); the AMS code is Apache-2.0 and `LICENSE` at the repository root holds the text (`AMS-D23`).
- Distribution: a public GitHub repository; release artefacts, a portable zip, on GitHub Releases; builds are not code-signed, so users see the Windows "Unknown publisher" prompt once; each GitHub release attaches a `.sha256` file with the hash of its zip, and the zip holds no checksum file (`AMS-D24`, `AMS-D41`).
- Updates: notify-only. A user-triggered "Check for updates" action compares the running version with the latest GitHub Release and opens the release page; there is no background network call and no self-update (`AMS-D25`, FR-UPD-1).

### 1.4 Non-goals for MVP

- No continuous background reconciliation or automatic multi-client sync. Default is one-time synchronization; auto-sync for explicitly selected clients and assets is a later capability (it creates ownership and loop conflicts).
- Do not treat every difference as an error or drift to repair.
- Do not normalize credentials across clients.
- No project-scope scanning or management.
- No self-update, no background network call and no team policy management.
- Not an AI chat client or model router.
- Do not synchronize authentication sessions, API keys, conversation history, caches or telemetry data.
- Do not edit enterprise-managed policy.
- Do not promise that every client feature has an equivalent in another client.
- Never run scripts bundled in downloaded skills automatically.
- Do not replace each client's native settings UI for unrelated preferences.

### 1.5 Deferred (post-MVP) list

Automatic sync between selected clients and assets; instruction create/edit/sync/remove/conversion and Raw Config writes for instructions; project-scope discovery; named portable profiles and encrypted export bundles; additional harness adapters (Claude Code, Cursor, Cline); hooks, agents, prompts, plugins, model/provider settings, permissions; encrypted cloud or Git sync; team policy and managed catalogs; paid or foundation code signing and self-update (rejected for now, `AMS-D24`, `AMS-D25`); macOS then Linux.

### 1.6 Success metrics (hypotheses, never validated)

| Id | Target | Status |
|---|---|---|
| MET-1 | Median time from first launch to a complete inventory: under 60 seconds on a typical developer machine | unverified target |
| MET-2 | Median time to synchronize one compatible MCP server or skill to another client: under 2 minutes | unverified target |
| MET-3 | At least 95% of supported write operations complete atomically or restore the previous state automatically | unverified target |
| MET-4 | Zero secret values in exported bundles by default | unverified target |
| MET-5 | At least 80% of discovered artifacts display their effective scope and source layer correctly in supported clients | unverified target |
| MET-6 | At least 70% of pilot users complete a first skill installation without opening a terminal | unverified target |

The targets are proposals. Whether to adopt them as release criteria is `AMS-Q47`.

## 2. Assumptions to verify

Each row is stated plainly and is unverified until the gate named in `agentmindstudio.roadmap.md` passes. The probing gate for client facts is GT-03.

The reference host is the development and test host of this repository: Windows 11 Pro 23H2 (build 22631) x64, 8-core AMD Ryzen 7 6800H laptop CPU, integrated AMD Radeon GPU, 24 GB RAM. The host has two GPUs: the integrated AMD Radeon Graphics (drives the 1920x1080 display, driver 31.0.12024.2005) and an NVIDIA GeForce RTX 3050 Laptop GPU with 4 GB (render offload only, no display attached, driver 32.0.15.6607). Results recorded before the hybrid-GPU proof (SPK-1 section 17) used the integrated GPU only. The host has no hypervisor enabled (no Hyper-V management service, no Windows Sandbox, no third-party hypervisor) and enabling one needs administrator rights and a reboot; free disk is 22.7 GB on the system drive and 4.7 GB on the data drive, below what a Windows 11 VM needs (about 40 GB plus a 6 GB image), so the proofs that need a virtual machine are deferred (AMS-Q70). Measured and observed facts in the repository are stated as facts on the reference host.

| Id | Assumption | What breaks if false |
|---|---|---|
| ASM-1 | One local Windows user acts on their own global configuration paths with no elevation. | Elevation or multi-user paths change discovery and write rules. |
| ASM-2 | The most valuable portable assets are MCP servers, skills and instructions. | MVP targets the wrong mix. Validate by ranking setup-transfer pain with users. |
| ASM-3 | Configuration can be safely round-tripped with the chosen parsers, including comments and unknown fields. | Writes damage hand-maintained files. |
| ASM-4 | Manual reviewed operations are enough for MVP. | Auto-sync moves earlier. |
| ASM-5 | The chosen skills runner stays usable behind guarded semantic checks despite incomplete structured output; the isolated compatibility spike repeats for every candidate version and wrapper change. | The skills workflow cannot be trusted. |
| ASM-6 | Client versions can be detected reliably by comparing executable, extension, package and config markers. | Version-based capability decisions are wrong. |
| ASM-7 | Secret fields can be identified without resolving their values. | Export and diagnostics may leak. |
| ASM-8 | An unsigned portable zip from GitHub Releases runs on a clean Windows machine, including one without the Visual C++ redistributable because the build links the C runtime statically (`AMS-D113`). On the reference host the zip runs from a path with a space with exit code 0; a clean-VM run is deferred (it needs a virtual machine, AMS-Q70). | Users cannot start the release, or the unsigned prompt blocks them. |
| ASM-9 | Every client fact in section 5 (paths, formats, precedence, reload behaviour, shared sources) holds on a real install on the reference host. | Adapters read or write the wrong place. |
| ASM-10 | A skill manifest with a byte-order mark before the front matter can be missed by some client or runner discovery; AMS must tolerate or flag it. | Skills appear missing or malformed with no explanation. |

## 3. Domain model

Vocabulary is the product's own and is shown to users with plain-language explanations (see `agentmindstudio.useguide.md`).

### 3.1 Entities

| Entity | Meaning and key attributes |
|---|---|
| Harness | A product family: Codex, Kiro, Kilo, Copilot. |
| Surface | A concrete runtime within a harness: CLI, desktop, IDE, VS Code, JetBrains. One harness has several surfaces. |
| Client installation | One detected harness/surface installation with version, version evidence source (executable, extension, package, config marker), executable or extension identity, status, adapter id and the adapter's verified version range. |
| Config source | A resolved file or directory that one or more surfaces read. A resolved path is deduplicated so the same file is parsed and written once, while every consuming surface stays attached to it. |
| Config layer | One precedence level inside a source (user settings, managed policy, compatibility path, workspace). Has scope kind, precedence, path, format, ownership, writability, fingerprint and parse status. |
| Layer scope kinds | managed (organization or machine policy; never overwritten as user config); user/global (the writable scope); runtime/session/cache/auth (non-portable client state); plugin/extension-provided (owned by another package). |
| Artifact | An MCP server, skill, or instruction/rule discovered in a layer. Prompts, agents, hooks and settings are later artifact kinds. |
| Logical asset | Client-neutral identity that relates equivalent artifacts across clients. No file path and no credential value is ever its permanent identity. |
| Alias | A client-native name of a logical asset. One logical asset can carry several aliases. |
| Binding | The representation of one logical asset in one surface and layer: native identity, native fields, client-only extensions, credential binding, effective state, compatibility state, last observed fingerprint, and difference intent (unknown, intentional, pending review). |
| Credential binding | The client-specific environment values, headers, token references or named credential profiles attached to an MCP binding. Compared separately from structure; preserved by default; excluded from the endpoint fingerprint. |
| Secret reference / dependency | The name of a required environment variable or secure-store entry, never a value. Names may be portable; values and bindings are client-specific by default. |
| Adapter | Versioned per-client logic: discover, parse, validate, normalize, compare, plan write, render, validate output, post-write check, reload guidance. Adds a client without client conditionals in shared services. |
| Capability row | One declared capability per (surface, artifact, scope, schema evidence, client version evidence): read level and operations, write level and allowed operations, test capability (none, syntax, connection), reload behaviour, preservation guarantees, version evidence, schema evidence, limitations. A missing row means unknown, never supported. |
| Sync plan | Dry-run description of intended changes, conversions, conflicts, losses, secret dependencies, preconditions (observed hashes), created time and status. Valid only for the exact observed source hashes it contains. |
| Operation | One executed, audited domain action built from a confirmed plan. |
| Snapshot | An immutable, restorable copy of every affected path made before mutation, plus an index record (opaque key, relative path, hash, byte length). Bytes live on the filesystem, the index in the metadata store. |
| Audit record | Operation id, plan id, adapter versions, affected paths, before and after hashes, snapshot id, result, warnings, timestamp. Must drive rollback without storing secrets. |
| Observation | What AMS saw in a source at a time: hash, parse status, safe error codes, adapter and schema version that produced it. Informational; not a second live config. |
| Installed content and content reference | Physical skill content on disk and the set of bindings that retain it. Deleting content is blocked while any retained reference exists. |
| Intentional difference | A recorded user judgement that a difference between bindings is deliberate (for example a different credential profile). |
| Profile (post-MVP) | A named reusable selection of logical assets, such as "Core Dev", "Frontend", "AWS". Not an authoritative mirror and does not enforce config on clients. |
| Version and schema evidence | Per capability row: detected client version, how it was detected, verified range, confidence (verified, compatible, unverified, unknown), schema id, format, evidence reference. |

### 3.2 Identity rules

- MCP display names are aliases, not identity. The endpoint fingerprint is derived from transport type plus (remote transports) the normalized URL, or (local transports) the normalized command plus identity-bearing arguments. Credentials, environment values, headers, enabled state and client-only fields are excluded. The rules are in section 3.2.1 (`AMS-D39`).
- Two MCP bindings: same name and same fingerprint is the same logical MCP candidate (compare fields and bindings); same name and different fingerprint is a name collision (never auto-merge, show a semantic diff); different name and same fingerprint is a linked-alias candidate (link as one logical MCP with two aliases after review); different name and different fingerprint are different MCPs.
- Skill identity, in descending evidence: (1) recorded source/repository plus skill name plus pinned revision; (2) upstream manifest identity plus content fingerprint; (3) normalized content fingerprint when provenance is missing; (4) explicit user link. A folder name alone is never enough.
- Skill classifications: same identity with different content is version drift; same name with different provenance is a name collision (no auto-merge); different names with the same provenance and equivalent content is a linked-alias candidate; copied directories without provenance are a possible duplicate until confirmed.
- Instructions follow the same provenance/content approach, plus target path and precedence layer in the binding. Identity and drift relations exist for inventory, coverage and comparison only; instruction mutation is off.
- Duplicate detection uses stable identity and semantic similarity and never merges automatically.
- A shared path is an optimization and a relationship, not a reason to erase the surface model. Cross-harness sharing exists: the user skill root `$HOME/.agents/skills` is consumed by Codex, Copilot CLI, Copilot in VS Code and Kilo (and by the other agents the skills runner classifies as shared-root readers, 24 of 79 in runner 1.11.0); AMS shows them as readers of that folder, not as targets of their own (`AMS-D52`). Model sources per resolved path with all consumers attached, across harnesses.
- Linking aliases changes AMS metadata only; no native file is rewritten unless the user separately plans a rename. How aliases are persisted and displayed when one side is later renamed is open (`AMS-Q48`).

### 3.2.1 Endpoint fingerprint specification (AMS-D39)

Rule set version `fp_version = 1`. A pure function of its input and an injected `EnvSnapshot`: no filesystem, no `PATH` lookup, no network, no DNS. Credentials are not input. Output: `Fingerprint { version, quality: Normalized | Templated | Raw, canonical, hash }` or `Unfingerprintable { EmptyEndpoint | NoCommand }`. `canonical` is a compact JSON array of strings (non-ASCII as UTF-8, control characters as lower-case `\u00xx`); `hash` is SHA-256 over `"ams.endpoint.v1\n" + canonical`. Two fingerprints are the same endpoint only when version, quality and hash all match. A false split is cheaper than a false merge, so every ambiguity goes toward "different". Step N0 on every string: a string containing U+0000 is `Raw`; apply Unicode NFC. The transport sub-kind (streamable HTTP or server-sent events) is excluded and recorded as a field-level difference.

| Rule | Step |
|---|---|
| R1 | Trim ASCII whitespace; empty gives `Unfingerprintable(EmptyEndpoint)`. |
| R2 | A client placeholder (dollar-brace, `$NAME`, `%NAME%`, `{env:...}`, `{{...}}`) is not expanded: quality `Templated`, canonical `["remote-t", u]`. A `%NAME%` match whose name is exactly two hex digits is a percent escape, not a placeholder. |
| R3 | Parse with the WHATWG algorithm (`url` 2.5.9). A parse failure or a scheme other than `http` and `https` is `Raw`, canonical `["remote-raw", u]`. |
| R4 | Scheme and host lower-cased, internationalized host as punycode, IPv6 compressed lower-case in brackets; a trailing dot in a host is kept. |
| R5 | The network number is omitted when it is the scheme default (80, 443). |
| R6 | Userinfo dropped; a flag `credential_in_url` records that it existed. |
| R7 | Dot segments resolved, an empty path becomes `/`, percent escapes of unreserved characters decoded and the hex digits of the other escapes upper-cased; a trailing slash is kept. |
| R8 | Query pairs whose lower-cased decoded name is in `CRED_PARAMS` are dropped, the rest sorted by (name, value) and joined; no `?` when none remain. |
| R9 | Fragment dropped. |
| R10 | Canonical `["remote", "scheme://host[:number]path[?query]"]`. `localhost` is not equated with `127.0.0.1`, `http` not with `https`. |
| L1 | An empty command is `Unfingerprintable(NoCommand)`. |
| L2 | Trim the command and strip one matching pair of quotes. |
| L3 | A command with a backslash, a slash or a drive letter is a path: backslash becomes `/`, repeated `/` collapse, `.` segments drop, `..` stays, the longest leading token base (`$HOME`, `$APPDATA`) becomes the token as written and the remainder is lower-cased, a final extension in {exe, cmd, bat, com} is stripped. A bare name is lower-cased and stripped the same way; no `PATH` resolution. |
| L4 | `cmd` followed by optional `/d`, `/s`, `/q` and `/c` is unwrapped (depth 2); other shells are not. |
| L5 | Uninformative launcher flags dropped by the launcher table (below). |
| L6 | Flags in `CRED_FLAGS` dropped with their value (also `--flag=value`), and `NAME=VALUE` arguments whose name contains TOKEN, KEY, SECRET or PASSWORD. |
| L7 | Each remaining argument: an `http(s)` URL becomes its R3 to R10 canonical string; an absolute Windows path (`X:\`, `\\server\`, `~/`, `$HOME`) gets the L3 path rules without extension stripping; `%USERPROFILE%` and `%APPDATA%` are lower-cased as written, not mapped to tokens; anything else is kept, NFC only. Canonical `["local", c, [args]]`. |

Versioned data. `CRED_PARAMS`: token, access_token, api_key, apikey, key, secret, password, auth, authorization, sig, signature. `CRED_FLAGS`: --token, --api-key, --apikey, --secret, --password, --auth, --authorization, --bearer, --access-token. Launcher table: `npx` drops -y, --yes, -q, --quiet and strips a trailing `@version` or `@tag`; `pnpm` and `yarn` only in the `dlx` form with the same flags; `uvx` drops -q, --quiet and strips `==x`, `>=x`, `@x`; `node`, `python`, `python3` drop nothing; `docker` drops -i, -t, -it, --rm, --init and `-e` or `--env` with their value, keeps -v, -p, --name, -w, --workdir, --network with their value, takes the first remaining non-option argument after `run` as the image and strips `:tag` and `@sha256:...`. Server arguments after the package (a root directory, `--readonly`) are identity-bearing; environment values, server names and the working directory are not inputs. The launcher table is a proposal until real configurations are seen. The four SHA-256 vectors and the 35 cases F1 to F35 are in `docs/spikes/spk-06-parsers-roundtrip/spk-06-fingerprint-and-path-tokens.md` sections 2.6 and 4.1.

### 3.3 Drift, coverage, compatibility and status vocabulary

| Concept | Values |
|---|---|
| Drift types | missing binding; structural difference; version drift; name collision; alias difference; credential binding difference; unsupported field (seven, `AMS-D79`). A plan review names the drift types the plan fixes: an add of an entry the target lacks fixes a missing binding, an add over an entry of that name fixes a name collision, an update or a disable fixes a structural difference; remove, restore and Raw Config fix none. |
| Drift stance | Descriptive, not corrective. A drift record becomes a write only after the user selects an explicit operation and confirms its plan. Credential binding difference can be intentional and is never repaired by default. |
| Coverage states | present; missing; linked alias; conflict; incompatible; intentional override. Instruction coverage is informational only. |
| Sync compatibility per source-target pair | exact (portable, semantics match, normal confirmation); convertible (deterministic non-lossy conversion, show generated representation); partial (some fields or behaviour cannot be represented, strong warning and explicit field choices, never writes by itself); unsupported (no write); blocked (policy, permissions, version, malformed source or missing secret prerequisites; no write until resolved). Computed from behaviour, not file names or schema keys. |
| Support level on a capability | supported, read-only, unsupported, blocked, unknown. |
| Reload behaviour | none, automatic, reload window, restart client, new session, unknown. |
| Parse state of a source | valid, empty, malformed, unreadable, not found, unsupported schema, ambiguous (two config sources of one target are present, for example `kilo.jsonc` and `kilo.json`: the adapter reports both paths, the UI shows a conflict and writes to that target are blocked until resolved, `AMS-D29`). An empty instruction file is a warning, not a failure (`AMS-Q46`). |
| Client/surface status shown to users | Ready; Detected, not configured; Partially readable; Unsupported or unverified version; Permission blocked; Not detected. Final list is `AMS-Q45`. |
| Instruction activation modes (read-only classification) | always-on; path-conditional (file match or glob); manual/invoked on request; semantic/auto (applies when a description matches the task); agent-specific definitions; ordered reference (Kilo list order); override selection (Codex override file replaces the base file in the same directory). |

### 3.4 Normalized MCP shape

Name (native alias), source layer, transport (remote HTTP-style or local stdio-style), endpoint URL for remote, command plus arguments for local, enabled state (may be unknown), the list of credential references (names only: environment variable names, input-style placeholders, header token references), and a list of unknown or client-only fields that must survive round trips. The MCP list view shows transport, command or URL, arguments, environment-variable names, enabled state, source layer and tool policy (meaning of tool policy is open, `AMS-Q48`).

### 3.5 Business rules

1. Discovery is non-destructive.
2. No write without dry-run and explicit confirmation.
3. A client adapter may write only to paths it positively identifies and owns.
4. Managed, runtime, cache, authentication, session and history data are not portable user configuration.
5. Unknown fields are preserved whenever the serializer can do so safely; otherwise the operation is blocked or marked lossy.
6. Secret names may be portable; values and bindings are client-specific. Remote MCP tests never reuse discovered credentials automatically; the user picks a declared credential dependency.
7. Source formatting and comments are preserved when supported, especially JSONC and TOML.
8. Every mutation yields a verifiable result or a recoverable failure.
9. Client version and adapter version are part of compatibility decisions.
10. A logical asset's identity never depends on a file path or credential value.
11. Removing one binding never deletes shared physical content; uninstalling content needs a separate reference check and confirmation.
12. A same-name/different-endpoint conflict is never auto-resolved; a different-name/same-endpoint alias is never linked without review.
13. Live client files are the source of truth. The metadata store records observations and operations; it is not a competing active copy and never auto-reconciles files.

### 3.6 Mutation (operation) vocabulary

| Operation | Meaning | Must not |
|---|---|---|
| AddBinding | Create a representation of an existing logical asset in a selected target. | Change other client bindings. |
| UpdateBinding | Change selected portable or target-specific fields. | Replace target credentials unless explicitly selected. |
| DisableBinding | Keep definition/content but mark inactive where the client supports it. | Delete the asset. |
| RemoveBinding | Remove one client/surface reference. | Delete shared physical content still referenced elsewhere. |
| UninstallContent | Delete mutable installed content (a skill) after proving no retained binding needs it. | Fan out to every client implicitly. |
| RemoveEverywhere | Explicit multi-target plan of binding removals plus optional content deletion. | Run without target enumeration and a separate confirmation. |
| RestoreSnapshot | Restore bytes from a known operation snapshot and verify parsing. | Erase the audit record being restored from. |

- Conflict actions when planning a sync: keep target; overwrite target; create renamed copy; merge supported fields; skip. In diff screens: keep both; rename one binding; use left endpoint in right; use right endpoint in left; link as one logical MCP; keep separate; rename target alias.
- User-level actions named by the product map onto the seven operations (`AMS-D80`): create and duplicate are AddBinding; edit and enable are UpdateBinding; disable and remove are DisableBinding and RemoveBinding; skill install, update and remove are folder plans of the Skills screen (Phase 4, `AMS-D103`, `AMS-D104`), and UninstallContent is refused with a stable code until a content-reference store exists (`AMS-Q55`); export is deferred. Raw Config is a separate plan kind that runs the same pipeline and is not an operation.

### 3.7 Operation state machine and recovery

- Normal path: planned, confirmed, snapshotting, applying, verifying, succeeded. Any non-terminal state may go to failed when no safe retry or recovery exists. Terminal states cannot transition. Five transitions serve the engine (`AMS-D84`): confirmed to succeeded (a reapplied plan that changes nothing), snapshotting, applying or verifying to recovering (a failure inside the process after a side effect began starts the automatic restore at once) and recovery_required to failed (a recovery that cannot start).
- Startup classification: operations left in snapshotting, applying, verifying or recovering are interrupted and become recovery_required (stable cause code `AMS-ENG-016`, process interrupted; `AMS-D87`). planned and confirmed are not flagged because no filesystem side effect began. Recovery proceeds recovery_required, recovering, then recovered, partial_recovery or failed. A recovery attempt counter increments each time recovery starts. Raw exception text or file content is never stored.
- Recovery reports recovered or partial recovery explicitly and keeps the audit record. Rollback is itself fingerprint-checked, re-parsed, verified and audited.

### 3.8 What the metadata store holds and never holds

- Must record: installation, surface, resolved-source and layer topology; logical assets, aliases, bindings, content fingerprints; schema and capability evidence, parse status, safe error codes, intentional differences; reviewed plans and plan actions, operation state, affected paths, before/after hashes, result codes, snapshot index; schema version and upgrade history with a checksum per applied schema step; content references for the deletion guard.
- Must answer: which aliases are one logical MCP; is a missing item intentional, new drift or never supported; which bindings still use shared skill content; which hashes were previewed and confirmed; did a prior write crash after snapshot but before verification; which snapshot belongs to which operation; which adapter/schema version produced an observation.
- Must not record: client source bytes or normalized raw config documents; environment values, header values, tokens, passwords or any resolved credential; snapshot bytes; arbitrary process output, diagnostics or free-form failure payloads. For credentials keep only presence and a reference category.
- A changed already-applied schema step must stop startup (drift detection by checksum); schema steps run transactionally.
- Profiles are not in the first schema; add them later only if the post-MVP need is validated.
- The store is a control-plane graph and operation state machine, not row CRUD. Writes are domain operations with safety invariants.

## 4. Capabilities

Each row is a user-visible behaviour with acceptance criteria. "MVP" means the first release; writes arrive after the safe mutation engine (Phase 2 in the roadmap).

### 4.1 Client discovery and health (MVP, read-only)

| Id | Behaviour and acceptance criteria |
|---|---|
| FR-DISC-1 | Detect supported clients without asking the user to find config files. Acceptance: on a Windows test matrix the app detects Copilot CLI, Copilot in VS Code, Codex, Kiro and Kilo when installed; each is reported independently. |
| FR-DISC-2 | Discover the known global roots for the detected client version, including split roots (Kilo core config under the config dir, skills under a separate dot-dir), without scanning projects or drives. Acceptance: no recursive drive or profile scan exists anywhere. |
| FR-DISC-3 | Show client status using the status vocabulary of section 3.3. |
| FR-DISC-4 | Show which layers are active, their precedence, writability and whether a restart/reload is required after a change. |
| FR-DISC-5 | Let the user add a custom global path without replacing built-in discovery rules. |
| FR-DISC-6 | Detect Copilot CLI and Copilot in VS Code independently and show which user/global sources each consumes. A not-installed client is a valid state, not an error. |
| FR-DISC-7 | Profile-aware resolution: for Copilot in VS Code the active-profile MCP and instruction paths are resolved by asking VS Code (or an equivalent profile-aware resolution), never guessed from the default profile path. Mechanism open (`AMS-Q19`). |
| FR-DISC-8 | Ambiguity is reported, not resolved silently, for example both `kilo.json` and `kilo.jsonc` present in the Kilo global directory. |
| FR-DISC-9 | Preserve the fact that a path is a reparse point/symlink/junction (a Codex global `AGENTS.md` can be one). Do not follow it blindly; apply the filesystem safety rules. |
| FR-DISC-10 | Client version detection combines executable, extension, package and config-marker evidence. In read-only mode versions come from files only and no client process is started; a user-pressed "Check version" action may come later (`AMS-D78`). |

### 4.2 Unified inventory (MVP, read-only)

| Id | Behaviour and acceptance criteria |
|---|---|
| FR-INV-1 | Client-neutral inventory of MCP servers, skills and instructions with filters for client/surface, artifact type, global layer, status and compatibility. One row per logical asset with bindings beneath. |
| FR-INV-2 | Structured view plus an advanced Raw view; secret values redacted until the user explicitly reveals them. |
| FR-INV-3 | Explain the effective result when the same artifact exists in several layers; a shadowed artifact stays visible. Use client-native and plain-language terms. How the effective view is produced when only global scope is read is open (`AMS-Q51`). |
| FR-INV-4 | Detect duplicates by stable identity and semantic similarity; never merge automatically. |
| FR-INV-5 | Report malformed, inaccessible, orphaned and shadowed configuration without modifying it. A malformed source never crashes the scan. |
| FR-INV-6 | Every displayed item shows source path, scope, ownership and adapter confidence. |
| FR-INV-7 | Initial scan stays responsive and cancellable; large skill folders load metadata first and content on demand. |
| FR-INV-8 | Managed and plugin-owned layers are labelled separately from user-owned files. |

### 4.3 Coverage and drift (MVP)

| Id | Behaviour and acceptance criteria |
|---|---|
| FR-COV-1 | Cross-client coverage matrix per artifact type (MCP, Skills, Instructions) whose columns are Copilot CLI, Copilot in VS Code, Codex, Kiro, Kilo. Explicit missing bindings, for example "present in Kilo, missing in Copilot". |
| FR-COV-2 | Selecting a cell or row opens a comparison; coverage itself never applies, removes or repairs anything. A missing MCP or skill cell may offer "Review sync plan" only after the user selects targets; instruction cells never offer it. |
| FR-COV-3 | Structural difference and credential-binding difference are shown as separate indicators; coverage never deletes a client-only artifact or alters a credential profile just to equalize columns. |
| FR-COV-4 | Drift is shown for items changed outside AMS after the last scan ("Changed externally"); a pending plan is then invalidated. |
| FR-COV-5 | Drift detection after external edits needs file fingerprints and possibly watchers; watchers must debounce and avoid sync loops. Mechanism open (`AMS-Q40`). Priority P1. |

### 4.4 MCP management (writes after Phase 2 safeguards)

| Id | Behaviour and acceptance criteria |
|---|---|
| FR-MCP-1 | List MCP servers with the fields of section 3.4. |
| FR-MCP-2 | Create, edit, enable, disable, duplicate, remove supported user-scope MCP definitions, all through the mutation pipeline. |
| FR-MCP-3 | Validate schema and executable/URL prerequisites before write. |
| FR-MCP-4 | Optional "Test connection": first show the exact command, working directory, network target and required environment-variable names; require a separate explicit confirmation; show sanitized connection and tool-discovery results. Never implied by saving or syncing. Unavailable until its security tests pass (INV-27). It is deferred to Phase 6 (`AMS-D110`). |
| FR-MCP-5 | Convert common MCP fields across clients, surfacing every lossy or unsupported field. |
| FR-MCP-6 | Never display, log, export or copy a resolved secret by default. |
| FR-MCP-7 | Structure and credential binding are separate comparison dimensions; per-client environment values, headers, token references and credential profiles are preserved unless the user explicitly replaces them. |
| FR-MCP-8 | Same name and different endpoint fingerprint is a name collision, not auto-mergeable. |
| FR-MCP-9 | Different names with the same normalized URL or launch tuple are client-specific aliases of one logical MCP after review. |
| FR-MCP-10 | Enable/disable is offered only where the target client supports it. |
| FR-MCP-11 | The removal family stays separate in the UI: Remove from this client (binding only); Disable in this client (keep definition, deactivate where supported); Uninstall content (physical delete after proving no retained binding); Remove everywhere (enumerate every affected client, separate multi-target confirmation). |

### 4.5 Skill management (writes after Phase 2 safeguards)

| Id | Behaviour and acceptance criteria |
|---|---|
| FR-SKILL-1 | Display skill metadata, source, files, target clients, scope, validation state, and whether the directory name matches the manifest name where the client requires it. |
| FR-SKILL-2 | Preview `SKILL.md` and supporting files readably. |
| FR-SKILL-3 | Install, update, disable where supported, duplicate, export and uninstall a skill with an explicit target client and scope. |
| FR-SKILL-4 | Detect when one physical skill directory can be referenced by several compatible clients and when a copy is required. Prefer one shared directory only when the clients officially support it and the user understands the ownership consequence; otherwise managed bindings with explicit provenance. |
| FR-SKILL-5 | Preserve client extensions while distinguishing them from portable Agent Skills fields. |
| FR-SKILL-6 | Validate path traversal, symlinks, executable scripts and suspicious content before installation. |
| FR-SKILL-7 | Skill identity from provenance, manifest identity, revision and content fingerprint, never directory name alone. |
| FR-SKILL-8 | A manifest with a byte-order mark before the front matter is tolerated or flagged (ASM-10). |

### 4.6 Instruction intelligence (MVP, strictly read-only)

| Id | Behaviour and acceptance criteria |
|---|---|
| FR-INS-1 | Inventory global/user instructions with activation rules and precedence. Project instructions are out of scope. |
| FR-INS-2 | Distinguish always-on, path-conditional, manually invoked and agent-definition instructions. |
| FR-INS-3 | Provide read-only compatibility and semantic-difference outcomes; no cross-client conversion. Never imply that Copilot instructions, Codex `AGENTS.md`, Kiro steering and Kilo instructions are semantically identical. |
| FR-INS-4 | No create, edit, sync, remove, convert or Raw Config write for any instruction/rule source. Acceptance: the instruction views expose no mutation entry point; an automated check asserts it; Raw Config also refuses sources classified as instructions. |
| FR-INS-5 | Missing referenced instruction files (Kilo) and empty instruction files (Codex, Copilot CLI) are warnings, not hard failures. |

### 4.7 Cross-client synchronization (MVP, manual and one-time)

| Id | Behaviour and acceptance criteria |
|---|---|
| FR-SYNC-1 | Select a source MCP or skill and one or more target surfaces (global/user scope). Copilot CLI and Copilot in VS Code are separate targets. No target is selected silently. Instructions are excluded. |
| FR-SYNC-2 | Generate a dry-run plan before any write. |
| FR-SYNC-3 | Classify each target exact, convertible, partial, unsupported or blocked; unsupported targets cannot be forced through the normal flow. |
| FR-SYNC-4 | Show field-level differences and describe the semantic change in plain language. |
| FR-SYNC-5 | Offer the conflict actions of section 3.6. |
| FR-SYNC-6 | Snapshot every affected file and folder before mutation. |
| FR-SYNC-7 | Multi-file change is transactional where possible; otherwise restore the snapshot on failure. A failed target never leaves a partially written definition. |
| FR-SYNC-8 | Re-read and re-validate each target through its adapter after write; report reload/restart guidance per client. |
| FR-SYNC-9 | The audit record supports rollback without storing secrets and without treating intentional credential differences as repairable drift. |
| FR-SYNC-10 | Plans are idempotent: reapplying an already-applied plan yields no change. |
| FR-SYNC-11 | Existing target credential bindings stay unchanged unless the user explicitly selects replacement; endpoint replacement needs a target-specific preview and never copies or replaces credentials automatically. Missing secret dependencies are surfaced before apply. |
| FR-SYNC-12 | Capability acceptance: a portable MCP definition and a portable skill can be synchronized among supported target combinations through the UI without replacing target credentials by default; client-specific extensions survive round trips; unsupported fields block or warn per the compatibility contract; rollback restores the exact pre-operation state. |

### 4.8 Skills command center (MVP, after Phase 2 safeguards)

| Id | Behaviour and acceptance criteria |
|---|---|
| FR-MKT-1 | Search or accept a skills.sh source (owner/repository reference); show source, files and risk indicators before installation or one-time use. |
| FR-MKT-2 | Represent the supported `skills` commands as UI workflows: find, list, add, use (one-time), update, remove, init. Init creates a new `SKILL.md` template through a guided form. Command-to-operation mapping and the exact semantics of `use` are open (`AMS-Q48`). |
| FR-MKT-3 | Execute each operation through an argument-safe process runner or a compatible programmatic backend. The UI does not depend on human-oriented CLI text, so the backend can be swapped. |
| FR-MKT-4 | Show the exact command, working directory, destination, progress, exit code and sanitized output. Stream sanitized progress; support cancellation. |
| FR-MKT-5 | Show the telemetry state (anonymous CLI telemetry with an opt-out environment variable) before first use; let the user choose. To verify against the runner in use. |
| FR-MKT-6 | Never install, update or remove silently; require confirmation after preview and target selection. |
| FR-MKT-7 | Detect the prerequisite runtime and give an actionable message when absent. The product wraps the official skills CLI behind the gateway (`AMS-D42`). |
| FR-MKT-8 | Pin the runner version in product source and require an isolated compatibility spike before changing it. Never silently upgrade the pin. |
| FR-MKT-9 | Convert spawn, timeout, network, version, parse, contract-change and unexpected-write failures into stable error categories with actions retry, open diagnostics, copy issue report, cancel. Categories: runner unavailable, version mismatch, timeout, network failure, invocation failure, unparsable output, contract change, unexpected write. Never silently retry a mutation. |
| FR-MKT-10 | Never trust exit code alone: verify the exact binary version, expected output shape and the resulting filesystem state. |
| FR-MKT-11 | Mutating runner work runs in an isolated staging environment (own HOME, USERPROFILE, CODEX_HOME, working directory, package cache), then verified output is converted into a separately reviewed target plan; the runner is never pointed straight at active client roots for a production mutation. Content is inspected (file list, manifest, symlinks, executable content) before promotion. Cancellation or failure leaves no untracked partial target directory; incomplete installs are rolled back. |
| FR-MKT-12 | Hazards to design around, to verify on the runner chosen: a short `npx skills@<version>` form can be ambiguous while `npm exec --yes --package=skills@<version> -- skills ...` selects the pinned binary; `<subcommand> --help` is not guaranteed help-only (an `update --help` may perform a real update; an `init --help` may create a skill named `--help`); an unknown command may print an error yet exit 0. Never invoke a help flag on a mutating subcommand against real roots. |
| FR-MKT-13 | Acceptance: a new user can find, inspect, install, list, use, update, remove and initialize skills without a terminal; no skill script runs merely because a package was previewed or installed. |

### 4.9 Raw Config (MVP, advanced)

| Id | Behaviour and acceptance criteria |
|---|---|
| FR-RAW-1 | Advanced escape hatch for settings the structured UI does not expose. Open a global source, explicitly reveal sensitive values only if needed, edit with syntax validation and schema hints where available, review the generated diff, warnings and affected artifacts, confirm snapshot, save; AMS re-reads and reports whether the adapter still understands the file. Validation per format is open (`AMS-Q48`). |
| FR-RAW-2 | Raw editing never bypasses snapshot, external-change detection, validation, audit or rollback; it uses the same pipeline as structured edits, with stronger warnings than guided forms. |
| FR-RAW-3 | Sources classified as instructions are never raw-writable in MVP. |
| FR-RAW-4 | Unknown client version: allow read; warn "unverified version"; block a write only when the adapter cannot parse, preserve, validate or safely round-trip the observed format. Raw Config remains available with an advanced warning plus a snapshot. Which roots Raw Config may open (custom user-approved roots) is `AMS-Q36`. |

### 4.10 Backup, restore, audit (MVP)

| Id | Behaviour and acceptance criteria |
|---|---|
| FR-SAFE-1 | Immutable local snapshots before every write; snapshots cannot be disabled for normal writes in MVP. |
| FR-SAFE-2 | Restore preview, restore execution and post-restore verification. History view: pick an operation, review original and current fingerprints and the restore diff; if the file changed externally resolve that first; confirm; review post-restore validation. Rollback is an audited operation and never deletes the record it restores from. |
| FR-SAFE-3 | Audit records timestamp, user action, adapter version, affected paths, hashes, result, warnings. |
| FR-SAFE-4 | Retention keeps every snapshot younger than 30 days and at least the last 20 per target; the last known-good snapshot is never removed automatically (`AMS-D30`). Daily log files are kept for 14 days. |
| FR-SAFE-5 | A read-only mode performs discovery and analysis with no write capability; first launch starts in it. |
| FR-SAFE-6 | Mutation-engine acceptance: every write has a snapshot and audit record; injected failures leave the original config intact or automatically restored; reapplying an applied plan yields no additional change; rollback restores the exact pre-operation state; a documented recovery path exists for every mutating feature. |

### 4.11 Diagnostics and export (gated)

| Id | Behaviour and acceptance criteria |
|---|---|
| FR-DIAG-1 | Diagnostics export contains topology, versions, capability states, safe error codes and hashes; no configuration content and no secret values by default. Unavailable until its redaction tests pass. |
| FR-DIAG-2 | Crash reporting is opt-in and privacy-preserving (public release phase). |

### 4.12 Post-MVP capabilities (intent retained)

| Id | Intent |
|---|---|
| FR-PROF-1 | Backlog. Optional named profiles of logical assets; the need beyond client-to-client operations was not shown, so no profile is built (`AMS-D132`). |
| FR-PROF-2 | Phase 7 slice (`AMS-D133`, `AMS-D134`): export selected MCP servers to one versioned `.amssetup.json` file with a SHA-256 checksum, the tool version and the names of the secrets each server needs. Export is blocked if a detected plaintext secret or user-profile path would be included; the finding names server and field and never the value. Authentication state, sessions, caches, histories and logs never go into the file. Backlog beyond the slice: skill and instruction content, portable content with per-file checksums, provenance beyond the tool version. |
| FR-PROF-3 | Phase 7 slice (`AMS-D135`, `AMS-D136`): import reads the file as a read-only source, checks the format number, the checksum and the limits, shows each server with its secret names and its compatibility per client, and applies only through the normal Add plan with snapshot and Restore, never straight into active config, for the six proved MCP rows. Backlog beyond the slice: a staging area and an upgrade path for older format versions (one format version exists). |
| FR-ADPT-1 | Additional adapters (Claude Code, Cursor, Cline): global config, MCP, instruction/rule and skill adapters; deprecated-path warnings without silently moving files; per-version fixtures; unsupported features stay visible and do not vanish during unrelated writes. |
| FR-AUTO-1 | Automatic synchronization for explicitly selected clients and assets. |
| FR-TEAM-1 | Team policy, approved catalogs, managed deployment, encrypted cloud or Git sync. |

### 4.13 Non-functional requirements

| Id | Requirement |
|---|---|
| NFR-1 | Reliability: atomic file replacement where supported; file locking and external-change detection before commit; crash-safe operation log and snapshot metadata; idempotent plans. |
| NFR-2 | Performance: responsive and cancellable initial scan; debounced watchers; metadata first, content on demand for large skills. Performance test with large skill inventories before public release. |
| NFR-3 | Usability: plain-language labels beside client-native terminology; state never conveyed by colour alone; keyboard navigation and screen-reader-friendly controls; raw editing separated from guided forms. |
| NFR-4 | Maintainability: versioned adapter contract with fixtures for every supported client and config layer; parsers and serializers isolated from UI; compatibility rules data-driven where practical; no client path or schema treated as permanent; platform-specific behaviour isolated for macOS. |
| NFR-5 | Security and privacy: local-first; least-privilege filesystem access with explicit path boundaries; redaction in UI, logs, diagnostics, exports and crash reports; no shell interpolation; source-trust indicators for marketplace content and executable skill scripts. |

Priority order of epics: P0 layer-aware discovery; P0 cross-client coverage matrix; P0 safe transaction and rollback; P0 secret-safe inventory; P0 cross-client MCP and skill sync; P1 skills UI; P1 drift detection; P1 update notification; P2 optional profiles and export/import; P2 hooks, agents, prompts, plugins; P2 macOS platform; P3 encrypted cloud/team sync.

### 4.14 Update notification (MVP, user-triggered)

| Id | Behaviour and acceptance criteria |
|---|---|
| FR-UPD-1 | Settings and the About dialog offer "Check for updates". Only that action makes a network request: one HTTPS GET of the latest release of the AMS repository on GitHub, with a 10 s timeout and a 1 MiB body limit. Drafts, prereleases and non-semver tags are ignored. The running version is compared with the latest release by semantic version. |
| FR-UPD-2 | The result is one of: up to date, update available (latest version and release notes link shown), ahead of the latest release, no release found, error with a stable code (no raw response shown). The release page opens in the default browser only after the user confirms; the page address is accepted only under the repository's `releases/` path on `github.com`, otherwise it is rebuilt from the tag. |
| FR-UPD-3 | No timer, no start-up request, no background thread, no download and no execution of anything fetched. Read-only mode makes no request until the user presses the action (the action is the explicit user request). |

Acceptance test TST-60 is in `agentmindstudio.sourcecode.md` section 5.8.

## 5. Client surfaces (assumptions to verify)

Every fact in this section is a user/global-scope assumption taken from vendor documentation and a metadata-only look at one Windows 11 host, and is unverified for this product until GT-03 passes: probe each client on the reference host, record version evidence, and build fresh fixtures. Clients change paths, formats and precedence quickly. Reading is the first target for every row; MCP and skill writes are product targets for MVP but each needs adapter-specific write-preservation fixtures (comments, unknown fields, credential bindings) first. Instruction rows are read-only throughout MVP. Which clients are installed on the reference host is recorded in `AMS-D27`; a missing client is a fact about the host, not an unsupported surface, and a surface with no real install is verified from official examples only and stays `unverified`. Section 5.7 lists what the probes found; sections 5.8 to 5.10 hold the three later clients (SPK-13).

Path tokens: `$HOME` is the user profile directory; `$APPDATA` is the roaming application-data directory; `$CODEX_HOME`, `$KIRO_HOME` and `$COPILOT_HOME` are per-client environment overrides.

### 5.1 Codex (surfaces: desktop app, CLI, IDE extension)

| Artifact | Facts |
|---|---|
| MCP | `$CODEX_HOME/config.toml`; `CODEX_HOME` defaults to the `.codex` folder in `$HOME`. TOML, one table per server (`mcp_servers.<name>`). No file-level schema version (the client version is the signal). Shared by desktop, CLI and IDE extension on the same host. User-owned. A trusted project `.codex/config.toml` is a closer layer: keep layer identity, do not flatten. Same-key conflict behaviour across user and project TOML is version-sensitive and must be proven before any write. Reload: the IDE flow says restart the extension; for direct CLI edits report "new session/restart", never claim hot reload. Comments must be preserved. |
| Skill | `$HOME/.agents/skills/*/SKILL.md`. Directory plus YAML-front-matter Markdown; `name` and `description` required. User-owned. Repository, admin and bundled roots are separate owners. Same-name skills are not merged and may both appear: do not invent a winner. Codex detects changes automatically; restart if not visible. |
| Instruction | `$CODEX_HOME/AGENTS.override.md` if present, otherwise `$CODEX_HOME/AGENTS.md`. Non-empty Markdown selected by filename. Read-only. Global guidance loads first; project-root-to-working-directory guidance is appended later; the override filename wins within one directory. The chain is built once per run or session. An empty file is ignored (warning). The global `AGENTS.md` can be a reparse point. |

### 5.2 Kiro (surfaces: IDE, CLI; both consume the same user root)

| Artifact | Facts |
|---|---|
| MCP | `$KIRO_HOME/settings/mcp.json`; `KIRO_HOME` defaults to the `.kiro` folder in `$HOME`. JSON object of servers; no file-level schema version; no comments. Shared by IDE and CLI. Precedence: CLI agent over workspace over global; IDE workspace over global. IDE agent-specific layers are not treated as user/global writable sources. Reload: the IDE applies on save and reconnects; the CLI watches the file and reconciles running servers without restart. |
| Skill | `$KIRO_HOME/skills/*/SKILL.md`. Directory plus YAML front matter; `name` and `description` required. A same-name workspace skill wins over the global one. The default CLI agent loads both; custom CLI agents need explicit skill resources. IDE imports at once; the CLI discovers at chat start (start a new chat if stale). |
| Instruction (steering) | `$KIRO_HOME/steering/*.md` including `AGENTS.md`. Markdown with optional inclusion front matter: always, file-match (needs a pattern), manual, auto (needs a name and description); `AGENTS.md` is always included. Read-only. Workspace steering wins over conflicting global steering. Order among several files of one scope is not a documented stable contract. IDE: immediately available; CLI reads steering automatically in chat. A file-match steering file missing its pattern is malformed (warning "missing activation field"). |

### 5.3 Kilo Code (surfaces: CLI, VS Code, JetBrains; core config shared)

| Artifact | Facts |
|---|---|
| MCP | `$HOME/.config/kilo/kilo.jsonc` (or an existing `.json` form). JSONC with a top-level `mcp` object; entries are remote (url, headers) or local (command array, environment map, enabled flag). No file-level schema version. Shared by CLI, VS Code and JetBrains. Project `kilo.jsonc` or `.kilo/kilo.jsonc` wins over global. Preference when both `.json` and `.jsonc` exist: the vendor documents that Kilo reads both and deep-merges them without stating key-level precedence; AMS reports the ambiguity and blocks writes to that target (`AMS-D29`). Reload: the shared CLI server observes changes; advise reconnect/reload if stale. |
| Skill | `$HOME/.kilo/skills/*/SKILL.md` plus compatibility roots (including the shared `$HOME/.agents/skills`, which Kilo discovers by default per its documentation and which the skills runner treats as the Kilo root, `AMS-D52`) and declared additional skill paths. A separate root from the core config, though the consuming surface set is the same. Project `.kilo/skills` wins over a same-name global skill. Tie order across compatibility and additional roots is unknown. Reload: new session or `/reload`. A missing primary root is a valid empty state. |
| Instruction | `instructions` array in the global `kilo.jsonc` referencing Markdown paths or globs. Read-only. Global instructions load before project instructions; project conflicts win; array order matters, then filesystem order for glob matches. A missing referenced file is an adapter warning. Applies on the next interaction. |

### 5.4 GitHub Copilot CLI (surface `copilot-cli`)

| Artifact | Facts |
|---|---|
| MCP | `$COPILOT_HOME/mcp-config.json`; `COPILOT_HOME` defaults to the `.copilot` folder in `$HOME`. JSON object of servers; no schema version; no comments. Not shared with VS Code. Precedence: additional flag, then plugin, then workspace/repository, then user. Reload: `/mcp reload`, `/restart` or a new session after direct edits. |
| Skill | `$COPILOT_HOME/skills`, `$HOME/.agents/skills`, and declared custom directories. Directory plus Agent Skills front matter. Project/inherited sources precede personal, plugin, built-in and remote sources in the documented search order. Reload: start/restart a session; `/env` shows loaded skills. |
| Instruction | `$COPILOT_HOME/copilot-instructions.md` and `$COPILOT_HOME/instructions/*.instructions.md`. Markdown. Read-only. Personal instructions apply to all sessions; repository sources can also load; conflict resolution is not promised deterministic. Reload: exit and resume or new session. An empty file is ignored (warning). |

### 5.5 GitHub Copilot in VS Code (surface `copilot-vscode`)

| Artifact | Facts |
|---|---|
| MCP | Active-profile `mcp.json`, resolved through the VS Code command "MCP: Open User Configuration"; default-profile candidate `$APPDATA/Code/User/mcp.json`. JSONC with a `servers` object (type http or stdio; stdio uses command plus args and env; secrets referenced through `${input:...}`) and an `inputs` array. User-profile owned. Workspace and profile sources coexist; same-name winner is unknown. Reload: a changed config restarts affected servers; auto-start is optional/experimental. Never assume the default-profile path when several profiles exist. |
| Skill | Personal skills in `$HOME/.copilot/skills`, `$HOME/.claude/skills`, `$HOME/.agents/skills`. Directory plus Agent Skills front matter; the skill name must match its parent directory name. Project and personal both discovered; same-name precedence undocumented. Reload: refresh in "Configure Skills"; restart the extension host only if stale. |
| Instruction | User-profile `*.instructions.md` resolved through "Chat: Configure Instructions". YAML front matter with a file-match glob (`applyTo`) or a semantic description. Read-only. Priority personal over repository over organization; order within a category not guaranteed. The physical path varies by profile; AMS must not manufacture a convention. Applies to the next chat request; Chat Diagnostics lists loaded sources. Malformed front matter yields an "invalid front matter" warning. |

### 5.6 Cross-surface facts

- Shared sources assumed: Codex MCP across desktop, CLI, IDE; Kiro MCP across IDE and CLI; Kilo core JSONC across CLI, VS Code, JetBrains. Not shared: Copilot CLI MCP versus Copilot VS Code MCP. The skill root `$HOME/.agents/skills` is consumed by Codex, Copilot CLI, Copilot in VS Code and Kilo (cross-harness; `AMS-D52`).
- Fifteen read rows (five surfaces by three artifacts) are the read target; none is authorized for writing until its write-preservation fixtures pass.
- Unknowns that stay unknown in the UI and capability data until probed; never guess: file-level schema version anywhere; Codex user-versus-project same-key semantics; VS Code workspace-versus-profile same-name MCP and same-name skill precedence; Kilo additional-skill-path tie order; Kilo `.json` versus `.jsonc` preference; Kiro steering order within one scope; Copilot behaviour on a real install; IDE-agent layers for Kiro.
- Documentation sources to re-check during probing: developers.openai.com/codex (mcp, skills, guides/agents-md, config-basic); kiro.dev/docs (mcp/configuration, cli/mcp/configuration, skills, cli/skills, steering, cli/steering, cli/reference/settings); kilo.ai/docs (getting-started/settings, automate/mcp/using-in-kilo-code, customize/skills, customize/custom-rules); docs.github.com Copilot CLI config-dir reference, command reference and custom instructions; code.visualstudio.com/docs/agent-customization (mcp-servers, agent-skills, custom-instructions); skills.sh/docs/cli.
- Other clients for the later adapter phase: Claude Code, Cursor and Cline are probed in sections 5.8 to 5.10 (SPK-13); their documentation pages are code.claude.com/docs (mcp, settings, claude-directory, managed-settings), docs.grok.com/build/agents-window (mcp, customize-cursor, rules, skills) where the Cursor editor documentation now lives, and docs.cline.bot (getting-started/config, mcp/configuring-mcp-servers, customization/cline-rules, customization/skills).
- Reload guidance AMS shows after a change: Codex MCP restart/new session, skills automatic (restart fallback), instructions per run; Kiro MCP watched/reconnect, skills new chat for CLI, steering immediate in IDE; Kilo skills `/reload`, instructions next interaction; Copilot CLI `/mcp reload`, skill and instruction per session; Copilot VS Code MCP restarts affected servers, instructions next request.
- Adapter declaration rule: an adapter declares supported surfaces; resolved global sources per surface; precedence and ownership of each layer; readable and writable capabilities; format version evidence; lossy fields and round-trip guarantees. Model Harness, Surface and its list of sources, and verify each mapping; a shared source is never a universal invariant.
- A client or schema version outside the verified range raises a warning, not a block, unless safe parse/preserve/validate/round-trip cannot be demonstrated (`AMS-D10`).

### 5.7 Probe findings on the reference host (SPK-7, metadata only)

Evidence: `docs/spikes/spk-07-client-probes/README.md`. Of the fifteen read rows nine are observed and six are not verifiable (`AMS-D27`). Findings that change an adapter rule:

- Kilo skills: the documented primary root `$HOME/.kilo/skills` is absent on the reference host; live skills sit in the older `$HOME/.kilocode/skills`. An adapter declares its roots as a list and reports which exist.
- Kilo config: both `kilo.jsonc` and `kilo.json` exist and the vendor says they merge; the read model needs "merged from several files" as a source shape (`AMS-D29`).
- Kiro MCP: the top level holds a `powers` object besides `mcpServers`; unknown top-level keys are preserved on write. Kiro CLI 3.7.1 and later also loads `$HOME/.agents/skills`; inside one scope the Kiro folder wins. Steering keys are camel case: `inclusion` (always, fileMatch, manual, auto) and `fileMatchPattern`.
- Codex MCP: `config.toml` is a general settings file with many unrelated tables, so the MCP write row is scoped to `mcp_servers` tables and the TOML round trip must hold on a file with dozens of unrelated tables. The vendor text for the global instruction is "only the first non-empty file", which differs from "the override filename wins" when the override is empty (fixture `codex/instruction/empty-override-with-base`). The global `AGENTS.md` is a symbolic link on the reference host.
- Reparse points are common: 41 of 53 entries in the shared agents skills root, 45 of 59 in the Kiro skills root, 3 of 26 in the older Kilo root, 23 of 26 in the Claude root. Scanning classifies links and never follows them outside declared roots (`AMS-D38`, TST-40).
- Skill front matter: all 140 manifests inspected have `name` and `description`; 56 have `version`, 7 `metadata`, 5 `license`, 3 `allowed-tools`, 3 `hidden`, 1 `trigger`; none has a byte-order mark; three fail a strict YAML parse because of an unquoted colon in the description.
- Home semantics: `KIRO_HOME` and `CODEX_HOME` redirect the clients (observed with scratch folders). The Codex CLI resolves its profile folder from the Windows known-folder API, so redirecting `USERPROFILE` does not isolate it; AMS resolves the Codex home from `CODEX_HOME` first and then the known-folder profile (`AMS-D39`). `kiro-cli mcp list` fails with `error: home directory not found` in the minimal environment that isolates the skills runner, so each client launch needs its own environment allowlist.
- VS Code: the active profile is not derivable from `storage.json`; `%APPDATA%\Code\User\mcp.json` exists for the default profile and the one extra profile has no `mcp.json`; candidates are listed and "active" stays unknown (`AMS-Q19`).
- Copilot CLI: `config.json` is internal state and user settings moved to `settings.json` (JSONC); neither is an MCP source. `COPILOT_HOME` replaces the whole `~/.copilot` path.
- Vendor documentation moved: the Codex pages now redirect to `learn.chatgpt.com` and the VS Code pages are restructured around customizations and harnesses; the documentation list above needs refreshed URLs at the next probe.
- Still unknown after probing: file-level schema version anywhere; Codex user-versus-project same-key semantics; VS Code workspace-versus-profile same-name precedence; Kilo additional-skill-path tie order and key-level `.json` versus `.jsonc` precedence; Kiro steering order within one scope; Copilot behaviour on a real install; IDE-agent layers for Kiro; reload behaviour per client (not exercised).

### 5.8 Claude Code (surfaces: terminal CLI, VS Code extension, JetBrains plugin, desktop app; one shared set of files; from SPK-13)

Version evidence on the reference host: VS Code extension 2.1.341 (extension list, package manifest, file version of the bundled `claude.exe`); no standalone CLI installed, so the CLI surface has no verified version. Evidence: `docs/spikes/spk-13-new-clients/README.md`.

| Artifact | Facts |
|---|---|
| MCP | `$HOME/.claude.json` (JSON, no comments documented, no schema version; `CLAUDE_CONFIG_DIR` replaces the home folder including this file). Top-level `mcpServers` is the user scope; `projects.<path>.mcpServers` of the same file is the local scope; `.mcp.json` in a project is the project scope. Precedence local, then project, then user, then plugin servers and claude.ai connectors; the whole entry of the winner is used, never merged; a managed `managed-mcp.json` in `%ProgramFiles%\ClaudeCode\` ranks above. Entry fields: `type` (`stdio`, `http`, `sse`, alias `streamable-http`), `command`, `args`, `env`, `url`, `headers`; references `${VAR}` and `${VAR:-default}`. The file is also app state (account object, caches, trust decisions, per-project on/off lists) that the client overwrites; on the reference host it is 61,783 B with 28 top-level keys. Reload: read at session start; hot reload of MCP is not documented. |
| Skill | `$HOME/.claude/skills/<name>/SKILL.md` (directory plus YAML front matter, documented fields include `when_to_use`, `disable-model-invocation`, `allowed-tools`, `paths`); `$HOME/.claude/commands/<name>.md` is the same mechanism as one file. 23 of 26 entries of the root are reparse points on the reference host. |
| Instruction | `$HOME/.claude/CLAUDE.md` and `$HOME/.claude/rules/*.md` (front matter key `paths` gates a rule to matching files; no key means loaded at session start). Read-only. Loaded at session start. |

### 5.9 Cursor (surfaces: editor, older CLI `cursor-agent`; a separate terminal client `grok` also reads some Cursor files; from SPK-13)

Version evidence on the reference host: Cursor 3.34.23 (file version of `Cursor.exe`, product manifest), installed for the spike in user scope and never launched; the older CLI is not installed. Evidence: `docs/spikes/spk-13-new-clients/README.md`.

| Artifact | Facts |
|---|---|
| MCP | `$HOME/.cursor/mcp.json` (global) and `.cursor/mcp.json` in a project. JSON with top-level `mcpServers`; comment tolerance not documented. Stdio: `type`, `command`, `args`, `env`, `envFile`; remote: `url`, `headers`, optional `auth` object (`CLIENT_ID`, `CLIENT_SECRET`, `scopes`). References `${env:NAME}`, `${userHome}`, `${workspaceFolder}`. Same-name precedence between the two files and reload are not stated; no home override found. |
| Skill | User roots `$HOME/.cursor/skills` and `$HOME/.agents/skills`, compatibility roots `$HOME/.claude/skills` and `$HOME/.codex/skills`; the root is walked recursively. "Sync Skills for Cloud Agents" moves the content of `$HOME/.cursor/skills` into synced storage. Absent on the reference host. |
| Instruction | No user-wide file in the editor: User Rules live in application state (`%APPDATA%\Cursor\User\globalStorage\state.vscdb`, binary, never opened). Project rules are `.cursor/rules/*.mdc` (keys `description`, `globs`, `alwaysApply`; a plain `.md` is ignored by the editor); `$HOME/.cursor/rules/*.mdc` is read by self-hosted workers only. Read-only. |

### 5.10 Cline (surfaces: VS Code extension, CLI, desktop app, SDK; one shared configuration folder; from SPK-13)

Version evidence on the reference host: extension `saoudrizwan.claude-dev` 4.1.30 (extension list, package manifest), installed for the spike and never activated; the CLI is not installed. Evidence: `docs/spikes/spk-13-new-clients/README.md`.

| Artifact | Facts |
|---|---|
| MCP | `$HOME/.cline/data/settings/cline_mcp_settings.json` (JSON, top-level `mcpServers`; observed entry shape: a `transport` object with `type`, `command`, `args`, `env`, plus an optional `disabled` flag). Overrides `CLINE_MCP_SETTINGS_PATH` (file), `CLINE_DATA_DIR`, `CLINE_DIR` (replaces `.cline`). The extension also knows two older locations (`%APPDATA%\Code\User\globalStorage\saoudrizwan.claude-dev\settings\` and `$HOME/Documents/Cline/MCP/`) and copies from them into the new file; the client writes through `*.tmp.*` siblings. Credential files sit in the same data folder and are never opened. No project-level MCP file documented. Reload not exercised. |
| Skill | `$HOME/.cline/skills/<name>/SKILL.md` and the shared `$HOME/.agents/skills`; `name` must equal the directory name; a global skill wins over a project one of the same name. Both roots absent or empty on the reference host (valid empty state). |
| Instruction | Global rules in `$HOME/.cline/rules`, also `$HOME/Documents/Cline/Rules`, `$HOME/Cline/Rules` and the OneDrive `Documents\Cline\Rules` folders; cross-tool `$HOME/.agents/AGENTS.md`. Workspace rules win. Per-rule toggles are client state. A `.clinerules` file under the profile folder is a project file, not a global source. Read-only. |
### 5.11 Rows declared for the three clients, with the proof level of each (Phase 6)

One verified surface per client (`AMS-D115`): Claude Code in VS Code 2.1.341, Cursor 3.34.23 and Cline in VS Code 4.1.30. A write row is verified for that exact version only; any other detected version reports the version as unverified and blocks writes (`AMS-D88`). Proof levels: file level means the TST-41 round trip, preservation and random-edit suites run on the fixtures of `fixtures/clients/<client>/` and on generated documents, with no client started; layout means the folder layout is proved on a fixture and a generated skill; read means the files of the fixtures are parsed; none means no source or install backs the row. The client-load check of each client is an ignored owner-run test (`AMS-D120`) and has not run.

| Surface and version | Artifact and scope | Row and proof level |
|---|---|---|
| `claude-code-vscode` 2.1.341 | MCP, user scope (`mcpServers` of `.claude.json`) | write: add, update, remove, restore; file level (`AMS-D117`, `AMS-D128`) |
| `claude-code-vscode` 2.1.341 | MCP, local scope (per-project layer of the same file) and managed file | read-only; local read verified, managed read unverified (vendor page only); shown with layer user and read_only false, writes refused by the row (`AMS-D125`) |
| `claude-code-vscode` 2.1.341 | Skill (`.claude/skills`, `.claude/commands`) | read verified; write by folder copy, layout proof |
| `claude-code-vscode` 2.1.341 | Instruction (`CLAUDE.md`, `rules`) | read-only (`INV-8`) |
| `claude-code-cli`, `-jetbrains`, `-desktop` | MCP, skill, instruction | read, unverified; no install, no write (`AMS-D27`) |
| `cursor-editor` 3.34.23 | MCP, user file `.cursor/mcp.json` | write: add, update, remove, restore; file level |
| `cursor-editor` 3.34.23 | Skill (`.cursor/skills`, shared `.agents/skills`, compatibility roots) | read verified; write by folder copy, layout proof only (`AMS-D126`) |
| `cursor-editor` 3.34.23 | Rules (`.cursor/rules/*.mdc`) | read-only, read unverified (the editor reads project rules; the user folder is read by self-hosted workers only) |
| `cursor-agent-cli` | MCP, skill, rules | read, unverified; no write |
| `cline-vscode` 4.1.30 | MCP, current file `.cline/data/settings/cline_mcp_settings.json` | write: add, update, remove, disable, restore; file level |
| `cline-vscode` 4.1.30 | MCP, two older locations | read-only deprecated sources with a warning, never written or moved (`AMS-D118`, `AMS-D121`) |
| `cline-vscode` 4.1.30 | Skill, rules | read, unverified (no root on the reference host); no write |
| `cline-cli` | MCP, skill, rules | read, unverified; no write |

- Reported as "not readable" (`AMS-D119`): Cursor User Rules, the Cursor skill-sync setting, the per-rule and per-skill switches of Cursor, Cline and Claude Code, the per-project on/off choice of a Claude Code server, and the Cline flag that records the copy from the older locations. AMS never opens a client state database.
- Known limits: folder sources are observed one level deep (`AMS-D123`); Cline path variables other than `CLINE_DIR` are not expressible (`AMS-D127`); Cursor skill and rule paths map to the shared-skills runner label (`AMS-D122`); the three clients are not yet shown on the Clients, Inventory and Coverage screens (`AMS-D129`).
## 6. Constraints

- Language and UI toolkit: Rust and Slint (`AMS-D14`), Slint under the Royalty-free License 2.0 (`AMS-D22`). Windows is the only supported OS for MVP.
- Local-only data, no account, no cloud backend, no telemetry by default. The only network request AMS makes by itself is the user-triggered update check (`AMS-D25`).
- No write capability without a verified capability row (`INV-7` in sourcecode). A row of a surface with no install on the reference host stays `unverified` (`AMS-D27`).
- Visual design direction is Patchbay, designed natively in Slint (`AMS-D26`); screens, accessibility and redaction are accepted at design gate GT-07, and the apply-review placement is open (`AMS-Q58`).
