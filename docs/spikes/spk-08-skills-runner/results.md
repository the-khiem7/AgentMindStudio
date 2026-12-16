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

Outcome: pass (recorded). Notion sources, `--prune` and `--discover` were run in the fourth pass (below).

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

Remaining for GT-08 at the end of the third pass: the gate used from a product gateway (promotion from staging to the real roots, the diff preview and the review UI are Phase 4 work); a decision on `hooks` (block or confirm); the Git Credential Manager sign-in path (needs a window, so not run here). The four items listed as still Phase 0 (symlink mode, `update --prune` and `--discover`, Notion sources, the call from `cargo xtask check`) were run in the fourth pass; see its section 6.

# Fourth pass (2026-12-16): update flags, Notion sources, symlink mode, check-stack wiring

Host: the reference host, Windows 11 Pro 23H2 (build 22631) x64, 8-core AMD Ryzen 7 6800H laptop CPU, integrated AMD Radeon GPU, 24 GB RAM. Developer Mode flag on (`AllowDevelopmentWithoutDevLicense` 1).
Versions: `skills` 1.11.0 (the pinned runner folder under `%TEMP%`, installed with `--ignore-scripts`), Node 24.13.1, git 2.53.0, PowerShell 7.5.4, rustc and cargo 1.100.1, Notion CLI `ntn` 0.23.38 (extracted from the npm tarball, not installed), `cargo-nextest` 0.9.154 (installed into a folder under `%TEMP%`, not on the global PATH).
Method: every case ran in a sandbox profile under `%TEMP%` (home folder with the user-path segment `SENTINEL_USER_7f3a`, `APPDATA`, `LOCALAPPDATA`, `TEMP` and `TMP` inside it, cleared environment plus the README section 3 allowlist, `GIT_CONFIG_NOSYSTEM=1`, `GIT_TERMINAL_PROMPT=0`, `DISABLE_TELEMETRY=1`). The real profile was not read or written. Cargo output went to a target folder under `%TEMP%` on the system drive and was deleted at the end.
Code and scripts: `spikes/skills-runner/tools/pass4-lib.ps1` (sandbox helpers), `pass4-update.ps1`, `pass4-update2.ps1` (`-Network` adds the GitHub cases), `pass4-notion.ps1`, `pass4-symlink.ps1`, `pass4-run.ps1` (runs all and writes `captures/pass4-*.txt`), `connlog.mjs` (logging CONNECT proxy, records host names and byte counts only), `notionmock.mjs` (loopback stand-in for the Notion API), `symlink-shim.cjs` (makes link creation fail like libuv does without link rights); `tests/gate_update.rs` (5 tests); `cargo xtask skills` in `spikes/toolchain-skeleton/`. The scripts need PowerShell 7 (`pwsh`): Windows PowerShell 5.1 has no `ProcessStartInfo.ArgumentList` and the first run failed on it (the scripts now require `pwsh`; run them with `pwsh -NoProfile -ExecutionPolicy Bypass -File <script>` because the host policy blocks unsigned scripts).

## Summary (fourth pass)

| Item | Outcome | Key numbers |
|---|---|---|
| 1 `update --prune` and `--discover` | pass | local git source and GitHub source, project and global scope; prune removed 1 verified skill and refused 4 unverifiable cases with exit 0; discover installed 1 new skill from a local git source and 8 from a GitHub source (3 to 593 files in 5 to 22 s project scope, 8 to 52 s global scope) with no selection step |
| 2 Notion sources | partial | source and `--help` read; no unauthenticated path exists (the runner needs the Notion CLI, `ntn`, logged in); the flow after `ntn` ran against a loopback mock (skill page, pack list, pack install, update, hook package); the part against the real Notion service is blocked (login needs a browser window or a real token) |
| 3 Symlink mode without link privileges | partial | on the reference host both a file link and a junction can be created, so the condition was emulated with a preload that fails `fs.symlink` with EPERM; the runner links agent folders with junctions only, and falls back to a silent full copy when no link can be made |
| 4 Contract test and gate in `cargo xtask check` | pass | new step `skills-runner` and subcommand `cargo xtask skills`; `check --fast` passes in 20 s warm (283 s cold) with 14 + 14 + 4 + 23 + 8 + 5 skills tests; with the runner folder edited to 1.12.0 the step fails with `package version drifted` and `check` exits 1 |

