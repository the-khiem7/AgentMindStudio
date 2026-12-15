# SPK-5 - Adapter and capability contract in Rust

Status: desk research, written 2026-12-15. Nothing in this spike was compiled or run: the reference host had no Rust toolchain at research time and no MSVC Build Tools (`not yet run: toolchain absent`). The sketch is in `spikes/adapter-contract/`. Companion document: `spk-05-error-model-and-ui-boundary.md` (AMS-Q7, AMS-Q14). This document recommends; the product owner decides.

## 1. Questions answered

| Question | Subject | Where answered |
|---|---|---|
| AMS-Q10 | Adapter contract in Rust and its versioning | sections 3, 4, 8 |
| AMS-Q11 | Enforcing adapter purity | section 6 |
| AMS-Q12 | How adapters are delivered | section 7 |
| AMS-Q13 | Where capability data lives and how validity is enforced | section 5 |
| AMS-Q7, AMS-Q14 | UI to service boundary, error model | companion document |

The proof target is TST-50 and gate GT-02: two structurally different adapters through one registry with no per-client conditionals, deterministic output, a validator that rejects invalid write rows, instruction rows that cannot declare write, and secret-free serialized errors.

## 2. What the pack already fixes

These are inputs, not options (AMS-D11, INV-7 to INV-10, INV-12, INV-13, INV-36):

- Core owns effects. Adapters are pure transformers: they receive immutable observations and bytes and return candidate bytes and verification results.
- Capabilities are rows per (surface, artifact, scope, schema evidence, version evidence). A missing row means unknown. A write row needs a verified client range, verified schema confidence, at least one explicit operation and proven unknown-field and credential-binding preservation. Instruction rows can never declare a write.
- The contract is versioned: minor additive, major breaking, and the registry rejects unsupported versions.
- Adding a client is adding an adapter and data, not editing core. Shared sources keep their consuming surfaces.

## 3. Recommended contract shape

Three narrow traits, one data descriptor, one entry struct. Source: `crates/ams-adapter-api/src/lib.rs`.

| Piece | Kind | Role |
|---|---|---|
| `AdapterDescriptor` | data (embedded TOML) | id, contract version, surfaces, sources (path template, format, consumers, scope), capability rows |
| `Reader` | trait | `read(&ObservationSet) -> ReadOutput`: parse, validate, normalize. Optional `read_followup` for sources only nameable after reading |
| `Planner` | trait | `plan(&PlanRequest) -> PlanOutput`: declarative edits, preconditions (observed hashes), compatibility, loss notes |
| `Applier` | trait | `apply(&PlanOutput, &ObservationSet) -> Candidate` renders candidate bytes plus a byte envelope; `verify(...)` is the post-write re-read check |
| `AdapterEntry` | struct | `descriptor` plus `Option<Box<dyn Reader / Planner / Applier>>` |

Why three traits and not one:

- A row that is read-only needs no planner or applier. With one trait, a read-only adapter would implement write methods that return errors, and the compiler could not tell a write-capable adapter from a read-only one. With optional parts, "has a planner and an applier" is a checked fact that the validator ties to the row (rule V13).
- It matches the pack's vocabulary: read, plan and render-and-verify are separate steps of the mutation pipeline (introduction section 3.1, "Adapter").
- Rejected: one trait per client (AMS-D11 lists it as rejected), and adapter-wide read/write booleans (rejected in AMS-D11).

"Apply" in this contract never touches a disk. It renders bytes; the transaction service snapshots, rechecks the fingerprint, replaces atomically and audits. That is why `Applier::apply` returns a `Candidate` carrying an `envelope` of byte ranges of the original file it may change. Core diffs original against candidate and rejects any change outside the envelope. That check is independent of the editing library (see SPK-6, section 5), so a library bug cannot widen a write silently.

Inputs are bytes, not a filesystem handle. The brief suggests a read-only handle as one way to keep adapters off `std::fs`. This spike recommends the stronger form: no handle at all.

