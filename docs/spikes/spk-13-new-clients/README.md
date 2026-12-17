# SPK-13: Claude Code, Cursor and Cline - installs, global configuration facts, metadata-only probes, synthetic fixtures

Status: research complete (2026-12-18). No client program was started: versions come from file metadata and the extension list. No Cargo command was run. Proofs that need a client window, a sign-in or a write to the real profile are listed as blocked in section 9.
Date of every documentation read and of every probe: 2026-12-18.
Pack documents read: introduction (sections 5 and 6), roadmap (Phase 6), decisions AMS-D2, AMS-D3, AMS-D10, AMS-D11, AMS-D27, AMS-D38, AMS-D57, AMS-D88 to AMS-D90, AMS-D97, and `docs/spikes/spk-07-client-probes/README.md` (method and metadata-only rule, reused here).

## 1. Result in short

| Client | Installed on the reference host | Version | Global MCP | Global skills | Global instruction |
|---|---|---|---|---|---|
| Claude Code | VS Code extension present before this spike; standalone CLI not installed (no install needed, section 3) | 2.1.341 (extension) | `%USERPROFILE%\.claude.json`, key `mcpServers` (user scope) and `projects.<path>.mcpServers` (local scope) | `%USERPROFILE%\.claude\skills\<name>\SKILL.md` | `%USERPROFILE%\.claude\CLAUDE.md` and `%USERPROFILE%\.claude\rules\*.md` |
| Cursor | installed for this spike (winget, user scope) | 3.34.23 | `%USERPROFILE%\.cursor\mcp.json` | `%USERPROFILE%\.cursor\skills\` and `%USERPROFILE%\.agents\skills\` | no user-wide file in the editor (User Rules live in application state); `%USERPROFILE%\.cursor\rules\*.mdc` is read by self-hosted workers only |
| Cline | VS Code extension installed for this spike | 4.1.30 | `%USERPROFILE%\.cline\data\settings\cline_mcp_settings.json` | `%USERPROFILE%\.cline\skills\` and `%USERPROFILE%\.agents\skills\` | `%USERPROFILE%\.cline\rules\*.md`, `%USERPROFILE%\Documents\Cline\Rules\`, `%USERPROFILE%\.agents\AGENTS.md` |

Fixtures: 124 files in three new folders (`fixtures/clients/claude-code/` 44, `cursor/` 38, `cline/` 42), 9 manifests, 99 cases. No change to the core domain is needed (section 8).

## 2. Method and safety

- Metadata only, as in SPK-7 section 2. Read: directory listings, file sizes, attribute flags (reparse point), modification dates, the byte-order mark of a file, top-level key names and value types of JSON files (server names, paths, accounts and values were not printed), the file version resource of an executable, a package manifest, the extension list and extension folder names. For the installed Cline extension the bundled script was searched for path and environment-variable names; nothing was executed.
- No file content was printed or copied. No path with the user name was recorded: tokens `%USERPROFILE%`, `%APPDATA%`, `%LOCALAPPDATA%` are used.
- No client was started, no `--version` call was needed (every version came from metadata), nobody signed in, no account or plan was touched.
- No real client configuration was modified. Installs touched only their own install folders (section 3); `%USERPROFILE%\.cursor\`, `%APPDATA%\Cursor\` and `%USERPROFILE%\.cline\` kept their modification dates.
- Vendor documentation was read with a plain page fetch on 2026-12-18 (URLs in section 4).
- The probe covered the documented global files and folders, the managed-policy folders, the environment overrides, and the VS Code extension folder.

## 3. Installs (owner rules: user scope, no sign-in, system drive stays above 6 GB)

Order: Claude Code, Cursor, Cline.

| Order | Client | Action | Where | Version | Installer size | Free on the system drive before, after | Uninstall command |
|---|---|---|---|---|---|---|---|
| 1 | Claude Code | none | the VS Code extension folder `%USERPROFILE%\.vscode\extensions\anthropic.claude-code-2.1.341-win32-x64\` (an older `2.1.301` folder also exists) bundles `resources\native-binary\claude.exe` (290 MB, file version 2.1.341.0) | 2.1.341 | - | 8.09 GB, unchanged | not applicable (nothing installed) |
| 2 | Cursor | `winget install --id Anysphere.Cursor --exact --source winget --scope user --silent --custom "/MERGETASKS=!runcode,!addtopath,!addcontextmenufiles,!addcontextmenufolders,!associatewithfiles,!desktopicon"` | `%LOCALAPPDATA%\Programs\cursor\` (Inno Setup, user scope; PATH, context menu and file association tasks switched off, no launch after install) | 3.34.23 (`Cursor.exe` file version; `product.json` version; uninstall registry entry "Cursor (User)") | 172 MB (header of the installer URL) | 8.09 GB, 7.35 GB (a drop of about 0.74 GB) | `winget uninstall --id Anysphere.Cursor --exact --scope user` (or `%LOCALAPPDATA%\Programs\cursor\unins000.exe /VERYSILENT`) |
| 3 | Cline | `code --install-extension saoudrizwan.claude-dev` (existing VS Code, no window) | `%USERPROFILE%\.vscode\extensions\saoudrizwan.claude-dev-4.1.30\` (62.7 MB) | 4.1.30 (extension list and package manifest) | - | 7.35 GB, 7.27 GB | `code --uninstall-extension saoudrizwan.claude-dev` |

Why Claude Code was not installed: the host already holds a working extension of the same product, and the standalone CLI would read and may overwrite the same real profile (`%USERPROFILE%\.claude.json` holds a signed-in account object and app state). The extension's bundled `claude.exe` gives the version from metadata. The consequence is that surface `claude-code-cli` has no verified version (AMS-D27 rule: unverified until an install exists); see AMS-Q79.

The installed Cursor and Cline stay on the host for the later MCP connection test (local stdio servers only). After the spike the system drive has 7.28 GB free. The Cursor and Cline user data that existed before the installs (`%USERPROFILE%\.cursor\mcp.json`, `%USERPROFILE%\.cline\data\settings\cline_mcp_settings.json`) are leftovers of earlier use of those clients; they were not changed.

## 4. Documentation read (all on 2026-12-18)

| Client | Page | Used for |
|---|---|---|
| Claude Code | https://code.claude.com/docs/en/mcp | scopes (local, project, user), `~/.claude.json`, project `.mcp.json`, precedence, expansion `${VAR}` and `${VAR:-default}`, transport spellings, per-project toggle lists |
| Claude Code | https://code.claude.com/docs/en/settings | settings files, `CLAUDE_CONFIG_DIR`, hot reload of settings, broken-file behaviour, `.claude.json` is written by the client |
| Claude Code | https://code.claude.com/docs/en/claude-directory | every global file (`CLAUDE.md`, `rules/`, `skills/`, `commands/`, `agents/`), front-matter field lists, `.claude.json` |
| Claude Code | https://code.claude.com/docs/en/managed-settings | managed policy folder on Windows (`%ProgramFiles%\ClaudeCode\`, files `managed-settings.json`, `managed-settings.d\`, `managed-mcp.json`); the old `%ProgramData%\ClaudeCode\managed-settings.json` path is not read |
| Cursor | https://docs.grok.com/build/agents-window/mcp (the editor pages moved there; the vendor now names the editor "Grok Build" in them while the files keep the `.cursor` names) | `mcp.json` global and project, fields, interpolation, static OAuth `auth` object |
| Cursor | https://docs.grok.com/build/agents-window/customize-cursor | table "What each surface reads from your home folder" |
| Cursor | https://docs.grok.com/build/agents-window/rules | project rules `.mdc`, user rules, team rules, `AGENTS.md`, precedence Team, then Project, then User |
| Cursor | https://docs.grok.com/build/agents-window/skills | skill roots per surface, compatibility roots, nested folders, skill sync |
| Cursor | https://docs.grok.com/build/features/mcp-servers | the separate terminal client (`grok`) reads `~/.grok/config.toml`, and also `~/.claude.json`, `.cursor/mcp.json` and project `.mcp.json` |
| Cline | https://docs.cline.bot/getting-started/config | configuration directory layout, environment variables |
| Cline | https://docs.cline.bot/mcp/configuring-mcp-servers | MCP settings file for the CLI and the extensions, `CLINE_MCP_SETTINGS_PATH` |
| Cline | https://docs.cline.bot/customization/cline-rules | rule locations, Windows `Documents\Cline\Rules`, OneDrive variants |
| Cline | https://docs.cline.bot/customization/skills | skill roots, `name` must equal the directory name, global wins over project on a name clash |

The Cursor documentation host and product name changed since SPK-7 (the old `cursor.com/docs` URLs answer with a redirect to `docs.grok.com`). The documentation list in section 5.6 of the introduction names the refreshed pages.

## 5. Facts per client

### 5.1 Claude Code (surfaces: terminal CLI, VS Code extension, JetBrains plugin, desktop app; they read the same files)

| Artefact | Facts |
|---|---|
| MCP | `%USERPROFILE%\.claude.json` (JSON, no comments documented, no schema version). Three scopes: local (default; stored in the same file under `projects.<project path>.mcpServers`), project (`.mcp.json` in the project root, shared by version control), user (top-level `mcpServers` of the same file). Precedence local, then project, then user, then plugin servers, then claude.ai connectors; the whole server entry of the winner is used, fields are never merged. A server named in `managedMcpServers` of the managed policy ranks above all. Duplicate names across scopes are matched by name; the vendor warns in `claude mcp list` when endpoints differ. Entry fields: `type` (`stdio`, `http`, `sse`, alias `streamable-http`), `command`, `args`, `env`, `url`, `headers`; expansion `${VAR}` and `${VAR:-default}` in `command`, `args`, `env`, `url`, `headers`. Per-project on/off choices are stored by server name in `disabledMcpServers`, `enabledMcpServers` (and `enabledMcpjsonServers`, `disabledMcpjsonServers` for `.mcp.json` approval) in the same file. The file is also app state: the client overwrites it for account details, trust decisions, caches and UI toggles. A file that cannot be parsed is copied to `%USERPROFILE%\.claude\backups\.claude.json.corrupted.<timestamp>` and the client asks to reset. Managed file (organization-owned): `%ProgramFiles%\ClaudeCode\managed-mcp.json`. Environment override: `CLAUDE_CONFIG_DIR` replaces the home folder (settings, history, plugins and the `.claude.json` file). Shared by CLI, VS Code, JetBrains and desktop. |
| Skill | `%USERPROFILE%\.claude\skills\<name>\SKILL.md`: directory plus YAML front matter. Documented fields: `name`, `description`, `when_to_use`, `argument-hint`, `arguments`, `disable-model-invocation`, `user-invocable`, `allowed-tools`, `disallowed-tools`, `model`, `effort`, `context`, `agent`, `background`, `hooks`, `paths`, `shell`, `metadata`, `license`, `compatibility`. `%USERPROFILE%\.claude\commands\<name>.md` is the same mechanism as a single file; the vendor recommends skills for new work. Project `.claude\skills\` is the closer layer. The pages read do not list `%USERPROFILE%\.agents\skills` for Claude Code; the other tools in this pack read the `.claude\skills` root (AMS-D52 context, introduction section 5.5). |
| Instruction | `%USERPROFILE%\.claude\CLAUDE.md` (loaded at session start in every project; a project `CLAUDE.md` loads next to it and the vendor says that on a conflict the model may follow either) and `%USERPROFILE%\.claude\rules\*.md` (optional `paths:` front matter: a rule without it loads at session start, a rule with it loads when a matching file is read, written or edited). `AGENTS.md` can be loaded in place of `CLAUDE.md` in a project. Read-only in AMS. |
| Settings (outside the three artefacts) | `%USERPROFILE%\.claude\settings.json` (user), project `.claude\settings.json` and `.claude\settings.local.json`, managed `managed-settings.json`. Precedence managed, then command line, then project local, then project, then user. Most lists merge across files. The client watches these files and applies most edits to a running session; the order, keys and hooks are outside AMS's MVP artefacts. |
| Reload | Settings: watched, applied without restart. MCP: a changed `.claude.json` is read at session start; the pages read give no hot-reload statement for it (`/mcp` reconnects a server). Skills: `/reload-plugins` is documented for plugins only. Instructions: session start. Treat as "new session" until exercised. |
| Deprecated or older | `commands/` (use skills); the Windows path `%ProgramData%\ClaudeCode\managed-settings.json` is no longer read. |

### 5.2 Cursor (surfaces: editor; older CLI `cursor-agent`; a separate terminal client `grok`)

| Artefact | Facts |
|---|---|
| MCP | `%USERPROFILE%\.cursor\mcp.json` (global) and `.cursor\mcp.json` in a project. JSON, top-level `mcpServers`; the vendor example holds a `//` comment line, but the page does not say the file accepts comments. Stdio entry: `type`, `command`, `args`, `env`, `envFile` (stdio only). Remote entry: `url`, `headers`, optional `auth` object (`CLIENT_ID`, `CLIENT_SECRET`, `scopes`). Interpolation in `command`, `args`, `env`, `url`, `headers`: `${env:NAME}`, `${userHome}`, `${workspaceFolder}`, `${workspaceFolderBasename}`, `${pathSeparator}`, `${/}`. Read by the editor and the older CLI; not by hosted cloud agents; a self-hosted worker reads command and loopback-URL servers of its own `~/.cursor/mcp.json`. The terminal client `grok` has its own `~/.grok/config.toml` and also reads `.cursor/mcp.json`. Precedence between the user and the project file for one server name is not stated. Reload: not stated in the pages read. No environment override of the home folder was found in the pages read. |
| Skill | User roots `%USERPROFILE%\.cursor\skills\` and `%USERPROFILE%\.agents\skills\` (the only root read by both the editor and the terminal client); project roots `.cursor\skills\` and `.agents\skills\`; compatibility roots `.claude\skills\`, `.codex\skills\`, `~\.claude\skills\`, `~\.codex\skills\`. Each skill is a folder with `SKILL.md`; the skills root is walked recursively, so grouping folders are allowed. The setting "Sync Skills for Cloud Agents" moves the contents of `%USERPROFILE%\.cursor\skills\` into synced storage when turned on, so the folder can be emptied by the client. Same-name precedence is not stated. |
| Instruction | The editor has no user-wide rule file: User Rules are set in the application and stored in application state (`%APPDATA%\Cursor\User\globalStorage\state.vscdb`, a binary database). Project rules are `.cursor\rules\*.mdc` with front matter `description`, `globs`, `alwaysApply`; a plain `.md` file there is ignored by the editor (the terminal client reads it). `AGENTS.md` in the project root and subfolders. `%USERPROFILE%\.cursor\rules\*.mdc` is loaded by self-hosted workers only. Documented precedence Team, then Project, then User rules. The older project file `.cursorrules` is project scope and out of AMS's scope (AMS-D3). Read-only in AMS. |
| Other global files | `%USERPROFILE%\.cursor\commands\`, `agents\`, `hooks.json`, `plugins\local\`: outside the three artefacts. |

### 5.3 Cline (surfaces: VS Code extension, CLI, desktop app, SDK; the configuration folder is shared)

| Artefact | Facts |
|---|---|
| MCP | `%USERPROFILE%\.cline\data\settings\cline_mcp_settings.json` (JSON, top-level `mcpServers`). Observed shape on the reference host: each server holds `transport` (an object with `type`, `command`, `args`, optional `env`; remote forms use `url` and `headers` with type `streamableHttp` or `sse`) and an optional `disabled` flag. Environment overrides found in the vendor pages and in the installed extension: `CLINE_MCP_SETTINGS_PATH` (the file itself), `CLINE_DATA_DIR` (replaces `.cline\data`), `CLINE_DIR` (replaces `.cline`). The installed extension 4.1.30 also knows two older locations and copies settings from them into the new file when it starts: `%APPDATA%\Code\User\globalStorage\saoudrizwan.claude-dev\settings\cline_mcp_settings.json` and `%USERPROFILE%\Documents\Cline\MCP\cline_mcp_settings.json` (a state flag records that the copy ran). The client writes through a temporary sibling file named `cline_mcp_settings.json.tmp.<pid>.<time>.<random>`; four such files (0 to 22 bytes) sit beside the settings file on the reference host. No project-level MCP file is documented. The same `data\settings` folder holds provider and credential files (`providers.json`, a secrets file) that an adapter must never open. Reload: not exercised; the vendor page tells the user to open the MCP panel. |
| Skill | Global `%USERPROFILE%\.cline\skills\<name>\SKILL.md` and the shared `%USERPROFILE%\.agents\skills\`; project `.cline\skills\`, `.clinerules\skills\`, `.claude\skills\`. `name` must equal the directory name; `description` up to 1024 characters. A global skill wins over a project skill of the same name. Optional folders `docs\`, `templates\`, `scripts\`. The client has a per-skill on/off toggle (state outside the skill file). |
| Instruction | Global rules in `%USERPROFILE%\.cline\rules\`; also searched: `%USERPROFILE%\Documents\Cline\Rules\`, `%USERPROFILE%\Cline\Rules\`, and `Documents\Cline\Rules` under the OneDrive folders named by `OneDrive`, `OneDriveConsumer`, `OneDriveCommercial`. Cross-tool global file `%USERPROFILE%\.agents\AGENTS.md`. Project: `.clinerules\` or `.cline\rules\`, `.cursorrules`, `.windsurfrules`, `AGENTS.md`. Workspace rules win over global ones. Each rule has a per-rule toggle (client state). A `.clinerules` file directly under the user profile folder is a project rule file of a project rooted at the profile, not a global source. Read-only in AMS. |
| Other global files | `workflows\`, `hooks\`, `agents\`, `plugins\`, `cron\` under `.cline\`, and `Documents\Cline\Workflows`, `Hooks`, `Plugins`: outside the three artefacts. Hooks and plugins can run code. |

## 6. Probe results on the reference host (metadata only)

Reference host: Windows 11 Pro 23H2 (build 22631) x64, 8-core AMD Ryzen 7 6800H laptop CPU, integrated AMD Radeon GPU, 24 GB RAM. Environment overrides `CLAUDE_CONFIG_DIR`, `CLINE_DIR`, `CLINE_DATA_DIR`, `CLINE_MCP_SETTINGS_PATH`, `CLINE_HOOKS_DIR`, any `CURSOR_*` variable: none set.

### 6.1 Claude Code

| Path | Result |
|---|---|
| `%USERPROFILE%\.claude.json` | file, 61,783 B, not a link, no byte-order mark, parses as JSON; 28 top-level keys (app state, caches, an account object, feature-flag caches, usage caches, `mcpServers` with 1 server of a command type, `projects` empty) |
| `%USERPROFILE%\.claude\settings.json` | file, 1,160 B, JSON, keys `model`, `hooks`, `modelSettings` |
| `%USERPROFILE%\.claude\settings.local.json`, `commands\`, `rules\`, `mcp.json` | absent |
| `%USERPROFILE%\.claude\CLAUDE.md` | file, 229 B, 3 lines |
| `%USERPROFILE%\.claude\skills\` | directory with 26 children, 23 of them reparse points, 25 holding a `SKILL.md` |
| `%USERPROFILE%\.claude\agents\`, `plugins\`, `hooks\`, `backups\`, `projects\`, `sessions\` and others | directories (not sources for the three artefacts) |
| `%USERPROFILE%\.claude\.mcp.json` | file, JSON with one `mcpServers` object of 1 server; not a documented user source (it is the project file of a project opened at the `.claude` folder) |
| a credentials file under `%USERPROFILE%\.claude\` | exists; never opened |
| `%ProgramFiles%\ClaudeCode\managed-settings.json`, `managed-mcp.json`, `%ProgramData%\ClaudeCode\managed-settings.json`, `%APPDATA%\Claude\claude_desktop_config.json` | absent |
| Version | extension `anthropic.claude-code` 2.1.341 (extension list, package manifest, bundled `claude.exe` file version 2.1.341.0); an older extension folder 2.1.301 is also present |

### 6.2 Cursor

| Path | Result |
|---|---|
| `%USERPROFILE%\.cursor\` | directory; holds `extensions\` and `mcp.json` only |
| `%USERPROFILE%\.cursor\mcp.json` | file, 178 B, not a link, no byte-order mark, JSON with `mcpServers` of 1 server (field `command`) |
| `%USERPROFILE%\.cursor\skills\`, `rules\`, `commands\`, `agents\`, `hooks.json`, `plugins\`, `AGENTS.md` | absent |
| `%USERPROFILE%\.agents\skills\` | directory (the shared root of the skills runner) |
| `%APPDATA%\Cursor\User\settings.json` | file, 38 B |
| `%APPDATA%\Cursor\User\globalStorage\state.vscdb` | file, 800 KB (819,200 B), binary state database (holds the editor's User Rules); never opened |
| Install (before this spike) | none: `%LOCALAPPDATA%\Programs\cursor` absent, no uninstall entry, no `cursor` command |
| Install (after this spike) | `%LOCALAPPDATA%\Programs\cursor\Cursor.exe`, file and product version 3.34.23, `product.json` `dataFolderName` `.cursor`; the install did not change the three user-data locations above |

### 6.3 Cline

| Path | Result |
|---|---|
| `%USERPROFILE%\.cline\data\settings\cline_mcp_settings.json` | file, 1,193 B, not a link, no byte-order mark, JSON with `mcpServers` of 5 servers; each has a `transport` object (3 with `disabled`); transport keys seen: `type`, `command`, `args`, `env` |
| `%USERPROFILE%\.cline\data\settings\` | also `global-settings.json` (60 B), `models.json` (852 B), `providers.json` (1,489 B), and 4 temporary leftovers of the settings file (0 to 22 B); `%USERPROFILE%\.cline\data\` holds `globalState.json` and a secrets file (never opened) |
| `%USERPROFILE%\.cline\rules\`, `skills\`, `workflows\`, `hooks\` | absent (valid empty state) |
| `%USERPROFILE%\.clinerules` | a file (762 B, 32 lines) directly under the profile folder: a project rule file, not a global source |
| `%USERPROFILE%\Documents\Cline\` | directory with `Rules\`, `Workflows\`, `Hooks\` (empty) and `MCP\` (a folder `context7-mcp` holding an npm package manifest and its dependencies, no `cline_mcp_settings.json`) |
| `%APPDATA%\Code\User\globalStorage\saoudrizwan.claude-dev\` | absent before and after the install |
| `%USERPROFILE%\.agents\skills\` | directory (shared root); `%USERPROFILE%\.agents\AGENTS.md` absent |
| Install (before this spike) | none: no extension folder, no `cline` command |
| Install (after this spike) | extension `saoudrizwan.claude-dev` 4.1.30 (`engines.vscode` ^1.101.0, `main` `dist/extension.js` 24.8 MB; activation events `onLanguage`, `onUri`, `onStartupFinished`), never activated |

## 7. Fixtures

Location: `fixtures/clients/<client>/<artefact>/` with `manifest.json` and `cases/<case-id>/...`, same layout and manifest fields as SPK-7 section 7. Case folders are fake roots: `home` (user profile), `project-layer`, `managed-layer`, and the override folders `claude-config-dir` and `cline-dir`. All content is synthetic: endpoints use `example.invalid`, credential references start with `AMS_FAKE`, project keys use the synthetic form `C:/Users/test/project`.

| Client | Artefact | Cases | Files | What the cases cover |
|---|---|---|---|---|
| claude-code | mcp | 14 | 17 (with the manifest) | empty, valid-layers (user, local and project scope, collision, alias pair, local tool with credential reference, unrelated app state), local-scope-only, binding-diff, unknown-field, malformed, bom-prefixed, duplicate-key, comments-in-json, type-alias-and-expansion, disabled-toggle, config-dir-override, managed-layer, linked-file (generated) |
| claude-code | skill | 12 | 15 | valid, client-fields, malformed, name-dir-mismatch, duplicate-same-name, bom-prefixed, yaml-invalid-colon, no-front-matter, empty-root, commands-equivalent, config-dir-override, linked-skill-folder (generated) |
| claude-code | instruction | 10 | 12 | claude-md-only, rules-activation-set, rules-paths-wrong-type, rules-malformed-front-matter, nested-rules, empty-file, whitespace-only, bom-prefixed, config-dir-override, linked-file (generated) |
| cursor | mcp | 10 | 11 | empty, valid-layers, binding-diff, unknown-field, static-oauth (auth object, envFile, interpolation), malformed, bom-prefixed, duplicate-key, comments-in-json, linked-file (generated) |
| cursor | skill | 12 | 15 | valid, malformed, name-dir-mismatch, duplicate-same-name (Cursor root against the shared root), bom-prefixed, yaml-invalid-colon, no-front-matter, empty-root, agents-root, compat-roots, nested-skill-dirs, linked-skill-folder (generated) |
| cursor | instruction | 8 | 12 | mdc-activation-set (four rule types), md-extension-ignored, no-front-matter, malformed-front-matter, nested-rules, empty-file, bom-prefixed, user-rules-not-files |
| cline | mcp | 12 | 16 | empty, valid-layers (current file plus the older VS Code storage file), older-flat-shape, binding-diff, unknown-field, malformed, bom-prefixed, duplicate-key, comments-in-json, leftover-temp-files, cline-dir-override, linked-file (generated) |
| cline | skill | 11 | 14 | valid, malformed, name-dir-mismatch, duplicate-same-name, bom-prefixed, yaml-invalid-colon, no-front-matter, empty-root, agents-root, cline-dir-override, linked-skill-folder (generated) |
| cline | instruction | 10 | 12 | rules-roots, agents-md, toggle-state-not-a-file, empty-file, whitespace-only, bom-prefixed, nested-rules, home-clinerules-file, cline-dir-override, linked-file (generated) |

Totals: 99 cases, 124 files including 9 manifests (claude-code 44, cursor 38, cline 42). Eight cases carry `generated_at_run_time` (a link or junction cannot be stored in version control; the procedure is SPK-7 section 7, reparse-point fixtures). The manifest of each artefact holds `docs`, `docs_reviewed_on` and `source_client_version` as in SPK-7.

Checks run: every file listed in a manifest exists and no case file is unlisted; every JSON fixture parses with a lenient parser except the three `malformed` cases; nine fixtures carry a byte-order mark (the `bom-prefixed` cases); a pattern scan for credential-looking values is part of the pre-commit grep in the report.

Not proven by these fixtures: byte-exact round trips and write preservation (TST-41), and the behaviour of the real clients on the malformed, comment and duplicate-key shapes (no client was started).

## 8. Proposed capability rows and adapter design notes

### 8.1 Capability rows (proposal; none is writable before its proof, AMS-D88, AMS-D90)

| Surface | Artefact | Read | Write candidate | Version to verify | What a TST-41 proof needs | Status |
|---|---|---|---|---|---|---|
| `claude-code-vscode` | MCP | yes: `.claude.json` `mcpServers`, plus per-project `projects.*.mcpServers` as a read-only per-project layer | yes, user scope only: the top-level `mcpServers` object | extension 2.1.341 (file version of the bundled `claude.exe`) | a textual edit that changes only the targeted entry in a 60 KB file full of app state; unknown fields, expansion text and the per-project lists survive; atomic write with a precondition on the file hash; refuse while the client holds the file changed (two writers); a malformed or linked file blocks | candidate, file proof not blocked; client-load check blocked (section 9) |
| `claude-code-cli`, `-jetbrains`, `-desktop` | MCP | yes, same file | no (sibling, AMS-D89) | not verifiable (no CLI install) | none until an install exists | unverified |
| `claude-code-vscode` | skill | yes: `.claude\skills`; `commands\` listed as the single-file form | yes (folder engine; links are read-only, AMS-D38) | 2.1.341 | the folder layout proof of the Codex and Kiro rows on this root; the read model must not follow the 23 links of the host | candidate |
| `claude-code-vscode` | instruction | yes: `CLAUDE.md`, `rules\*.md` with `paths` | no (read-only by rule) | 2.1.341 | TST-28 only | read-only |
| `cursor-editor` | MCP | yes: `%USERPROFILE%\.cursor\mcp.json` | yes: JSON object, no app state beside the servers on the host | 3.34.23 | round trip on the interpolation forms `${env:NAME}`, `${userHome}`; the `auth` object kept; unknown fields kept; the comment tolerance of the real parser decided first (AMS-Q21) | candidate, file proof not blocked; client-load check blocked: the first-run flow of the editor is assumed to ask for a Cursor sign-in, nothing was launched |
| `cursor-agent-cli` | MCP | yes, same file | no (sibling) | not verifiable (older CLI not installed) | none until an install exists | unverified |
| `cursor-editor` | skill | yes: `.cursor\skills`, `.agents\skills`, the compatibility roots | yes in `.cursor\skills` only | 3.34.23 | folder layout proof; the skill-sync setting can move the folder content into synced storage, so a write is refused when the folder is empty and the setting is on (not detectable from files; AMS-Q83) | candidate |
| `cursor-editor` | instruction | `.cursor\rules\*.mdc` readable (worker-only source); the editor's User Rules are not a file | no | 3.34.23 | TST-28 only | read-only; the user-wide editor row is unavailable (state database) |
| `cline-vscode` | MCP | yes: `.cline\data\settings\cline_mcp_settings.json` (and the two older locations as deprecated read-only sources) | yes: the `mcpServers` object, `transport` shape | extension 4.1.30 | round trip of the `transport` shape and of the `disabled` flag; unknown fields at server and transport level kept; never touch the sibling credential files; ignore `*.tmp.*` siblings; verify the older flat shape is read at all before any write to a file in that shape | candidate, file proof not blocked; client-load check blocked: running a task needs a provider account or key, nothing was launched |
| `cline-cli` | MCP | yes, same file | no (sibling) | not verifiable (CLI not installed) | none until an install exists | unverified |
| `cline-vscode` | skill | yes: `.cline\skills`, `.agents\skills` (valid empty state on the host) | yes | 4.1.30 | folder layout proof; the host has no root to observe, so the row stays unverified like the Kilo skill declarations (AMS-D90) | unverified |
| `cline-vscode` | instruction | yes: `.cline\rules`, `Documents\Cline\Rules`, `~\Cline\Rules`, OneDrive variants, `.agents\AGENTS.md` | no | 4.1.30 | TST-28 only | read-only |

### 8.2 Adapter design notes

- Shared readers that apply: JSON for the three MCP files (a JSONC reader is a superset and also covers the unproven comment tolerance, AMS-Q21); Markdown front matter for every skill, for Claude `rules\*.md` (key `paths`) and for Cursor `.mdc` rules (keys `description`, `globs`, `alwaysApply`; the delimiters are the same as in skills). TOML is not needed for these three clients.
- Source shapes: Claude `.claude.json` is one file with two layers inside it (user scope at the top level, local scope under each project key); the existing "merged from several files" shape of the Kilo adapter and the layer identity of the closer-layer fixtures cover the read side. The adapter must read only the keys it needs and never print or log the rest of the file (it holds an account object and caches).
- Credential reference forms (TST-10): Claude `${VAR}` and `${VAR:-default}`; Cursor `${env:NAME}` and, in the `auth` object, the same form for `CLIENT_ID` and `CLIENT_SECRET`; Cline entries on the host use plain values and `env` maps (names only are recorded). Only names are normalised.
- Deprecated or older paths to warn about without moving anything: Cline's two older MCP settings locations (VS Code storage and `Documents\Cline\MCP`), `.claude\commands\` (use skills), the `%ProgramData%\ClaudeCode` managed path (not read by the client), project-level `.cursorrules` and `.clinerules` (project scope, out of scope), Cline's `Documents\Cline\*` compatibility roots next to `.cline\*`.
- Environment overrides: `CLAUDE_CONFIG_DIR`, `CLINE_DIR`, `CLINE_DATA_DIR`, `CLINE_MCP_SETTINGS_PATH` replace the source. The home resolution follows the Codex precedent (AMS-D39): the variable first, then the profile; both candidates are listed in diagnostics, fixtures `config-dir-override` and `cline-dir-override`.
- Noise a scan must tolerate: Cline temporary leftovers beside the settings file, Cursor's binary state database, the many non-source folders under `.claude\` and `.cline\data\`, and links (AMS-D38).
- Core domain: no change is needed. The three clients fit the existing Surface, Source, layer and capability-row model: files are shared sources with several surfaces, local scope is a layer, the managed file is an organisation-owned read-only layer, the version comes from metadata (AMS-D88). Two points belong to the adapter contract review and are recorded as questions: how a layer inside one file is named (AMS-Q80) and the write unit of a file the client also overwrites (AMS-Q81).

## 9. Blocked or deferred proofs

| Proof | Needs | Reason it is blocked |
|---|---|---|
| Client-load check for Claude Code (a session that loads an AMS-planned server) | a real session of the signed-in extension | it writes to the real profile (`.claude.json` account and trust state) and uses the signed-in account: the owner's yes per run |
| Client-load check for Cursor | launching the editor window | the first-run flow is assumed to need a sign-in; no sign-in was made. Stop and ask before any launch |
| Client-load check for Cline | launching VS Code with the extension and a task | a task needs a model provider account or key; the MCP panel was not opened |
| Version of `claude-code-cli`, `cursor-agent-cli`, `cline-cli` | installing those programs | not installed; the three surfaces stay unverified (AMS-Q79) |
| Reload behaviour of every MCP file | a launched client | not exercised; the pack treats it as "new session" until proven |
| Same-name precedence between the Cursor user and project MCP file, and between Cursor skill roots | a launched client | the vendor pages do not state it |

## 10. Open questions (in the pack)

AMS-Q79 (surface set and names, installs for the CLI surfaces), AMS-Q80 (Claude local scope and managed layer), AMS-Q81 (write unit of `.claude.json`), AMS-Q82 (Cline MCP shapes and older locations), AMS-Q83 (state that lives outside files: Cursor User Rules, skill sync, per-rule and per-skill toggles), AMS-Q84 (which client-load checks to run and who runs them).

## 11. Files and cleanup

- Written: this folder, `fixtures/clients/claude-code/`, `fixtures/clients/cursor/`, `fixtures/clients/cline/`, the pack documents.
- Created and deleted: a generator script and its folder under `%TEMP%` (`ams-spk13`).
- Left installed on purpose: Cursor 3.34.23 and the Cline extension 4.1.30 (uninstall commands in section 3).