## 1. `update --prune` and `update --discover` in 1.11.0

What the flags are (`update --help` and the source of `update.mjs`):

| Flag | Help text | What the code does |
|---|---|---|
| `--prune` | "Remove verified project skills deleted upstream" | For each locked skill whose folder no longer exists in the current checkout, runs `pruneSkipReason`. A skill is removed (through the runner's own `remove`, with `-y`) only if every check holds, otherwise it prints `[SKILLS_SKILL_SKIPPED] Skipped <name> - cannot prune: <reason>` on stderr and goes on. Checks: project scope only (global lock has no portable content hash); lock entry has `computedHash`, `source`, `skillPath` and a 40-hex `commit`; source type is not `local` or `node_modules`; the skill was not renamed; the upstream path is verified missing in the current checkout (`git` path lookup); a second clone of the recorded commit reproduces `computedHash`; the lock entry did not change during the run; no other lock entry has the same install name; no install path is shared with a global install, resolves outside the project, or is a link other than an agent link to the canonical folder; every copy of the skill in every agent folder matches the original commit byte for byte and by file mode. |
| `--discover` | "Install new skills from tracked Git sources" | Re-scans each tracked git source (types `github`, `gitlab`, `git`) and installs every skill found that is not in the lock (including skills at paths that were never installed), to the agents the runner detects for the current scope, then writes lock entries. No selection step with `-y`; in a terminal it does not ask either. |
| neither | n/a | `update` prints `Warning: The following skills ... appear to have been deleted upstream` with `Skipping deletion in non-interactive mode.` and the tips `npx skills update -p --prune` and `npx skills update -p --discover`; it changes nothing. `check` forces both flags off (`options.discover = false; options.prune = false`). |

Observed runs (`captures/pass4-update-local-git.txt`, `pass4-update-refusals.txt`, `pass4-update-github.txt`). Source A is a local git repository used through a `file:///` URL (upstream v1: skills `alpha`, `beta`; v2: `beta` deleted, `gamma` added); source B is the public repository `vercel-labs/agent-skills`. Project scope means `-p` inside a project folder.

| Case | Command | Exit, time | Files and lock after |
|---|---|---|---|
| A0 add | `add file:///<repo> -p -y --copy --agent codex --skill alpha --skill beta --json` | 0, 0.5 s | `.agents/skills/alpha`, `.agents/skills/beta`, `skills-lock.json` (version 2) with entries `alpha`, `beta`: `source` and `sourceUrl` the URL, `sourceType` `git`, `skillPath` `skills/<name>/SKILL.md`, `commit`, `computedHash`, `installMode` `copy` |
| A1 plain update after v2 | `update -p -y` | 0, 0.5 s | nothing changed (fingerprint of the project tree equal, asserted by a test); output names `beta` as deleted upstream, `gamma` as a new skill and prints both tips |
| A2 discover | `update -p -y --discover` | 0, 0.6 s | `gamma` installed to `.agents/skills/gamma` and, although the add used only `codex`, also to `.claude/skills/gamma` (the update reports `Updating for: Universal, Claude Code`); lock gains `gamma` with the new `commit`; `alpha` and `beta` untouched; `beta` still reported deleted upstream |
| A3 prune | `update -p -y --prune` | 0, 1.0 s | `.agents/skills/beta` and its lock entry removed (`Successfully removed 1 skill(s)`); `alpha` and `gamma` untouched; the `.claude` copy of `gamma` stays |
| B1 prune, installed copy edited | `update -p -y --prune` after appending a line to `beta/SKILL.md` | 0, 0.9 s | nothing removed; stderr `[SKILLS_SKILL_SKIPPED] Skipped beta - cannot prune: it has local changes or cannot be verified` |
| B2 prune, extra file in the copy | same, with `beta/notes.txt` added | 0, 0.9 s | nothing removed; same line |
| C1 global scope | `add <file URL> -g ...` then `update -g -y --prune` and `--discover` | 0, 0.2 s | the global add of a plain git URL writes no lock entry (third pass finding), so `update -g` prints `No global skills tracked in lock file.` and changes nothing |
| E1 prune with a name | `update alpha -p -y --prune` | 0, 0.5 s | `beta` (not named) kept; the new skill tip is printed |
| E2 both flags | `update -p -y --prune --discover` | 0, 1.1 s | `beta` removed and `gamma` installed in one run; `alpha` untouched |
| E3 check | `check` | 0, 0.4 s | `All project skills are up to date`; `check` never prunes or discovers |
| D1 GitHub add | `add vercel-labs/agent-skills -p -y --copy --agent codex --skill web-design-guidelines --json` | 0, 1.7 s | one skill; lock entry `sourceType` `github`, no `sourceUrl` in the project lock |
| D2 plain update | `update -p -y` | 0, 1.3 to 1.6 s | `All project skills are up to date`; no new-skill tip although 8 more skills exist upstream |
| D3 discover | `update -p -y --discover` | 0, 5.1 s and 22 s in two runs | 8 new skills installed (`deploy-to-vercel`, `vercel-cli-with-tokens`, `vercel-composition-patterns`, `vercel-optimize`, `vercel-react-best-practices`, `vercel-react-native-skills`, `vercel-react-view-transitions`, `writing-guidelines`), 3 files grew to 593 files, 8 of them also copied to `.claude/skills` |
| D4 prune, forged lock entry | lock entry `ghost-skill` (path absent upstream, hash zeros) and a copied folder; `update -p -y --prune` | 0, 4.9 to 28.8 s | warned as deleted upstream, then `[SKILLS_SKILL_SKIPPED] Skipped ghost-skill - cannot prune: the installed or original contents cannot be inspected`; folder and entry kept |
| D5 global discover, no global skills | `update -g -y --discover` | 0, 0.2 to 0.9 s | `No global skills tracked in lock file.` |
| D6 to D8 global GitHub | `add ... -g`, then `update -g -y --discover`, then a forged `ghost-skill` entry and `update -g -y --prune` | 0; discover 8 to 52 s over three runs; prune 2.1 to 4.2 s | global lock (version 3) records `sourceUrl`, `skillFolderHash` (a git tree hash) and `commit` for the GitHub skill; discover installed the same 8 new skills to `.agents/skills` only; prune warned and then `[SKILLS_SKILL_SKIPPED] Skipped ghost-skill - cannot prune: the global lock does not contain a portable installed-content hash`; nothing removed |

Network (GitHub cases D1 to D8 behind the logging proxy, connection counts): `api.github.com:443` 5, `github.com:443` 7, `raw.githubusercontent.com:443` 18, `skills.sh:443` 18 (the runner's audit lookups, one per installed skill; `DISABLE_TELEMETRY=1` does not stop them). The local git cases made no network connection.

Tests added (`tests/gate_update.rs`, 5 tests, 3.5 to 4.1 s, local git only): plain update changes nothing; `--discover` installs unchanged upstream content (a hooks key, `scripts/install.ps1`, a `curl ... | sh` line) to `.agents/skills` and `.claude/skills`, exit 0, and `check_staged_candidates` then flags `ScriptHook`, `ExecutableFile` and `BodyCommand` and blocks; `--prune` removes only the deleted skill and its lock entry and leaves `alpha` byte-identical; `--prune` refuses an edited copy and exits 0; a global add of a git URL leaves no lock so `update -g` does nothing.

What the package gate must check after each (proposed rules, folded into the pack later):

1. Run both flags only on a staged copy of the profile (lock file and the skill roots), never on the real roots: the runner installs and deletes in place, unreviewed, and an `update --discover` run writes to client folders the original add did not use.
2. After `--discover`: list the folders and lock keys that are new compared with the snapshot taken before the run; each new folder goes through `check_staged_candidates` (hooks block, scripts and command lines flag, names, caps); the sum of new files and bytes is checked against the caps for the whole run (8 skills and 590 files came from one command); every new client folder is compared with the clients the user selected; promote only the folders the user approved in a diff preview. Because the runner offers no selection, AMS should not call `update --discover`; it should call `add <source> --list` and then `add --skill <name>` for the chosen skills through the normal gated path. Decision (proposed): `--discover` is not in the AMS command allowlist.
3. After `--prune`: exit 0 and the word "removed" do not prove anything; compare the tree and lock before and after. Allowed change: the pruned skill's folders in every client root and its lock entry; nothing else may differ (fingerprint of every other skill). A `[SKILLS_SKILL_SKIPPED] ... cannot prune` line is a normal outcome and must be shown as "kept because it could not be verified". The runner's verification covers project scope only; AMS manages global scope (AMS-D3) and in global scope `--prune` cannot remove anything. Decision (proposed): AMS does not use `--prune`; it shows "deleted upstream" (parsed from the `appear to have been deleted upstream` block that `update` and `check` print) as a review item and removes the skill with `remove -g <name>` after a confirmation, using `edited_locally` to warn about local changes first.
4. After a plain `update`: the third pass rules still apply (section 5 of that pass); `update` never installs or removes files without the flags.
5. New text anchors for the parsers: `appear to have been deleted upstream`, `Skipping deletion in non-interactive mode.`, `new skill available from`, `[SKILLS_SKILL_SKIPPED]`, `Installed new skill <name>`.

Outcome: pass.

## 2. Notion sources

How 1.11.0 handles them (source of `pipeline.mjs` and `add.mjs`, `--help`, `diagnostics.mjs`; no source is accepted without the Notion CLI):

| Source form | Handling |
|---|---|
| `add notion` | pack flow: runs `ntn api /v1/ai/plugins page_size==100 --notion-version 2026-03-11` (paged) and `ntn api /v1/users/me` (workspace name, failures ignored), lists the packs (`--list`), selects by name or id with `--skill`, otherwise all packs with `-y` or without a terminal; for each pack runs `ntn api /v1/ai/plugins/<id>`, downloads the returned `url`, discovers skills, and builds a temporary marketplace folder that is installed like a local source |
| `https://notion.so/<...-32 hex>` or `www.notion.so`, `notion.com` | skill page flow: `ntn api /v1/ai/skills/<uuid>` and `ntn api /v1/users/me` in parallel, then downloads the returned `url` |
| any other form | not Notion; normal classification |

- The runner has no Notion network code of its own: it starts `ntn` with an argument array and no shell (`spawn("ntn", ...)`, 30 s timeout, 10 MiB output limit, the full environment passed through) and trusts the JSON. Without `ntn` on the path: `[SKILLS_NOTION_CLI_MISSING]`; without credentials `ntn` itself fails. An `ntn` that is only an npm `.cmd` shim was not tried; a `spawn` without a shell resolves an `.exe` only, and the executable used here was extracted from the npm tarball (`dist/ntn-win32-x64/ntn.exe`).
- A returned `url` is accepted if it is `https` (any host) or `http` on `localhost`, `127.0.0.1` or `[::1]`; it is then fetched by the runner's own download code with limits 50 MiB download, 100 MiB extracted, 5,000 files (tighter than the AMS caps for extracted size, looser for count), and no authorization header.
- No public page is accepted: there is no unauthenticated path, so a public Notion page cannot be installed without `ntn login` (a browser window) or `NOTION_API_TOKEN`. The `--help` text of `ntn` lists `NOTION_API_TOKEN` (overrides the OS keychain), `NOTION_KEYRING=0` (use a file under the home folder), `NOTION_API_BASE_URL`, `NOTION_BASE_URL`, `NOTION_WORKSPACE_ID` and `NOTION_ENV`.

Runs (`captures/pass4-notion.txt`; page URL `https://www.notion.so/Demo-Skill-11111111222233334444555555555555` is synthetic and no request reached Notion):

| Case | Setup | Result |
|---|---|---|
| N1 page URL, `ntn` absent | PATH without `ntn` | exit 1, 252 ms; JSON `status` `failed`, `error` "Notion CLI (ntn) is required. Install it from: https://developers.notion.com/cli/get-started/overview Then run `ntn login`."; code `[SKILLS_NOTION_CLI_MISSING]`; nothing written |
| N2 `add notion`, `ntn` absent | same | exit 1, 163 ms; same error ("Failed to load Notion packs"); nothing written |
| N3 page URL, real `ntn` 0.23.38, no login | `NOTION_KEYRING=0`, sandbox home | exit 1, 279 ms; `[SKILLS_NOTION_API_FAILED] ntn api failed: error: No workspace selected. hint: Run ntn login first, or set NOTION_WORKSPACE_ID.` (`ntn whoami` exit code 4); nothing written; network not measured for this case |
| N4 skill page through real `ntn` and the mock | `NOTION_API_BASE_URL` and `NOTION_BASE_URL` set to the mock (loopback), `NOTION_API_TOKEN` a synthetic string, `NOTION_KEYRING=0`, `NOTION_WORKSPACE_ID` set | exit 0, 0.35 s; skill installed to `.agents/skills/notion-demo` (copy); JSON `source` is a temporary download folder path (redacted), `security` null; lock entry `sourceType` `download`, `source` and `sourceUrl` `https://www.notion.so/<32 hex>`, `skillPath` `SKILL.md`, `skillFolderHash` 64 hex, `installMode` `copy`; `ls -g --json` `tracked` with `sourceType` `download` |
| N6, N7 unchanged page | `check`, `update -g -y` | exit 0, 0.23 to 0.25 s; `All global skills are up to date`; one `ntn` call and one download each |
| N7b, N7c changed page | mock serves one more line | `check` exit 1 (`notion-demo has an update`); `update -g -y` exit 0 reinstalls the changed content, no review |
| N8 `add notion --list` | pack mock | exit 0; lists `Mock Pack` and its description |
| N9 `add notion -g -y --copy --agent codex` | one pack with `SKILL.md` and `references/a.md` | exit 0, 0.3 s; installed with `references/a.md`; lock entry `source` `notion`, `sourceUrl` `notion://packs/pack-0001`, `pluginName` `Mock Pack` |
| N10 `update -g -y` after a pack install | unchanged | exit 0; two `ntn` calls (list and pack directory) and one download |
| hook variants of N4 and N9 | mock content with a `hooks` key, a `curl ... \| sh` line and `scripts/run.ps1` | installed unchanged, exit 0, lock written; the staged-candidate gate is the only barrier (same installed shape as the archive sources in the third pass; the gate was not re-run on this output) |

Mock request log (method, path, whether an authorization header arrived and its length, the `Notion-Version` header, user agent), one skill add: `GET /v1/ai/skills/<uuid>` auth yes (length 35), version 2026-03-11, agent `ntn`; `GET /v1/users/me` same; `GET /dl/skill.md` auth no, version none, agent `node`. A pack add: `GET /v1/ai/plugins?page_size=100`, `GET /v1/users/me`, `GET /v1/ai/plugins/<id>` (all through `ntn`, authorized) then `GET /dl/pack.zip` (runner, no header). The token value is never logged.

What the gate adds for Notion:

1. Prerequisite check: `ntn --version` (an `.exe` on the path) and a signed-in state before enabling the Notion source; AMS never stores or passes a Notion token. `ntn` keeps credentials in the OS credential store (help text; the store read was not tested), which is per Windows user and not part of a staged profile, so a staged run can use the user's real Notion login: a Notion add must be a user-initiated action with the workspace shown before the run.
2. A Notion source is a `download` source: `check_staged_candidates` on the staged folders after the runner (hooks, executables, command lines, reserved names, caps), plus the runner's own limits (50 MiB, 100 MiB extracted, 5,000 files). Keep the child environment to the allowlist plus what `ntn` needs.
3. The download URL comes from the API response, not from the user: a response can point to any `https` host. Show the host when the runner's debug line or the lock records it, and accept only the Notion and file-hosting domains observed with the real service once it can be tested.
4. `check` returns exit 1 when a Notion skill changed and `update` reinstalls it without review: treat a Notion update like an add-again with a diff preview (`diff_dirs`, `edited_locally`).

Blocked: the part against the real Notion service (which hosts `ntn` contacts, the real directory URL host, the pack and skill response shapes beyond what the runner's parser requires, and the `security` field). Unblock with a Notion workspace account and either `ntn login` in a user-driven window or an integration token placed in `NOTION_API_TOKEN` for a test workspace.

Outcome: partial (code path and local behaviour proven; the real service blocked).

## 3. Symlink mode without link privileges

The condition did not hold on the reference host: with Developer Mode on, `New-Item -ItemType SymbolicLink` created a file link and `-ItemType Junction` created a junction for a standard (non-elevated) session. Changing Developer Mode or adding a second account would change the system, so the condition was emulated: `tools/symlink-shim.cjs`, loaded with `NODE_OPTIONS=--require=<file>`, makes `fs.symlink`, `fs.symlinkSync` and `fs.promises.symlink` fail with `EPERM: operation not permitted, symlink` (code `EPERM`, errno -4048, the error libuv returns without link rights), either for everything but junctions (`file`) or for every call (`all`). The emulation is not a real standard-user session; the real condition stays unproven.

What the code does (`installer.mjs`): the runner always asks for a `junction` on Windows (`symlink(resolvedTarget, linkPath, "junction")`), never a file symbolic link and never a relative link. For a skill with more than one distinct agent folder (default install mode `symlink`, or `--symlink`) it writes the canonical copy to `.agents/skills/<name>` and links each other agent folder to it; agents that read the shared folder (Codex) get no extra folder. If creating the link fails, `createSymlink` returns false and the code writes a full copy into the agent folder (`symlinkFailed`). `--copy` skips all of it; when every target shares one base folder the default is copy.

`captures/pass4-symlink.txt` (global scope, `add <local folder> -g -y --json --agent claude-code codex`, then `ls`, `remove link-demo`):

| Case | Shim | Exit | Result |
|---|---|---|---|
| A `--symlink` | none | 0, 0.56 s | `.agents/skills/link-demo` (copy) and `.claude/skills/link-demo` a junction to it (one link call, type `junction`, allowed); JSON `mode` `symlink`; lock entry carries no `installMode`; `remove` deletes the junction and the canonical folder, nothing left |
| B `--symlink` | `file` (file links denied, junctions allowed) | 0, 1.1 s | identical to A: the only link call is a junction, so it succeeds; privilege for file links is irrelevant to the runner |
| C `--symlink` | `all` (every link denied) | 0, 0.44 s | one link call denied; `.claude/skills/link-demo` is a full copy (folder with `SKILL.md`, `references/a.md`); exit 0; JSON still `mode` `symlink` and both agents; stderr summary still prints `symlink -> Claude Code`; no warning; no link found; `remove` deletes both copies |
| D default mode, two agents | `all` | 0, 0.44 s | same as C |
| E `--symlink`, project scope | `all` | 0, 0.70 s | same as C inside the project folder; `skills-lock.json` written |

Findings:

1. Symlink mode on Windows needs no link privilege: the runner uses junctions, which any user can create (shown on the host, and with file links denied in B).
2. When no link can be made at all (for example a volume without reparse points, or a policy), the runner silently copies and reports success: nothing in the exit code, the JSON, the lock or the text says a copy was made; the pre-existing finding that the exit code, JSON and filesystem can disagree applies. The only evidence is the filesystem.
3. A copy per client duplicates bytes and, on `update`, only the canonical folder changes in link mode, while copies drift. A skill that was linked on one machine and copied on another has different semantics.

What AMS must do: Decision (proposed): pass `--copy` on every add so the result does not depend on link support; after every install, read each target with `lstat` and record the actual form (copy or junction) from the disk, never from the JSON `mode`; if a junction is found when `--copy` was passed, treat it as an unexpected link (the gate's `StagedLink` finding) unless it is on the allowlist of runner-made links (`own_links`: the agent folder, pointing at the canonical folder inside the staging root); never follow a link when deleting (`remove_tree` removes the link, not its target; the test `runner_made_link_is_caught_unless_it_is_ours` covers the gate side).

Outcome: partial (behaviour recorded with an emulated denial; a real standard user without Developer Mode was not available).

## 4. Contract test and gate in `cargo xtask check`

Change (the only edit outside the spike folders, as allowed): `spikes/toolchain-skeleton/xtask/src/main.rs` gains `skills_runner()`, a `skills` subcommand and a `skills-runner` step in `check` (after the doc tests, before `cargo deny`; also run with `--fast`). The step runs `cargo test --release --locked` with the current folder set to the `skills-runner` workspace (found from `CARGO_MANIFEST_DIR`, no relative path in the source), so that workspace's own manifest and lock apply. That runs the contract test (`tests/contract.rs`, 4 tests), the capture parsers and their guard on the captures folder (`tests/captures.rs`, 14), the package gate (`tests/gate.rs`, 23), the gate against the real runner (`tests/gate_runner.rs`, 8), the update tests (`tests/gate_update.rs`, 5) and the 14 unit tests. The first call installs the pinned package into `%TEMP%\ams-gt08-runner` (network and npm needed once); `GT08_RUNNER` selects another runner folder.

Runs (cargo target folder on the system drive under `%TEMP%`, `cargo-nextest` from a folder under `%TEMP%` put on the PATH of the process only):

| Run | Command | Exit | Result |
|---|---|---|---|
| 4a | `cargo xtask skills` | 0, 83 s cold | all test targets passed |
| 4b | `cargo xtask check --fast`, first try | 1 | `fmt` step failed on the new `usage` line (a formatting diff); `cargo fmt -p xtask` fixed it |
| 4c | `cargo xtask check --fast`, second try | 1 | the `skills-runner` step failed: `captures_hold_no_absolute_path_or_user_name` rejected the new capture files (the staged home segment, a `\n` inside a JSON string read as a drive path); the captures were cleaned (`$HOME`, `<nl>`) and the script that writes them now cleans them the same way |
| 4d | `cargo xtask check --fast` | 0, 20 s warm (283 s cold including the first clippy build) | `fmt`, `clippy -D warnings`, `nextest` 22 passed, doc tests, `skills-runner` (14 + 14 + 4 + 23 + 8 + 5 passed), fixtures (16 manifests, 123 cases, 0 findings), layering OK |
| 4e | runner folder copied and its `package.json` version edited to `1.12.0`, `GT08_RUNNER` set to it, `cargo xtask check --fast` | 1 | all steps before `skills-runner` passed; then `test pin_is_1_11_0_in_package_and_in_version_output ... FAILED`, `panicked at tests\contract.rs:28:5: package version drifted`, `FAILED: step 'skills-runner' failed with exit code: 101`; `fixtures` and `layering` did not run; `cargo xtask skills` alone returned exit 1 the same way |

Not run: the full `cargo xtask check` (without `--fast`) needs `cargo-deny`, which is not installed on the reference host and was not installed. The `nextest` and `deny` steps of the skeleton need those tools on the PATH; installing `cargo-nextest` with `cargo install --locked cargo-nextest --version 0.9.154 --root <folder>` took about 4 minutes.

Outcome: pass. 4c shows the check also stops on a leaking capture, which is a guard the earlier passes wrote.

## 5. Recommendation status after the fourth pass

| Question | Status |
|---|---|
| AMS-Q35 (wrap the pinned CLI, staged profile) | confirmed again by items 1 to 4: every case ran inside a sandbox, `update --discover` and `--prune` write in place and are therefore staged-profile only; proposed addition: the command allowlist excludes `update --discover` and `update --prune`, and every add passes `--copy` |
| AMS-Q37 (typed results, verify the filesystem) | confirmed and strengthened: a skipped prune exits 0, a failed link silently becomes a copy with JSON `mode` `symlink`, a Notion JSON `source` is a temporary path; five new text anchors listed in item 1 |
| AMS-Q39 (network, download, sources) | Notion sources characterized (item 2): they need `ntn` and a signed-in user; the real-service part stays unconfirmed (blocked); AMS still does not fetch skill content itself |
| AMS-Q69 (caps) | unchanged; the runner's Notion limits (100 MiB extracted, 5,000 files) are inside the proposed 160 MiB and 7,000 files; one `--discover` run can add 590 files, so the cap check applies to the sum of a run |
| Proposed decisions (to be recorded later) | no `--discover` and no `--prune` in the AMS allowlist, deleted-upstream skills are removed through `remove -g` after confirmation; `--copy` on every add with a post-install `lstat` of the real form; a Notion source needs a detected, signed-in `ntn` and is gated as a `download` source with a diff preview on update |

## 6. GT-08 status after the fourth pass

| Item | Holds |
|---|---|
| `update --prune` and `--discover` behaviour and the checks after each | yes (item 1) |
| Notion sources | partly: source, errors and the whole flow after `ntn` proven; the real Notion service blocked |
| Symlink mode without link privileges | partly: behaviour on emulated denial recorded; a real standard user without Developer Mode not available |
| Contract test and gate called from `cargo xtask check` of `spikes/toolchain-skeleton/` and failing when the contract test fails | yes (item 4); the non-fast run needs `cargo-deny` |

Still missing for GT-08: the real Notion service run (needs an account), a real standard-user session without Developer Mode, `cargo xtask check` without `--fast` (needs `cargo-deny` on the host), a GitHub `--prune` of a skill that was actually deleted upstream (only a forged entry was run, which is refused), and the deferred Phase 4 items listed in the roadmap (gate in the product gateway with promotion, review UI, hooks decision, Git Credential Manager sign-in, SSH and token headers). The wiring of the product workspace (Phase 1) repeats item 4 with the product crates.
