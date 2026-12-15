# SPK-3 - Platform primitives (desk research)

Status: research complete and hands-on proofs run on 2026-12-15 on the reference host (Windows 11 Pro 23H2 (build 22631) x64, 8-core AMD Ryzen 7 6800H laptop CPU, integrated AMD Radeon GPU, 24 GB RAM) with rustc 1.100.1. Proofs P1 to P16: 15 pass, 1 partial (P5, the `LongPathsEnabled` = 0 combinations need elevation). P13 to P16 ran on 2026-12-16: the same test bodies against a fake and the real ports (AMS-Q9), the runtime `ModeGate` (AMS-Q41), the rename fallback with an ACL copy and case-sensitive directory detection (AMS-Q33). Sub-items that stay open are the 1176 and 1177 partial states in P6 and a real cloud placeholder file in P3. Results, numbers and per-recommendation status are in `results.md`; the proof code is in `spikes/platform-store/`. Every behaviour below is tagged **documented** (a cited page says so), **source-read** (read in a crate's or the standard library's source on the date given) or **inference** (derived from documented behaviour); the inference items were the first proofs to run and are now answered in `results.md`. Where a proof contradicts a statement below, the recommendation table in section 11 and `results.md` take precedence.

Date of research: 2026-12-15. Crate versions are the `max_stable_version` returned by the crates.io API on that date.

Companion files: `proof-procedure.md` (exact commands and test skeletons for the proofs) and `results.md` (results of the runs).

## 1. Questions answered

| Id | Question | Section |
|---|---|---|
| AMS-Q33 | Bounded filesystem, atomic replace and locking on Windows | 3, 4, 5 |
| AMS-Q34 | Process execution layer | 6 |
| AMS-Q5 | Concurrency, cancellation and progress model | 7 |
| AMS-Q6 | Process model | 7.4 |
| AMS-Q9 | How platform ports are expressed | 2 |
| AMS-Q41 | How read-only mode is enforced technically | 9 |
| AMS-Q57 | Default timeouts, output limits and read ceilings | 10 |

Gate served: GT-01 (TST-44 to TST-49) and the TST-S1, TST-S7 parts that depend on these primitives. Fixed rules that bound the choices: INV-25 (bounded reads), INV-26 (write sequence), INV-28 (never follow reparse points in deletion), INV-30 (argument array, minimal environment, timeout, output limits), INV-37 (spikes never touch real user roots).

## 2. Shape of the platform layer (AMS-Q9)

Options:

| Option | Static cost | Test fakes | Fits Windows-only MVP with a macOS path later |
|---|---|---|---|
| Traits in a core crate, `cfg(windows)` implementation module in a platform crate, generics at service level | Calls resolved at compile time, no vtable | Trivial (a fake type per trait) | Yes: a second `cfg` module adds macOS |
| Same traits, `dyn Trait` everywhere | One vtable call per operation, negligible next to file or process I/O | Trivial | Yes |
| Cargo feature flags per platform | Feature unification across the workspace can enable both | Awkward | Poor |

Recommendation: traits owned by the application layer, one `cfg(windows)` implementation crate (or module), services generic over the traits. Use `dyn` only where a registry needs heterogeneous values (adapters, AMS-Q12), not for the platform layer. Reason: every operation behind these traits is dominated by file or process cost, so the choice is about testability and keeping Windows rules (case folding, reparse points, locks, credential store) out of core, not speed. Confidence: medium (it is a design preference; the proof is that the TST-44 to TST-48 tests run unchanged against a fake and the real implementation).

Traits the layer must expose (each is a seam named in the pack): `BoundedRoot` (read) and `WriteRoot` (write, see section 9), `AtomicReplace`, `AdvisoryLock`, `ProcessRunner`, `Clock`, `AppPaths`. Credential store is SPK-9.

## 3. Bounded filesystem access (AMS-Q33, part 1)

### 3.1 Windows facts that the design must absorb

