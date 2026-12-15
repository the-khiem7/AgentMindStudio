# SPK-9 (Slint part) - Accessibility support in Slint 1.19.1

Date: 2026-12-15. Answers AMS-Q17 for the Slint side only (secrets, redaction, diagnostics and logging parts of SPK-9, AMS-Q30 and AMS-Q50, are covered in the SPK-9 documents). Status: desk research plus a hands-on pass on 2026-12-15 (section 9): the UI Automation tree, focus order, live region and editor focus were observed in the running probe; Narrator, NVDA, high contrast and text-size checks were not run. All sources were read on 2026-12-15; tags below are listed in section 8.

## 1. How the bridge works

- Slint's winit backend contains an AccessKit adapter that mirrors the item tree into an AccessKit tree and sends incremental updates, rebuilding the whole tree when its structure changes [A1]. It is enabled by the `accessibility` crate feature, which is a default feature of `slint` 1.19.1 [A2].
- AccessKit's Windows adapter implements UI Automation, the current Windows accessibility API [A3]. Versions today: `accesskit` 0.25.2, `accesskit_windows` 0.35.3, `accesskit_winit` 0.34.3 [A4].
- AccessKit's own README states that adapters "don't yet support all types of UI elements or all of the properties in the schema" and that rich text and hypertext are not supported [A3].
- The renderer does not matter for accessibility: the tree is built from the item tree [A1].
- Qt backend: uses Qt's accessibility; not assessed here and not recommended (SPK-1).

## 2. What Slint 1.19.1 can express

Properties (all need `accessible-role` set first): `accessible-label`, `-description`, `-value`, `-value-minimum/-maximum/-step`, `-checkable`, `-checked`, `-enabled`, `-expandable`, `-expanded`, `-read-only`, `-placeholder-text`, `-item-selectable`, `-item-selected`, `-item-index`, `-item-count`, `-orientation`, `-id`, and `accessible-live-region` (`off`, `polite`, `assertive`) [A5][A6]. Actions: default, set-value, increment, decrement, expand, set-selection-offsets [A5].

Roles: none, button, checkbox, combobox, groupbox, image, list, slider, spinbox, tab, tab-list, tab-panel, text, table, tree ("Not provided yet"), progress-indicator, text-input, switch, list-item, radio-button, radio-group, window-title-bar, and landmarks banner, complementary, content-info, form, main, navigation, region, search [A6]. The Windows mapping in the adapter covers each of these onto AccessKit roles [A1].

Not available as roles: heading, dialog, alert, status, link, menu roles for Slint-drawn menus, grid, row, cell, column-header, row-header [A6][A1]. Upstream records the table gap as open issue 14965 (opened 2026-11-14; maintainers called the proposal "very sensible"; the AccessKit maintainer wrote that most roles and properties exist in AccessKit but "aren't currently exposed by the platform adapters") [A7], and a duplicate issue 15291, which reproduced on Windows that `StandardTableView` shows as a Table with loose Text nodes, no Row or Cell nodes, and nothing keyboard-focusable [A8]. Related open work: hide the rest of the window while a popup is open (issue 15057), let assistive technology scroll Flickable content (15056), default action on ComboBox (15203) [A9].

Release history relevant to AMS [A10]: 1.17.0 added `accessible-orientation`, `accessible-live-region` and the landmark roles; 1.18.0 exposed the content and selection of text inputs to assistive technology and added `window-title-bar`; 1.19.0 made accessibility actions ignore disabled widgets and fixed a leak while an accessibility client is active; 1.18.0 and 1.19.0 hide redundant inner elements of compound widgets and fix accessibility tree crashes.

## 3. Mapping to the pack criteria

State words: **achievable** (Slint 1.19.1 has the primitives), **workaround** (achievable with custom code and risk), **blocked** (needs upstream work or a different approach), **unknown** (needs a run).

