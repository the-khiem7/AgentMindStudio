# SPK-8: Skills runner compatibility (official `skills` CLI through Node)

Status: compatibility evidence collected for one pinned version on the reference host; the Rust-side invocation was written and run on 2026-12-15 (`spikes/skills-runner/`, section 11), and the GT-08 gap proofs (cancel and rollback, path redaction, Kilo and Copilot targets, text parsers, `update` with an upstream change, malicious package suite) were run the same day and are recorded in `results.md`.
Date of runs and documentation reads: 2026-12-15.
Pack documents read: roadmap (SPK-8, GT-08), hallucination (AMS-D13, AMS-Q35, AMS-Q37, AMS-Q38, AMS-Q39), introduction (4.8, FR-MKT-1 to FR-MKT-13), sourcecode (TST-46, TST-51).

## 1. Questions answered

| Id | Question | Recommendation | Confidence |
|---|---|---|---|
| AMS-Q35 | Wrap the official CLI or something else | Wrap the official CLI, pinned to 1.11.0, launched as `node <absolute cli.mjs>` from an AMS-owned install folder; all mutations run against a staged profile; ask the owner whether a Node 22.20+ prerequisite is acceptable before building on it | medium for the technical path, low for the Node prerequisite being acceptable |
| AMS-Q37 | Gateway output parsing and prerequisite detection | Typed results behind a trait; JSON where the CLI offers it (`add --json -y`, `ls --json`); guarded text parsing for `find`, `check`, `use`, `remove`, `update`; diagnostic code lines on stderr as an error signal; verify the filesystem after every mutation. Confirmed by `results.md` items 2, 4, 5 and 6 | high |
| AMS-Q39 | Network, download and staging if AMS fetches skills itself | Not needed if Q35 keeps the CLI. Only the read-only search endpoint is simple enough to call from Rust directly; its shape is in 6.4 | medium |
| AMS-Q38 | Is MCP connection testing in MVP | Not touched by the runner evidence. The pack's recommendation (defer, gated by TST-S4) stands | low (no new evidence) |

## 2. The runner under test

| Item | Value | Source |
|---|---|---|
| Package | `skills` | npm registry |
| Version tested | 1.11.0 (dist-tag `latest` on 2026-12-15; last modified 2026-12-14) | `npm view skills` |
| Licence | MIT | package manifest |
| Runtime requirement | Node.js 22.20.0 or later (`engines`); ESM only | package manifest, API doc |
| Binaries | `skills` and `add-skill`, both `bin/cli.mjs` | package manifest |
| Runtime dependencies | `tar`, `yaml`, `nostics` | package manifest |
| Tarball | 277.8 kB, 64 files, shasum `e554d6baaf0c3efc81acfe7d2c132a7300ce5add` | `npm pack` |
| Repository | https://github.com/vercel-labs/skills | package manifest |
| Documented usage | `npx skills <command>` | https://www.skills.sh/docs/cli (redirected from https://skills.sh/docs/cli) and the package's own docs |

Local prerequisites found: Node 24.13.1 (meets the minimum), npm 11.8.0, git 2.53.0.windows.1. Git is needed for GitHub, GitLab and other git sources. Network is needed for any remote source, for search, for the security audit calls and for telemetry (if on).

Documentation shipped inside the package (read from the tarball): `README.md`, `docs/commands.md`, `docs/api.md`, `docs/agents.md`, `docs/troubleshooting.md`, `docs/creating-skills.md`, `schema/config.json`.

## 3. Isolation: what was confirmed

All runs used a temporary sandbox folder under the system temp directory (`%TEMP%\ams-spk8-<stamp>`), never the real profile, with these rules:

