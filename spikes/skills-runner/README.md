# skills-runner

Probe for SPK-8: launch the pinned `skills` CLI (`node <absolute cli.mjs>`) from Rust.

`cargo run --release -- [--network]` creates a staging folder under the system temp folder, installs `skills@1.11.0` into it with `--ignore-scripts`, then runs the contract checks from `docs/spikes/spk-08-skills-runner/procedure.md` with an argument array, a cleared and allowlisted environment, piped output with byte limits, and a Windows job object that kills the whole process tree on timeout. It never reads or writes the real profile except for a read-only before/after count of the shared agents and Kiro skill roots. `--network` adds the public-repository install.
## GT-08 gap proofs

`cargo run --release --bin gt08 -- <proof>` where `<proof>` is `cancel`, `redact`, `targets`, `update`, `malicious`, `capture` or `all`. They use a runner folder under `%TEMP%\ams-gt08-runner` that holds the pinned package (`npm install --prefix <folder> skills@1.11.0 --ignore-scripts --no-audit --no-fund`; set `GT08_RUNNER` to use another folder). Each proof builds its own staging profile whose home folder contains the user-path segment `SENTINEL_USER_7f3a`, and deletes it afterwards. Results: `docs/spikes/spk-08-skills-runner/results.md`.

`cargo test --release` runs the redaction unit tests and the parser tests against the redacted outputs in `captures/` (`gt08 capture` and `gt08 update` regenerate them; `captures/search-api.json` is a saved response of the public search endpoint). `src/lib.rs` holds the pieces a product gateway would reuse: `runner.rs` (staging, environment allowlist, job object, cancel flag, byte-limited pipes), `redact.rs` and `parsers.rs`.