| Criterion | Requirement | Slint 1.19.1 finding | State | Workaround / proof |
|---|---|---|---|---|
| A11Y-1 skip mechanism | skip to main content, then nav, page context, content | landmark roles exist (`navigation`, `main`, `banner`); no skip-link role; a Slint-drawn focusable "Skip to content" button first in focus order is possible | workaround | first focusable item that calls `FocusScope.focus()` on the main region; verify with NVDA landmarks list and Tab order |
| A11Y-1 cards expand with Enter/Space, no nested interactive targets | | `FocusScope` + `accessible-expandable`/`-expanded`, key handling in Slint | achievable | custom component; proof 3 |
| A11Y-1 coverage grid: Tab enters, arrows move among cells, Home/End, Ctrl+Home/End, Enter opens | | no grid, row, cell roles; `StandardTableView` has no cell focus [A8] | workaround for keyboard; **blocked** for grid semantics | custom grid with per-cell `FocusScope` and key handler; expose each cell as `accessible-role: list-item` inside a `list` with `-item-index`/`-item-count`, label "row name, column name, state"; and the required plain table alternative (a second view built from `StandardTableView` or a list) |
| A11Y-1 plain table alternative for screen readers | | `StandardTableView` reads as a flat list today [A8] | workaround | provide the alternative as a list of rows whose accessible label contains all cell values and column names in order |
| A11Y-1 no keyboard trap in raw view | | `TextEdit` handles Tab as focus change by default (to verify); `key-pressed` hook lets the app reject keys | unknown | proof 4 |
| A11Y-2 visible high-contrast focus indicator | | std widgets draw a focus ring per style; custom components must draw their own | workaround | design-system focus ring component using `has-focus`; contrast test in proof 6 |
| A11Y-2 route change moves focus to page heading | | no heading role; focus can be set programmatically on any `FocusScope` | workaround | page title as focusable text with `accessible-role: text` and label "<title>, heading"; flagged as an imperfect stand-in |
| A11Y-2 close dialog restores focus to invoker | | `PopupWindow` and `Dialog` exist; focus restore is the app's job; popup tree issues open [A9] | unknown | proof 5 |
| A11Y-2 error heading receives programmatic focus | | as above | workaround | |
| A11Y-2 polite announcement on scan completion; assertive once for blocking errors | | `accessible-live-region: polite/assertive` exists since 1.17.0 [A6][A10]; behaviour in UIA (LiveRegionChanged event via AccessKit) not observed | achievable, unverified | proof 2 with Narrator and NVDA; the assertive "once" rule is the app's duty (change the text once) |
| A11Y-3 icon + text + accessible name per state | | `Image`/`Path` icons plus `Text`; `accessible-label` on the cell | achievable | state-table check TST-55 reads `accessible-label` through the testing backend |
| A11Y-4 redacted values keep names, say "Redacted value" | | label is a plain string set by the app; value never reaches the item tree if the view model carries only redacted strings | achievable | TST-56 reads accessible labels, values, descriptions and `accessible-id` in the test backend; also scan `accessible-description` |
| A11Y-5 contrast, 32 px rows, 44 px primary targets | | layout in logical pixels; contrast set by style and own colours | achievable | contrast table computed from the design-system tokens (unit test), not from pixels |
| A11Y-6 plain-language labels | | content, not toolkit | n/a | |
| A11Y-7 high contrast and forced colours | | `Palette` has only a light/dark `color-scheme`; no high-contrast signal; no issue found upstream (search on 2026-12-15 found none) [A11] | **blocked** upstream; workaround: own detection | read the Windows high-contrast flag (`SystemParametersInfoW(SPI_GETHIGHCONTRAST)` and `WM_SETTINGCHANGE`/`WM_THEMECHANGED` through the `windows` crate or winit hooks) and the system colours (`GetSysColor`/UI settings), and feed a high-contrast token set into the AMS design-system global; Narrator and NVDA are unaffected; proof 6 |
| A11Y-7 200% and 400% scaling, text spacing | | logical pixels, scale factor from the OS; layouts with `min-width` constraints; text spacing needs layouts that grow | unknown | proof 7; use `preferred`/`min` sizes and wrapping text, no fixed heights for text rows |

Summary: the keyboard and live-region sub-items are achievable with Slint primitives plus custom components; the table or grid semantics and the high-contrast behaviour are not provided by Slint 1.19.1 and need either upstream movement or AMS-owned workarounds. The risk row in the roadmap ("Slint accessibility support is insufficient for grid navigation or live announcements") is therefore confirmed for grid navigation semantics and still open for live announcements until proof 2.

## 4. Test method (AMS-Q17)

| Layer | Tool | What it proves | Cost |
|---|---|---|---|
| Unit | `i-slint-backend-testing` 1.19.1 in `cargo test` (query elements by accessible label or id, read accessible properties without a window system) [A12] | TST-55, TST-56 style checks: every state has icon + text + accessible name, no secret in any accessible string | free; not the paid UI Testing add-on [A13] |
| Tree inspection | Accessibility Insights for Windows (Microsoft) and `inspect.exe` from the Windows SDK | actual UIA tree: roles, names, patterns, focus order | manual |
| Screen reader | Narrator (built in) and NVDA | announcement of live regions, table reading, focus changes | manual, per release (TST-59) |
| Keyboard | scripted key sequences against the running app (UI Automation `SendKeys` through a PowerShell test script, or the Slint testing backend `dispatch_event`) | TST-53 routes and focus return | script in `xtask` |
| High contrast and scaling | Windows contrast themes, display scale 200 and 400 percent, text spacing override | A11Y-5, A11Y-7 | manual checklist |

