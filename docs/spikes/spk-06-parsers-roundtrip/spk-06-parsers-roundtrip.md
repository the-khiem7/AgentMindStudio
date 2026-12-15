# SPK-6 - Parsers and format-preserving writers

Status: desk research, written 2026-12-15. Nothing was compiled or run: the reference host had no Rust toolchain at research time (`not yet run: toolchain absent`). Companion documents: `spk-06-fingerprint-and-path-tokens.md` (AMS-Q20, AMS-Q22) and `spk-06-proof-procedure.md` (exact procedures). This document recommends; the product owner decides.

## 1. Question answered

AMS-Q21: which parsers and which format-preserving writers for JSON, JSONC, TOML, YAML front matter and Markdown, so that a user's formatting and comments survive a write (INV-6, business rules 5 and 7, TST-7, TST-41, ASM-3). The pack's warning is the frame: "A valid parse is not a safe write, and a byte-order mark before front matter must be handled."

Where each format appears in the five surfaces (introduction, section 5):

| Format | Where | Write in MVP |
|---|---|---|
| JSON (no comments) | Kiro `settings/mcp.json`, Copilot CLI `mcp-config.json` | yes, MCP |
| JSONC | Kilo `kilo.jsonc` (MCP, and the `instructions` array), Copilot in VS Code `mcp.json` | yes, MCP |
| TOML | Codex `config.toml` | yes, MCP |
| Markdown with YAML front matter | skills (`SKILL.md`), Kiro steering, Copilot instructions | skills copy; instructions read-only (AMS-D15, INV-8) |
| Markdown | instruction bodies, skill bodies, previews | no writes |

## 2. Governing rule: edit by patching, verify by diff

Whole-file deserialize-and-resave is banned ("no whole-file deserialize-and-resave to change one unrelated field without a proven preservation strategy", sourcecode section 1.5). The strategy this spike recommends is the same for every format:

