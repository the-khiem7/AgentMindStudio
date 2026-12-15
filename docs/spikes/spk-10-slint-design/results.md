# SPK-10 - Proof results

Date: 2026-12-15. Procedures: `proofs.md`. Code: `spikes/design-studio/`. Evidence: `shots/` (PNG renders) and `evidence/` (keyboard-walk transcripts).

All results are on the reference host: Windows 11 Pro 23H2 (build 22631) x64, 8-core AMD Ryzen 7 6800H laptop CPU, integrated AMD Radeon GPU, 24 GB RAM, one 1920 x 1080 display at 115 percent scale (110 DPI; Slint reports `scale_factor` 1.1458334). Window size 1280 x 800 logical (1467 x 917 physical) unless stated.

Toolchain and crates: rustc and cargo 1.100.1, `stable-x86_64-pc-windows-msvc`, Visual Studio Build Tools 2022. `slint` and `slint-build` 1.19.1 (features `std`, `backend-winit`, `renderer-femtovg`, `renderer-software`, `accessibility`, `compat-1-2`; style `fluent`), `image` 0.25.10 (PNG only), dev: `i-slint-backend-testing` 1.19.1, `similar` 3.3.0 (feature `inline`), `uiautomation` 0.26.0. Versions are pinned in `Cargo.toml` and locked in `Cargo.lock`. A clean release build takes about 4 minutes; an incremental `.slint` change about 1.5 minutes.

## Summary

| Proof | Outcome | Key number |
|---|---|---|
| 1 Sketches compile | pass | 13 files compile after 11 kinds of fix (about 30 edits); no construct had to be dropped |
| 2 Render every screen and state | partial | 252 renders, all 1467 x 917; 54 kept in `shots/`; layout defects listed; design review pending |
| 3 Keyboard-only walk | pass after fixes | 22 of 22 steps pass on the final build; 5 failed on the first run and were fixed |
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
| 7.4 text spacing | blocked | `Tokens` has no letter, word or line spacing tokens to raise, and Slint `Text` has no line-height property; the test needs those tokens first |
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
