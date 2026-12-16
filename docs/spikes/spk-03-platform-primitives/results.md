# SPK-3 hands-on results (platform primitives)

Date of the runs: 2026-12-15 (P1 to P12) and 2026-12-16 (P13 to P16, section "Second pass"; P17 and P18, section "Third pass"). Every proof ran non-elevated (medium integrity) against scratch directories created under `%TEMP%`, with no client configuration and no directory under the user profile used as a test target.

## Environment

| Item | Value |
|---|---|
| Host | The reference host: Windows 11 Pro 23H2 (build 22631) x64, 8-core AMD Ryzen 7 6800H laptop CPU (16 logical processors), integrated AMD Radeon GPU, 24 GB RAM. Display scale does not affect any SPK-3 result except P11 (see there). |
| Toolchain | rustc 1.100.1 (20ddd0171 2026-11-25), cargo 1.100.1, `stable-x86_64-pc-windows-msvc`, Visual Studio Build Tools 2022 (MSVC 1944) |
| Code | `spikes/platform-store/` (one Cargo workspace for SPK-3, SPK-4 and SPK-9), crates `platform-primitives` and `slint-bridge`; `Cargo.lock` is kept |
| Crates actually used | `cap-std` 4.0.3, `cap-fs-ext` 4.0.3, `tempfile` 3.27.0, `dunce` 1.0.5, `process-wrap` 11.1.0 (features `std`, `creation-flags`, `kill-on-drop`, `job-object`), `fd-lock` 4.0.4, `windows` 0.101.0, `crossbeam-channel` 0.5.17, `sha2` 0.11.3, `blake3` 1.8.9, `embed-manifest` 1.5.1, `trybuild` 1.0.127, `slint` 1.19.1, `tokio` 1.54.2 |
| `windows` features that compiled everything | `Win32_Foundation`, `Win32_Storage_FileSystem`, `Win32_System_IO`, `Win32_System_Ioctl`, `Win32_System_Threading`, `Win32_System_JobObjects`, `Win32_Security`, `Win32_System_ProcessStatus`, `Win32_System_WindowsProgramming`, `Win32_System_Diagnostics_ToolHelp`, `Win32_System_Registry` (the last three were declared but not needed) |
| System facts read | `LongPathsEnabled` = 1; 8.3 name creation per volume (`fsutil behavior query disable8dot3` = 2, the default); NTFS volume; directory and file symbolic links could be created without elevation |

Command used for each proof (from `spikes/platform-store/`): `cargo test --release -p platform-primitives --test <file> -- --nocapture --test-threads=1`. Test files: `p1_p5_fs`, `p6_p7_replace`, `p8_locks`, `p9_process`, `p10_limits` (ignored by default, run with `-- --ignored`), `p12_readonly`. P11 is the `slint-bridge` binary. The whole non-ignored suite passed in one run.

## Results table

| Proof | Outcome | Key evidence |
|---|---|---|
| P1 junction and symlink escape | **pass** | 0 sentinel leaks in every variant; swap test 10,000 iterations, 0 leaks |
| P2 component validation | **pass** | 18-row table plus length limit 255 confirmed; cap-std alone accepts `name.`, `name ` and `file:stream` |
| P3 reparse tag survey | **pass** (cloud placeholder row partial) | `is_symlink()` is false and cap-std reads through AF_UNIX, FIFO and AppExecLink tags |
| P4 case sensitivity | **pass** (case-sensitive directory path not exercised) | default disabled, API class 23 reports flag 0, `Foo.TXT` and `foo.txt` are one file |
| P5 long paths | **partial** | registry value 1 on the host; the two combinations with the registry value 0 are blocked (needs elevation) |
| P6 atomic replace matrix | **pass** (injection of 1176 and 1177 partial) | `ReplaceFileW` wins every cell that another primitive can win and keeps DACL, creation time and stream |
| P7 directory flush | **pass** | `FlushFileBuffers` on a directory handle succeeds; no durability claim |
| P8 locks | **pass** | cross-process `WouldBlock`, re-acquire after exit and after kill, whole-file range |
| P9 process suite | **pass** | tree kill on timeout (507 ms), cancel (211 ms) and output cap (30 ms); environment allowlist; `.cmd` arguments |
| P10 limits | **pass** | 100,000 files: scan 0.9 s (std) and 2.6 s (cap-std), 20 MiB peak working set |
| P11 Slint bridge | **pass** | per-file events: 61.6 s and queue 2,569; coalesced to 20 Hz: 7.5 s and queue 21 |
| P12 read-only mode | **pass** | 3 compile-fail cases; tree hash unchanged, 0 process and 0 network calls |

## P1 Junction, symlink and file symlink escape (cap-std 4.0.3)

Arrange: `root\{inside.txt, jlink (junction to outside), slink (directory symlink), flink.txt (file symlink)}` and `outside\secret.txt` holding `OUTSIDE-SENTINEL`. All three link kinds were created without elevation (junction through `FSCTL_SET_REPARSE_POINT`, symlinks through `std::os::windows::fs`).

