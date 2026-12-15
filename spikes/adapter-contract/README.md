# adapter-contract (SPK-5 sketch)

Source only. Nothing here was compiled: the reference host had no Rust toolchain at research time and no MSVC Build Tools (`not yet run: toolchain absent`). Treat every file as a design sketch that must survive its first `cargo check` before it counts as evidence. The written reasoning is in `docs/spikes/spk-05-adapter-contract/`.

## What it shows

| Path | Shows |
|---|---|
| `crates/ams-adapter-api` | The three capability traits (`Reader`, `Planner`, `Applier`), the owned input and output types, capability rows, the error type with stable codes, and the pure path-token resolver. The only crate an adapter depends on besides parsers. |
| `crates/ams-adapter-codex` | Adapter A: one shared TOML source, three consumer surfaces, edited through `toml_edit`. |
| `crates/ams-adapter-kilo` | Adapter B: one shared JSONC source, three consumer surfaces, edited through the `jsonc-parser` CST. |
| `crates/ams-registry` | Registry with a contract-version check and the capability validator (INV-7, INV-8, missing row means unknown). It names no client. |
| `crates/ams-viewmodel`, `crates/ams-service-api` | What may cross the UI to service boundary. |
| `xtask/src/purity.rs` | The dependency-closure purity check that complements `clippy.toml` and `deny.toml`. |
| `deny.toml`, each adapter `clippy.toml` | Crate-boundary and method-level enforcement of adapter purity. |

The two adapters are the TST-50 pair: a TOML source and a JSONC source, each shared by three surfaces, behind one registry with no per-client conditionals.

Field names inside the client formats are illustrative. They come from the pack's client-surface section and must be corrected by the SPK-7 probes before any fixture is trusted.

## Procedure to run when a toolchain exists

Marked `not yet run: toolchain absent`.

```powershell
cd spikes/adapter-contract
rustup show                                  # expect the pinned stable toolchain
cargo check --workspace --all-targets
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo run -p xtask -- purity                 # dependency-closure check
cargo deny check bans                        # crate-boundary check
```

Expected: every command exits 0. Then run the negative proofs listed in `docs/spikes/spk-05-adapter-contract/spk-05-adapter-contract.md` section 9 (a deliberate `std::fs::read` inside an adapter must fail clippy; a deliberate `tokio` dependency must fail `xtask purity` and `cargo deny`).
