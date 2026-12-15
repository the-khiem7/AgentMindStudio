# adapter-contract (SPK-5 and SPK-6 proof workspace)

A Cargo workspace that builds and tests the adapter contract, the error model, the UI to service boundary, the format-preserving parsers, the endpoint fingerprint and the path tokens. The written reasoning and every proof result are in `docs/spikes/spk-05-adapter-contract/` and `docs/spikes/spk-06-parsers-roundtrip/`.

## What it holds

| Path | Holds |
|---|---|
| `crates/ams-adapter-api` | The three capability traits (`Reader`, `Planner`, `Applier`), the owned input and output types, capability rows, the error type with stable codes, the pure path-token resolver (`tokens.rs`) and the BOM, EOL and final-newline helpers (`text.rs`). The only crate an adapter depends on besides parsers. |
| `crates/ams-adapter-codex` | Adapter A: one shared TOML source, three consumer surfaces, edited through `toml_edit`. |
| `crates/ams-adapter-kilo` | Adapter B: one shared JSONC source, three consumer surfaces, edited through the `jsonc-parser` CST. |
| `crates/ams-registry` | Registry with a contract-version check and the capability validator (rules V01 to V17, INV-7, INV-8, missing row means unknown). It names no client. |
| `crates/ams-viewmodel`, `crates/ams-service-api` | What may cross the UI to service boundary. |
| `crates/ams-ui` | A minimal Slint window that exercises the boundary (progress coalescing under load). Depends only on `slint`, `ams-viewmodel` and `ams-service-api`. |
| `crates/ams-proofs` | Reference implementations of the SPK-6 algorithms (envelope diff, front-matter splitter, endpoint fingerprint, error catalogue, service simulation) and the integration tests that run every proof procedure. Tests read `fixtures/clients/` and nothing else. |
| `xtask` | `purity` (dependency closure of adapter crates), `clippy-copies` (adapter `clippy.toml` copies identical), `ui-deps` (direct dependencies of the UI crate). |
| `scratch-probes` | Standalone workspace for two probes that must not touch the main one: banning `anyhow::Context::with_context` with clippy, and `serde_json` number spelling with `arbitrary_precision`. |
| `deny.toml`, each adapter `clippy.toml` | Crate-boundary and method-level enforcement of adapter purity. |

The two adapters are the TST-50 pair: a TOML source and a JSONC source, each shared by three surfaces, behind one registry with no per-client conditionals. Field names inside the client formats come from the pack's client-surface section and from `fixtures/clients/`.

## Commands

```powershell
cd spikes/adapter-contract
cargo build --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace                       # proof tests; the property tests run 10 000 cases each
cargo test --release -p ams-proofs --test p5_contract --test p6_props -- --nocapture
cargo run -p xtask -- purity                 # dependency-closure check
cargo run -p xtask -- clippy-copies
cargo run -p xtask -- ui-deps
cargo deny check bans                        # needs cargo-deny 0.22.3
cargo run -p ams-ui --release                # opens a window for about 7 seconds and prints the boundary smoke numbers
cd scratch-probes; cargo clippy -- -D warnings   # expected to fail on `with_context` (P5-8)
```

Expected: every command exits 0 except the last one, which must fail with `use of a disallowed method anyhow::Context::with_context`.

`[profile.dev]` and `[profile.test]` switch debug information off to keep `target/` small. The proof tests do not need it.