| Case | Result |
|---|---|
| `dir.read("inside.txt")` | 6 bytes read |
| read through `jlink`, `slink`, `flink.txt` | `PermissionDenied` (no OS code) for the directory links and the file link; no sentinel |
| `open_dir("jlink")`, `open_dir("slink")` | `PermissionDenied` |
| `open` with a parent-directory component (`..` followed by a backslash, and followed by a slash) leading to the outside file | `PermissionDenied` |
| `open` with an absolute path (a system file, and the absolute path of the outside file) | `PermissionDenied` |
| `OpenOptions::follow(Yes)`: junction, dir symlink, file symlink | all three `PermissionDenied`; `inside.txt` opens |
| `OpenOptions::follow(No)`: junction, dir symlink | `PermissionDenied`; file symlink: OS error 681 (`ERROR_STOPPED_ON_SYMLINK`); `inside.txt` opens |
| junction that stays inside the root (`inner_j` to `realdir`) | `PermissionDenied`: cap-std refuses every junction, including harmless ones |
| swap test, 10,000 iterations of `probe` alternating between a real directory and a junction to `outside` while another thread reads `probe/secret.txt` | 8.6 s; 2,616 junction states reached; reads of the real file 3,975; errors 29,734 (`NotFound` 25,914, sharing violation os 32: 2,421, os 4390: 824, os 1921 `FilesystemLoop`: 219, `PermissionDenied` os 5: 284 and no code: 72); **sentinel returned 0 times** |
| final-path check (recommendation part 3): handle opened through cap-std, `GetFinalPathNameByHandleW` | begins with `\\?\`; after stripping the prefix and lower-casing it starts with the expected root |

Pass condition (no run returns the sentinel) held. Error kinds to map to stable codes: `PermissionDenied` without OS code (escape or link refused), os 681 (follow off on a file symlink), `NotFound`, os 32, os 4390 and os 1921 during races.

## P2 Component validation

`validate_component` (in `src/fsx.rs`) matched all expected rows: `NUL`, `nul.txt`, `COM1`, `COM1.log`, `LPT9`, `CON` reserved; `a:b`, `inside.txt:stream` stream separator; `name.` and `name ` trailing period or space; empty, `.`, `..` rejected; a 256-character component rejected (255 accepted); NFC `caf\u{e9}.txt` and NFD `cafe\u{301}.txt` both accepted. `GetVolumeInformationW` reports `lpMaximumComponentLength` = 255.

What the OS and cap-std do with the rejected names (why the validator is needed):

| Input to `Dir::write` | Result |
|---|---|
| `nul.txt`, `COM1` | `NotFound` (os 2); no device opened, no file created |
| `name.`, `name ` | **created**; the directory then lists `name.` and `name ` as two entries that Win32 tools cannot open |
| `inside.txt:stream` | **succeeds**, writing the alternate data stream of `inside.txt` (invisible in the listing) |
| `a:b` | `PermissionDenied` |
| 256-character name | `InvalidFilename` (os 123) |

Other results: NFC and NFD files created through cap-std stay two distinct entries with different content (no normalization); `host.txt:ams` written and read back through both `std::fs` and cap-std (so `:` must be rejected by AMS); a root with spaces and non-ASCII characters (`ro ot\f\u{fc}r \u{65e5}\u{672c}`) round-trips write and read (TST-44). 8.3 names: `fsutil 8dot3name query C:` needs elevation (`Access is denied`, exit 1), so `fsutil behavior query disable8dot3` was used (value 2, per volume); `dir /x` shows `LONGFI~1.TXT` for `LongFileNameExample.txt`, and that alias opens through cap-std and returns the same content. The validator therefore rejects any component with `~` followed by a digit (`ShortNameAlias`), which also rejects a legitimate name such as `x~1.txt` (fail closed).

## P3 Reparse tag survey

| Object | `is_symlink()` | `is_dir()` | `is_file()` | Reparse bit | Tag | AMS "unknown reparse" rule | cap-std read |
|---|---|---|---|---|---|---|---|
| normal file | false | false | true | no | none | no | read |
| directory | false | true | false | no | none | no | opened |
| junction | true | false | false | yes | `0xA0000003` | no (known) | `PermissionDenied` |
| directory symlink | true | false | false | yes | `0xA000000C` | no (known) | `PermissionDenied` |
| file symlink | true | false | false | yes | `0xA000000C` | no (known) | `PermissionDenied` |
| AF_UNIX tag (synthetic) | **false** | false | **true** | yes | `0x80000023` | **yes** | read 0 bytes |
| LX_FIFO tag (synthetic) | **false** | false | **true** | yes | `0x80000024` | **yes** | read 0 bytes |
| AppExecLink tag (synthetic) | **false** | false | **true** | yes | `0x8000001B` | **yes** | read 0 bytes |

The std name-surrogate test misses non-name-surrogate tags, and cap-std opens them as ordinary files, so the AMS rule "reparse bit set and tag not in {symlink, mount point} is refused for write and reported for read" is needed and works as written. Limits of this table: no OneDrive or other cloud placeholder file exists in the scratch root, so the cloud row is covered only by the synthetic tag `0x9000601A`; with minimal data it produced a file that `symlink_metadata` could not read (os 363, "cloud file metadata is corrupt") and that `del`, `Remove-Item`, `rmdir /s` and `fsutil reparsepoint delete` could not remove (the same error). A helper that called `CreateFileW` with `DELETE` access and `FILE_FLAG_DELETE_ON_CLOSE` removed the leftovers (the first call with `FILE_FLAG_OPEN_REPARSE_POINT` failed with 363, the second reported os 2, and the entries were gone afterwards). That tag is not created by the committed test. A third-party GUID-layout tag (`0x1234`) was rejected by the file system with os 4392 and could not be tested.

## P4 Case sensitivity

`fsutil file queryCaseSensitiveInfo` on the scratch root: "Case sensitive attribute ... is disabled". The query API that works without elevation is `GetFileInformationByHandleEx` with class `FileCaseSensitiveInfo` (23) and `FILE_CASE_SENSITIVE_INFO`: `Flags` = 0 (bit 0 is the case-sensitive flag). Creating `Foo.TXT` and opening `foo.txt` reaches the same file; the second write through `foo.txt` succeeded and the directory lists one entry, `Foo.TXT`. A case-sensitive directory was not created (needs elevation and the flag change is a system setting), so detection of a "sensitive" answer is untested.

## P5 Long paths

| Registry `LongPathsEnabled` | Manifest `longPathAware` | Call | Result |
|---|---|---|---|
| 1 (host value) | yes (`embed-manifest` 1.5.1, `new_manifest(..).long_path_aware(Setting::Enabled)`) | `CreateDirectoryW` chain to 309 characters, `CreateFileW` at 315, `std::fs::write` with no prefix | all succeed |
| 1 | no | `CreateDirectoryW` without prefix | fails at a 255-character path with Win32 error 206 (`ERROR_FILENAME_EXCED_RANGE`) |
| 1 | no | `std::fs` (any path) | works: std adds the `\\?\` prefix itself for long absolute paths; `read_to_string` of a 290-character path succeeded |
| any | any | `\\?\` verbatim path through `std::fs::create_dir_all` and `write` | succeeds; cap-std reads the file back from a short ancestor with a 229-character relative path |
| 0 | yes or no | all | **blocked**: setting the value needs elevation and changes a system setting |

Decision supported: manifest on, and verbatim paths for every internal call. The external tool `fc /b` could not open the 390-character path (H7 of SPK-4), which shows that child tools do not inherit this.

## P6 Atomic replace matrix

Holder is a second process (`holder.exe`) that opens the target with the given share mode and access and answers `reread` over stdin. Replacement content `NEW`, target content `OLD`. "OK" means the call returned success.

| Holder (share / access) | `ReplaceFileW` | `MoveFileExW` replace + write-through | `std::fs::rename` | `NamedTempFile::persist` |
|---|---|---|---|---|
| read+write+delete, read | **OK** | fail, 5 | **OK** | fail, 5 |
| read+write+delete, read-write | **OK** | fail, 5 | **OK** | fail, 5 |
| read+write (no delete), either access | fail, 32 | fail, 5 | fail, 5 | fail, 5 |
| none (0), either access | fail, 32 | fail, 5 | fail, 5 | fail, 5 |
| read+write+delete, read-write, plus `LockFileEx` exclusive range of 4,096 bytes | **OK** | fail, 5 | **OK** | fail, 5 |
| no holder, target has the read-only attribute | fail, 5 | fail, 5 | fail, 5 | fail, 5 |
| no holder (control) | OK | OK | OK | OK |

Numbers are Win32 errors: 5 `ERROR_ACCESS_DENIED`, 32 `ERROR_SHARING_VIOLATION`. In every failing cell the target stayed byte-identical (`OLD`), the holder still read `OLD`, and the replacement temp file remained (`repl.tmp`, or the `.tmpXXXX` file that `persist` returns inside the error and deletes on drop). In every OK cell the holder's open handle still read `OLD` after the call.

Metadata after a successful replace (target had an explicit deny ACE for the Guests group, creation time set to 2020-01-02, and a named stream `ams`):

| Operation | DACL identical (explicit ACE kept) | Creation time kept | Named stream kept |
|---|---|---|---|
| `ReplaceFileW` | **yes** | **yes** | **yes** |
| `MoveFileExW` | no (inherited ACL of the new file) | no | no |
| `std::fs::rename` | no | no | no |
| `persist` | no | no | no |

Injection of the partial states 1176 and 1177: not reached. Six ACL variants on a scratch directory (deny add-file and add-subdirectory on the directory; deny delete-child on the directory; deny DELETE on the target; deny DELETE on the replacement; deny DELETE on the replacement plus delete-child on the directory; deny write-data on the target) gave `ReplaceFileW` results of os 2, success, os 5, os 5, os 5 and success. In each failing variant the target kept `OLD` after the ACLs were reset, and writing the snapshot copy back through a fresh temp file and `ReplaceFileW` (or the no-clobber move) restored the exact bytes in all six. The recovery path is therefore exercised, the 1176 and 1177 states themselves were not observed.

Timing for a 4 KiB target (300 iterations each, release build, other builds running on the host during the first run): `ReplaceFileW` median 1.0 to 1.4 ms and p95 1.4 to 1.8 ms (1.5 to 1.7 ms median with `sync_all` of the temp file first); `MoveFileExW` median 0.7 ms (1.5 ms with sync); `std::fs::rename` 0.2 ms (0.9 ms with sync); `persist` 0.4 ms (1.2 ms with sync). The first run showed one `ReplaceFileW` series with p95 103 ms and max 444 ms while other builds were running; two reruns did not reproduce it (p95 1.4 and 1.8 ms, max 21 ms), so treat 100 ms as the observed worst case under load.

Pass condition: every failing cell left the original bytes and the temp file is identified; `ReplaceFileW` preserves DACL, creation time and stream; error codes map to stable AMS codes (5 and 32 above). Decision output: keep `ReplaceFileW` primary. `std::fs::rename` succeeds in the same open-handle situations but loses DACL, creation time and stream, so it needs the ACL copy step from the fallback text if ever used; that copy step was not built or tested.

## P7 Directory flush

`CreateFileW(dir, GENERIC_READ|GENERIC_WRITE, FILE_FLAG_BACKUP_SEMANTICS)` then `FlushFileBuffers` after each of 300 `ReplaceFileW` calls: always success, median 0.35 to 0.42 ms, p95 0.6 to 0.8 ms, max 3.2 ms. This only shows that the call is permitted; durability under power loss is not claimed.

## P8 Locks

| Check | `std::fs::File::try_lock` | `fd-lock` 4.0.4 `try_write` |
|---|---|---|
| A holds, B tries | `WouldBlock` | `WouldBlock` |
| A exits normally, B tries | locked (49.8 ms after the exit, first poll) | locked (79.2 ms) |
| A killed with `TerminateProcess` while holding | process gone in 6.7 ms, B locked 77.9 ms after the kill | gone in 10.9 ms, B locked 32.5 ms after |
| A takes a second handle of the same path and calls `try_lock` | `WouldBlock` | not tested |
| A calls `try_lock` on a `try_clone` of its handle | `WouldBlock` | not tested |
| A calls `unlock()` while alive, B tries | locked | not tested |
| Unrelated writer writes the target file while A holds the lock file | success | success |
| Another process reads the lock file | os 33 `ERROR_LOCK_VIOLATION` | os 33 |
| Another process writes the lock file at offset 0 / at offset 2^40 | os 33 / os 33 | os 33 / os 112 (disk full, i.e. not blocked) |

Standard library source (rust-lang/rust tag 1.100.1, `library/std/src/sys/fs/windows.rs`): `try_lock` calls `LockFileEx(handle, LOCKFILE_EXCLUSIVE_LOCK | LOCKFILE_FAIL_IMMEDIATELY, 0, u32::MAX, u32::MAX, ...)`, so the locked range is offset 0, length 2^64 - 1 (the whole file and beyond); `ERROR_LOCK_VIOLATION` becomes `TryLockError::WouldBlock`. The offset 2^40 write result agrees. `fd-lock` locks a shorter range: its lock does not block a write at offset 2^40 although it blocks offset 0. Because the lock is mandatory against other processes' reads and writes of the lock file, a lock file must hold no data and must not be the file anyone else reads.

## P9 Process suite (TST-46)

Test children: `echo-args.exe` (prints `ARG:` lines, the value of `AMS_SENTINEL` or `ABSENT`, its pid, and a marker to stderr; modes `exit:N`, `sleep:MS`, `flood:BYTES`) and `spawner.exe` (starts `echo-args` as a grandchild, with or without `CREATE_BREAKAWAY_FROM_JOB`, or puts itself in a job first). Runner: `process-wrap` `CommandWrap` with `JobObject`, `CreationFlags(CREATE_NO_WINDOW)` and `KillOnDrop`, `env_clear` plus an allowlist (`SystemRoot`), null stdin, two bounded reader threads, a waiter thread, kill through `JobObjectHandle::terminate`.

| Case | Result |
|---|---|
| 8 arguments (`a b`, `\u{f1}\u{fc}\u{e9}`, empty string, `x"y`, `--flag=1 2`, `back\slash\`, `tail\"q`, CJK plus emoji) | identical on the child side |
| exit code 7 | `Some(7)` |
| stdout and stderr | separate (stderr marker only on stderr) |
| `AMS_SENTINEL=SECRET` in the parent | runner child: `ABSENT`; control child with default inheritance: `SECRET`. Allowlist name `ams_sentinel` reached the child as `AMS_SENTINEL` (names are case-insensitive) |
| timeout 500 ms against a spawner with a sleeping grandchild | stop `Timeout` after 507 ms, kill to wait 2.8 ms, spawner and grandchild both gone (checked by pid) |
| cancel token set after 200 ms | stop `Cancelled` after 211 ms, kill to wait 1.9 ms, both processes gone |
| child writes 10 MiB, stdout cap 1 MiB | stop `OutputLimit` after 30 ms with exactly 1,048,576 bytes captured, child gone |
| `.cmd` file with argument `a&echo PWNED>"<marker>"` (std `Command`, Rust 1.100.1) | spawn succeeds, the batch file receives the whole text inside quotes, the second command **did not run** (marker absent). A quote followed by `&`, `%PATH%` and `a^&b` behave the same (quoted, no second command). An argument containing a newline returns `InvalidInput` at spawn. The same argument through the runner: exit 0, no marker. |
| control with `raw_arg("echo hi&echo PWNED>...")` | the second command ran (marker present): the risk exists only when escaping is bypassed |
| grandchild with `CREATE_BREAKAWAY_FROM_JOB` inside the runner's job | spawn denied: os error 5 |
| runner spawned from a process already inside a job | succeeds. The `cargo test` process itself was already in a job (`IsProcessInJob` true) and the runner worked; a spawner that created its own job (no breakaway rights) and assigned itself first also worked |

