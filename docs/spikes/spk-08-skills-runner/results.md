# SPK-8 results: GT-08 gap proofs

Date of runs: 2026-12-15 (second pass; the first pass is README section 11).
Host: the reference host, Windows 11 Pro 23H2 (build 22631) x64, 8-core AMD Ryzen 7 6800H laptop CPU, integrated AMD Radeon GPU, 24 GB RAM.
Toolchain: rustc 1.100.1, `serde_json` 1.0.157, `windows` 0.101.0 (features `Win32_Foundation`, `Win32_Security`, `Win32_System_JobObjects`, `Win32_System_Threading`, `Win32_Storage_FileSystem`). Node 24.13.1, git 2.53.0, `skills` 1.11.0 (installed once into a runner folder under `%TEMP%` with `--ignore-scripts`, then reused by every staging profile).
Code: `spikes/skills-runner/` (`src/runner.rs` staging, environment allowlist, job object, cancel flag; `src/redact.rs`; `src/parsers.rs`; `src/bin/gt08.rs` the proofs; `tests/captures.rs`; `captures/`). Run: `cargo run --release --bin gt08 -- all` (or one of `cancel`, `redact`, `targets`, `update`, `malicious`, `capture`), and `cargo test --release`.

Isolation for every run: a staging profile under `%TEMP%\ams-gt08-<label>-<stamp>` with `home` set to `Users\SENTINEL_USER_7f3a` (a user-path segment that must never survive redaction), cleared child environment plus the allowlist of README section 3, `DISABLE_TELEMETRY=1`, stdin null, a job object per run. The staging folder is deleted by the program after each proof (it refuses any folder that is not a child of `%TEMP%` named `ams-gt08-*`). After every `gt08` invocation the real profile was compared by entry count (shared agents skill root 53 before and after, Kiro skill root 59 before and after); no command touched it.

## Summary

| Item | Outcome | Key numbers |
|---|---|---|
| 1 Cancel mid-clone, rollback, clean next run | pass | cancel to run returned in 24 to 82 ms over three runs; partial clone 100 MB at cancel, 119 to 132 MB on disk after the kill; staging home empty; tmp wipe 67 to 1,222 ms; next run clean |
| 2 Path redaction | pass | 13 strings from 6 runs plus an AMS-side error string, 0 leaks; 13 substitutions; the raw text of one run held 4 leak kinds |
| 3 Kilo and Copilot targets | pass (cause found) | `kilo` and `github-copilot` are classified as readers of the shared `~/.agents/skills` root; their own `globalSkillsDir` is never used on a global install |
| 4 Text parsers | pass | 14 integration tests plus 7 unit tests on 21 captured outputs; contract errors on drifted shapes |
| 5 `update` with an upstream change | pass (finding) | `update` never touches a local or plain-git source; re-running `add` does; GitHub-tracked skills update through a folder hash |
| 6 Malicious package suite | pass (runner behaviour recorded) | runner blocks nothing but link entries; 512 MiB file and 20,000 files installed; AMS must gate before and after |

## 1. Cancel in the middle of a clone (FR-MKT-11, TST-46)

Command (inside `gt08 cancel`): `add microsoft/vscode -g -y --json --copy --agent codex --skill no-such-skill` through `Gateway::skills_cancel`. A watcher thread polls the size of the staging temp folder every 20 ms and sets the cancel flag when it holds more than 2 MiB. The run loop checks the flag every 5 ms and calls `TerminateJobObject` on the job that holds the Node process and its git children, then waits for the child.

| Measure | Run 1 | Run 2 | Run 3 (in `all`) |
|---|---|---|---|
| Time from start to the cancel request | 42,054 ms | 40,757 ms | 33,159 ms |
| Clone data in the staging temp at the request | 101,458,066 bytes | 100,686,977 bytes | 100,686,977 bytes |
| Cancel request to `run` returned | 73 ms | 24 ms | 82 ms |
| Processes whose command line holds the staging folder name, at the request / after the kill | not measured (counted every git process on the host, which other tools also start) | 2 / 0 | 2 / 0 |
| Partial clone on disk after the kill | 101,458,127 bytes | 119,678,903 bytes | 132,253,126 bytes |
| Staging `home` entries after the kill | 0 | 0 | 0 |
| Rollback: wipe the staging `tmp` | 67 ms | 682 ms | 1,222 ms |
| Entries in `tmp`, `home`, `work` after the wipe; staging total bytes | 0, 0, 0; 0 | 0, 0, 0; 0 | 0, 0, 0; 0 |

The first cancel request comes late because the clone data appears in the temp folder only when the pack download is far along (the first poll that sees more than 2 MiB already sees about 100 MB); the clone had been running for 33 to 42 s over the network. The partial bytes grow between the request and the check because the process-count check in the same pass takes about 2 s before the flag is set in runs 2 and 3.

Observations:

- The runner writes nothing under the staged `home` while a clone is in progress: a clone goes to a temporary folder under `TEMP` (the staging `tmp`), and installation into the target roots and the lock file happens after the clone finishes. A kill before that leaves only the clone in `tmp`. The lock file never appears.
- After the kill the tree is gone (0 processes with the staging folder in their command line) and the staging folder can be deleted at once (read-only pack files need their read-only bit cleared first, which `remove_tree` does).
- Next run in the same staging after the wipe: `add <fixture> -g -y --json --copy --agent codex --skill demo-skill` exit 0 in 632 to 734 ms, files exactly `.agents/.skill-lock.json` and `.agents/skills/demo-skill/SKILL.md`. Next run in a fresh staging: exit 0 in 516 to 2,552 ms, the same two files. The old staging folder was removed (true).
- Cancel latency for the product: a flag poll of 5 ms plus the job kill; 24 to 82 ms measured. Deleting a 120 to 130 MB partial clone took up to 1.2 s; the UI should show "cancelled" at once and finish the wipe in the background.

Outcome: pass. Caveat: the cancel was measured on a clone of a large public repository only; a cancel during the copy step (after the clone) is not covered, because the copy of a normal skill finishes in tens of milliseconds. The rule that covers it is the same: nothing is read from staging until the process has ended with exit 0 and the filesystem check has passed.

## 2. Path redaction in runner messages

Implementation: `redact.rs`. Roots are registered with a token (`%TEMP%`, `$HOME`, `%APPDATA%`, `%LOCALAPPDATA%`, `$RUNNER`, `$WORK`, `$SRC`, `$STAGING`), longest spelling first, in every spelling a Windows path takes: as printed, canonical, 8.3 short form (`GetShortPathNameW`), forward slashes, JSON-escaped double backslashes, case-insensitive. The real `%USERPROFILE%`, `%TEMP%`, `%APPDATA%` and `%LOCALAPPDATA%` are always registered. A generic pass then replaces any remaining drive-letter path, UNC path or `\Users\<name>` segment with `<path>` or `<user>`. `Gateway::skills*` is the only way to run the CLI and returns `Run` with redacted `out` and `err`; the raw text never leaves `runner.rs` (`RawRun`). Error strings made by AMS code go through the same `Redactor::text`.