- `USERPROFILE`, `HOME`, `APPDATA`, `LOCALAPPDATA` pointed at sandbox folders; `npm_config_cache` and `npm_config_userconfig` pointed into the sandbox; `TEMP` and `TMP` in the sandbox for the strict runs.
- The runner reads its home from Node's `os.homedir()`, which on Windows follows `USERPROFILE`. Confirmed by observation: installs landed only under the sandbox home.
- Isolation by those four variables alone was not enough. The runner also reads agent-specific home variables (found by reading the 1.11.0 source): `CODEX_HOME`, `CLAUDE_CONFIG_DIR`, `HERMES_HOME`, `AUTOHAND_HOME`, `GROK_HOME`, `SARVAM_HOME`, `VIBE_HOME`, `REASONIX_HOME`, `ASTRBOT_ROOT`, `XDG_CONFIG_HOME`, `XDG_STATE_HOME` (moves the global lock file), `FLATPAK_XDG_CONFIG_HOME`. On the reference host one of them (`HERMES_HOME`) is set, and a global listing in the "isolated" environment returned a path outside the sandbox. After clearing the list the same command returned an empty list. Lesson for AMS: do not inherit the environment; pass an allowlist.
- Strict run: the child received an environment cleared to `SystemRoot`, `PATH` (Node and Git folders and System32), `PATHEXT`, `USERPROFILE`, `HOME`, `APPDATA`, `LOCALAPPDATA`, `TEMP`, `TMP`, `DISABLE_TELEMETRY=1`, `NO_COLOR=1`, `GIT_TERMINAL_PROMPT=0`. A GitHub install, a listing and a cleanup worked. This is the environment AMS should use.
- Read-only commands on the real profile: only `ls -g --json` was run against the real profile, using the sandbox-installed pinned package (so the real npm cache was never touched) and `DISABLE_TELEMETRY=1`. Result: exit 0, 192 ms, 62 entries, keys `name, path, scope, agents, source, sourceUrl, sourceType, renamedFrom, status`; statuses tracked 30, untracked 30, missing 2; locations: shared agents root 49, Kiro root 9, Claude root 1, a third-party agent folder 1, two missing. Three skill manifests were skipped with `[SKILLS_SKILL_SKIPPED]` warnings (strict YAML failure on an unquoted colon, see SPK-7 fixture `yaml-invalid-colon`); the warning text went to the terminal and contained real paths, so a gateway must redact paths before display.
- No install, update or remove ran against the real profile.

Confirmation recorded as evidence for AMS-D13 and FR-MKT-11: isolation by environment is real for this version only with an allowlisted environment, and a regression test must assert "nothing written outside the staging folder" (compare a before and after listing of the real roots, read-only).

## 4. Commands, flags, exit codes, output (version 1.11.0)

Run with: `node "<runner>\node_modules\skills\bin\cli.mjs" <args>`. Timing: about 50 to 200 ms direct; about 700 ms through `npx` with a warm cache; about 1.5 s on first fetch with an empty cache.

### 4.1 Observed runs

| Command (arguments after the binary) | Exit | Output channel and shape | Notes |
|---|---|---|---|
| `--version` | 0 | stdout: `1.11.0` | version string only |
| `--help` | 0 | stdout, human text, 7.5 kB | |
| `update --help`, `init --help` | 0 | stdout: the same global help | In 1.11.0 a help flag anywhere after the command prints help before the command runs. No file was created (checked). The pack's hazard (`update --help` performing an update) did not reproduce in this version. Source: help check precedes every command handler in `cli.mjs`. Still do not rely on it for other versions. |
| `frobnicate` | 1 | stdout: `[SKILLS_UNKNOWN_COMMAND] Unknown command: frobnicate` plus a fix line | pack hazard "unknown command exits 0" did not reproduce; the error text goes to stdout, not stderr |
| `ls -g --json` (empty profile) | 0 | stdout: `[]` | |
| `ls --json` (project, empty folder) | 0 | stdout: `[]` | |
| `add <local folder> --list` | 0 | stdout: logo banner, ANSI cursor codes, progress text | no JSON allowed with `--list` |
| `add <local folder> -g -y --json --agent codex --skill demo-skill` | 0 | stdout: JSON array; stderr: human progress | see 4.3 |
| `add <missing folder> -g -y --json` | 1 | stdout: JSON array with `status: failed` and `error` text; stderr: `[SKILLS_LOCAL_PATH_NOT_FOUND] ...` | JSON failure carries text only, the code is on stderr |
| `add <folder> --json` (no `-y`) | 1 | stdout JSON failure: `--json requires --yes (or --all)` | fail-closed without a prompt |
| `ls -g --json` after the add | 0 | JSON array with status `tracked` | |
| `use <folder> --skill demo-skill` | 0 | stdout: the prompt text only (SKILL.md wrapped in an instruction); nothing installed | "use" is a text generator, not an install |
| `check` | 0 | stdout text: `Checking for skill updates`, per-skill lines, `All global skills are up to date` | docs say exit 1 when updates exist or a source cannot be checked; local-path sources reported "cannot be checked" with exit 0 here, so exit code alone is not a signal |
| `update -g -y` (GitHub-sourced skill) | 0 | stdout text; also lists "N new skills available" | no JSON mode |
| `remove demo-skill -g -y`, `remove --all -g` | 0 | stdout: cursor-control codes and text (`Successfully removed 1 skill(s)`) | no JSON mode; removed lock entry and folders; the empty parent folders remain |
| `find agent-browser` | 0 | stdout: banner, then `owner/repo@skill N installs` and a URL line per hit | no JSON mode; 12 kB of output |
| `add vercel-labs/agent-skills --skill web-design-guidelines -g -y --json --agent codex kiro-cli kilo github-copilot` | 0 | JSON, `mode: symlink` | see 4.2 |
| same with `--copy` and an allowlisted environment | 0 | JSON, `mode: copy` | no links created |

