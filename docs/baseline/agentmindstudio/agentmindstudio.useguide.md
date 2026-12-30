---
baseline_schema: "3.1.0"
pack: "agentmindstudio"
document: "useguide"
status: "active"
updated: "2026-12-18"
code_ref: "uncommitted"
---

# AgentMindStudio (AMS) - User contract: flows, screens, diff behaviour and accessibility

The behaviour a user of the desktop application can rely on. Status: the read screens of Phase 1 and the write flow of Phase 2 (Compare, Plan, the apply review, Activity, Restore, Raw Config) are built; the Phase 3 write rows are built: three client configurations (Codex CLI 0.125.0, Kiro CLI 3.10.3, Kilo in VS Code 7.8.40) and two skill roots (Codex CLI, Kiro CLI) can be written, each only for the exact client version it was proved on (INV-7, `AMS-D88`), and the write flow refuses every other plan on a real client with a stable code. The Skills screen of Phase 4 finds, previews, installs, updates, removes and creates skill folders for the two verified skill roots, through the official `skills` runner in a staging folder and the same reviewed plan, snapshot and rollback as every other change. This document fixes flows, screens and their purpose, diff and preview behaviour, wording rules and accessibility criteria. The visual design direction is Patchbay (`AMS-D26`), designed natively in Slint; screens and accessibility are accepted at the design gate in section 8, and the apply-review placement is open (`AMS-Q58`).

## 1. Information architecture

- Primary areas: Overview; Clients; Inventory (MCP servers, Skills, Instructions marked read-only); Coverage; Skills catalog; Activity (history and rollback); Settings (which holds About and the update check, FLOW-18).
- One persistent desktop shell with a breadcrumb or equivalent so the user always keeps client, surface, layer and artifact context. The shell shows scan health and the read-only state at all times.
- Coverage is the primary cross-client comparison entry point; selecting a row or cell opens comparison, never applies a repair. Mutating MCP and skill actions go through plan review and then a final apply review. Instruction routes end at comparison.
- The first experience is a read-only scan with explicit per-surface cards and expandable layer health, not a wizard that asks for writes.
- Density: a comfortable density and a high-density option for power users; the coverage view stays usable at 200% scaling (header column and legend still understandable) and stacks at 400% or a narrow window with explicit surface headings so no meaning depends on left/right position.

## 2. Screens and purpose

| Id | Screen | Purpose |
|---|---|---|
| SCR-1 | Overview / scan health | Per-surface health, layer stack and "Scan now". |
| SCR-2 | Clients and client detail | Layers, ownership, precedence, reload behaviour, effective view; eight client tabs that wrap at large text; version chip, read-only and deprecated chips, plan warning, deprecated-location block and the state that is not readable (`AMS-D129`). |
| SCR-3 | Inventory (MCP, Skills, Instructions) | Client-neutral list with filters, structured detail and a redacted raw view; binding rows say read-only or deprecated, the detail has a Binding access row and a deprecated-location warning (`AMS-D129`). |
| SCR-4 | Coverage matrix | Cross-client presence, absence and relations; entry to comparison; eight columns with a version line, cell notes for read-only places, a footnote, sideways scroll when the columns do not fit (`AMS-D129`). |
| SCR-5 | Comparison workspace | Semantic and raw diff; conflict and alias panels. |
| SCR-6 | Plan review and final apply review | Compatibility, field choices, secret dependencies, final confirmation. |
| SCR-7 | Skills catalog (discover, installed, use, update, remove, init) | Graphical front end to the skills workflow. |
| SCR-8 | Operation error panel | Four-part explanation and safe actions. |
| SCR-9 | Instruction comparison (read-only) | Activation and precedence analysis without mutation. |
| SCR-10 | Activity / History | Audit list, restore preview, restore execution, post-restore validation. |
| SCR-11 | Settings | Read-only/standard mode, custom paths, telemetry preference, diagnostics. |
| SCR-12 | Raw Config editor | Advanced editing through the same pipeline. |
| SCR-13 | About and updates | Version, licence notices, the `AboutSlint` attribution required by the Slint Royalty-free License 2.0 (`AMS-D22`), the AMS licence (Apache-2.0) and the "Check for updates" action. Reached from Settings. |

## 3. Flows

Each flow has an entry, an outcome and acceptance checks.

### FLOW-1 First-run discovery and surface/layer health

