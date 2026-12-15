# design-studio (SPK-10)

Slint sketch of the "Patchbay" design direction: tokens, components, every screen and state, sample
data shaped from `fixtures/clients/`, and a small gallery host. Compiled and run with Slint 1.19.1 on
the reference host (results in `docs/spikes/spk-10-slint-design/results.md`). Not part of the product.

## Build, test and render

```powershell
cargo build                           # build.rs compiles ui/app.slint with the fluent style (opt-level 1, no debug info)
cargo test                            # 26 headless tests: keyboard walk, layout, accessibility tree, scroll, controls, contrast, enumeration, Markdown
.\scripts\render-gallery.ps1          # 61 PNG into docs/spikes/spk-10-slint-design/shots (headless, no window)
.\target\debug\ams-design-studio.exe  # the interactive gallery window (needs a display; the proofs do not use it)
```

Everything under `cargo test` runs on the Slint testing backend with the software renderer: no window
is created, no operating-system input is sent, nothing takes the foreground. `target/` grows to a few
GB with the dev profile; `cargo clean` frees it.

| Test file | Proof |
|---|---|
| `tests/keyboard_walk.rs` | 3 and 5: the 22-step keyboard walk, focus reads, sheet Tab trap, applying phase |
| `tests/a11y.rs` | 4 and 5: landmarks, page behind a sheet, focus return, SPK-9 A3 and A9 |
| `tests/layout.rs` | 2 and 7.2: page scroll, diff rows, error panel, size tokens, focus into view |
| `tests/text_spacing.rs` | 7.2 and 7.4: box-collision measurement at text size 1.5, 2.25 and the WCAG spacing |
| `tests/diff_scroll.rs` | 7.5: side-by-side sync and the 5,000-line scroll cost |
| `tests/controls.rs` | 9: own check box, switch, progress bar (roles, keys, fill pixels) |
| `tests/contrast.rs`, `tests/similar_inline.rs` | 6.1 and 7.5: token contrast, `similar` inline API |
| `tests/enumeration.rs` | 8: TST-54, TST-55, TST-56 |
| `tests/spk1_markdown_tr.rs` | SPK-1: Markdown transform, `@tr()` |

## Gallery host

`src/main.rs` reads `AMS_GALLERY_*` environment variables (route, state, colour set, sheet, phase,
window size, text scale, synthetic diff size, frame timing, snapshot file, display scale, WCAG text
spacing). The list is at the top of the file. With `AMS_GALLERY_SHOT=<file.png>` the host renders
headless and exits; without it the host opens the interactive window and reads the Windows contrast,
animation and text-size settings (read only, `src/host.rs`). `src/gallery.rs` holds the configuration
the host and the tests share, `src/headless.rs` the testing-backend helpers.

A display scale other than 1.0 cannot be snapshotted on the testing backend of Slint 1.19.1 (the
software renderer panics on the buffer size); layout, keys and the accessibility tree work at any scale.

## First-pass scripts (`scripts/`, Windows PowerShell 5.1)

`walk-cycles.ps1`, `walk-steps.ps1`, `walk-retest.ps1`, `walk-retest3.ps1`, `bench-diff.ps1`,
`uia.ps1` and `walk-lib.ps1` are the first-pass proofs that sent real key events and wheel input to a
visible gallery window and read UI Automation. The headless tests above replace them; the scripts stay
as the record of that run and are not meant to be run again. `examples/uia_tree.rs` reads the UIA 3
properties of a running gallery window (landmark type, live setting, heading level, dialog flag).