`init` was only run with `--help`. The mutating `init` and `sync` subcommands were not run for real (they write into the working folder or node_modules and add nothing for AMS beyond what the docs state).

### 4.2 Where it writes, per client (global scope, observed)

With `-g` and agents Codex, Kiro CLI, Kilo Code, GitHub Copilot selected, the runner wrote exactly:

| Location (sandbox home) | Content | By |
|---|---|---|
| `.agents\skills\<name>\` | the canonical copy | Codex, Kilo Code, GitHub Copilot (shared root; they get no folder of their own) |
| `%USERPROFILE%\.kiro\skills\` folder, entry `<name>` | a junction to the canonical copy (symlink mode) or a full copy (copy mode) | Kiro CLI |
| `.agents\.skill-lock.json` | lock file, version 3, one entry per skill (source, sourceType, sourceUrl, skillPath, skillFolderHash, commit, timestamps) | all |

Pre-creating the Kilo and Copilot home folders changed nothing. So with 1.11.0 a "write to Kilo" or "write to Copilot" request does not produce a file in the Kilo or Copilot folders. The runner's own docs table lists `~/.kilo/skills` and `~/.copilot/skills` as global directories for those agents, but the observed installs did not use them. Explained in `results.md` item 3: in 1.11.0 an agent whose project root is `.agents/skills` is treated as a reader of the shared root on a global install, so its own `globalSkillsDir` is never used (24 of 79 agents, including Kilo, GitHub Copilot, Codex, Gemini CLI and Cursor).

Project scope (not run): `./<agent>/skills/` and `skills-lock.json` in the project. AMS manages global scope only (AMS-D3), so every AMS call needs `-g`.

Config files read by the runner: `skills.config.yaml` (project) and `~/.config/skills/config.yaml` (global); `--no-config` ignores them. The `config` subcommand has `--json` for list, get, path and validate.

### 4.3 Machine-readable output

| Mode | Where | Shape |
|---|---|---|
| `add ... --json -y` | stdout | array of `{name, status, source, ref, hash, path, scope, agents[], mode, security}`; failure: `{status: "failed", error}` |
| `ls --json` and `ls -g --json` | stdout | array of `{name, path, scope, agents[], source, sourceUrl, sourceType, renamedFrom, status}`; `status` is tracked, modified, untracked or missing |
| `config list|get|path|validate --json` | stdout | not run; documented |
| everything else (`find`, `check`, `update`, `remove`, `use`, `init`) | none | human text with ANSI sequences unless `NO_COLOR=1`; cursor control codes still appear in `remove` |
| Programmatic API | Node library | `detectAgents`, `resolveSource`, `installSkills`, `listSkills`, `removeSkills`, `searchSkills`, `loadConfig`, `getSupportedAgents`, `version`; typed errors with permanent `SKILLS_*` codes. Requires a Node host process |

`--json` on `add` cannot be combined with `--list` and is rejected for "well-known" sources. Human progress goes to stderr in JSON mode, so a gateway can show it but must not parse it.

### 4.4 Error identification

Errors carry permanent codes of the form `SKILLS_*`. The catalogue in 1.11.0 has about 110 codes. The ones a gateway needs first:

| Group | Codes |
|---|---|
| Invocation | `SKILLS_UNKNOWN_COMMAND`, `SKILLS_UNKNOWN_OPTION`, `SKILLS_MISSING_ARGUMENT`, `SKILLS_INVALID_OPTION_VALUE`, `SKILLS_PROMPT_REQUIRES_TTY` |
| Source and network | `SKILLS_LOCAL_PATH_NOT_FOUND`, `SKILLS_SOURCE_FETCH_FAILED`, `SKILLS_GIT_CLONE_FAILED`, `SKILLS_GIT_CLONE_TIMEOUT`, `SKILLS_GIT_AUTH_FAILED`, `SKILLS_DOWNLOAD_HTTP_ERROR`, `SKILLS_SEARCH_FAILED` |
| Content safety | `SKILLS_ARCHIVE_UNSAFE_PATH`, `SKILLS_ARCHIVE_LINK_ENTRY`, `SKILLS_ARCHIVE_TOO_LARGE`, `SKILLS_SYMLINK_OUTSIDE_SKILL`, `SKILLS_SKILL_CONTAINS_SYMLINKS`, `SKILLS_UNSAFE_SKILL_NAME`, `SKILLS_AUDIT_FLAGGED` |
| State | `SKILLS_INVALID_GLOBAL_LOCK`, `SKILLS_GLOBAL_LOCK_BUSY`, `SKILLS_LOCK_WRITE_FAILED`, `SKILLS_INSTALL_FAILED`, `SKILLS_REMOVE_FAILED`, `SKILLS_SKILL_SKIPPED`, `SKILLS_DUPLICATE_SKILL_NAME` |

The code appears as a `[SKILLS_...]` prefix in text output. In `--json` failures it is not a field (only the message is), so the gateway must also read stderr for the bracketed code. Mapping to the pack's FR-MKT-9 categories:

| FR-MKT-9 category | Evidence |
|---|---|
| runner unavailable | spawn failure, Node absent, package folder absent (AMS-side) |
| version mismatch | `--version` differs from the pin (AMS-side) |
| timeout | AMS timer; runner has `SKILLS_GIT_CLONE_TIMEOUT` and `SKILLS_CLONE_TIMEOUT_MS` |
| network failure | `SKILLS_SEARCH_FAILED`, `SKILLS_DOWNLOAD_HTTP_ERROR`, git clone codes |
| invocation failure | unknown command, option and argument codes |
| unparsable output | JSON parse failure or shape mismatch (AMS-side) |
| contract change | exit 0 but shape or filesystem result differs from expectation (AMS-side; see 7) |
| unexpected write | before/after listing of real roots differs (AMS-side) |

### 4.5 Telemetry and audit

Telemetry is on unless `DISABLE_TELEMETRY` or `DO_NOT_TRACK` is set to an opt-out value, or `--no-telemetry` is passed on `add`; it posts to `https://www.skills.sh/tele/t`. The skills.sh security audit also contacts the network for public GitHub sources; `--bypass-audit` skips it (and the audit text says `DO_NOT_TRACK` or `DISABLE_TELEMETRY` also skip it). Every run in this spike set `DISABLE_TELEMETRY=1`. For AMS-D18: the child environment sets `DISABLE_TELEMETRY=1` unless the user chose otherwise; the audit flag is a separate user choice (FR-MKT-5).

