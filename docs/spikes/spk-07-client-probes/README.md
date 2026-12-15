# SPK-7: Client probes on the reference host, version evidence, VS Code profile resolution, fresh fixtures

Status: research complete and the runnable hands-on parts run on 2026-12-15 (section 11: P6-12 home semantics, TST-40 link classification, a re-check of client versions). Proofs that need a client launched with authentication, a second profile or an install are listed as blocked in section 11. Recommendations below are advice; section 12 states which ones the proofs confirmed.
Date of probe and of every documentation read: 2026-12-15.
Pack documents read: roadmap (Phase 0, GT-03, GT-04), hallucination (AMS-Q18, AMS-Q19, AMS-Q56, AMS-D2, AMS-D4, AMS-D10, AMS-D15, AMS-D21), introduction (section 2 and section 5), sourcecode (section 5 scenarios).

## 1. Questions answered

| Id | Question | Short answer | Confidence |
|---|---|---|---|
| AMS-Q56 | Which clients are installed here | Four of the five surfaces have a real footprint, only two have a verifiable version; see section 3 | high |
| AMS-Q18 | May version detection launch client processes | Recommend metadata-only detection by default; a version command stays an explicit user action | medium |
| AMS-Q19 | How to resolve the active VS Code profile paths | Read profile metadata for candidates, never infer the active one from files alone; ask the editor command line only on explicit request; otherwise mark unknown | medium |

GT-03 and GT-04 evidence is proposed in section 9.

## 2. Method and safety

