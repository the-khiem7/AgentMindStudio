# SPK-10 - Proof results

Date: 2026-12-15. Procedures: `proofs.md`. Code: `spikes/design-studio/`. Evidence: `shots/` (PNG renders) and `evidence/` (keyboard-walk transcripts).

All results are on the reference host: Windows 11 Pro 23H2 (build 22631) x64, 8-core AMD Ryzen 7 6800H laptop CPU, integrated AMD Radeon GPU, 24 GB RAM, one 1920 x 1080 display at 115 percent scale (110 DPI; Slint reports `scale_factor` 1.1458334). Window size 1280 x 800 logical (1467 x 917 physical) unless stated.

Toolchain and crates: rustc and cargo 1.100.1, `stable-x86_64-pc-windows-msvc`, Visual Studio Build Tools 2022. `slint` and `slint-build` 1.19.1 (features `std`, `backend-winit`, `renderer-femtovg`, `renderer-software`, `accessibility`, `compat-1-2`; style `fluent`), `image` 0.25.10 (PNG only), dev: `i-slint-backend-testing` 1.19.1, `similar` 3.3.0 (feature `inline`), `uiautomation` 0.26.0. Versions are pinned in `Cargo.toml` and locked in `Cargo.lock`. A clean release build takes about 4 minutes; an incremental `.slint` change about 1.5 minutes.

## Summary

| Proof | Outcome | Key number |
|---|---|---|
| 1 Sketches compile | pass | 13 files compile after 11 kinds of fix (about 30 edits); no construct had to be dropped |
| 2 Render every screen and state | partial | 252 renders, all 1467 x 917; 54 kept in `shots/`; layout defects listed; design review pending |
| 3 Keyboard-only walk | pass after fixes | 22 of 22 steps pass on the final build (step 23, raw diff keys, added later: pass); 5 failed on the first run and were fixed |
| 4 Screen reader check | partial (Narrator and NVDA blocked) | UIA tree: 0 landmarks of 161 elements, no heading level; live settings and item position present |
| 5 Sheet focus and the page behind | partial | Tab trap holds in all four sheets; page behind stays in the UIA tree; focus returns to the main region, not the invoker |
| 6 Contrast, forced colours, focus ring | partial | 129 token pairs pass, tightest 3.02 (light `line-strong` on `inset`); every token hex found in rendered pixels; contrast-theme switch blocked |
| 7 Scale, high DPI, text size, diff size | partial | sharp at 1.0, 1.15, 1.5, 2.0; text size 2.25 clips; 5,000-line diff median frame gap 16.4 ms, p95 19.6 ms |
| 8 Enumeration tests | pass | TST-54, TST-55, TST-56 pass; 231 trees and 28,557 strings scanned, no value-like string |
| 9 Standard widgets next to `Tokens` | done, decision pending | `CheckBox` fill follows the Windows accent (`#F5B203` dark, `#8F5100` light), not `Tokens.accent` |

## Proof 1 - The sketches compile: pass

Command: `cargo check`, then `cargo build --release` in `spikes/design-studio/`. `slint-viewer` was not installed; the compile loop through `build.rs` was fast enough (about 1.5 minutes per change).

Fixes (each is a syntax or naming slip; no design element had to change):

| # | File | Compiler message (trimmed) | Fix |
|---|---|---|---|
| 1 | `app.slint` | stray characters before the root `VerticalLayout` | removed |
| 2 | `parts.slint` (4 places) | `Cannot convert string to AccessibleRole. Did you mean 'AccessibleRole.text'?` | `accessible-role: AccessibleRole.text` (the bare word `text` is not accepted as a role value) |
| 3 | `screens-a/b/c.slint` (9 places) | `Syntax error: expected ';'` | `PageHeading { text: ...; sub: "..."; }` (missing `;` before `}`) |
| 4 | `diff.slint`, `layers.slint` (4 places) | `Element 'FocusScope' does not have a property 'on'` / `'sel'` | inside a child element `self` is that child; use `i == root.current`, `i == root.selected`, `i == root.cur` |
| 5 | `diff.slint`, `grid.slint` | `The property 'viewport-y' has been deprecated: Please use 'content-y' instead` | `content-y` |
| 6 | `sheets.slint` | `Cannot access id 'parent'` in a property declaration | `root.width` |
| 7 | `sheets.slint` | `Cannot convert void to bool` (callback `tab-wrap(bool) -> bool` without `return`) | explicit `return true` / `return false` |
| 8 | `grid.slint` | `Cannot override property 'row'` | `GridCell.row` renamed `data` (`row` is a built-in property name) |
| 9 | `frames.slint` | `The @children placeholder cannot appear in a conditional element` | always-present wrapper, collapsed with `visible` and `max-height` outside the ready, busy, conflict and stale states |
| 10 | `layers.slint` | `` `stroke-dash-array` must be an array literal `` | three conditional `Path` elements, one per dash style |
| 11 | `app.slint` | warning: `The layout stretches the 'height' of this element, so 'y' can move it past the edge` | removed `y:` on glyph and chips inside layouts |

Known sketch risks that compiled unchanged: `AccessibleLiveness.polite` and the assertive ternary as expression values, `animation-tick()` and `Math.mod` in `Skeleton`, `String.to-uppercase()`, `public function` on a global called from child components, `changed <property> =>` on ids and globals, `accessible-action-expand`, `accessible-item-selected`, `-index`, `-count` on repeated `Rectangle`s, arcs (`A`) in glyph paths, `focus-on-tab-navigation` on one grid cell, repeated `fs` ids, `ListView` rows built from `HorizontalLayout` with `for`.

Later changes made while running proofs 2 to 5 (behaviour, not syntax): segmented-control minimum width 96 px to 48 px (the fifth coverage column was cut off); an `EmptyState` fixed-width child capped the whole window at 806 logical px (wrapped in a centred row); sheet Tab wrap, focus on open, applying-phase focus and restore and confirm traps (proofs 3 and 5); arrow keys now move focus in `Segmented` and the Activity list; `Sample.raw-lines` and the three font tokens became `in-out` so the host can set them; `About` sheet and the two shell entries added (see README section 3).

Component count after compile: 40 building-block components (39 from the sketch plus `AboutSheet`) and 5 globals (`Tokens`, `Nav`, `Sample`, `StateWords`, `MarkWords`), 11 screens and the window, in 13 `.slint` files. The estimate was 38 building blocks. No component had to be added to make the sketch compile.

## Proof 2 - Render every screen and state: partial

Command: `scripts\render-gallery.ps1` (calls the host with `AMS_GALLERY_SHOT=<file>`; the host shows the window, waits 900 ms, calls `Window::take_snapshot()`, saves PNG through `image`, quits). 252 renders in 320 s: 11 routes x 7 states x 3 colour sets (231) plus apply sheet phases 0 to 3, restore, confirm-link and About per colour set (21). Every render is 1467 x 917 (checked by script). Size 70 KB to 258 KB each.

Kept in `shots/` (54 files, 10 MB, largest 235 KB): every screen in the ready state per colour set (33), the apply sheet phase 0, restore, confirm-link and About sheets per colour set (12), all seven Coverage states in dark (6 more), and apply phases 1 to 3 in dark (3). File names: `<set>-<route>-<state>.png`, `<set>-sheet-<sheet>.png`, `set` = `dark`, `light`, `hc`. The full set is reproducible with the script. Four proof 7 images are kept as `proof7-*.png`.