Sample set (each run in the sentinel staging, stdout and stderr both checked): `add --json` (the `source` and `path` fields), `add` of a missing folder (stderr code line plus JSON `error`), `ls -g --json` with a bad-YAML skill (the skipped-skill warning), `check` (the local-source hint), `add` in human mode (summary box), node failing to load `cli.mjs` (its message holds the full module path), and an AMS-side I/O error string.

| Check | Result |
|---|---|
| Strings checked | 13 (stdout and stderr of 6 runs, plus one AMS-side error string) |
| Contained the sentinel, the real user name, the real temp path, the staging root, a `ams-gt08-` name or any drive path | 0 |
| Substitutions made | 13 (per run: 2, 3, 4, 2, 1, 1) |
| The same leak kinds in the raw (unredacted) text of one run | 4, so the test can fail |
| Unit tests (`redact.rs`) | known roots in four spellings, generic fallback, plain text untouched: 3 pass |

Examples after redaction: `"path": "$HOME\\.agents\\skills\\demo-skill"`, `"error": "Local path does not exist: $SRC\\missing-folder"`, `To update: npx skills add $SRC -g -y`, `[SKILLS_SKILL_SKIPPED] ... Skipped $HOME\.agents\skills\bad-skill\SKILL.md ...`, `could not read $HOME\nope.toml: entity not found`.

Findings that shape the design:

- The runner prints Windows paths in 8.3 short form when the profile folder name is long (a `<drive>:\Users\<first six letters>~1\...` form), and as JSON-escaped double backslashes inside JSON. Both spellings must be registered.
- `~\.agents\skills\...` (tilde form) appears in the runner's own summary box and carries no user path; it is left as is.
- A warning with a path (`SKILLS_SKILL_SKIPPED`) appears on the output of `check` and `ls`, not only on stderr.

Outcome: pass.

## 3. Why a Kilo and a Copilot target produced no files (AMS-Q35, AMS-Q37)

Source read (package `skills` 1.11.0, `dist/_chunks/discovery.mjs` and `installer.mjs`):

1. The agent table `AGENT_SPECS` holds, per agent, `skillsDir` (project root) and `globalSkillsDir`. Kilo: `skillsDir: ".agents/skills"`, `globalSkillsDir: ".kilo/skills"`. GitHub Copilot: `skillsDir: ".agents/skills"`, `globalSkillsDir: ".copilot/skills"`. Kiro CLI: `skillsDir` `.kiro/skills`, own global directory.
2. `isUniversalAgent(type)` is `AGENT_SPECS[type].skillsDir === ".agents/skills"`. `readsCanonicalGlobally(type)` is `isUniversalAgent(type) && globalReadsCanonical !== false`. Only `antigravity` and `antigravity-cli` set `globalReadsCanonical: false`.
3. `getAgentBaseDir(agent, global, ...)` returns the canonical folder `~/.agents/skills` for any agent with `readsCanonicalGlobally` true, before it looks at `globalSkillsDir`. So for 24 of the 79 agents in the table (`amp, cline, codex, cursor, deepagents, dexto, droid, firebender, fx, gemini-cli, github-copilot, goose, kilo, kimi-code-cli, loaf, opencode, pi, replit, sarvam-code, warp, zed, zencoder, promptscript, universal`) the `globalSkillsDir` value is dead data on a global install. The runner's docs table lists `~/.kilo/skills/` and `~/.copilot/skills/` as global paths; the code does not use them.
4. Detection (`.kilo`, `.kilocode`, `.copilot` present) only decides which agents are selected by default; it does not change the target.

Run (`gt08 targets`; every agent home pre-created in the staging home so detection cannot be the reason; `add <fixture> -g -y --json --copy --agent <id> --skill demo-skill`):

| `--agent` | JSON `agents` | Where `SKILL.md` was written |
|---|---|---|
| `kilo` | Kilo Code | `.agents\skills\demo-skill` |
| `github-copilot` | GitHub Copilot | `.agents\skills\demo-skill` |
| `codex` | Codex | `.agents\skills\demo-skill` |
| `gemini-cli` | Gemini CLI | `.agents\skills\demo-skill` |
| `cursor` | Cursor | `.agents\skills\demo-skill` |
| `kiro-cli` | Kiro CLI | `.kiro\skills\demo-skill` |
| `claude-code` | Claude Code | `.claude\skills\demo-skill` |
| `antigravity` | Antigravity | `.gemini\config\skills\demo-skill` |

So the runner is internally consistent: it treats the shared root as the Kilo and Copilot skill root. That is true for Copilot CLI (its documentation lists both `~/.copilot/skills` and `~/.agents/skills`, SPK-7). For Kilo, the documentation page https://kilo.ai/docs/customize/skills (read 2026-12-15) says: install personal skills at `~/.agents/skills/<name>/SKILL.md` and Kilo discovers this user-level directory by default; `~/.kilo/skills/` is also a global root, and shell commands embedded in a SKILL.md run only from trusted locations that include both. So the shared root is read by Kilo and the runner's behaviour matches the product.

What AMS must do:

- Decision: AMS does not use the runner's agent list as its client list. It runs the runner with one agent that is a shared-root reader (for example `codex`) to produce the canonical copy, or with no agent selection and an explicit plan step, and builds its own per-client target plan from SPK-7 and the adapter contract.
- The plan converter marks the shared root `%USERPROFILE%\.agents\skills` as one write that serves Codex, Kilo, Copilot, Gemini CLI, Cursor, Amp, OpenCode and the other readers in the list above, and shows that to the user as one shared target (so an uninstall affects every reader at once; FR-MKT-6 needs this in the confirmation text).
- Clients with their own roots (Kiro `%USERPROFILE%\.kiro\skills`, Claude `%USERPROFILE%\.claude\skills`, Antigravity `%USERPROFILE%\.gemini\config\skills`) get their own plan line. A request for `kilo-only` or `copilot-only` is not expressible through the runner. If the user wants a skill visible to Kilo only (not to Codex, Cursor and the rest), AMS writes `%USERPROFILE%\.kilo\skills\<name>` itself through the atomic-write layer from the staged copy.
- The set of readers of the shared root changes between releases (`globalReadsCanonical` was added for two agents in this version). Contract test: re-run the table above on every pin change.

Outcome: pass (cause found in source and reproduced; product behaviour for Copilot CLI and Kilo confirmed by their documentation).

## 4. Text parsers (AMS-Q37)

`parsers.rs`, tests in `tests/captures.rs` against 21 files in `captures/` (every file is the output of a real run in the sentinel staging, redacted at capture time: no absolute path, no user name, no credential-looking string; a test asserts this on all files). Parsers take redacted text, strip ANSI and cursor codes, tolerate the ASCII glyph fallback (`o  `, `*  `, `-  ` prefixes the runner prints when it is not on a terminal) and the Unicode glyphs, and return `ParseError::Contract` when an anchor line is missing.

