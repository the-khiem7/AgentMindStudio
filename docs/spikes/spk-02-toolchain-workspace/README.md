# SPK-2 - Rust toolchain, workspace skeleton, check command, test stack, task runner, dependency policy

Status: desk research complete; no command in this document has been run (`not yet run: toolchain absent`). Date of research: 2026-12-15. The product owner decides; recommendations are advice.

Companion file: `skeleton-and-proof.md` holds the proposed file contents (workspace manifest, toolchain file, cargo config, `deny.toml`, nextest config, layering rules) and the exact proof procedure. Nothing from it has been written into the repository root.

Source tags [T1] and so on are listed in section 9. Every source was read on 2026-12-15.

## 1. Questions answered

| Id | Question | Section |
|---|---|---|
| AMS-Q3 | Rust toolchain, MSVC and build baseline | 2 |
| AMS-Q8 | Repository and crate structure | 3 |
| AMS-Q42 | Test stack and the single check entry point | 4 |
| AMS-Q43 | Task runner, dependency policy, fixture verifier, spike automation | 5, 6 |

Versions found today: stable Rust 1.100.1 (2026-11-25) with Cargo 0.101.0 [T1]; `slint` 1.19.1 requires Rust 1.95 [T2]; `cargo-nextest` 0.9.154 (2026-12-14, MSRV 1.91), `cargo-deny` 0.22.3 (MSRV 1.95.0), `insta` 1.49.0, `proptest` 1.12.0, `tempfile` 3.27.0, `assert_fs` 1.1.4, `similar` 3.3.0, `cargo-about` 0.9.3, `just` 1.59.0 [T2].

## 2. Toolchain and build baseline (AMS-Q3)

### 2.1 Findings

- A `rust-toolchain.toml` in the repository pins channel, components, targets and profile; rustup walks up from the current directory to find it; the file is meant to be checked in, and `Cargo.lock` should then be tracked too [T3].
- For MSVC targets Rust needs a linker, libraries and Windows API import libraries from Visual Studio. The minimal individual components are "MSVC v143 - VS 2022 C++ x64/x86 build tools (Latest)" and "Windows 11 SDK (10.0.22621.0)" [T4]; the component ids used in the rustup book's winget example are `Microsoft.VisualStudio.Component.VC.Tools.x86.x64` and `Microsoft.VisualStudio.Component.Windows11SDK.22621`; the English language pack is recommended so compiler messages can be searched [T4].
- Licensing of the build tools: rustup-init can install Visual Studio Community, which is free for individuals, academic and open-source use but not for other uses such as proprietary enterprise software. The Build Tools alone also require that the user already holds a licence to a Visual Studio edition [T4]. This is a product-owner fact to check: the private MVP built by one person is in the free category; a company build machine is not necessarily.
- Slint 1.19.1 declares `rust-version = 1.95` [T2]. The Slint Windows guide recommends an 8,000,000-byte main-thread stack through a linker argument for MSVC debug builds because of `STATUS_STACK_OVERFLOW` [T5]. Slint's Skia renderer needs short `CARGO_HOME` and `CARGO_TARGET_DIR` paths without spaces on Windows [T6].
- The Skia prebuilt binaries for `x86_64-pc-windows-msvc` are downloaded by the build script; source builds need LLVM, Python 3 and Ninja; the `aarch64-pc-windows-msvc` prebuilts need Visual Studio 2026 or newer [T7]. If Skia is chosen (SPK-1), record the installed Build Tools version.

### 2.2 Options

| Option | For | Against |
|---|---|---|
| `stable-x86_64-pc-windows-msvc`, exact version pinned in `rust-toolchain.toml` (for example `1.100.1`) | reproducible; matches what Slint, winit and Skia prebuilts target; the pin changes in one reviewed commit | manual bump |
| Floating channel `stable` in the toolchain file | no manual bump | build changes silently with each release; a gate's evidence ("built with X") stops being reproducible |
| GNU toolchain (`x86_64-pc-windows-gnu`) | no Visual Studio install | Skia prebuilts and Slint's Windows guidance target MSVC [T5][T7]; unusual for Windows-only desktop products; Authenticode and symbols tooling assume MSVC/PDB |
| Nightly | none needed | nothing in the plan needs it |
| Vendoring (`cargo vendor`) | offline builds | large repository churn; defer until a release-reproducibility need appears |