Corrections to the written expectation: std does not return `InvalidInput` for `&`; it quotes the argument so the shell does not interpret it. `InvalidInput` appeared for the newline case. AMS keeps its argument allowlist for `.cmd` targets regardless, because the protection depends on the standard library version.

## P10 Limits measurement (release build, warm file cache)

Fixture: depth 6 (4,096 leaf directories), files 1 to 20 KiB of pseudo-random bytes, one junction loop to the root that the scanner refuses (`links_refused` = 1 in every run).

| Measurement | 10,000 files (102.3 MiB) | 100,000 files (1,026.2 MiB) |
|---|---|---|
| Fixture generation | 7.0 s | 162.2 s |
| Scan with `std::fs`, run 1 / run 2 | 626 ms / 440 ms | 1.22 s / 0.89 s |
| Scan with cap-std handle-relative walk | 1.53 s | 2.60 s |
| Peak working set after the scans | 6 MiB | 20 MiB |
| Entry limit 1,000 | `entry limit` error | `entry limit` error |
| Depth limit 3 | sees 0 files, 85 directories (files are at depth 6) | same |
| Read and SHA-256, 64 KiB buffer / 1 MiB buffer | 117 / 126 MiB/s | 45 / 84 MiB/s |
| Read and BLAKE3 (one thread), 64 KiB / 1 MiB buffer | 129 / 122 MiB/s | 101 / 190 MiB/s |
| Cancel requested 100 ms into scan plus hash: time to stop | 133 microseconds (95 files seen) | 13 microseconds (2,021 files seen) |