## 5. Hazards from FR-MKT-12, re-checked on 1.11.0

| Hazard | Result |
|---|---|
| Short `npx skills@<version>` form ambiguous | The short form with `--yes` resolved the pinned version here. Still ambiguous in general; AMS should not use `npx` at all (next row) |
| `npx.cmd` shim | Started from a child process with a redirected `APPDATA` and a sandbox working folder, `npx.cmd` failed to find npm's own files (module not found for npm's helper script). Calling `node.exe` on npm's `npx-cli.js` worked. Direct `node.exe` on the installed package's `cli.mjs` is simplest and fastest |
| `update --help` may update | not reproduced in 1.11.0 (prints global help) |
| `init --help` may create a skill named `--help` | not reproduced in 1.11.0 (no file created) |
| Unknown command may exit 0 | not reproduced (exit 1) |
| `check` exit code | documented as 1 when updates exist, but "cannot be checked" local sources gave 0 |
| Output text drift | `find` is banner plus text; `remove` has cursor control codes; any release can change them. Only `add --json` and `ls --json` are structured |

## 6. Options for AMS-Q35 and AMS-Q39

### 6.1 Compared on the dimensions that matter

| Option | Prerequisites on the user machine | Structured output | Isolation | Parity and drift risk | Security surface | Size and cost |
|---|---|---|---|---|---|---|
| A. Wrap the official CLI as `node <pinned cli.mjs>` from an AMS-owned install folder | Node 22.20+ at runtime; npm only for the one-time install (or ship the tarball); git for git sources; network | JSON for add and list; text elsewhere | Proven with env allowlist (section 3) | Pinned version; CLI is the reference behaviour for the skills.sh ecosystem; contract tests per version | Runs third-party code (the CLI and its three dependencies) with staging profile; package is untrusted-code acquisition (INV-29) | Low code, high runtime dependency |
| B. `npx skills@<ver>` or `npm exec` | same plus npm shim | same | shim failed under redirected `APPDATA`; cache writes | version selection depends on npm resolution | install-time scripts of dependencies, network on each cold start | not recommended |
| C. Bundle Node and the package with AMS | none for Node; git still needed for git sources | same as A | same as A | same as A, plus AMS owns Node updates | Node security patches become AMS's job | adds tens of MB to the build and a release duty (SPK-11) |
| D. Run the Node library from a small AMS-owned Node host script | same as A | typed objects and permanent codes | same as A | the library has a "Stability" section; still a Node dependency | same as A | extra host script to maintain; better errors |
| E. Fetch directly (git or archive) with AMS logic in Rust | git or a Rust git crate, HTTP client | full control | full control | AMS must reimplement discovery rules, lock semantics, path safety, audit; parity risk is high | AMS owns every traversal and archive check (INV-29) | highest |
| F. Reimplement the installer | none | full control | full control | the lock file and per-agent rules change often (110+ error codes and many agents already) | same as E | highest and the pack lists it as a cost and parity risk |