### 2.3 MSRV policy

AMS is an application, not a library. The workspace `rust-version` is set to the highest MSRV among direct dependencies (1.95 today, set by Slint [T2] and by cargo-deny as a tool [T2]); the pinned toolchain (1.100.1) is what builds are made with. Rule: bump the pin deliberately (reviewed commit, full check run), never below `rust-version`.

### 2.4 Recommendation (AMS-Q3)

MSVC target `x86_64-pc-windows-msvc` only for the MVP (Windows is the only OS; the Slint guide lists Windows 10 and 11 on x86-64 and Windows 11 on aarch64 as tested [T5]); exact stable version pinned in `rust-toolchain.toml` with components `rustfmt` and `clippy`; `Cargo.lock` committed; no vendoring; edition 2024; workspace `rust-version = "1.95"`; Build Tools installed with the two components above plus the English language pack; `.cargo/config.toml` with the stack-size link argument. Confidence: high for MSVC and pin; medium for "no vendoring". Reproducibility on another machine (the "CI reproducibility" request in AMS-Q3) is shown by the check command running from a clean clone with only the Build Tools and rustup present (proof P7); no CI service exists because the repository has no remote.

## 3. Workspace layout (AMS-Q8)

Goal from AMS-Q8: a split where the dependency graph enforces INV-9 (adapters have no filesystem or process authority) and the UI authority rule (the UI receives only redacted view data) [T8].

Proposed crates (names are proposals):

| Crate | Layer (sourcecode section 1.1) | Internal dependencies allowed | May use OS or IO |
|---|---|---|---|
| `ams-domain` | Domain | none | no |
| `ams-view` | UI data contract: redacted view-model structs and user-intent enums | none | no |
| `ams-core` | Application services and platform-interface traits | `ams-domain`, `ams-view` | only through those traits |
| `ams-adapters` | one module per client (Copilot surfaces, others); capability rows | `ams-domain` | no (pure: bytes in, bytes and verdicts out) |
| `ams-platform` | Platform ports, Windows implementation | `ams-core`, `ams-domain` | yes; the only crate with `unsafe` and the `windows` crate |
| `ams-store` | Persistence (engine chosen in SPK-4) | `ams-core`, `ams-domain` | yes (database file, snapshot files) |
| `ams-ui` | Slint components, `.slint` files, glue to `ams-view` | `ams-view` | no |
| `ams-bin` (package `agentmindstudio`, binary `ams`) | wiring, event loop, shutdown | all | via the others |
| `xtask` | check command, evidence, fixtures verifier | none of the product crates except for tests it spawns | yes |

How the rules are enforced (all mechanisms are proposals to prove in P5 and P6):

1. Crate graph: `ams-ui` depends only on `ams-view`, so a Slint component cannot receive a secret-carrying domain type (redaction rule shown at the API level, GT-07). `ams-adapters` and `ams-domain` have no dependency on `ams-platform`, `ams-store` or `std`-IO helper crates.
2. A layering test in `xtask` that reads `cargo metadata` and fails on any edge not in the table above (own code, deterministic; also forbids new `windows`, `rusqlite`, `rfd` or `arboard` edges outside their crates).
3. Lint-level bans: crate-level `clippy.toml` in `ams-domain`, `ams-adapters`, `ams-core` and `ams-view` with `disallowed-methods` and `disallowed-types` for `std::fs`, `std::process`, `std::net`, `std::env`, `std::time::SystemTime::now`. Clippy reads the nearest `clippy.toml`; the per-crate behaviour inside a workspace must be confirmed in P6.
4. `[workspace.lints]` with `unsafe_code = "forbid"`, inherited by every member except `ams-platform`, which declares its own `[lints]` table (a member either inherits the workspace table or declares its own) [T9]. The workspace `[workspace.lints]` table needs Cargo 1.74 or newer [T9].
5. `[workspace.dependencies]` as the only place where versions are written; cargo-deny `bans.workspace-dependencies.duplicates = "deny"` checks that members use `workspace = true` [T10].
6. cargo-deny `bans` with `wrappers` can restrict who may depend on a named crate [T10]; whether it applies cleanly to workspace member names is not verified. Prefer the xtask test.

