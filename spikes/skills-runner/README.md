# skills-runner

Probe for SPK-8: launch the pinned `skills` CLI (`node <absolute cli.mjs>`) from Rust.

`cargo run --release -- [--network]` creates a staging folder under the system temp folder, installs `skills@1.11.0` into it with `--ignore-scripts`, then runs the contract checks from `docs/spikes/spk-08-skills-runner/procedure.md` with an argument array, a cleared and allowlisted environment, piped output with byte limits, and a Windows job object that kills the whole process tree on timeout. It never reads or writes the real profile except for a read-only before/after count of the shared agents and Kiro skill roots. `--network` adds the public-repository install.
## GT-08 gap proofs

`cargo run --release --bin gt08 -- <proof>` where `<proof>` is `cancel`, `redact`, `targets`, `update`, `malicious`, `capture` or `all`. They use a runner folder under `%TEMP%\ams-gt08-runner` that holds the pinned package (`npm install --prefix <folder> skills@1.11.0 --ignore-scripts --no-audit --no-fund`; set `GT08_RUNNER` to use another folder). Each proof builds its own staging profile whose home folder contains the user-path segment `SENTINEL_USER_7f3a`, and deletes it afterwards. Results: `docs/spikes/spk-08-skills-runner/results.md`.

`cargo test --release` runs the redaction unit tests and the parser tests against the redacted outputs in `captures/` (`gt08 capture` and `gt08 update` regenerate them; `captures/search-api.json` is a saved response of the public search endpoint). `src/lib.rs` holds the pieces a product gateway would reuse: `runner.rs` (staging, environment allowlist, job object, cancel flag, byte-limited pipes), `redact.rs` and `parsers.rs`.

## Third pass: package gate, contract test, private and archive sources

- `src/gate.rs`: the app-side package gate (AMS-D51). `pre_check` gates a source folder before the runner and returns an `Approved` snapshot; `check_staged_candidates` applies the same structural checks to the staged skill folders of a remote source; `post_check` compares the staged result with the snapshot (files, lock entries, links, writes outside staging); `update_plan`, `diff_dirs` and `edited_locally` cover add-again updates. Findings reach the UI only through `Finding::ui_text` (a numbered label and a fixed sentence).
- `tests/gate.rs` (source folder cases, the six malicious cases of results item 6, caps), `tests/gate_runner.rs` (the real pinned CLI in a staged profile, then `post_check`), `tests/contract.rs` (pins `skills` 1.11.0: version, JSON keys of `add` and `ls`, lock shape, exit codes, staging layout, agent-to-folder mapping). `cargo test --release` runs everything; `cargo test --release --test contract` is the run for every pin change. Set `GT08_RUNNER` to a runner folder to test another install (the test then fails on a version drift instead of reinstalling).
- `cargo run --release --bin gt08b -- survey | private | archive | real-archive`: the package size survey, the private-repository proof and the archive and well-known proof. `tools/authgit.mjs` (git over HTTP with basic authentication, 127.0.0.1 only), `tools/archsrv.mjs` (well-known indexes and crafted archives, 127.0.0.1 only) and `tools/dlprobe.mjs` (the runner's own download code on a local URL) are started by `gt08b` and stopped by it.
- Set `CARGO_TARGET_DIR` to a folder under `%TEMP%` when the drive that holds the repository is short of space, and delete it afterwards.

## Fourth pass: update flags, Notion, symlink mode, check-stack call

- `tools/pass4-run.ps1` runs the sandbox proofs with PowerShell 7 (`pwsh -NoProfile -ExecutionPolicy Bypass -File tools/pass4-run.ps1 [-Network]`) and writes the redacted outputs to `captures/pass4-*.txt`: `pass4-update.ps1` and `pass4-update2.ps1` (`update --prune` and `--discover`, local git and GitHub sources), `pass4-notion.ps1` (Notion sources against `tools/notionmock.mjs` and the Notion CLI `ntn` 0.23.38, whose executable is extracted from its npm tarball into `%TEMP%\ams-p4-ntn\bin`), `pass4-symlink.ps1` (symlink mode; `tools/symlink-shim.cjs` emulates missing link rights), all on `tools/pass4-lib.ps1`. `tools/connlog.mjs` is a logging CONNECT proxy that records host names and byte counts only.
- `tests/gate_update.rs`: `update`, `--discover` and `--prune` against a local git source, and the staged-candidate gate on what `--discover` installs.
- `cargo xtask skills` (and the `skills-runner` step of `cargo xtask check`) in `spikes/toolchain-skeleton/` runs `cargo test --release --locked` in this workspace.
