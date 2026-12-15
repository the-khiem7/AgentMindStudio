# SPK-6 - Endpoint fingerprint rules and path token rules

Status: desk research written 2026-12-15, then proven hands-on on 2026-12-15 on the reference host (rustc 1.100.1). The algorithms below are specifications; their reference implementations are `spikes/adapter-contract/crates/ams-proofs/src/fingerprint.rs` and `spikes/adapter-contract/crates/ams-adapter-api/src/tokens.rs`, and the cases F1 to F35, K1 to K25 and the four SHA-256 vectors all pass (section 4). Spec corrections found while implementing are listed in section 4.3. This document recommends; the product owner decides.

## 1. Questions answered

| Question | Subject | Section |
|---|---|---|
| AMS-Q20 | Fingerprint normalization and identity-bearing arguments | 2 |
| AMS-Q22 | Path tokens and environment overrides | 3 |

Pack rules these restate as algorithms: AMS-D8 (identity is endpoint evidence plus aliases), AMS-D6 (credentials are excluded from the fingerprint and never normalized across clients), introduction sections 3.2 and 5 (path tokens `$HOME`, `$APPDATA`, `$CODEX_HOME`, `$KIRO_HOME`, `$COPILOT_HOME`), INV-23 (lexical containment), INV-36 (dedupe by resolved path across harnesses), TST-3 to TST-5, TST-8, TST-10, TST-44.

## 2. Endpoint fingerprint (AMS-Q20)

### 2.1 Design principles

1. A false split is cheaper than a false merge. Two bindings with different fingerprints are shown as different MCPs or as a name collision, and the user can link them. Two bindings with the same fingerprint become a "linked alias candidate", which is still reviewed and never merged automatically (AMS-D8, business rule 12). So every ambiguous normalization goes toward "different".
2. Pure function of its input and an injected `EnvSnapshot` (section 3). No filesystem, no `PATH` lookup, no network, no DNS.
3. Credentials are not input. Environment values, headers, userinfo, credential-like query parameters and credential-like arguments are removed before hashing (AMS-D6).
4. Versioned. The rule set has a version (`fp_version = 1`). The stored value is the version, the quality and the hash. A rule change bumps the version and old hashes are recomputed from observations, never compared across versions.
5. The canonical string contains no secret by construction and can be shown in diagnostics; the hash is for storage and equality.

### 2.2 Output

```
Fingerprint { version: u8 = 1, quality: Normalized | Templated | Raw, canonical: String, hash: [u8; 32] }
Unfingerprintable { reason: EmptyEndpoint | NoCommand }
```

