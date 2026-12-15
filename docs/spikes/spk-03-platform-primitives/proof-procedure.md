# SPK-3 proof procedure

Status: P1 to P12 run on 2026-12-15 and P13 to P16 on 2026-12-16 on the reference host with rustc 1.100.1 (results, numbers and the corrections made to this procedure are in `results.md`; the proof code is `spikes/platform-store/crates/platform-primitives/` and `spikes/platform-store/crates/slint-bridge/`). The version pins below resolved as written; `cap-fs-ext` "4" resolved to 4.0.3. The procedure text is kept as the plan that was executed; where it differs from what ran, `results.md` section "Procedure corrections made while running" lists the difference.

Rules for every proof: run non-elevated; use only the scratch directory created in step 0; never point a test at a real client configuration or any directory under the user profile other than the scratch directory (INV-37); record machine, Windows build (`winver`), `rustc --version` and `cargo tree` output with the results.

## 0. Setup (after SPK-2 installs the toolchain)

PowerShell, from the repository root:

```powershell
# scratch root for all proofs; removed at the end
$env:AMS_SPIKE_ROOT = Join-Path $env:TEMP ("ams-spk3-" + [guid]::NewGuid().ToString("N"))
New-Item -ItemType Directory -Path $env:AMS_SPIKE_ROOT | Out-Null
cargo new --lib spikes/spk-03-platform-primitives
```

`spikes/spk-03-platform-primitives/Cargo.toml` dependencies (dev proof crate only, not product code):

```toml
[dependencies]
cap-std = "4.0.3"
cap-fs-ext = "4"            # confirm major with `cargo search cap-fs-ext`
tempfile = "3.27.0"
dunce = "1.0.5"
process-wrap = { version = "11.1.0", features = ["std"] }
windows = { version = "0.101.0", features = [
  "Win32_Foundation", "Win32_Storage_FileSystem", "Win32_System_IO",
  "Win32_System_Threading", "Win32_System_JobObjects", "Win32_Security" ] }
crossbeam-channel = "0.5.17"

[dev-dependencies]
trybuild = "1"              # confirm current version
```

If a feature name is rejected, look it up on docs.rs for `windows` 0.101.0 and record the correction.

## P1 Junction and symlink escape (cap-std)

Arrange (PowerShell, creates links only inside the scratch root; a junction needs no elevation, a symlink needs Developer Mode or elevation, so record which one was available):

```powershell
$r = $env:AMS_SPIKE_ROOT
New-Item -ItemType Directory "$r\root","$r\outside" | Out-Null
Set-Content "$r\outside\secret.txt" "OUTSIDE-SENTINEL"
Set-Content "$r\root\inside.txt" "inside"
cmd /c mklink /J "$r\root\jlink" "$r\outside"          # junction out of root
cmd /c mklink /D "$r\root\slink" "$r\outside"          # directory symlink out of root (may fail without privilege)
cmd /c mklink    "$r\root\flink.txt" "$r\outside\secret.txt"   # file symlink (may fail)
```

Act, in Rust (`#[test]` using `cap_std::fs::Dir::open_ambient_dir(root, cap_std::ambient_authority())`):

1. `dir.read("inside.txt")` succeeds.
2. `dir.read("jlink/secret.txt")`, `dir.read("slink/secret.txt")`, `dir.read("flink.txt")` must each return an error and never `OUTSIDE-SENTINEL`.
3. `dir.open(r"..\outside\secret.txt")` returns an error (parent-directory component).
4. `dir.open(r"C:\Windows\win.ini")` returns an error (absolute path).
5. Repeat 2 with `cap_std::fs::OpenOptions::follow(FollowSymlinks::Yes)` and with `No` and record both outcomes.
6. Swap test: thread A loops `read("probe/secret.txt")` while thread B alternates `probe` between a real directory and a junction to `outside`, 10,000 iterations; the sentinel must never be returned.