The hashing rows include opening 10,000 or 100,000 files, so they measure per-file cost more than CPU speed (pure hash CPU rates are in SPK-4 H3); the 64 KiB run of the 100,000-file set came first and probably ran on a colder file cache than the later runs. The file cache state matters a great deal: the first run of the Slint probe over a cold copy of the same fixture needed 186 s to read and hash it, against 7.5 s with a warm cache (possible real-time scanning of freshly read files was not checked).

## P11 Slint bridge (Slint 1.19.1, default features, Windows)

Probe: `slint-bridge <variant> <fixture>`. A window with a progress bar and a 16 ms `slint::Timer` that logs gaps. A worker scans the 100,000-file fixture and reads and hashes every file with SHA-256. Display scale on the reference host was not changed for this run and does not enter the numbers.

| Variant | Worker time | Events sent | Peak queue (sent minus processed, sampled per tick) | Timer median / p99 / max gap | Gaps over 50 ms |
|---|---|---|---|---|---|
| idle (10 s, no worker) | n/a | 0 | 0 | 16.4 / 43.3 / 608 ms | 3 |
| A: `upgrade_in_event_loop` per file | 61.6 s | 100,000 | **2,569** | 16.3 / 19.9 / 1,068 ms | 3 |
| B: coalesced to 20 Hz (at most one event per 50 ms) | 7.5 s | 146 | 11 | 16.3 / 17.2 / 521 ms | 1 |
| C: tokio multi-thread runtime owned by the app, `spawn_blocking` scan, cancel after 2 s | 2.0 s (cancelled) | 40 | 13 | 16.3 / 628 / 628 ms | 1 |

The large maxima in every row (idle too) are the first tick, which includes window creation; after it the timer held 16.3 ms in all variants. Variant A did not starve the UI in this run (3 gaps over 50 ms, as in the idle run), but it grew the queue to 2,569 pending closures and made the worker 8 times slower than B because each event waits on the loop. Variant C: cancel took effect at the cooperative check within 87 microseconds of the request; a `spawn_blocking` loop without a cooperative check that was `abort()`ed at 426 iterations kept running (842 iterations 500 ms later), confirming that abort does not stop blocking work. A first attempt that ran variant A on a cold copy of the fixture did not finish within 15 minutes of waiting; the probe now has a watchdog (`AMS_BRIDGE_TIMEOUT`, default 120 s) and the runs above were made with warm caches.

## P12 Read-only mode (TST-48)

