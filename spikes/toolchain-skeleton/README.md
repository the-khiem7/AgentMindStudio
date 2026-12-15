# toolchain-skeleton

Proof workspace for SPK-2: the proposed repository layout built and checked on the reference host (Rust 1.100.1, Slint 1.19.1).

- `rust-toolchain.toml` pins 1.100.1 with rustfmt and clippy; `Cargo.lock` is kept; edition 2024, `rust-version = "1.95"`.
- Eight product crates under `crates/` (`ams-bin` is package `agentmindstudio`, binary `ams`) plus `xtask`.
- `cargo xtask check [--fast]` runs fmt, clippy `-D warnings`, nextest, doc tests, `cargo deny --locked check` (skipped with `--fast`), the fixtures verifier with the secret scan and the layering test. `cargo xtask layering` runs the layering test alone. `cargo xtask fixtures [--root <dir>]` runs the fixtures verifier and the secret scan alone (default root: the nearest `fixtures` folder in the current folder or a parent folder); `pwsh scripts/fixtures-fault-demo.ps1` shows it failing on planted faults in a temporary copy.
- Needs `cargo-nextest` 0.9.154, `cargo-deny` 0.22.3 and, to accept snapshots, `cargo-insta` 1.49.0 on `PATH` (`cargo install --locked <name>`). Snapshot tests run with `INSTA_UPDATE=no` in `check`.
- Layering rules live in `xtask/src/main.rs` (the `windows` and `slint` edges are also banned outside their owner crate by `wrappers` in `deny.toml`); the verifier is `xtask/src/fixtures.rs` and the scanner `xtask/src/secrets.rs`; per-crate `clippy.toml` in the four pure crates bans filesystem, process, environment, clock and network entry points.
- Results and corrections: `docs/spikes/spk-02-toolchain-workspace/README.md` section 10.
