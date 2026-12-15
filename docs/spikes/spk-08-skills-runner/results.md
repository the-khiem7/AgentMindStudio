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
