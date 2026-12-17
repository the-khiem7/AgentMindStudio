# AgentMindStudio (AMS)

AgentMindStudio is a local-first desktop control plane for understanding and deliberately changing global (user-level) AI development configuration across several AI harnesses. It shows what each AI client uses (MCP servers, skills, instructions and rules), lets a capability be reused across compatible clients, and makes every change reviewable and reversible: nothing is written without a dry run, an explicit confirmation and a snapshot to restore from. The product is a Windows desktop application written in Rust with the Slint UI toolkit.

The current release (version 0.1.0) reads the settings of five AI client surfaces and has the whole write path (preview, apply, snapshot, rollback, activity and Raw Config). It can write three client configurations and two skill folders, each for the one client version it was proved on (see "What this release can write"); everything else stays read-only.

## What this release does

- Detects five client surfaces from file metadata only, without starting any client: Codex (desktop app, CLI and IDE extension), Kiro (IDE and CLI), GitHub Copilot CLI, GitHub Copilot in VS Code and Kilo.
- Reads their user-level MCP servers, skills and instructions from the known global locations, plus custom folders you add below your user folder. No project folder and no drive is searched, and nothing is read before you press **Scan now**.
- Shows an Overview with the places it will read and the health of each client, a Clients screen with the layer stack of each client, an Inventory of every MCP server, skill and instruction with its bindings per client, a Coverage matrix with six states (present, missing, linked alias, conflict, incompatible, intentional override), a structured detail view and a redacted raw view of each source.
- Shows the source path, scope, owner and adapter confidence of every item.
- Hides every credential value: the names of credential bindings are shown, the values never are, in the screens, the accessibility tree, the log, the local database and the diagnostics export.
- Keeps a malformed, unreadable or oversized file from stopping a scan: the file gets a diagnostic with its line and column, and the other files are still read.
- Records each scan in a local SQLite database (fingerprints and states, never file content) and keeps the last 30 days and at least the last 20 runs.
- Follows the Windows dark or light setting, a high-contrast theme and the text size, remembers the window position, and brings the open window to the front when you start AMS a second time. It refuses to run as administrator.
- Checks for a newer release only when you ask (one request to the GitHub Releases API, through the fixed proxy of your Windows Internet Options when one is set) and opens the release page only after you confirm.
- Writes a client file only through the rows listed under "What this release can write", only for the client version each row was proved on, and only after you review the plan and confirm it.

## What this release can write

A client is writable only where AMS proved the write on that client's own files (round trip, one changed field, comments and unknown fields kept, credential bindings kept) for an exact client version. The proof ran on the reference host (Windows 11 Pro 23H2, build 22631, x64). AMS reads the version of the installed client at each scan and offers a change only when that version is inside the range of the row; an unknown or different version is refused with the code `AMS-ADP-002` and the reason is shown.

| Client surface | Client version | What AMS can write |
|---|---|---|
| Codex CLI (`codex-cli`) | 0.125.0 | MCP servers in `%USERPROFILE%\.codex\config.toml`: add, update, enable or disable, remove, restore |
| Kiro CLI (`kiro-cli`) | 3.10.3 | MCP servers in `%USERPROFILE%\.kiro\settings\mcp.json`: add, update, enable or disable, remove, restore |
| Kilo in VS Code (`kilo-vscode`) | 7.8.40 | MCP servers in `%USERPROFILE%\.config\kilo\kilo.jsonc` (or `kilo.json`): add, update, enable or disable, remove, restore |

| Skill root | Client version | What the engine can write |
|---|---|---|
| `%USERPROFILE%\.agents\skills` (Codex CLI) | 0.125.0 | install, update and remove one skill folder, restore it |
| `%USERPROFILE%\.kiro\skills` (Kiro CLI) | 3.10.3 | install, update and remove one skill folder, restore it |

- A skill folder is written as a whole: every file is listed in the plan, the new folder is built next to the skill root and renamed into place, and the old folder is kept until the new one is read back. If the skill root does not exist yet, an install creates that one folder when its parent exists, shows it in the plan, and a rollback removes it again when it is empty. This release has no screen for skills: the engine does the write and the screens come with the skills phase.
- A file that several surfaces of one client read (for example the Codex configuration is read by the desktop app, the CLI and the IDE extension) is written through the surface that holds the verified row. The plan names the other surfaces and says the change reaches them too; they stay read-only.
- A disable switch exists only where the client has one. AMS offers enable and disable only for an entry whose file states the flag, and never removes an entry in place of a disable.

### What stays read-only, and why