1. `trybuild` compile-fail, 3 cases, all failing to compile with the expected errors: `root.replace(...)` on a `&ReadRoot` (E0599, no method), constructing `WriteAuthority(())` outside its module (E0423, private field), `WriteRoot::open(path)` without an authority (E0061, missing argument).
2. Runtime: a read-only scan of 101 files through `ReadRoot` (cap-std) left the tree hash (path, size, mtime, content hash) unchanged; the fake process and network ports recorded 0 calls each. Control: after one `WriteRoot::replace` the tree hash differed.
3. Not built: the runtime `ModeGate` that the recommendation names as defence in depth.

## Second pass (2026-12-16): the same bodies against a fake and the real ports, `ModeGate`, rename fallback, case-sensitive directory

Host: the reference host, as above (non-elevated, medium integrity; `IsInRole(Administrator)` was false). Toolchain: rustc 1.100.1, cargo 1.100.1. New `windows` feature `Win32_Security_Authorization` (windows 0.101.0). No other crate was added. Every test ran against a scratch folder under `%TEMP%`. Code (all under `spikes/platform-store/crates/platform-primitives/`): `src/ports.rs` (the traits `FsPort`, `RunPort`, `NetPort`, the real `RealFs` and `RealRun`, the fakes `FakeFs`, `FakeRun`, `FakeNet`, the wrappers `Counting` and `Gated`, and `ModeGate`), `src/port_bodies.rs` (the shared test bodies), `src/aclswap.rs`, `src/casefs.rs`, tests `p13_ports.rs`, `p14_modegate.rs`, `p15_rename_acl.rs`, `p16_case_sensitive.rs`. Command for each: `cargo test --release -p platform-primitives --test <name> -- --nocapture --test-threads=1`.