- Entry: first launch or "Scan now". Outcome: the user identifies each surface and inspects its global layers with no write.
- Starts in a clearly labelled Read-only scan mode; no client file is created, changed or tested through a process or network call.
- Before scanning, show the list of known global locations that will be inspected and state that no projects or drives are searched; allow adding a custom path.
- Copilot CLI, Copilot in VS Code, Codex, Kiro and Kilo are listed independently with the status vocabulary of the introduction (section 3.3).
- A surface whose adapter row is `unverified` (no real install was probed, `AMS-D27`) says so beside its status. A target with two config sources present (for example `kilo.jsonc` and `kilo.json`) shows the ambiguous state as a conflict with both paths and no write action until the user resolves it (`AMS-D29`).
- Expanding a surface shows layer path, format, ownership, precedence, writability, confidence and reload behaviour.
- The scan is cancellable. Completion summarizes readable, warning and blocked surfaces and links to diagnostics that carry no source content.
- Keyboard order: scan action, surface summary, expanded details. Status uses text and icon.

### FLOW-2 Unified inventory and Coverage

- Outcome: understand where an artifact is present, missing, related, conflicting, incompatible or intentionally different.
- Inventory filters: client/surface, type, layer, status, compatibility, over client-neutral rows.
- Coverage columns: Copilot CLI, Copilot VS Code, Codex, Kiro, Kilo. Six states (present, missing, linked alias, conflict, incompatible, intentional override) each shown with icon plus text.
- Activating a cell opens comparison. Coverage never applies or removes. A missing MCP or skill cell can offer "Review sync plan" after target selection. A credential difference is separate from a structural difference. Instruction cells open comparison only.

### FLOW-3 Same name, different endpoint

- Entry: a name-collision cell or relation.
- Show both bindings side by side with surface, alias, transport, normalized endpoint or command fingerprint, layer and preserved credential profile.
- Explain why linking is unavailable ("Endpoints identify different MCP servers").
- Offer Keep both, Rename one binding, Use left endpoint in right, Use right endpoint in left, only where the adapter capability allows. Endpoint replacement shows a target-specific preview and never replaces credentials.
- Disabled actions show the reason beside them.

### FLOW-4 Different name, same endpoint

- Show aliases, the matching fingerprint, client credential profiles and layers.
- Offer Link as one logical MCP, Keep separate, Rename target alias. Explain that linking changes AMS metadata only. Confirmation lists both bindings and keeps both aliases. The linked state is shown by icon plus text "Linked aliases".

### FLOW-5 Raw plus semantic diff

- Semantic and Raw tabs; side-by-side and unified views; default Semantic with raw values redacted.
- Semantic sections: endpoint/command, arguments, enabled state, credential binding, client-only fields, compatibility/loss, source layer.
- Raw diff has line numbers and signs. A comment that stays after its entry was removed carries the flag "comment kept, its entry was removed" in the diff and in the apply review (`AMS-D28`). Redacted values keep labels such as "value differs, redacted". Difference marks are symbols and text, never only green and red.
- A credential difference defaults to "Preserve target binding". Comparison never mutates; the next step is "Review plan", never immediate Apply.

### FLOW-6 Final apply review

- Entry: a plan has been generated and reviewed.
- Shows: the domain operation; exact target surfaces, layers and resolved paths; semantic summary with a link to the raw diff; preserved credential bindings; compatibility and loss warnings (including every kept comment whose entry was removed); reload guidance; snapshot policy and location; rollback behaviour; the external-change recheck and post-write reparse as steps.
- Explicit Apply and Cancel, Cancel first in focus order. Apply is disabled until required warnings and target confirmations are acknowledged. Focus is trapped while the review is open. Escape cancels only before execution. Closing returns focus to "Review plan".
- Wording is phase-correct: before execution say the snapshot "will be created immediately before change"; say "created" only after it is verified. With material warnings use a risk-first hierarchy.
- Apply never happens straight from coverage or diff. Placement of the review (side sheet, dialog or other) is open (`AMS-Q58`); the SPK-10 design is a modal in-window side sheet with initial focus on Cancel.

### FLOW-7 Skills runner incompatibility or error

- A four-part error: category title (for example "Skills runner incompatible"); protection summary (no target changed, or the exact recovery result); cause with the expected pin and the sanitized observed contract (no environment, token, raw source or stack); actions Retry check, Open diagnostics, Copy issue report, Cancel as applicable.
- Diagnostics are redacted with no config content by default. An exit code of zero with unexpected output is still an error.

### FLOW-8 Read-only instruction comparison