The light set needs no Windows app-mode change: the host sets `Tokens.scheme-override` and calls `apply-scheme()`, which assigns `Palette.color-scheme`, so standard widgets follow too.

Observed defects (a first pass, input to the Keep, Revise or Discuss review):

| Screen | Observation |
|---|---|
| Overview, Compare, Plan | page content is taller than 800 logical px and there is no page scroll; the bottom row (Plan: "Continue to final review", Compare: the diff) is cut off at the window edge |
| Compare, Plan | the semantic diff `ListView` gets one visible row at 1280 x 800 (squeezed by the content above) |
| Coverage error state, every error state | the four `ErrorPanel` buttons stretch to about 120 px high; label rows have large gaps |
| Plan | the target box "Kilo (CLI, VS Code, JetBrains)" text runs past its 140 px box in the route map |
| Inventory | tree item labels are elided at the default width ("Linked aliases n...") |
| Skills | detail lines in the list ("Not installable until the manifest is...") are cut |
| Apply sheet | the sheet title area keeps a tall empty gap under the subtitle in the About and restore sheets |
| Gallery bar | the theme segment shows "Dark" selected in the light and high-contrast renders (the bar is not bound to the host's choice); design-review only |
| All | state glyph shapes differ per value (TST-55 asserts distinct paths), so state survives greyscale; a greyscale copy was not reviewed image by image |

The Keep, Revise or Discuss review per screen is not done; it is a GT-07 condition.

## Proof 3 - Keyboard-only walk: pass after fixes

Commands: `scripts\walk-cycles.ps1`, `scripts\walk-steps.ps1`, `scripts\walk-retest.ps1`, `scripts\walk-retest3.ps1`. Keys are sent with `System.Windows.Forms.SendKeys` to the gallery window; the focused element is read with `System.Windows.Automation` after each key. Transcripts of the final build: `evidence/proof3-walk-steps.txt`, `evidence/proof3-5-walk-sheets.txt`, `evidence/proof3-5-walk-applying-restore.txt`.

Procedure fixes: the process `MainWindowHandle` points to a helper window, so the scripts find the top-level window named "AgentMindStudio" by process id; UIA reports no focused element until the window has received one key event, so the helper sends Tab then Shift+Tab first; Standard mode needs `AMS_GALLERY_MODE=standard` (step 11 also passes through Settings).

| Step | Outcome | Observed (final build) |
|---|---|---|
| 1 | pass | start focus on "Overview, heading" |
| 2 | pass | Tab order: page content, then gallery bar, then Skip to content, breadcrumb, Last change, 7 navigation items, Check for updates, About, main region; the mode chip and the status chip are not tab stops |
| 3 | pass | Enter on Skip moves focus to the main region ("Page content"); next Tab reaches the page heading, then "Scan now" |
| 4 | pass | Enter on Scan now: the button becomes "Scanning" (disabled), the busy banner shows, "Cancel" is reachable by Tab |
| 5 | pass | card: Enter and Space toggle Expanded and Collapsed (UIA ExpandCollapse), Left collapses, Right expands a collapsed card; no tab stop inside a card |
| 6 | pass | Enter on Coverage: focus on "Coverage, heading" |
| 7 | pass | Tab enters the grid at one cell; the next Tab leaves the grid; Shift+Tab returns to the same cell |
| 8 | pass | Right, Down, End (last column), Home (row header), Ctrl+End (last cell), Ctrl+Home (first row header), Up at the top stays |
| 9 | pass | Enter on a cell: Compare, focus on its heading |
| 10 | pass after fix | Left and Right change Semantic and Raw and focus follows (first run: the choice changed but focus stayed on the first segment); disabled actions are not tab stops and their reason is a text element beside them; the raw diff has no tab stop at all, so it cannot be scrolled by keyboard (no trap, but no keyboard scrolling) |
| 11 | pass | Settings, Mode, Right: "Standard mode" chip; Review plan reachable and opens Plan, focus on its heading |
| 12 | partial | Space toggles a target checkbox; on the conflict `ComboBox` Down changes the value directly ("Merge supported fields" to "Skip"); Space and Alt+Down do not report an expanded state through UIA |
| 13 | pass | Continue to final review: sheet opens, focus on Cancel |
| 14 | pass after fix | Tab and Shift+Tab cycle Show raw diff, two checkboxes, Cancel (and Apply when enabled) inside the sheet. First run: Tab from Cancel left the sheet to "Skip to content" because the disabled Apply was not a tab stop and the wrap waited for Apply |
| 15 | pass | Apply disabled with "Confirm the targets to enable Apply."; enabled after both checkboxes |
| 16 | pass | Escape closes the sheet; focus lands on the main region "Page content", not on the Continue button (see proof 5) |
| 17 | pass after fix | Enter on Apply: phase "Writing, do not close the app"; Escape has no effect; Cancel unavailable; Tab and Shift+Tab stay on the sheet region. First run: focus fell out of the sheet to the page when Apply hid |
| 18 | pass after fix | Review restore opens the restore sheet with focus on Cancel; Tab cycles Cancel and Restore snapshot. First run: focus stayed on the page and Tab went to the page behind |
| 19 | pass after fix | Activity list: Down and Up move focus item to item; Tab reaches Review restore. First run: arrows changed the selection but focus stayed on the first item |
| 20 | pass | Tab and Shift+Tab leave the Raw Config `TextEdit` |
| 21 | pass | Install disabled with reason in read-only mode and before the telemetry choice; after Space on the telemetry switch it is enabled and reachable |
| 22 | pass | Instructions: the only page actions are "Copy redacted summary" and "Open source location" |

## Proof 4 - Screen reader check: partial

Narrator and NVDA transcripts: blocked. NVDA is not installed (installing software is out of scope), and a Narrator session speaks on the shared desktop and needs a listener to transcribe. Unblock: a session with NVDA installed and a person recording the announcements, or Accessibility Insights event recording.

Tree part, run instead: `cargo run --release --example uia_tree` (crate `uiautomation` 0.26.0, UIA 3 properties) and `System.Windows.Automation` walks. The managed `System.Windows.Automation` client returns "Unsupported Property" for LiveSetting, LandmarkType and HeadingLevel, so the UIA 3 client is needed for those.

| Check | Outcome | Observed |
|---|---|---|
| 1 Landmarks | fail | banner, navigation, main and region appear as named `Group` elements ("AgentMindStudio status", "Main", "Page content"); `LandmarkType` is 0 on all 161 elements. Landmark navigation (NVDA D, Narrator landmarks) will find nothing |
| 2 Heading | partial | "Overview, heading" is a text element; the word "heading" is in the name; `HeadingLevel` is none |
| 3 Grid | pass (tree) | each cell is a `ListItem` with a full sentence ("primary-alias, Kiro, Linked aliases, credential binding differs. also named secondary-alias, same endpoint, token B") and `PositionInSet` / `SizeOfSet` 1..24 of 24 (cells are counted with the row headers) |
| 5 Scan status | pass (tree) | status chip and scan banner have LiveSetting 1 (polite) |
| 6 Error | partial | the `ErrorPanel` has LiveSetting 2 (assertive), and every descendant (texts and four buttons) inherits 2, so a screen reader may announce more than once; to observe with a screen reader |
| 7 Apply sheet | partial | the sheet is a `region` named "Review before writing" (localized type "region"), not a dialog (`IsDialog` false); its warning Callout is polite |
| 8 Redaction | pass | Raw Config shows "Values redacted"; TST-56 found no value-like string in any tree |
| 9 Disabled actions | partial | disabled buttons report `IsEnabled` false; the reason is a separate text element after the button, not the button's description |

## Proof 5 - Sheet focus and the page behind it: partial

| Item | Outcome | Observed |
|---|---|---|
| 5.1 page behind reachable | fail | with the apply sheet open, "Back to comparison", "Skip to content" and the navigation items stay in the UIA tree, enabled and not offscreen; Tab cannot reach them after the step 14 fix, but a screen reader's review cursor can. Workaround not built: Slint 1.19.1 has no property that hides a subtree from the accessibility tree; the remaining option is to remove the page's interactive parts while `Nav.modal` is true, which also removes the evidence the sheet is meant to keep visible |
| 5.2 focus on close | partial | Escape, Cancel and Close all land on the main region ("Page content"), not the invoking button; exact restore needs the `invoker` pattern described in `proofs.md` |
| 5.3 Tab wrap with Apply disabled | pass after fix | see step 14 |
| 5.4 restore, confirm and About sheets | pass after fix | each moves focus to its first button on open and wraps Tab and Shift+Tab between its buttons; the restore sheet's diff rows are outside the wrap (not tab stops) |

## Proof 6 - Contrast, forced colours, focus ring: partial

| Item | Outcome | Observed |
|---|---|---|
| 6.1 token pairs | pass | `cargo test --release --test contrast`: 129 pairs over dark, light and high contrast, all at or above 4.5 (text) or 3 (non-text). Tightest: light `line-strong` on `inset` 3.02, light `line-strong` on `base` 3.40, dark `line-strong` on `raised` 3.51. Matches `tokens.md` |
| 6.2 rendered pixels | pass | every token hex sampled appears exactly in the renders (dark Coverage: base `#10151A` 607,700 px, panel `#161C23`, accent `#5BC0F8`, focus `#FFD84D` 4,873 px, line-strong `#6C7B89`; light and high contrast likewise), so rendered ratios equal the computed ones for solid areas |
| 6.3 Windows contrast themes | blocked | switching Aquatic, Desert, Dusk or Night sky changes a system setting (out of scope). The host flag read is implemented (`src/host.rs`, `SystemParametersInfoW(SPI_GETHIGHCONTRAST)`) and reads `high_contrast=false` on the reference host; when true the host sets `Tokens.high-contrast`. Unblock: a test account where the theme may be switched. The `hc` colour set itself renders (`hc-*` shots) |
| 6.4 reduce motion | partial | host reads `SPI_GETCLIENTAREAANIMATION` (`animations=true` on the reference host) and sets `Tokens.reduce-motion`; switching the Windows setting is out of scope |
| 6.5 fonts | pass with a finding | installed: Segoe UI Variable (`SegUIVar.ttf`), Cascadia Mono, Cascadia Code. Snapshot comparison with one family on every text token: "Segoe UI Variable Text" and "Segoe UI Variable Display" render identically to each other and differently from the fallback; "Segoe UI Variable", "Segoe UI" and an absent family render identically, so the fallback is Segoe UI; "Cascadia Mono" resolves. Display gives no optical-size difference from Text |

Standard widgets do not follow the high-contrast token set: the `CheckBox` fill stays amber in `hc` renders (proof 9).

## Proof 7 - Scale, high DPI, text size, diff size: partial

| Item | Outcome | Observed |
|---|---|---|
| 7.1 high DPI | pass (simulated scales) | native 115 percent and `SLINT_SCALE_FACTOR` 1, 1.5, 2: snapshots 1280 x 800, 1920 x 1200, 2560 x 1600; text, 1 px edges, 2 px focus ring and glyph strokes sharp (`shots/proof7-scale200-coverage-crop.png`). `Window::scale_factor()` reads 1.0 directly after `show()` and 1.1458334 after 500 ms; read it after the first frame. Changing the Windows display scale and dragging between monitors: blocked (one display; system setting) |
| 7.2 text size | fail | `AMS_GALLERY_TEXT_SCALE` 1.5: readable, coverage sub-lines elided. 2.25: coverage cells keep `cell-h` 48 px and clip the sub-line, breadcrumb and status chips overlap, gallery bar labels overlap (`shots/proof7-textscale225-coverage.png`). `row-h`, `cell-h`, `button-h` must scale with `text-scale` |
| 7.3 200 and 400 percent | partial | at 640 logical px wide the narrow layout takes over (top page row, coverage as a list with surface headings) and is readable; at 320 px the list works but the banner clips the breadcrumb and chips (`shots/proof7-width640-coverage.png`, `-width320-`) |
| 7.4 text spacing | superseded, see "Text spacing and size fixes" | earlier status: blocked; `Tokens` has no letter, word or line spacing tokens to raise, and Slint `Text` has no line-height property; the test needs those tokens first |
| 7.5 diff size | pass (unified pane) | `scripts\bench-diff.ps1 -Lines 5000` on the restore sheet's raw diff: 300 wheel notches down and 150 up, 790 frames, median frame gap 16.4 ms, p95 19.6 ms, max 70.1 ms; working set 135 MB after start, 150 MB after scrolling (40-line baseline: 129 MB and 147 MB). The pane's UIA subtree has 44 elements for both sizes (rows are virtualised). Side-by-side scroll sync not measured: on Compare the diff `ListView` is squeezed to one row (proof 2) |
| 7.5 `similar` inline API | pass | `cargo test --release --test similar_inline`: `similar` 3.3.0 with feature `inline` gives `TextDiff::iter_inline_changes` and `iter_strings_lossy`; a changed command line yields Delete and Insert lines with emphasised segments |

## Proof 8 - Enumeration tests: pass

Command: `cargo test --release --test enumeration -- --nocapture` (`i-slint-backend-testing` 1.19.1, `init_no_event_loop`, `ElementHandle::visit_descendants`). Procedure fixes: the `ElementHandle` API needs `SLINT_EMIT_DEBUG_INFO=1` at build time (set in `spikes/design-studio/.cargo/config.toml`); the tests compile the sketch again through `slint::slint!` with imports relative to the crate root, plus two small harness windows. The macro warns that no `#[edition]` is set; the language behaviour is the same as the `slint-build` compile.

- TST-55: 6 `CellState`, 6 `Mark`, 5 `Compat`, 6 `Health` values; each badge's accessible label equals its `StateWords` or `MarkWords` word, the words are unique per enum, and the 6 state glyph paths are distinct. Mark signs: 5 distinct of 6 (`changed` and `redacted` both use `~`; their words and glyphs differ).
- TST-56: 11 routes x 7 states x 3 sheet states = 231 trees, 28,557 label, description, value and id strings; none contains `fake-default`, `Bearer `, `sk-`, `ghp_`, `xoxb-`, `password=`, `secret=`. The fixtures hold reference names only (`AMS_FAKE_*`). Raw Config has 2 "redacted" labels.
- TST-54: on Instructions the only buttons beyond the shell and breadcrumb are "Copy redacted summary" and "Open source location"; `RawScreen` with `instruction-source: true` has one interactive element, "Open comparison". The test lists buttons at run time; Slint has no run-time list of a component's callbacks, so callbacks are not enumerated as such.

## Proof 9 - Standard widgets next to `Tokens`: done, decision pending

Settings, Plan and Skills renders in dark, light and high contrast. Sampled `CheckBox` fill: `#F5B203` (dark and high contrast) and `#8F5100` (light). The Windows accent on the reference host is `#FFB900` (`HKCU\Software\Microsoft\Windows\DWM\AccentColor`); the fluent style derives its accent from the system accent (`accentify` in `widgets/fluent/styling.slint`), and `Palette.accent-background` is an `out` property. `CheckBox` (measured), `Switch` and `ProgressIndicator` (their fluent sources read the same accent; not sampled) show the user's Windows accent, not `Tokens.accent` (`#5BC0F8` dark, `#0A5C9E` light), and they do not switch to the high-contrast set. The fluent `ComboBox` uses no accent colour. Setting the style palette from `.slint` is not possible in 1.19.1.

Options: accept the system accent on those widgets, or replace them with AMS components (three more components: check box, switch, progress bar). Recommendation: replace `CheckBox`, `Switch` and `ProgressIndicator`, keep the fluent `ComboBox`. Decision is open.


---

# Second pass (2026-12-16): GT-07 fixes and headless proofs

Everything above records the first pass: a real window, driven by key events and read through UI Automation (2026-12-15). The second pass moves the UI proofs onto the Slint testing backend so they run with `cargo test` and open no window, fixes the layout and accessibility findings that Slint 1.19.1 allows, and records a reason for each one it does not. Where a number below differs from the first pass, this section is the current one.

Toolchain and host as above, plus: `i-slint-backend-testing` 1.19.1 (feature `renderer-software`, now a regular dependency of the spike because the gallery host uses it), `i-slint-core` 1.19.1 (read the focused element), `pulldown-cmark` 0.13.6 (dev). Headless runs use the software renderer with the installed system fonts at scale factor 1.0 and a 1280 x 800 logical window unless stated. Layout numbers therefore depend on the installed fonts; the reference host has Segoe UI Variable and Cascadia Mono. Command for everything: `cargo test` in `spikes/design-studio/` (26 tests, 0 failed, about 12 s of test time after the build; the first build with the headless dependencies takes a few minutes). Transcripts: `evidence/headless-*.txt`.

## Summary of the second pass

| Item | Outcome | Key number |
|---|---|---|
| 1 Headless harness | pass | keyboard walk 22 of 22 steps, focus checks, sheet Tab trap, focus return, diff scroll and screenshots run without a window |
| 2 Layout defects of proof 2 | fixed | page scrolls (Overview, Compare, Plan); semantic diff list 372 px high at 1280 x 800 (was one row); error-panel buttons 44 px (were about 120 px) |
| 3 Accessibility findings | 2 fixed, 1 partly fixed, 1 deferred | focus returns to the invoker in 12 of 12 cases; page behind a sheet reports disabled (0 enabled controls) but stays in the tree; landmark type deferred; text-size tokens scale |
| 4 Text spacing (proof 7.4) and scroll sync | 7.4 fail, sync pass | WCAG spacing causes new overlaps on all 9 routes; side-by-side panes equal at every one of 12 notches |
| 5 Own check box, switch, progress bar | pass | role, label, value, keys; fill pixel equals `Tokens.accent` in dark, light and high contrast |
| 6 SPK-1 and SPK-9 Slint items | pass | see `docs/spikes/spk-01-slint-foundation/headless.md` and `docs/spikes/spk-09-secrets-logging/slint-a11y.md` |
| 7 Gallery re-render | done | 61 PNG in `shots/`, largest 211 KB, rendered headless |

## Item 1 - The headless harness

Where it lives: `src/headless.rs` (platform setup, `open`, key helpers, `focused`, tree helpers), `src/gallery.rs` (the gallery configuration shared with the host binary), `tests/*.rs`. The host's `AMS_GALLERY_SHOT` hook was changed: the first-pass hook called `show()` on a winit window and waited 900 ms, so a window appeared for a moment. It now installs the testing backend with the software renderer before any window exists, so nothing is created, shown or focused; the render script runs the host with that variable 61 times in about 8 seconds.

How a proof is driven: `TestingBackend` with `renderer_name: "software"` (this makes `Window::take_snapshot` work and uses real font metrics instead of the mock font), `WindowEvent::KeyPressed` and `KeyReleased` through the window (Shift and Control sent as their own key events), `ElementHandle` for labels, roles, enabled, checked, expanded, values, geometry and `scroll`, and `WindowInner::focus_item` for the focused element. The focused element is reported the way a screen reader sees it: the nearest accessible element at or above the item that holds focus.

| Proof | Moved to headless | Test | Not moved, and why |
|---|---|---|---|
| 3 keyboard walk, 22 steps | yes, all 22 | `tests/keyboard_walk.rs` (4 tests) | none; step 12's popup state is read through `accessible_expanded`, which stays false while the combo box popup is open (same as the first pass: no expanded state reaches the tree) |
| 3 and 5 focus checks, Tab trap, wrap with Apply disabled, applying phase | yes | `keyboard_walk.rs` S14 to S18 | none |
| 5.2 focus on close | yes, extended to 12 invoker and closer combinations | `tests/a11y.rs` | none |
| 7.5 diff scroll, 5,000 lines | yes, as CPU cost | `tests/diff_scroll.rs` | GPU frame pacing and working set: a frame gap needs the real renderer and a window; the first-pass numbers (median 16.4 ms, p95 19.6 ms, 135 to 150 MB) stand for the real renderer |
| 2 and 7 screenshots | yes, at scale 1.0 | `scripts/render-gallery.ps1` | scale factors other than 1.0: on the testing backend of 1.19.1 the snapshot buffer is sized from the unscaled window and the software renderer panics (`buffer of size 1024000 with 1280 pixels per line is too small to handle a window of size 2560x1600`); layout, keys and the tree work at any scale, snapshots do not. The first-pass 200 percent crop is kept unchanged |
| 4 screen reader tree | partly | `tests/a11y.rs` reads roles, labels, enabled, expanded, live-region values from Slint's accessibility tree | UI Automation properties that AccessKit computes (LandmarkType, HeadingLevel, IsDialog, inherited LiveSetting) and Narrator or NVDA speech; those need a Windows UIA client on a real window |
| 6.3, 6.4 contrast theme and animation setting | no | | system settings (unchanged from the first pass) |
| 7.1 high DPI sharpness | no | | needs a real display at 150 and 200 percent |

The testing backend lists only the items inside the viewport, so an element scrolled out of view does not appear in a tree dump. Tests that read the whole page use a tall window (1,700 to 3,200 logical px); TST-56 does the same (it scans 31,807 strings over 231 trees, up from 28,557 because the sheets and controls carry more labels).

Keyboard walk result, step by step (all pass): S1 start on "Overview, heading". S2 the Tab cycle is 24 stops in the first-pass order, closed by the 25th press. S3 Skip moves focus to "Page content", the next Tab reaches the heading and then Scan now. S4 Scan now becomes "Scanning" (disabled), the banner shows, Cancel is reached by Tab and restores the ready state. S5 card: Enter and Space toggle, Left collapses, Right expands, no tab stop inside a card. S6 Enter on Coverage focuses "Coverage, heading". S7 Tab enters the grid at one cell, the next Tab leaves, Shift+Tab returns to the same cell. S8 Right, Down, End, Home, Ctrl+End, Ctrl+Home and Up at the top behave as specified. S9 Enter on a cell opens Compare, heading focused. S10 Left and Right on the segmented control move focus with the choice; a disabled action is not a tab stop and is exposed as disabled with its reason as text. S11 Settings mode Right, then Review plan opens Plan. S12 Space toggles the target check box, Down changes the combo box value (Merge supported fields to Skip). S13 the sheet opens with focus on Cancel. S14 Tab and Shift+Tab stay inside the sheet, with and without Apply. S15 Apply enables after both acknowledgements. S16 Escape closes and focus returns to "Continue to final review". S17 Apply starts the applying phase, Escape does nothing, Close is disabled, Tab and Shift+Tab stay on the sheet region. S18 restore sheet cycles Cancel and Restore snapshot, Escape returns focus to "Review restore". S19 arrows move focus item to item. S20 Tab and Shift+Tab leave the Raw Config editor. S21 Install is disabled until the telemetry switch is turned on. S22 the only page actions on Instructions are Copy redacted summary and Open source location.

Two defects the headless run exposed and that are fixed: the apply sheet kept its acknowledgements from the previous opening (a reopened review started with Apply enabled), now reset on every opening; and the raw diff pane has no tab stop, so a keyboard user cannot scroll it (recorded as a finding in the review table, not fixed here).

## Item 2 - Layout defects of proof 2

| Defect | Fix | Evidence |
|---|---|---|
| Page content taller than the window, no scroll | the page body sits in a `ScrollView`; nested lists and the grid have minimum heights so they are never squeezed | `tests/layout.rs`: Overview, Compare and Plan content ends below the 800 px window; scrolling moves the heading (Compare 104 to -334 px) and brings the last element inside (bottom 776); Tab to an element below the fold scrolls it into view (y 732 to 776) |
| Diff list squeezed to one row | `DiffView` has a minimum height (button row plus six semantic rows); semantic list 5 rows minimum, raw panes 10 rows minimum | semantic list 372 px high at 1280 x 800 on Compare and Plan, 602 px in a tall window with 6 rows laid out; raw side-by-side shows all 14 sample lines |
| Error-panel buttons about 120 px high | button `max-height` equals `Tokens.button-h`; the panel is content-sized | Retry check, Open diagnostics, Copy issue report, Cancel are 44.0 px on three routes; panel 245 px high |
| Plan route-map box text ran past its box (extra) | the target name is laid out inside the 140 px box and wraps | `shots/dark-plan-ready.png` |

## Item 3 - Accessibility findings

| Finding | Outcome | Reason and evidence |
|---|---|---|
| No landmarks (`LandmarkType` 0) | deferred | Slint 1.19.1 maps `banner`, `navigation`, `main`, `region` to the AccessKit roles Banner, Navigation, Main, Region (`i-slint-backend-winit` 1.19.1, `accesskit.rs`) and the headless tree has all five landmark elements with those roles and labels (`headless-a11y-landmarks.txt`). The Windows side is the gap: `accesskit_windows` 0.35.3 maps those roles to the UIA Group control type and contains no landmark-type code, so UIA clients see a named group. Nothing in the `.slint` API changes that. Upstream issue to follow, as before: 15291. Fallback in place: named groups plus the Skip link and the heading focus on each route change |
| Page behind a sheet stays in the tree and enabled | partly fixed | Slint 1.19.1 builds each accessibility node from the element's own properties only: `disabled` from `accessible-enabled`, `hidden` from the element's own visibility, no modal or inert flag, and no `Dialog` role. So the subtree cannot be hidden without also hiding it on screen. Fix applied: every interactive part of the page (buttons, navigation items, breadcrumb crumbs, grid cells, segmented options, cards, list rows, check boxes, switches, combo boxes, line and text inputs) reports itself disabled and is not a focus stop while a sheet is open. Test over four sheets (apply, restore, confirm, about): 0 controls outside the sheet report enabled; 19 to 28 stay in the tree as disabled. A screen reader's review cursor can still read them as unavailable |
| Focus does not return to the invoker | fixed | the invoking control writes a key in `Nav.invoker`; on close it takes focus again; if no invoker took it, a 60 ms fallback timer focuses the main region. 6 invokers x (Escape, Cancel) = 12 of 12 return to the invoking button; a sheet open from the start returns to "Page content" |
| Text size 2.25 clips (`row-h`, `cell-h`, `button-h` fixed) | fixed for the three tokens; wider reflow partly done | scaling tokens added: `Tokens.k` = max(1, text-scale) multiplies `row-h` (40 to 90 px at 2.25), `cell-h` (48 to 108), `button-h` (44 to 99), and new `chip-h`, `badge-h`, `crumb-h`, `banner-h`, `gallery-h`, `diff-row-h`, `card-h`, `sem-row-h`, `check-size`, `nav-w`; measured: grid cell 108.0 px and button 99.0 px at 2.25. The narrow layout (navigation on top, coverage as a list) now starts at 720 px x k. Result with a box-collision check (see item 4): at 2.25, Overview, Coverage and Settings have no new overlaps and nothing wider than the window; on the other six routes 108 new collisions or over-wide boxes remain, at 1.5 on those six 100 (mostly the Compare page content being wider than the window, the banner crumb row and the skills and activity list rows). Status: partial |

## Item 4 - Text spacing (proof 7.4) and scroll sync

Spacing tokens added: `Tokens.letter` (letter spacing, 0 px by default), `Tokens.line-factor` (line height factor, 1.0) and `Tokens.space-scale` (multiplies the 4 px spacing scale, 1.0); every `Text` reads the first two. Slint 1.19.1 `Text` has `letter-spacing` and `line-height-factor` (the first pass said there was no line-height property; that was wrong) and no word-spacing property, so word spacing cannot be raised.

Proof 7.4, WCAG 1.4.12 values (letter 2.4 px, which is 0.12 of the largest text size; line height 1.5; spacing scale 2 as the paragraph spacing stand-in): outcome fail. Method: lay out nine routes in a tall window, compare the bounding boxes of the accessible elements, count pairs that overlap without one containing the other, and boxes that leave the window, each net of the same count at the design values. New collisions: Overview 10, Clients 7, Inventory 7, Coverage 14, Compare 9, Plan 8, Skills 15, Activity 12, Settings 4; Compare also has 37 boxes wider than the window (the page needs horizontal scroll). The renders show the causes: cell words elided to "Pres...", the coverage sub-line clipped, breadcrumb collapsed to "Ov", state tabs overlapping in the gallery bar (`shots/proof74-wcag-spacing-coverage.png`, `-overview.png`, `-compare.png`). Cause: fixed-width cells, chips and the banner row; the fix is a design change (wrapping cell text and a taller `cell-h` that follows `line-factor`, a two-row banner), not a token. Word spacing is not testable in 1.19.1.

Side-by-side scroll sync (proof 7.5, `tests/diff_scroll.rs`): Compare, Raw, side by side, 400 synthetic lines. The sample's 14 lines show as 14 rows in each pane. Wheel notches (120) on the left pane: the right pane's `content-y` equals the left's at all 12 notches (-120 to -1,440 px); scrolling the right pane up moves both (-840 and -840); after 200 more notches both stop at the same end position; 25 rows are laid out per pane for 400 lines. Pass. Row height is 32 px at 100 percent text (`row-h` minus 8 px), not the 24 px the first-pass text says.

5,000-line unified diff on the restore sheet (300 notches down, 150 up, 120 px each): content-y -36,000 after 300 down, -18,000 after 150 up; 7 rows laid out, tree 407 to 414 elements (virtualised). Cost per notch on the reference host's CPU: scroll plus layout plus tree read median 1.9 ms, p95 3.4 ms, max 7.8 ms; plus a full software render into a buffer median 17.5 ms, p95 27.8 ms, max 39 ms (runs vary by a few ms). This is CPU rendering cost, not the GPU frame gaps of the first pass.

## Item 5 - Own check box, switch and progress bar

`ui/controls.slint`: `AmsCheckBox`, `AmsSwitch`, `AmsProgress`, filled from `Tokens.accent`, with a focus ring, drawn tick and knob (state does not rest on colour), and the sheet-aware disabled state. They replace every stock `CheckBox`, `Switch` and `ProgressIndicator` in the sketch (Plan targets, Skills targets and telemetry, Settings, Raw, the sheet acknowledgements, the busy banner). Decision: replace the three, keep the fluent `ComboBox` (proof 9). Tests (`tests/controls.rs`, 3 tests, all pass):

| Control | Role and state | Keys and actions | Fill |
|---|---|---|---|
| `AmsCheckBox` | role Checkbox, label (or `name`), checkable, checked, enabled | Space and Enter toggle; the accessible default action toggles; a blocked target is exposed as disabled and ignores the default action | pixel inside the box equals (91,192,248) dark, (10,92,158) light, (255,255,0) high contrast; an unchecked box is not accent-filled |
| `AmsSwitch` | role Switch, checkable, checked | Space, Enter and the default action toggle | track pixel equals the same three accents when on |
| `AmsProgress` | role ProgressIndicator, label, minimum 0, maximum 1, value "0.45" when determinate, no value when indeterminate | n/a | fill pixel equals the same three accents |

The component count after this pass is 43 building blocks (40 plus these three) and 6 globals (`Probe`, a test probe that mirrors the scroll offset each raw pane really shows).

## Item 7 - Gallery re-render and per-screen review

Rendered headless (`scripts/render-gallery.ps1`, no window): 61 PNG at 1280 x 800 (scale 1.0), 211 KB at most. Every file replaces its first-pass image (the first-pass images were 1467 x 917 at 115 percent display scale). New files: `proof74-wcag-spacing-*.png`. Unchanged: `proof7-scale200-coverage-crop.png` (a real 200 percent capture from the first pass).

The review below is a proposal for owner review; the owner records the final Keep, Revise or Discuss per screen.

| Screen | Proposal | Reason |
|---|---|---|
| Overview | Keep | clear order: locations, scan, summary, cards; the page now scrolls to the surfaces |
| Clients | Revise | the owner chip "you" draws as a large circle; the layer cards carry empty space; the segmented client picker is fine |
| Inventory | Revise | the tree pane is too narrow: first-column labels collapse to "..." and the row text is cut; give the tree a wider minimum |
| Coverage | Keep | matrix, glyph plus word in every cell, legend; minor: "Intentional overr..." is elided and the legend sits far below the grid |
| Compare | Keep, with one Discuss | layout holds at 1280 x 800 now; the raw diff pane is now a tab stop and scrolls by keyboard (AMS-Q67, section "Raw diff keyboard scroll") |
| Plan | Keep | target list, route map and secret dependencies read well after the checkbox and route-map fixes |
| Skills | Revise | the Discover, Installed, Initialize control stretches across the page; the list cards cut the warning text |
| Activity | Keep | list plus detail, reason text for the disabled restore |
| Settings | Revise | controls stretch to the full panel width (Mode, Theme, Add a folder); keep them at their natural width |
| Raw Config | Keep | warning, redaction chip and editor are in the right order |
| Instructions | Keep | read-only badge first, only copy and open actions |
| Apply review sheet | Keep | risk first, targets listed, Cancel first with focus, Apply with its reason |
| Restore sheet, confirm sheet, About | Keep | same frame and focus behaviour; About carries the Slint attribution |
| Page states (loading, empty, error, busy, conflict, stale) | Keep | the error panel is content-sized with 44 px buttons |
| All screens | Revise (shared) | the breadcrumb shows "Overview" on Coverage, Skills, Activity and Settings (the crumb list covers only six routes); text spacing at the WCAG values fails (item 4) |

## GT-07 after the second pass

Still missing, in order of weight: (1) Narrator and NVDA transcripts (blocked: no screen reader, needs a VM); (2) the UIA landmark type, deferred with the reason in item 3 and dependent on upstream AccessKit work; (3) the page behind a sheet cannot be removed from the tree, only disabled (item 3); (4) proof 7.4 fails and text size 1.5 and 2.25 still collide on six routes; (5) high-DPI captures at scales other than 1.0 cannot be produced headless, the first-pass ones stand; (6) contrast-theme and animation-setting switching (system settings); (7) owner review of the table above and acceptance of the render set; (8) the raw diff keyboard scrolling decision; (9) the Windows UIA properties (heading level, dialog, inherited live setting) were not re-read in this pass.

## Raw diff keyboard scroll (AMS-Q67)

Date: 2026-12-16. Proof ids RK1 to RK7, headless on the Slint 1.19.1 testing backend (software renderer, mock time, no window, no operating-system input), Rust 1.100.1, `i-slint-backend-testing` 1.19.1. Command: `cargo test` in `spikes/design-studio/` (34 tests, 0 failed; the new file is `tests/raw_diff_keys.rs`, 7 tests). All timings are on the reference host (Windows 11 Pro 23H2 (build 22631) x64, 8-core AMD Ryzen 7 6800H laptop CPU, integrated AMD Radeon GPU, 24 GB RAM), display scale 1.0 in the headless buffer. Transcripts: `evidence/headless-rawkeys-*.txt` and `evidence/headless-walk-e-compare-raw-diff.txt`.

Outcome: **pass**. Decision: the raw diff on Compare and Plan is one tab stop (a `FocusScope` around both panes), not one per pane.

| Proof | What it checks | Outcome | Key number |
|---|---|---|---|
| RK1 | Up and Down move one line; Up at the top and Down at the end stay | pass | 32 px per press (row height at 100 percent); 400-line diff, side by side and unified |
| RK2 | Page Up and Page Down move one viewport | pass | 344 px per press at 1280 x 1000 (viewport of the list, pane minus its 28 px title strip) |
| RK3 | Home and End go to the first and last line | pass | End offset -12,456 px for 400 lines (12,800 px content), last line laid out; Home returns to 0 |
| RK4 | Side by side: both panes stay in sync | pass | left and right offsets equal (within 1.5 px) after every key; right pane reaches the same End offset |
| RK5 | Focus enters and leaves, no trap | pass | Tab enters from the layout radio and leaves to the next stop; Shift+Tab returns and leaves backwards; in 60 Tab and 60 Shift+Tab presses no two presses in a row stay on the pane; Escape and Space are not consumed; Semantic view has no stop |
| RK6 | Focus ring from the tokens, role and label | pass | ring pixel equals `Tokens.focus` and is gone after Tab: dark #FFD84D (2 px), light #003E9C (2 px), high contrast #00FFFF (3 px); role group box, label "Raw diff, 14 lines" for the sample and "Raw diff, N lines" from the model (400, 5,000) |
| RK7 | 5,000-line diff, cost per key press | pass | see below |

RK7, 550 key presses on a 5,000-line diff (200 Down, 100 Up, 100 Page Down, 50 Page Up, 50 Home and 50 End, side by side). "Layout" is the key event, the 600 ms mock-time settle, the layout of the visible rows and a read of the accessibility tree; "with render" adds a full software render into a buffer.

| Key | Presses | Layout median / p95 | With render median / p95 |
|---|---|---|---|
| Down | 200 | 2.14 / 3.28 ms | 13.51 / 18.36 ms |
| Up | 100 | 2.06 / 2.70 ms | 12.92 / 15.00 ms |
| Page Down | 100 | 3.99 / 4.44 ms | 14.74 / 16.12 ms |
| Page Up | 50 | 4.12 / 6.84 ms | 16.04 / 23.13 ms |
| Home and End | 100 | 4.08 / 4.97 ms | 15.31 / 19.10 ms |
| All | 550 | 2.76 / 4.59 ms | 14.51 / 18.74 ms |

The tree stays at 503 to 491 elements and 11 rows are laid out per pane, so the diff stays virtualised. After 200 Down the offset is -6,400 px, after 100 more Page Down it is -37,600 px, End is -159,656 px, all as computed. Numbers vary by about 20 percent between runs.

Changes made to the procedure and the sketch:
- `RawDiff` gets an `in property <bool> focusable` (off by default). `DiffView` (Compare and Plan) turns it on. The restore and apply sheets keep it off because their Tab cycle is asserted exactly (walk steps 14 and 18); a later step can decide whether the sheet's raw diff should be a stop too.
- One shared scroll offset drives both panes, so the keys cannot desynchronise them. The page size is the list's `visible-height`, reported by the first pane.
- The element tree holds only elements with an accessible role, so the ring is verified from snapshot pixels at the left edge of the scope's bounds, not by reading the ring element.
- The headless role name is "Groupbox" (Slint `groupbox`); the focus ring is drawn inside the bounds so the panel clip cannot cut it.
- Keyboard walk: step S23 added (23 steps); step S10 now records that the Semantic view has no raw diff stop. Walk tests: 5 (was 4).
- Screenshots: `shots/{dark,light,hc}-compare-ready.png` re-rendered (the default Compare view is the Semantic tab, so they are byte-identical to the earlier files); new `shots/{dark,light,hc}-compare-raw-focus.png` show the Raw view with the focus ring on the pane (about 214 to 219 KB each).

Recommendation AMS-Q67: **confirmed by proofs RK1 to RK7**: make the raw diff pane focusable with a focus scope, keys Up, Down, Page Up, Page Down, Home, End, one shared offset, no trap. Not covered: a screen reader reading the pane (Narrator and NVDA stay blocked, proof 4) and pointer focus on click.

## Text spacing and size fixes (AMS-Q65, AMS-Q66)

Decision: text spacing (AMS-Q65) is met by wrapping and growing. Table cells, chips and the banner wrap and grow with the line height, so the WCAG 1.4.12 values for letter spacing (0.12 em), line height (1.5) and paragraph spacing (2 em) cause no clipping, elision or overlap. Word spacing is a toolkit limit of Slint 1.19.1 (no word-spacing property on `Text`); it is documented and not tested. Decision: 2.25 is the largest supported text scale (AMS-Q66). At large text the banner is two rows, two-column pages become one column, list rows wrap and grow, the Coverage matrix reflows into its list, and the Compare page scrolls sideways instead of overflowing.

Changes (`spikes/design-studio/ui/`):

- `tokens.slint`: `kl` = max(1, `line-factor`), `kh` = `k` x `kl`. `row-h`, `cell-h`, `chip-h`, `badge-h`, `crumb-h`, `banner-h`, `diff-row-h`, `card-h` and `sem-row-h` use `kh`, so every height that holds text follows both text size and line height. `text-load` = `text-scale` x (1 + `letter` / 7 px), the width growth of text. `banner-two-rows` and `stack-columns` switch on at `text-load` >= 1.25 (`banner-two-rows-at`). `nav-w` = 216 px x max(`k`, `text-load`).
- `app.slint`: the banner is a vertical layout of content height. Row 1: skip link, glyph, breadcrumb (and, at one row, the last-change button and the two chips). From `banner-two-rows`: row 2 holds the last-change button and the two chips. Tab order is unchanged.
- `screens-a.slint`, `-b`, `-c`: Clients, Inventory, Skills and Activity use a `GridLayout` whose detail panel moves under the list when `stack-columns` is set. The Skills and Activity list rows take `min-height` of the old fixed height and a `preferred-height` from their content, and their text wraps (no `elide`). Coverage shows the list (`PlainTable`) instead of the matrix when `stack-columns` is set; the matrix stays at line height 1.5 alone.
- `grid.slint`: cell and header text wrap instead of eliding; the list rows size from `kh`.
- `diff.slint`: `MarkBadge` text wraps and the badge grows with it.
- `screens-b.slint`: `CompareScreen` is a `Rectangle` root whose minimum width comes from its content, so the page `ScrollView` scrolls it sideways when it is wider than the window.

Measurement (headless, testing backend with the software renderer, 1280 x 3200 logical window, `tests/text_spacing.rs`). A collision is a pair of accessible boxes that overlap partly (neither contains the other), counted only when it is absent at the design values. "Wide" is a box that leaves the 1280 px window; boxes inside the Compare page are excluded because that page scrolls sideways. Format: new collisions / wide boxes.

| Route | 7.4 WCAG before | 7.4 after | 7.2 at 1.5 before | after | 7.2 at 2.25 before | after |
|---|---|---|---|---|---|---|
| Overview | 10 / 1 | 0 / 0 | 2 / 0 | 0 / 0 | 0 / 0 | 0 / 0 |
| Clients | 7 / 7 | 0 / 0 | 7 / 13 | 0 / 0 | 10 / 13 | 0 / 0 |
| Inventory | 7 / 1 | 0 / 0 | 8 / 0 | 0 / 0 | 11 / 0 | 0 / 0 |
| Coverage | 14 / 1 | 0 / 0 | 2 / 0 | 0 / 0 | 0 / 0 | 0 / 0 |
| Compare | 9 / 37 | 0 / 0 (page scrolls) | 10 / 36 | 0 / 0 (page scrolls) | 12 / 36 | 0 / 0 (page scrolls) |
| Plan | 8 / 1 | 0 / 0 | 9 / 0 | 0 / 0 | 8 / 0 | 0 / 0 |
| Skills | 15 / 1 | 0 / 0 | 11 / 0 | 0 / 0 | 15 / 0 | 0 / 0 |
| Activity | 12 / 1 | 0 / 0 | 6 / 0 | 0 / 0 | 3 / 0 | 0 / 0 |
| Settings | 4 / 1 | 0 / 0 | 2 / 0 | 0 / 0 | 0 / 0 | 0 / 0 |
| Total | 137 | 0 | 106 | 0 | 108 | 0 |

(Before = the earlier run of the same test on the same routes. Total counts collisions plus wide boxes; the 1.5 and 2.25 totals are from the same run, Inventory and Skills carrying 4 and 3 collisions at the design values that were not counted as new.)

Checks added to the suite: `text_spacing_wcag_1_4_12` and `text_size_225_percent` now gate on 0 (they recorded a failure before); `line_height_alone_keeps_the_matrix` (line height 1.5 only: 0 new collisions, the matrix remains, a cell is 72 px = 48 x 1.5); `compare_scrolls_sideways_at_large_text` (at 2.25 Compare boxes lie beyond the window edge and a sideways scroll of the page moves them, x 12 to -105). The size-token test now measures a 57.6 px cell at 120 percent and checks that the matrix has reflowed at 225 percent.

Outcome: proof 7.4 pass for letter spacing, line height and paragraph spacing (word spacing not testable in Slint 1.19.1). Proof 7.2 pass at 1.5 and 2.25 on all nine routes. `cargo test`: 36 tests, all green, including the keyboard walks, focus, raw diff keyboard, enumeration, layout and contrast tests.

Shots (`shots/`, at most 380 KB each): the kept set re-rendered in dark, light and high contrast, plus `fix-wcag-spacing-<route>.png` (1280 x 1800, WCAG spacing) and `fix-textscale225-<route>.png` (1280 x 1300, text size 2.25) for all eleven routes, design-review bar off. They replace `proof7-textscale225-coverage.png` and the three `proof74-wcag-spacing-*.png` shots.

Recommendations: AMS-Q65 confirmed by proof 7.4 (headless, all nine routes, 0 new collisions); word spacing is a documented toolkit limit. AMS-Q66 confirmed by proof 7.2 at 1.5 and 2.25. Method note: boxes are accessible elements, so a clipped glyph inside an element is seen only through the shots, which were read for each affected route.


## ComboBox in high contrast

Date: 2026-12-16. Proof: `spikes/design-studio/tests/combobox_hc.rs` (1 test, passes; the suite is now 37 tests, all green). Run on the Slint testing backend with the software renderer (no window, no input), Slint 1.19.1, on the reference host. It renders the two screens that use a drop-down, Plan (conflict selector, `Conflict action for Kiro (IDE and CLI)`) and Inventory (`Client filter`), in the high-contrast token set (page `#000000`, text and `line-strong` `#FFFFFF`, focus `#00FFFF`, accent `#FFFF00`), closed, focused and with the list open. Pixels come from `take_snapshot`; roles and states from the accessibility tree.

Outcome: fail with the fluent `ComboBox`, fixed with an own `AmsCombo` (`ui/controls.slint`). Pass condition of the check: text at least 4.5:1, border and focus ring at least 3:1 against the high-contrast background, `expanded` true while the list is open, colours equal to the tokens.

| Measure | Fluent `ComboBox` (before) | `AmsCombo` (after) |
|---|---|---|
| closed text, Inventory | `#FEFEFE`, 19.01:1 | `#FEFEFE`, 20.82:1 (anti-aliased `#FFFFFF`) |
| closed text, Plan | not sampled | `#FFFFFF`, 21.00:1 |
| closed border (weakest of four edges) | `#242424`, 1.35:1 (fail, needs 3) | `#FFFFFF`, 21.00:1 |
| focus ring | none outside the box; the fluent focus border draws inside it in the style palette (outer stroke `#FFFFFF` in the dark scheme), not `Tokens.focus` | `#00FFFF`, 16.75:1, 3 px, outside a 2 px gap |
| open list background | `#2C2C2C` (fluent palette), 3 of 3 list checks failed (list edge `#232323`, 1.34:1; row text not distinguishable from the grey) | `#000000` (`Tokens.raised`) |
| open list edge | 1.34:1 | `#FFFFFF`, 21.00:1 |
| open list row text, weakest row | fail | `#000000` on `#FFFF00` (hot row), 19.56:1; other rows `#FFFFFF` on `#000000` |
| expanded after the accessible expand action | true | true |
| expanded after Space | false (stays false; second-pass finding confirmed) | true |
| after Down then Return | list stayed open (state true) | closed, value changed ("Skip" in Plan, "Copilot CLI" in Inventory) |
| Escape | collapsed, focus returns to the control | collapsed, focus returns to the control |
| colours from tokens | no: fixed fluent palette that follows the dark or light scheme and ignores `Tokens.high-contrast` | yes: only `Tokens.text`, `line-strong`, `raised`, `panel`, `accent`, `on-accent`, `focus` |

Windows accent: the fluent `ComboBox` uses no accent colour in its fill or border, so the accent was not the problem; the problem was the fixed grey palette. No pixel of the `AmsCombo` focus ring matches the accent `#FFB900` (checked in the test).

What `AmsCombo` does: 2 px `line-strong` border, `panel` fill, a drawn chevron, text from `Tokens.text`; the list opens in a `PopupWindow` under the control, with a `line-strong` edge, `raised` fill, the hot row in `accent` with `on-accent` text, a drawn tick and bold weight on the current row (state does not rest on colour). The focus ring stays while the list is open. `expanded` follows the focus of the list (focus moves into the list on open and leaves on close), as the fluent control did, but Space, Return, F4 and Alt+Down also open it. Closed, Up, Down, Home and End change the value directly (as a Windows combo does). In the list, Up, Down, Home and End move the hot row, Space and Return choose, Escape closes. Like the other own controls it reports disabled behind a modal sheet (`in-sheet` switch).

Limits: the Windows UI Automation mapping of `expanded` still cannot be read here (headless); the accessibility tree is the input Slint gives to AccessKit. Alt+Down and F4 are implemented and not covered by the test (Space and Return are). The list has no scroll, which holds for the five and six items used; a longer model needs a scroll view. Light and dark shots of the two screens were re-rendered too, and all 36 earlier tests pass unchanged.

Shots re-rendered: `hc-plan-ready.png`, `hc-inventory-ready.png`, `dark-` and `light-` of both. New: `hc-plan-conflict-focus.png`, `hc-plan-conflict-open.png`, `hc-inventory-client-focus.png`, `hc-inventory-client-open.png` (each below 400 KB).

Recommendation (replaces "keep the fluent `ComboBox`", proof 9 and Item 5): changed. Use `AmsCombo` for every drop-down; confirmed by this test for the high-contrast set. GT-07 evidence for drop-downs holds.