Options compared (AMS-Q8):

| Option | Enforces INV-9 and UI rule by graph | Compile and maintenance cost | Verdict |
|---|---|---|---|
| Single crate with modules | no, only by convention and lints | lowest | rejected |
| Workspace as above (8 product crates) | yes | moderate; parallel builds | recommended |
| One crate per client adapter from the start | yes, also stops adapter-to-adapter calls | highest (five or more crates, near-empty today) | later; split when Phase 6 adds clients or when two adapters need conflicting parser versions |
| Separate tooling crate | n/a | `xtask` is that crate | included |

Recommendation (AMS-Q8): the eight-crate workspace plus `xtask`, one `ams-adapters` crate with a module per client for now. Confidence: medium-high. The count of crates is a proposal; merge `ams-view` into `ams-core` only if the redaction boundary can be enforced another way.

## 4. Test stack and the check command (AMS-Q42)

| Tool | Role | Version found | Notes |
|---|---|---|---|
| `cargo test` | doctests and baseline | stable | nextest does not run doctests [T11]; run `cargo test --doc` as its own step |
| `cargo-nextest` | main runner | 0.9.154, Apache-2.0 OR MIT | runs on Windows through pre-built binaries or `cargo install`; per-test isolation, retries, JUnit export [T11]; the "up to 3x faster" figure is the project's claim, not measured here |
| `insta` + `cargo-insta` | snapshot tests of normalized models, diffs, plans, redacted views | 1.49.0 | YAML snapshots recommended for serializable values; `INSTA_UPDATE=no` or `CI=true` stops writing new snapshots [T12] |
| `proptest` | round-trip and idempotence properties (SPK-6, TST-36) | 1.12.0 | |
| `tempfile`, `assert_fs` | temporary roots for TST-44 to TST-46 | 3.27.0, 1.1.4 | paths with spaces and non-ASCII names must be generated explicitly |
| `similar` | text diff (SPK-10 decides) | 3.3.0 | |
| `i-slint-backend-testing` | UI tests without a window system, accessible-label queries | 1.19.1 | used for TST-54 to TST-56 [see SPK-1 section 5.3] |
| clippy, rustfmt | lint and format | toolchain components | `-D warnings` in the check command |
| `cargo-deny` | licences, advisories, bans, sources | 0.22.3 | section 6 |
| `cargo-llvm-cov` | coverage | 0.9.4 | optional; not in the check command |

Recommended single entry point (AMS-Q42): `cargo xtask check`, which runs in order and stops at the first failure:

1. `cargo fmt --all -- --check`
2. `cargo clippy --workspace --all-targets --locked -- -D warnings`
3. `cargo nextest run --workspace --locked` with `INSTA_UPDATE=no`
4. `cargo test --workspace --doc --locked`
5. `cargo deny --locked check` (advisories, bans, licenses, sources); `--disable-fetch` when offline
6. layering test (section 3, rule 2)
7. later: fixture verifier and secret scan over fixtures (GT-04), accessibility unit tests are part of step 3

Build equivalent is implied by steps 2 to 4. `cargo xtask check --fast` may skip step 5 for inner-loop use; the full command is the gate evidence. Exit code zero means pass.

Confidence: high for the tool choice; medium for exact step order until proof P4.

## 5. Task runner (AMS-Q43)