| Fact | Tag | Source |
|---|---|---|
| `MAX_PATH` is 260. The wide-character APIs accept 32,767 characters with the `\\?\` prefix, or without it when the registry value `LongPathsEnabled` is 1 **and** the application manifest declares `longPathAware`. `\\?\` paths cannot use `/`, `.` or `..`. | documented | [W1] |
| Directory creation fails when the path leaves no room for an 8.3 name (limit is `MAX_PATH` minus 12). | documented | [W1] |
| Names are case-insensitive by default, but NTFS supports a per-directory case-sensitive flag (Windows 10 build 17107 and later). New directories inherit it. Setting it needs an empty directory (the documentation says elevation; on the reference host a standard token could set it on an empty directory the user owns, P16). A case-sensitive directory can hold `FOO` and `foo` as two files. | documented, partly contradicted by proof P16 | [W2], [W3] |
| Reserved device names (`CON`, `PRN`, `AUX`, `NUL`, `COM1`-`COM9`, `LPT1`-`LPT9`, also with an extension such as `NUL.txt`); names must not end with a space or a period; alternate data streams use `name:stream`; 8.3 short aliases may exist for long names. | documented | [W3] |
| A reparse point is a tag plus data attached to a file or directory. Symlinks, mount points (junctions), cloud placeholders and other filter-driven objects are reparse points. A path can contain at most 63 reparse points (31 when the target is a full path). | documented | [W4] |
| `std::fs::canonicalize` on Windows calls `CreateFile` and `GetFinalPathNameByHandle` and returns extended-length (`\\?\`) syntax, which other programs may not accept. The `dunce` crate (1.0.5) converts back to the plain form when that is unambiguous. | documented | [R1], [R2] |
| Rust's `FileType::is_symlink` on Windows is true for a reparse point whose tag has the name-surrogate bit (0x20000000). Symlinks and mount points carry it; other reparse tags (cloud files, deduplication and so on) do not, so `is_dir()` and `is_file()` can be true for them. | source-read | [R3] |
| `OpenOptions` default share mode on Windows is `FILE_SHARE_READ \| FILE_SHARE_WRITE \| FILE_SHARE_DELETE`. | documented | [R4] |
| `FILE_FLAG_OPEN_REPARSE_POINT` opens the reparse point itself and skips normal reparse processing. | documented | [W5] |

Consequence: a lexical check (`starts_with(root)`) is not a boundary. Junctions and symlinks inside a root can point out of it, `\\?\` and plain forms of one path compare unequal as strings, case differs between spellings, and a `name:stream` component reaches a stream that no directory listing shows.

### 3.2 Options compared

| Option | Escape protection | Windows reparse handling | Maintenance | Cost to AMS |
|---|---|---|---|---|
| `cap-std` 4.0.3 (`Dir` handle, `cap-fs-ext`, `cap-tempfile`) | Resolves path components against an open directory handle; `..`, absolute paths and symlinks leaving the `Dir` return permission denied [C1] | `open_unchecked` rejects symlinks with `ERROR_STOPPED_ON_SYMLINK` when follow is off, using std `is_symlink`, so junctions are caught and other reparse tags are not [C2], [R3]. README names Linux and FreeBSD fast paths only; elsewhere each component is opened separately [C1]. | Bytecode Alliance project, 4.0.3 updated 2026-08-20, 43.9 M downloads [A1] | New dependency; `Dir` API differs from `std::fs` (no raw `PathBuf`, upstream issue 373 asks for a path accessor) [C3] |
| `std::fs` plus `canonicalize`, `dunce`, then `starts_with` | Check-then-use gap (TOCTOU): a junction can be swapped between check and open | Resolves links silently | std | Smallest, weakest |
| Own `BoundedRoot` over `std::fs` and the `windows` crate: open the root once, open each component with `FILE_FLAG_OPEN_REPARSE_POINT`, refuse any reparse point, verify the final handle with `GetFinalPathNameByHandleW` | Strong, and AMS chooses the policy for non-symlink reparse tags | Full control | Our code: a few hundred lines of `unsafe` `windows` calls plus tests | Highest |
| `cap-std` plus an AMS verification layer (recommended) | Handle-relative opens, then AMS refuses unknown reparse tags and name forms cap-std does not know | Policy is explicit | Small AMS layer | Moderate |

### 3.3 Recommendation (AMS-Q33, bounded filesystem)

Use `cap-std` `Dir` as the boundary for every read and write inside a declared root, with follow-symlinks off, and add an AMS layer in the platform crate that (1) validates each relative path component before it reaches cap-std (reject `:`, reserved device names, trailing space or period, components longer than the volume limit, and empty or `..` components), (2) after opening, checks the file attributes for the reparse bit and refuses any reparse tag that is not understood (the std name-surrogate test misses cloud and dedup tags), and (3) for write targets, compares `GetFinalPathNameByHandleW` of the opened handle with the expected root prefix, ignoring `\\?\` form and case. Keep `dunce` for display only; never compare strings for containment. Confidence: medium. Not yet run on Windows; the recommendation stands or falls on proofs P1 to P4.

Decisions needed from the product owner (they change behaviour, not just code): whether a config file that is itself a symlink or junction (for example kept in a dotfile repository) is shown as a read-only linked source or refused outright. INV-28 forbids following reparse points in deletion; reads and writes through a link are not yet decided (relates to AMS-Q36).

Long paths: build the AMS executable manifest with `longPathAware` and still pass verbatim paths to the `windows` crate calls. A user without `LongPathsEnabled` then still works for paths up to `MAX_PATH` plus verbatim calls [W1]. Needs P5.

Case-insensitivity: treat comparison of two paths as case-insensitive by default, and detect a case-sensitive directory (`fsutil file queryCaseSensitiveInfo`, or `NtQueryInformationFile` with the case-sensitive flag information class, to be confirmed in P4) before concluding that two names differing by case are distinct. Adapters must not rely on case for identity; the path layer exposes a comparison key. Unicode normalization: Windows treats names as opaque UTF-16 sequences, so `é` composed and decomposed are different files [W1]; the path layer must not normalize silently.

## 4. Atomic replace on Windows (AMS-Q33, part 2)

### 4.1 What the APIs do

| API | Documented behaviour | Failure and partial states | Tag |
|---|---|---|---|
| `ReplaceFileW(replaced, replacement, backup, flags)` | Replacement takes the replaced file's name and identity; preserves creation time, short name, object id, DACLs, security resource attributes, encryption, compression, and named streams not already in the replacement. All files must be on the same volume. Replaced file is opened `GENERIC_READ \| DELETE \| SYNCHRONIZE` with share mode read, write and delete. Replacement is opened without sharing. `REPLACEFILE_WRITE_THROUGH` is "not supported". `REPLACEFILE_IGNORE_MERGE_ERRORS` makes ACL preservation failures silent. | Error 1175: replaced file not deleted, both keep names. 1176: replacement could not be renamed; without a backup name the replaced file is gone and the replacement keeps its temp name. 1177: replacement could not be moved; it has inherited streams and attributes, and the replaced file survives under another name. Any other error: names unchanged. | documented [W6] |
| `MoveFileExW(src, dst, MOVEFILE_REPLACE_EXISTING \| MOVEFILE_WRITE_THROUGH)` | Replaces the contents of an existing destination file if ACL rules allow; fails if the destination is a directory. `MOVEFILE_WRITE_THROUGH` returns after the move reached disk; the documentation ties its guarantee to a move done as copy and delete across volumes. The security descriptor of a cross-volume move is not carried. | Single rename: failure leaves names unchanged (inference; the page lists no partial state) | documented [W7] |
| `std::fs::rename` | On Windows: `MoveFileExW` with a fallback to `SetFileInformationByHandle`. On Windows 10 1607 and later, when the filesystem supports `FileRenameInfoEx`, behaviour equals Unix: replaces an existing file, and the target may not be a directory. | As above | documented [R5] |
| `tempfile::NamedTempFile::persist` (3.27.0) | Documentation: atomically replaces an existing target; contents and directory are not synchronized, so data may not be on disk when it returns. Windows source: clears the temporary attribute, then `MoveFileExW` with `MOVEFILE_REPLACE_EXISTING` only (no write-through flag). | As above | documented and source-read [T1], [T2] |
| `atomic-write-file` 0.3.1 (`AtomicWriteFile`) | Temp file in the same directory, replace on `commit()`. Does not preserve permissions, ownership, timestamps or ACLs on non-Unix. A symlink target is replaced, not followed, unless canonicalized first. Stray temp files can remain after an abrupt kill. | Unwinding removes temp files | documented [T3] |
| `cap_tempfile::TempFile` 4.0.3 | `replace` writes into the directory handle; documentation says the file permissions default to read-only | not checked on Windows | documented [C4] |

### 4.2 Open-by-a-client behaviour

The client application (for example an editor holding a config file) decides what is possible:

- `ReplaceFileW` and `MoveFileExW` need delete access to the target. Windows grants a new open "delete access" only if every existing handle was opened with `FILE_SHARE_DELETE` [W5]. Rust's `File::open` and the default `OpenOptions` use `FILE_SHARE_DELETE`, so Rust-based and most modern clients do not block a replace; a client that opened the file with share mode 0 or without the delete flag does (inference from [W5] and [R4]; the failure code to expect is `ERROR_SHARING_VIOLATION` or `ERROR_ACCESS_DENIED`; P6 records it).
- A replaced file that a client still holds open keeps its old content for that client; the client sees the new file only on its next open (inference; this is the standard behaviour of rename-over when the old handle was opened with delete sharing; P6 verifies).
- Byte-range locks (`LockFileEx`) taken by a client on the target do not stop a rename but do stop reads and writes through other handles [W8].

Therefore an atomic replace is "best effort with a clear failure": AMS must treat a sharing failure as a conflict state (stale-plan rule INV-26), keep the original, and offer retry. It must not fall back to in-place writing.

### 4.3 Recommendation (AMS-Q33, atomic replace)

Sequence for an existing target (INV-26): take the AMS advisory lock, re-read and fingerprint the target, write the new bytes to a same-directory temporary file created exclusively, `sync_all`, verify the temp file by re-reading its hash, fingerprint the target again, call **`ReplaceFileW` without `REPLACEFILE_IGNORE_*` flags and without a backup name**, then re-open and parse the result. Reasons: it preserves the target's DACL, creation time, ADS and encryption; it fails closed if the ACL cannot be preserved; and a replace that loses ACLs could widen access to a file holding tokens. Partial states 1176 and 1177 are handled by restoring from the operation's snapshot, which exists before the first write (INV-26, INV-32). For a target that does not exist, use `MoveFileExW(MOVEFILE_WRITE_THROUGH)` without `REPLACE_EXISTING` (`persist_noclobber` semantics, creation never overwrites). Wrap both behind one `AtomicReplace` trait implemented with the `windows` crate (0.101.0, `Win32_Storage_FileSystem` feature); do not use `tempfile::persist` as the commit step because it does not preserve ACLs and does not request write-through, but `tempfile` (3.27.0) remains acceptable to create the temp file in the same directory.

Fallback if P6 shows `ReplaceFileW` fails too often on realistic client handles: `std::fs::rename` (POSIX-style replace on Windows 10 1607+), accepting loss of ACL and creation time, and compensating by copying the DACL with `GetNamedSecurityInfoW` and `SetNamedSecurityInfoW` before the swap. This fallback needs the product owner to accept the ACL trade-off.

Durability: Windows documents no directory flush. `sync_all` on the temp file plus `MOVEFILE_WRITE_THROUGH` on the create path is the supported part; whether a directory handle `FlushFileBuffers` after `ReplaceFileW` gives extra durability is unproven (P7). Crash safety does not rest on it: the snapshot and the operation journal make a torn state recoverable (INV-35).

Confidence: medium. The API facts are documented; the client-open and failure-code claims are inference.

## 5. Locks (AMS-Q33, part 3)

### 5.1 What a Windows lock is

`LockFileEx` locks a byte range. An exclusive lock denies all other processes read and write access to that range; a shared lock denies writes. A lock made through one handle also blocks the same process through a second handle. Locks release when the handle closes or the process ends, though the timing "depends upon available system resources" [W8]. Since Rust 1.89 `File::lock`, `lock_shared`, `try_lock`, `try_lock_shared` and `unlock` are in `std`; on Windows they call `LockFileEx`. The documentation says the lock "may be advisory or mandatory", and that a file opened for append only cannot be locked [S1]. `fd-lock` 4.0.4 offers advisory RW locks with guard types, last updated 2025-03-10 [L1]. `fs4` 1.1.1 offers the same extension-trait style plus space queries and async variants [L2].

### 5.2 Design consequence: do not lock client files

Because the Windows lock is enforced against other processes' reads and writes, locking a client's config file would block the client itself (or fail when the client holds it). It is also not a protection against a client that never asks for the lock. AMS therefore:

1. takes locks only on **AMS-owned lock files** (one per write root, name derived from a hash of the root token, under the AMS data directory), to serialize AMS's own writers (two AMS instances, or two operations);
2. relies on the **fingerprint recheck immediately before replace** as the real guard against external edits (pack recommendation for AMS-Q33), not on a lock.

### 5.3 Options and recommendation

| Option | Pros | Cons |
|---|---|---|
| `std::fs::File::try_lock` (Rust 1.89 and later) | No dependency; same `LockFileEx` underneath | Whole-file semantics not stated in the docs; guard type is ours to write; behaviour when the handle is cloned is "unspecified" |
| `fd-lock` 4.0.4 | RAII guards; documented as advisory | Last release 2025-03-10; one more dependency |
| `fs4` 1.1.1 | Maintained (2026-12-02), many features | Larger surface than needed; features pull optional runtimes |
| Raw `LockFileEx` via `windows` crate | Exact range and flags | More unsafe code |

Recommendation: `std::fs::File::try_lock` with a small AMS guard type (RAII `unlock` on drop), since the toolchain floor is already above 1.89 (Slint 1.19.1 declares rust-version 1.95 [A1]) and TST-45 only needs exclusive try-lock, release and re-acquire. Fall back to `fd-lock` only if P8 shows a defect in the std path. Confidence: high for "lock our own file, not the client's"; medium for the crate choice.

Also needed for TST-S1 lock contention: a second process (the test harness spawns a copy of itself) that holds the lock while the first tries.

## 6. Process execution (AMS-Q34)

### 6.1 Facts

- `Command::arg` and `args` pass arguments literally, with no shell. On Windows, `cmd.exe` and `.bat`/`.cmd` files decode arguments non-standardly and are vulnerable to untrusted input [R6]. CVE-2024-24576: before Rust 1.77.2 the escaping for batch files was incomplete; since then `Command` returns `InvalidInput` at spawn when an argument cannot be escaped safely; `raw_arg` bypasses the library escaping [R7].
- `Command::env_clear` and `env_remove` control inheritance; environment variable names are case-insensitive on Windows [R6].
- A job object groups processes. A child created with `CreateProcess` inherits the parent's job by default; `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE` kills all processes when the last handle closes; nested jobs exist from Windows 8; `TerminateJobObject` ends all processes; breakaway only happens if `BREAKAWAY_OK` or `SILENT_BREAKAWAY_OK` is set [J1]. Limits available on the job: active process count, per-process and job memory, process and job CPU time, working set, priority [J2].
- `process-wrap` 11.1.0 (successor of `command-group`, last release of `command-group` 5.0.1 on 2023-11-18) wraps `std` or tokio `Command`. Its `JobObject` wrapper adds `CREATE_SUSPENDED`, assigns the process to the job, then resumes it, so no child escapes before assignment; `CreationFlags` and `KillOnDrop` shims exist; `JobObjectHandle` can terminate the job from another thread while a thread waits [P1], [P2].
- `win32job` 2.1.0 is a thin safe wrapper (`Job::create`, `set_extended_limit_info`, `assign_process`) [J3]. It does not create the child suspended, so a child can spawn grandchildren before assignment unless AMS creates it suspended itself.
- `wait-timeout` 0.2.1 gives `wait_timeout` on a `std::process::Child`. A manual loop of `try_wait` plus a sleep gives the same.

### 6.2 Options

| Option | Tree kill on Windows | Race between spawn and job assignment | Timeouts and caps | Verdict |
|---|---|---|---|---|
| `std::process::Command` only | No (kills the parent only) | n/a | Own threads | Insufficient for runner trees such as package-manager launchers |
| `Command` + `win32job` | Yes | Yes unless AMS sets `CREATE_SUSPENDED` through `CommandExt::creation_flags` and resumes the thread itself (needs thread handle, so extra unsafe code) | Own | Possible, more code |
| `process-wrap` 11.1.0 `std` feature, `JobObject` + `KillOnDrop` | Yes | No (suspended start handled) | Own bounded readers | Recommended |
| tokio `process::Command` + `process-wrap` `tokio1` | Yes | No | tokio timers and `select!` | Same, if the async runtime is adopted |
| `command-group` 5.0.1 | Yes | Handled by predecessor design | Same | Superseded by `process-wrap` |
| `windows` crate `CreateProcessW` directly | Yes | Handled by AMS | Own | Full control, most unsafe code |

### 6.3 Recommendation (AMS-Q34)

Implement `ProcessRunner` on `std::process::Command` wrapped by `process-wrap` (`std` frontend, `JobObject`, `KillOnDrop`, plus `CreationFlags(CREATE_NO_WINDOW)` so no console flashes). Per run, AMS passes: executable absolute path (resolved by AMS, never via `PATH` search at run time for security-relevant tools), argument array, working directory, `env_clear()` plus an explicit allowlist (minimum set `SystemRoot`, `TEMP`, `TMP`, and whatever the declared operation names), `stdin` null, `stdout` and `stderr` piped. Two reader threads copy each stream into a bounded buffer. When a stream reaches its cap, the timeout fires, or the cancel token is set, AMS calls `JobObjectHandle::terminate`, joins the readers, and reports a stable code (`timeout`, `output_limit`, `cancelled`). Set `JOB_OBJECT_LIMIT_ACTIVE_PROCESS` and a job memory ceiling for skills runner calls once P10 gives a safe number.

Batch shims: runners such as package-manager launchers are `.cmd` files on Windows. AMS must not pass free text to a `.cmd`. Options for the skills gateway (decided with SPK-8 and AMS-Q35): resolve the shim to its interpreter (`node.exe` plus script path, arguments as an array), or accept only arguments from a strict allowlist pattern (letters, digits, `-`, `_`, `.`, `@`, `/`) when a `.cmd` is unavoidable, and treat the `InvalidInput` that std raises as a hard failure. Never use `raw_arg` for untrusted data [R7].

Confidence: high for "job object plus argument array plus bounded readers"; medium for `process-wrap` as the carrier until P9 passes TST-46 (including grandchild kill).

## 7. Concurrency, cancellation and the Slint bridge (AMS-Q5, AMS-Q6)

### 7.1 Facts about Slint's event loop

- `slint::invoke_from_event_loop(FnOnce + Send + 'static)` queues a closure and wakes the loop; it is callable from any thread, and the closure runs on the thread that runs the loop [U1].
- `Weak<T>` is `Send`; `upgrade()` returns `Some` only on the thread that created the component; `Weak::upgrade_in_event_loop` combines both and skips the closure if the component is gone [U2].
- `slint::spawn_local` runs a future on the Slint thread. Tokio futures need a Tokio runtime context and cannot be driven by Slint; the Slint documentation recommends wrapping them with `async_compat::Compat`, discourages `#[tokio::main]`, and says Tokio's current-thread scheduler cannot be used on the Slint main thread [U3].
- `tokio::task::spawn_blocking` tasks cannot be aborted once started, and runtime shutdown waits for them unless `shutdown_timeout` is used [U4]. Directory scanning and hashing are blocking work, so tokio would not make them cancellable by itself.

### 7.2 Options

| Option | Fit to AMS workload (blocking file I/O, hashing, child processes; no network in MVP except the skills runner child) | Cancellation | Bridge to Slint |
|---|---|---|---|
| Worker threads plus channels (`std::sync::mpsc` or `crossbeam-channel` 0.5.17, which `tracing-appender` already depends on) | Direct fit | Cooperative `CancelToken` (`Arc<AtomicBool>`) checked per chunk and per directory entry; process kill via job | `upgrade_in_event_loop` from the worker |
| tokio multi-thread runtime owned by the app, UI bridged by `invoke_from_event_loop` | Adds a runtime for work that is not async; useful if AMS later fetches skills itself (AMS-Q39) or streams runner output | `CancellationToken` (tokio-util 0.7.20) for async parts; blocking parts still need cooperative checks [U4] | Same bridge |
| tokio on the Slint thread via `async_compat` | Works but fights the event loop [U3] | Mixed | `spawn_local` |
| smol | No advantage here | Similar | Slint docs say smol futures hand work to their own I/O threads [U3] |
| rayon (1.12.0) | Useful to parse or hash many files in parallel; not a cancellation or UI answer | Needs checks inside closures | Wrap in a worker |

### 7.3 Recommendation (AMS-Q5)

MVP: one **service thread** per running operation class with a single-operation-at-a-time rule (pack option), plain threads and channels, cooperative cancellation through one `CancelToken` type passed into every long platform call, progress messages coalesced to at most about 20 per second before calling `upgrade_in_event_loop` (the queue behind `invoke_from_event_loop` is not documented as bounded, so the worker must not flood it; inference, check in P11). The UI never blocks on a worker; the worker never holds a strong component handle, only `Weak`. Service interfaces take `&CancelToken` and return `Result<_, Cancelled>`, so replacing the executor with a tokio runtime later does not change callers. Introduce tokio only if SPK-8 or AMS-Q39 shows a networked or streaming need; `process-wrap` supports both frontends, so process code does not change. Confidence: medium (the workload argument is firm, the 20 Hz figure is a starting value, and P11 must show a large skill-folder scan staying responsive).

### 7.4 Process model (AMS-Q6)

Single AMS process with threads in the MVP. The risky component (skills runner) is already an external child that AMS runs through the gateway under a job object, so AMS gains the crash isolation that matters without writing a second executable. A helper process per mutating operation adds IPC, a second signed binary, and a second place for secrets to leak; the benefit (surviving a crash during replace) is already provided by the operation journal and snapshot recovery (INV-35). Revisit if SPK-8 shows runner output parsing needs isolation. Confidence: medium.

## 8. Resource limits

Limits live in two places: AMS-side (positive, mandatory parameters on every call, see section 10) and OS-side for children through the job object (active process count, memory, CPU time; [J2]). AMS itself: bound scan depth and entry count per root, bound hash buffers to 1 MiB, bound the number of concurrent readers to a small fixed pool (a proposal, 4), and never read a whole large file to decide that it is too large (use metadata size first, then a limited reader, INV-25). Values are proposals until P10 measures them.

## 9. Read-only mode enforcement (AMS-Q41)

| Option | Strength | Weakness |
|---|---|---|
| Runtime flag checked in the platform layer | Single choke point | A forgotten check elsewhere is invisible to the compiler |
| Compile-time Cargo feature | Strongest | Contradicts INV-16: first launch is read-only and the owner later enables writing, so one binary must do both |
| Separate read-only service implementations | Clear | Doubles services |
| Capability token handed to services (types) | Compile-time: no value of type `WriteRoot`, `ProcessRunner` or `NetworkClient` exists unless a `WriteAuthority` was granted | Needs discipline in composition root |

Recommendation: capability by type, backed by a runtime gate. The composition root builds services from `Authority`: in read-only mode it builds only `ReadRoot` values and a `ProcessRunner` that is absent (the type is `Option<...>` or a runner that refuses with `read_only`); `WriteRoot` and `AtomicReplace` can only be constructed from a `WriteAuthority` that the mode switch creates after the owner's confirmation. The platform layer also checks a shared `ModeGate` on every mutating call as defence in depth. TST-48 is proven twice: a compile-fail test (`trybuild`) that a read-only service cannot name `WriteRoot`, and a runtime test that diffs a directory tree hash before and after a full scan and counts calls recorded by fake process and network ports. Confidence: medium-high.

## 10. Default timeouts, output limits and read ceilings (AMS-Q57)

These are **proposals with no measurement behind them** (no toolchain). Each is mandatory and positive; the value changes only after P10.

| Parameter | Proposed default | Reason |
|---|---|---|
| Text read ceiling per file (hard) | 16 MiB (the pack's working figure) | Pack figure |
| Text read per call default | 1 MiB | Configs are small; larger needs explicit opt-in |
| Directory scan entries per root | 50,000 | Stops runaway links and huge trees |
| Directory scan depth | 32 (and 63 reparse points is the OS limit [W4]) | Cycle and abuse guard |
| Hash buffer | 1 MiB, cancel check per buffer | AMS-Q32 |
| Version probe process: timeout, stdout cap, stderr cap | 5 s, 64 KiB, 64 KiB | Short, text output |
| General process call: timeout, stdout cap, stderr cap | 30 s, 1 MiB, 1 MiB | Local operations |
| Skills runner operation: timeout, stdout cap, stderr cap | 120 s, 4 MiB, 1 MiB | Network and install steps; to be set by SPK-8 |
| Lock acquisition wait | 5 s, then report busy | Avoids silent hangs |
| Cancellation latency target | 250 ms from request to terminate | UI feel; process kill is immediate |
| Progress update rate | at most 20 per second | Section 7.3 |

## 11. Recommendation summary

| AMS-Q | Recommendation | Confidence | Proof status (2026-12-15) |
|---|---|---|---|
| AMS-Q33 bounded fs | `cap-std` `Dir` plus an AMS component and reparse verification layer; no string containment checks | medium | **confirmed** by proof P1, P2, P3, P4 (additions: reject `~digit`, refuse unknown reparse tags) |
| AMS-Q33 atomic replace | Same-directory temp, `sync_all`, recheck, `ReplaceFileW` without ignore flags; `MoveFileExW` write-through for new files; snapshot covers partial states 1176 and 1177 | medium | **confirmed** by proof P6, P7, with changes: `MoveFileExW` and `persist` fail with 5 whenever another handle is open, so they are not fallbacks for existing targets; a read-only attribute is a conflict; states 1176 and 1177 were not reached (**unconfirmed**) |
| AMS-Q33 locks | Lock only AMS-owned lock files with `std::fs::File::try_lock`; fingerprint recheck is the real guard | high (principle), medium (crate) | **confirmed** by proof P8 |
| AMS-Q34 process | `std::process::Command` wrapped by `process-wrap` `JobObject` plus bounded reader threads, environment allowlist, no shell, no free text into `.cmd` | high (principle), medium (carrier) | **confirmed** by proof P9 (std quotes `&`; `InvalidInput` came for a newline) |
| AMS-Q5 concurrency | Threads and channels, cooperative `CancelToken`, coalesced progress through `Weak::upgrade_in_event_loop`; tokio deferred | medium | **confirmed** by proof P11 |
| AMS-Q6 process model | Single process; runner is already a child under a job object | medium | **unconfirmed** (design choice only) |
| AMS-Q9 ports | Traits in application layer, `cfg(windows)` implementation crate, generics in services | medium-high | **confirmed by proof P13** (same bodies for TST-44, TST-45, TST-46 and TST-48 pass unchanged against a fake and the real implementation; `NetPort` has only a fake) |
| AMS-Q41 read-only | Capability types plus runtime `ModeGate`; compile-fail and tree-diff tests | high | **confirmed** by proofs P12 and P14 (the gate refuses every mutation before the wrapped implementation, over fake and real ports) |
| AMS-Q57 limits | Proposal table in section 10, to be fixed by measurement | low until measured | **changed**: scan, hash and cancel numbers measured (P10), the table stays a policy table; 50,000 entries is a guard, not a performance need |

## 12. What still needs hands-on proof

See `proof-procedure.md`. Ordered by risk:

| Id | Proof | Settles | Outcome |
|---|---|---|---|
| P1 | Junction, symlink and file-symlink escape against `cap-std` on the reference host, follow off and on | AMS-Q33 bounded fs, TST-S7 junction escape | pass |
| P2 | Component validation: `NUL`, `aux.txt`, `a:b`, trailing dot and space, 8.3 alias, long path, composed and decomposed Unicode, spaces and non-ASCII root | TST-44 | pass |
| P3 | Reparse tag survey: which tags `is_symlink` and the attribute check see (junction, symlink, OneDrive placeholder if present) | policy for unknown tags | pass (cloud placeholder row partial) |
| P4 | Case-sensitive directory flag detection and behaviour of the comparison key | case rules | pass |
| P5 | Long path with and without `LongPathsEnabled` and manifest | long path policy | partial (registry value 0 blocked) |
| P6 | `ReplaceFileW`, `MoveFileExW`, `std::fs::rename` against a target held open by another process with each share mode; record error codes and what the holder sees afterwards | AMS-Q33 atomic replace and fallback | pass (injection of 1176 and 1177 partial) |
| P7 | Directory `FlushFileBuffers` after replace: compile and run; no durability measurement possible without power loss, so only whether the call succeeds | durability statement | pass |
| P8 | `std::fs::File::try_lock` from two processes; behaviour on clone and drop; `fd-lock` as comparison | TST-45 | pass |
| P9 | Process suite: spaces and non-ASCII arguments, exit code, separate streams, sentinel environment variable absent, timeout kills a grandchild, cancel kills a grandchild, `.cmd` argument rejection | TST-46, AMS-Q34 | pass |
| P10 | Large-folder scan and hash measurement (10,000 and 100,000 files) to fix section 10 | AMS-Q57 | pass |
| P11 | Slint bridge responsiveness: scan on a worker with 20 Hz progress against UI frame time; flood test of `invoke_from_event_loop` | AMS-Q5 | pass |
| P12 | Read-only compile-fail test and tree-diff test | TST-48, AMS-Q41 | pass |
| P13 | The same generic test bodies (TST-44, TST-45, TST-46, TST-48) against a fake and the real ports, with negative controls | AMS-Q9 | pass |
| P14 | Runtime `ModeGate`: every mutation refused in read-only mode, mode cycle, flip under concurrency | AMS-Q41 | pass |
| P15 | Rename fallback with a DACL and creation-time copy against `ReplaceFileW`, `MoveFileExW` and plain rename | AMS-Q33 atomic replace fallback | pass |
| P16 | Case-sensitive directory detection, two names differing by case, flag inheritance | AMS-Q33 case rule | pass |

## 13. Proposed gate exit evidence (GT-01 part owned by this spike)

1. A results table for P1 to P12 with machine, Windows build, Rust version and crate versions, produced by `proof-procedure.md` and stored under the spike folder.
2. TST-44, TST-45, TST-46 and TST-48 implemented as automated tests against the real implementation and against a fake, both passing non-elevated.
3. A written decision record entry for each AMS-Q in section 11 signed off by the product owner, with the open policy question on linked config files answered.
4. A list of the exact crate versions and Cargo features adopted, checked for licence (all candidates above are MIT or Apache-2.0 or dual; `cap-std` is Apache-2.0 with LLVM exception or Apache-2.0 or MIT).

Status after the proofs of 2026-12-15 (details in `results.md`): item 1 holds (results table for P1 to P12 with host, Windows build, Rust version and crate versions; open sub-items: the registry value 0 combinations of P5, the 1176 and 1177 injection, a real cloud placeholder file). Item 2 holds (second pass, 2026-12-16): TST-44, TST-45, TST-46 and TST-48 run as the same generic bodies, non-elevated, against a fake and the real implementation (P13); `NetPort` has only a fake. Item 1 also gained P13 to P16 (rows above). Item 3 is open (owner sign-off, linked-config policy). Item 4 holds in part: versions and features are listed, the licence check was not run.

## 14. Sources (all read 2026-12-15)

Windows documentation
- [W1] https://learn.microsoft.com/en-us/windows/win32/fileio/maximum-file-path-limitation
- [W2] https://learn.microsoft.com/en-us/windows/wsl/case-sensitivity
- [W3] https://learn.microsoft.com/en-us/windows/win32/fileio/naming-a-file
- [W4] https://learn.microsoft.com/en-us/windows/win32/fileio/reparse-points
- [W5] https://learn.microsoft.com/en-us/windows/win32/api/fileapi/nf-fileapi-createfilew
- [W6] https://learn.microsoft.com/en-us/windows/win32/api/winbase/nf-winbase-replacefilew
- [W7] https://learn.microsoft.com/en-us/windows/win32/api/winbase/nf-winbase-movefileexw
- [W8] https://learn.microsoft.com/en-us/windows/win32/api/fileapi/nf-fileapi-lockfileex
- [J1] https://learn.microsoft.com/en-us/windows/win32/procthread/job-objects
- [J2] https://learn.microsoft.com/en-us/windows/win32/api/winnt/ns-winnt-jobobject_basic_limit_information

Rust standard library and blog
- [R1] https://doc.rust-lang.org/std/fs/fn.canonicalize.html
- [R2] https://docs.rs/dunce/1.0.5/dunce/
- [R3] https://raw.githubusercontent.com/rust-lang/rust/master/library/std/src/sys/fs/windows.rs (`FileType::new`)
- [R4] https://doc.rust-lang.org/std/os/windows/fs/trait.OpenOptionsExt.html
- [R5] https://doc.rust-lang.org/std/fs/fn.rename.html
- [R6] https://doc.rust-lang.org/std/process/struct.Command.html
- [R7] https://blog.rust-lang.org/2024/04/09/cve-2024-24576/
- [S1] https://doc.rust-lang.org/std/fs/struct.File.html (`lock`, `try_lock`, `unlock`, `sync_all`)

Crates
- [A1] crates.io API, https://crates.io/api/v1/crates/{name}: cap-std 4.0.3 (2026-08-20), fs4 1.1.1 (2026-12-02), fd-lock 4.0.4 (2025-03-10), win32job 2.1.0 (2026-11-10), windows 0.101.0 (2026-11-30, rust-version 1.85), process-wrap 11.1.0 (2026-12-09, rust-version 1.88.0), command-group 5.0.1 (2023-11-18), tempfile 3.27.0 (2026-03-11), atomic-write-file 0.3.1 (2026-08-11), dunce 1.0.5, wait-timeout 0.2.1, slint 1.19.1 (rust-version 1.95), tokio 1.54.2, tokio-util 0.7.20, crossbeam-channel 0.5.17, rayon 1.12.0
- [C1] https://raw.githubusercontent.com/bytecodealliance/cap-std/main/README.md
- [C2] https://raw.githubusercontent.com/cap-std/cap-std/main/cap-primitives/src/windows/fs/open_unchecked.rs
- [C3] https://github.com/cap-std/cap-std/issues/373
- [C4] https://docs.rs/cap-tempfile/latest/cap_tempfile/struct.TempFile.html
- [T1] https://docs.rs/tempfile/3.27.0/tempfile/struct.NamedTempFile.html
- [T2] https://raw.githubusercontent.com/Stebalien/tempfile/master/src/file/imp/windows.rs
- [T3] https://docs.rs/atomic-write-file/0.3.1/atomic_write_file/
- [L1] https://docs.rs/fd-lock/4.0.4/fd_lock/
- [L2] https://docs.rs/fs4/1.1.1/fs4/
- [J3] https://docs.rs/win32job/2.1.0/win32job/ and https://docs.rs/win32job/2.1.0/win32job/struct.Job.html
- [P1] https://docs.rs/process-wrap/11.1.0/process_wrap/
- [P2] https://raw.githubusercontent.com/watchexec/process-wrap/main/README.md
- [U1] https://docs.rs/slint/1.19.1/slint/fn.invoke_from_event_loop.html
- [U2] https://docs.rs/slint/1.19.1/slint/struct.Weak.html
- [U3] https://docs.rs/slint/1.19.1/slint/fn.spawn_local.html
- [U4] https://docs.rs/tokio/1.54.2/tokio/task/fn.spawn_blocking.html
