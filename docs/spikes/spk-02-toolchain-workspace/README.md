# SPK-2 - Rust toolchain, workspace skeleton, check command, test stack, task runner, dependency policy

Status: desk research complete, the proofs P1 to P8 run on 2026-12-15 and the second pass (fixtures verifier, `insta`, `assert_fs`, exclusivity of the `windows` and `slint` edges, `cargo-deny` wrappers) on 2026-12-16 on the reference host (results in sections 10 and 13, recommendation status in section 11). Recommendations are advice.

Companion file: `skeleton-and-proof.md` holds the proposed file contents (workspace manifest, toolchain file, cargo config, `deny.toml`, nextest config, layering rules) and the exact proof procedure. The proved skeleton, with the corrections listed in section 10, is `spikes/toolchain-skeleton/`; nothing from it has been written into the repository root.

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

Hands-on proofs (procedure in `skeleton-and-proof.md`, run on 2026-12-15, results in section 10): P1 install of Build Tools and rustup; P2 toolchain file resolves the pinned version; P3 skeleton builds in release form; P4 `cargo xtask check` passes from a clean clone and fails on injected faults (a formatting error, a clippy warning, a failing test, a disallowed licence, a layering violation); P5 layering test catches a forbidden edge; P6 clippy `disallowed-*` per crate and `cargo deny check` on the real graph (including the Slint licence outcome); P7 clean-clone reproducibility; P8 timing of a cold and a warm check.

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

## 10. Proof results (2026-12-15)

Host: the reference host, Windows 11 Pro 23H2 (build 22631) x64, 8-core AMD Ryzen 7 6800H laptop CPU, integrated AMD Radeon GPU, 24 GB RAM. Other builds were running on the host during part of the run, so absolute times are upper bounds. Toolchain: rustup 1.29.3, rustc 1.100.1 and cargo 1.100.1 (`1.100.1-x86_64-pc-windows-msvc`, minimal profile with rustfmt and clippy), Visual Studio Build Tools 2022 with MSVC 14.44.35207 and Windows SDKs 10.0.22621 and 10.0.26100. Tools installed into a scratch folder with `cargo install --locked --root <scratch>` (no change to `PATH`, no change to `%CARGO_HOME%\bin`): `cargo-deny` 0.22.3, `cargo-nextest` 0.9.154, `cargo-about` 0.9.3. `cargo-insta` was not installed (no snapshot test exists in the skeleton). Crates in `Cargo.lock`: `slint` 1.19.1, `windows` 0.101.0, `insta` 1.49.0, `proptest` 1.12.0, `thiserror` 2.0.21, `cargo_metadata` 0.23.1.

The skeleton is `spikes/toolchain-skeleton/`: 8 product crates (`ams-domain`, `ams-view`, `ams-core`, `ams-adapters`, `ams-platform`, `ams-store`, `ams-ui`, and `ams-bin` with package `agentmindstudio` and binary `ams`), `xtask`, `rust-toolchain.toml`, `deny.toml`, `.cargo/config.toml`, `.config/nextest.toml`, per-crate `clippy.toml` in the four pure crates.

### Corrections to the proposal

| Item | Finding | Applied change |
|---|---|---|
| `[workspace.lints.rust] unsafe_code = "forbid"` | `ams-ui` fails to compile: the Slint-generated code contains `#[allow(unsafe_code)]`, which is an error under `forbid` (`E0453`) | `ams-ui` declares its own `[lints.rust] unsafe_code = "deny"`; `ams-platform` already declares its own table |
| Cargo 1.100 lint `unused_dependencies` | every placeholder crate that declares a dependency it does not yet use produces a warning, as do unused `[workspace.dependencies]` entries | `[workspace.lints.cargo] unused_dependencies = "allow"` in the skeleton (to be removed once crates have code); crates with their own lint table repeat it; unused `tempfile` and `assert_fs` workspace entries removed |
| `deny.toml` `external-default-features = "deny"` | 104 `default-feature-enabled` errors from the Slint dependency graph (image, resvg, zune-jpeg and others enable default features); not workable | set to `"allow"`; `[[bans.features]]` for `slint` kept |
| `deny.toml` `wildcards = "deny"` | 6 `wildcard` errors because workspace members depend on each other by path | added `allow-wildcard-paths = true` |
| `cargo install cargo-about` | installs no binary: `bin "cargo-about" requires the features: cli` | `cargo install --locked --features cli cargo-about` |
| `rustc -V` with a pinned `rust-toolchain.toml` that is not installed | rustup installs it automatically and warns that auto-install is deprecated for most commands | the procedure uses `rustup toolchain install` explicitly (P2 step) |
| `xtask` source | the first `cargo xtask check` failed at the fmt step because the new file was not formatted | `cargo fmt --all` (the failure is itself a proof that step 1 works) |