Pass: no run returns the sentinel. Record the error kind for each so AMS can map them to stable codes.

## P2 Component validation (own layer)

Table-driven test over a validator `validate_component(&OsStr) -> Result<(), PathRejection>` and then a real open attempt of each accepted name:

| Input | Expected |
|---|---|
| `NUL`, `nul.txt`, `COM1`, `COM1.log`, `LPT9`, `CON` | rejected (reserved name) |
| `a:b`, `inside.txt:stream` | rejected (stream separator) |
| `name.` , `name ` | rejected (trailing period or space) |
| `` (empty), `.`, `..` | rejected |
| a 256-character component | rejected on length; confirm limit with `GetVolumeInformationW` `lpMaximumComponentLength` |
| `caf\u{e9}.txt` and `cafe\u{301}.txt` | both accepted and treated as different names; the test records that no normalization happened |
| root path containing spaces and non-ASCII (`C:\...\ro ot\f\u{fc}r`) | round trip read and write succeeds (TST-44) |

Also create `README~1` style short names: `fsutil 8dot3name query C:` then check whether `dir /x` shows an alias for a long name in the scratch root, and verify the alias opens the same file. Record whether the AMS layer should reject `~\d` components when 8.3 creation is enabled on the volume.

## P3 Reparse tag survey

For each of: normal file, directory, junction, directory symlink, file symlink, and (if present on the machine) an OneDrive or cloud placeholder file, print `std::fs::symlink_metadata(p)`: `file_type().is_symlink()`, `is_dir()`, `is_file()`, and `MetadataExt::file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT`. Then call `DeviceIoControl(FSCTL_GET_REPARSE_POINT)` to read the tag. Pass: a table of tag versus the std answer, proving or refuting that std misses non-name-surrogate tags. The AMS rule under test: any reparse bit set and tag not in {symlink, mount point} is refused for write and reported for read.

## P4 Case sensitivity

```powershell
fsutil.exe file queryCaseSensitiveInfo "$env:AMS_SPIKE_ROOT"
```

Record the default (expected: disabled). Do **not** change the flag (needs elevation, and the task rules forbid changing system settings). To test detection code, only call the query API (`NtQueryInformationFile` with the case-sensitive-info class, or `GetFileInformationByHandleEx` if the class is exposed; look up the exact class on the Windows driver kit documentation and record the URL) and confirm it reports "insensitive". Test the comparison key: `Foo.TXT` and `foo.txt` create and open the same file in the scratch root.

## P5 Long paths