`canonical` is a compact JSON array of strings (RFC 8259, no spaces, non-ASCII written as UTF-8, control characters as `\u00XX`, `"` and `\` escaped). An array makes the encoding unambiguous without a delimiter convention. `hash` is SHA-256 over the UTF-8 bytes of `"ams.endpoint.v1\n" + canonical` (domain-separated). The hash algorithm itself is AMS-Q32 (SPK-4); SHA-256 is the pack's default and `sha2` 0.11.3 (MIT OR Apache-2.0, MSRV 1.88) is the candidate crate.

Equality rule: two fingerprints are the same endpoint only when `version`, `quality` and `hash` all match. `Raw` and `Templated` fingerprints never link to anything but a byte-equal string with the same quality, so they cannot create a false merge.

Transport sub-kind (streamable HTTP versus server-sent events, `type` fields) is not part of the fingerprint. Clients label it differently or not at all, so it is recorded as a field-level structural difference. This is a choice for the owner: including it would split bindings that point at the same URL but label the transport differently. Confidence: medium.

### 2.3 Common step N0

Applied to every string before the rules below: reject a string containing U+0000 (treated as `Raw`); apply Unicode NFC (`unicode-normalization` 0.1.26 is the candidate; the effect is small, but it removes a source of false splits between composed and decomposed characters).

### 2.4 Remote endpoints (rules R1 to R10)

Input: URL text `u` from the client config.

| Rule | Step |
|---|---|
| R1 | Trim ASCII whitespace. Empty: `Unfingerprintable(EmptyEndpoint)`. |
| R2 | If `u` contains a client interpolation placeholder (`${...}`, `$NAME`, `%NAME%`, `{env:...}`, `{{...}}`), do not parse or expand. Quality `Templated`, canonical `["remote-t", u]`. Stop. |
| R3 | Parse with the WHATWG algorithm (`url` 2.5.9, MIT OR Apache-2.0, MSRV 1.63). Failure, or a scheme other than `http` and `https`: quality `Raw`, canonical `["remote-raw", u]`. Stop. |
| R4 | Scheme and host are lowercased by the parser; an internationalized host becomes its ASCII (punycode) form; an IPv6 literal is written in compressed lowercase form in brackets. A trailing dot in a host is kept (a different name). |
| R5 | Network number after the host: omitted when it equals the scheme's default (80 for http, 443 for https), otherwise kept. |
| R6 | Userinfo (`user:password@`) is dropped. The result carries a flag `credential_in_url` (a name, not the value) so the UI can warn. |
| R7 | Path: dot segments are resolved by the parser; an empty path becomes `/`. Then percent-encoding is normalized: decode `%XX` when it encodes an unreserved character (`A-Z a-z 0-9 - . _ ~`), and uppercase the hex digits of every remaining escape. A trailing slash is kept: `/mcp` and `/mcp/` differ (principle 1). |
| R8 | Query: split on `&`; each pair is `name[=value]`; drop pairs whose percent-decoded, lowercased name is in `CRED_PARAMS`; sort the remaining pairs by (name, value) bytewise, keeping duplicates; join with `&`; omit `?` when none remain. |
| R9 | Fragment dropped. |
| R10 | Canonical string: `scheme://host[:number]path[?query]`; canonical array `["remote", <that string>]`. |

`CRED_PARAMS` v1 (data, versioned, owner to confirm): `token`, `access_token`, `api_key`, `apikey`, `key`, `secret`, `password`, `auth`, `authorization`, `sig`, `signature`. `key` and `auth` can be ordinary identity parameters on some servers; dropping them risks a false merge, which is reviewed. The list is data so SPK-7 probes can adjust it without code changes.

Not done on purpose: `localhost` is not equated with `127.0.0.1` or `[::1]`, `http` is not equated with `https`, no DNS, no redirect following (INV-27 forbids network use here).

`url` crate behaviours relied on and still to be confirmed by running (proof P6-9): host lowercasing and IDNA conversion, elision of the default network number, dot-segment removal, empty-path-to-`/`, and the fact that percent-encoded sequences are left as written (so R7 is needed). These follow the WHATWG URL Standard; the crate's own documentation was not read line by line in this spike.

### 2.5 Local endpoints (rules L1 to L7)

Input: `command` (string) and `args` (list of strings), as normalized by the adapter. Kilo's single command array is split into its first element and the rest by the adapter before this step.

| Rule | Step |
|---|---|
| L1 | Empty command: `Unfingerprintable(NoCommand)`. |
| L2 | Command token `c`: trim; strip one matching pair of surrounding quotes. |
| L3 | If `c` contains `\` or `/` or starts with a drive letter and colon, it is a path: replace `\` with `/`, collapse repeated `/` (not a leading `//` of a UNC path), drop `.` segments, keep `..` literally (no filesystem), replace the longest leading prefix that equals a token base (`$HOME`, `$APPDATA`, other snapshot tokens; case-insensitive) with the token, lowercase the whole string (Windows paths are case-insensitive), and strip a final extension in `{exe, cmd, bat, com}`. Otherwise `c` is a bare name: lowercase it and strip the same extensions. No `PATH` resolution. |
| L4 | Launcher unwrapping (depth at most 2): if `c == cmd` and, after skipping any of `/d`, `/s`, `/q` (case-insensitive), the next argument is `/c`, then the following argument becomes the command (re-apply L2 and L3) and the rest become the arguments. Other shells (`powershell`, `pwsh`, `sh`) are not unwrapped (principle 1). |
| L5 | Drop uninformative launcher flags, by launcher table v1 (below). Keep every other argument in order. |
| L6 | Credential arguments: drop a flag in `CRED_FLAGS` and its following value argument (or the whole token for `--flag=value`); drop an argument of the form `NAME=VALUE` whose name contains `TOKEN`, `KEY`, `SECRET` or `PASSWORD` (case-insensitive). |
| L7 | Normalize each remaining argument: if it parses as an `http` or `https` URL, replace it with the R3 to R10 canonical URL string; else if it looks like an absolute Windows path (`X:\` or `X:/`, `\\server\`, `~/`, `$HOME`, `%USERPROFILE%`, `%APPDATA%`) apply L3's path rules (without extension stripping); else keep it, NFC only. Canonical array: `["local", c, [args...]]`. |

Launcher table v1 (a proposal, to be replaced by what SPK-7 finds in real configs):

| Launcher (after L2 to L4) | Dropped flags | Package argument | Version handling |
|---|---|---|---|
| `npx` | `-y`, `--yes`, `-q`, `--quiet` | first non-flag argument | strip a trailing `@version` or `@tag` that is not the leading `@` of a scope |
| `pnpm` or `yarn` with `dlx` | same | first argument after `dlx` | same |
| `uvx` | `-q`, `--quiet` | first non-flag argument | strip `==x`, `>=x` and `@x` suffix |
| `node`, `python`, `python3` | none | script path or `-m module` | none |
| `docker` | `-i`, `-t`, `-it`, `--rm`, and each `-e` flag with its value | image reference | strip `:tag` and `@sha256:...` |

Version stripping puts different pinned versions of one package at the same fingerprint, which yields "same name and same fingerprint, compare fields" with the pin shown as a field difference (introduction section 3.2). That is intended: a version pin is not a different server.

`CRED_FLAGS` v1: `--token`, `--api-key`, `--apikey`, `--secret`, `--password`, `--auth`, `--authorization`, `--bearer`, `--access-token`.

Server arguments after the package (for example a root directory or `--readonly`) are identity-bearing: two filesystem-style servers pointed at different roots are different servers. Environment variables and the working directory are not inputs.

### 2.6 Test cases

Environment for local cases: `HOME = C:\Users\test`. Expected canonical strings are derived by hand from the rules. The hashes in the last four rows are computed.

| Id | Input | Expected canonical (or outcome) | Rule |
|---|---|---|---|
| F1 | `https://Example.INVALID/mcp` | `["remote","https://example.invalid/mcp"]` | R4 |
| F2 | `https://example.invalid:443/mcp` | same as F1 | R5 |
| F3 | `http://example.invalid:80/mcp` | `["remote","http://example.invalid/mcp"]`, differs from F1 | R5 |
| F4 | `https://example.invalid` and `https://example.invalid/` | both `["remote","https://example.invalid/"]` | R7 |
| F5 | `https://example.invalid/mcp/` vs F1 | different from F1 | R7 |
| F6 | `https://example.invalid/a/./b/%2e%2e/c` (a percent-encoded double-dot segment) | `["remote","https://example.invalid/a/c"]` | R7 |
| F7 | `https://example.invalid/%7Euser/%2f` | `["remote","https://example.invalid/~user/%2F"]` | R7 |
| F8 | `https://user:pw@example.invalid/mcp` | same as F1, flag `credential_in_url` | R6 |
| F9 | `https://example.invalid/mcp?b=2&a=1&token=XYZ` | `["remote","https://example.invalid/mcp?a=1&b=2"]` | R8 |
| F10 | `https://example.invalid/mcp?token=XYZ` | same as F1 | R8 |
| F11 | `https://example.invalid/mcp#frag` | same as F1 | R9 |
| F12 | `https://bücher.invalid/mcp` | `["remote","https://xn--bcher-kva.invalid/mcp"]` | R4 |
| F13 | `https://[2001:DB8::1]:8443/mcp` | `["remote","https://[2001:db8::1]:8443/mcp"]` | R4, R5 |
| F14 | `https://${MCP_HOST}/mcp` | `["remote-t","https://${MCP_HOST}/mcp"]`, quality Templated | R2 |
| F15 | `not a url` | `["remote-raw","not a url"]`, quality Raw | R3 |
| F16 | `http://localhost:3000/mcp` vs `http://127.0.0.1:3000/mcp` | different | principle 1 |
| F17 | `HTTPS://EXAMPLE.invalid/mcp` | same as F1 | R4 |
| F18 | empty or spaces | `Unfingerprintable(EmptyEndpoint)` | R1 |
| F19 | `npx` `["-y","@example/docs-mcp"]` | `["local","npx",["@example/docs-mcp"]]` | L5 |
| F20 | `npx.cmd`, `NPX.CMD`, same args | same as F19 | L3 |
| F21 | `cmd` `["/c","npx","-y","@example/docs-mcp"]` | same as F19 | L4 |
| F22 | `npx` `["-y","@example/docs-mcp@1.2.3"]` and `@latest` | same as F19 | version rule |
| F23 | `npx` `["--yes","@example/docs-mcp","--root","C:\\Work\\Docs"]` | `["local","npx",["@example/docs-mcp","--root","c:/work/docs"]]` | L7 |
| F24 | same with `C:\Users\test\Docs` | `["local","npx",["@example/docs-mcp","--root","$HOME/docs"]]` | L7, token |
| F25 | `uvx` `["example-docs-mcp==1.2"]` | `["local","uvx",["example-docs-mcp"]]` | version rule |
| F26 | `node` `["C:\\Tools\\srv\\index.js"]` | `["local","node",["c:/tools/srv/index.js"]]` | L7 |
| F27 | `C:\Tools\srv.exe` `[]` | `["local","c:/tools/srv",[]]` | L3 |
| F28 | `npx` `["-y","pkg","--token","abc"]` and `["-y","pkg","--token=abc"]` | both `["local","npx",["pkg"]]` | L6 |
| F29 | `npx` `["-y","mcp-remote","https://Example.INVALID:443/mcp?token=x"]` | `["local","npx",["mcp-remote","https://example.invalid/mcp"]]` | L7, R-rules |
| F30 | `docker` `["run","-i","--rm","-e","API_KEY","example/mcp:1.0"]` | `["local","docker",["run","example/mcp"]]` | L5 |
| F31 | `npx` `["-y","@example/other-mcp"]` vs F19 | different | |
| F32 | F19 with an extra server argument `--readonly` | different from F19 | server args identity-bearing |
| F33 | F19 twice with different `env` values | identical fingerprint; credential binding difference reported separately (TST-5) | AMS-D6 |
| F34 | F19 under two different names | identical fingerprint; linked-alias candidate (TST-4) | AMS-D8 |
| F35 | same name `a`, F1 vs F5 | name collision (TST-3) | AMS-D8 |

SHA-256 test vectors, `SHA256("ams.endpoint.v1\n" + canonical)`, lowercase hex:

| Canonical | Hash |
|---|---|
| `["remote","https://example.invalid/mcp"]` | `795b43c551cce13868afa601c1df586c7a8357bd5dc5f553b99fbcbc552eb798` |
| `["local","npx",["@example/docs-mcp"]]` | `d49b91645534d353a3b7287cb0e172339d7d551ea978a9ca1efea4758fc4131d` |
| `["remote-t","https://${MCP_HOST}/mcp"]` | `683a05e152e9afa18c76bce06eef2724298602bb4cc4cc948824859781d6a051` |
| `["local","docker",["run","example/mcp"]]` | `9b0286a01f370273287b95eca52910e494bdaa1625a1e05b9733cf7fc0622933` |

Property tests to add (P6-10): idempotence (`canonical(parse(canonical)) == canonical` for the `Normalized` URL form); order independence of query pairs; adding any `CRED_PARAMS` or `CRED_FLAGS` entry never changes the hash; swapping two unrelated environment values never changes the hash; the function never panics on arbitrary UTF-8 (`proptest` 1.12.0).

### 2.7 Recommendation (AMS-Q20)

Adopt rules R1 to R10 and L1 to L7 as the written specification (the recommendation of AMS-Q20 asks for it in the introduction), implemented as a pure function in the domain crate with the two data lists (`CRED_PARAMS`, `CRED_FLAGS`) and the launcher table as versioned data. Use the `url` crate for parsing (not hand-written URL code) and add R7's percent step on top. Confidence: medium on the URL rules, low-medium on the launcher table until SPK-7 shows what real configs contain; the table is deliberately data.

Status: confirmed by P6-9 and P6-10 (F1 to F35, the four vectors, six properties at 10 000 cases), with the spec corrections of section 4.3 applied. The launcher table and `CRED_*` lists remain proposals until SPK-7 shows real configurations (unconfirmed, as stated above).

Owner decisions needed: the transport sub-kind exclusion (2.2), the `CRED_PARAMS` and `CRED_FLAGS` lists, version stripping, and dropping server arguments that look like credentials.

## 3. Path tokens and environment overrides (AMS-Q22)

### 3.1 Options

| Option | Purity for adapters | Notes |
|---|---|---|
| Known-folder APIs through the `windows` crate (0.101.0), `dirs` (7.0.0) or `known-folders` (1.4.2) called by the adapter | Breaks purity (INV-9) | Rejected inside adapters |
| Known-folder APIs called once by the platform layer; adapters get an injected `EnvSnapshot` and a pure resolver (recommended) | Pure; deterministic tests; same snapshot feeds fingerprints | The platform layer owns the OS call |
| Process environment read by the adapter | Breaks purity | Rejected |

Recommendation: the second option. The platform layer builds an `EnvSnapshot` at scan start:

- `home` and `appdata` from the known-folder API (not from guessing from each other),
- the per-client override variables read once from the process environment (`CODEX_HOME`, `KIRO_HOME`, `COPILOT_HOME`; the pack says each override is part of that client's contract),
- variable names stored upper-cased (Windows environment names are case-insensitive).

Which of `USERPROFILE`, `HOME` or the known folder each client treats as its home on Windows is not established by the pack, and this spike did not verify it. If a client uses an environment variable that differs from the known folder (for example a redirected profile), AMS would resolve a different directory than the client. This goes to SPK-7 (probe: which path does each client actually read). Confidence in the architecture: high; in the exact `$HOME` semantics: low until probed.

### 3.2 Token grammar

```
template   := "$" TOKEN [ "/" segment ( "/" segment )* ]
TOKEN      := "HOME" | "APPDATA" | adapter-declared (CODEX_HOME, KIRO_HOME, COPILOT_HOME, ...)
segment    := any text without "/" 
```

A token appears only at the start. Adapters declare override tokens as data: `{ token, env_var, default_under, default_dir }`, where the default directory is a dot-folder named after the client under `default_under` (for the three clients the pack gives: the folders `.codex`, `.kiro` or `.copilot` under `$HOME`; the sketch spells the Codex one `.codex`).

### 3.3 Resolution algorithm (T1 to T9)

| Rule | Step |
|---|---|
| T1 | Split the template into token and tail. Unknown token: `UnknownToken`. |
| T2 | `HOME`, `APPDATA`: the snapshot value. Absent: `Unresolved` (never derived from another token, never guessed). |
| T3 | Override token: if the variable is present and non-empty after trimming, use its value and record `EnvOverride(variable name)`; the value is not recorded. Otherwise use `default_under` plus the dot-folder and record `Default`. An empty value is treated as unset (proposal; confirm per client in SPK-7). |
| T4 | Lexical normalization of the base: trim; strip a `\\?\` prefix (and `\\?\UNC\` to `\\`); convert `/` to `\`. Accept only `X:\...` (drive letter case normalized to upper) or `\\server\share\...`. Anything else, including `C:foo` (drive-relative) and relative paths, is `NotAbsolute`. |
| T5 | Segment checks for the base remainder and the tail: `..` is `EscapesRoot` (INV-23); empty and `.` segments are dropped; a segment ending in `.` or space, or whose stem (before the first dot) is a reserved device name (`CON`, `PRN`, `AUX`, `NUL`, `COM1` to `COM9`, `LPT1` to `LPT9`; case-insensitive), is `ReservedName`. |
| T6 | Join with `\`; no trailing separator except at a root (`C:\`). |
| T7 | Output `ResolvedPath { path, origin }`. |
| T8 | Dedupe key (INV-36): the normalized path with each character replaced by its single-character Unicode uppercase mapping when one exists (an approximation of NTFS case-insensitive comparison). Two sources with the same key are one source with all consumers attached. |
| T9 | Lexical only. Real-path resolution, junctions, reparse points and 8.3 short names (a segment matching `~[0-9]`) are the core's job (INV-24); a short-name segment adds a warning so the core resolves it before the dedupe key is trusted. |

Inverse, for display and diagnostics (so a user name never appears in a log): `tokenize(path, snapshot)` replaces the longest case-insensitive prefix that equals a resolved token base with the token. Law: `resolve(tokenize(p)) == normalize(p)` for any `p` under a token base.

### 3.4 Test cases

Snapshot S: `home = C:\Users\test`, `appdata = C:\Users\test\AppData\Roaming`, no override variables unless stated.

| Id | Template and snapshot change | Expected |
|---|---|---|
| K1 | `$CODEX_HOME/config.toml` | `C:\Users\test\.codex\config.toml`, `Default` |
| K2 | same, `CODEX_HOME = D:\ai\codex` | `D:\ai\codex\config.toml`, `EnvOverride("CODEX_HOME")` |
| K3 | same, `CODEX_HOME = d:/ai/codex/` | `D:\ai\codex\config.toml` |
| K4 | same, variable stored as `codex_home` | found (case-insensitive) |
| K5 | same, `CODEX_HOME` empty or spaces | K1 result, `Default` |
| K6 | same, `CODEX_HOME = codex` | `NotAbsolute` |
| K7 | same, `CODEX_HOME = C:foo` | `NotAbsolute` |
| K8 | same, `CODEX_HOME = \\server\share\codex` | `\\server\share\codex\config.toml` |
| K9 | same, `CODEX_HOME = \\?\C:\codex` | `C:\codex\config.toml` |
| K10 | same, `CODEX_HOME = C:\a\..\b` | `EscapesRoot` |
| K11 | `$KIRO_HOME/settings/mcp.json` | `C:\Users\test\.kiro\settings\mcp.json`, `Default` |
| K12 | `$COPILOT_HOME/mcp-config.json`, `COPILOT_HOME = E:\cp` | `E:\cp\mcp-config.json`, `EnvOverride("COPILOT_HOME")` |
| K13 | `$APPDATA/Code/User/mcp.json` | `C:\Users\test\AppData\Roaming\Code\User\mcp.json` (a candidate only: AMS-Q19 forbids assuming the default profile) |
| K14 | same, `appdata` absent | `Unresolved` |
| K15 | `$HOME/.config/kilo/kilo.jsonc` | `C:\Users\test\.config\kilo\kilo.jsonc` |
| K16 | `$UNKNOWN/x` | `UnknownToken` |
| K17 | `$HOME/` followed by a double-dot segment and `/x` | `EscapesRoot` |
| K18 | `$HOME/CON/x` and `$HOME/a./x` | `ReservedName` |
| K19 | `$HOME` | `C:\Users\test` |
| K20 | `home = c:\users\test\` | `$HOME` resolves to `C:\users\test`; dedupe key equals that of `C:\Users\test` |
| K21 | `tokenize(C:\Users\TEST\.codex\config.toml)` with Codex defaults | `$CODEX_HOME/config.toml` (longest prefix wins over `$HOME`) |
| K22 | `$HOME/.agents/skills` from the Codex, Copilot CLI and Copilot VS Code adapters | one source, three consumers (INV-36, TST-11) |
| K23 | `home = C:\Users\Zoë Test` | path with the space and `ë` preserved (TST-44) |
| K24 | `home = C:\USERNA~1`, `$HOME/x` | resolves lexically; warning for the short name; the core's real-path step must run before dedupe |
| K25 | `CODEX_HOME = C:\x` and `$HOME/.codex` both present as sources | not merged by token; merged only if their dedupe keys match after real-path resolution |

### 3.5 Recommendation (AMS-Q22)

The platform layer fills a deterministic `EnvSnapshot`; adapters and the fingerprint function use the pure resolver; override variable names are recorded, values are not; unresolved is a state, never a guess. Confidence: high on the structure, medium on rules T3 (empty override) and T5 (reserved names), low on `$HOME` semantics until SPK-7.

Status: confirmed by P6-11 (K1 to K25, the `tokenize` law, three properties at 10 000 cases) for the resolver, the injected snapshot and the lexical rules, with `short_name` added to the result (section 4.3). Unconfirmed: which home directory and override variable each installed client honours on Windows (P6-12, SPK-7), and the empty-override rule T3 per client.

## 4. Proof results (reference host, 2026-12-15)

Host: Windows 11 Pro 23H2 (build 22631) x64, 8-core AMD Ryzen 7 6800H laptop CPU, 24 GB RAM. rustc 1.100.1, cargo 1.100.1. Crates as locked: url 2.5.9 (with idna 1.1.0), sha2 0.11.3, unicode-normalization 0.1.26, proptest 1.12.0. Commands: `cargo test -p ams-proofs --test p6_fingerprint`, `cargo test -p ams-proofs --test p6_tokens`.

### 4.1 SHA-256 vectors

The four hand-computed vectors of section 2.6 (computed with the .NET `SHA256` class) were recomputed with `sha2` 0.11.3 over `"ams.endpoint.v1\n" + canonical` (UTF-8, no trailing newline), both directly and through `fingerprint_remote` and `fingerprint_local` from the raw inputs F1, F19, F14 and F30. All four match; no side was wrong.

| Canonical | Hash (lowercase hex), identical on both sides |
|---|---|
| `["remote","https://example.invalid/mcp"]` | `795b43c551cce13868afa601c1df586c7a8357bd5dc5f553b99fbcbc552eb798` |
| `["local","npx",["@example/docs-mcp"]]` | `d49b91645534d353a3b7287cb0e172339d7d551ea978a9ca1efea4758fc4131d` |
| `["remote-t","https://${MCP_HOST}/mcp"]` | `683a05e152e9afa18c76bce06eef2724298602bb4cc4cc948824859781d6a051` |
| `["local","docker",["run","example/mcp"]]` | `9b0286a01f370273287b95eca52910e494bdaa1625a1e05b9733cf7fc0622933` |

### 4.2 Cases and properties

| Proof | Outcome | Observed |
|---|---|---|
| P6-9 | pass | F1 to F18 give the expected canonical strings. `url` 2.5.9 behaviour measured before R7: host lower-cased and converted to punycode (`bücher.invalid` becomes `xn--bcher-kva.invalid`), IPv6 compressed and lower-cased inside brackets, default port elided, dot segments removed including the percent-encoded `%2e%2e`, empty path becomes `/`; percent escapes are left as written (`/%7Euser/%2f` stays `/%7Euser/%2f`), so R7 is needed and works (`/~user/%2F`). F8 sets `credential_in_url`. Composed and decomposed `é` give the same hash (N0). |
| P6-10 | pass | F19 to F35 give the expected canonical strings, including `cmd /c npx` unwrapping (F21), version stripping (F22, F25), `C:\Users\test\Docs` to `$HOME/docs` (F24), both `--token abc` and `--token=abc` dropped (F28), the URL argument of `mcp-remote` normalised (F29) and the Docker image tag removed with `-e API_KEY` dropped (F30). F33 and F34 hold by construction (environment values and server names are not inputs). Properties, 10 000 cases each, no failure: idempotence of the normalized URL form, query-pair order independence, adding any `CRED_PARAMS` entry (either case) never changes the hash, adding any `CRED_FLAGS` entry (with `=` or as a separate value) never changes the hash, no panic on arbitrary UTF-8 for both functions, case independence of scheme and host. The property "swapping two unrelated environment values never changes the hash" is true by signature: `fingerprint_local` takes no environment values, only the `HOME` and `APPDATA` bases. |
| P6-11 | pass | K1 to K25 pass as unit tests with `tokens.rs`, plus UNC long form `\\?\UNC\server\share\x`, `nul.txt` as reserved stem, a relative `HOME` (`NotAbsolute`) and a template without `$` (`BadTemplate`). `tokenize` with the longest prefix gives `$CODEX_HOME/config.toml` for `C:\Users\TEST\.codex\config.toml` (K21). The law `resolve(tokenize(p))` equals `normalize(p)` holds when compared by dedupe key (the base spelling comes from the snapshot, not from `p`). Properties, 10 000 cases each: `resolve`, `normalize_abs` and `tokenize` never panic on arbitrary text; resolved paths start with `C:\`, hold no `.` or `..` segment and no doubled separator; the tokenize law holds for random sub-paths. K24 and K25 hold at the lexical level; the real-path step is core's and belongs to SPK-3. |
| P6-12 | not mine | Belongs to SPK-7 (home semantics per client); not run here. `$HOME` semantics stay unconfirmed. |

### 4.3 Spec corrections found by implementing

1. L3 says to lower-case "the whole string" after replacing a token base; F24 expects `$HOME/docs`, not `$home/docs`. Implemented and specified as: the token stays as written, the remainder is lower-cased.
2. R2 detects `%NAME%` placeholders. A percent-encoded UTF-8 sequence such as `%e2%82%ac` contains `%e2%` and would be classified `Templated`. Rule added: a `%NAME%` match whose NAME is exactly two hexadecimal digits is a percent escape, not a placeholder. Tested on `/%e2%82%ac/mcp`, `/%7Euser/%2f` and `/a%20b%20c` (all Normalized), and on `%HOST%`, `{env:HOST}`, `{{host}}` and `$HOST` (all Templated).
3. The canonical string escapes control characters as `\u00XX`; the case of the hex digits was unspecified. Implemented in lower case (`\u0009` for a tab, `\u0000` for NUL in a Raw endpoint) and now specified.
4. `%USERPROFILE%` and `%APPDATA%` as arguments are recognised as absolute paths by L7 but are not rewritten to `$HOME` and `$APPDATA`; they are lower-cased as written. Whether to map them is an owner decision.
5. L5 leaves several Docker options unspecified. Implemented: `-i`, `-t`, `-it`, `--rm`, `--init` dropped; `-e` and `--env` dropped with their value; `-v`, `-p`, `--name`, `-w`, `--workdir`, `--network` kept with their value; the first remaining non-option argument after `run` is the image. For `pnpm` and `yarn`, only the `dlx` form is processed.
6. Property tests over random path segments generate Windows reserved device names (`con`, `nul`, `com1`); `normalize_abs` rejects them (rule T5), so the tokenize law is only checked for segments that normalize.
7. T9 asks for a warning on 8.3 short names. Implemented as `ResolvedPath.short_name: bool`.

## 5. Proposed gate exit evidence

1. F1 to F35 and K1 to K25 pass as unit tests in the proof crate and the adapter-api crate, with the four hash vectors. Holds. The fingerprint implementation lives in the proof crate for now; it moves to the domain crate when that exists.
2. Property tests of section 2.6 pass for at least 10 000 cases each. Holds (six fingerprint properties and three token properties).
3. The `CRED_PARAMS`, `CRED_FLAGS` and launcher tables are recorded as data with an owner decision, and the fingerprint rules are written into the introduction as a specification (the AMS-Q20 recommendation). Not yet: `CRED_PARAMS` and `CRED_FLAGS` are Rust constants in the proof crate; the owner decision and the introduction text are open.
4. SPK-7 records which override variables and home locations each installed client honours (feeds GT-03). Not yet: belongs to SPK-7.
## 6. Sources (all read 2026-12-15)

- crates.io API: url 2.5.9, sha2 0.11.3, unicode-normalization 0.1.26, windows 0.101.0, dirs 7.0.0, known-folders 1.4.2, proptest 1.12.0.
- Pack documents: introduction sections 3.2, 3.4, 5; sourcecode INV-6, INV-23, INV-24, INV-36, TST-3 to TST-5, TST-8, TST-10, TST-11, TST-44.
- WHATWG URL Standard behaviour is cited from general knowledge and is marked for confirmation by P6-9; it was not fetched in this spike.