### Results

| Proof | Command | Outcome | Observed |
|---|---|---|---|
| P1 prerequisites | `rustup --version`, `cargo -V`, locate `dumpbin` and `signtool` | partial | rustup, the toolchain and the Build Tools were already present on the reference host, so the winget and rustup-init install steps were not exercised. Recorded: components found are the MSVC x64 toolset and two Windows SDKs. Unblock for the install path: a clean Windows VM |
| P2 toolchain file | `rustc -V` and `rustup show active-toolchain` in the skeleton | pass | `rustc 1.100.1 (20ddd0171 2026-11-25)`; active toolchain `1.100.1-x86_64-pc-windows-msvc (overridden by '<skeleton>/rust-toolchain.toml')`; rustup auto-installed the pinned toolchain in a few seconds with the deprecation warning |
| P3 skeleton build | `cargo build --release` | pass | first build with all Slint dependencies 291 s (after fixing the `unsafe_code` clash, 91 s); `target/release/ams.exe` 130,560 bytes; running it prints `ams 0.0.0 [ams-domain,ams-view,ams-core,ams-adapters,ams-platform,ams-store,ams-ui]` |
| P4 check command | `cargo xtask check` | pass | all six steps (fmt, clippy `-D warnings`, nextest, doc tests, `cargo deny --locked check`, layering) exit 0; first full run 446 s cold (includes compiling the whole graph for check, test and clippy); warm full run 8.8 s; warm `--fast` 4.8 s (P8) |
| P4 fault (a) formatting | an unformatted function added to `ams-core` | pass | `FAILED: step 'fmt' failed`, exit 1, 2 s |
| P4 fault (b) clippy | `Some(1u32).unwrap()` added to `ams-core` | pass | step `clippy`, `error: used unwrap() on Some value` (lint `unnecessary_literal_unwrap` under `-D warnings`), exit 1. The `unwrap_used` lint on a non-literal was not injected separately |
| P4 fault (c) test | `assert_eq!(1, 2)` test in `ams-core` | pass | step `nextest` fails with exit code 100, 48 s |
| P4 fault (d) licence | `BSD-3-Clause` and `ISC` removed from the allow list | pass (variant) | step `deny` fails with exit 4, 14 s. The proposal asked for a dependency with a disallowed licence; the allow-list removal exercises the same policy path, a real GPL dependency was not added |
| P4 fault (e) forbidden edge | `ams-adapters` made to depend on `ams-platform` | pass | step `layering` fails: `forbidden edge: ams-adapters -> ams-platform`, exit 1. The rule that only `ams-platform` may depend on `windows` and only `ams-ui` on `slint` is in the code but was not injected |
| P4 fault (f) disallowed call | `std::fs::read` in `ams-domain` | pass | step `clippy` fails: `use of a disallowed method std::fs::read` from the crate's own `clippy.toml` (per-crate `clippy.toml` works inside a workspace) |
| P5 layering | fault (e) alone, then removed | pass | error names both crates; passes again after removal |
| P6 policy on the real graph | `cargo deny --locked check` | pass after corrections | advisories ok, licenses ok, sources ok. Bans failed until the two key corrections above. Final: 0 errors, 15 `duplicate` warnings (multiple versions), 2 `license-not-encountered` warnings (`Apache-2.0 WITH LLVM-exception`, `CC0-1.0`). The Slint crates list `GPL-3.0-only`, `LicenseRef-Slint-Royalty-free-2.0` and `LicenseRef-Slint-Software-3.0`; with only `LicenseRef-Slint-Royalty-free-2.0` on the allow list the check passes, so cargo-deny accepts the `OR` expression through the Royalty-free term. Keys `[graph]`, `[advisories] version = 2`, `[licenses] version = 2`, `[licenses.private]`, `[bans.workspace-dependencies]`, `[[bans.features]]` and `[sources]` were accepted by cargo-deny 0.22.3 |
| P6 notices | `cargo about generate -c about.toml about.hbs` in `spikes/hello-window/` | pass with warnings | 192,254-byte notices file; warns that the Slint crates have no licence file cargo-about recognises and that the local package has no `license` field; the Royalty-free text is therefore copied by hand into the package (SPK-11) |
| P7 reproducibility | copy of the skeleton without `target/` into a short folder, then into a folder with spaces, `cargo xtask check` | pass | exit 0 in both, 339 s and 226 s cold. A `git clone` was not used because the skeleton is not committed at the time of the run; the copy contains the same files as a clone (30 files including `Cargo.lock`, which `--locked` requires) |
| P8 timing | `Measure-Command { cargo xtask check }` | pass | cold 226 to 446 s depending on host load; warm full 8.8 s; warm `--fast` 4.8 s; a failing step stops the run at that step (fmt 2 s, clippy 4 to 6 s, nextest 48 s) |