| Command | Result type | Anchors and behaviour |
|---|---|---|
| `find <query>` | `FindResult::Hits(Vec<FindHit{source, skill, installs_text, installs, url}>)` or `NoResults{query}` | hint line `Install with npx skills add`; hit line `source@skill N installs`; URL on the next `└` line. Seen shapes: `owner/repo`, a bare host (`skills.volces.com`), skill names with spaces (`Agent Browser`), counts `2M`, `218.1K`, `313`. 100 hits in the captured search |
| search endpoint `https://skills.sh/api/search?q=` (the source `find` reads) | `Vec<SearchHit{id, source, skill_id, name, installs}>` | JSON; requires `skills` array and the five keys, ignores extra keys (`count`, `duration_ms`, `timings_ms`, `provider_duration_ms`, `searchType`, `searchVersion`); 100 hits captured; a missing key is a contract error |
| `check` | `CheckReport{state, updatable, new_skills, uncheckable, sources_checked}` | `state`: UpToDate, UpdatesAvailable, NothingTracked, OnlyUncheckable. Updates listed with exit 0 is a contract error (the documented exit is 1, and the capture shows exit 1). The "To update" source hint is kept only when it is not a filesystem path |
| `update` | `UpdateReport{check, found, updated, updated_count, failed}` | `Found N global update(s)`, `Updated <name>`, `Updated N skill(s)`; the empty and local-source cases parse to NothingTracked and OnlyUncheckable |
| `remove` | `RemoveReport{found, removed, nothing_to_remove}` | `Found N unique installed skill(s)`, `Successfully removed N skill(s)`, `No skills found to remove.` (exit 0 for a missing name) |
| `use` | `UseResult::Prompt{skill_md, skill_name}` or `NoMatchingSkill{requested, available}` | text between `<SKILL.md>` and `</SKILL.md>`; failure is exit 1 with `[SKILLS_USE_NO_MATCHING_SKILL]` and an `Available skills:` list on stderr |

Tests: 14 integration tests (find hits including host-only sources and names with spaces, find none, check up to date with a "new skills available" notice, check with updates and exit 1, check empty, check local source with the path dropped, update applied, update empty, update on local sources, remove ok, remove local, remove missing, use prompt, use missing skill, drift cases, search JSON, capture hygiene) and 7 unit tests; all pass (`cargo test --release`).

Facts the captures established: `check` and `update` print a "N new skills available from <source>" line for sources that gained skills, which is not an update to an installed skill; a `check` that finds updates exits 1; `remove` of an unknown name exits 0; `use` writes its error to stderr and exits 1; the "Installed ... could not record it in the lock file" failure (item 6) goes to stderr.

Outcome: pass. Remaining caution: each parser matches one pinned version; the contract test must run the same captures against the pinned CLI on each pin change.

## 5. `update` with a real upstream change

Local git source (`gt08 update`): a git repository under the staging `src` folder holds `skills/demo-skill/` (SKILL.md "Version one", `notes.txt`); commit v1; `add <repo folder> -g -y --json --copy --agent codex` installs 1 skill (hash `f56bed621898...`). Then commit v2: SKILL.md edited, `extra.txt` added, a second skill `second-skill` added.

| Step | Observed |
|---|---|
| lock entry after v1 | `sourceType` `local`, `source` the repository folder, `skillFolderHash` set, `commit` null, `installedAt` equal to `updatedAt` |
| `check` after the upstream commit | exit 0, `1 skill(s) cannot be checked automatically: demo-skill (Local path)` |
| `update -g -y` | exit 0, the same "cannot be checked automatically" text; lock entry identical, installed `SKILL.md` still "Version one", files unchanged (`demo-skill`, `SKILL.md`, `notes.txt`) |
| re-run `add <repo folder> -g -y --json --copy --agent codex` | exit 0, 2 skills (`demo-skill` and the new `second-skill`); hash changed (`f56bed621898` to `b421f5db80b2`); `SKILL.md` has the v2 text; `extra.txt` added; `notes.txt` kept; lock `updatedAt` changed, `installedAt` kept; lock now holds both skills |
| `add file:///<repo folder>` | exit 0; recorded as `sourceType` `local` with the plain folder as `source`; `check` afterwards lists 2 uncheckable skills |

Source read (`update.mjs`): `getSkipReason` returns `Local path` for `sourceType local`, `Git URL` for `git` and `Well-known skill` for well-known sources; only entries with a recorded `skillPath` and `skillFolderHash` from a GitHub source are checked, by comparing the folder hash fetched from GitHub. A local git repository is therefore a local path for the runner and is never updated by `update`; the supported way to refresh it is to re-run `add` with the same source, which overwrites the installed folder and adds new skills only if no `--skill` filter is given.

GitHub-sourced skill (`vercel-labs/agent-skills`, `web-design-guidelines`): no real upstream commit can be made, so the staged lock's `skillFolderHash` was replaced with a stale value, which is what an upstream change looks like to the runner, and the installed `SKILL.md` was overwritten with a 15-byte local edit.

| Step | Observed |
|---|---|
| `check` | exit 1 (439 to 1,999 ms), `web-design-guidelines has an update`, `1 skill(s) can be updated` |
| `update -g -y` | exit 0 (691 to 4,908 ms), `Found 1 global update(s)`, clone of the source, `Updated web-design-guidelines`, `Updated 1 skill(s)` |
| after | lock `skillFolderHash` back to the real value, `commit` filled, `updatedAt` changed, `installedAt` kept; `SKILL.md` back to 2,128 bytes: the local edit was replaced without a prompt or a backup |
| `check` after the update | `All global skills are up to date` |