- **GitHub Copilot CLI and GitHub Copilot in VS Code.** Neither client was installed where AMS was proved, so no write could be verified. Their rows stay unverified: the Coverage matrix shows the missing or present binding and the reason ("not verified on this computer") and offers no write.
- **Instructions and rules** (`AGENTS.md`, steering files, Copilot instructions, Kilo rules). They are compared and never written, Raw Config included.
- **The other surfaces of Codex, Kiro and Kilo** (desktop app, IDE extensions, JetBrains, the Kilo CLI) and **every other client version**. Only the exact version in the tables above was read and proved. When a client updates, its row is outside the range until a later AMS release proves the new version.
- **Kilo skills.** The documented skill folder of Kilo 7.8.40 was not found on the reference host, so its skill row is unverified.
- **A linked file or folder, a file AMS cannot parse safely, two Kilo config files at once, a read-only file.** Each one blocks the write and shows why.

### Back up before a risky run, and roll back

Every change AMS makes has its own snapshot: restore it from Activity. To check or roll back anything a client itself does around a run (for example when you test a changed configuration by starting the client), take a copy of the files AMS reads first:

```powershell
cargo xtask profile-backup D:\ams-profile-backup   # copies the files AMS reads of the client profiles
# ... run the client, or any check that may change a client file ...
cargo xtask profile-diff D:\ams-profile-backup     # lists changed, removed and new names; writes nothing
```

The backup holds the files and folders the adapters read (client configuration, skills, rules, instruction files) and the names of the VS Code extensions that carry a client version. It holds no client history and no login file. A configuration file can contain credential values, so keep the backup as private as the profile. The destination must be empty and outside the client folders. To roll a changed or removed file back, copy it from `<backup>\files\<n>\` to the place the diff names; delete a new file by hand. Tests of AMS itself never touch your profile: they run on copies of the fixtures under `%TEMP%`.

## The write path

Every change runs one pipeline: discover, parse, plan, semantic diff, confirm, snapshot, recheck, atomic write, re-read through the adapter, audit, and recover when a step fails.

- **Preview.** Plan a change from an item (add it to another client, enable, disable, remove here or everywhere). The Plan and Compare screens show what changes, field by field and as a raw diff, with every file listed by its resolved path, the drift the plan fixes and its warnings. Comparing never writes.
- **Apply.** The final review lists every file, the snapshot location and size, the rollback and reload notes; Apply stays inert until each warning that needs it and the list of files are acknowledged. Apply shows its progress per step and per file.
- **Snapshot.** A byte-exact, verified snapshot of every file is made before the first write, in `%LOCALAPPDATA%\AgentMindStudio\snapshots`; snapshots are kept for 30 days and at least 20 per file, within a 5 GiB total, and the newest known-good snapshot of a file is never removed.
- **Rollback.** When a write or the check after it fails, every written file is restored from the snapshot and verified. A file someone else changed in the meantime is never overwritten; it is reported. After a crash, the next start shows the operation as "Recovery required" with a Recover action.
- **Activity.** Every operation is listed with its state and code. Restore previews the diff back to the snapshot and runs as its own audited operation, so a restore can be undone too.
- **Raw Config.** An advanced editor for one source that runs the same pipeline. It starts from the redacted text: a line you leave as shown keeps its hidden value, and a change to a line that shows `[redacted]` is refused, so a hidden value is never lost or written as the marker.

## Safety notes

- AMS starts read-only on every launch. Switching to Standard mode is the Settings action; in read-only mode every write, restore and recovery is refused with a message that says so.
- A change is planned only for a row that is verified and only when the version of the installed client is inside the verified range; otherwise the plan is refused with a stable code and nothing is written. The write path is tested on sandbox copies of the fixtures only; no test starts a real client or changes your profile.
- A file is written only through a temporary file in its own folder and an atomic replace, after its fingerprint is checked again immediately before the replace. A linked file, a read-only file and an instruction file are never written, and AMS never creates a client file.
- The database records operations, states, path tokens such as `$HOME/.codex/config.toml` and SHA-256 hashes, never file content or a credential value.

## Build and check

Requirements: Windows 11 x64, Visual Studio Build Tools 2022 with the C++ workload, and `rustup`. The toolchain is pinned in `rust-toolchain.toml` (Rust 1.100.1 with rustfmt and clippy, MSVC target) and `Cargo.lock` is committed.

```powershell
rustup toolchain install 1.100.1 --profile minimal -c rustfmt -c clippy
cargo install --locked cargo-nextest --version 0.9.154
cargo install --locked cargo-deny --version 0.22.3