### 6.2 Recommendation (AMS-Q35)

Option A for MVP, with the gateway written so D or E can replace it later (AMS-D13). Option C is the fallback if the owner will not require users to install Node. Option B is rejected. Confidence is medium for A being technically sound (the evidence above) and low for the Node prerequisite being acceptable to users: the pack says a Node requirement is a product-level cost and the owner decides. Flag to the owner: a Node 22.20 or later install on every user machine, with git for most sources.

### 6.3 How AMS should run mutations (supports FR-MKT-11)

1. Create a staging folder per operation (AMS app data, unique id): `home`, `appdata`, `localappdata`, `tmp`, `work`.
2. Run the CLI with `-g -y --copy --json` (for `add`) and the allowlisted environment, `USERPROFILE` and `HOME` set to the staging `home`.
3. Read the staging result: JSON from the process, then walk the staging `home` to list files, links, executables, and compare against the JSON `path`.
4. Convert to a target plan for the real client roots and review it in the UI; AMS writes the real files itself through the atomic-write layer. The runner never receives the real profile for a mutation.
5. Delete the staging folder only after verifying it is the child of the staging root.

Consequence of the observed layout: the staged `.agents\skills` folder is the canonical copy for Codex, Kilo and Copilot; the staged Kiro folder is a second copy. The plan converter needs a per-client target map built from SPK-7 (for Kilo the real primary root differs from the runner's canonical folder on the reference host).

### 6.4 Search without the CLI (AMS-Q39, optional)

`https://skills.sh/api/search?q=<query>[&owner=<owner>]` returns JSON: `{query, searchType, searchVersion, skills: [{id, source, skillId, name, installs}]}`. The CLI's `find` reads the same endpoint (`SKILLS_API_URL` overrides the base). Calling it from Rust avoids parsing `find` text. It is an unversioned, undocumented-in-the-pack contract: treat as a candidate, guard with a parser that rejects unknown shapes, and do not make it the only path. Read 2026-12-15 from the endpoint and from `search.mjs` in the package.

## 7. How a Rust process should invoke the runner

Run on 2026-12-15 as `spikes/skills-runner/` (section 11). Written from the observed behaviour.

- Resolve once: absolute path to `node.exe` (setting, then PATH search with PATHEXT; record the version from `node --version`, require 22.20.0 or later) and absolute path to `cli.mjs` inside the AMS-owned runner folder.
- Install of the pin (one time, explicit user action, shown in the UI): `node <npm-cli.js> install --prefix <runner folder> skills@1.11.0 --ignore-scripts --no-audit --no-fund` with the same allowlisted environment and a cache folder inside AMS app data. Verify the installed `package.json` version and, if shipped with AMS, the tarball integrity hash. (This was run in the sandbox: 4 packages, 0.8 s.)
- Spawn with `std::process::Command::new(node).arg(cli).args(args)`; never build a shell string; never use `npx.cmd`. Set `current_dir` to the staging `work` folder, `env_clear()`, then insert the allowlist from section 3; set stdout and stderr to piped and read both on separate threads with a byte limit; stdin null. Put the child in a Windows job object so cancellation or timeout kills the whole tree (git children). Process layer behaviour is SPK-3 and TST-46.
- Timeouts to start from (to be set from SPK-3 measurements, AMS-Q57): version query 10 s; list 30 s; add or update 120 s plus the runner's own clone timeout; search 20 s; remove 30 s. Cancellation ends the job object; then roll back staging.
- Exit code handling: 0 is necessary, never sufficient (FR-MKT-10). Verify the version, parse the JSON when requested, and verify the staged filesystem.
- Parsing: JSON with a strict schema (deny unknown top-level shape, tolerate extra keys, require the keys the gateway uses); text parsers only for `find`, `check`, `update`, `remove`, `use`, strip ANSI and cursor codes, one parser per pinned version, with contract tests that run the pinned CLI on a fixture source in a staging profile (TST-51). On any mismatch return "contract change".
- Redaction: runner messages contain full paths, including real ones for warnings about skipped skills. Redact before display.
- Telemetry: set `DISABLE_TELEMETRY=1` by default.

Ready-to-run isolated procedure (commands run on the reference host, 2026-12-15) is in `procedure.md`.

## 8. What still needs a hands-on proof

| Proof | Why |
|---|---|
| Rust spawn, pipes, job object kill, timeouts | done in `spikes/skills-runner/` (section 11); the full TST-46 suite belongs with SPK-3 |
| Cancel a running `add` mid-clone and confirm staging holds no partial target | done: `results.md` item 1 |
| `add` for Kilo and Copilot alone: where do files land | done: `results.md` item 3 (shared root, cause in the source) |
| `update` with an actual upstream change | done: `results.md` item 5; `--prune` and `--discover` run in the fourth pass (`results.md`, fourth pass item 1) |
| Private repository access under an isolated profile | git credentials live in the real profile; isolation removes them. Product decision needed (credential helper, token env var) |
| Symlink mode on a machine without link privileges | junction worked here; fourth pass item 3: the runner links with junctions only (no link privilege needed) and silently copies when no link can be made; run with an emulated denial, not with a real standard user without Developer Mode |
| Install with an archive URL, well-known endpoint and Notion sources | archive and well-known sources: third pass item 5; Notion sources: fourth pass item 2 (needs the Notion CLI `ntn` signed in; flow proven against a loopback mock, the real service blocked) |
| Behaviour with a skill containing symlinks, executables, oversized files | characterized in `results.md` item 6; the AMS-side gate is still to be written and tested (TST-S3, Phase 4) |
| Re-check of every hazard and shape on any new pin | AMS-D13, ASM-5 |
| Pin integrity: ship tarball with hash versus install from registry | AMS-Q52 and release design |

## 9. Proposed gate exit evidence (GT-08, TST-51)

For the chosen runner and pin (1.11.0 if Option A is accepted): this document sections 3 to 5; `procedure.md` re-run output stored with the date; a contract test in the SPK-2 test stack that runs `--version`, `ls -g --json` on an empty staging profile, `add <fixture folder> -g -y --json --copy`, `ls -g --json`, `use`, `remove`, unknown command and a missing source, each with a timeout, checking exit code, JSON keys, staged files, and "nothing written outside staging". Invalidation triggers: pin change, Node major change, a change in the JSON keys listed in 4.3, or a new environment variable that moves a write location (rerun the source read in section 3).

## 10. Sources (read 2026-12-15)

- skills CLI documentation page: https://www.skills.sh/docs/cli (redirected from https://skills.sh/docs/cli)
- Package and docs inside it: `npm view skills`, `npm pack skills@1.11.0` (tarball contents read locally: `docs/commands.md`, `docs/api.md`, `docs/agents.md`, `dist/cli.mjs`, `dist/_chunks/*.mjs`)
- Repository: https://github.com/vercel-labs/skills
- Search endpoint: https://skills.sh/api/search?q=agent-browser
- Codex skills page (global root for the Codex row): https://learn.chatgpt.com/docs/build-skills
- Kiro skills page (CLI also loads the shared agents root): https://kiro.dev/docs/skills/
- Kilo skills page: https://kilo.ai/docs/customize/skills
- Copilot CLI skills page: https://docs.github.com/en/copilot/how-tos/copilot-cli/customize-copilot/add-skills

## 11. Rust-side invocation results (2026-12-15)

Host: the reference host, Windows 11 Pro 23H2 (build 22631) x64, 8-core AMD Ryzen 7 6800H laptop CPU, integrated AMD Radeon GPU, 24 GB RAM. Toolchain: rustc 1.100.1; crates `serde_json` 1.0.157, `windows` 0.101.0 (`Win32_System_JobObjects`). Node 24.13.1, `skills` 1.11.0 (`npm view skills version` still 1.11.0 on the day), git 2.53.0. Command: `cargo run --release` in `spikes/skills-runner/`, and once with `--network`. The staging folder is created under the system temp folder and deleted by the program after the run (the program checks that it is a child of the temp folder named `ams-spk8-rs-*`). The only access to the real profile is a read-only count of the entries in the shared agents skill root and the Kiro skill root, before and after.

| Proof | Outcome | Observed (quiet run, about 35 percent CPU; the first run ran under heavy host load and was 10 to 20 times slower, for example `--version` 1,016 ms) |
|---|---|---|
| Install the pin into the staging runner folder (`node <npm-cli.js> install --prefix <runner> skills@1.11.0 --ignore-scripts --no-audit --no-fund`) | pass | exit 0, 4 packages, 1.9 s (17.9 s on the first run with a cold cache) |
| `--version` | pass | exit 0, `1.11.0`, 65 ms |
| `update --help`, `init --help` write nothing | pass | exit 0, 55 ms and 54 ms, staged home and work folders stay empty |
| unknown command | pass | exit 1, 106 ms, `SKILLS_UNKNOWN_COMMAND` on stdout |
| `ls -g --json` on an empty staging profile, with `HERMES_HOME` set to a decoy path in the parent process | pass | exit 0, 209 ms, `[]`: the decoy did not reach the child (`env_clear` plus allowlist) |
| `add <folder> -g -y --json --copy --agent codex --skill demo-skill` | pass | exit 0, 284 ms; JSON keys `agents,hash,mode,name,path,ref,scope,security,source,status`, `status` `installed`; staged files `.agents/.skill-lock.json` and `.agents/skills/demo-skill/SKILL.md` |
| `ls -g --json` after the add | pass | exit 0, 369 ms; keys `agents,name,path,renamedFrom,scope,source,sourceType,sourceUrl,status`, status `tracked` |
| `use <folder> --skill demo-skill` | pass | exit 0, 656 ms, 228 bytes of prompt text, nothing installed |
| `check` | pass | exit 0, 532 ms, first line `Checking for skill updates...` |
| `remove demo-skill -g -y`, then `ls -g --json` | pass | exit 0, 315 ms, then `[]` |
| `add <missing folder> -g -y --json` | pass | exit 1; JSON `status` `failed`; code `SKILLS_LOCAL_PATH_NOT_FOUND` read from stderr |
| `add <folder> --json` without `-y` | pass | exit 1; JSON failure text contains `--yes` |
| timeout kills the tree | pass | a Node process that spawns a Node grandchild, 2 s timeout: exit status none (timed out), 2,011 ms, the grandchild was gone 0.5 s later (`tasklist`) |
| output limit | pass | 5 MiB written by the child, 262,144 bytes kept, truncated flag set, no deadlock because the reader keeps draining |
| `add vercel-labs/agent-skills --skill web-design-guidelines -g -y --json --copy --agent codex kiro-cli kilo github-copilot` (network) | pass | exit 0, 5.4 s, `mode` `copy`, agents Codex, Kiro CLI, Kilo Code, GitHub Copilot; staged files `.agents/.skill-lock.json`, `.agents/skills/web-design-guidelines/SKILL.md`, `.kiro/skills/web-design-guidelines/SKILL.md` and nothing in a Kilo or Copilot folder: the observation of section 4.2 reproduced, reason still not found |
| `remove --all -g -y` after the network add | pass | exit 0, 3.2 s |
| real profile untouched | pass | shared agents root 53 entries before and after, Kiro skill root 59 before and after |
| not run in the first pass | n/a | cancel in the middle of a clone, `update` with a real upstream change and the malicious package suite were run in the second pass (`results.md`). Still not run: private repository, symlink mode without link rights, archive and well-known sources, `update --prune` and `--discover` |

## 12. Recommendation status

| Question | Recommendation | Status |
|---|---|---|
| AMS-Q35 | wrap the official CLI as `node <absolute cli.mjs>` pinned to 1.11.0 in an AMS-owned folder, mutations in a staged profile | confirmed technically by section 11 (argument array, cleared allowlisted environment, job object, byte-limited pipes, staged result, real profile unchanged). The Node 22.20 prerequisite stays a product decision |
| AMS-Q37 | typed results behind a trait; JSON for `add` and `ls`; guarded text parsing elsewhere; code from stderr; verify the filesystem after every mutation | confirmed for the JSON shapes (key lists above), for the stderr code on a JSON failure and for filesystem verification. Text parsers for `find`, `check`, `update`, `remove`, `use` and the search endpoint: confirmed by `results.md` item 4 (21 captured outputs, 14 integration tests and 7 unit tests); redaction before display confirmed by item 2; the exit code, the JSON status and the filesystem can disagree (installed but untracked at 20,000 files, item 6), so the filesystem and lock check after each mutation is required |
| AMS-Q39 | no direct fetching if the CLI is kept; search endpoint as candidate | search endpoint shape captured and parsed (`results.md` item 4): confirmed as a candidate; archive and well-known sources unconfirmed |
| AMS-Q38 | defer MCP connection testing | no evidence from this pass |

## 13. Gate exit evidence (GT-08, TST-51)

GT-08 evidence (TST-51) now holds for every item the first pass listed as missing: cancel mid-clone with rollback of staging (`results.md` item 1), redaction of paths in runner messages (item 2), the Kilo and Copilot target explanation (item 3), text parsers with tests (item 4), `update` with an upstream change (item 5) and the malicious package suite characterization (item 6). The invocation half holds as before: the contract checks listed in section 9 (`--version`, empty `ls`, `add` of a fixture folder with `--copy`, `ls`, `use`, `remove`, unknown command, missing source) ran from Rust with timeouts, with exit code, JSON keys, staged files and "nothing written outside staging" asserted; `spikes/skills-runner/` is the starting point for the contract test in the SPK-2 test stack. Still missing before GT-08 can be marked passed: the AMS-side package gate for the six malicious cases written as code with tests, the contract test wired into the SPK-2 stack, a private repository under an isolated profile (credential decision), and archive and well-known sources.

## 14. Fourth pass status (2026-12-16)

Run in `results.md` (fourth pass): `update --prune` and `--discover` (item 1: project scope only, verified removal with refusals that exit 0; discover installs every new skill with no selection, so AMS keeps both out of its command allowlist), Notion sources (item 2: partial, the authenticated part against the real service is blocked), symlink mode without link privileges (item 3: partial, emulated denial) and the contract test and package gate tests called from `cargo xtask check` of `spikes/toolchain-skeleton/` (item 4: pass, fails when the runner pin drifts). Recommendation status: AMS-Q35 confirmed, AMS-Q37 confirmed and strengthened, AMS-Q39 Notion characterized and the real-service part unconfirmed, AMS-Q69 unchanged (`results.md`, fourth pass, section 5).
