# SPK-9 proof procedure

Status: run on 2026-12-15 on the reference host with rustc 1.100.1 (results, numbers and the corrections made to this procedure are in `results.md`; the proof code is `spikes/platform-store/crates/secrets-logging/`). The procedure text is kept as the plan that was executed; where it differs from what ran, `results.md` section "Procedure corrections made while running" lists the difference. Rules for every proof: use only sentinel values generated for the test (for example `AMS-SENTINEL-` plus a random hex string), never a real token, password or any client configuration under the user profile; scratch files live in a directory created in step 0; credential-store tests use a target-name prefix `AMS-SPIKE-` and delete every entry they create (verify with `cmdkey /list`, which lists target names only).

## 0. Setup

```powershell
$env:AMS_SPIKE_ROOT = Join-Path $env:TEMP ("ams-spk9-" + [guid]::NewGuid().ToString("N"))
New-Item -ItemType Directory -Path $env:AMS_SPIKE_ROOT | Out-Null
cargo new --lib spikes/spk-09-secrets-logging
```

`spikes/spk-09-secrets-logging/Cargo.toml`:

```toml
[dependencies]
secrecy = "0.10.3"
zeroize = "1.9.2"
regex = "1.13.2"
tracing = "0.1.45"
tracing-subscriber = { version = "0.3.24", features = ["fmt"] }
tracing-appender = "0.2.6"
keyring-core = "1.1.0"
windows-native-keyring-store = "1.1.0"
windows = { version = "0.101.0", features = [
  "Win32_Foundation", "Win32_Security_Credentials", "Win32_Security_Cryptography" ] }  # confirm feature names on docs.rs
serde_json = "1"      # confirm current version

[dev-dependencies]
trybuild = "1.0.127"
tempfile = "3.27.0"
```

If a feature name is rejected, record the correct one (this is the S5 result).

## S1 Credential Manager round trip

```rust
// sketch only; confirm API names in the pinned keyring-core and store crates
use keyring_core::{Entry, set_default_store};
set_default_store(windows_native_keyring_store::Store::new()?);
let e = Entry::new_with_modifiers("AMS-SPIKE-svc", "tester", &HashMap::from([("persistence", "Local")]))?;
e.set_password(&sentinel)?;           // sentinel is a random test value
assert_eq!(e.get_password()?, sentinel);
e.delete_credential()?;
```

Also: a 2,560-byte secret succeeds and a 2,561-byte secret fails with a mapped error code (the documented limit is 5*512 bytes); service `a.b` with user `c` versus service `a` with user `b.c` collide under the default delimiter (record it; the AMS rule is to forbid the delimiter); two threads accessing one entry (record flakiness the store documents).

## S2 Persistence label

While the S1 entry exists (add a pause), run `cmdkey /list:AMS-SPIKE*` and open Credential Manager (`control /name Microsoft.CredentialManager`). Record the persistence shown or the store's `persistence` attribute through its attribute API. Pass: `Local`, not `Enterprise`.

## S3 Same-user read

A second process started by the same user (the test binary re-run with an argument) reads the entry with the same target name. Record success. This documents the residual risk; it is expected to succeed.

## S4 DPAPI round trip

Using `CryptProtectData` with null prompt struct, flags 0, and a fixed optional entropy value: protect a 100 KiB random buffer, write to the scratch root, read back and `CryptUnprotectData` with the same entropy: equal bytes. Then (a) flip one byte of the file: unprotect must fail; (b) wrong entropy: must fail; (c) a second process of the same user decrypts it (expected success). Do not use `CRYPTPROTECT_LOCAL_MACHINE`.

## S5 Feature names and build

Build the proof crate in release mode; record the exact `windows` features needed for `CredWriteW`, `CredReadW`, `CryptProtectData`, `CryptUnprotectData`, and the build time and binary size of the proof crate with `windows` features versus the small `windows-dpapi` 0.2.0 crate.

## S6 Memory leak check

Create a `SecretString` from a sentinel, expose it once, drop it. Then dump the process memory (`procdump -ma` from Sysinternals if allowed on the machine, or a Rust test using `ReadProcessMemory` on its own process) and search for the sentinel bytes. Record: sentinel present or absent after drop, and the same for a `String` copy made by the test (the control). The document states exactly what zeroization achieves; no claim beyond this result.

## S7 Redaction adversarial suite

