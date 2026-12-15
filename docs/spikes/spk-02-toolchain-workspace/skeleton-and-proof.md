# SPK-2 - Proposed skeleton files and proof procedure

Status: proposal text, run as `spikes/toolchain-skeleton/` on 2026-12-15 and extended on 2026-12-16 with the fixtures verifier, `insta`, `assert_fs` and `cargo-deny` wrappers (results in `README.md` sections 10 and 13). Corrections found by the run are listed there and already applied in the skeleton; this file keeps the original proposal text where it differs. Date: 2026-12-15. Versions are those found on 2026-12-15 (see `README.md` section 1); re-check them when the skeleton is created.

## 1. Proposed repository layout

```
./
  Cargo.toml                 workspace manifest
  Cargo.lock                 committed
  rust-toolchain.toml
  deny.toml
  .cargo/config.toml
  .config/nextest.toml
  crates/
    ams-domain/  ams-view/  ams-core/  ams-adapters/
    ams-platform/  ams-store/  ams-ui/  ams-bin/
  xtask/
```

## 2. `rust-toolchain.toml`

```toml
[toolchain]
channel = "1.100.1"
components = ["rustfmt", "clippy"]
targets = ["x86_64-pc-windows-msvc"]
profile = "minimal"
```

The channel is an exact stable release (valid channel form `<major.minor.patch>` [T3]). Bump through one reviewed commit.

## 3. Workspace `Cargo.toml`

```toml
[workspace]
resolver = "3"
members = ["crates/*", "xtask"]

[workspace.package]
edition = "2024"
rust-version = "1.95"
publish = false

[workspace.lints.rust]
unsafe_code = "forbid"
missing_debug_implementations = "warn"

[workspace.lints.clippy]
all = { level = "warn", priority = -1 }
unwrap_used = "warn"
expect_used = "warn"
dbg_macro = "deny"
print_stdout = "warn"

[workspace.dependencies]
# Internal crates
ams-domain   = { path = "crates/ams-domain" }
ams-view     = { path = "crates/ams-view" }
ams-core     = { path = "crates/ams-core" }
ams-adapters = { path = "crates/ams-adapters" }
ams-platform = { path = "crates/ams-platform" }
ams-store    = { path = "crates/ams-store" }
ams-ui       = { path = "crates/ams-ui" }
# External: versions found 2026-12-15, pinned exactly at skeleton creation
slint        = "=1.19.1"
slint-build  = "=1.19.1"
windows      = "0.101"
insta        = { version = "1.49", features = ["yaml"] }
proptest     = "1.12"
tempfile     = "3.27"
assert_fs    = "1.1"
thiserror    = "2"
```

Resolver "3" is the edition-2024 default; confirm with Cargo 0.101.0 when creating the file. Members inherit with `[lints] workspace = true`, except `ams-platform`, which declares its own `[lints.rust] unsafe_code = "deny"` and allows `unsafe` only in named modules [T9]. A member crate sets `edition.workspace = true`, `rust-version.workspace = true` and `publish.workspace = true`.

## 4. `.cargo/config.toml`

```toml
[alias]
xtask = "run --package xtask --"

[target.x86_64-pc-windows-msvc]
# Slint Windows guide: avoid STATUS_STACK_OVERFLOW in debug builds [T5]
rustflags = ["-C", "link-arg=/STACK:8000000"]
```

If Skia is selected, also record (in the developer setup notes, not in this file) a `CARGO_HOME` and `CARGO_TARGET_DIR` without spaces and with short paths [T6].

## 5. Crate manifests (dependency edges only)

| Crate | `[dependencies]` (internal) | Notable external |
|---|---|---|
| ams-domain | none | thiserror |
| ams-view | none | none |
| ams-core | ams-domain, ams-view | thiserror |
| ams-adapters | ams-domain | parser crates (SPK-6) |
| ams-platform | ams-core, ams-domain | windows (feature list kept minimal), fs4 or similar |
| ams-store | ams-core, ams-domain | storage engine (SPK-4) |
| ams-ui | ams-view | slint, slint-build (build) |
| ams-bin | all of the above | none directly |
| xtask | none | cargo_metadata, a TOML reader |

Crate-level `clippy.toml` in `ams-domain`, `ams-view`, `ams-core`, `ams-adapters`:

```toml
disallowed-methods = [
  { path = "std::fs::read",           reason = "no filesystem authority outside ams-platform" },
  { path = "std::fs::write",          reason = "no filesystem authority outside ams-platform" },
  { path = "std::fs::File::open",     reason = "no filesystem authority outside ams-platform" },
  { path = "std::process::Command::new", reason = "no process authority outside ams-platform" },
  { path = "std::env::var",           reason = "no environment access outside ams-platform" },
  { path = "std::time::SystemTime::now", reason = "inject a clock through a platform interface" },
]
disallowed-types = [
  { path = "std::net::TcpStream", reason = "no network authority outside ams-platform" },
]
```

(The list is illustrative and must be extended; `std::fs` has many entry points, which is why the crate graph and the layering test are the primary controls and clippy is the second line.)

## 6. `deny.toml`