- A persistent Read-only badge in context and beside the heading, plus an explanation read before the comparison content.
- Shows source surface and layer, precedence, activation semantics, compatibility, and redacted raw/semantic differences. Explains plainly when semantic equivalence may be impossible.
- No create, edit, sync, remove, convert, apply or Raw write. Allowed actions: navigate, filter, copy a redacted diagnostic summary, open the source location when permitted. Every copy puts only redacted text on the clipboard, marks it as not for clipboard history, the cloud clipboard or monitor processing, may clear it after a delay only while it is still the app's own copy, and shows "clipboard busy, try again" if another program holds the clipboard for more than 3 s (`AMS-D67`).

### FLOW-9 Inspect one client's layers

Select a client; see the global layer stack separating user-owned from managed, runtime, cache, auth and plugin data; select a layer for path, format, ownership, writability and reload behaviour; "Effective view" shows which definition wins on conflicts (`AMS-Q51`); shared sources are shown once with all consumers attached.

### FLOW-10 Inspect an MCP server

Inventory, MCP; filter by client or scope; the detail shows transport, command/URL, arguments, environment dependency names, enabled state, layer and target compatibility; an optional Raw source with redaction; identity behaviour per the introduction (section 3.2); Test connection is deferred to Phase 6 (`AMS-D110`).

### FLOW-11 Sync an MCP to another client

"Sync to..." on a server; choose target surfaces; see compatibility per target (exact, convertible, partial, unsupported, blocked); resolve name conflicts and missing secret dependencies; review the diff; confirm snapshot and apply; review post-write verification and reload guidance. Removal choices stay distinct: Remove from this client, Disable in this client, Uninstall content, Remove everywhere.

### FLOW-12 Skills area

- Discover: search or paste owner/repository; review source identity, skill list, manifests, file trees, executable content and warnings; choose targets independently; review the exact operation; choose telemetry; confirm; watch sanitized progress and final validation.
- Installed list; Use once; Update with a source/version preview; Remove with an affected-client preview; Initialize from a guided form.
- Prerequisites are checked before confirmation.
- Targets: Kilo, Copilot and the other clients that read the shared `%USERPROFILE%\.agents\skills` folder appear as readers of that one shared target, and the confirmation names every reader, so removing from it is visibly a change for all of them; clients with their own folder (Kiro, Claude, Antigravity) have their own line (`AMS-D52`).
- Package checks run before and after the runner: a package with a traversal or link entry, too many files or too much size, or a name that collides with an installed skill (including a name that differs only by case) is refused with a reason, and a raw package name is never shown; the caps are 160 MiB, 8 MiB per file, 7,000 files and depth 12, and a package above 2 MiB or 300 files needs an explicit confirmation in the apply review (`AMS-D58`); executable files, `allowed-tools` shell patterns and command lines in the body are flagged for review; a package with a script hook (`hooks` or `scripts` key) is not blocked, the review shows the hook file and its content and asks for a separate confirmation, and the app never runs the hook (`AMS-D59`). A source URL that holds a user name or password is rejected, a private repository is served by the user's git credential helper, and the app never stores or passes a credential (`AMS-D61`); `http` sources and sources on a private address need a confirmation, and a failed archive or well-known install says only that the source could not be installed (`AMS-D62`). A skill the runner adds on its own during an update is reviewed like any other add, a link that could not be made and became a copy is reported by what is on disk, and a Notion source needs the Notion CLI `ntn` signed in (`AMS-D68`). Update of a local or git source is "add again" with a diff against the installed folder, and a folder edited locally is called out before it is replaced (`AMS-D51`).

### FLOW-13 Reuse a skill across clients

Select a skill; review portable fields and client extensions; "Add target binding"; see whether the target can reference the same directory, needs a copy or needs conversion; confirm the plan.

### FLOW-14 Raw Config

Open a global source; reveal sensitive values only if needed; edit with syntax validation and schema hints where available; review the diff, warnings and affected artifacts; confirm snapshot; save; AMS re-reads and reports whether the adapter still understands the file. Stronger warnings than guided forms. Instruction sources are never raw-writable. The editor starts from the redacted text: a line left exactly as shown keeps its hidden value; changing a line that shows `[redacted]`, or typing `[redacted]`, is refused with `AMS-ENG-028` ("The text still holds a hidden value that AMS cannot put back") and nothing is written; type the real value in place of the marker or undo the change on that line (`AMS-D85`).

### FLOW-15 External change