## 11. Recommendation status

| Question | Recommendation | Status |
|---|---|---|
| AMS-Q3 | MSVC target, exact stable pinned in `rust-toolchain.toml`, edition 2024, `rust-version = "1.95"`, `Cargo.lock` committed, no vendoring | confirmed by P2, P3, P7. Add an explicit `rustup toolchain install` step because auto-install is deprecated. Stack: the `/STACK` link argument is **unconfirmed** as a need. A true debug build (`opt-level = 0`) of the largest Slint UI (the design studio) did not overflow the default 1 MiB main-thread stack in the headless suite or the headless gallery (section 14); the winit window path was not run. Keep the 8,000,000-byte argument as cheap insurance until a window run shows the headroom. Not shown: no vendoring (not tried) |
| AMS-Q8 | eight product crates plus `xtask`, graph enforced by a layering test and clippy `disallowed-*` | confirmed by P4 (e, f) and P5, with one change: `ams-ui` cannot inherit `unsafe_code = "forbid"`; it declares `deny`. Second pass: exclusivity of the `windows` and `slint` edges **confirmed by P12** (violations injected in three crates, the check fails with the crate pair, passes after the revert), and `cargo-deny` `wrappers` **confirmed by P13b** as a second control (fails on the same injections; the `windows@0.101.0` version suffix keeps the transitive `windows` 0.62.2 out of the ban) |
| AMS-Q42 | nextest, doc tests, insta, proptest, tempfile and assert_fs, Slint testing backend, one entry `cargo xtask check` | confirmed for the entry point and the steps (P4, P7). nextest ran the proptest tests of `ams-domain`. Second pass: `insta` snapshots **confirmed by P10** and `assert_fs` **confirmed by P11**. Unconfirmed: `i-slint-backend-testing` (not used in the skeleton) |
| AMS-Q43 | `cargo xtask` runner, cargo-deny policy, cargo-about at release, fixtures as files plus TOML manifests | confirmed for the runner and for deny (with the two `deny.toml` corrections) and cargo-about (needs `--features cli`). Second pass: the fixtures verifier and the secret scan **confirmed by P9, P9b** (AMS-Q59); `cargo xtask check` now has the step `fixtures` |

## 12. Gate exit evidence

- GT-01 (with SPK-1 and SPK-3): holds for the SPK-2 half. `cargo xtask check` exits 0 on the skeleton from a clean copy at a short path and at a path with spaces (P7), with `rustc -V`, `cargo -V`, Build Tools version and Slint version recorded in section 10; the window half is in SPK-1 section 16.
- AMS-Q3 and AMS-Q42 closure: holds once the skeleton and its `rust-toolchain.toml`, `deny.toml` are committed (P2, P4).
- AMS-Q8 closure: holds for the internal-edge rule (fault (e) fails, removal passes).
- AMS-Q43 closure: holds for the runner, the policy and (from 2026-12-16) the fixtures verifier with the secret scan (P9, P9b).

## 13. Second proof pass (2026-12-16): fixtures verifier, `insta`, `assert_fs`, exclusivity of the `windows` and `slint` edges, `cargo-deny` wrappers