cargo build --workspace
cargo run -p agentmindstudio -- --version   # prints "ams <version>" and exits
cargo xtask check                           # the full check
cargo xtask check --fast                    # the same without cargo-deny
```

### Build output and scratch files

- Every build of this workspace, from any checkout or worktree, uses the one project target folder, `target\` at the repository root. Do not set `CARGO_TARGET_DIR` to another folder, temporary folders included, and do not keep a target folder per worktree.
- Keep incremental compilation on (the Cargo default). Do not set `CARGO_INCREMENTAL=0`.
- When a task is finished, delete the temporary files and scratch folders it created, for example sandboxes and test installs under `%TEMP%`.

## Run

```powershell
cargo run -p agentmindstudio                # builds and starts ams.exe: the AgentMindStudio window opens
cargo build -p agentmindstudio --release    # target\release\ams.exe
```

Running `ams.exe` opens the AgentMindStudio window. Its data (database and logs) lives in `%LOCALAPPDATA%\AgentMindStudio`. A second start hands its arguments to the running window, brings it to the front and exits. `ams --help` and `ams --version` print and exit without a window.

Environment switches for tests and scripts:

| Variable | Effect |
|---|---|
| `AMS_NO_WINDOW=1` | Runs without a window and without an event loop: checks the adapter registry, writes the log and exits 0. Every test that starts `ams.exe` sets it. |
| `AMS_DATA_DIR` | Uses this folder for the database and the logs instead of `%LOCALAPPDATA%\AgentMindStudio`. |
| `AMS_INSTANCE_KEY` | Uses a separate instance name, so a second copy runs beside the first. |

`cargo xtask check` runs these steps in order and stops at the first failure: `cargo fmt --check`, clippy with `-D warnings`, nextest, doc tests, the pinned skills runner contract and gate tests in `spikes/skills-runner/`, `cargo deny check`, the fixtures verifier with its secret scan over `fixtures/`, and the layering, purity, UI-dependency and clippy-copy checks. Each of them also runs alone: `cargo xtask layering`, `purity`, `ui-deps`, `clippy-copies`, `skills` and `fixtures [--root <dir>]`. Two more commands, `profile-backup <dest>` and `profile-diff <backup>`, are described under "What this release can write".

The tests never open a window: the screens are tested on the Slint testing backend. The checks that start a real client, read the real user profile or open a real window are ignored by default and run only by the person who owns the machine (`crates/ams-bin/tests/owner_checks.rs`, `crates/ams-contract-tests/tests/owner_run.rs`, `crates/ams-platform/tests/folder_engine_real.rs`).

Debug builds reserve a larger stack (`-C link-arg=/STACK:8000000` in `.cargo/config.toml`), as the Slint guide for Windows recommends.

## Repository layout

| Path | Holds |
|---|---|
| `crates/` | The product crates (below) |
| `xtask/` | The automation entry `cargo xtask`: check, layering and purity rules, fixtures verifier, secret scan, profile backup and diff |
| `fixtures/` | Sanitized client configuration fixtures, one manifest per client and artefact |
| `docs/baseline/agentmindstudio/` | The documentation pack: introduction, roadmap, decisions, architecture, use guide |
| `docs/spikes/` | Written results of the Phase 0 proofs |
| `spikes/` | The Phase 0 proof workspaces, kept unchanged as evidence (each has its own `Cargo.lock`) |

| Crate | Layer and role |
|---|---|
| `ams-domain` | Domain entities and rules. Pure. |
| `ams-view` | Redacted, pre-formatted data that crosses to the UI. |
| `ams-service-api` | The service trait the UI calls, with its commands and events. |
| `ams-adapter-api` | The adapter contract: three traits, capability rows, error model, path tokens, shared readers. |
| `ams-adapter-codex`, `ams-adapter-kilo`, `ams-adapter-kiro`, `ams-adapter-copilot-cli`, `ams-adapter-copilot-vscode` | Adapters of the five client surfaces: read all five, write the three verified MCP rows. |
| `ams-registry` | Adapter registry, capability validator and metadata-only client detection. Names no client. |
| `ams-core` | The read service, the normalized inventory, the mutation engine, the traits of the ports and their fakes, the central redactor. |
| `ams-platform` | Windows implementations of the ports and the only crate that calls the OS. |
| `ams-store` | SQLite metadata store, schema steps, snapshot index, settings, the operation journal and audit history. |
| `ams-ui` | Slint screens and the window. The only crate that depends on Slint. |
| `ams-contract-tests` | Contract tests for the adapter API, the adapters and the UI boundary (not linked into the app). |
| `ams-bin` | The wiring binary `ams` (package `agentmindstudio`): the application service with its write side and the process life cycle. |

The allowed dependency edges are enforced by `cargo xtask layering` and `cargo deny`: the `windows` crate only in `ams-platform`, `slint` only in `ams-ui`, adapters only on `ams-adapter-api`, and the UI only through `ams-service-api` and `ams-view`.

## Licence

The AMS code is licensed under the Apache License 2.0 (see `LICENSE`). The UI toolkit is Slint, used under the Slint Royalty-free License 2.0.
