# SPK-10 - Proofs to run once a toolchain exists

Date: 2026-12-15. Every procedure below is marked **not yet run: toolchain absent** (no Rust toolchain and no MSVC Build Tools on this machine; nothing was installed). Run them from `RustSlint\spikes\design-studio\`. The design is accepted at GT-07 only on observed results, not on this document.

Prerequisites, to be installed by the owner, not by this spike: Rust stable with target `x86_64-pc-windows-msvc` (rustup), Visual Studio 2022 Build Tools with the "Desktop development with C++" workload, Windows 11. Optional tools: `slint-viewer` 1.19.1 (crates.io, read 2026-12-15), Accessibility Insights for Windows, NVDA. Narrator is built in. Never run any of this against real client configuration: the sketches use only the sample data compiled into `data.slint`.

## Proof 1 - The sketches compile (not yet run: toolchain absent)

```powershell
$repo = git rev-parse --show-toplevel   # run once from anywhere inside the repository
cd "$repo\spikes\design-studio"
cargo check                              # compiles build.rs, which compiles ui/app.slint and all imports
cargo run --release                      # opens the gallery window
# faster loop while fixing syntax, no Rust build:
cargo install slint-viewer --version 1.19.1 --locked
slint-viewer --style fluent ui\app.slint # confirm flag names with: slint-viewer --help
```

Pass: `cargo check` ends without error and the window opens. Expected: the first run will report syntax or property errors, because the sketches were written without a compiler. Fix them in the `.slint` files, keep a list in `results.md` (new file, owned by whoever runs this), and note any construct that had to change shape (see "Known sketch risks"). Fail condition for the design: a construct that cannot be expressed at all (for example an array-valued `stroke-dash-array` selected by a ternary, or `@children` inside an `if`) and has no small workaround.

## Proof 2 - Render every screen in both themes (not yet run: toolchain absent)

Goal: 12 screens x up to 7 states x 3 colour sets (dark, light, high contrast) = at most 252 images, plus the apply and restore sheets in each phase. Screens that have no empty or conflict meaning (Settings, Raw Config) skip those states.

1. Add a snapshot hook to `src/main.rs` (not in the sketch, to keep it free of extra dependencies). Outline; confirm the exact API on docs.rs for `slint` 1.19.1 (`Window::take_snapshot` is listed on the `Window` page, read 2026-12-15) and add the `image` crate for PNG:

```rust
// when AMS_GALLERY_SHOT=<path> is set: show, wait one frame, snapshot, save, quit
ui.show()?;
let path = std::env::var("AMS_GALLERY_SHOT").ok();
let weak = ui.as_weak();
slint::Timer::single_shot(std::time::Duration::from_millis(600), move || {
    if let (Some(ui), Some(path)) = (weak.upgrade(), path) {
        let buf = ui.window().take_snapshot().expect("snapshot");
        image::save_buffer(path, buf.as_bytes(), buf.width(), buf.height(), image::ColorType::Rgba8).expect("save");
    }
    slint::quit_event_loop().ok();
});
slint::run_event_loop()?;
```

2. Drive it with the environment switches that `main.rs` already reads:

```powershell
$routes = 'overview','clients','inventory','coverage','compare','plan','skills','activity','settings','raw','instructions'
$states = 'ready','loading','empty','error','busy','conflict','stale'
$schemes = @{ dark=@{AMS_GALLERY_SCHEME='dark'}; light=@{AMS_GALLERY_SCHEME='light'}; hc=@{AMS_GALLERY_SCHEME='dark'; AMS_GALLERY_HC='1'} }
$out = "$repo\docs\spikes\spk-10-slint-design\renders"
New-Item -ItemType Directory -Force $out | Out-Null
foreach ($s in $schemes.Keys) { foreach ($r in $routes) { foreach ($st in $states) {
  $env:AMS_GALLERY_ROUTE=$r; $env:AMS_GALLERY_STATE=$st
  $env:AMS_GALLERY_SCHEME=$schemes[$s].AMS_GALLERY_SCHEME
  $env:AMS_GALLERY_HC=$schemes[$s].AMS_GALLERY_HC
  $env:AMS_GALLERY_SHOT="$out\$r-$st-$s.png"
  .\target\release\ams-design-studio.exe
}}}
```

3. Standard widgets follow the system palette, not `Tokens`. For the light renders either set the Windows app mode to light before the run or use the in-window gallery switcher by hand for that set.
4. Convert the PNG set to WebP for the repository only after review (a conversion tool is a later choice).

Pass: every image shows the screen with no clipped text at 1280 x 800, every state is legible with text and glyph (look at a greyscale copy of the render, because the state must survive greyscale), and the owner reviews the set and writes down Keep, Revise or Discuss per screen (a gallery page for this is a later step).

## Proof 3 - Keyboard-only walk (not yet run: toolchain absent)

Mouse unplugged or not used. Start the release build in Read-only mode, dark.

| Step | Action | Expected |
|---|---|---|
| 1 | Window opens | focus is on the "Skip to content" button, or on the Overview heading after load |
| 2 | Tab | order: skip, crumbs, mode chip is not focusable, then navigation items, then main content; focus ring visible on each |
| 3 | Enter on "Skip to content" | focus moves into main; next Tab reaches "Scan now" |
| 4 | Enter on "Scan now" | page becomes busy with a progress banner; Cancel is reachable |
| 5 | Tab to a surface card, Enter, then Right and Left | card expands and collapses; no nested focus target inside |
| 6 | Navigation: Enter on "Coverage" | route changes, focus lands on the "Coverage" heading |
| 7 | Tab | enters the grid at one cell only; a second Tab leaves the grid (roving stop) |
| 8 | Arrows, Home, End, Ctrl+Home, Ctrl+End | focus moves as in A11Y-1; the row scrolls into view when needed |
| 9 | Enter on a cell | route changes to Compare; heading takes focus |
| 10 | In Compare: Tab through actions, segmented control, diff | disabled actions show the reason text; Left and Right change Semantic or Raw; no trap in the raw diff |
| 11 | Enter on "Review plan" (needs Standard mode: set in Settings first) | Plan page; focus on heading |
| 12 | Space on a target checkbox, Tab to a conflict action combo box | operable by keyboard |
| 13 | Enter on "Continue to final review" | the sheet opens, focus on Cancel |
| 14 | Tab repeatedly, then Shift+Tab | focus stays inside the sheet and wraps; background not reachable |
| 15 | Apply is disabled | reason text visible; after both checkboxes are checked Apply is enabled |
| 16 | Escape before Apply | sheet closes, focus returns to the page (record whether it is the "Continue" button or the main region: proof 5) |
| 17 | Apply, then (during applying) Escape | no effect, Cancel unavailable |
| 18 | After done: "Review restore" | restore sheet; "Restore snapshot" reachable |
| 19 | Activity: arrows, Enter | list navigates; "Review restore" reachable |
| 20 | Raw Config: Tab into the editor, then Tab out | Tab leaves the `TextEdit` (A11Y-1 no trap) |
| 21 | Skills: Install | disabled with reason until telemetry is chosen |
| 22 | Instructions route | no control that edits, syncs or converts exists |

Pass: every step behaves as written, or a deviation is recorded with a workaround.

## Proof 4 - Screen reader check (not yet run: toolchain absent)

Tools: Narrator, NVDA, Accessibility Insights (live inspect and events). Record transcripts as text.

1. Landmarks: list landmarks (NVDA D key, Narrator landmark navigation); expect banner, navigation, main, plus a region while a sheet is open.
2. Page heading: after each route change the heading text is announced with ", heading".
3. Coverage grid: navigate with arrows; each cell announces "row, column, state, credential binding differs (if so), detail". Then check item index and count ("n of N"). Record whether table commands exist (expected: no, per SPK-1).
4. List alternative: switch to List; each item announces every client and state.
5. Scan completion: run a scan to completion; the status chip and the scan summary announce politely once.
6. Error state: set `AMS_GALLERY_STATE=error`; the panel is announced assertively once, not repeatedly.
7. Apply sheet: opening announces the region name; steps announce Done, In progress, Pending; failure is announced assertively once.
8. Redaction: raw rows announce "Redacted value"; no fake token value from the fixtures is spoken anywhere.
9. Disabled actions: default action on a disabled button does nothing (Slint 1.19.0 behaviour, SPK-1) and the reason is read.

Pass: A11Y-1 to A11Y-4 observations recorded as achievable or workaround with the observed result, or the owner decides to defer an item.

## Proof 5 - Sheet focus and the page behind it (not yet run: toolchain absent)

1. With the apply sheet open, can a screen reader reach controls on the page behind it (virtual cursor, Narrator Caps Lock + arrows, NVDA browse-like review)? Upstream issue 15057 says the rest of the window is not hidden while a popup is open (SPK-1). If the page behind is reachable, test the fix: bind `accessible-enabled: false` on the main region while `Nav.modal` is true, or conditionally remove the interactive parts (a heavier change).
2. Close with Escape, Cancel and Close: where does focus land? The sketch lands on the main region; the requirement is the invoker. If an exact restore is needed, add a host-side function that records the focused element before open (the Rust `slint::ComponentHandle` has no focus query, so the sketch's alternative is an `invoker` string in `Nav` plus a `focus-invoker(id)` function on each screen).
3. Check that Tab wrap does not skip a control when Apply is disabled (the wrap logic handles that case; confirm).
4. Check the restore and confirm sheets, which reuse the frame but have no wrap logic yet.

## Proof 6 - Contrast, forced colours, focus ring (not yet run: toolchain absent)

1. Unit test: read each `Tokens` colour through the generated API in both schemes and assert the pairs in `tokens.md` section 2 with the WCAG formula. The numbers in `tokens.md` were computed from the hex values, so this test mainly guards drift.
2. On the renders (proof 2), sample pixels at five points per screen (text on panel, badge text on tint, focus ring on panel, line-strong edge, glyph) and compare with the table.
3. Windows contrast themes: switch Settings, Accessibility, Contrast themes to Aquatic, Desert, Dusk, Night sky and confirm what Slint does with no changes (expected: nothing). Implement the host flag read (`SystemParametersInfoW` with `SPI_GETHIGHCONTRAST`; named from general knowledge, confirm on Microsoft Learn) and set `Tokens.high-contrast`. Then set the `hc` colours from the system colours and re-check contrast.
4. Reduce motion: turn off Windows animation effects; confirm `Tokens.reduce-motion` is set by the host and that no animation runs (sheet appears instantly, skeleton frozen).
5. Fonts: confirm "Segoe UI Variable Text", "Segoe UI Variable Display" and "Cascadia Mono" resolve on the test machine and what Slint falls back to when absent.

## Proof 7 - Scale, high DPI, text spacing, diff size (not yet run: toolchain absent)

1. High DPI: set display scale to 100, 150 and 200 percent; at each, open Coverage and Compare; confirm sharp text, a visible 2 px focus ring, glyph strokes not blurred; drag the window between two monitors of different scale if available; record `Window::scale_factor()` after show (the SPK-1 proof 4 in `docs/spikes/spk-01-slint-foundation/README.md` covers the same ground for the hello window).
2. Text size: Windows Settings, Accessibility, Text size at 150 and 225 percent; the host sets `Tokens.text-scale`; confirm no clipped text and that grid cells and rows grow or wrap as designed.
3. 200 and 400 percent: confirm the coverage legend and header are understandable at 200 percent and that at 400 percent (window about 320 logical px wide) the layout is the stacked list with explicit surface headings.
4. Text spacing: raise letter, word and line spacing in the tokens by the WCAG amounts (in a test branch) and confirm nothing overlaps.
5. Diff size: load a synthetic 5,000-line `DiffLine` model; scroll with wheel and keyboard; record frame time and memory; confirm two bound `ListView`s stay in step. Verify the `similar` inline-change API and the feature flag that enables it on 3.3.0.

## Proof 8 - Enumeration tests (not yet run: toolchain absent)

With `i-slint-backend-testing` 1.19.1 in `cargo test`:

- TST-54: list the callbacks of `InstructionScreen` and every component it instantiates; assert the set is `{copy-summary, open-location}` plus navigation. Assert that `RawScreen` with `instruction-source: true` shows only the refusal callout.
- TST-55: for each `CellState`, `Compat`, `Health` and `Mark` value, instantiate the badge, read its accessible label and assert it equals the word from `StateWords` or `MarkWords`, and that the glyph path differs between values.
- TST-56: walk the whole accessibility tree for every route and state; search labels, descriptions, values and ids for the fake token names that must not appear as values (`AMS_FAKE_TOKEN_*` names may appear, values never exist in the model).

## Proof 9 - Look of standard widgets next to `Tokens` (not yet run: toolchain absent)

Open Settings, Plan and Skills in dark and light; compare the accent of `CheckBox`, `Switch`, `ComboBox` and `ProgressIndicator` (style `fluent`, palette driven) with `Tokens.accent` and with the AMS buttons. Decide: accept, set the style palette to match (not possible from Slint code without the style API; to verify), or replace the few visible ones with AMS components.

## Known sketch risks (to look at first in proof 1)

| Construct | Why it may fail |
|---|---|
| `AccessibleLiveness.polite` and the ternary `root.assertive ? AccessibleLiveness.assertive : ...` | the enum name is from the property documentation (common.mdx, read 2026-12-15); it may not be addressable as an expression value in `.slint` |
| `animation-tick()` and `Math.mod(...)` in `Skeleton` | used from memory of the language reference; replace with a repeating `animate` on a property if rejected |
| `@children` inside a conditional element (`StateFrame`) | may need the children placed in a wrapper that is always present |
| `stroke-dash-array: cond ? [10px, 4px] : cond2 ? ... : []` in `RouteMap` | array-valued ternary may not type-check; use three `Path` variants |
| `String.to-uppercase()` in `BindingCard` | confirm the function name in the 1.19.1 string reference |
| `public function` on a global called from child components (`Nav.navigate(...)`) | should work; confirm functions with side effects are allowed on globals |
| `changed <property> => { }` on `FocusScope` ids and on globals' derived properties | confirm syntax for `changed` callbacks in 1.19.1 |
| `accessible-action-expand`, `accessible-item-selected`, `accessible-item-index` on repeated `Rectangle`s | names come from SPK-1's accessible property list; confirm each |
| Path `commands` with arcs (`A`) in glyphs, and the `viewbox` scaling of `Glyph` | SVG arc support in Slint paths to confirm; if unsupported, draw circles with `Rectangle` |
| Tab traversal detail: `focus-on-tab-navigation` on the active grid cell only | confirm it removes the other cells from Tab order but they still accept programmatic focus |
| Several `FocusScope` elements with the same name `fs` in repeated rows | each repeated instance has its own; confirm no scope clash with the outer id |
| `KeyBinding` and `@keys` | present in current docs, possibly newer than 1.19.1; not used |
| `ListView` containing `HorizontalLayout` rows with `for` inside (grid) | confirm virtualisation and `viewport-y` clamp behave as in `clamp-go` |

## Proposed GT-07 exit evidence from this spike

Pass when all of: proof 1 passes; the render set is reviewed and accepted by the owner; proofs 3, 4, 5 and 6 have recorded results with every A11Y row at "achievable" or "workaround built and observed", or an explicit owner deferral; proof 8 passes; proof 7 shows no clipped text at 200 and 400 percent and diff scrolling is smooth at 5,000 rows; proof 9 produces an owner decision. Until then GT-07 stays open.