Recommendation (AMS-Q17): adopt the layered method above. Treat Slint accessibility as "usable with workarounds, grid semantics blocked upstream". Decide before GT-07 whether the matrix ships as a custom grid with list semantics plus the required plain-table alternative, or whether to wait for upstream issue 14965. Confidence: medium (primitives verified in source; behaviour in Narrator and NVDA not observed).

## 5. Probe plan (run on 2026-12-15; results in section 9)

Use `spikes/hello-window/` (it already carries `accessible-id` values, a live region and landmark roles).

1. Launch `hello-window` (release build, default features) and inspect it with the .NET `System.Windows.Automation` client (`scripts/uia-tree.ps1`) and a Rust UI Automation client (`uia-probe/`); Accessibility Insights was not installed (no system software was installed for this pass).
2. Live region: trigger a status text change; observe the UIA LiveRegionChanged event in Accessibility Insights events view; then listen with Narrator and with NVDA; record whether polite and assertive differ.
3. Cards and focus: add the custom expandable card from the design-system spike; check Enter/Space, `accessible-expanded`, and absence of nested interactive elements in the tree.
4. Raw editor: verify Tab leaves `TextEdit` (no trap) and that text, caret and selection reach Narrator (1.18.0 feature).
5. Dialog and popup: open a `Dialog` and a `PopupWindow`; verify the tree contains it, the rest of the window is still reachable (issue 15057), and that closing returns focus to the invoker.
6. High contrast: switch the Windows contrast theme on; confirm what Slint does (nothing is expected); implement the detection and token swap; check contrast of text and focus ring against the system colours.
7. Scaling: 200 percent and 400 percent scale, plus Windows text size 225 percent and the text spacing bookmarklet equivalent (increase line, letter, word spacing in the design-system tokens); verify no clipped or overlapping text.
8. Table probe: record the UIA tree of the `StandardTableView` tab to confirm issues 14965 and 15291 on 1.19.1; then build the custom grid with list semantics and record how NVDA reads a cell and whether table commands work (they are expected not to).
9. Disabled actions: verify that a screen reader's default action on a disabled button does nothing (1.19.0 change).

Pass condition for GT-07 input: every row of section 3 has state "achievable" with an observed result, or "workaround" with a built and observed workaround, or a recorded owner decision to defer; A11Y-7 workaround demonstrated; plain-table alternative demonstrated.

## 6. Risks and options for the owner

| Risk | Impact | Option |
|---|---|---|
| Grid semantics missing in Slint and AccessKit adapters | matrix cannot be announced as a table | custom grid with list semantics plus plain-table alternative; follow issue 14965; budget a contribution upstream (AccessKit maintainer indicated willingness) |
| No high-contrast signal | A11Y-7 fails by default | own detection and token set; accept extra design-system work |
| No heading or dialog or alert roles | page structure weaker for screen reader users | landmarks plus labelled text; live regions for alerts; revisit when roles arrive |
| Popup tree issues | modal dialogs may leave the background reachable | prefer in-window overlay panels over `PopupWindow` for blocking dialogs until issue 15057 lands; verify |
| Slint upgrade changes tree | regression | keep the accessibility unit tests in the check command; re-run manual pass per Slint minor release |

## 7. Still needing a hands-on proof

Everything in section 5. In particular: live region behaviour in Narrator and NVDA, focus restore, no keyboard trap in `TextEdit`, high-contrast workaround, and the UIA tree of the table.

## 8. Sources (read 2026-12-15)

| Tag | URL |
|---|---|
| A1 | https://raw.githubusercontent.com/slint-ui/slint/v1.19.1/internal/backends/winit/accesskit.rs |
| A2 | https://docs.rs/crate/slint/1.19.1/features |
| A3 | https://raw.githubusercontent.com/AccessKit/accesskit/main/README.md |
| A4 | https://crates.io/api/v1/crates/accesskit, /accesskit_windows, /accesskit_winit |
| A5 | https://raw.githubusercontent.com/slint-ui/slint/v1.19.1/docs/astro/src/content/docs/reference/common.mdx (sections "Accessibility Properties", "Accessibility Callbacks") |
| A6 | https://raw.githubusercontent.com/slint-ui/slint/v1.19.1/internal/common/enums.rs (`AccessibleRole`, `AccessibleLiveness`) |
| A7 | https://github.com/slint-ui/slint/issues/14965 |
| A8 | https://github.com/slint-ui/slint/issues/15291 |
| A9 | https://github.com/slint-ui/slint/issues/15057, /15056, /15203 |
| A10 | https://raw.githubusercontent.com/slint-ui/slint/v1.19.1/CHANGELOG.md |
| A11 | https://api.github.com/search/issues?q=repo:slint-ui/slint+high+contrast (and "forced colors"); no relevant issue found |
| A12 | https://crates.io/api/v1/crates/i-slint-backend-testing and CHANGELOG 1.19.0 |
| A13 | https://raw.githubusercontent.com/slint-ui/slint/v1.19.1/docs/astro/src/content/docs/guide/development/ui-testing.mdx |