1. Parse with a format-preserving engine that keeps every byte it does not touch (CST, `toml_edit`, or span-based text splicing).
2. Make the change through the engine, never by building the whole text.
3. Compute the byte diff between the original and the candidate and compare it with an envelope the adapter derived before the edit. Reject the candidate when a change falls outside the envelope. This check does not trust the engine.
4. Re-read the candidate with the adapter and compare the normalized model with the model the plan predicted (the pipeline's reparse step).
5. Re-apply the plan to the candidate and expect no change (TST-36).

The algorithm in full:

```
write(B, plan):                              # B = original bytes
  meta  = detect(B)                          # bom, eol_dominant, eol_mixed, final_newline, indent_unit
  body  = strip_bom(B)
  doc   = engine.parse(body)                 # failure -> malformed -> no write
  env   = envelope(doc, plan)                # byte ranges the edit may touch, from node spans
  doc'  = engine.edit(doc, plan)             # CST / toml_edit / span splice
  C0    = engine.render(doc')
  C     = restore(C0, meta)                  # BOM back; inserted hunks use meta.eol; final newline as before
  R     = changed_ranges(body, C)            # common prefix/suffix trim, then line diff (similar)
  assert every r in R is inside env and len(R) <= plan.expected_hunks
  assert read(C) == predicted_model(read(B), plan)
  assert write(C, plan) == C                 # idempotence
  return Candidate { bytes: bom + C, envelope: env }
```

`similar` 3.3.0 (Apache-2.0, 2026-12-12) is a candidate for `changed_ranges`; the final diff engine for the UI belongs to SPK-10 (AMS-Q24), and this check only needs hunk ranges. Config files are small (the read ceiling is a working 16 MiB, AMS-Q57), so a line diff after prefix/suffix trimming is cheap.

### 2.1 What "preserved" means, as testable properties

| Id | Property | Test form |
|---|---|---|
| PR-1 | No-op identity: `render(parse(B)) == B` for every corpus file | byte equality |
| PR-2 | One-field edit touches one hunk inside the target node's span plus its separators | hunk count and range check |
| PR-3 | Comments, unknown fields and key order outside the edit are byte-identical | prefix/suffix equality around the hunk |
| PR-4 | BOM, dominant EOL, final-newline state, indentation unit survive | byte checks on the unchanged regions and on inserted text |
| PR-5 | Credential binding fields of untouched servers are byte-identical (AMS-D6) | same as PR-3 over credential subtrees |
| PR-6 | Idempotence | `apply(apply(B)) == apply(B)` |
| PR-7 | Inserted text uses the file's own style (indent, EOL, trailing-comma habit, quote style where the format has a choice) | hunk text inspection |
| PR-8 | When PR-2 to PR-5 cannot be shown, the write is blocked with `AMS-ADP-010` (lossy write blocked) and offered as Raw Config with the snapshot warning of AMS-D10 | error code check |

## 3. Options per format

Crate facts below come from the crates.io API and docs.rs on 2026-12-15. "Downloads" are all-time figures reported by crates.io on that date.

### 3.1 JSON (no comments)

| Option | Version, licence | Preserves formatting | Verdict |
|---|---|---|---|
| `serde_json` with `preserve_order` | 1.0.157, MIT OR Apache-2.0, MSRV 1.71, about 1.84 billion downloads | No. Parse to `Value` and reserialize loses whitespace, indentation style and number spelling; `preserve_order` keeps key order only (feature enabled by the `preserve_order` flag, `indexmap` backed, confirmed in the crate's `Cargo.toml`) | Use for strict validation and read-only conversion, not for writes |
| `jsonc-parser` CST | 0.34.2, MIT | Yes: "keeps every comment and every piece of whitespace" (docs.rs `cst` module) | Use for edits, with strict options (3.2) |
| Byte-range splicing from an AST with ranges | n/a (own code) | Yes if written carefully | Fallback if the CST fails the corpus |

Number spelling is a concrete reason to avoid reserialization. `serde_json` represents an integer that does not fit `u64` or `i64` as `f64` unless `arbitrary_precision` is on, which would change digits. The check is case J11 in the proof procedure (expected to lose digits; to be confirmed by running).

Recommendation: read and validate with `serde_json` (`preserve_order` on, strict JSON, matching what a JSON-only client's parser accepts), edit through the `jsonc-parser` CST with comments and trailing commas switched off. Differential rule: both the original and the candidate must parse under `serde_json`, and the two parsers must agree on the normalized model. Disagreement blocks the write. Confidence: medium-high.

### 3.2 JSONC

| Option | Version, licence | Role | Verdict |
|---|---|---|---|
| `jsonc-parser` (dprint repo) | 0.34.2, MIT, updated 2026-12-04, about 14.7 million downloads | AST with ranges and a CST (`cst::CstRootNode`, `CstObject::{get, append, insert, remove, properties, object_value_or_create, sort_properties}`); `ParseOptions` with ten independent switches | Primary engine |
| `json-strip-comments` | 3.1.3, Apache-2.0, MSRV 1.85, updated 2026-11-14 | Strips comments and trailing commas from a string "in place" (README); the README example also strips a `#` hash comment | Not a writer. Optional second opinion in tests: strip, then `serde_json`, then compare with the CST model. It accepts more than JSONC, so it can never be the validator |
| `json5` | 1.3.8, updated 2026-11-21 | JSON5 deserializer | Rejected: accepts a superset, no preservation |
| `json-five` | 0.3.1, MIT, updated 2026-01-08 | JSON5 with a round-trip claim not examined | Not evaluated beyond metadata |
| `biome_json_parser` plus `rowan` | 0.7.3 and 0.17.0 | CST used inside Biome | Not evaluated beyond metadata; heavier and tied to Biome internals |
| `tree-sitter-json` | 0.24.8, 2024-11-11 | Grammar for tree-sitter | Not evaluated; adds a C runtime |
| Hand-written minimal editor | own code | Span splice over a tokenizer | Fallback |

Important finding: `jsonc_parser::ParseOptions` defaults every extension to `true` (comments, loose property names, trailing commas, missing commas, single-quoted strings, hexadecimal numbers, unary plus, bare decimal points, non-finite numbers, extended string escapes; docs.rs `ParseOptions`, read 2026-12-15). AMS must construct options explicitly: comments on, trailing commas on, everything else off. Otherwise a file the client rejects would look valid to AMS, and AMS could write into it. Whether Kilo and VS Code accept trailing commas is unknown and goes to SPK-7. VS Code's own JSONC mode treats comments and trailing commas as allowed in `mcp.json`; this spike did not verify that against VS Code documentation.

CST behaviour the docs state (and the corpus must still confirm): appended properties follow the file's existing trailing-comma habit; sorting moves comments with a property; `remove` detaches a node; `CstRootNode` must stay alive while descendants are used or the CST can panic. The adapter keeps the root in scope for the whole call (see the Kilo sketch).

Recommendation: `jsonc-parser` CST with strict options for all JSONC and JSON writes. Confidence: medium. It is the only CST-style editor found with documented comment preservation; it is young as an edit API, so the corpus in section 5 is the gate. If the corpus fails, fall back to AST-range splicing with the same envelope check.

### 3.3 TOML

| Option | Version, licence | Role |
|---|---|---|
| `toml_edit` | 0.25.21+spec-1.1.0, MIT OR Apache-2.0, MSRV 1.85, updated 2026-11-25, about 1.17 billion downloads | "parse and modify toml documents, while preserving comments, spaces and relative order of items"; `DocumentMut`, `Table`, `InlineTable`, `ArrayOfTables`, `Item`; also has serde support |
| `toml` | 1.2.3+spec-1.1.0, same maintainers | Typed read, no formatting preservation. Not needed if `toml_edit` is used for reads |

Documented limitations of `toml_edit` (docs.rs, read 2026-12-15): it does not preserve the order of dotted keys and the absence of a trailing newline. Both appear in real hand-edited files. The envelope check (section 2) catches them: a reordered dotted-key block lands outside the edit envelope and the write is blocked, or the post-processing step restores the missing final newline. Cases T5 and T6 test this.

Error text: `TomlError`'s `Display` prints a source excerpt (see the error-model document, section 2.4). Adapters take the span and drop the error.

Spec version: crates.io labels the release `spec-1.1.0`. Clients may run older TOML parsers. AMS must emit only TOML 1.0 syntax when it writes (no 1.1-only constructs such as new inline-table newline rules), a constraint to check when a Codex version range is known (SPK-7).

Recommendation: `toml_edit` for read and write. Confidence: high for comments and spacing, medium for dotted keys and CRLF insertion until T5 and T7 run.

### 3.4 YAML front matter

Two separate jobs: finding the front matter (a splitter) and parsing the YAML inside it.

Splitter: own, about 60 lines, because the rules decide BOM, CRLF and unterminated handling, which a YAML crate does not see (section 4).

YAML parser candidates:

| Crate | Version, last release | Licence | Status found | Spans | Notes |
|---|---|---|---|---|---|
| `serde_yaml` | 0.9.34+deprecated, 2024-03-25 | MIT OR Apache-2.0 | GitHub README: "This project is no longer maintained." Crate version carries `+deprecated` | no | still about 510 million downloads; do not start new code on it |
| `serde_yml` | 0.0.13, 2026-05-27 | MIT OR Apache-2.0 | RUSTSEC-2025-0068: unsound and unmaintained, no patched versions; repository now says the 0.0.13 release is a thin compatibility shim over another crate (`noyalib`) | no | Rejected: a deprecated shim |
| `serde_yaml_ng` | 0.10.0, 2024-05-26 | MIT | fork; RustSec text calls its parser `unsafe-libyaml` "unmaintained" | no | acceptable fallback, no recent release |
| `serde_norway` | 0.9.42, 2024-12-21 | MIT OR Apache-2.0 | fork using `unsafe-libyaml-norway` (RustSec text) | no | acceptable fallback |
| `saphyr` | 0.4.1, 2026-11-25, MSRV 1.85 | MIT OR Apache-2.0 | active; README: "fully YAML 1.2 compliant", passes the YAML test suite; pure Rust | yes: `MarkedYaml` carries markers for the start and end of each node | Recommended |
| `serde-saphyr` | 3.1.0, 2026-12-13, MSRV 1.89 | MIT OR Apache-2.0 | active; `unsafe` forbidden; configurable budgets; rejects duplicate mapping keys by default; optional comment capture | no | Candidate for typed reads; released two days before this spike, so too new to rely on without a trial |
| `yaml-rust2` | 0.13.2, 2026-11-21, MSRV 1.85 | MIT OR Apache-2.0 | fork of the unmaintained `yaml-rust` (RUSTSEC-2024-0320 recommends it) | not examined | not evaluated further |

Sources: crates.io API, https://github.com/dtolnay/serde-yaml, https://rustsec.org/advisories/RUSTSEC-2025-0068.html, https://github.com/sebastienrousseau/serde_yml, https://raw.githubusercontent.com/saphyr-rs/saphyr/master/README.md, https://docs.rs/saphyr/latest/saphyr/, https://raw.githubusercontent.com/bourumir-wyngs/serde-saphyr/master/README.md, https://rustsec.org/advisories/RUSTSEC-2024-0320.html (all read 2026-12-15).

Recommendation: the splitter plus `saphyr` `MarkedYaml` as a generic tree. Reasons: the artifacts only need a few well-known keys (`name`, `description`, `applyTo`, inclusion mode, pattern), and everything else must be preserved untouched, which a typed struct plus reserialize would not do; spans allow a one-scalar splice without reserializing; no typed deserialization means no serde error that can quote a value. Alias handling: front matter for skills and instructions has no legitimate need for anchors and aliases, so the adapter counts them and warns or rejects above a small limit (proposal: reject any alias; hard cap of 64 KiB on the block, section 4). This also removes the alias-expansion class of resource attacks. Confidence: medium. `saphyr`'s `Marker` indexes are documented as locations "in a yaml document"; whether `index` counts characters or bytes is not stated in what was read, so the byte conversion must be tested with non-ASCII input (case Y8).

Two format facts for the fixtures:

- YAML 1.2 core schema (saphyr) treats `on`, `yes`, `no` as strings, while a YAML 1.1 parser treats them as booleans. AMS reads `name` and `description` as strings only and warns when the scalar is not a string; it never reinterprets other keys.
- An unquoted `applyTo: **` is a YAML syntax error (a plain scalar cannot start with `*`; it would be read as an alias). VS Code's own examples quote it. Whether the client's parser is stricter or looser than saphyr is a SPK-7 question. The pack's TST-24 fixture must quote the glob, and TST-25 (invalid front matter) can use this exact error.

### 3.5 Markdown

| Crate | Version, licence, MSRV | Model | Fit |
|---|---|---|---|
| `pulldown-cmark` | 0.13.6, MIT, 1.71.1, updated 2026-10-30, about 245 million downloads | pull parser (events), offset iterator available, `ENABLE_YAML_STYLE_METADATA_BLOCKS` emits a `MetadataBlock` event for a `---` ... `---` or `...` block | Recommended for reading, preview events and a front-matter cross-check |
| `comrak` | 1.4.0, BSD-2-Clause, 1.89, updated 2026-12-09 | arena AST, `front_matter_delimiter`, CommonMark formatter | Not needed: the formatter re-renders a tree, it does not patch source, and AMS writes no Markdown |
| `markdown` (markdown-rs) | 1.0.0, 2025-04-23 | mdast | Not evaluated |

Markdown is not written in MVP: instruction rows are read-only (INV-8) and a skill copy moves bytes unchanged. The one place a Markdown file's text changes is a skill front-matter edit, and that is a span splice inside the front-matter block found by the splitter, never a Markdown re-render. Do not enable `ENABLE_HEADING_ATTRIBUTES` or render to HTML in AMS; the crate's own documentation warns that attribute names include event handlers if untrusted Markdown is rendered to HTML. How Markdown is previewed in Slint (convert events to styled text, or use Slint's own `StyledText::from_markdown`, which the Slint API lists) belongs to SPK-1 (AMS-Q25).

Recommendation: `pulldown-cmark` for read; no Markdown writer. Confidence: high.

## 4. Front-matter splitter and byte-order mark (ASM-10, FR-SKILL-8, TST-17)

Rules (algorithm FM-1). Input: file bytes B.

1. If B starts with `EF BB BF`, set `bom = true` and work on the rest. Record the offset shift.
2. The block starts only at byte 0 of the remaining text. A leading blank line, space or any other text means no front matter (proposal; clients may differ, SPK-7).
3. Opening line: `---` followed by optional spaces or tabs and an EOL (`\n` or `\r\n`). Otherwise `FrontMatter::None`.
4. Closing line: the first later line that is `---` or `...` followed by optional spaces or tabs and an EOL or end of file. If none exists: `FrontMatter::Unterminated`, parse state malformed, safe warning "invalid front matter" (TST-25).
5. The size from the opening line to the closing line may not exceed 64 KiB (proposal), else `TooLarge`, malformed.
6. Outputs: `yaml_range`, `body_start`, `eol_dominant`, `bom`, `block_kind` (`---` or `...` close).
7. `bom == true` with a front-matter block yields the warning `bom_before_front_matter`. AMS tolerates it for reading (ASM-10 says some client or runner discovery can miss such a file, so the user should be told) and never removes or adds a BOM during an unrelated write.
8. Cross-check in tests: for every corpus file, `pulldown-cmark` with `ENABLE_YAML_STYLE_METADATA_BLOCKS` must report a metadata block with the same range as `yaml_range` when `bom == false`. Disagreement is a corpus bug or a splitter bug.

Open: pulldown-cmark's treatment of a BOM before `---` was not read; the cross-check starts with BOM-free files.

## 5. Corpus: round-trip cases

Each case is a fixture pair plus an expected property. "Golden" means an exact expected output; the rest are property tests (PR-1 to PR-8). All hosts use the reserved `.invalid` domain and all values are placeholders; no real secret appears in any file. Expected results are derived from the documented behaviour; none was run. Where the library's exact output is unknown the case says "confirm".

### 5.1 JSON (no comments), container key and server shape declared by the adapter

| Id | Input | Edit | Expected |
|---|---|---|---|
| J1 | 2-space indent, final newline, LF | none | PR-1 identity |
| J2 | same, CRLF | none | PR-1; EOL unchanged |
| J3 | same with BOM | none | PR-1; BOM kept |
| J4 | tab indentation | none | PR-1 |
| J5 | one server `a`, 2-space indent | add server `b` | one hunk after `a`'s closing brace, separated by `,`; new lines indented like `a` (PR-7) |
| J6 | server `a` has `"command": "x"` | set to `"y"` | one hunk covering the string literal only |
| J7 | servers `a` and `b` | remove `b` | at most two hunks: the property and the preceding comma; `a` bytes unchanged |
| J8 | server with unknown field `"x-foo": {"n": 1}` | edit `command` | unknown field byte-identical (TST-6) |
| J9 | duplicate key `"a"` in one object | any edit in that object | blocked, `AMS-ADP-010`; warning shown |
| J10 | keys not alphabetical | add a server | existing order unchanged |
| J11 | `"n": 123456789012345678901234567890` | edit another field | `n` byte-identical; and a demonstration that `serde_json::Value` round trip changes it (expected, confirm) |
| J12 | strings with `\u00e9` and a raw `é` | edit another field | both spellings unchanged |
| J13 | empty file | add server | new document with 2-space indent and LF (proposal for new content); parse state before was `empty` (TST-1) |
| J14 | `{"servers": []}` (wrong type) | add server | blocked, `AMS-ADP-010`, no overwrite of the array |
| J15 | invalid JSON with a comment | any | malformed, no write (the strict validator rejects comments in a JSON-only file) |

### 5.2 JSONC

| Id | Input | Edit | Expected |
|---|---|---|---|
| C1 | `// note` above the first server | no-op, then one-field edit | comment byte-identical both times (TST-7) |
| C2 | block comment inside an object | edit a sibling | unchanged |
| C3 | file uses trailing commas | append a server | the appended property follows the file's trailing-comma habit (confirm) |
| C4 | file has no trailing commas | append a server | no trailing comma introduced |
| C5 | `"a": 1, // keep me` | set `a` to 2 | `"a": 2, // keep me` |
| C6 | comment lines directly above a server | remove that server | policy to decide: the attached comment lines are removed with the server and shown in the diff preview, or they stay; either way the preview shows exactly what leaves (confirm library behaviour; owner decision) |
| C7 | comment before the root object and after it | any edit | unchanged |
| C8 | single-quoted string | any | malformed under strict options, no write |
| C9 | missing comma between properties | any | malformed under strict options |
| C10 | VS Code shape with `inputs` array and `"${input:token}"` placeholders | edit a server | placeholders and the `inputs` array byte-identical (TST-10) |
| C11 | Kilo `instructions` array with a glob and a missing file | add an MCP server | `instructions` untouched (INV-8: instructions never written) |
| C12 | both `kilo.json` and `kilo.jsonc` present | scan | ambiguity warning, no write to either (TST-39) |

### 5.3 TOML

| Id | Input | Edit | Expected |
|---|---|---|---|
| T1 | `[mcp_servers.a]` table with comments | none | PR-1 (the crate's own example asserts `doc.to_string() == input`) |
| T2 | comment above the table and an inline comment after a value | change another value | both comments unchanged (TST-7) |
| T3 | one server table | add `[mcp_servers.b]` | one hunk, appended after existing content; blank-line convention follows the file (confirm) |
| T4 | `mcp_servers.a = { command = "x" }` inline style | change `command` | inline style kept, one hunk |
| T5 | dotted keys `mcp_servers.a.command = "x"` several lines | change an unrelated key | documented limitation: dotted-key order may change; the envelope check must catch it and block, or the order is proven preserved (record the outcome) |
| T6 | no final newline | any edit | final-newline state restored by `restore()`, or the write is blocked (documented limitation) |
| T7 | CRLF file | add a table | inserted lines use CRLF (confirm; toml_edit may emit LF for new content) |
| T8 | `[[x]]` array of tables, order meaningful | edit one entry | order unchanged |
| T9 | unterminated string | scan | malformed; message and logs contain position only (error-model P5-10) |
| T10 | TOML 1.1-only syntax | scan | recorded; writer never emits 1.1-only syntax |
| T11 | `env` table values | read | credential refs are key names; values never in `ReadOutput` (AMS-D6) |

### 5.4 YAML front matter and Markdown

| Id | Input | Edit | Expected |
|---|---|---|---|
| Y1 | BOM then `---` block | read | parsed; warning `bom_before_front_matter` (TST-17) |
| Y2 | CRLF delimiters | read | same normalized values as the LF version |
| Y3 | block closed with `...` | read | accepted |
| Y4 | no closing line | read | unterminated, malformed, "invalid front matter" (TST-25) |
| Y5 | `---` immediately followed by `---` | read | empty block; a skill with no `name` or `description` is malformed (TST-14) |
| Y6 | `applyTo: **` unquoted vs `applyTo: "**"` | read | first is a YAML error, second parses; record how the client treats the first (SPK-7) |
| Y7 | unknown extension block (TST-13) | copy skill to another root | SKILL.md bytes identical; extension block preserved |
| Y8 | `name: café` | change to `name: cafe2` by span splice | one hunk; byte offsets correct for non-ASCII (tests the saphyr marker unit) |
| Y9 | comment line inside the block | change another scalar | comment unchanged |
| Y10 | duplicate top-level key | read | warning; no write |
| Y11 | `name: on` | read | string value `on` under YAML 1.2; if not a string, warning "name is not text" |
| Y12 | `&a` anchor and `*a` alias | read | rejected or unexpanded under the alias limit; completes in bounded time |
| Y13 | front matter just above and just below 64 KiB | read | `TooLarge` above, parsed below |
| Y14 | Markdown body with a fenced block containing `---` | read | splitter stops at the first closing line only; body untouched |
| Y15 | Kiro steering with the file-match inclusion mode and no pattern | read | warning "missing activation field" (TST-19) |

## 6. Recommendation summary

| Format | Read | Write | Confidence |
|---|---|---|---|
| JSON | `serde_json` strict, `preserve_order` | `jsonc-parser` CST, comments and trailing commas off, differential check | medium-high |
| JSONC | `jsonc-parser` with explicit strict `ParseOptions` | `jsonc-parser` CST | medium |
| TOML | `toml_edit` | `toml_edit` plus envelope check, TOML 1.0 syntax only | high (medium on dotted keys and CRLF) |
| YAML front matter | own splitter plus `saphyr` `MarkedYaml`, alias and size limits | none; span splice for a single scalar only if a skill rename needs it | medium |
| Markdown | `pulldown-cmark` | none | high |
| All | | byte-diff envelope, model comparison, idempotence, BOM and EOL restore | high on the method |

The method (section 2) matters more than any one crate: it turns "the library claims to preserve" into "the diff proves it", and it keeps working if a crate is replaced.

## 7. What still needs a hands-on proof

All in `spk-06-proof-procedure.md`, marked `not yet run: toolchain absent`:

- P6-1 to P6-4: the corpus of section 5 against `jsonc-parser`, `toml_edit`, `serde_json` and `saphyr`.
- P6-5: `saphyr` marker unit (char versus byte) and alias behaviour.
- P6-6: BOM and EOL handling for each engine (J3, T7, Y1, Y2).
- P6-7: differential parsers and the envelope check implemented and exercised with injected faults.
- P6-8: property-based fuzzing of no-op identity and one-edit minimality (`proptest` 1.12.0).
- P6-9 and P6-10: fingerprint and path-token suites (other document).
- A probe on the installed clients (SPK-7): which JSONC extensions each accepts, whether a BOM before front matter breaks discovery, whether `.json` or `.jsonc` wins for Kilo.

## 8. Proposed gate exit evidence

For AMS-Q21 (feeds GT-02 for the contract, GT-04 for fixtures, Phase 3 for each write row via INV-7 and TST-41):

1. The corpus of section 5 exists as fixtures with no secret hit, and every case has a recorded result with crate versions and the date.
2. For each of JSON, JSONC and TOML: PR-1 to PR-6 pass on the corpus; every failure is either fixed or mapped to a blocked write with `AMS-ADP-010`.
3. The differential and envelope checks reject injected faults (a candidate with an extra changed byte outside the envelope, a candidate that reparses to a different model).
4. YAML front matter: Y1 to Y15 recorded; the crate choice confirmed or replaced.
5. The product owner accepts the policy points flagged here: comment-with-removed-property policy (C6), blocking on dotted-key reorder (T5), 64 KiB front-matter cap, new files written with LF and 2 spaces.

## 9. Sources (all read 2026-12-15)

- crates.io API for every version, licence, MSRV, download and date quoted: serde_json, jsonc-parser, json-strip-comments, json5, json-five, biome_json_parser, rowan, tree-sitter-json, toml_edit, toml, serde_yaml, serde_yml, serde_yaml_ng, serde_norway, saphyr, serde-saphyr, yaml-rust2, pulldown-cmark, comrak, markdown, similar, proptest.
- https://docs.rs/jsonc-parser/latest/jsonc_parser/cst/index.html, https://docs.rs/jsonc-parser/latest/jsonc_parser/cst/struct.CstObject.html, https://docs.rs/jsonc-parser/latest/jsonc_parser/cst/struct.CstRootNode.html, https://docs.rs/jsonc-parser/latest/jsonc_parser/struct.ParseOptions.html
- https://docs.rs/toml_edit/latest/toml_edit/ and https://docs.rs/toml_edit/latest/toml_edit/struct.TomlError.html
- https://raw.githubusercontent.com/serde-rs/json/master/Cargo.toml (`preserve_order` feature)
- https://raw.githubusercontent.com/oxc-project/json-strip-comments/main/README.md
- https://raw.githubusercontent.com/pulldown-cmark/pulldown-cmark/master/pulldown-cmark/src/lib.rs (metadata block options, heading-attribute warning)
- https://docs.rs/comrak/latest/comrak/options/struct.Extension.html (`front_matter_delimiter`)
- https://rustsec.org/advisories/RUSTSEC-2025-0068.html, https://rustsec.org/advisories/RUSTSEC-2024-0320.html
- https://docs.slint.dev/latest/docs/rust/slint/ (lists `StyledText` and `StyledTextFromMarkdownError`)