| Option | For | Against |
|---|---|---|
| `cargo xtask` (a workspace crate plus an alias in `.cargo/config.toml`) | needs nothing but cargo and rustc; no shell, so no PowerShell execution policy dependency; cross-platform for the later macOS target; typed, testable code; Cargo itself uses it [T13] | the official docs state it is not an officially recommended workflow [T13]; first build of `xtask` costs compile time |
| `just` 1.59.0 | readable recipe file | extra binary to install; recipes run in a shell, which on Windows means choosing PowerShell or another shell and handling quoting |
| PowerShell scripts | already present on Windows | execution policy and signing friction (named in AMS-Q43); not portable to the later macOS target; quoting hazards |
| Cargo aliases only | zero tools | no logic, no sequencing |
| CI workflow files | reproducible remote runs | the repository has no remote; they should call `cargo xtask check` once they exist |

Recommendation (AMS-Q43, runner part): `cargo xtask` as the single automation entry (`check`, `evidence`, `fixtures verify`, later `package`), with one alias `cargo xtask` and no other runner. Confidence: high.

Spike automation: each gate's evidence must be reproducible by one command; `cargo xtask evidence <gate>` should run the gate's checks and print a completion-record skeleton with `rustc -V`, `cargo -V`, the Slint version from `Cargo.lock`, the Windows build number and whether the process is elevated. This is a proposal; the record format belongs to the pack rules.

Fixtures and verifier: fixture files plus a TOML manifest per scenario, read by a Rust harness in `xtask` (and by tests), golden outputs through `insta`. Secret scanning over fixtures: a deterministic regex set owned by the repository, run in `xtask`; an external scanner may be added later. Not researched further here (GT-04 belongs to another spike).

## 6. Dependency and licence policy (AMS-Q43, policy part)

Proposed `deny.toml` structure (full text in `skeleton-and-proof.md`):