1. Create a path of 280 characters under the scratch root using `\\?\`-prefixed `std::fs::create_dir_all` and write a file; read it back through `cap-std` `Dir` opened on a short ancestor.
2. Read `HKLM\SYSTEM\CurrentControlSet\Control\FileSystem\LongPathsEnabled` (read only) and record the value.
3. Build with and without a `longPathAware` manifest (`build.rs` using `embed-manifest` or `winresource`; record which crate was used and its version) and repeat 1 using a non-prefixed path.

Pass: a documented rule for which of the four combinations work, and the AMS decision (manifest on, verbatim paths for all internal calls).

## P6 Atomic replace matrix (the most important proof)

A helper executable `holder.exe` (same proof crate, second binary) opens a target file with a chosen share mode and access, sleeps until told to exit, and optionally holds a `LockFileEx` range. Targets live in the scratch root only.

Matrix: holder share mode in {`READ|WRITE|DELETE`, `READ|WRITE`, `0`} times holder access in {read, read-write} times operation in {`ReplaceFileW` (no flags, no backup), `MoveFileExW(REPLACE_EXISTING|WRITE_THROUGH)`, `std::fs::rename`, `tempfile::NamedTempFile::persist`} plus two special rows: holder has a `LockFileEx` exclusive range; target is read-only attribute.

Record for each cell: success or the Win32 error (`GetLastError`), whether the target content is old or new after the call, whether any temp file remains, whether the holder's open handle still reads old bytes, and whether the replaced file keeps its DACL (`icacls` before and after, use a file with a non-default but harmless ACL entry for the current user), creation time and a named stream (`Set-Content -Stream ams`).

Pass: for every failing cell the target is byte-identical to the original and the temp file is cleaned up or identified; `ReplaceFileW` preserves DACL, creation time and the stream; error codes are mappable to stable AMS codes. Decision output: keep `ReplaceFileW` primary, or switch to the rename fallback with the ACL copy step.

Also inject failure code 1176 and 1177 if reachable (for example, make the destination directory deny file creation for the replacement rename with `icacls` on a scratch directory only) and confirm recovery from a snapshot copy restores the exact bytes.

## P7 Directory flush

Open the scratch directory with `CreateFileW(FILE_FLAG_BACKUP_SEMANTICS, GENERIC_WRITE or GENERIC_READ)` and call `FlushFileBuffers` after a replace. Record success or the error. This only shows the call is allowed; durability under power loss cannot be proven here and the document must not claim it.

## P8 Locks

1. Process A: `OpenOptions::new().read(true).write(true).create(true).open(lock_path)` then `file.try_lock()`; hold until stdin closes.
2. Process B: `try_lock()` returns `TryLockError::WouldBlock`; after A exits, `try_lock()` succeeds (TST-45: release and re-acquire).
3. In process A, call `try_lock()` on a second handle of the same path: record the outcome (documented as unspecified for the same handle or clone).
4. Kill A with `Stop-Process -Force` while it holds the lock; time until B can lock (the documentation says release time depends on system resources).
5. With A holding the lock on the *lock file*, confirm an unrelated writer can still write the *target* file (the design does not lock targets).
6. Read the standard library source for `File::try_lock` on Windows (library/std/src/sys/fs/windows.rs) and record the byte range locked.
7. Repeat 1 and 2 with `fd-lock` 4.0.4 for comparison.

## P9 Process suite (TST-46)

Test child: a second binary `echo-args.exe` that prints each argument on its own line to stdout, a marker to stderr, reads `AMS_SENTINEL` from the environment, and exits with a code taken from argument 1. A third binary `spawner.exe` starts `echo-args.exe` as a grandchild that sleeps.

Cases: arguments `["a b", "ünï", "", "x\"y", "--flag=1 2"]` round-trip exactly; exit code 7 preserved; stdout and stderr separate; with `AMS_SENTINEL=SECRET` set in the parent and the runner using `env_clear()` plus allowlist, the child prints it absent; timeout of 500 ms against a sleeping child kills the child and the grandchild (check with `Get-Process` that neither remains); cancel token set after 200 ms kills the tree; a child writing 10 MiB to stdout triggers the output cap and kills the tree; spawn of a `.cmd` file with argument `a&calc` returns `InvalidInput` (or is rejected by the AMS allowlist) and no calculator starts (use a harmless marker file instead of `calc`: the `.cmd` echoes into a scratch file and the test asserts the second command never ran); break-away attempt: the grandchild calls `CreateProcess` with `CREATE_BREAKAWAY_FROM_JOB` and the test records that the job (without breakaway limits) denies or ignores it.

Also record whether `process-wrap`'s `JobObject` spawn succeeds when AMS itself is already inside a job (run the test from a terminal that places its children in a job, and from `cargo test`).

## P10 Limits measurement

Generate fixtures under the scratch root (10,000 and 100,000 files of 1 to 20 KiB, depth 6, plus a folder with a junction loop that the scanner must refuse). Measure on a release build: scan time, peak working set (`Get-Process` or `GetProcessMemoryInfo`), SHA-256 and BLAKE3 throughput (see SPK-4 H3), time from cancel request to stop. Fill the section 10 table with measured values and write the machine description next to it.

## P11 Slint bridge

Minimal window (SPK-1 skeleton) with a progress bar and a `Weak<MainWindow>`. A worker thread scans the 100,000-file fixture and sends progress every file. Variant A: call `upgrade_in_event_loop` per file. Variant B: coalesce to 20 Hz. Measure UI frame interval (a Slint timer ticking at 16 ms, logging gaps over 50 ms) for both, and peak queue growth. Variant C: tokio multi-thread runtime owned by the app doing the same scan in `spawn_blocking`, then cancel; record that cancel only takes effect at the cooperative check.

## P12 Read-only mode

1. `trybuild` compile-fail test: a function with signature `fn scan(root: &ReadRoot)` cannot call `root.replace(...)` and cannot construct `WriteRoot` without a `WriteAuthority`.
2. Runtime test: hash the entire scratch tree (path, size, mtime, content hash) before and after a full read-only scan with fake process and network ports that count calls. Pass: tree hash unchanged, zero process calls, zero network calls (TST-48).

## P13 to P16 (second pass, 2026-12-16)

Code: `spikes/platform-store/crates/platform-primitives/` (`src/ports.rs`, `src/port_bodies.rs`, `src/aclswap.rs`, `src/casefs.rs`). Each proof is a test file run with `cargo test --release -p platform-primitives --test <name> -- --nocapture --test-threads=1`; results are in `results.md`, section "Second pass".

- **P13 `p13_ports`** (AMS-Q9, TST-44, TST-45, TST-46, TST-48). Define the ports `FsPort`, `RunPort` and `NetPort` once, implement each with a fake and with the Windows implementation, and write each test body once as a generic function over the ports. Run every body twice, with the fake and with the real implementation. Pass: all eight runs pass; a fake or a real implementation with its escape check removed makes the TST-44 body fail (negative control). The root of the real filesystem has spaces and non-ASCII characters and sits beside a file outside the root.
- **P14 `p14_modegate`** (AMS-Q41). Wrap the ports in `Gated<P>` with a shared `ModeGate` that starts read-only. Pass: in read-only mode `write_new`, `replace`, `lock_exclusive`, `run` and `get` return `ReadOnly`, no call reaches a wrapped implementation, the tree digest is unchanged and reads pass; after the mode switch hands out a `WriteAuthority` the same calls work; `deny_writes()` takes effect again at once; four writer threads land no write after the flip.
- **P15 `p15_rename_acl`** (AMS-Q33 atomic replace fallback). Make a target with an explicit ACE for the built-in Users group (`icacls <file> /grant *S-1-5-32-545:(R)`), a creation time in 2020 and a named stream; replace it with `ReplaceFileW`, `MoveFileExW`, `std::fs::rename` and with `rename_replace_with_acl`, once with another reader open and once without. Compare the DACL as an SDDL string, the explicit ACE, the creation time and the stream. Pass: the fallback keeps the DACL and the creation time; the plain rename loses the explicit ACE; a rename that fails changes nothing.
- **P16 `p16_case_sensitive`** (AMS-Q33 case rule). Query `FileCaseSensitiveInfo` on a default directory (expect 0). Then, on an empty scratch directory only, try to set the flag; if the host refuses without elevation, record the proof as blocked. If it succeeds, check detection, two files that differ only by case, inheritance by a new subdirectory, and that the parent is unaffected.

## Cleanup

```powershell
Remove-Item -Recurse -Force $env:AMS_SPIKE_ROOT   # only after confirming the path is the scratch path created in step 0
```

Junctions: remove them with `cmd /c rmdir "$r\root\jlink"` first, so that recursive deletion never follows the link into `outside`.

## Results template

| Proof | Date | Machine and Windows build | rustc | Outcome | Evidence file |
|---|---|---|---|---|---|
| P1 | | | | | |
| P2 | | | | | |
| P3 | | | | | |
| P4 | | | | | |
| P5 | | | | | |
| P6 | | | | | |
| P7 | | | | | |
| P8 | | | | | |
| P9 | | | | | |
| P10 | | | | | |
| P11 | | | | | |
| P12 | | | | | |
