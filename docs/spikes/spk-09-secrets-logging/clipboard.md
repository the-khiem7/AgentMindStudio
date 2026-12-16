# SPK-9 clipboard behaviour proof (TST-S5, clipboard half)

Gate served: GT-06 (TST-S5 redaction), clipboard sink of INV-18.
Code: `spikes/clipboard-probe/` (`arboard` 3.7.0 pinned with `=`, `windows-sys` 0.101.0 pinned, `Cargo.lock` kept). No window and no dialog; the contention holder uses an invisible message-only window.
Toolchain: rustc and cargo 1.100.1, `stable-x86_64-pc-windows-msvc`.
Host: on the reference host (Windows 11 Pro 23H2, build 22631, x64).

## Run

Commands: `clipboard-probe` (proofs 2 to 5 and the restore) and `clipboard-probe p5` (contention only, rerun after the holder was changed, see P5). The probe writes the shared clipboard, so it ran once inside an agreed window.

| Item | Value |
|---|---|
| First run, clipboard window | 04:09:10.897Z to 04:09:19.705Z (8.8 s) |
| Contention rerun, window | 04:10:25.502Z to 04:10:28.531Z (3.0 s) |
| Saved clipboard at start | no text, no formats (length 0) |
| Restore | ok on attempt 1 in each run; clipboard empty again, formats after: none |

Restore is done after the proofs even when a proof panics (`catch_unwind`), by setting the saved text, or clearing when there was none. Content is never printed, only presence and length.

## Results

| Proof | Outcome | Observed |
|---|---|---|
| P2 redacted copy | pass | A view-model string with a planted sentinel (`API_KEY=<sentinel>`) was redacted (`API_KEY=[REDACTED]`) and copied; read back: sentinel absent, token `[REDACTED]` present (57 bytes). The redactor in the probe is a stand-in for the AMS policy; the proof is about what reaches the clipboard. |
| P3 history and cloud exclusion | partial | `arboard` `SetExtWindows` (`exclude_from_monitoring`, `exclude_from_cloud`, `exclude_from_history`) wrote all three formats: `ExcludeClipboardContentFromMonitorProcessing` (4 bytes, DWORD 0), `CanUploadToCloudClipboard` (4 bytes, DWORD 0), `CanIncludeInClipboardHistory` (4 bytes, DWORD 0) next to text formats 13, 16, 1 and 7. No Win32 call was needed beyond `arboard`. Registry `HKCU\Software\Microsoft\Clipboard\EnableClipboardHistory` = 1 (history enabled on the reference host), so the formats matter there. Whether the history actually skipped the item was not checked: reading history needs the WinRT `Clipboard.GetHistoryItemsAsync` API or the Win+V panel, which needs a UI thread or a visible panel. Needs a UI to check. |
| P4a auto-clear, clipboard untouched | pass | Sequence number (`GetClipboardSequenceNumber`) recorded right after the copy; after 3 s (shortened from 30 s) it still matched; the clipboard was cleared and read back empty. |
| P4b auto-clear, user copied later | pass | After AMS's copy (sequence 24) another copy moved the sequence to 29; at the timeout the sequences differed, AMS did not clear and the later value was intact. One copy increases the sequence by several steps, so compare with equality, never with "+1". |
| P5 contention | pass | See below. |

### P5 contention

First attempt: a thread of the same process held `OpenClipboard(NULL)`; no contention happened (open succeeded, 0 retries). Two `OpenClipboard(NULL)` callers do not exclude each other, so the procedure was wrong. Fixed: a second process holds the clipboard with an invisible message-only window as owner (the normal case of another application).

With the holder in another process:

| Holder time | Raw `OpenClipboard(NULL)` | `arboard` `set_text` | Retry loop, 10 ms sleep |
|---|---|---|---|
| 300 ms | fails, `GetLastError` = 5 (access denied) | `Err("The native clipboard is not accessible due to being held by another party.")` after 27 ms | succeeds after 27 attempts, 281 ms |
| 2500 ms | fails, error 5 | same error after 27 ms | succeeds after 239 attempts, 2479 ms |

`arboard` gives up after about 27 ms internally, so a short holder already surfaces the error.

## What AMS must do

1. Build the clipboard string only from `RedactedText`; copy by `arboard` 3.7.0 `set()` with the three privacy options on Windows for every AMS copy (history is enabled on the reference host).
2. Retry on the clipboard-occupied error with a 10 ms sleep up to about 2 to 3 s, off the UI thread; after that show a non-blocking "clipboard busy, try again" message and never block the UI.
3. Auto-clear (default timeout 30 s, configurable, off for non-sensitive copies): record `GetClipboardSequenceNumber` right after the copy; at the timeout clear only when it is unchanged.
4. Save and restore nothing of the user's clipboard in the product; the save and restore here is a test-harness concern.
5. Do not use one-process holders to test contention; use a second process with an owner window.

## Recommendations

| Recommendation | Status |
|---|---|
| Copy only redacted text, and verify by reading it back | confirmed by proof P2 |
| Use `arboard` 3.7.0 `SetExtWindows` privacy options | partly confirmed by proof P3: formats written; effect on history unconfirmed (needs a UI) |
| Auto-clear only when the sequence number is unchanged | confirmed by proofs P4a, P4b |
| Retry open with short sleeps and report busy after a timeout | confirmed by proof P5 |

## Gate note

GT-06 clipboard evidence: P2, P4 and P5 hold. The proposed exit evidence also lists "history does not take the item"; that part is unconfirmed until a UI-based check.