Host: the reference host (Windows 11 Pro 23H2 (build 22631) x64, 8-core AMD Ryzen 7 6800H laptop CPU, integrated AMD Radeon GPU, 24 GB RAM), non-elevated. Toolchain: rustc 1.100.1, cargo 1.100.1 (pinned by the skeleton's `rust-toolchain.toml`). Tools installed with `cargo install --locked --root <scratch folder>` (no change to `PATH` or `%CARGO_HOME%\bin`; the scratch `bin` folder was appended to `PATH` for the shell session only): `cargo-deny` 0.22.3, `cargo-nextest` 0.9.154, `cargo-insta` 1.49.0. New crates, all pinned with `=` in `[workspace.dependencies]`: `serde_json` 1.0.157, `toml` 1.2.3, `regex` 1.13.2, `jsonc-parser` 0.34.2, `serde_yaml_ng` 0.10.0 (xtask dependencies), `assert_fs` 1.1.4 (xtask dev-dependency); `insta` 1.49.0 was already declared. The disk of the working drive was nearly full, so this pass built with `CARGO_TARGET_DIR` on another drive (a scratch folder, deleted afterwards); the skeleton itself is unchanged by that.

| Proof | Command | Outcome | Observed |
|---|---|---|---|
| P9 fixtures verifier (AMS-Q59, GT-04) | `cargo xtask fixtures [--root <dir>]`; also step `fixtures` of `cargo xtask check` | **pass** | source `xtask/src/fixtures.rs` and `xtask/src/secrets.rs`. On the real `fixtures/` folder: `fixtures: 16 manifests, 123 cases, 155 case files, 102 parsed, 171 scanned, 0 findings`, exit 0. 19 unit tests of the verifier and the scanner build a throw-away tree with `assert_fs` and assert one finding code per condition (table below); all pass |
| P9b fault demonstration | `pwsh scripts/fixtures-fault-demo.ps1` | **pass** | on a temporary copy of `fixtures/`: clean copy exit 0; five secret-shaped lines appended to one config file give exit 1 with seven rule hits, the rules `bearer-header`, `connection-string-url`, `credential-key-value`, `long-token-run`, `private-key`, `real-user-path`, `vendor-token` reported as file, line and rule with `(value not shown)`; a second copy with a removed manifest, an unlisted case directory, an unlisted file and a file broken but still marked valid gives exit 1 with `matrix-missing`, `dir-unlisted`, `file-unlisted`, `unparseable-unmarked`. The script assembles every secret sample at run time, so the repository holds no literal secret shape |
| P10 `insta` snapshot test | `cargo insta test --accept -p ams-domain`, then `cargo nextest run` with `INSTA_UPDATE=no` | **pass** | `ams-domain` has `name_snapshot` (`insta::assert_snapshot!`), `xtask` has `report_snapshot` of a verifier report. A missing snapshot fails `cargo xtask check` at the nextest step (exit 100) until it is accepted; after editing the stored text to `ams-wrong` the test fails with a diff (`-ams-wrong`, `+ams-domain`) and the original text passes again |
| P11 `assert_fs` test | the 19 verifier tests run by nextest | **pass** | `assert_fs::TempDir` and `child(..).write_str(..)` build the fixture trees; nextest ran 22 tests in the workspace (19 in `xtask`, 3 in `ams-domain`) in 2.1 s |
| P12 exclusivity of the `windows` and `slint` edges | inject a dependency line into a crate, run `cargo xtask layering`, revert | **pass** | `ams-domain -> windows` gives `forbidden edge: ams-domain -> windows (only ["ams-platform"])` (exit 1); `ams-store -> windows` the same; `ams-core -> slint` gives `forbidden edge: ams-core -> slint (only ["ams-ui"])` (exit 1). After the revert `cargo xtask layering` prints `OK` (exit 0) and `git status` shows the three manifests unchanged |
| P13 `cargo-deny` on the skeleton graph | `cargo deny --locked check` (step of `cargo xtask check`) | **pass** | `advisories ok, bans ok, licenses ok, sources ok` for the graph of `x86_64-pc-windows-msvc` including the new xtask dependencies (`Cargo.lock` lists 609 packages); 15 `duplicate` warnings and 2 `license-not-encountered` warnings, the same counts as in the first pass; no new licence entry was needed |
| P13b `cargo-deny` wrappers | `[bans] deny` entries `windows@0.101.0` with `wrappers = ["ams-platform"]` and `slint` with `wrappers = ["ams-ui"]`; inject, `cargo deny check bans`, revert | **pass** | with the real graph `bans ok` (the `windows@0.101.0` version suffix keeps the transitive `windows` 0.62.2 out of the ban). With `ams-domain -> windows` injected: `error[banned]: crate 'windows = 0.101.0' is explicitly banned` and `warning[unmatched-wrapper]: direct parent 'ams-domain = 0.0.0' of banned crate ... was not marked as a wrapper`, `bans FAILED`; with `ams-core -> slint` the same for `slint = 1.19.1`. After the revert `bans ok`. The two entries stay in the skeleton's `deny.toml` |
| P4 repeat | `cargo xtask check` | **pass** | all steps exit 0 (fmt, clippy `-D warnings`, nextest 22 tests, doc tests, deny, fixtures, layering); warm run 10.0 s |

Verifier conditions and the test that triggers each (finding code):

| Condition | Finding code |
|---|---|
| a read-supported row (5 clients by 3 artefacts) has no manifest | `matrix-missing` |
| a case directory that no manifest lists | `dir-unlisted` |
| a manifest case without a directory, without files, or whose listed file is missing; a file in a case directory that is not listed | `case-dir-missing`, `case-no-files`, `file-missing`, `file-unlisted` |
| a missing scenario for the row (required `TST-n` set per artefact and client; `TST-7` only when the format supports comments) | `scenario-missing` |
| a case without scenario tags, an unknown tag, a duplicate case id | `case-tags-missing`, `case-tag-unknown`, `case-id-duplicate` |
| a missing or malformed expected output | `expected-missing`, `expected-field` |
| a manifest without a positive case or without a failure case | `no-positive-case`, `no-failure-case` |
| a file that does not parse (strict JSON, JSONC where comments are supported, TOML, YAML, Markdown front matter) and is not marked as a failure fixture | `unparseable-unmarked` |
| manifest fields: version, client and artefact equal to the folder, non-empty surfaces, provenance in the three categories, ISO dates, source client version | `manifest-field`, `manifest-identity`, `manifest-unreadable` |
| unknown client or artefact folders, stray files | `unknown-row`, `stray-file` |
| a secret scan hit over every file, manifests included (private key, vendor token prefixes and JWT, bearer header with a non-placeholder value, credentials in a connection string URL or `Password=` pair, a credential-named key with a non-placeholder value of 6 or more characters, a 32-character run of letters and digits, a real user path under `C:\Users\<name>`, `/home/<name>` or `/Users/<name>`) | `secret:<rule>` |

Rules fixed by the first run on the real fixtures (32 findings, no real secret among them; the fixtures were not changed, the verifier rules were): the scenario vocabulary needed the assumption ids `ASM-<n>` (10 byte-order-mark cases carry `ASM-10`); instruction fixtures are read as text and have no `malformed` parse state, so their failure fixtures are marked by a warning finding (for example `warning: invalid front matter`), and that marking also counts as the failure mark for an unparseable file; the manifest field `secret_policy` is free text that describes the policy and the key of a placeholder reference (`${AMS_FAKE_TOKEN_A:-fake-default}`) is not a credential carrier, so the key-value rule skips both. A byte-order mark is stripped before parsing, so a byte-order-mark case parses.

Limits of the verifier. The required scenario table (by artefact and client) is written from the scenario list of the pack and the SPK-7 coverage statement; a scenario added to the pack needs an edit in `required_tags`. `TST-37` to `TST-39` are accepted as tags but not required per row, `TST-11` is a property of the manifest `surfaces`, and the generated link fixtures of `TST-40` are not checked because they do not exist yet. The verifier checks that expected outputs exist and are well formed; it does not compare them with adapter output (no adapter exists yet). The secret scan is heuristic; zero hits is evidence, not proof.

Not run in this pass: the Slint testing backend (`i-slint-backend-testing`) and the debug Slint window with the `/STACK` argument. The testing backend and the debug stack were run in the third pass (section 14); the skeleton itself still does not use the testing backend.

## 14. Debug stack check of the largest Slint UI, without a window (2026-12-16)

Concern (Slint Windows guide, [T5]): a debug build of a large Slint UI can fail with `STATUS_STACK_OVERFLOW` on the 1 MiB default stack of the main thread. Question: does the largest UI of the spikes, built in debug, overflow when its headless test suite and its headless gallery rendering run, with the default stack and with larger `/STACK` values, and how much stack is needed?

Host: the reference host, non-elevated. Toolchain: rustc 1.100.1, cargo 1.100.1, Slint 1.19.1 (`i-slint-backend-testing` 1.19.1 with the software renderer). No window was created and no input was sent: the proofs use the testing backend, `take_snapshot`-style rendering into a buffer, and the `AMS_GALLERY_SHOT` path of the gallery host.

Build: the design studio of `spikes/design-studio` (Slint sources `ui/*.slint`, 190,635 bytes; 11 screens, 7 states, 3 colour sets, 4 sheets). Its own `dev` profile uses `opt-level = 1` for the crate and 2 for dependencies, which hides deep frames; the check overrides it for every crate: `cargo test --locked --no-run --config "profile.dev.opt-level=0" --config 'profile.dev.package."*".opt-level=0'` (debug information stays off as in the crate's profile; it does not change frame sizes). Full build 225 s, gallery host executable 44.5 MB, target folder about 3 GB (deleted afterwards). The build used the working tree of the design studio as it was on 2026-12-16 (its UI and two test files had uncommitted edits at that time). Default main-thread stack of the executables: `SizeOfStackReserve` 0x100000 = 1,048,576 bytes (`dumpbin /headers`).

Method for the main thread: the gallery host renders one screen headless on the main thread and exits. `scripts/stack-check.ps1` copies the executable, sets the stack with `editbin /STACK:<bytes>` (the same PE header field as the `/STACK` linker argument, so one build serves every size) and runs 252 renders (3 colour sets x (11 routes x 7 states + 4 apply phases + 3 other sheets)). An overflow ends the process with exit code `0xC00000FD`. Control: a recursive program built at `opt-level = 0` overflows at 600 KB of frames with `/STACK` 256 KiB and 128 KiB, and passes with 512 KiB and 1,024 KiB, so the method does detect an overflow. The same control showed that Windows gives a main thread at least about 235 KiB of usable stack even when the header asks for 8 KiB to 256 KiB (196 frames of 1.2 KB reached for every value from 8 to 256 KiB; 421 at 512 KiB; 870 at 1,024 KiB; 6,872 at 7,813 KiB), so the main-thread numbers below cannot show a need below that floor.

| Proof | Command | Outcome | Observed |
|---|---|---|---|
| ST1 headless gallery, main thread, default 1,024 KiB | `stack-check.ps1 -Exe <debug host> -StackKiB 1024 -Set all` | **pass** | 252 of 252 renders exit 0, 0 stack overflows, 154 s (0.6 s per render) |
| ST2 same, `/STACK` about 8,000,000 bytes (7,813 KiB) | `-StackKiB 7813` | **pass** | 252 of 252, 0 overflows. The PE header field read back as 0x7A1200 = 8,000,000 for `/STACK:8000000` |
| ST3 same, smaller values | `-StackKiB 512`, `256`, `128` (all 252 renders); `96`, `64`, `48`, `32`, `24`, `16`, `8` (the 54 renders with state `ready` and the sheets) | **pass** | 0 overflows at every value; values below 256 KiB are raised by Windows to the floor of about 235 KiB (see the control), so the gallery needs at most that much on the main thread |
| ST4 headless test suite, default | `cargo test --locked --no-fail-fast` with the same `--config` overrides, and the 9 fast test executables with `--test-threads=1` and `4` | **partial** | 26 of 27 tests of the 9 fast files pass, 0 overflows. One fails: `size_tokens_scale_with_text_size` (`tests/layout.rs:90`, `unwrap` on a missing element while that file and the UI were being edited; a layout assertion, not a stack failure). The two 5,000-line performance tests fail their time budgets in a build without optimisation (`D2` p95 scroll plus render 190.4 ms, `P3` p95 layout 88.7 ms and p95 with render 288.0 ms against a 100 ms budget); their other 7 tests pass. A full default run takes 380 s |
| ST5 test-thread stack needed | `RUST_MIN_STACK=<bytes>` on the 9 fast test executables, `--test-threads=1` | **pass** (measurement) | the libtest harness runs every test on a spawned thread even with one test thread (the variable changes the outcome), so `/STACK` does not apply to tests. 26 passing tests still pass at 1,048,576, 524,288, 262,144, 229,376, 196,608, 163,840, 147,456, 139,264 and 135,168 bytes. At 131,072 bytes (128 KiB) and at 65,536 bytes 7 of the 9 executables die with `0xC00000FD`. So the suite needs between 128 KiB and 132 KiB, against the 2 MiB default of a test thread |

Reading. In a debug build of the design studio (the largest UI) on the testing backend, nothing comes near the 1 MiB default: the main thread needs at most about 235 KiB for any of the 252 screens, and the deepest test path needs about 130 KiB. The recommendation of the Slint guide is therefore not needed for these headless runs. Not shown: the interactive window (winit event loop, FemtoVG renderer, accessibility tree on a live window, window-system callbacks), which is where the guide reports the overflow; it needs a visible window and was not run. Proposed decision: keep `-C link-arg=/STACK:8000000` in the debug rustflags of `.cargo/config.toml` as cheap insurance (it reserves address space only) and revisit after a window run.

Gate GT-01, stack part: holds for the headless path, open for the window path.


## 15. Full `cargo xtask check` with `cargo-deny` (2026-12-16)

Host: the reference host, non-elevated. Toolchain: rustc 1.100.1, cargo 1.100.1 (pinned by `rust-toolchain.toml`). Tools installed with `cargo install --locked --root <scratch folder under %TEMP%>`: `cargo-deny` 0.22.3 (109.8 s to build and install) and `cargo-nextest` 0.9.154 (110.7 s; the check's nextest step needs it and it was not installed on this host). The scratch `bin` folder was put on `PATH` for the shell only. `CARGO_TARGET_DIR` pointed to a scratch folder on the system drive (the working drive has under 5 GB free), so the run is a cold build. The skeleton was not edited (`git status` of `spikes/toolchain-skeleton/` is empty). The scratch tool root and both target folders were deleted afterwards.

Command: `cargo xtask check` (no `--fast`), in `spikes/toolchain-skeleton/`. Outcome: **pass**, exit 0, 192.1 s wall clock, cold.

| Step | Time (cold) | Result |
|---|---|---|
| build of `xtask` | 8.1 s | ok |
| `fmt`: `cargo fmt --all -- --check` | 0.2 s | ok |
| `clippy`: `--workspace --all-targets --locked -- -D warnings` | 51.1 s | ok, no warnings |
| `nextest`: `cargo nextest run --workspace --locked` (`INSTA_UPDATE=no`) | 60.1 s (57.2 s build, 1.8 s tests) | 22 of 22 pass |
| `doctest`: `cargo test --workspace --doc --locked` | 25.8 s | ok, 0 doc tests in 7 targets |
| `skills-runner`: `cargo test --release --locked` (contract, gate, update tests) | 41.8 s | ok: 14 + 14 + 4 + 23 + 8 + 5 = 68 tests pass |
| `deny`: `cargo deny --locked check` | 2.0 s | `advisories ok, bans ok, licenses ok, sources ok`; 15 `duplicate` and 2 `license-not-encountered` warnings (17 `warning[` lines), same counts as section 13 |
| `fixtures` | 2.2 s | `16 manifests, 123 cases, 155 case files, 102 parsed, 171 scanned, 0 findings` |
| `layering` | 0.6 s | `OK` |

Nothing failed, so there is no fix to record. Reading: the cold full check takes about 3.2 minutes on the reference host, dominated by compiling (clippy 51 s, nextest build 57 s, doc tests 26 s, release build of the skills runner 31 s); the warm run in section 13 took 10.0 s. `cargo-nextest` is a prerequisite of the check besides `cargo-deny`; a contributor guide should list both, with versions.

Gate GT-08 (check command) evidence: the full command, including `cargo-deny` and `cargo-nextest` at pinned versions, passes from a cold build in 192 s with all eight steps green. This holds.
