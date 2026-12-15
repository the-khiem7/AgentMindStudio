# skills-runner

Probe for SPK-8: launch the pinned `skills` CLI (`node <absolute cli.mjs>`) from Rust.

`cargo run --release -- [--network]` creates a staging folder under the system temp folder, installs `skills@1.11.0` into it with `--ignore-scripts`, then runs the contract checks from `docs/spikes/spk-08-skills-runner/procedure.md` with an argument array, a cleared and allowlisted environment, piped output with byte limits, and a Windows job object that kills the whole process tree on timeout. It never reads or writes the real profile except for a read-only before/after count of the shared agents and Kiro skill roots. `--network` adds the public-repository install.