- `[graph]` target `x86_64-pc-windows-msvc`.
- `[advisories]` through the RustSec database (needs one network fetch; cached afterwards). `cargo audit` 0.23.0 is redundant with this check.
- `[licenses]` allow-list of permissive SPDX identifiers plus the Slint choice. cargo-deny expects SPDX short ids, or `LicenseRef-` custom ids [T14]; the `slint` crates carry the expression `GPL-3.0-only OR LicenseRef-Slint-Royalty-free-2.0 OR LicenseRef-Slint-Software-3.0` [T2], which passes the check if any one term is allowed. Allowing `LicenseRef-Slint-Royalty-free-2.0` records the Royalty-free choice (AMS-Q1) in a reviewed file. GNU licences are treated pedantically since cargo-deny 0.18.4, so `GPL-3.0-only` must be named exactly if the GPL path is ever chosen [T14]. Workspace crates are exempt with `[licenses.private] ignore = true` while unpublished [T14].
- `[bans]`: `multiple-versions = "warn"` (the `windows` ecosystem produces duplicates), `wildcards = "deny"`, `external-default-features = "deny"` with explicit allow entries for crates that need defaults (Slint's own defaults are chosen deliberately), `workspace-dependencies.duplicates = "deny"` and `unused = "deny"`, build scripts and executables reported (`bans.build`) [T10]. Proc-macro and build-script crates are the main review surface (Slint has both).
- `[sources]`: `unknown-registry = "deny"`, `unknown-git = "deny"`, only crates.io allowed.
- Third-party notices: `cargo-about` 0.9.3 generates the licence notice file that a distributed binary needs for MIT, Apache and similar attribution duties (used by SPK-11).
- `cargo vet` 0.10.5 (audit trail per dependency): defer; high effort for a one-person MVP. `cargo auditable` 0.7.8 embeds the dependency list in the binary: optional for the release build.

New-dependency checklist (to be adopted with the policy): licence on the allow list; MSRV not above the pinned toolchain; release within the last 24 months or a written reason (example found in this research: `single-instance` 0.3.3, last released 2021-12-16 [T2]); `unsafe` and build-script review recorded; added through `[workspace.dependencies]` only; `cargo deny check` and `cargo xtask check` pass.

Recommendation (policy): adopt cargo-deny with the structure above; cargo-about at release time; defer cargo-vet. Confidence: high for deny, medium for exact bans until proof P6 shows the real graph.

## 7. Overall recommendation

| Question | Recommendation | Confidence |
|---|---|---|
| AMS-Q3 | MSVC, exact stable pinned in `rust-toolchain.toml` (1.100.1 today), edition 2024, `rust-version = 1.95`, `Cargo.lock` committed, no vendoring, Build Tools with VC tools and Windows 11 SDK components | high (pin, MSVC), medium (no vendoring) |
| AMS-Q8 | workspace of 8 product crates plus `xtask`, layering enforced by graph, an xtask test and clippy `disallowed-*` | medium-high |
| AMS-Q42 | nextest + `cargo test --doc` + insta + proptest + tempfile/assert_fs + slint testing backend; one entry `cargo xtask check` | high |
| AMS-Q43 | `cargo xtask` runner; cargo-deny policy; cargo-about at release; fixtures as files plus TOML manifests with a Rust harness | high (runner, deny), medium (fixtures, not researched) |

## 8. Still needing a hands-on proof, and proposed gate exit evidence

Hands-on proofs (procedure in `skeleton-and-proof.md`, all `not yet run: toolchain absent`): P1 install of Build Tools and rustup; P2 toolchain file resolves the pinned version; P3 skeleton builds in release form; P4 `cargo xtask check` passes from a clean clone and fails on injected faults (a formatting error, a clippy warning, a failing test, a disallowed licence, a layering violation); P5 layering test catches a forbidden edge; P6 clippy `disallowed-*` per crate and `cargo deny check` on the real graph (including the Slint licence outcome); P7 clean-clone reproducibility; P8 timing of a cold and a warm check.

Proposed gate exit evidence:

- GT-01 (with SPK-3, SPK-1): output of `cargo xtask check` on the skeleton with `rustc -V`, `cargo -V`, Build Tools version, Slint version; a clean-exit run of the window application from the SPK-1 procedure.
- AMS-Q3, AMS-Q42 closure: committed skeleton, `rust-toolchain.toml`, `deny.toml`, and the recorded run.
- AMS-Q8 closure: the layering test failing on a deliberately added forbidden edge, then passing.
- AMS-Q43 closure: the check command and evidence command reproducing from a clean clone.

## 9. Sources (all read 2026-12-15)

| Tag | URL |
|---|---|
| T1 | https://static.rust-lang.org/dist/channel-rust-stable.toml |
| T2 | https://crates.io/api/v1/crates/<name> and /<name>/<version> for slint, cargo-nextest, cargo-deny, insta, proptest, tempfile, assert_fs, similar, cargo-about, cargo-audit, cargo-vet, cargo-auditable, cargo-llvm-cov, just, single-instance |
| T3 | https://rust-lang.github.io/rustup/overrides.html |
| T4 | https://rust-lang.github.io/rustup/installation/windows-msvc.html |
| T5 | https://raw.githubusercontent.com/slint-ui/slint/v1.19.1/docs/astro/src/content/docs/guide/platforms/desktop/windows/general.mdx |
| T6 | https://raw.githubusercontent.com/slint-ui/slint/master/docs/astro/src/content/docs/guide/backends-and-renderers/backends_and_renderers.mdx |
| T7 | https://raw.githubusercontent.com/rust-skia/rust-skia/master/README.md |
| T8 | pack: `docs/baseline/agentmindstudio/agentmindstudio.sourcecode.md` sections 1.1 and INV-9 |
| T9 | https://doc.rust-lang.org/cargo/reference/workspaces.html |
| T10 | https://embarkstudios.github.io/cargo-deny/checks/bans/cfg.html |
| T11 | https://nexte.st/ |
| T12 | https://insta.rs/docs/quickstart/ |
| T13 | https://raw.githubusercontent.com/matklad/cargo-xtask/master/README.md |
| T14 | https://embarkstudios.github.io/cargo-deny/checks/licenses/cfg.html |

Not sourced and flagged: the per-crate behaviour of `clippy.toml`, the `wrappers` behaviour on workspace members, the winget id of the Build Tools package (`Microsoft.VisualStudio.2022.BuildTools`, derived from the rustup book's note to replace "Community" with "BuildTools" [T4]), and nextest speed.