| Option | Purity | Cost |
|---|---|---|
| A. Bytes in (recommended). Core discovers, reads under INV-23 to INV-25, hashes, and passes `ObservationSet`. | Strongest: no read primitive exists in the adapter, output is a pure function of the input, tests need no fake filesystem | A source the adapter can only name after parsing needs a second phase (`read_followup`, depth capped by core) |
| B. Injected read-only handle (`trait ReadFs { list, read_bounded, stat }`) | Weaker: the adapter chooses what to read, so output depends on call order and on a changing disk | Simple for directory trees such as skill roots |
| C. Both | Medium | Two ways to do one thing |

Option A matches the pack's own wording ("receive immutable observations and bytes", sourcecode section 1.1) and keeps TST-48 provable: an adapter that cannot read cannot violate read-only mode. Option B stays the fallback if the Kilo `instructions` globs or skill directories make the two-phase read clumsy; that is proof P5-3 below. Confidence: medium-high.

## 4. Sync versus async, dyn versus generics

### 4.1 Sync

Adapters do CPU work on bytes already in memory. Async adds nothing here and costs:

- `async fn` in a trait is not dyn-compatible. The Rust Reference lists "Not be an `async fn`" among the conditions a dispatchable method must meet (https://doc.rust-lang.org/reference/items/traits.html, read 2026-12-15). A registry of heterogeneous adapters needs dyn dispatch (section 4.2), so an async trait would force boxed futures or an enum.
- Cancellation granularity comes from the caller. The service checks a cancel token between sources; a single parse is bounded by the read ceiling (INV-25, AMS-Q57, 16 MiB working figure), so one call is short.
- Slint's event loop must stay free (Slint docs: "perform the minimum amount of work in the main thread", https://docs.slint.dev/latest/docs/rust/slint/, read 2026-12-15). Adapter calls run on the service thread, never on the UI thread.

Recommendation: synchronous traits, called from the service thread or its workers. Confidence: high. The async runtime question (AMS-Q5, SPK-3) stays independent of the contract.

### 4.2 Dyn at the registry, generics inside crates

| Option | Registry | Adapter crates | Verdict |
|---|---|---|---|
| One trait with associated types (`Adapter { type Doc; type Edit; }`) | Not dyn-compatible in practice; the registry needs an enum over all adapters or a generic parameter per client | Rich, typed | Rejected: pushes client names into core (INV-10) |
| Narrow dyn-compatible traits over shared owned types (recommended) | `Vec<AdapterEntry>` of trait objects | Free to use generics internally | Chosen |
| Enum descriptors plus plain functions | `fn` pointers in a table | Same | Equivalent; traits give `&self` state (parsed options, token defs) and clearer test doubles |

Dyn dispatch costs one vtable call per read, plan or apply. A scan makes tens of calls, so the cost is irrelevant next to IO. The sketch asserts dyn compatibility at compile time with a no-op function that takes `&dyn Reader`, `&dyn Planner`, `&dyn Applier` (`lib.rs`, last lines), so adding a generic method or an `async fn` breaks the build, not a runtime registry.

The shared types (`McpArtifact`, `PlanOutput`, `Candidate`) are owned and `Send + Sync`. Client-only fields are not modelled as types: the normalized artifact lists their names (`unknown_fields`) and they stay in the source bytes, because the editing engines (SPK-6) never modify what they do not touch.

## 5. Capability data (AMS-Q13)

### 5.1 Options

| Option | Reviewable as data | Readable by the fixture verifier (GT-04) | Startup cost | Compile-time safety |
|---|---|---|---|---|
| Static Rust tables checked by tests | Medium (Rust syntax) | No, needs a Rust build or a codegen step | None | Types only |
| serde structs loaded from embedded TOML, validated at startup and in CI (recommended) | High | Yes: the verifier can parse the same file | One parse of a few KB | `deny_unknown_fields`, enums for every closed set |
| Builder with type-state | Low | No | None | Highest, but rows are data, not control flow |
| Build-time generation (`build.rs`) | Medium | Yes, from the source TOML | Build step | High, extra moving part |

The GT-04 verifier "cross-checks that every read-supported row of the surface matrix has a manifest" (sourcecode section 5.1). A verifier that reads the same TOML the product embeds cannot drift from it. This is the deciding point. Recommendation: embedded TOML per adapter (`descriptor.toml` in the sketch), `#[serde(deny_unknown_fields)]`, validated by `ams_registry::validate` at startup and in a CI test. Build-time generation can be added later without changing the file format. Confidence: medium-high.

### 5.2 Missing row means unknown

`Registry::lookup` returns `Lookup::Known(&row)` or `Lookup::Unknown`. There is no `bool`, and no `Option` that a caller can `unwrap_or(false)` into "unsupported". Callers must match both cases, and the UI maps `Unknown` to the "unknown" status of the vocabulary (AMS-D20).

### 5.3 INV-7 and INV-8 as machine-checked rules

`ams_registry::validate` returns rule ids (`Rule` enum), not prose, so tests assert on them and findings carry no free text.

| Rule | Check | Source |
|---|---|---|
| V01 | a `write` table lists at least one operation other than restore | INV-7 |
| V02 | `verified_client_range` is present | INV-7 |
| V03 | `schema_confidence == verified` | INV-7 |
| V04 | `preservation.unknown_fields` proven | INV-7, INV-6 |
| V05 | `preservation.credential_bindings` proven | INV-7, AMS-D6 |
| V06 | a JSONC or TOML source requires `preservation.comments` | TST-7 |
| V07 | `maturity = supported` requires non-empty `proof_tests` (round trip and restore) | AMS-D20, INV-7 |
| V08 | an `instruction` row with any `write` table is rejected | INV-8 |
| V09 to V11 | surface, source and consumer ids exist in the descriptor | INV-12 |
| V12 | no duplicate (surface, artifact, scope) key | AMS-D11 |
| V13 | a write row needs both a planner and an applier | contract |
| V14 | a readable row needs a reader | contract |
| V15 | a `read_only` row has no `write` table | AMS-D20 |
| V16 | any write row has maturity at least `verified` | INV-7 |
| V17 | adapter contract version accepted by the host | AMS-D11 |

No rule consults filesystem permissions; the row has no field for them (INV-7: "Never infer writability from filesystem permissions").

Open point for the owner: V06 makes comment preservation a hard write requirement for TOML and JSONC. That follows business rule 7 ("especially JSONC and TOML") and TST-7, and is recorded as a recommendation, not a decision.

### 5.4 Versioning

`ContractVersion { major, minor }`. The host accepts an adapter when `adapter.major == host.major && adapter.minor <= host.minor` (`ContractVersion::accepts`). With compiled-in adapters the compiler already rejects most breaking changes; the check matters for the descriptor file and for any future non-compiled delivery. The version constant lives in `ams-adapter-api`; changing a public signature in that crate is a major bump by definition, which a `cargo semver-checks` run could enforce in CI (not evaluated in this spike).

## 6. Enforcing purity (AMS-Q11)

### 6.1 Options compared

| Layer | What it stops | What it cannot stop |
|---|---|---|
| Crate dependency allowlist (direct dependencies) | An adapter depending on an OS, process, filesystem or network crate | `std::fs`, `std::env`, `std::process`: they are in `std` |
| Dependency-closure check (`xtask purity`, from `cargo metadata`) | A parser that pulls an OS crate in transitively | Anything inside `std` |
| `cargo-deny` bans with `wrappers` | Same as allowlist, expressed as policy: only the platform crate may depend on `windows`, `cap-std`, `tempfile`, `dirs` | `std` |
| clippy `disallowed-methods`, `disallowed-types`, `disallowed-macros` | Calls to `std::fs::*`, `Path::exists`, `std::env::var`, `Command::new`, `SystemTime::now`, `HashMap` | Calls through a crate that is already allowed (covered by the closure check) |
| `#![forbid(unsafe_code)]` and workspace lint `unsafe_code = "forbid"` | Raw syscalls, FFI | n/a |
| Determinism tests (call twice, compare bytes) | Hidden state, ordering, clocks | A side effect with no visible output |
| Sandboxed host (WASM component, separate process) | Everything, by construction | Costs: toolchain, ABI, startup, debugging |

No single layer is enough. The allowlist covers crates and clippy covers `std`; together they close the gap.

Facts used:

- Clippy reads `disallowed-methods`, `disallowed-types` and `disallowed-macros` from `clippy.toml`, each entry a fully qualified path with an optional `reason` (https://doc.rust-lang.org/clippy/lint_configuration.html, read 2026-12-15).
- Clippy searches `CARGO_MANIFEST_DIR` first, then walks up (https://doc.rust-lang.org/clippy/configuration.html, read 2026-12-15). So each adapter crate carries its own `clippy.toml` and the platform crate carries none; a workspace-root file would apply to every crate and break the platform crate. `xtask` should assert that the copies are identical.
- `cargo-deny` `deny` entries accept `wrappers`, which lets named crates depend directly on the banned crate and denies all others (https://embarkstudios.github.io/cargo-deny/checks/bans/cfg.html, read 2026-12-15). That expresses "only `ams-platform` may use `windows`".
- The configuration file of Clippy is documented as unstable and possibly deprecated in the future (same page). A change there would need a replacement; the closure check and the tests do not depend on it.

### 6.2 Recommendation

Use all of these, in this order of strength:

1. Crate boundary: adapter crates list only `ams-adapter-api`, serde, serde_json, toml_edit, jsonc-parser (and later a YAML crate) and thiserror as direct dependencies; `xtask purity` fails on anything else and on a capability-bearing crate anywhere in the normal-dependency closure for `x86_64-pc-windows-msvc`.
2. `cargo-deny` `bans` with `wrappers` for the same crates, so the rule is also visible as policy.
3. Per-crate `clippy.toml` with the entries in `spikes/adapter-contract/crates/*/clippy.toml`, run with `-D warnings`.
4. Inputs as owned immutable structs, `BTreeMap` and `IndexMap` only, no clocks, no environment: path tokens resolve against an injected `EnvSnapshot` (`tokens.rs`, SPK-6 part B).
5. Deterministic-output test per adapter: `read` twice, compare structurally; `apply` twice, compare bytes.

The sandboxed host (WASM) is not needed for MVP; it is the upgrade path if user-supplied adapters ever arrive (AMS-Q12 says they are not in MVP).

Residual risks:

- A transitive dependency can legitimately pull an OS crate for unrelated reasons (some crates depend on `getrandom` or `libc` on certain targets). The first real build may need the forbidden list tuned. Marked as proof P5-2.
- `disallowed_methods` matches resolved paths; a method called through a trait object or a re-export is matched by its defining path, which is the intent, but macro-generated calls inside dependencies are not checked. Dependencies are covered by the closure check, not by clippy.
- A deliberately malicious adapter author could use `include_bytes!` at compile time. Out of scope: adapters are first-party and compiled in.

Confidence: high that the layered approach works; medium on the exact forbidden-crate list until a build exists.

## 7. How adapters are delivered (AMS-Q12)

| Option | INV-10 (no client edits in core) | Data-driven rules | Cost | Verdict |
|---|---|---|---|---|
| Compiled-in crates, registry built from `register()` functions (recommended) | Yes, if only the aggregation crate names them | Descriptor TOML embedded in each crate | None | MVP |
| Cargo feature per client | Yes | Same | Feature matrix doubles CI; MVP ships all five surfaces anyway | Later, if a build must exclude clients |
| Dynamic libraries | Yes | Same | Rust has no stable ABI across compiler versions; a `cdylib` needs a C ABI and loses the trait contract | Rejected for MVP |
| WASM components | Yes | Same | Runtime dependency, host-call design, debugging cost; strongest sandbox | Revisit with user-supplied adapters |
| Data-only descriptors with Rust only for parsing | Partial | Highest | Compatibility rules (for example conversion tables) would live in data | Adopt for capability rows now; extend to conversion rules when SPK-7 shows what varies |
| User-supplied adapters | n/a | n/a | Not in MVP (stated in AMS-Q12 options) | Out |

Recommendation: compiled in, one crate per harness (not per surface: one adapter per harness exposes several surfaces, matching AMS-D2 and the shared-source rule), registered through `fn register() -> AdapterEntry`. Only an aggregation crate lists them; `ams-registry` and every service take `&Registry`. A test builds a registry from a stub adapter defined inside the test and runs the same suite, proving core has no client knowledge. The statement about the missing stable Rust ABI is general Rust knowledge and was not re-verified against a source in this spike. Confidence: high.

## 8. Proof: two structurally different adapters (TST-50)

The pack's TST-50 names the pair: a shared TOML source with three consumer surfaces, and a shared JSONC source with three. The sketch implements exactly that pair.

| Dimension | Adapter A: Codex (`ams-adapter-codex`) | Adapter B: Kilo (`ams-adapter-kilo`) |
|---|---|---|
| Format | TOML | JSONC (comments, trailing commas) |
| Source | `$CODEX_HOME/config.toml` | `$HOME/.config/kilo/kilo.jsonc` (a `.json` twin is an ambiguity, TST-39) |
| Consumers | desktop, CLI, IDE extension | CLI, VS Code, JetBrains |
| Server container | one table per server, `mcp_servers.<name>` | one `mcp` object with a `type` discriminator |
| Local command | `command` plus separate `args` | one command array |
| Credential shape | `env` table keys | `environment` map keys and `headers` keys |
| Edit engine | `toml_edit::DocumentMut` | `jsonc_parser::cst::CstRootNode` |
| Extra row family | none in the sketch | instruction rows, read only, no `write` table (INV-8) |
| Code shared with the other | `ams-adapter-api` types only | `ams-adapter-api` types only |

Both expose `register()`; neither is referenced by `ams-registry`. A third adapter from a different family would strengthen the proof at low cost: Kiro (plain JSON, `settings/mcp.json`, no comments, plus Markdown steering with optional front matter) or Copilot in VS Code (`servers` plus `inputs`, `${input:...}` placeholders). It is not required by TST-50.

Field names in the sketch come from the pack's client section and are illustrative until SPK-7 probes the installed clients. The jsonc-parser accessor names that are not in the docs read today are marked as guesses in the sketch header.

Findings from writing the sketch that affect the design:

1. `jsonc_parser::ParseOptions` defaults to accepting JSON5 extras: single-quoted strings, hexadecimal numbers, missing commas, unary plus, non-finite numbers (all `true` by default; https://docs.rs/jsonc-parser/latest/jsonc_parser/struct.ParseOptions.html, read 2026-12-15). A file that Kilo or VS Code rejects would then look valid to AMS. The adapter builds `strict_jsonc()` with only comments and trailing commas on. Whether the real clients accept trailing commas is unknown and goes to SPK-7.
2. Parser errors must not be formatted. `toml_edit::TomlError`'s Display prints a source excerpt with a caret (https://docs.rs/toml_edit/latest/toml_edit/struct.TomlError.html, read 2026-12-15), and serde's error construction passes the offending value through `Unexpected::Str(&str)` (https://docs.rs/serde/latest/serde/de/enum.Unexpected.html, read 2026-12-15), so a type error can carry a config value into a message. Adapters use only spans and a closed `kind` (see the companion document, section 2).
3. `CstRootNode` must stay alive while any descendant is used; the docs warn that dropping it can panic (https://docs.rs/jsonc-parser/latest/jsonc_parser/cst/struct.CstRootNode.html, read 2026-12-15). The adapter keeps the root in scope for the whole function. This is the kind of detail that makes "total, never panics" (the `Reader` contract) a tested property, not an assumption.
4. A BOM must be split before parsing and put back after writing (both adapters do; rules in SPK-6).

## 9. Proofs to run when a toolchain exists

All marked `not yet run: toolchain absent`. Each needs: Rust stable pinned by SPK-2 (Slint 1.19.1 declares MSRV 1.95 on crates.io, read 2026-12-15, so the pin must be at least that if the same workspace builds the UI), MSVC Build Tools, a clean checkout.

| Id | Procedure | Expected result |
|---|---|---|
| P5-1 | `cd spikes/adapter-contract; cargo check --workspace --all-targets` then fix guessed API names (jsonc-parser literal accessors, thiserror format arguments) | exit 0; list of corrections recorded in the spike |
| P5-2 | `cargo run -p xtask -- purity` and `cargo deny check bans` | both pass; if the closure check flags a legitimate transitive crate, record it and tune the list |
| P5-2a | Negative: add `std::fs::read_to_string("x")` to `ams-adapter-codex/src/lib.rs`, run `cargo clippy -p ams-adapter-codex -- -D warnings` | fails with `disallowed_methods`; revert |
| P5-2b | Negative: add `tokio = "1"` to `ams-adapter-kilo/Cargo.toml` | `xtask purity` and `cargo deny` both fail; revert |
| P5-2c | Negative: add `use std::collections::HashMap;` in an adapter | `disallowed_types` failure; revert |
| P5-3 | Write the Kilo `instructions` glob case through `read_followup` and a skill-directory case (SKILL.md plus siblings) through bytes-in only; decide whether option A holds | both expressible without a handle, or a recorded reason to adopt option B |
| P5-4 | Implement the nine tests listed at the end of `ams-registry/src/lib.rs` | all pass; test 3 to 6 fail when the corresponding rule is removed (mutation check) |
| P5-5 | Determinism: for each adapter, `read` the same fixture 1000 times in a loop, assert equal; run under `cargo test --release` | no difference |
| P5-6 | Third-adapter smoke: stub a plain-JSON adapter (Kiro shape) with no edits to `ams-registry` | registry accepts it unchanged; `git diff --stat` touches no core crate |
| P5-7 | `cargo semver-checks` evaluation on `ams-adapter-api` (optional) | tool runs on the crate or the idea is dropped |

## 10. Recommendation summary

| Question | Recommendation | Confidence |
|---|---|---|
| AMS-Q10 | Three narrow dyn-compatible synchronous traits (`Reader`, `Planner`, `Applier`) plus an embedded-TOML descriptor, bytes in and candidate bytes out, contract version constant with `major` equal and `minor` not newer | high on shape, medium-high on bytes-in (P5-3) |
| AMS-Q11 | Layered: direct-dependency allowlist, closure check, `cargo-deny` wrappers, per-crate clippy disallowed lists, `forbid(unsafe_code)`, determinism tests; no handle at all | high on the layering, medium on the exact forbidden list |
| AMS-Q12 | Compiled-in crates (one per harness) registered through `register()`; descriptors embedded; dynamic libraries rejected; WASM kept as upgrade path | high |
| AMS-Q13 | Embedded TOML parsed into serde structs, `deny_unknown_fields`, validated at startup and in CI by rules V01 to V17; missing row is `Lookup::Unknown` | medium-high |

## 11. Proposed gate exit evidence (GT-02)

1. P5-1 to P5-6 results recorded with toolchain version, date and commit.
2. TST-50 run: Codex and Kilo adapters through one `Registry` built from `register()` functions; `git grep -n -i -E "codex|kilo" crates/ams-registry crates/ams-service-api crates/ams-viewmodel` returns nothing.
3. Validator tests for V02, V06, V07, V08 fail when the rule is deleted.
4. Error serialization test with a sentinel secret passes (companion document, section 5).
5. The product owner approves the trait set and the contract version rule (roadmap Phase 0 exit: "The adapter interface and compatibility states are approved").

## 12. Sources (all read 2026-12-15)

- Rust Reference, traits and dyn compatibility: https://doc.rust-lang.org/reference/items/traits.html
- Clippy lint configuration (`disallowed-methods`, `disallowed-types`, `disallowed-macros`): https://doc.rust-lang.org/clippy/lint_configuration.html
- Clippy configuration file lookup: https://doc.rust-lang.org/clippy/configuration.html
- cargo-deny bans configuration (`wrappers`): https://embarkstudios.github.io/cargo-deny/checks/bans/cfg.html
- Slint Rust API, threading and event loop: https://docs.slint.dev/latest/docs/rust/slint/ and https://docs.rs/slint/latest/slint/struct.Weak.html
- jsonc-parser CST and `ParseOptions`: https://docs.rs/jsonc-parser/latest/jsonc_parser/cst/index.html, https://docs.rs/jsonc-parser/latest/jsonc_parser/struct.ParseOptions.html
- toml_edit `TomlError`: https://docs.rs/toml_edit/latest/toml_edit/struct.TomlError.html
- serde `Unexpected`: https://docs.rs/serde/latest/serde/de/enum.Unexpected.html
- Crate versions, licences and MSRV from the crates.io API on 2026-12-15: toml_edit 0.25.21, jsonc-parser 0.34.2, serde_json 1.0.157, serde 1.0.230, thiserror 2.0.21, anyhow 1.0.105, cargo_metadata 0.23.1, slint 1.19.1 (MSRV 1.95), cargo-deny 0.22.3 (MSRV 1.95).