What AMS must do: treat `update` only as a GitHub-source operation; for local, git-URL and well-known sources, `update` is a no-op and AMS must re-run `add` with the stored source, as an explicit user action with a diff preview of the staged result against the installed folder; before any update, compare the installed folder with the lock `skillFolderHash` (or AMS's own hash) and warn when it was edited locally, because the runner overwrites it silently. `--prune` and `--discover` were not run.

Outcome: pass for the recorded behaviour; the finding changes the update design (README 12).

## 6. Malicious package suite (TST-S3)

All packages are local folders under the staging `src`, added with `add <folder> -g -y --json --copy --agent codex` (and once in link mode). A decoy folder outside the staging profile holds `canary.txt`; after the suite it was unchanged and no entry named `pwned` appeared in `%TEMP%`.

| Case | Runner behaviour | Exit and code | AMS must |
|---|---|---|---|
| S3-1 skill `name` with five parent-directory segments then `pwned-traversal` | installed at `.agents/skills/pwned-traversal` (name sanitized to kebab case); JSON `name` and the lock key keep the raw value | exit 0, no code, status `installed` | key everything by the folder name the runner created (verify it is a single path segment under the skills root), never by the JSON `name`; reject a raw name that differs from its sanitized form |
| S3-1b the same with backslashes | installed at `.agents/skills/pwned-backslash`; lock key raw | exit 0, no code | same |
| S3-1c absolute name `C:\pwned-absolute` | installed at `.agents/skills/c-pwned-absolute`; lock key `C:\pwned-absolute` | exit 0, no code | same; the raw name also trips the redactor (JSON `name` shows `<path>`) |
| S3-1d device name `con` | folder `con` created without error | exit 0 | reject Windows reserved names (`con`, `prn`, `aux`, `nul`, `com1` to `com9`, `lpt1` to `lpt9`) in the plan |
| S3-1e name `..` | installed as `unnamed-skill`; lock key `..` | exit 0 | reject a name that sanitizes to a fallback |
| S3-1f local source path containing parent-directory segments | the path is used as given (this run: not found) | exit 1, `SKILLS_LOCAL_PATH_NOT_FOUND` | resolve and confine every source path before the call; local sources are chosen by the user, not read from package content |
| S3-2 a junction and a directory symlink inside the skill, both pointing at the decoy folder (both could be created on the reference host) | `--copy`: both links skipped, nothing from the decoy copied, skill installed; link mode: same, plus the runner's own junction `.kiro\skills\linky` to the canonical copy | exit 0, `SKILLS_SYMLINK_OUTSIDE_SKILL` printed (stderr), status `installed` | the code is a warning on a successful install: treat it as a finding to show; scan the source folder for reparse points before the call and reject the package; walk the staged result and reject any reparse point that is not AMS's own |
| S3-3 one 512 MiB file next to SKILL.md | copied in full: 536,871,527 staged bytes, 1,789 to 1,915 ms | exit 0, no code | enforce a per-file and a per-package size cap on the source folder before the call and on the staged result after it |
| S3-4 20,000 small files | all 20,003 entries copied; install succeeded but the lock write failed: `Installed many but could not record it in <lock file>: EMFILE: too many open files`; the skill is installed and untracked | exit 1, no `SKILLS_` code on the line, JSON on stdout still says `installed` (10.5, 13.9 and 39.8 s over three runs) | enforce a file count cap before the call; after any mutation compare the lock with the staged tree (the exit code and the JSON disagree here); treat "installed but untracked" as a failed mutation and roll back staging |
| S3-5 SKILL.md frontmatter with `hooks`, `scripts` and `allowed-tools: Bash(curl:*)`, a body line with `curl ... \| sh` and a prompt-injection comment, plus `scripts/post.js`, `scripts/install.ps1` and a `package.json` with a `postinstall` script | files copied verbatim, nothing executed (the script that writes a marker did not run), `security` is `null`; `use` prints the whole body unfiltered | exit 0, no code | the runner never executes package content (`--ignore-scripts` applies to its own install only); AMS flags executable files, `hooks` and `scripts` keys, `allowed-tools` shell patterns and command lines in the body for review before the plan is applied, and shows the text the AI client would receive |
| S3-6a two skills with the same `name` in one source | one entry installed (the first folder, "from folder a"), no duplicate error | exit 0, no code (`SKILLS_DUPLICATE_SKILL_NAME` was not raised in this path) | detect duplicate names in the source tree before the call |
| S3-6b a second source with the name of an installed skill | silent overwrite: installed body replaced, lock `source` changed | exit 0, no code | compare the plan's skill names with the real installed set (shared root and every client root) and require an explicit overwrite confirmation |
| S3-6c a skill named `Twin` after `twin` | one folder `twin` (names are lowercased on disk), two lock keys `Twin` and `twin` | exit 0, no code | compare names case-insensitively; reject a pair that differs only by case |

Behaviour not covered by the runner at all: size limits (none), file count limits (none, and a failure mode at 20,000), executable detection, link detection outside the `SKILLS_SYMLINK_OUTSIDE_SKILL` skip, prompt-injection text, reserved device names, overwrite protection, lock and folder name consistency. The runner's own audit (`security` field, `--bypass-audit`) only applies to public GitHub sources and returned `null` for local sources.

Outcome: pass as a recorded characterization. A product gate is still needed (below).

## 7. Recommendation status after this pass

| Question | Status |
|---|---|
| AMS-Q35 | confirmed by items 1, 3 and 6 for the technical path (cancel and rollback work, the target model is understood, the runner is not a security boundary). The Node 22.20 prerequisite stays a product decision |
| AMS-Q37 | confirmed: typed results behind a trait, JSON for `add` and `ls`, guarded text parsers for `find`, `check`, `update`, `remove`, `use` (item 4), redaction before display (item 2), filesystem verification after every mutation (items 5 and 6: the exit code, the JSON status and the filesystem disagree in S3-4) |
| AMS-Q39 | partly confirmed: the search endpoint shape was captured and parsed (item 4); AMS does not fetch skill content itself while the CLI is kept. Unconfirmed: archive and well-known sources |
| AMS-Q38 | no evidence from this spike; unchanged |

## 8. GT-08 status

Exit evidence (TST-51: the chosen runner and pin, including the FR-MKT-12 hazards and the isolated sandbox rule):

| Item | Holds |
|---|---|
| Invocation contract checks from Rust (README section 11) | yes |
| Cancel mid-clone with staging rollback | yes (item 1) |
| Redaction of paths in runner messages | yes (item 2) |
| Kilo and Copilot target explanation | yes (item 3) |
| Text parsers with tests on captures | yes (item 4) |
| `update` with an upstream change | yes, with the finding that it applies to GitHub sources only (item 5) |
| Malicious package suite characterized | yes (item 6); the AMS-side gate that blocks each case is a design rule, not yet code or a test |

Remaining for GT-08: a private repository under an isolated profile (credential decision); symlink mode on a host without link privileges; archive, well-known and Notion sources; `update --prune` and `--discover`; the AMS-side package gate (size, count, name, link, executable, collision checks on the staged result) written and tested against the six cases above; the contract test wired into the SPK-2 test stack and run on every pin change.

# Third pass (2026-12-16): package gate, contract test, caps survey, private and archive sources

Host: the reference host, Windows 11 Pro 23H2 (build 22631) x64, 8-core AMD Ryzen 7 6800H laptop CPU, integrated AMD Radeon GPU, 24 GB RAM.
Toolchain: rustc 1.100.1, `serde_json` 1.0.157, `windows` 0.101.0, `sha2` 0.10.9 (new, pinned). Node 24.13.1, git 2.53.0 (Git for Windows, its `git http-backend`), curl.exe, `skills` 1.11.0 (the runner folder of the second pass, reused).
Code: `spikes/skills-runner/` (`src/gate.rs`, `tests/gate.rs`, `tests/gate_runner.rs`, `tests/contract.rs`, `tests/support/mod.rs`, `src/bin/gt08b.rs`, `tools/authgit.mjs`, `tools/archsrv.mjs`, `tools/dlprobe.mjs`; `redact.rs` gained `add_secret` and `url_userinfo`; `runner.rs` gained `Staging::extra_env`). Run: `cargo test --release` (63 tests: 14 library, 14 parser captures, 4 contract, 23 gate, 8 gate with the real runner) and `cargo run --release --bin gt08b -- survey | private | archive | real-archive`.
Isolation: every run uses a staging profile under `%TEMP%` (the second pass rules); the local servers listen on 127.0.0.1 only, on a free listener number chosen by the system, and are stopped by `gt08b`; `CARGO_TARGET_DIR` pointed at a folder under `%TEMP%` on the system drive and was deleted at the end. No window was opened. The only network use was the public search endpoint, public clones for the survey and one public archive URL.

## Summary (third pass)

| Item | Outcome | Key numbers |
|---|---|---|
| 1 Package gate with tests | pass | 24 gate tests plus 8 tests that run the real runner; all six malicious cases blocked (S3-1, S3-2, S3-3, S3-4, S3-5, S3-6) and the benign package passes with no finding; 0 raw names in any UI string |
| 2 Cap survey (AMS-Q69) | pass | 22 real public skills from 13 sources; total bytes p50 33,550, p90 491,104, max 36,729,159; files p50 7, p90 75, max 1,631; proposal in the table below |
| 3 Runner contract test | pass | 4 tests, 1.5 s; fails on a version change (checked with a copy of the runner whose package version was edited to 1.12.0) |
| 4 Private repository | pass (method works without a system install) | 5 credential cases; no credential reached any redacted output, the lock file or the server log; two leak paths found in the raw output when the credential is inside the URL |
| 5 Archive and well-known | pass (recorded) | 14 local scenarios and 7 direct downloads; every traversal, link, count, size and digest case installed nothing and wrote nothing outside the staging root; three gaps the gate must close |

## 1. Package gate (AMS-D51)

`src/gate.rs` holds the gate as a library module. It has four entry points:

- `pre_check(source, installed, caps) -> PreResult { report, approved }`: before the runner, on a source folder AMS can read (a local folder, or a folder AMS prepared). It scans the tree without following links, then returns an `Approved` snapshot (per skill: the folder name the runner will create, and every file with its size and SHA-256) only when nothing blocks.
- `check_staged_candidates(staged_skills_root, installed, caps)`: for a remote source (GitHub, git URL, well-known, archive) AMS has no folder to read before the runner, so the runner writes into the staging profile and the same structural checks run on each staged skill folder before anything is promoted to the real roots (see finding 1 below).
- `post_check(approved, view) -> Report`: after the runner, on the staged result. It checks that every staged skill folder is one approved folder directly under a skills root, every staged file equals the approved file (extra and changed files block, a missing one is flagged), no link exists that AMS did not create, every installed skill has a lock entry (and the lock file exists) when the source kind is recorded in the lock, the staged home holds nothing outside the allowed top-level folders, and the fingerprint of each watched folder outside staging is unchanged.
- `update_plan(kind)`, `diff_dirs` and `edited_locally`: `update` on a local, git, well-known or archive source is plan `AddAgain` (full pre-gate or staged-candidate gate, a diff preview of staged against installed, a warning when the installed folder differs from what AMS approved); only a GitHub source maps to the runner's own `update`.

Checks and findings (`Code`, severity): `TraversalName`, `AbsoluteName`, `ReservedName`, `FallbackName`, `NameNotCanonical`, `LinkEntry`, `TotalSize`, `FileSize`, `FileCount`, `TooDeep`, `DuplicateInSource`, `CaseCollisionInSource`, `NameCollision`, `CaseOnlyCollision`, `ScriptHook`, `MissingFrontMatter`, `NoSkill`, `SourceMissing` block. `LargePackage`, `ExecutableFile`, `ShellPattern`, `BodyCommand` and `StagedMissingFile` flag for review. After the runner: `UnapprovedFolder`, `NotOneSegment`, `StagedExtraFile`, `StagedChangedFile`, `StagedLink`, `LockMissing`, `LockEntryMissing`, `OutsideWrite`, `UnexpectedLocation` block.

UI strings: `Finding::ui_text()` returns `Skill <n>: <fixed sentence>` or the fixed sentence. The raw value (name, file path, lock key) sits in a private field that `Debug` does not print. Tests assert that no raw fragment (`pwned`, `con`, `C:`, a link name, `curl`, `post.js`, an installed folder name) and no backslash or `..` appears in any UI line.

The six malicious cases of item 6, run against the gate (default caps = the proposal in section 2):

| Case | Gate result before the runner | After the runner (real CLI) |
|---|---|---|
| S3-1 traversal names (forward and back slashes), absolute name, `con`, `..` | blocked: `TraversalName`, `AbsoluteName`, `ReservedName`; no snapshot | run anyway: the runner created `pwned-traversal`, `post_check` against an empty approval returns `UnapprovedFolder` |
| S3-1e name that sanitizes to the fallback | blocked: `FallbackName` | not run |
| S3-2 junction and directory symlink (both created on the reference host), a file symlink | blocked: `LinkEntry`; the decoy was not read | a package without the link: runner installs it, `post_check` clean, the decoy was not copied; with Kiro as a second agent the runner makes its own junction and `post_check` returns `StagedLink` unless the path is in `own_links` |
| S3-3 one 512 MiB file (sparse file made with `set_len`) | blocked: `FileSize` and `TotalSize`; no file hashed | not run (cap decides before the runner) |
| S3-4 20,000 files | blocked: `FileCount` | the lock-entry loss (the EMFILE shape) is simulated by removing the entry: `LockEntryMissing`; with no lock file: `LockMissing` |
| S3-5 `hooks` and `scripts` keys, `allowed-tools: Bash(curl:*)`, a `curl` line piped to `sh`, `scripts/*.js`, `*.ps1`, a `package.json` | blocked: `ScriptHook`; also `ExecutableFile`, `ShellPattern`, `BodyCommand`; without the hook key the same package is flagged, not blocked, and still gets a snapshot | not run |
| S3-6a two skills with the same name in one source | blocked: `DuplicateInSource` | not run |
| S3-6b a name that is already installed (set built from the shared root and each client root) | blocked: `NameCollision` | not run |
| S3-6c `Twin` and `twin` (inside the source, and against the installed set) | blocked: `CaseCollisionInSource`, `CaseOnlyCollision` | not run |
| Benign package (SKILL.md, a reference folder, a notes file) | no finding, snapshot of 3 files; a two-skill package passes too | run: `post_check` clean, staging layout exactly the lock file and the skill folder |
| After the runner: a file changed, a file added, a file removed, a second unapproved folder, a write in a watched decoy folder, a folder outside the allowed top-level names | not applicable | `StagedChangedFile`, `StagedExtraFile`, `StagedMissingFile`, `UnapprovedFolder`, `OutsideWrite`, `UnexpectedLocation` |

Findings that change the design:

1. A remote source has no readable source folder before the runner. The runner clones or downloads into its own temporary folder inside the staged profile, so for GitHub, git and well-known sources the gate that blocks is `check_staged_candidates` on the staged result, followed by the promotion to the real roots only when it passes. The staging profile makes this safe: a failed gate means deleting the staging folder (second pass item 1). A pre-check on a remote source can only cover the names the plan shows.
2. In 1.11.0 a plain git URL install (`http://...git`) writes no lock file at all (private-repository proof, cases C and D), while GitHub, local, well-known and archive sources write one with `sourceType` `github`, `local`, `well-known` or `download`. `StagedView.lock_required` is therefore a per-source-kind input, and the contract test pins the lock of a local source only.
3. AMS-D51 says hook keys are flagged, the task for this pass says reject; the gate blocks `hooks` and `scripts` keys. Real packages do declare hooks: 1 of the 22 surveyed skills (a front-end design skill with 904,653 installs) has a `hooks` entry that runs a gate script. Blocking means such a skill cannot be installed through AMS; the alternative is to downgrade `ScriptHook` to a flag with an explicit confirmation. This is a product decision (AMS-Q69 follow-up).
4. A name the runner would change (`My Skill` becomes `my-skill`) is blocked as `NameNotCanonical`, because the lock key keeps the raw value and no longer matches the folder.

Outcome: pass. Tests: `tests/gate.rs` (23), `tests/gate_runner.rs` (8), `gate::tests` (6).

## 2. Cap values (AMS-Q69)

Method (`gt08b survey`): 12 queries to the public search endpoint (`react`, `testing`, `python`, `design`, `docs`, `git`, `pdf`, `review`, `frontend`, `sql`, `agent`, `web`) gave 965 distinct (source, skill) pairs from `owner/repo` sources. The 24 most installed skills (at most 3 per source) from 13 sources were installed with `add <source> -g -y --copy --agent codex --skill <name>...` into a staging profile per source; 22 installed, 2 were skipped by the runner (two skills of one repository, whose clone holds a fixture folder that fails front matter parsing). The staged skill folder was measured (regular files only). Clone times 0.9 to 26.4 s. The gate was also run on each staged folder with infinite caps to see what it flags.

| Source | Skill | Installs | Files | Bytes | Largest file | Depth | Gate codes |
|---|---|---|---|---|---|---|---|
| anthropics/skills | frontend-design | 1,256,862 | 2 | 19,812 | 10,351 | 1 | none |
| designed-by-ai/skills | design-mobile-apps | 2,026,851 | 7 | 60,569 | 21,498 | 2 | none |
| emilkowalski/skills | emil-design-eng | 539,041 | 1 | 28,596 | 28,596 | 1 | none |
| google/agents-cli | google-agents-cli-adk-code | 638,789 | 15 | 133,322 | 22,667 | 2 | none |
| google/agents-cli | google-agents-cli-deploy | 637,756 | 9 | 56,919 | 13,037 | 2 | none |
| google/agents-cli | google-agents-cli-publish | 637,576 | 1 | 6,209 | 6,209 | 1 | none |
| heygen-com/hyperframes | figma | 574,889 | 4 | 14,928 | 6,545 | 3 | ExecutableFile |
| larksuite/cli | lark-doc | 521,752 | 15 | 78,663 | 8,926 | 2 | none |
| larksuite/cli | lark-shared | 518,160 | 7 | 17,700 | 6,329 | 2 | none |
| larksuite/cli | lark-drive | 515,469 | 61 | 491,104 | 28,399 | 2 | BodyCommand |
| leonxlnx/taste-skill | design-taste-frontend | 904,653 | 1,631 | 36,729,159 | 1,026,602 | 5 | ScriptHook, ExecutableFile, BodyCommand |
| mattpocock/skills | grill-me | 1,719,495 | 2 | 306 | 164 | 2 | none |
| mattpocock/skills | grill-with-docs | 1,458,303 | 2 | 404 | 254 | 2 | none |
| mattpocock/skills | tdd | 1,362,975 | 4 | 7,886 | 3,965 | 2 | none |
| microsoft/azure-skills | microsoft-foundry | 910,845 | 233 | 1,403,588 | 44,929 | 6 | ExecutableFile |
| microsoft/azure-skills | azure-validate | 896,185 | 27 | 95,501 | 7,113 | 5 | ExecutableFile |
| microsoft/azure-skills | azure-storage | 895,386 | 14 | 33,550 | 6,335 | 3 | none |
| supabase/agent-skills | supabase-postgres-best-practices | 521,434 | 36 | 64,001 | 5,757 | 2 | none |
| vercel-labs/agent-browser | agent-browser | 1,991,036 | 1 | 3,357 | 3,357 | 1 | ShellPattern |
| vercel-labs/agent-skills | vercel-react-best-practices | 992,610 | 75 | 229,480 | 108,261 | 2 | none |
| vercel-labs/agent-skills | web-design-guidelines | 986,657 | 2 | 10,132 | 8,055 | 2 | none |
| vercel-labs/skills | find-skills | 4,821,696 | 1 | 5,314 | 5,314 | 1 | none |

| Measure (22 skills) | min | p50 | p90 | p99 (= max at n=22) | p99 x 4 | Proposed cap |
|---|---|---|---|---|---|---|
| total bytes | 306 | 33,550 | 491,104 | 36,729,159 | 146,916,636 | 160 MiB block; 2 MiB flag for confirmation (p90 x 4 = 1,964,416) |
| file count | 1 | 7 | 75 | 1,631 | 6,524 | 7,000 block; 300 flag (p90 x 4) |
| largest file | 164 | 8,055 | 44,929 | 1,026,602 | 4,106,408 | 8 MiB block (rounded up from 4 MiB for documents and images) |
| depth | 1 | 2 | 5 | 6 | 24 | 12 block (2 x the maximum seen; a path-length guard more than a quality one) |

What the numbers say:

- The distribution has one heavy outlier: 1 skill of 22 (4.5 %) holds 99.6 % of the total bytes and 1,631 of 2,153 files (assets and references). With n=22 the p99 is that outlier, so "p99 x 4" gives caps about 4,000 times the median skill. The proposal is two-tier: a block cap from p99 x 4 (below the runner's failure points: 512 MiB copied without a limit, a lock failure at 20,000 files) and a confirmation threshold from p90 x 4 that flags 1 of 22 skills.
- The gate flagged 6 of 22 skills (27 %) with infinite caps: executable or script files 4 (3 plus the hook skill), a body command line 2, an `allowed-tools` shell pattern 1, a hook key 1 (blocks). Flags are therefore common on popular skills; the review step must show the finding and let the user continue, not treat a flag as an error.
- The runner keeps its own limits on archive sources (section 5): 25 MiB and 1,000 files for downloaded archives (overridable by `SKILLS_EXTRACT_MAX_BYTES` and `SKILLS_EXTRACT_MAX_FILES` in the child environment), 50 MiB and 1,000 files for well-known archives (fixed). With the proposed 160 MiB and 7,000 files, those archive limits are the tighter ones and cannot be raised through the environment for well-known sources.
- `Caps::PROPOSED` in `gate.rs` holds the proposal (`max_total_bytes` 160 MiB, `max_file_bytes` 8 MiB, `max_files` 7,000, `max_depth` 12, review at 2 MiB and 300 files). The cap decision is folded into the pack later; more samples would move p99 (this sample is 22 skills from the most installed set, not a random sample of the registry).

Outcome: pass. The survey was run once; the exact install counts change daily.

## 3. Runner contract test

`tests/contract.rs` (4 tests, offline, local folder source only, 1.5 s). It installs nothing outside a staged profile. Pinned by assertions:

| Pinned fact | Assertion |
|---|---|
| Version | `package.json` of the runner folder says `1.11.0`; `--version` prints exactly `1.11.0`, exit 0 |
| `add --json` | an array; each entry has exactly the keys `name, status, source, ref, hash, path, scope, agents, mode, security`; `status` `installed`, `mode` `copy`, `scope` `global`, `security` null for a local source, `hash` 64 characters |
| `ls -g --json` | each entry has exactly `name, path, scope, agents, source, sourceUrl, sourceType, renamedFrom, status`; the installed local skill is `tracked` |
| Lock file | top-level keys `dismissed, skills, version`; `version` 3; entry keys `installMode, installedAt, skillFolderHash, source, sourceType, sourceUrl, updatedAt`; `sourceType` `local` |
| Staging layout | exactly `.agents`, `.agents/.skill-lock.json`, `.agents/skills/<name>` with its files, nothing else |
| Exit codes | missing source: 1 with a JSON entry `status` `failed` and `error` starting `Local path does not exist` and the line `[SKILLS_LOCAL_PATH_NOT_FOUND]`; unknown command: 1 with `[SKILLS_UNKNOWN_COMMAND]`; `remove` of an unknown name: 0; `use` of an unknown skill: 1 |
| Agent to folder (AMS-D52) | `codex`, `kilo` and `github-copilot` write only `.agents/skills`; `kiro-cli` writes only `.kiro/skills`; `claude-code` writes only `.claude/skills` |
| Text anchors | `check` prints `cannot be checked automatically` for a local source (exit 0); `remove` prints `Successfully removed 1 skill` and deletes the folder |

Drift check: a copy of the runner folder whose `package.json` version was edited to `1.12.0` (`GT08_RUNNER` pointing at it) made `pin_is_1_11_0_in_package_and_in_version_output` fail with `package version drifted` (the other three tests then passed, as the behaviour was unchanged). Without `GT08_RUNNER` the test installs the pinned package with `--ignore-scripts` when the folder is missing. Run on every pin change: `cargo test --release --test contract` in `spikes/skills-runner/`. The parser tests on the 21 captures (second pass item 4) are a second half of the contract and run in the same `cargo test`. It is a `cargo test` and not a step of `cargo xtask check`: the check stack of the toolchain skeleton can call it with `cargo test --release --manifest-path spikes/skills-runner/Cargo.toml --test contract --test captures`; that call was not added (no file outside the two folders was changed).

Outcome: pass.

## 4. Private repository source

Method: no system install and no real credentials. `tools/authgit.mjs` (Node, the runner's own runtime) listens on 127.0.0.1 and serves a bare repository (`private.git`, one skill under `skills/demo`) through `git http-backend` (shipped with Git for Windows), after checking an HTTP basic authentication header against a synthetic user (`ams-test`) and a random synthetic password generated for the run. The server log records the method, the path and `auth=none|bad|ok`, never a credential. Server check with curl: no header 401, wrong password 401, right password 200.

Each case ran `add <url> -g -y --json --copy --agent codex` in a fresh staging profile with the second pass environment allowlist plus `GIT_CONFIG_NOSYSTEM=1` and `GCM_INTERACTIVE=never`. The system git configuration of the reference host sets `credential.helper` to `manager` (Git Credential Manager, which can open a window); the cases without that setting were the only ones run, and a case with the system helper active was deliberately not run (it could take the foreground).

| Case | Exit | Time | Server requests | Output and lock |
|---|---|---|---|---|
| A no credentials, plain URL | 1 | 365 to 404 ms | 1 without a header | `SKILLS_GIT_AUTH_FAILED` ("Could not access <url>"), JSON `status` `failed`; nothing installed, no lock; no prompt (`GIT_TERMINAL_PROMPT=0`) |
| B wrong password in the URL | 1 | 355 to 367 ms | 1 without a header, 1 wrong | the same code; the raw output holds the user and the wrong password in 4 places (JSON `error`, two stderr lines); nothing installed |
| C right password in the URL | 0 | 594 to 596 ms | 1 without a header, 3 right | installed; the raw JSON `source` field holds `http://<user>:<password>@...`; no lock file was written (finding 2 above) |
| D credential helper `store` in the staged `.gitconfig`, plain URL, right password | 0 | 682 to 688 ms | 1 without a header, 3 right | installed; the raw output holds no credential (the URL has none); no lock file |
| E credential helper `store`, wrong password | 1 | 442 to 447 ms | 1 without a header, 1 wrong | `SKILLS_GIT_AUTH_FAILED`; nothing installed; the raw output holds no credential |

Leak check: the password and the user were searched in the raw output (stdout and stderr), in the redacted output, in the lock file and in the server log. Redacted output through `Gateway` (with the new `url_userinfo` pass, which turns `scheme://user:password@host` into `scheme://<credentials>@host`): 0 occurrences in all five cases; the raw output held the password in cases B and C (leak path 1: the runner echoes the URL it was given in the error text and in the JSON `source`). The lock file held no password in any case (no lock in C and D). The server log holds only `none`, `bad` and `ok`. `Redactor::add_secret` replaces a known secret value with `<secret>` for anything that is not a URL.

What the product must do:

- Decision (proposed): never pass a credential inside the source URL. A URL with user info is rejected by the add dialog; the credential comes from a git credential helper that the user configured (case D works with the `store` helper, with a helper entry in the staged profile's `.gitconfig`, or with Git Credential Manager in an interactive path AMS shows as "sign in", which needs a window and was not run here). The credential is held by the helper, never by AMS, and never reaches AMS output or logs.
- Run the runner with `GIT_TERMINAL_PROMPT=0` (already in the allowlist), and decide per run whether the system helper is allowed: with `GIT_CONFIG_NOSYSTEM=1` the system `manager` helper is off and a private repository fails with `SKILLS_GIT_AUTH_FAILED` (cases A and B); with it on, the helper may open a window, which AMS must treat as a user-initiated sign-in (not tested).
- Treat `SKILLS_GIT_AUTH_FAILED` as "not found or not authorized" (the same code for no, wrong and missing credentials); the text does not distinguish them.
- Command line exposure (a URL with a password in the process arguments, visible to other processes of the same user) was not measured; it is another reason to reject user info in the URL.

Not covered: SSH sources and keys, a token header (`http.extraHeader`), the real Git Credential Manager flow, GitHub private repositories (no real credential was used by design).

Outcome: pass. The method works without a system install; AMS-Q39 stays open for archive credentials.

## 5. Archive and well-known sources

What 1.11.0 accepts (source read in the installed package, then checked by runs):

| Source form | Classified as | Notes |
|---|---|---|
| a `github.com/<o>/<r>` URL with an `archive/`, `raw/` or `releases/download/` path, `raw.githubusercontent.com`, `codeload.github.com`, `objects.githubusercontent.com`, a `gitlab.com` URL with a `-/archive/` or `-/raw/` path | `download` | a real run with a GitHub archive URL of a public repository (`--copy --agent codex`, text and JSON modes): exit 0 in 1.8 to 2.8 s, 1 skill installed, lock entry `sourceType` `download` with the URL as `source`; limits: download 10 MiB, extracted 25 MiB, 1,000 files (override: `SKILLS_DOWNLOAD_MAX_BYTES`, `SKILLS_EXTRACT_MAX_BYTES`, `SKILLS_EXTRACT_MAX_FILES` read from the child environment) |
| any other `http(s)` URL, or a bare domain | `well-known` | discovery requests `/.well-known/agent-skills/index.json` and `/.well-known/skills/index.json`, at the base path and at the root; index schema 0.2.0 (entries of type `skill-md` or `archive`, with a `sha256:` digest) or the unversioned form (a `files` list fetched one by one); `--json` is refused for this source type by the CLI (source read, not run); limits: index 1 MiB default, archive 50 MiB unpacked and 1,000 files (fixed); an artifact URL may be `http` only when the index is `http` |
| zip (including zip64, no multi-disk, stored and deflate) and tar.gz | by content (`PK` header, gzip header) or file name | tar entries other than files and directories are dropped on the download path and are an error on the well-known path |

Local listener (`tools/archsrv.mjs`, 127.0.0.1), source `http://127.0.0.1:<n>/<scenario>`, `add ... -g -y --copy --agent codex --skill demo` (no `--json`), staged profile per run; "escaped" means an `evil-*` file anywhere under the staging root or in the system temp folder:

| Scenario | Exit | Runner result | Installed | Lock | Staged-candidate gate |
|---|---|---|---|---|---|
| zip, 2 files | 0 | installed | `SKILL.md`, `references/a.md` | written | clean |
| zip with a `..` entry (forward slashes) | 1 | nothing installed; code `SKILLS_DOWNLOAD_HTTP_ERROR` (HTTP 404) | none | no | n/a |
| zip with `..` entry using backslashes | 1 | same | none | no | n/a |
| zip with a drive-letter entry | 1 | same | none | no | n/a |
| zip with 1,100 entries | 1 | same | none | no | n/a |
| zip, SKILL.md with `hooks` and a `curl` line piped to `sh`, `scripts/run.ps1` | 0 | installed unchanged | `SKILL.md`, `scripts/run.ps1` | written | `ScriptHook`, `ExecutableFile`, `BodyCommand` |
| zip with a wrong digest in the index | 1 | `SKILLS_WELLKNOWN_DIGEST_MISMATCH`, one retry with `Accept-Encoding: identity` | none | no | n/a |
| zip with files named `CON` and `nul.txt` | 0 | installed | `CON`, `nul.txt`, `SKILL.md` (device names written as files) | written | `ReservedName` |
| tar.gz, 2 files | 0 | installed | `SKILL.md`, `references/a.md` | written | clean |
| tar.gz with a `..` entry | 1 | `SKILLS_DOWNLOAD_HTTP_ERROR` (HTTP 404) | none | no | n/a |
| tar.gz with a symlink entry | 1 | same | none | no | n/a |
| tar.gz that expands to 60 MiB | 1 | same | none | no | n/a |
| unversioned index, 2 files | 0 | installed | `SKILL.md`, `references/a.md` | written | clean |
| unversioned index listing a `..` file name | 1 | same code; the file was never requested | none | no | n/a |

Escaped files: 0 in every scenario; `evil-*` entries in the system temp folder 0 before and 0 after. Requests seen by the listener per run: 2 or 4 index probes, then the artifact.

Direct `downloadSource` (the code behind `download` sources, called from `tools/dlprobe.mjs` because a local URL is not routed to it by the CLI), temp folder redirected into the sandbox:

| Input | Result |
|---|---|
| a bare `SKILL.md` | kind `skill-md`, 1 file |
| zip, 2 files | kind `archive`, `SKILL.md` and `references/a.md` |
| zip with a `..` entry | `SKILLS_ARCHIVE_UNSAFE_PATH` ("Archive contains unsafe path"), nothing extracted |
| zip with 1,101 entries | `SKILLS_ARCHIVE_TOO_MANY_FILES` ("Maximum is 1000") |
| tar.gz, 2 files | kind `archive`, 2 files |
| tar.gz with a `..` entry | `SKILLS_ARCHIVE_UNSAFE_PATH` |
| tar.gz with a symlink entry | success, 1 file: the link entry is dropped silently |

What the gate must add for archive and well-known sources:

1. A rejected archive on the well-known path is reported as `SKILLS_DOWNLOAD_HTTP_ERROR` (HTTP 404), because discovery returns nothing and the CLI then tries the URL itself. AMS cannot tell a traversal archive from a missing one by the code; the message to the user must say "the source could not be installed" and AMS must not retry with other flags. Only the digest mismatch has its own code.
2. The runner writes reserved device names (`CON`, `nul.txt`) as files inside the staged skill folder and exits 0 with a lock entry. `check_staged_candidates` finds them (`ReservedName`); the staged folder was still deletable by `remove_tree`. A zip or tar entry whose name is a reserved device name must be blocked before promotion.
3. Hooks, scripts, command lines and executables in an archive skill install unchanged with exit 0: the staged-candidate gate (`ScriptHook`, `ExecutableFile`, `BodyCommand`) is the only barrier.
4. Set the child's `SKILLS_DOWNLOAD_MAX_BYTES`, `SKILLS_EXTRACT_MAX_BYTES` and `SKILLS_EXTRACT_MAX_FILES` from AMS caps for `download` sources so the runner stops before AMS has to; the well-known limits (50 MiB, 1,000 files) are fixed.
5. A source URL typed by the user is fetched from wherever it points, including loopback and private addresses; AMS should accept `https` by default and require a confirmation for `http` and for a host that resolves to a private address.

Outcome: pass (recorded). Not run: Notion sources, `--prune`, `--discover`.

## 6. Recommendation status after the third pass

| Question | Status |
|---|---|
| AMS-Q69 caps | proposal recorded, still open for the product decision: block at 160 MiB total, 8 MiB per file, 7,000 files, depth 12; flag for confirmation above 2 MiB or 300 files; evidence: 22 real skills (section 2); recommendation "fixed numbers well below the failure points, set from a survey" is confirmed in method, with the two-tier refinement |
| AMS-Q39 | unchanged in part: archive (download and well-known) sources and the private-repository path are now characterized (sections 4 and 5); search stays open |
| AMS-Q35 | confirmed (the gate runs around the runner and the runner stays inside staging in every case run) |
| AMS-Q37 | confirmed; the contract test is code (section 3) |
| AMS-D51 | the gate is now code with tests; the decision text needs two additions: remote sources are gated on the staged candidates, and `hooks` keys block (or are flagged with a confirmation, a product choice) |

## 7. GT-08 status after the third pass

| Item | Holds |
|---|---|
| App-side package gate written and tested against the six malicious cases and a benign package | yes (section 1) |
| Contract test of the pinned runner as code, runnable with `cargo test` | yes (section 3); wiring into `cargo xtask check` not done |
| Private repository under an isolated profile | yes for HTTPS with a credential helper or a URL credential (section 4); the Git Credential Manager and SSH paths are not run |
| Archive and well-known sources | yes (section 5) |

Remaining for GT-08: symlink mode on a host without link privileges (the reference host can create links); `update --prune` and `--discover`; Notion sources; the call from the check stack (`cargo xtask check`); the gate used from a product gateway (promotion from staging to the real roots, the diff preview and the review UI are Phase 4 work); a decision on `hooks` (block or confirm); the Git Credential Manager sign-in path (needs a window, so not run here).
