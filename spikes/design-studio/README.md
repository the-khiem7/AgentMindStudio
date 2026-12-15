# design-studio (SPK-10)

Slint sketch of the "Patchbay" design direction: tokens, components, every screen and state, sample
data shaped from `fixtures/clients/`, and a small gallery host. Compiled and run with Slint 1.19.1 on
the reference host (results in `docs/spikes/spk-10-slint-design/results.md`). Not part of the product.

## Build and run

```powershell
cargo build --release                 # build.rs compiles ui/app.slint with the fluent style
.\target\release\ams-design-studio.exe
cargo test --release                  # proof 6.1 contrast, proof 8 enumeration (TST-54/55/56), similar inline API
```

The gallery host reads `AMS_GALLERY_*` environment variables (route, state, colour set, sheet, phase,
window size, text scale, synthetic diff size, frame timing, snapshot file). The list is at the top of
`src/main.rs`. `src/host.rs` reads the Windows contrast, animation and text-size settings (read only).

## Proof scripts (`scripts/`, Windows PowerShell 5.1)

Run from `spikes/design-studio/scripts` with `powershell -NoProfile -ExecutionPolicy Bypass -File <script>`.

| Script | Proof | What it does |
|---|---|---|
| `render-gallery.ps1` | 2 | 11 routes x 7 states x 3 colour sets plus 7 sheet views per set (252 PNG) through the snapshot hook |
| `walk-cycles.ps1` | 3 | full Tab cycle on nine routes, focus read through UI Automation |
| `walk-steps.ps1` | 3 | the 22-step keyboard walk of `proofs.md` |
| `walk-retest.ps1`, `walk-retest3.ps1` | 3, 5 | Standard-mode sheet steps, focus trap, focus return, applying phase, restore and confirm sheets |
| `bench-diff.ps1` | 7.5 | n-line synthetic raw diff, 300 wheel notches, frame gaps and working set |
| `uia.ps1`, `walk-lib.ps1` | helpers | start the window, give it the foreground, send keys, read the focused element |

`cargo run --release --example uia_tree -- <filter>` (with the gallery open) prints the UIA 3
properties a screen reader uses: landmark type, live setting, heading level, dialog flag.

Keys go to the gallery window only. Another program on the same desktop can take the foreground for
a moment; the helpers wait for focus to come back and print `(focus outside AMS)` if it does not.
