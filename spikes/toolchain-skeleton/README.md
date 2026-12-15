# toolchain-skeleton

Proof workspace for SPK-2: the proposed repository layout built and checked on the reference host (Rust 1.100.1, Slint 1.19.1).

- `rust-toolchain.toml` pins 1.100.1 with rustfmt and clippy; `Cargo.lock` is kept; edition 2024, `rust-version = "1.95"`.
- Eight product crates under `crates/` (`ams-bin` is package `agentmindstudio`, binary `ams`) plus `xtask`.
- `cargo xtask check [--fast]` runs fmt, clippy `-D warnings`, nextest, doc tests, `cargo deny --locked check` (skipped with `--fast`) and the layering test. `cargo xtask layering` runs the layering test alone.
- Needs `cargo-nextest` 0.9.154, `cargo-deny` 0.22.3 on `PATH` (`cargo install --locked <name>`).
- Layering rules live in `xtask/src/main.rs`; per-crate `clippy.toml` in the four pure crates bans filesystem, process, environment, clock and network entry points.
- Results and corrections: `docs/spikes/spk-02-toolchain-workspace/README.md` section 10.
