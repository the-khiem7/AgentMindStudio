# AgentMindStudio (AMS)

AgentMindStudio is a local-first desktop control plane for understanding and deliberately changing global (user-level) AI development configuration across several AI harnesses. It shows what each AI client uses (MCP servers, skills, instructions and rules), lets a capability be reused across compatible clients, and makes every change reviewable and reversible: nothing is written without a dry run, an explicit confirmation and a snapshot to restore from. The product is a Windows desktop application written in Rust with the Slint UI toolkit.

The project is in its read-only foundation phase: the workspace, the layered crates, the platform ports, the metadata store and the adapter contract exist and are tested; the main window and the screens come next.

## Build and check

Requirements: Windows 11 x64, Visual Studio Build Tools 2022 with the C++ workload, and `rustup`. The toolchain is pinned in `rust-toolchain.toml` (Rust 1.100.1 with rustfmt and clippy, MSVC target) and `Cargo.lock` is committed.

```powershell
rustup toolchain install 1.100.1 --profile minimal -c rustfmt -c clippy
cargo install --locked cargo-nextest --version 0.9.154
cargo install --locked cargo-deny --version 0.22.3

cargo build --workspace
cargo run -p agentmindstudio -- --version   # prints "ams <version>" and exits
cargo xtask check                           # the full check
cargo xtask check --fast                    # the same without cargo-deny
```

`cargo xtask check` runs these steps in order and stops at the first failure: `cargo fmt --check`, clippy with `-D warnings`, nextest, doc tests, the pinned skills runner contract and gate tests in `spikes/skills-runner/`, `cargo deny check`, the fixtures verifier with its secret scan over `fixtures/`, and the layering, purity, UI-dependency and clippy-copy checks. Each of them also runs alone: `cargo xtask layering`, `purity`, `ui-deps`, `clippy-copies`, `skills` and `fixtures [--root <dir>]`.

Debug builds reserve a larger stack (`-C link-arg=/STACK:8000000` in `.cargo/config.toml`), as the Slint guide for Windows recommends.

## Repository layout

| Path | Holds |
|---|---|
| `crates/` | The product crates (below) |
| `xtask/` | The automation entry `cargo xtask`: check, layering and purity rules, fixtures verifier, secret scan |
| `fixtures/` | Sanitized client configuration fixtures, one manifest per client and artefact |
| `docs/baseline/agentmindstudio/` | The documentation pack: introduction, roadmap, decisions, architecture, use guide |
| `docs/spikes/` | Written results of the Phase 0 proofs |
| `spikes/` | The Phase 0 proof workspaces, kept unchanged as evidence (each has its own `Cargo.lock`) |

| Crate | Layer and role |
|---|---|
| `ams-domain` | Domain entities and rules. Pure. |
| `ams-view` | Redacted, pre-formatted data that crosses to the UI. |
| `ams-service-api` | The commands and events between the UI and the services. |
| `ams-adapter-api` | The adapter contract: three traits, capability rows, error model, path tokens. |
| `ams-adapter-codex`, `ams-adapter-kilo` | Adapters for Codex (TOML) and Kilo (JSONC). |
| `ams-adapter-kiro`, `ams-adapter-copilot-cli`, `ams-adapter-copilot-vscode` | Adapters to come; empty crates with their final names. |
| `ams-registry` | Adapter registry and capability validator. Names no client. |
| `ams-core` | Application services, the traits of the ports and their fakes, the central redactor. |
| `ams-platform` | Windows implementations of the ports and the only crate that calls the OS. |
| `ams-store` | SQLite metadata store, schema steps, snapshot index, settings. |
| `ams-ui` | Slint screens. The only crate that depends on Slint. |
| `ams-contract-tests` | Contract tests for the adapter API, the adapters and the UI boundary (not linked into the app). |
| `ams-bin` | The wiring binary `ams` (package `agentmindstudio`). |

The allowed dependency edges are enforced by `cargo xtask layering` and `cargo deny`: the `windows` crate only in `ams-platform`, `slint` only in `ams-ui`, adapters only on `ams-adapter-api`, and the UI only through `ams-service-api` and `ams-view`.

## Licence

The AMS code is licensed under the Apache License 2.0 (see `LICENSE`). The UI toolkit is Slint, used under the Slint Royalty-free License 2.0.