Items turn "Changed externally"; a pending plan is invalidated; "Rescan and compare"; build a new plan or keep the external change; never overwrite a changed fingerprint with an old plan.

### FLOW-16 History and rollback

Pick an operation; review original and current fingerprints and the restore diff; if the file changed externally resolve that first; confirm; review post-restore validation. Rollback is an audited operation and never deletes the record it restores from.

### FLOW-17 Profiles create/export/import (post-MVP)

Export is blocked on a detected plaintext secret; a secret-dependency manifest and a redaction report are shown; import is staged, previewed and applied only by a normal plan.

### FLOW-18 Check for updates

- Entry: "Check for updates" in Settings or in the About dialog (SCR-13). Nothing checks in the background and nothing checks at start-up. Outcome: the user learns whether a newer release exists and can open its page.
- Pressing the action starts one request and shows a busy state with Cancel. The result is one of: "AMS is up to date" (running version shown); "Version X is available" with the release page link; "This build is newer than the latest release"; "No release found"; an error with a stable code and the sentence "Nothing was changed" (no raw response).
- Opening the release page needs a confirmation that names the address; AMS downloads and installs nothing. The result stays visible in the dialog and is announced politely; an error is announced assertively once.
- The About dialog also shows the `AboutSlint` widget, the AMS licence and the third-party notices.

### Cross-flow rules

- Toasts are supplemental; the durable outcome of an operation stays visible in the page or the activity history.
- Disabled actions stay discoverable with adjacent explanatory text; the disabled control is not the only carrier of the explanation.

## 4. Error messages

Every actionable error answers four questions: what failed; what was protected or restored; the cause if known; the safe next action. No raw stack traces, command environments, tokens or config content in default dialogs. Example: "Kilo configuration changed after this plan was created. Nothing was written. Rescan the target and review a new plan."

## 5. Safety defaults

First launch is read-only. Raw views are redacted. Writes need dry-run plus confirmation. Marketplace installs need a source and file preview. The telemetry choice is visible before the first runner execution. Continuous sync is off. Project scanning is off. Managed layers and unpreservable shapes are not writable. Snapshots are on.

## 5a. Choosing the graphics processor

On a laptop with an integrated and a discrete GPU, AMS renders on the default GPU of Windows, normally the integrated one, which gives a fast first frame and keeps the discrete GPU asleep. AMS does not ask for the discrete GPU. To change it, open Settings > System > Display > Graphics, choose AgentMindStudio, then Options, and select High performance or Power saving. The setting applies the next time AMS starts (AMS-D47).

## 5b. Recovery guide for every mutating feature

Every mutating feature runs the same pipeline: a snapshot is created and verified before the first write, and every finished operation leaves an audit record in Activity. AMS never writes a client file in the background, so every recovery below starts from an operation the user confirmed.

| Feature | When it fails during the run | Afterwards |
|---|---|---|
| Add binding | Automatic restore of every written file | Activity, Restore |
| Update, enable | Automatic restore | Activity, Restore |
| Disable binding | Automatic restore | Activity, Restore |
| Remove binding | Automatic restore | Activity, Restore |
| Remove everywhere | Automatic restore of each written file | Activity, Restore (all files) |
| Raw Config | Automatic restore | Activity, Restore |
| Restore snapshot | Automatic restore of the restore | Restore the restore |
| Skill folder install, update, remove | Automatic restore of the exact old tree; a root the install created is removed again | Activity, Restore skill (a reviewed skill plan, `AMS-D108`) |
| Skills runner install | Nothing of a client is written; the runner folder is a staging folder of AMS | Install it again from the Skills screen |
| Uninstall content | Refused until a content-reference store exists (`AMS-Q55`) | not applicable |

Steps for the user, per situation:

1. A write failed and the result says "Recovered": nothing is left to do. The files hold the bytes they held before the plan. Rescan and plan again when the cause (a locked file, a changed file) is gone.
2. The result says "Partial recovery": the sheet names each path that was not put back, because someone else changed it after AMS wrote it. Open Activity, select the operation and press Restore: the preview shows the diff from the current file to the snapshot, and the restore runs as its own operation with its own snapshot. Decide per file; AMS never overwrites the outside edit by itself.
3. A change worked but is not wanted: open Activity, select the operation, press Restore (a file operation) or Restore skill (a skill folder operation), review the preview and confirm. Restart or reload the client as the guidance of the sheet says.
4. AMS or Windows stopped during an apply: the next start shows the operation as "Recovery required" with `AMS-ENG-016` in Activity, in either mode. Switch to Standard mode and press Recover: every file that still holds the new bytes is put back and the result is reported per path. Snapshot folders that a crash left without a manifest are removed before the next snapshot, and a temporary file left next to a client file is removed at the next write to that folder.
5. A skill folder looks half written: it cannot be, because a folder is built next to its skill root and renamed into place. A restore puts back the exact old tree, and a recovery never overwrites a folder that holds neither the old nor the planned tree (`AMS-D95`).
6. A client itself changed its files (for example after a test run of the client): AMS did not write those changes, so Activity has no snapshot of them. Take `cargo xtask profile-backup <dest>` before such a run and `cargo xtask profile-diff <backup>` after it: the diff lists changed, removed and new names and writes nothing; copy a changed or removed file back from `<backup>\files\<n>\`.
7. Read-only mode refuses a step with `AMS-ENG-027` ("AMS is in read-only mode"): switch to Standard mode in Settings and repeat it.
8. Removing AMS: close it and delete the folder the zip was unzipped to. Client files stay as they are, and the AMS data folder `%LOCALAPPDATA%\AgentMindStudio` (database, snapshots, log) stays for the user: delete it by hand to remove the history and every snapshot, after restoring anything still wanted. Unzipping a newer version over the old folder keeps the data folder; the database gets the newer schema steps at its first start and keeps its rows.

## 5c. Supported clients, versions and known limitations

What this release reads and writes per client surface. "Write" means the row is verified (INV-7): an exact client version, a verified schema, at least one explicit operation, and proven preservation of unknown fields and credential bindings. Every other version of the same client is refused for writing with `AMS-ADP-002`.

| Client surface | MCP servers | Skills | Instructions and rules |
|---|---|---|---|
| Codex CLI 0.125.0 | write | write (`.agents\skills`) | read-only |
| Codex desktop app, IDE extension | read-only (1) | read-only (1) | read-only |
| Kiro CLI 3.10.3 | write | write (`.kiro\skills`) | read-only |
| Kiro IDE | read-only (1) | read-only (1) | read-only |
| Kilo in VS Code 7.8.40 | write | read-only (2) | read-only |
| Kilo CLI, Kilo in JetBrains | read-only (1) | read-only | read-only |
| Claude Code in VS Code 2.1.341 | write, user scope only (4) | write (`.claude\skills`) | read-only |
| Claude Code CLI, JetBrains, desktop | read-only (1) | read-only (1) | read-only |
| Cursor 3.34.23 | write, user file only | write (`.cursor\skills`, layout proof only) (5) | read-only |
| Cursor agent CLI | read-only (1) | read-only (1) | read-only |
| Cline in VS Code 4.1.30 | write, current file only (6) | read-only (2) | read-only |
| Cline CLI | read-only (1) | read-only | read-only |
| GitHub Copilot CLI | read-only (3) | read-only (3) | read-only |
| GitHub Copilot in VS Code | read-only (3) | read-only (3) | read-only |

- (1) The surface reads the same file or folder as the verified row of its client; a change made through that row reaches it, and the plan says so. The surface itself has no verified version.
- (2) The documented skill folder of Kilo 7.8.40 was not found on the reference host, so the row stays unverified.
- (3) The client was not installed where AMS was proved, so no row of it can be verified (`AMS-D27`). Coverage shows the reason "not verified on this computer" and offers no write.
- (4) The local scope (per project) and the managed file of Claude Code are listed and never written. The client also rewrites `.claude.json` itself, so every plan carries the warning that the client overwrites this file, the write is refused when the file changed since the scan, and only the text of `mcpServers` is edited.
- (5) The skill sync setting of Cursor lives in client state and cannot be detected from files.
- (6) The two older Cline locations are read and never written or moved; each one that exists is reported with a deprecated-location warning. The plan of a write to the current file carries the warning that the client overwrites the file.
- Instructions and rules are compared and never written, by any path including Raw Config (INV-8).
- Only the global (user) scope is read; project folders are not searched. Windows 11 x64 only.
- MCP "Test connection" is not part of this release; it is planned for Phase 6 (`AMS-D110`).
- Deferred, need a virtual machine (`AMS-D109`): a machine without the Visual C++ redistributable, Windows with long paths turned off, a machine without a GPU or in a remote session without one, Windows contrast themes, a real display scale and text size other than 100 percent, a screen reader (Narrator, NVDA), a time zone with daylight saving, and a standard user without Developer Mode (file links and junctions).
- The upgrade check of this release unzipped the same build twice over a sandbox profile. The upgrade from the published 0.1.0 zip to 0.2.0 was then checked on a sandbox profile (2026-12-18): the 0.1.0 exe started without a window, the 0.1.0 zip was unzipped, one reviewed Codex write was made through the application service, and the 0.2.0 zip was unzipped over the folder. The store opened without loss, the earlier history row and snapshot were listed and restored to the exact old bytes, the theme and custom folder were kept, the new clients appeared in the scan and About read 0.2.0. The limit of this check: the 0.1.0 exe has no window-free scan or write, so the write was made by the 0.2.0 service code (the store schema is the same in both versions) after a first start by the released 0.1.0 exe. It proves store, snapshot and settings compatibility, not bytes written by 0.1.0 code. The mode is read-only at every start by design. The upgrade from 0.2.0 to 0.3.0 was checked on a sandbox profile on 2026-12-30: the published 0.2.0 exe started without a window, a store at schema step 9 with one reviewed Codex write, its snapshot and the dark theme was made through the application service of this source (the 0.2.0 exe has no window-free write, and the store schema is unchanged since 0.2.0, so no new schema step ran), the 0.3.0 exe then started on the same data folder and exited 0, and the history row, the snapshot, the theme and a restore to the exact old bytes were read back through the service, which proves store, snapshot and settings compatibility and not bytes written by 0.2.0 code or a check in a window.
## 5d. Claude Code, Cursor and Cline: what the user sees

- Screens (`AMS-D129`): the Clients, Inventory and Coverage screens show Claude Code, Cursor and Cline beside the five earlier clients. Clients: one tab per client (the strip wraps to a second row at large text); Claude Code lists Managed policy, Local layer, Project layer and User layer nearest first, each read-only one with a Read-only chip and a note ("Read only. Written by the client."), the User layer with the chip "Verified 2.1.341", the row "Writable: Yes, through plan review (file hash checked)" and the plan warning that `.claude.json` also holds the client's own state; Cline lists its two older locations with a Deprecated chip and the block "Deprecated location in use"; a version other than the verified one shows "Version unverified. Writes blocked" in the warning colour and the layer is read-only. Inventory: a binding row says "read-only" or "Deprecated, read-only", the detail of an item has a Binding access row and, for an older-location binding, a warning that it is never written or moved; the older-location binding counts in the totals. Coverage: eight columns, each with a version line ("verified 2.1.341", "unverified"); a cell of a read-only place keeps its state and adds a note ("local layer, read-only"), an older-location cell takes the warning colour ("older location, read-only"); a footnote names what is read-only and what is not readable; the matrix scrolls sideways when the columns do not fit; a cell that holds only read-only bindings offers no change and says why. The rows of section 5c are proved on fixtures and sandboxes, and the journeys of `phase6_journeys.rs` walk detect, read, plan, apply, verify and roll back for each client.
- Deprecated location (Cline): a settings file at `%APPDATA%\Code\User\globalStorage\saoudrizwan.claude-dev\settings\` or `Documents\Cline\MCP\` is read, reported as an info diagnostic with code `AMS-ADP-008` and the subject `deprecated-location`, and never written or moved (`AMS-D118`, `AMS-D121`).
- Not readable (`AMS-D119`): state a client keeps outside files is named and never read: Cursor User Rules and the skill-sync setting, the per-rule and per-skill switches of Cursor and Cline, the per-project on/off choice of a Claude Code server, and the Cline flag that records the copy from the older locations. A reader must not conclude that such a rule or skill is on or off.
- Plan warnings: a write to `.claude.json` (Claude Code) or to the Cline settings file says the client overwrites the file; a write to the Cursor file shows no such warning, because no source says Cursor rewrites it (`AMS-D124`). A file that changed after the plan blocks the write and asks for a new scan.
- Rollback: History restores the snapshot of a write to these clients; when the file changed since AMS wrote it, the restore asks for an acknowledgement before it overwrites the newer edit (`AMS-D128`).
- Known limits: skills and rules in a nested folder are not observed (`AMS-D123`); the read core keeps the local, managed and project items of Claude Code as user layer and not read-only, and a write to them is refused (`AMS-D125`); the screens name their layer and show them read-only from the source declaration (`AMS-D130`); Cline path variables other than `CLINE_DIR` are not followed (`AMS-D127`); a client version other than 2.1.341, 3.34.23 or 4.1.30 reports the version as unverified and blocks writes. Each row is proved at file level. One client-load check per client (Claude Code 2.1.341, Cursor 3.34.23, Cline 4.1.30) ran on the reference host against a sandbox profile, and each client listed the planned server; a new client version needs the check again (`AMS-D97`).
## 5e. The setup file of MCP servers

Release 0.3.0 contains the setup file. Its sheets were proved on the Slint testing backend and through the service on sandbox profiles; a check in a real window, a real import into a client and a native file chooser (the sheets take a typed path) were not run.

A setup file is one `.amssetup.json` file that holds the MCP servers you pick: name, transport, command and arguments or address, the enabled flag and the names of the secrets they need. It never holds a secret value, a path to a client file, a user name or a time.

Export: open Inventory, choose MCP servers and press "Export setup file". Tick the servers, type an absolute output path that ends in `.amssetup.json` (not inside a client folder or the AMS data folder) and press Export. An export is blocked when a selected server holds a secret in plain text or a path under your user profile; the sheet lists every finding at once with the server, the field and the rule, never the value, and writes nothing. Replace the value with a variable reference in the client, then export again. An existing file at the path is replaced only after you tick "Replace the existing file". Export works in both modes because it changes no client file.

Import: press "Import setup file" on Inventory, or on the Clients page of a client that has no servers yet. The sheet has four steps. File: type the path and press Read file; AMS checks the size, the syntax, the format number and the checksum and shows a code such as AMS-SET-002 when one fails. Servers: pick the servers; each shows how every client would take it. Targets: choose one client per server; clients that cannot receive an import (no verified write row, an unverified version, not detected) are listed with their reason and cannot be picked; choose what happens when the name exists on the target: keep the target (the default), overwrite, or add a renamed copy. Review: each picked server is one plan, shown as "Plan n of m" with the exact file, the snapshot and the warnings. Acknowledge the warnings and the file, then press Apply; the next plan follows. The queue stops at the first refusal and the plans applied before it stay applied. Nothing is applied in Read-only mode; the sheet still reads and shows the file.

Restore: every applied plan has its own Restore point. Press Restore next to it, or use Activity, to put that one server's file back as it was before the plan.

## 6. Accessibility criteria

| Id | Criterion |
|---|---|
| A11Y-1 | Keyboard: a skip mechanism to the main content, then primary navigation, page context and main content. Surface cards expand with Enter/Space; no interactive targets nested inside a card. Coverage grid: Tab enters; arrow keys move among actionable cells; Enter opens comparison; Home/End within a row; Ctrl+Home/End to the grid bounds; a plain table alternative for screen readers. Diff controls are reachable by Tab with no keyboard trap in the raw view. |
| A11Y-2 | Focus: visual and reading order match; a visible high-contrast focus indicator; a route change or an opened comparison moves focus to the new page heading; closing a dialog or panel restores focus to the invoker; an error heading receives programmatic focus. Scan completion is announced politely; blocking errors are announced assertively once. |
| A11Y-3 | Non-colour state indicators: each state has icon, short text and accessible name. Present (check), Missing (dash), Linked aliases (link), Name collision (warning triangle), Incompatible (blocked circle), Intentional override (pin), Read-only (lock). Raw diff lines carry "+ Added", "- Removed", "~ Changed" text. |
| A11Y-4 | Redacted values: keep the non-secret name (variable or header name) and replace only the value; a screen reader says "Redacted value" and "binding differs" where relevant; copy actions copy a redacted representation by default; accessible names and attributes never hold hidden secrets. |
| A11Y-5 | Contrast and size: text and interactive states meet WCAG AA contrast; badges do not rely on pale tint alone; dense tables keep at least a 32 px row target and a 44 px primary action target where layout permits. |
| A11Y-6 | Plain-language labels beside client-native terms; the UI never implies that instruction formats of different clients are equivalent. |
| A11Y-7 | Honour high-contrast and forced-colour system settings; layouts survive 200% and 400% scaling and increased text spacing. |

How these are met in Slint and tested is `AMS-Q17`. Known limits in Slint 1.19.1: landmark types are not exposed to assistive technology and the page behind a sheet is disabled, not hidden (`AMS-D55`); text spacing is met by wrapping and growing at the WCAG 1.4.12 values for letter spacing, line height and paragraph spacing, word spacing cannot be set or tested in Slint, and 2.25 is the largest supported text size (`AMS-D66`); the raw diff pane is a focusable, keyboard-scrollable region (`AMS-D65`) and the keyboard proof passed (RK1 to RK7). The verification pass is TST-53 to TST-59 in `agentmindstudio.sourcecode.md`.

## 7. Unknowns the UI and diagnostics keep visible

Detected client version versus the adapter verification range; whether a layer is loaded by the running client; whether an external editor or process rewrote a file after the scan; whether a target supports an exact semantic equivalent; whether an MCP command or remote endpoint is trustworthy; whether a downloaded skill's source changed since installation; whether a client needs reload, restart or a new session; whether a value is an ordinary string or an embedded secret not matching known patterns; whether a per-client credential difference is intentional (preserve unless explicitly replaced).

## 8. Open design gate

The design direction is Patchbay (`AMS-D26`): a binding is a plug, a client is a socket panel, coverage is the panel, and the apply review is an interlock in which Apply stays inert until the loss and the targets are acknowledged; state is carried by a drawn lamp and a word before colour. Dark is the primary look, light is a separate cream palette, and high contrast is a token set switched by AMS code because Slint has no high-contrast signal. The per-screen proposals are accepted (`AMS-D64`, verdicts below) and the production screens are built from them; gate GT-07 is passed for Phase 0 with the items below deferred. Open items: the Windows UI Automation `expanded` state of the combo box, screen reader transcripts, apply-review placement (`AMS-Q58`), the semantic differ and side-by-side scroll sync (`AMS-Q64`), density options, localization (`AMS-Q27`), and how the controls the flows need (navigation, breadcrumb, data table or matrix, tabs, toggle group, badges, alert, dialog, side sheet, tooltip, progress, collapsible, toast, radio group, checkbox, search) are provided (`AMS-Q16`). Flow behaviour in section 3 and the accessibility criteria in section 6 are the contract the design must satisfy.

Design review verdicts per screen (`AMS-D64`; the proposals of `docs/spikes/spk-10-slint-design/results.md`, second pass item 7, accepted as written). Tasks DR-1 to DR-8 are listed in the roadmap under Phases 1, 2 and 4.

| Screen | Verdict | Task |
|---|---|---|
| SCR-1 Overview | Keep | none |
| SCR-2 Clients | Revise: owner chip "you" drawn as a large circle; empty space in the layer cards | DR-1 |
| SCR-3 Inventory | Revise: the tree pane is too narrow and labels collapse to "..." | DR-2 |
| SCR-4 Coverage | Keep (minor: elided "Intentional override" in the legend text; legend far below the grid) | DR-4 |
| SCR-5 Comparison | Keep, with one Discuss: the raw diff pane is not keyboard-scrollable; closed by `AMS-D65` | DR-7 |
| SCR-6 Plan and apply review sheet | Keep | none |
| SCR-7 Skills catalog | Revise: the Discover, Installed, Initialize control stretches; list cards cut the warning text | DR-8 |
| SCR-8 Error panel and the page states (loading, empty, error, busy, conflict, stale) | Keep | none |
| SCR-9 Instructions | Keep | none |
| SCR-10 Activity | Keep | none |
| SCR-11 Settings | Revise: Mode, Theme and Add a folder stretch to the full panel width | DR-3 |
| SCR-12 Raw Config | Keep | none |
| SCR-13 About, restore sheet and confirm sheet | Keep | none |
| All screens (shared) | Revise: the breadcrumb covers only six routes; text spacing and text size (met in the design studio, to build in the product screens, `AMS-D66`) | DR-4, DR-5, DR-6 |

## 9. Terminology shown to users

- Artifact: a reusable AI setup item such as an MCP server, skill or instruction.
- Layer: one global location a client reads, with ownership and priority.
- Binding: how one reusable item is represented in a specific client.
- Credential binding: client-specific environment, header, token reference or credential profile kept separate from portable MCP structure.
- Compatibility: how faithfully an item can be represented in a target client.
- Dry-run: a preview with no files modified.
- Snapshot: a recoverable copy made immediately before a change.
- Drift: a source changed outside AMS after it was last scanned.
- Secret dependency: the name of a required credential or environment variable, not its value.

## 10. Journeys (acceptance walkthroughs)

The seven journeys A to G are the scenarios TST-29 to TST-35 in `agentmindstudio.sourcecode.md`: first inventory, safe MCP sync, instruction comparison read-only, external edit conflict, skill installation, automatic recovery, coverage gap. The update check (FLOW-18) is TST-60.