Build `Redactor` with a policy of sensitive keys (`token`, `secret`, `password`, `authorization`, `api_key`, `apikey`, `bearer`, `cookie`), patterns (URL user-info `scheme://user:pass@host`, `Bearer `/`Basic ` followed by a value, private key blocks, a few well-known token prefixes), then run planted-secret fixtures through each sink function:

| Fixture | Sink checks |
|---|---|
| Nested JSON: `{"servers":{"a":{"env":{"API_KEY":"<s>"},"headers":{"Authorization":"Bearer <s>"}}}}` | view model, raw view text, log field, diagnostics JSON |
| Command arguments array containing `--token=<s>` and `--token <s>` | argument list renderer, log, error text |
| URL `https://user:<s>@host/path?x=1` | URL renderer |
| Secret split across two lines or two array items | scanner on joined text |
| Secret with Unicode lookalikes or zero-width characters | record as expected false negative if it passes |
| Secret in an I/O error string produced by a fake error | error-to-code mapping drops the text |
| Clipboard payload builder and accessible-name builder (strings only; the toolkit behaviour is not tested here) | `RedactedText` in, no sentinel out |

Pass: zero sentinel bytes in any sink output for position-classified cases; list of every pattern-only miss as a documented false negative. Compile-fail tests with `trybuild`: passing `String` or `SecretString` to a function that takes `RedactedText` does not compile; `SensitiveText` has no `Serialize` (a `serde_json::to_string` call on it does not compile); `format!("{:?}", sensitive)` prints the marker.

## S8 Logging

1. Build the subscriber: `RollingFileAppender::builder().rotation(Rotation::DAILY).filename_prefix("ams").filename_suffix("log").max_log_files(8).build(dir)` wrapped by `tracing_appender::non_blocking`; keep the `WorkerGuard` in a named binding.
2. Rotation check: repeat with `Rotation::MINUTELY` and `max_log_files(3)`, emit one event per minute for 6 minutes (or construct appenders with different file names if the clock cannot be controlled), list the directory: at most `max_log_files` files remain; record whether the count can dip below the maximum as documented.
3. Flood: 1,000,000 events from 4 threads with the default queue; read the dropped-lines counter exposed by the non-blocking writer; record drops and that the process does not block. Repeat with backpressure configured (lossy off) and record the latency effect on the caller.
4. Guard flush: end the process normally and check the last event is in the file; end with `Stop-Process -Force` and record the lost tail (this is expected).
5. ACL: `icacls` of the log directory; compare with its parent. Pass: no broader read access than the user profile default.
6. Typed fields: a `log_event(code, &[SafeField])` helper; compile-fail test that a raw `&str` field cannot be passed; a `FormatFields` wrapper test that a planted secret passed through a deliberately unsafe path is rewritten and counted as a defect.

## S9 Panic hook

Install `std::panic::set_hook` that logs `{code: "panic", file, line, thread, incident_id}` and nothing from the payload. Cases: panic in a worker thread (UI keeps running and shows the incident id), panic in the main thread (process exits through the guard drop so the record is flushed; verify the record is in the log), `panic!("contains {sentinel}")`: the sentinel must not appear in the log or stderr from AMS code. Run with `RUST_BACKTRACE=1` set and record that no backtrace is written by AMS code.

## S10 Diagnostics bundle

1. Fixture: an in-memory model with planted secrets in (a) a path-like field, (b) a free-text warning string, (c) a nested value the allowlist should never include.
2. Build `DiagnosticsReport` from typed fields; serialize; run the final redactor check.
3. Expected: (a) path field was a token, no sentinel; (b) free text is not part of the report (only a code); (c) absent. Then deliberately add a field that carries a sentinel to prove the final check fails closed (no file written, stable error code returned).
4. Write the report to the scratch root through the SPK-3 atomic replace; byte-search the file for each sentinel; assert zero.
5. If zipping is wanted: create the archive with the `zip` crate, unpack to a second scratch folder, byte-search again.

## Cleanup

```powershell
cmdkey /list | Select-String "AMS-SPIKE"      # must show nothing
Remove-Item -Recurse -Force $env:AMS_SPIKE_ROOT
```

## Results template

| Proof | Date | Machine and Windows build | rustc and crate versions | Outcome | Evidence file |
|---|---|---|---|---|---|
| S1 | | | | | |
| S2 | | | | | |
| S3 | | | | | |
| S4 | | | | | |
| S5 | | | | | |
| S6 | | | | | |
| S7 | | | | | |
| S8 | | | | | |
| S9 | | | | | |
| S10 | | | | | |