Claims not backed by a source are marked "unknown", "to verify" or "expected" in the text. The `SystemParametersInfoW(SPI_GETHIGHCONTRAST)` approach is the standard Win32 call and is named from general knowledge; confirm it on Microsoft Learn when the workaround is built.

## 9. Results of the hands-on pass (2026-12-15)

Host and versions: the reference host (Windows 11 Pro 23H2, build 22631, one 1920x1080 display at 115 percent), Rust 1.100.1, Slint 1.19.1 with `accesskit` 0.25.2, `accesskit_windows` 0.35.3, `accesskit_winit` 0.34.3. Tools: `spikes/hello-window/scripts/uia-tree.ps1`, `uia-editor-tab.ps1` (PowerShell with `System.Windows.Automation`) and `spikes/hello-window/uia-probe/` (Rust, `windows` 0.101.0, `IUIAutomation`).

| Probe | Command | Outcome | Observed |
|---|---|---|---|
| A1 tree, roles, names, focus order | `scripts/uia-tree.ps1` | pass | Window (`WindowPattern`, `TransformPattern`) holds a Group (the `banner` HorizontalBox, empty name; the UIA landmark type was not queried) with Text "AMS hello window", Text with the scale line, Button "About" (id `probe-about`, `InvokePattern`). Then a Tab element (`SelectionPattern`) with four TabItem children (names Table, List, Editor, Markdown; `SelectionItemPattern`) and a Pane named after the selected tab. Below: Text with the status, Text "scheme: dark", Buttons "Change status", "Toggle theme", "Quit" with their `accessible-id` as AutomationId. Button names come from `text`. Tab order from window focus: About, TabItem "Table", Table (`probe-table`), Change status, Toggle theme, Quit, then back to About. The Table reports `IsKeyboardFocusable=False` but takes keyboard focus. Status and title texts are not focusable |
| A2 live region | `uia-probe <pid>` (invokes "Change status" twice) | partial | LiveSetting property of the status Text is 1 (Polite). Each text change raised a `LiveRegionChanged` event (event id 20024) whose sender name is the new text ("status update number 1", then "2"). The invoke call took about 2 s to return each time (includes the cross-process call). Not run: Narrator and NVDA announcements, assertive against polite |
| A3 cards, Enter and Space | none | not run | no expandable card in the probe |
| A4 raw editor | `scripts/uia-editor-tab.ps1` | pass | the `TextEdit` is an Edit element with `ValuePattern` and `TextPattern`; the value length stayed 18 after four Tab presses, focus moved to the next buttons (Copy, Open file dialog, Change status, Toggle theme): no keyboard trap and no tab character inserted |
| A5 dialog and popup | `scripts/capture.ps1 -ClickId probe-about` | partial | the About window is a separate top-level window named "About AMS hello window" with a Close button (`about-close`). Focus return to the invoker and reachability of the background window were not checked |
| A6 high contrast | none | blocked | needs the Windows contrast theme switched on (a system setting not changed here). Unblock: a throwaway Windows profile or VM |
| A7 scaling | `SLINT_SCALE_FACTOR=2` | partial | 200 percent emulation lays out without overlap in the visible region. 400 percent, Windows text size and text spacing overrides not run |
| A8 table tree | `scripts/uia-tree.ps1` | pass | `StandardTableView` gives a Table (id `probe-table`) with three Text header cells and a List (`SelectionPattern`) that holds nine Text cells in reading order; no Row, Cell, Header, `GridPattern` or `TablePattern` element. Confirms issues 14965 and 15291 on 1.19.1. The List tab gives a List with ListItem elements named "item 1", "item 2" (focusable) |
| A9 disabled actions | none | not run | no disabled control in the probe |

Other findings: a `StyledText` element (Markdown tab, id `probe-markdown`) has an empty Name and no text pattern, so its content is invisible to assistive technology unless an `accessible-label` is set; `accessible-id` needs an `accessible-role` on the same element; the `accessible-role: banner` element is exposed as a Group.

State changes against section 3: A11Y-2 live announcement moves from "achievable, unverified" to "achievable, event observed (screen reader output unverified)"; A11Y-1 no keyboard trap in the raw view is confirmed on the UIA side; the grid row is confirmed as "blocked for grid semantics" (A8).