```toml
[graph]
targets = ["x86_64-pc-windows-msvc"]
all-features = false

[advisories]
version = 2
yanked = "deny"

[licenses]
version = 2
confidence-threshold = 0.9
allow = [
  "MIT", "Apache-2.0", "Apache-2.0 WITH LLVM-exception",
  "BSD-2-Clause", "BSD-3-Clause", "ISC", "Zlib", "0BSD",
  "Unicode-3.0", "CC0-1.0", "MPL-2.0", "BSL-1.0",
  # Owner choice for Slint (AMS-Q1): Royalty-free licence. The crates carry
  # "GPL-3.0-only OR LicenseRef-Slint-Royalty-free-2.0 OR LicenseRef-Slint-Software-3.0".
  "LicenseRef-Slint-Royalty-free-2.0",
]
unused-allowed-license = "warn"

[licenses.private]
ignore = true

[bans]
multiple-versions = "warn"
wildcards = "deny"
external-default-features = "deny"
workspace-default-features = "warn"
deny = [
  # add per decision, with a reason, for example crates that would give a layer
  # an authority it must not have
]

[bans.workspace-dependencies]
duplicates = "deny"
unused = "deny"
include-path-dependencies = false

[[bans.features]]
crate = "slint"
allow = ["default"]
reason = "Slint defaults chosen deliberately in SPK-1"

[sources]
unknown-registry = "deny"
unknown-git = "deny"
allow-registry = ["https://github.com/rust-lang/crates.io-index"]
```

Keys follow the cargo-deny documentation pages [T10][T14] read on 2026-12-15; the `[advisories]`, `[sources]` and `[graph]` key names are written from the same project's config conventions and must be validated by running `cargo deny check` (proof P6). Other `[[bans.features]]` entries are needed for every external crate whose defaults are used.

## 7. `.config/nextest.toml`

```toml
[profile.default]
fail-fast = true
slow-timeout = { period = "30s", terminate-after = 4 }

[profile.ci]
fail-fast = false
retries = 0
[profile.ci.junit]
path = "junit.xml"
```

Key names come from nextest's configuration conventions (home page read [T11]; the configuration page was not read) and must be validated in P4.

## 8. `xtask` check command (outline)

```
cargo xtask check [--fast]
  1 cargo fmt --all -- --check
  2 cargo clippy --workspace --all-targets --locked -- -D warnings
  3 cargo nextest run --workspace --locked          (env INSTA_UPDATE=no)
  4 cargo test --workspace --doc --locked
  5 cargo deny --locked check                       (skipped with --fast)
  6 layering test: cargo metadata -> compare resolved edges with the table in README section 3
```

Layering test rules (table of allowed internal edges): domain: none; view: none; core: domain, view; adapters: domain; platform: core, domain; store: core, domain; ui: view; bin: all. Additional rule: only `ams-platform` may depend on `windows`; only `ams-ui` and `ams-bin` on `slint`; only `ams-store` on the storage engine; no product crate except `ams-bin` and `xtask` depends on `ams-ui`.

## 9. Proof procedure

All steps ran on 2026-12-15 (see `README.md` section 10). Run in a non-elevated PowerShell. Record the machine, Windows build, and every version.

P1 - Install prerequisites (owner approves installs; changes PATH):
1. `winget install --id Microsoft.VisualStudio.2022.BuildTools --source winget --force --override "--passive --wait --add Microsoft.VisualStudio.Component.VC.Tools.x86.x64 --add Microsoft.VisualStudio.Component.Windows11SDK.22621 --addProductLang En-us"` (pattern from the rustup book [T4]; confirm the id with `winget search BuildTools`).
2. Install rustup (`rustup-init.exe` from the official Rust install page, choose "customize", default toolchain `none`, profile `minimal`).
3. Open a new shell. `rustup --version`; `cargo --version` should fail or show the proxy until a toolchain exists.

P2 - Toolchain file: create a scratch directory with the `rust-toolchain.toml` of section 2. `rustup toolchain install` (reads the file in the current directory; if the installed rustup version does not do so, run `rustup toolchain install 1.100.1 --profile minimal -c rustfmt -c clippy -t x86_64-pc-windows-msvc`). Then `rustc -V` must print 1.100.1 and `rustup show active-toolchain` must name the file as the source.

P3 - Skeleton build: create the layout of section 1 with one placeholder `lib.rs` per crate and `ams-bin` printing its version. `cargo build --release --locked` (first run without `--locked` to create `Cargo.lock`). Record time and `target\release\ams.exe` size. Pass: exit 0.

P4 - Check command: install tools once with `cargo install --locked cargo-nextest cargo-deny cargo-insta cargo-about` (or the pre-built nextest binary [T11]). Run `cargo xtask check`. Pass: exit 0. Then inject each fault and require a non-zero exit with a message naming the failing step: (a) mis-format a file; (b) add `let _x = 1;` plus an unused variable; (c) add a failing test; (d) add a dependency licensed outside the allow list; (e) add a forbidden edge such as `ams-domain` depending on `ams-platform`; (f) call `std::fs::read` inside `ams-domain`.

P5 - Layering test: run (e) of P4 alone; the error must name both crates. Remove the edge; the test passes.

P6 - Policy on the real graph: add `slint = "=1.19.1"` to `ams-ui`; run `cargo deny check licenses bans sources advisories`. Record which Slint licence term cargo-deny selects, any `LicenseRef` it cannot classify, the duplicate versions list, and every advisory. Adjust `deny.toml`, record the diff. Run `cargo about generate` with a minimal template and confirm it produces a notices file (used by SPK-11).

P7 - Reproducibility: `git clone` the committed skeleton to a new directory with a short path; run `cargo xtask check` with no other state. Pass: exit 0 with the same versions. Repeat with a path containing a space (to learn which tools fail).

P8 - Timing: record `Measure-Command { cargo xtask check }` cold (after `cargo clean`) and warm, and the same for `--fast`. These numbers decide whether the full check is acceptable as a pre-commit step.

## 10. Sources

Same tags as `README.md` section 9 (T3, T4, T5, T6, T9, T10, T11, T14), all read on 2026-12-15.