- Read-only. Only `--version` style commands, directory listings, file attributes, and key or shape inspection were used. Version commands that were run: `kiro-cli --version`, `codex --version`, `gh --version`, `code --version`, `code --list-extensions --show-versions`, `node --version`, `npm --version`, `git --version`, `npm ls -g --depth=0`, `gh extension list`.
- No config file content was copied. For JSON the probe printed key names and value types. For TOML it printed table-header shapes with names replaced. For skill manifests it printed front-matter key names and counts. Server names, project paths, accounts, endpoints and tokens were not recorded.
- No real client file was modified. Nothing was installed.
- Paths below use `%USERPROFILE%`. The Kiro folder is `%USERPROFILE%\.kiro\`; the environment override `KIRO_HOME` is set on the reference host and equals that default folder.
- Fixtures are synthetic and follow section 7.

## 3. Installed clients (AMS-Q56)

| Client or surface | Installed here | Version evidence | How obtained | Launches the client |
|---|---|---|---|---|
| Kiro CLI | yes | 3.10.3 | `kiro-cli --version`; the executable's file-version resource and the uninstall registry entry also read 3.10.3 | the command does; the other two do not |
| Kiro IDE | user data present, binary not located | none | the roaming data folder `%APPDATA%\Kiro\User` and the user extension folder under `%USERPROFILE%\.kiro\` exist; no install folder or running process was found | no |
| Codex CLI | yes (npm global package) | 0.125.0 | `codex --version`; the package manifest and the bundled executable's file version also read 0.125.0 | the command does; the other two do not |
| Codex desktop app, Codex IDE extension | not verifiable | none | the Codex home holds desktop-style state files, but no app install was identified | no |
| Copilot CLI | no | none | no `copilot` binary on PATH, no global npm package, no `gh` extension. A partial `%USERPROFILE%\.copilot\` folder exists with an internal state file, an IDE-integration folder and logs, but none of the user files the docs describe | no |
| Copilot in VS Code | host yes, extension not found | VS Code 1.142.0 | `code --version`, registry entry and the editor's own package manifest agree. `code --list-extensions` shows no Copilot Chat extension. The editor's product file names `GitHub.copilot-chat` as the chat extension id | the list command launches the editor CLI |
| Kilo (VS Code extension) | yes | 7.8.40 | extension list and the extension's package manifest. A second, older folder 7.8.14 is also present | the list command launches the editor CLI |
| Kilo CLI, Kilo JetBrains | not found | none | no `kilo` binary on PATH | no |
| Claude Code (post-MVP) | VS Code extension only | 2.1.341 | extension list; no CLI on PATH | list command launches the editor CLI |
| Cursor (post-MVP) | no binary; a user config folder with an MCP file exists | none | folder listing | no |
| Cline (post-MVP) | no binary; data folder and a documents folder exist | none | folder listing | no |

Other tools present that matter to the work: Node 24.13.1, npm 11.8.0, git 2.53.0.windows.1, GitHub CLI 2.88.1.

Roadmap rule for absent clients: a missing client is a fact about the host. Copilot CLI is therefore marked unverified, and its fixtures are official-example-derived.

## 4. Probe matrix: the fifteen read rows

Verdict key: confirmed = observed on the reference host and consistent with the pack; differs = observed or documented otherwise; not verifiable = no real install or no way to prove without launching.

| Surface | Artefact | Path shape observed or documented | Format | Verdict | Notes |
|---|---|---|---|---|---|
| Codex | MCP | `%USERPROFILE%\.codex\config.toml`; env override `CODEX_HOME` not set on the reference host | TOML | confirmed, with a difference | The same file holds many non-MCP tables (project trust entries, plugin entries, hook state, UI preferences, memory flags). It has no comments on the reference host. A writer must preserve everything outside `mcp_servers`. Server entries use `command`, `args`, `url`, `enabled`, `env_vars`, `startup_timeout_sec`, plus per-tool sub-tables. Official page also lists `bearer_token_env_var`, `http_headers`, `env_http_headers`, `enabled_tools`, `disabled_tools`, `default_tools_approval_mode`. |
| Codex | Skill | `%USERPROFILE%\.agents\skills\<name>\SKILL.md` | Markdown + YAML front matter | confirmed, with a difference | Most entries there are links (41 of 53 children are reparse points) created by the skills runner. Codex's own folder also holds a small skills directory (system skills). Official page: Codex follows symlinks and does not merge same-name skills. |
| Codex | Instruction | `%USERPROFILE%\.codex\AGENTS.md`, plus an `instructions` folder and a `rules` folder with other file kinds | Markdown | confirmed, with a difference | The global `AGENTS.md` is a symbolic link (target outside the profile, zero-length link file). No override file present. Official text says "only the first non-empty file at this level", which differs from the pack's "the override filename wins" when the override is empty. |
| Kiro | MCP | `%KIRO_HOME%\settings\mcp.json` | JSON | confirmed, with a difference | Top-level has `mcpServers` and an extra `powers` object that the pack does not mention. Entries use `command`, `args`, `env`, `disabled`, `autoApprove`, `disabledTools`, `timeout`. No URL-type server present locally; the official page also defines `url`, `headers`, `oauth`, `oauthScopes`. The settings folder holds other files (CLI settings, lock files, permissions) that are not MCP sources. |
| Kiro | Skill | `%KIRO_HOME%\skills\<name>\SKILL.md` | Markdown + YAML front matter | confirmed, with a difference | 59 children, 45 of them junctions created by the skills runner. Official page (version 3.7.1 of the CLI and later): the CLI also loads `%USERPROFILE%\.agents\skills`; inside one scope the Kiro folder wins. Pack lists only the Kiro folder. |
| Kiro | Instruction (steering) | `%KIRO_HOME%\steering\*.md` | Markdown + optional YAML front matter | confirmed, with a difference | One file locally, with an `inclusion` key. Official front-matter keys are `inclusion` (always, fileMatch, manual, auto), `fileMatchPattern` (string or array), and for auto: `name` and `description`. The pack says "file-match (needs a pattern)"; the exact key spelling is camel case. `AGENTS.md` in the same folder is always included. Custom CLI agents do not load steering unless listed as resources. |
| Kilo | MCP | `%USERPROFILE%\.config\kilo\kilo.jsonc` and `kilo.json` side by side | JSONC / JSON | confirmed, with a difference | Both extensions exist here (this is TST-39 on a real host). The `.jsonc` file has comments, a `mcp` object, and many unrelated top-level keys (providers, agents, permissions, indexing, model). The `.json` file is smaller and holds `mcp` only. MCP entries use `type` (local), `command` (array), `enabled`, `environment`. Official page says Kilo reads both and deep-merges them, so "preference is undocumented" in the pack is superseded: they merge. Merge precedence between the two for same keys is not stated. |
| Kilo | Skill | Documented primary root `%USERPROFILE%\.kilo\skills`; not present on the reference host | Markdown + YAML front matter | differs | The primary root does not exist on the reference host. Skills sit in an older extension-specific folder (`%USERPROFILE%\.kilocode\skills`, 26 children, 3 links) next to a `rules` folder of the same older layout. The official skills page lists `~/.kilo/skills`, `~/.agents/skills`, `~/.claude/skills` as global trusted roots; name must equal the directory name. |
| Kilo | Instruction | `instructions` array in `kilo.jsonc` | JSONC referencing Markdown | not verifiable on the reference host | The local `kilo.jsonc` has no `instructions` key. The older `rules` folder under the extension-specific home holds one Markdown file; whether a current Kilo build reads it is not verified. Fixtures follow the pack and the official settings page. |
| Copilot CLI | MCP | documented `%USERPROFILE%\.copilot\mcp-config.json` | JSON, `mcpServers` | not verifiable on the reference host | File absent. Official text: user-level file; project `.mcp.json` or `.github/mcp.json` wins on name conflict; `$VAR`, `${VAR}`, `${VAR:-default}` expansion. The settings file is documented as JSONC; MCP file comment support is not stated. |
| Copilot CLI | Skill | documented `~/.copilot/skills` and `~/.agents/skills` | Markdown + YAML front matter | not verifiable on the reference host, pack confirmed by docs | Folder absent. Official page lists both personal roots. It also lists `/skills reload` and a `copilot skill` command family. |
| Copilot CLI | Instruction | documented `copilot-instructions.md` and `instructions/*.instructions.md` under `%USERPROFILE%\.copilot\` | Markdown | not verifiable on the reference host, pack confirmed by docs | Both absent. Official directory reference confirms the names. |
| Copilot in VS Code | MCP | `%APPDATA%\Code\User\mcp.json` (default profile) | JSON(C), `servers` + `inputs` | confirmed (default profile) | Two servers locally, one stdio entry carries gallery metadata fields (`gallery`, `version`). `inputs` is an empty array. A `mcp` folder with three sub-folders also sits in the user folder (cache or state; contents not inspected). Profile case: see section 6. |
| Copilot in VS Code | Skill | documented personal roots `~/.copilot/skills`, `~/.claude/skills`, `~/.agents/skills` | Markdown + YAML front matter | not verifiable on the reference host | The Copilot extension is not found. Of the three roots, the `.agents` one has 53 entries and the `.claude` one has 26 locally, but nothing proves VS Code reads them. The current official page defers locations to a "Skill locations" section that the fetch tool did not return; the pack's list is therefore not re-confirmed from the vendor page today. |
| Copilot in VS Code | Instruction | profile `prompts` folder, `*.instructions.md` | Markdown + YAML front matter | not verifiable on the reference host | No `*.instructions.md` or `prompts` folder exists in the user folder or the one extra profile folder. Official page confirms `applyTo`, a description for task-based discovery, and that locations depend on the harness; the editor command that lists them is now under "Chat: Open Customizations". |

### 4.1 Pack unknowns (section 5.6 of the introduction), status after probing

| Unknown | Status |
|---|---|
| File-level schema version anywhere | still unknown; none observed in any of the files inspected |
| Codex user-versus-project same-key semantics | still unknown; official page lists project scoping but not same-key merge |
| VS Code workspace-versus-profile same-name MCP and skill precedence | still unknown |
| Kilo additional-skill-path tie order | still unknown |
| Kilo `.json` versus `.jsonc` preference | partly answered: official page says both are read and deep-merged; key-level precedence still unstated |
| Kiro steering order within one scope | still unknown |
| Copilot behaviour on a real install | cannot be answered here (no install) |
| IDE-agent layers for Kiro | still unknown |

## 5. Differences from the pack that need a decision or an adapter rule

1. Kilo skills: the primary root named in the pack is absent on the reference host; the live skills sit in an older extension-specific root. Adapter must declare roots as a list and report which exist.
2. Kilo config: both `.json` and `.jsonc` exist and the vendor says they merge. TST-39 expectation ("ambiguity reported, no silent pick") fits, but "undocumented" is no longer accurate. The read model needs "merged from several files" as a first-class source shape.
3. Kiro MCP: top-level object other than `mcpServers` exists (`powers`). Unknown top-level keys must be preserved on write.
4. Kiro skills: newer CLI builds also read the shared agents root. Shared-root list for Kiro changes the cross-harness statement in section 5.6 of the introduction.
5. Codex MCP file is a general settings file. Capability row for MCP write must be scoped to the `mcp_servers` tables, and TOML round trip must be proven on a file with dozens of unrelated tables.
6. Codex global instruction: the vendor text "first non-empty file" conflicts with the pack's override rule for the empty-override case. The fixture `codex/instruction/empty-override-with-base` records the question.
7. Kiro steering key spelling: `inclusion: fileMatch` and `fileMatchPattern`. Pack text "file-match" is a display term.
8. Reparse points are common: 41 of 53 entries in the shared agents skills root, 45 of 59 in the Kiro skills root, 3 of 26 in the older Kilo root, 23 of 26 in the Claude root, and the Codex global instruction file. Scanning must classify links and must not follow them outside declared roots (TST-40 applies to skills too).
9. Skill front matter on the reference host: all 140 manifests inspected have `name` and `description`; 56 have `version`, 7 `metadata`, 5 `license`, 3 `allowed-tools`, 3 `hidden`, 1 `trigger`. No byte-order mark was found in any of the 140. Three real manifests fail a strict YAML parse because of an unquoted colon in the description (the skills runner skips them with a warning).
10. Vendor documentation moved: the Codex pages the pack lists under `developers.openai.com/codex` now redirect to `learn.chatgpt.com`; the VS Code pages were restructured around "customizations" and harnesses. The pack's documentation list needs refreshed URLs (section 10).
11. Copilot CLI: `config.json` is documented as internal state; user settings moved to `settings.json` (JSONC). Neither is an MCP source, but the adapter must not treat `config.json` as one.

## 6. AMS-Q18 and AMS-Q19

### AMS-Q18: may version detection launch client processes in read-only mode

| Option | Evidence from the reference host | Cost |
|---|---|---|
| Run version commands under strict limits | Works for all four installed CLIs, 50 to 700 ms each; but `code --list-extensions` launches the editor's CLI process and an npm-global shim for Codex launches Node | Violates a "no process launch" promise; npm shims resolve through the shell |
| Read file-version resources, package manifests, registry uninstall entries, extension folder names | Kiro CLI PE version 3.10.3 and registry 3.10.3; Codex package manifest 0.125.0 and bundled executable 0.125.0; VS Code registry and editor manifest 1.142.0; Kilo extension manifest 7.8.40; Claude Code extension folder 2.1.341. All matched the command output where a command was also run | Needs a per-client rule for where the metadata lives; fails for clients with no install folder found (Kiro IDE here) |
| Skip detection in read-only mode and show unknown | Always safe | Loses ASM-6 value; capability rows need version evidence |

Recommendation (confidence medium): metadata-only detection first (the second option). A version command becomes a separate, visible "Check version" action that the user starts, with timeout and output limits from SPK-3. Report evidence kind next to the version ("file resource", "package manifest", "command output") so conflicts are visible. Product owner decides; the pack already phrases this as a product question.

### AMS-Q19: resolving the active VS Code profile

Observed shape: `%APPDATA%\Code\User\globalStorage\storage.json` has a `userDataProfiles` array (entries hold `location`, `name`, `useDefaultFlags`) and `profileAssociations` (`workspaces`, `emptyWindows`). One extra profile exists. Its folder `%APPDATA%\Code\User\profiles\<location>` holds a language-model file and a global-storage folder, and no `mcp.json`. The default profile has `mcp.json` directly in the user folder.

| Option | Finding | Verdict |
|---|---|---|
| Read profile metadata | Lists candidates and the workspace to profile map. It does not say which profile the running window uses, and the format is not documented as a contract | useful for candidates, not for "active" |
| Call the editor command line | The documented flow is a command palette command "MCP: Open User Configuration"; no read-only command-line equivalent was found in the pages read | not read-only, launches the editor |
| Probe candidate directories | Finds `mcp.json` files, but cannot tell the active one | candidates only |
| Accept a user-chosen profile path | Deterministic, user-visible | good fallback |
| Mark unresolved as unknown | Matches AMS-D10 and the pack rule "never guess from the default profile" | required default |

Recommendation (confidence medium): list every candidate `mcp.json` (default plus one per profile that has one), show them as separate sources labelled by profile name, set "active" to unknown unless the user picks one, and never merge candidates into one effective view. Fixtures `copilot-vscode/profile-resolution` cover default-only, two profiles, a profile without its own MCP file and malformed metadata. Open: whether a profile without its own `mcp.json` inherits the default one (needs a hands-on proof with the editor).

## 7. Fixtures

Location: `fixtures/clients/<client>/<artefact>/` with `manifest.json` and `cases/<case-id>/...`. Each case directory is a fake root: its files sit at the relative path the client expects (for example the Codex home folder is named `codex-home`, the Kiro home folder `kiro-home`, the Copilot home folder `copilot-home`, and a user profile root is `home`). A closer layer is a sibling folder (`project-layer`, `layer-workspace`). Adapters can be pointed at a case directory as a synthetic root.

16 manifests and 155 fixture files. Provenance: sanitized local shape plus official example for clients present; official-example-derived for Copilot CLI. Sanitization and documentation review date: 2026-12-15.

| Client | Artefacts | Cases |
|---|---|---|
| codex | mcp, skill, instruction | mcp 8, skill 8 (valid, malformed, name mismatch, duplicate across roots, byte-order mark, strict-YAML colon, no front matter, empty root), instruction 7 (override selected, base only, empty, empty override with base, whitespace only, byte-order mark, link to be generated) |
| kiro | mcp, skill, instruction | mcp 8 (adds comments-in-JSON and duplicate key), skill 9 (adds shared agents root), instruction 7 (four activation modes, missing pattern, auto missing fields, no front matter, AGENTS.md, unknown mode, empty) |
| kilo | mcp, skill, instruction | mcp 10 (adds comments, trailing commas, both extensions, json only), skill 11 (adds older root, compatibility roots, shell placeholder), instruction 6 (ordered refs with a missing one, no key, empty array, wrong type, malformed, older rules folder) |
| copilot-cli | mcp, skill, instruction | mcp 8 (adds default expansion, state-file-only home), skill 8, instruction 5 |
| copilot-vscode | mcp, skill, instruction, profile-resolution | mcp 8, skill 10, instruction 6, profile-resolution 4 |

Scenario coverage against the sourcecode document: TST-1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 12 for MCP in every surface (TST-11 is a property of shared sources, recorded as `surfaces` in each manifest); TST-13 to TST-17 for skills; TST-18, 19 (Kiro), 20, 21 (Codex), 22, 23 (Copilot CLI), 24, 25 (VS Code), 26, 27 (Kilo) for instructions; TST-37, 38, 39 as listed in the manifests. TST-28 (no instruction write) is a capability-table test, not a fixture. TST-40 needs a generated link (below).

Manifest fields: client, artefact, surfaces, format, supports_comments, provenance, sanitised_on, docs_reviewed_on, source_client_version, docs, path_tokens, pack_assumption_status, cases[] with `id`, `tst`, `files`, `expected[]` (`target`, `parse_state`, `findings`), `notes`, optional `generated_at_run_time`. Parse states used: valid, empty, malformed, absent. No normalised output is written. Findings are the wording the pack scenarios already use, plus a few labelled as product decisions.

Credential rule: endpoints use `example.invalid`; credential references are names starting with `AMS_FAKE` or input ids starting with `ams-fake`. Header name `X-Fake-Header`. No value resembling a token. A pattern scan over the fixtures (long hex or base64 runs, common vendor token prefixes, bearer headers) returned zero hits.

Not proven by these fixtures (per the pack): byte-exact round trips and write preservation.

### Reparse-point fixtures (TST-40, skills links)

Links cannot be stored reliably in version control on Windows. A test harness should generate them in a temporary directory:

1. Create the fixture root in a temp folder and copy the case folder into it.
2. Create the target file or folder outside the fixture root, also in the temp folder.
3. Create a symbolic link or a junction at the expected path (`New-Item -ItemType SymbolicLink` needs developer mode or elevation; `New-Item -ItemType Junction` for folders does not).
4. Expected: reported as a reparse point, not followed outside the declared root. The shell steps were run on 2026-12-15 (`scripts/reparse-proof.ps1`, section 11); the Rust harness is not yet written.

## 8. Hands-on proofs still needed

| Proof | Why | Needs |
|---|---|---|
| Kiro IDE version and path behaviour | binary not located; shared-source claim between IDE and CLI untested | locate the install, run version check once |
| Copilot CLI full footprint | client absent | install the client in a throwaway profile (owner decision under AMS-Q56) or accept official-example-only |
| Copilot Chat extension in VS Code, personal skills and instruction folders | extension absent; vendor page incomplete | install in a throwaway user-data directory and use Chat Diagnostics |
| VS Code profile inheritance for MCP | unknown whether a profile without its own file uses the default | editor run with two profiles |
| Codex empty-override behaviour | docs and pack disagree | create an empty override in a throwaway `CODEX_HOME` and ask the client which files it loaded |
| Kilo `.json` versus `.jsonc` key precedence | merge order unstated | throwaway home with conflicting keys |
| Kilo older skills root | is it still read by 7.8.40 | ask the agent which skills it sees, in a throwaway home |
| TOML round trip on a large mixed Codex file | the real file has many unrelated tables | SPK-6 (its own proof procedure) |
| Reload behaviour per client | pack lists reload guidance, none was exercised | needs launching each client; out of scope for a read-only probe |

## 9. Proposed gate exit evidence

GT-03 (client surface probes): this document's sections 3 to 5 as the metadata-only record; per-row verdicts above; unknowns in 4.1 stay unknown. Rows needing a re-probe on a version change: all 15. Rows marked unverified because the client is absent or unlocated: Copilot CLI (3 rows), Copilot in VS Code skill and instruction rows, Kiro IDE-only claims, Kilo instruction row.
GT-04 (fixture pack and secret scan): the 16 manifests, plus a verifier (not yet written; belongs to SPK-2 automation) that fails on a case directory with no manifest entry, a manifest case with no directory, a missing scenario from section 7's coverage list, or a secret scan hit. Two ad hoc checks already ran: every case directory is listed in a manifest and every manifest parses; the secret scan returned zero hits.

## 10. Sources (read 2026-12-15)

- Codex MCP: https://learn.chatgpt.com/docs/extend/mcp?surface=cli (redirected from https://developers.openai.com/codex/mcp)
- Codex skills: https://learn.chatgpt.com/docs/build-skills (redirected from https://developers.openai.com/codex/skills)
- Codex AGENTS.md: https://learn.chatgpt.com/docs/agent-configuration/agents-md (redirected from https://developers.openai.com/codex/guides/agents-md)
- Kiro MCP: https://kiro.dev/docs/mcp/configuration/
- Kiro skills: https://kiro.dev/docs/skills/
- Kiro steering: https://kiro.dev/docs/steering/
- Kilo settings: https://kilo.ai/docs/getting-started/settings
- Kilo skills: https://kilo.ai/docs/customize/skills
- Kilo custom rules: https://kilo.ai/docs/customize/custom-rules (fetched, no `instructions` match returned; instruction row relies on the pack)
- Copilot CLI configuration directory: https://docs.github.com/en/copilot/reference/copilot-cli-reference/cli-config-dir-reference
- Copilot CLI skills: https://docs.github.com/en/copilot/how-tos/copilot-cli/customize-copilot/add-skills
- VS Code MCP servers: https://code.visualstudio.com/docs/agent-customization/mcp-servers (reference page for file locations not retrieved)
- VS Code agent skills: https://code.visualstudio.com/docs/agent-customization/agent-skills ("Skill locations" section not returned)
- VS Code custom instructions: https://code.visualstudio.com/docs/agent-customization/custom-instructions (user-instruction locations not returned)
- Pages the pack lists that were not read: `kiro.dev/docs/cli/mcp/configuration`, `kiro.dev/docs/cli/skills`, `kiro.dev/docs/cli/steering`, `kiro.dev/docs/cli/reference/settings`, the Copilot CLI command reference, and the custom-instructions page of docs.github.com.

## 11. Hands-on results (2026-12-15)

Host: the reference host, Windows 11 Pro 23H2 (build 22631) x64, 8-core AMD Ryzen 7 6800H laptop CPU, integrated AMD Radeon GPU, 24 GB RAM. Safety rules of section 2 held: no real client file was modified; every client launch used a scratch folder under the system temp folder with synthetic content (server names `ams-fake-kiro-server` and `ams-fake-codex-server`, command `ams-fake-cmd`); the scratch folders were deleted afterwards. Only the version and `mcp list` commands were run.

### 11.1 P6-12 Home semantics (belongs to SPK-6, recorded here)

Method: environment variable presence (names only, values not printed), directory existence (booleans), vendor documentation, and for the two CLIs a launch in a scratch environment: Kiro CLI 3.10.3 with `KIRO_HOME` pointing at a scratch folder that holds a synthetic `settings\mcp.json`; Codex CLI 0.125.0 (the bundled executable) with `CODEX_HOME` pointing at a scratch folder that holds a synthetic `config.toml`. Pass condition: a table of client, variable, default location, source.

| Client | Override variable | Default location | Source | Proof outcome |
|---|---|---|---|---|
| Kiro CLI 3.10.3 | `KIRO_HOME` (set on the reference host, equal to the default) | `%USERPROFILE%\.kiro\` | observed: with `KIRO_HOME` set to the scratch folder `kiro-cli mcp list` printed only the synthetic server (from `settings\mcp.json` there); Kiro MCP documentation page | pass |
| Kiro CLI, cleared environment | n/a | n/a | observed: with the environment cleared to the minimum that works for the skills runner (`SystemRoot`, `PATH`, `USERPROFILE`, `HOME`, `HOMEDRIVE`, `HOMEPATH`, `APPDATA`, `LOCALAPPDATA`, `TEMP`, `TMP`), `kiro-cli mcp list` exits 1 with `error: home directory not found`, with or without `KIRO_HOME`. So an AMS staging environment for Kiro CLI needs more variables than the skills runner does; which one was not isolated | finding |
| Codex CLI 0.125.0 | `CODEX_HOME` (not set on the reference host) | `%USERPROFILE%\.codex\` | observed: with `CODEX_HOME` set to the scratch folder `codex mcp list` printed the synthetic server only; Codex configuration documentation | pass |
| Codex CLI, redirected profile only | n/a | n/a | observed: with `USERPROFILE`, `HOME`, `APPDATA` and `LOCALAPPDATA` redirected to an empty scratch profile and no `CODEX_HOME`, the client still opened the real user-profile `.codex\config.toml` (it failed on a value in that file and named the real path). The client resolves the profile folder from the Windows known-folder API, not from `USERPROFILE`. Redirecting the profile variables isolates the skills runner (SPK-8) but not Codex; only `CODEX_HOME` does. No bytes of the real file were copied or kept | finding |
| Kiro IDE | none found | roaming data `%APPDATA%\Kiro\User`; user extension folder under `%USERPROFILE%\.kiro\` | folder existence only; no install folder, no uninstall entry, no `%LOCALAPPDATA%\Programs\Kiro` found | blocked: binary not located, so version and variable behaviour cannot be checked. Unblock: the path of the IDE install |
| VS Code 1.142.0 (Copilot Chat, Kilo extension, Claude Code extension) | none for the user folder in the pages read; portable mode: a `data` folder next to `Code.exe` overrides `--user-data-dir` and `--extensions-dir`; ZIP download only | `%APPDATA%\Code\User` (default profile), `%USERPROFILE%\.vscode\extensions` | VS Code portable-mode page (read 2026-12-15); `Code\User` exists on the reference host; `VSCODE_PORTABLE` unset | documented, not launched |
| Copilot CLI | `COPILOT_HOME` replaces the whole `~/.copilot` path; `--config-dir` is a deprecated option | `%USERPROFILE%\.copilot\` | Copilot CLI configuration-directory reference (read 2026-12-15); `COPILOT_HOME` unset on the reference host; client not installed | documented only (client absent) |
| Kilo (VS Code extension 7.8.40) | none documented on the settings page read (no match for an XDG variable) | `%USERPROFILE%\.config\kilo\kilo.jsonc` and `kilo.json`; older extension folder `%USERPROFILE%\.kilocode\` | Kilo settings page; folder existence; `XDG_CONFIG_HOME` unset on the reference host | unverified (no launch) |
| Shared agents root | none found | `%USERPROFILE%\.agents\skills` | exists on the reference host; read by Kiro CLI (3.7.1 and later), Codex, Copilot per vendor pages | documented |
| Skills runner (SPK-8) | reads `CODEX_HOME`, `CLAUDE_CONFIG_DIR`, `XDG_CONFIG_HOME` and about ten other agent variables | `os.homedir()` follows `USERPROFILE` | SPK-8 section 3 | observed in SPK-8 |

Variables other than the two named that are set on the reference host and relevant to isolation: the Hermes home variable of another tool (not a client AMS manages). `CLAUDE_CONFIG_DIR`, `COPILOT_HOME`, `XDG_CONFIG_HOME`, `VSCODE_PORTABLE`, `KILO_*` are unset.

Findings for the pack: (1) the capability row needs a per-client `home override` field with the evidence above; (2) AMS must resolve the Codex home from `CODEX_HOME` first, then the known-folder profile, never from `USERPROFILE`; (3) a staging environment for any client launch needs a per-client allowlist, because the minimal list that isolates the skills runner makes Kiro CLI fail.

### 11.2 TST-40 link classification (shell steps)

Command: `docs/spikes/spk-07-client-probes/scripts/reparse-proof.ps1` (copies `fixtures/clients/kiro/skill/cases/valid` to a scratch root, adds a junction to a scratch folder outside the root, tries a symbolic link, scans without following links, deletes everything).

| Check | Outcome | Observed |
|---|---|---|
| junction creation | pass | `New-Item -ItemType Junction` works for a standard shell |
| file symbolic link creation | pass (limit recorded) | fails without elevation or Developer Mode: `Administrator privilege required for this operation`; the host has neither enabled, so the symbolic-link case could not be generated |
| classification | pass | the scan reports `linked-junction  reparse-point type=Junction target-inside-root=False followed=no` and never lists the target folder's content |
| control (a traversing scan finds the outside file) | not shown | Windows PowerShell 5.1 `Get-ChildItem -Recurse` did not descend into the junction either (count 0), so this control does not demonstrate the hazard; the Rust harness must test it with a real directory walker |
| Rust harness | not run | not yet written (belongs to the SPK-6 and SPK-3 harness) |

### 11.3 Re-check of client versions

`kiro-cli --version` 3.10.3, `codex --version` (bundled executable) 0.125.0, VS Code 1.142.0, unchanged since section 3. The registry shows the Kiro CLI entry (3.10.3.0) and no Codex, Copilot or Kilo entry (they are not installed through an installer). No Kiro IDE entry.

### 11.4 Status of the section 8 proofs

| Proof | Status |
|---|---|
| Kiro IDE version and path behaviour | blocked: install not located |
| Copilot CLI full footprint | blocked: installing the client is system software |
| Copilot Chat extension in VS Code | blocked: same reason |
| VS Code profile inheritance for MCP | blocked: needs the editor launched with two profiles |
| Codex empty-override behaviour | blocked: needs an authenticated model session to ask which files were loaded; the home-override half is done (11.1) |
| Kilo `.json` against `.jsonc` precedence, older skills root | blocked: needs the extension host launched |
| TOML round trip on a large mixed Codex file | belongs to SPK-6 |
| Reload behaviour per client | blocked: needs each client launched |
| Reparse-point fixtures (TST-40) | partial: shell steps run (11.2), harness not written |

## 12. Recommendation status

| Question | Recommendation | Status |
|---|---|---|
| AMS-Q56 | the installed-client table of section 3 | confirmed for versions (11.3: unchanged); Kiro IDE stays unverified |
| AMS-Q18 | metadata-only version detection by default; a version command is an explicit user action | unconfirmed as a decision. Evidence added: launching a client in a scratch environment works but each client needs its own environment allowlist (11.1), which supports keeping launches out of the default scan |
| AMS-Q19 | list every candidate VS Code profile `mcp.json`, active unknown unless the user picks one | unconfirmed (profile inheritance proof blocked) |

## 13. Gate exit evidence

- GT-03 (client surface probes): holds for the installed clients. Present: section 3 to 5 records, the home-semantics table with observed rows for Kiro CLI and Codex CLI (11.1), re-checked versions (11.3). Rows that stay unverified: Copilot CLI, the Copilot and Kilo rows of VS Code, Kiro IDE.
- GT-04 (fixture pack and secret scan): unchanged by this pass; the verifier is still to be written.