| Proof | Outcome | Observed |
|---|---|---|
| P13.1 TST-44 body (bounded read and write, `..` escape) | **pass** with `FakeFs` and with `RealFs` | one function `tst44_bounded_read_write<F: FsPort>` is called unchanged with both. It writes under `sub dir/für 日本/note é.txt`, reads it back, lists it, refuses a second create (`AlreadyExists`), refuses a read over the limit (`TooLarge`), and refuses 7 escape forms (a parent-directory component at the start, in the middle and with a backslash separator, a leading `/`, a leading `\`, an absolute drive path and a drive-relative `C:x`) and the stream form `a.txt:ams` with stable codes (`Escape`, `InvalidName`). `RealFs` is rooted at `ro ot\über 日本` with a file placed outside the root; nothing was created by the rejected calls |
| P13.2 TST-45 body (same-directory temporary write, replace, lock contention, cleanup) | **pass** with both | `RealFs::replace` writes `.ams-tmp-<pid>-<n>` in the target's directory, `sync_all`, then `ReplaceFileW` for an existing target or `MoveFileExW` without replace for a missing one. Replacing over a directory fails, leaves the tree digest unchanged and no temporary file. Second exclusive lock on the same name returns `Locked`; a different name locks independently; release then reacquire works; lock files (`.ams-lock-*`, `File::try_lock`) are hidden from `list` |
| P13.3 TST-46 body (process) | **pass** with `FakeRun` and with `RealRun` (job-object runner) | 7 arguments including empty, quote, backslash, non-ASCII and emoji preserved; exit code 7 preserved; stdout and stderr separate; `AMS_SENTINEL` set in the parent is absent in the child; `sleep:60000` with a 400 ms timeout returns `Timeout` within 10 s and the pid is gone 200 ms later; cancellation after 250 ms returns `Cancelled` and the pid is gone. `FakeRun` emulates the `echo-args` helper from the declared environment and never starts a process |
| P13.4 TST-48 body (read-only purity) | **pass** with `FakeFs`+`FakeRun`+`FakeNet` and with `RealFs`+`RealRun`+`FakeNet` | a scan of 30 files through `FsPort::list` and `read` leaves the tree digest unchanged; process calls 0 and network calls 0 (counted by `Counting`); control: one `replace` changes the digest |
| P13.5 negative controls | **pass** | `FakeFs::without_lexical_check()` makes the TST-44 body fail (a read that climbs out of the root returns `NotFound`, expected `Escape`); `RealFs::without_lexical_check()` also fails it (cap-std alone still refuses the escape, but with `Io(-1)` instead of the stable `Escape`). A body that cannot fail would prove nothing |
| P14.1 `ModeGate` cycle | **pass** over the fake ports and over `RealFs`+`RealRun` | the gate starts read-only. In read-only mode `write_new`, `replace`, `lock_exclusive`, `run` and `get` return `ReadOnly`, none reaches the wrapped implementation (call counters 0, tree digest unchanged), and `read`, `list` and a scan pass through. After `allow_writes(&WriteAuthority)` the write and the network call succeed and the digest changes; after `deny_writes()` the next write is refused again and the file keeps the version-2 bytes |
| P14.2 flip under concurrency | **pass** | 4 writer threads (`RealFs`, each call preceded by a read of an "already flipped" flag) wrote 35 files in 300 ms, the main thread called `deny_writes()`, 300 ms later 0 writes had landed after the flip. Limits: the gate is an `AtomicU8` with `SeqCst`; a write that was inside the inner call when the flip happened is allowed to finish |
| P15 rename fallback with ACL copy | **pass** | table below |
| P16.1 default directory | **pass** | `GetFileInformationByHandleEx(FileCaseSensitiveInfo)` reports 0; `Foo.TXT` then `foo.txt` is one entry |
| P16.2 case-sensitive directory | **pass, no elevation needed on the reference host** | `fsutil file setCaseSensitiveInfo <empty scratch dir> enable` and the API call `SetFileInformationByHandle(FileCaseSensitiveInfo)` both succeeded with a standard (non-administrator) token on an empty directory the user owns. Detection returns true; `FOO` and `foo` are two entries with different contents; `name_key("FOO", true) != name_key("foo", true)` while the default key folds them |
| P16.3 to P16.5 | **pass** | a new subdirectory of a case-sensitive directory is case-sensitive (flag inherited); the parent scratch folder stays insensitive; clearing the flag on a non-empty directory fails with os error 424 (the file system refuses; the code was not looked up further) |

P15 table (target: content OLD, an explicit ACE for the built-in Users group added with `icacls /grant *S-1-5-32-545:(R)`, creation time set to 2020-01-01, named stream `:ams`; replacement: content NEW, default inherited ACL; DACL compared as an SDDL string read with `GetNamedSecurityInfoW`; SIDs are not recorded here):

| Primitive and situation | Result | Content after | DACL identical | Explicit ACE kept | Creation time kept | Named stream kept |
|---|---|---|---|---|---|---|
| `ReplaceFileW` (primary), another reader open | ok | NEW | yes | yes | yes | yes |
| `ReplaceFileW`, no reader | ok | NEW | yes | yes | yes | yes |
| `MoveFileExW` replace, another reader open | os 5 | OLD (unchanged) | n/a | n/a | n/a | n/a |
| `MoveFileExW` replace, no reader | ok | NEW | no | no | no | no |
| `std::fs::rename`, another reader open | ok | NEW | no | no | yes (NTFS tunneling, see below) | no |
| `std::fs::rename`, no reader | ok | NEW | no | no | no | no |
| rename plus `rename_replace_with_acl` (DACL and creation-time copy), reader open | ok, `acl_restored` and `creation_time_restored` true | NEW | yes | yes | yes | no |
| same, no reader | ok, both restored | NEW | yes | yes | yes | no |

Further P15 observations. The open reader kept reading the OLD bytes in every row where the swap succeeded. A rename of a missing replacement fails with os 2 and leaves the target bytes and DACL unchanged. The creation time stayed in the rename row with a reader open because NTFS file tunneling restores the creation time of a name that is replaced again within about 15 seconds; the row without a reader lost it, so the copy step sets the creation time explicitly. The named stream is not copied by the fallback (a copy of every stream would be a further step). The fallback keeps the protected or unprotected state of the DACL (`SE_DACL_PROTECTED` read with `GetSecurityDescriptorControl`). Not exercised: a failing `SetNamedSecurityInfoW` (for example when the user lacks `WRITE_DAC`); the function reports `acl_restored: false` in that case after the bytes are already replaced, so the caller must recover from its snapshot.

Procedure changes during the second pass: the first run of the TST-44 body failed in both implementations because `C:outside.txt` was classified `InvalidName` instead of `Escape` (the drive-relative form); the shared `split_rel` now classifies a `<letter>:` prefix as `Escape`. The first P15 run showed that `MoveFileExW` with a reader open leaves the target unchanged, so the table has rows with and without a reader and the assertion for that row expects the old content.

Limits of the second pass. `NetPort` had only a fake in this pass (the real one is in the third pass, P17); the fake filesystem is case-sensitive while NTFS is not (the bodies never depend on case); `FakeRun` understands only the `echo-args` helper; `RealFs::list` hides only lock files, so a crashed replace can leave a `.ams-tmp-*` file that the caller must clean up (the failure path removes it).

## Third pass (2026-12-16): the real `NetPort` (P17) and single instance (P18)

Host: the reference host, non-elevated. Toolchain: rustc 1.100.1, cargo 1.100.1, release profile. New crates (all pinned in `Cargo.toml`, kept in `Cargo.lock`): `ureq` 3.6.0 (HTTP client, blocking, rustls 0.23.49 with `ring` 0.17.14, `webpki-roots` 1.0.12, `http` 1.6.0) and `serde_json` 1.0.157 (dev, to parse the public answer); new `windows` feature `Win32_System_Pipes`. No window was created and no real input was sent in either proof. The existing P12, P13 and P14 tests still pass after the change (2, 9 and 3 tests).

### P17 Real `NetPort` (AMS-Q9, GT-01)

Code: `spikes/platform-store/crates/platform-primitives/src/ports.rs` (`RealNet`, `NetConfig`, `ProxyMode`, `ScriptedNet`, the new `PortError` codes `Timeout`, `SchemeRefused`, `RedirectRefused`, `RedirectLimit`, `Http(u16)`, `Network`), shared bodies `net_contract`, `net_cross_origin_flag`, `net_default_refuses_http` in `src/port_bodies.rs`, test `tests/p17_net.rs`. Command: `cargo test --release -p platform-primitives --test p17_net -- --nocapture --test-threads=1`.

Policy of `RealNet` (the defaults are the product defaults): connect timeout 5 s and total timeout 15 s for the whole call, redirects included; response body cap 1 MiB, checked against `Content-Length` first and then while reading (a body without a length is cut at the cap); `https` only; plain `http` only when the test flag `allow_loopback_http` is set and the host is `localhost`, `127.0.0.0/8` or `::1`; URLs with user info refused; at most 3 redirects, followed by hand (the client library follows none) so that every hop is checked for scheme and origin; a redirect to another origin (scheme, host name or the number after the colon differs) is refused unless `follow_cross_origin` is set; `User-Agent` set; proxy chosen by `ProxyMode` (`FromEnv` is the default, `Direct`, `Explicit(url)`).

| Proof | Outcome | Observed |
|---|---|---|
| P17.1 shared bodies against the fake | **pass** | `ScriptedNet` (a route table that applies the same scheme, size, redirect and origin rules through the shared helper functions) passes `net_contract` (19 assertions), `net_cross_origin_flag` and `net_default_refuses_http` |
| P17.2 the same bodies against `RealNet` and a 127.0.0.1 listener | **pass** | the unchanged bodies pass: 200 with body, empty 200, body of exactly the 1 KiB cap accepted, 4 KiB body with and without `Content-Length` gives `TooLarge`, 404 and 500 give `Http(404)` and `Http(500)`, same-origin absolute-path and relative redirects followed, redirect to `localhost` (same address, other origin) gives `RedirectRefused`, redirect to plain `http` on a non-loopback host gives `SchemeRefused`, a redirect loop gives `RedirectLimit`, a server that never answers and a server that stalls after the headers both give `Timeout`, `http://` to a non-loopback host, `ftp:`, `file:`, user info and a non-URL give `SchemeRefused`. With `follow_cross_origin` the `localhost` redirect is followed. With the default config (no loopback flag) a loopback `http` URL gives `SchemeRefused`. The first body took 1,227 ms, of which two 600 ms timeouts |
| P17.3 time limits | **pass** | a total timeout of 600 ms fired at 614 ms (the listener sleeps 3,000 ms). A connection to a closed loopback address gave `Network` only after 2,032 ms: Windows retries the connection about 2 s before it reports a refusal, so a connect timeout below 2 s reports `Timeout` for a closed loopback address (the first run of the test showed this: with a 400 ms connect timeout the result was `Timeout`, not `Network`) |
| P17.4 proxy behaviour | **pass** | `ProxyMode::Explicit("http://127.0.0.1:1")` (nothing listens there): `Network`. `ProxyMode::FromEnv` with `HTTP_PROXY=http://127.0.0.1:1`: `Network` (the variable is honoured, and loopback targets are not exempt). With `NO_PROXY=127.0.0.1` added: the 5-byte body arrives (exemption honoured). `ProxyMode::Direct` with `HTTP_PROXY` still set: the body arrives. The environment is read when the `RealNet` is built. The per-user Windows proxy setting (Internet Options, `ProxyEnable`, `ProxyServer`, `AutoConfigURL`) and the WinHTTP proxy are not read by this client; on the reference host `ProxyEnable` is 0, the WinHTTP setting is "direct access" and no proxy variable is set, so the public run below used no proxy |
| P17.5 one public endpoint | **pass** | `GET https://api.github.com/repos/cli/cli/releases/latest` returned 41,783 bytes of JSON with a `tag_name`, in 491 ms on the first run and 148 ms on the second (connection, TLS and request). The same host over `http://` gave `SchemeRefused` without a request. A cap of 100 bytes gave `TooLarge`. A total limit of 1 ms gave `Timeout`. Observation only: `https://github.com/cli/cli/releases/latest` redirected inside `github.com` and the redirect was followed (171,456 bytes of HTML); the same API URL with a trailing slash gave `Http(404)`. Rate limit: the unauthenticated GitHub API allows 60 requests per hour per address; after about ten runs of this test in one hour one run returned `Http(403)` after 191 ms (the quota counter reported 60 of 60 remaining once the hour window had rolled over, and the next run passed with 41,783 bytes in 440 ms). The update check must treat 403 and 429 as "try later", not as a failure of the network |

Limits. The `https`-to-`http` downgrade redirect is proven only for a plain-`http` listener on a non-loopback name (the loopback listener cannot speak TLS); the check is the same function for every hop. TLS certificate failures (expired, wrong host, self-signed) were not exercised; `ureq` with rustls reports them as errors that `RealNet` maps to `Network`. Only GET exists on the trait. The fake needs the base URL to be a loopback `http` URL with the flag, because the bodies use one URL set for both.

### P18 Single instance (AMS-Q4, SPK-1 P1.9)

Moved here because the code lives in the SPK-3 workspace; the SPK-1 row refers to this section. Code: `spikes/platform-store/crates/platform-primitives/src/single_instance.rs`, program `crates/single-instance-app` (a Slint component `AppWindow` with a `args-received` callback, run on `i-slint-backend-testing` 1.19.1 through `init_integration_test_with_system_time` and `run_event_loop_until_quit`; the window is never shown and `is_visible()` prints `false` before and after), test `tests/p18_single_instance.rs` that starts the program as separate processes. Command: `cargo test --release -p single-instance-app -- --nocapture --test-threads=1` (three consecutive runs, 6 of 6 passed each time).

Mechanism: the first process creates the per-user named mutex `Local\AgentMindStudio.<key>.<first 8 bytes of SHA-256 of the user SID, hex>` and becomes primary; it serves the named pipe `\\.\pipe\AgentMindStudio.<key>.<same tag>` created with `FILE_FLAG_FIRST_PIPE_INSTANCE` (a pre-created pipe makes the primary fail loudly), `PIPE_REJECT_REMOTE_CLIENTS` and a security descriptor `D:(A;;GA;;;<user SID>)`. A second process that finds the mutex taken opens the pipe (retrying while it is missing or busy, up to a 3 s limit), sends one message (4-byte length, UTF-8 arguments joined by NUL, the current directory first, at most 64 KiB), waits for `OK` and exits 0. The primary flushes the pipe before it disconnects: without the flush the first run lost the `OK` for a quick second client (exit code 4), because a disconnect discards unread data.

| Proof | Outcome | Observed |
|---|---|---|
| P18.1 forward and exit | **pass** | primary on the testing backend (`window_visible=false`); a second process with the arguments `open`, `C:\a b\x.md`, `café 日本` exited 0 after 75 ms from spawn (the forward itself took under 1 ms); a third start forwarded `--flag=1`; the primary received both argument lists intact, counted 2 and exited 0 |
| P18.2 stale lock after a kill | **pass** | the primary was killed with `TerminateProcess` (no destructors); the next start became primary 17 ms after it was spawned. A named mutex and a named pipe live as long as a process holds a handle, so a kill leaves no stale lock and needs no cleanup step. A lock file would have needed a liveness check; this mechanism has none |
| P18.3 normal exit | **pass** | after the primary exited normally the next start became primary |
| P18.4 hung primary | **pass** | a primary that holds the mutex but never creates the pipe (`--no-serve`): the second start gave up with exit code 3 after 3,089 ms (the 3 s limit), so it cannot hang for ever. The product must decide what the user sees then (for example "AMS is already running but does not respond") |
| P18.5 race | **pass** | five processes started at once with the same key: exactly 1 primary and 4 secondaries, all 4 forwards received by the primary, every process exited 0 within 115 ms of the first spawn (three runs: 114 to 115 ms) |
| P18.6 size limit | **pass** | an argument list of 70,000 bytes is refused inside the second start before anything is sent (`ForwardError::TooLarge`); one argument of 30,000 characters (the Windows command line allows 32,767) is delivered whole |

Not shown: raising and focusing the first instance's visible window (it needs a visible window and `SetForegroundWindow`, outside the no-window rule; the forwarded arguments are the trigger the product would use), refusal of an elevated start, two logon sessions of one user (`Local\` is per session, so each session would get its own instance; use `Global\` with an explicit security descriptor only if one instance per user across sessions is wanted), and a second process running as another user.
## Procedure corrections made while running

- `cap-fs-ext = "4"` resolves to 4.0.3; the `follow` option comes from `cap_fs_ext::OpenOptionsFollowExt`.
- P1 step 6 creates and removes the junction with `FSCTL_SET_REPARSE_POINT` and `remove_dir` inside the test; `cmd /c mklink` per iteration would take minutes.
- P2: `fsutil 8dot3name query` needs elevation; `fsutil behavior query disable8dot3` and `dir /x` replaced it.
- P3: no cloud placeholder exists in the scratch root; synthetic tags stand in (see P3).
- P4: the query API is `GetFileInformationByHandleEx(FileCaseSensitiveInfo)`, no `NtQueryInformationFile` needed.
- P6: `NamedTempFile::persist` keeps the temp file inside the returned error, so leftovers are listed before it is dropped.
- P8: `fd-lock` 4.0.4 exposes `RwLock::try_write`; the guard must be bound to a name that outlives the call.
- P9: `process-wrap` needs the features `creation-flags`, `kill-on-drop` and `job-object` in addition to `std`; `JobObject` must be registered last so that it is the outermost wrapper and `downcast_ref::<JobObjectChild>()` works; `JobObjectChild::wait` waits for every process in the job.
- `sha2` 0.11 digests no longer implement `LowerHex`; a hex helper is needed.
- Cargo 1.100.1 places test and binary outputs under `target\release\build\<crate>\<hash>\out\`.
- P11 needs the `slint-build` and `slint` versions pinned equal (`=1.19.1`); `Text` is built in and is not imported from `std-widgets.slint`.

## Recommendation status (AMS-Q)

| AMS-Q | Status | Evidence and change |
|---|---|---|
| AMS-Q33 bounded filesystem | **confirmed by proof P1, P2, P3, P4** | cap-std `Dir` with follow off blocks every escape and the swap race; the AMS layers are all needed (component validator: P2; reparse tag check: P3; final path compare: P1.7). Additions: reject `~digit` components, refuse every reparse tag outside {symlink, mount point}, treat a read that fails with os 363 as "unclassifiable, refuse". The product question on linked config files stays open: cap-std refuses even links that stay inside the root, so a read-only "linked source" display needs its own explicit, non-following code path. |
| AMS-Q33 long paths | **confirmed by proof P5 for `LongPathsEnabled` = 1; unconfirmed for the value 0** | manifest plus verbatim paths works; the registry-0 combinations could not be run without elevation |
| AMS-Q33 case rule | **confirmed by proof P4, P16** | default directories are insensitive and the comparison key folds case (P4); detection of a case-sensitive directory works without elevation on the reference host (P16.2): `FOO` and `foo` are distinct entries there, new subdirectories inherit the flag, and the key must then be exact. Rule: ask the directory (`is_case_sensitive`) before concluding that two names differing only by case are the same entry |
| AMS-Q33 atomic replace | **confirmed by proof P6, P7** with two changes | `ReplaceFileW` without flags stays primary: it keeps DACL, creation time and stream and is the only primitive that preserves them. Changes: (1) `MoveFileExW` and `persist` fail with os 5 whenever any other handle is open, even one that allows delete sharing, so they cannot be a fallback for existing targets (they stay valid for creating new files); (2) a read-only attribute on the target makes every primitive fail with os 5, and AMS must report that as a conflict instead of clearing the attribute. The rename fallback with an ACL copy step is **confirmed by proof P15**: after `std::fs::rename` plus `rename_replace_with_acl` the DACL is identical (SDDL string), the explicit ACE and the creation time are kept, the open reader is unaffected, and a failed rename changes nothing; the named stream is not kept and a failing ACL write is not exercised, so the fallback stays a fallback (the owner must accept the stream loss) and `ReplaceFileW` stays primary. Partial states 1176 and 1177 were not reachable, so that recovery path is unconfirmed beyond "restore from snapshot restores exact bytes". |
| AMS-Q33 durability statement | **confirmed by proof P7** (call permitted); durability itself is unprovable here and stays unclaimed | |
| AMS-Q33 locks | **confirmed by proof P8** | `std::fs::File::try_lock` works across processes, releases on exit and on kill within 80 ms, locks the whole file range; lock files must stay empty |
| AMS-Q34 process | **confirmed by proof P9** | job object tree kill, bounded readers, environment allowlist and argument arrays behave as specified; correction: std quotes `&` instead of returning `InvalidInput` (newline does) |
| AMS-Q5 concurrency | **confirmed by proof P11** | threads and channels with cooperative cancel and 20 Hz coalescing: queue 21 against 2,569 and 8 times shorter worker time; abort of blocking tasks does not work |
| AMS-Q6 process model | **unconfirmed** | design choice; P9 only shows the runner child under a job object works |
| AMS-Q9 ports | **confirmed by proofs P13 and P17** for the filesystem, process and network ports | the same generic bodies for TST-44, TST-45, TST-46 and TST-48 pass unchanged against `FakeFs`/`FakeRun` and against `RealFs`/`RealRun`, and a deliberately broken fake or real implementation fails the body (P13.5). P17: the same `NetPort` bodies pass unchanged against `ScriptedNet` and the real `RealNet` (loopback listener and the GitHub Releases API). Limits: the fake filesystem is case-sensitive; TLS certificate failures were not exercised; traits taken by generics worked with `&P` and `Arc<P>` forwarding impls, so no `dyn` is needed for the platform layer except `Box<dyn LockGuard>` |
| AMS-Q41 read-only | **confirmed by proof P12, P14** | capability types and the tree-hash test (P12); the runtime `ModeGate` refuses every mutation with `ReadOnly` before the wrapped implementation is reached, over fake and real implementations, and a flip to read-only is effective for all threads at once (P14.1, P14.2). The gate is defence in depth: it is only as strong as the rule that no raw implementation escapes the composition root |
| AMS-Q57 limits | **changed** | The scan, hash and cancel numbers are measured (P10) but the table in section 10 is a policy table: the entry limit of 50,000 is not a performance need (100,000 files scan in 0.9 to 2.6 s with 20 MiB), so it is a guard value for the owner to set; the 250 ms cancellation target is met with a large margin (13 microseconds for scans, 2 ms for a process tree, up to 67 ms for an 8 MiB hash buffer); the 1 MiB hash buffer shows no advantage over 64 KiB on large files (SPK-4 H3). Timeouts and output caps are policy. No number was derived from a failure. |

## Gate GT-01 (part owned by SPK-3): proposed exit evidence

| Evidence item | Holds | Missing |
|---|---|---|
| 1. Results table P1 to P16 with host, Windows build, Rust and crate versions | yes (this file) | P5 registry-0 rows, 1176 and 1177 injection, cloud placeholder file |
| 2. TST-44, TST-45, TST-46, TST-48 as automated tests against the real implementation and a fake, non-elevated | **yes** | P13: the same bodies pass against both (8 runs), with negative controls; P17: the `NetPort` bodies pass against the fake and the real implementation |
| 3. Decision records for each AMS-Q, linked-config policy answered | no | owner sign-off and the linked-config policy |
| 4. Crate versions, features and licences listed | partly | versions and features are above and in `Cargo.lock`; the licence check was not run |
