# SPK-10 - Custom components and the accessibility limits they work within

Date: 2026-12-15. Sources: `spikes/design-studio/ui/*.slint`; the SPK-1 limits in `docs/spikes/spk-01-slint-foundation/accessibility.md` and `widget-inventory.md` (Slint 1.19.1: no grid, row, cell, heading, dialog, alert, status or link roles; `StandardTableView` has no cell focus and reads as flat text, upstream issues 14965 and 15291; popup tree work open, issue 15057; no high-contrast signal). Compiled with Slint 1.19.1 and run on the reference host on 2026-12-15; the State column of section 3 carries the proof outcomes (`results.md`).

## 1. The SPK-1 limits and the design's answer

| SPK-1 limit | Design answer |
|---|---|
| No grid, row, cell roles; `StandardTableView` has no cell focus | `CoverageGrid` is a `list` of `list-item` cells with `accessible-item-index` and `-item-count`, one roving tab stop, arrow-key movement, and full-sentence labels; `PlainTable` is the required plain alternative and the narrow layout |
| No heading role | `PageHeading` is focusable text labelled "<title>, heading"; focus moves to it on each route change; landmarks (banner, navigation, main, region) give the structure |
| No dialog or alert role | the sheet is a `region` with a label; alerts are `Callout`s with `accessible-live-region` (assertive once for a blocking error, polite otherwise) |
| No skip-link role | `Skip to content` is the first button in the banner and moves focus into `main` |
| Popup accessibility tree gaps (issue 15057) | blocking dialogs are in-window overlays (`SheetFrame`), not `PopupWindow`; the open question is whether a screen reader can still reach the page behind (proof 5) |
| No high-contrast signal | `Tokens.high-contrast` token set, driven by the host from the Windows flag |
| Tree role "not provided yet" | `TreeInventory` is a flattened list with depth, `accessible-expandable` and `-expanded` on each item, and the level in the label |
| Text editor has no highlighting or line numbers | Raw Config uses plain `TextEdit` (accepted by SPK-1); diffs are separate components |
| Live-region behaviour unobserved | all announcements are single text changes in a `Callout`, `Toast` or the status chip; proof 4 observes them |

## 2. Component inventory

Design estimate: 38 building blocks plus 12 screens plus the window. Counted after compile (proof 1): 40 component declarations besides the 11 screen components and the window (39 from the sketch plus `AboutSheet`, added for the About and update-check sketch) and 5 globals, in 13 `.slint` files under `spikes/design-studio/ui/`. No component was needed only to make the sketch compile.

### Foundation (`tokens.slint`, `parts.slint`, `state.slint`, `data.slint`)

| Component | Role in the design | Accessibility handling |
|---|---|---|
| `Tokens` (global) | all colour, type, space, radius, motion | n/a; contrast table in tokens.md |
| `Nav` (global) | route, open sheet, page state, mode, narrow flag, sheet phase | n/a |
| `Glyph`, `StateGlyph`, `LockGlyph` | drawn icons from `Path` commands | decorative; the word beside them is the accessible name |
| `StateBadge` | glyph plus word for the six coverage states | `accessible-role: text`, label is the word plus the detail |
| `Chip` | Read-only, Redacted, mode labels | text role with the visible text |
| `AmsButton`, `GuardedButton` | four kinds (primary, secondary, danger, quiet); a disabled button carries its reason | role button; `FocusScope` for Enter and Space; own 2 px focus ring outside the fill; `accessible-enabled`; default action; reason in the description |
| `PageHeading` | page title, route focus target | text role labelled ", heading"; focus ring |
| `Label`, `Mono`, `KV`, `Panel` | text roles, key/value line, tile | text role |
| `Callout` | info, warn, danger, ok banner | live region, polite by default, assertive when `assertive` is set (once) |
| `Skeleton` | loading placeholder | role none; the surrounding region announces "Scanning" |
| `Toast` | supplemental message | polite live region; never the only carrier of a result |
| `StateWords`, `MarkWords` (globals) | one place for the words, so label and visible text are the same string | testable: TST-55 reads them |

### Structure (`layers.slint`, `frames.slint`, app shell in `app.slint`)

| Component | Role in the design | Accessibility handling |
|---|---|---|
| `NavItem` | left navigation item | list item, selectable, selected, index and count; lit bar plus weight, not colour only |
| `Breadcrumb` | context trail | navigation landmark labelled "Breadcrumb"; each crumb a button |
| `SurfaceCard` | collapsible card per client surface (SCR-1) | list item with `accessible-expandable` and `-expanded`; one interactive target (the header), no nested interactive element; Enter and Space toggle, Right and Left expand and collapse |
| `LayerStack` | the layers of one client, nearest first, with a precedence arrow (SCR-2) | list of selectable items, Up and Down move, "Layer 2 of 3, ..." labels; the arrow is drawn with `Path` and the order is also in text |
| `TreeInventory` | inventory with bindings beneath (SCR-3) | flattened list; level in the label; Up, Down, Left, Right, Enter; expand action wired to the accessible expand action |
| `RouteMap` | cable drawing of a sync plan | role none; the same information is the target list next to it |
| `StateFrame`, `EmptyState`, `ErrorPanel` | the seven page states | see tokens/screens; error panel assertive once, empty state read as one block |

### Grid and tables (`grid.slint`)

| Component | Role in the design | Accessibility handling |
|---|---|---|
| `GridCell` | one cell or row header | list item; label "row, column, state, credential binding differs, detail"; only the active cell is in the Tab order (`focus-on-tab-navigation`); a focus ring inside the edge, 3 px |
| `CoverageGrid` | SCR-4 matrix | A11Y-1: Tab enters once and leaves once; arrows move; Home and End within a row; Ctrl+Home and Ctrl+End to the bounds; Enter and Space open the comparison; focused row is scrolled into view; legend of glyph and word |
| `PlainTable` | the plain table alternative and the stacked narrow layout | list of items whose label names every client and its state in order; no position meaning |

### Diff and preview (`diff.slint`)

| Component | Role in the design | Accessibility handling |
|---|---|---|
| `Segmented` | radio group for Semantic or Raw, layout, mode, theme | `radio-group` with `radio-button` children, checked state, Left and Right keys, roving tab stop |
| `MarkBadge` | mark glyph and word | text role |
| `DiffRow`, `RawPane`, `RawDiff` | raw rows, one pane, side by side or unified | each row a list item with sign, word, line number, note; padding rows labelled; `RawDiff` is one tab stop on Compare and Plan (`focusable`): group box role, label "Raw diff, N lines", Up and Down one line, Page Up and Page Down one viewport, Home and End first and last line, one shared offset for both panes, focus ring from `Tokens.focus`, other keys (Tab, Shift+Tab, Escape) pass through, so no trap (proofs RK1 to RK7); in the sheets it is not a stop |
| `SemanticTable`, `DiffView` | semantic rows, tab and layout controls | rows read as sentences; controls reachable by Tab |

### Sheets (`sheets.slint`)

| Component | Role in the design | Accessibility handling |
|---|---|---|
| `SheetFrame` | modal side sheet frame | `region` with a label; scrim blocks pointer; a `FocusScope` ancestor handles Escape and Tab wrap through `capture-key-pressed`; background removal from the tree is the open question (proof 5) |
| `ApplyReview` | final apply review | Cancel before Apply, initial focus on Cancel, acknowledgement checkboxes before both; phase-correct text; the live callout announces done or failed |
| `RestoreReview` | restore review | same frame; restore disabled with reason when a target changed |
| `ConfirmSheet` | link and removal confirmations | same frame |
| `AboutSheet` | version, update status and "Check for updates" (sketch, no request), `AboutSlint` attribution | same frame; status line is a polite live region; focus on Close, Tab wraps Close and Check for updates |

### Screens (`screens-a.slint`, `-b`, `-c`)

12 screens plus `BindingCard` (screen-private). Each screen declares `public function focus-heading()` and the shell calls it from the screen's `init`.

## 3. Mapping to A11Y-1 to A11Y-7

State words as in SPK-1: achievable, workaround, blocked, unknown. "Observed" means the proof ran on the reference host on 2026-12-15 (`results.md`).

| Criterion | Mechanism in the design | State | Proof |
|---|---|---|---|
| A11Y-1 skip, then navigation, page context, content | first button "Skip to content"; landmarks banner, navigation, main | skip link achievable, observed; landmarks blocked: UIA LandmarkType is 0 on every element | 3, 4 |
| A11Y-1 cards expand with Enter and Space, no nested targets | `SurfaceCard` | achievable, observed | 3 |
| A11Y-1 coverage grid keys | `CoverageGrid` | workaround observed for keys (roving stop, arrows, Home, End, Ctrl+Home, Ctrl+End); grid semantics blocked upstream; cells expose PositionInSet and SizeOfSet | 3, 4 |
| A11Y-1 plain table alternative | `PlainTable`, also auto at narrow width | workaround, observed at 640 and 320 px | 4, 7 |
| A11Y-1 no keyboard trap in the raw view | `TextEdit` default Tab behaviour; `FocusScope` on `RawDiff` | achievable, observed (Tab and Shift+Tab leave `TextEdit`); the raw diff pane is a tab stop and scrolls by keyboard (RK1 to RK7) | 3, RK |
| A11Y-2 visible focus indicator | `Tokens.focus` ring on every custom control; at least 7.55:1 | achievable, observed (ring pixels match the token; sharp at scale 2) | 6, 7 |
| A11Y-2 focus to the new page heading | `PageHeading.focus-heading()` from `init` | workaround, observed; no UIA heading level | 3, 4 |
| A11Y-2 close restores focus to invoker | `Nav.focus-return-tick`; exact invoker needs a host helper | workaround observed: focus returns to the main region, not the invoker | 5 |
| A11Y-2 error heading gets focus; announcements | `ErrorPanel` assertive; scan status polite | live settings observed in UIA (polite 1, assertive 2, inherited by every descendant of the panel); announcements not heard (screen reader blocked) | 4 |
| A11Y-3 icon, word, accessible name | `StateGlyph` plus `StateWords`; raw rows signs and words | achievable, observed (TST-55) | 2, 8 |
| A11Y-4 redaction | strings redacted before the view model; Raw reveal is the one switch | achievable, observed (TST-56) | 8 |
| A11Y-5 contrast and targets | tokens.md; 32 px rows, 44 px buttons (36 px compact exception) | achievable, observed (129 pairs pass) | 6 |
| A11Y-6 plain language beside client terms | copy in the sketches; no screen implies instruction equivalence | design | review |
| A11Y-7 high contrast | `Tokens.high-contrast` and host detection | workaround built (host reads `SPI_GETHIGHCONTRAST`); theme switch not observed; standard widgets ignore the set | 6, 9 |
| A11Y-7 200 and 400 percent, text spacing | `text-scale`, 320 px minimum width, stacked layouts | pass for letter spacing, line height, paragraph spacing and text size up to 2.25 (headless proof 7.2 and 7.4); word spacing is a Slint 1.19.1 limit, banner clips at 320 px; text spacing untested (no spacing tokens) | 7 |

## 4. Tests the design makes expressible (AMS-Q16, TST-54 to TST-56)

- TST-54 (instruction routes expose no mutation): `InstructionScreen` declares exactly `copy-summary` and `open-location`. Built as `tests/enumeration.rs`: Slint has no run-time list of callbacks, so the test lists every button on the Instructions route and asserts that, beyond the shell and breadcrumb, only "Copy redacted summary" and "Open source location" exist (pass).
- TST-55 (state has icon, word, accessible name): iterate `CellState` and `Mark` values, read the `accessible-label` of a `StateBadge` or `MarkBadge` and assert it is non-empty and equals `StateWords` or `MarkWords`; assert the glyph path differs per state.
- TST-56 (no secret in any accessible string): load every sample view model, walk all items with `i-slint-backend-testing` 1.19.1 and scan `accessible-label`, `-description`, `-value` and `accessible-id` for the planted fake token values (all fake, from the fixtures).
- Contrast test from tokens.md section 2: built as `tests/contrast.rs` (pass, 129 pairs).
- TST-55 and TST-56 are built in `tests/enumeration.rs` (pass). The grid key test below was run as a UI Automation walk (proof 3), not as a unit test.
- Grid key test: send arrow, Home, End, Ctrl+Home, Ctrl+End events at a `CoverageGrid` and assert the focused item index.

## 5. Std widgets still used

`LineEdit`, `ComboBox`, `CheckBox`, `Switch`, `TextEdit`, `ListView`, `ScrollView`, `ProgressIndicator` from `std-widgets.slint` with the `fluent` style. They are not re-skinned. Proof 9: `CheckBox`, `Switch` and `ProgressIndicator` use the Windows accent (amber on the reference host), not `Tokens.accent`, and ignore the high-contrast set; the fluent `ComboBox` has no accent. Replacing those three adds 3 components; decision open. `ComboBox` default action on a screen reader is an open upstream issue (15203, SPK-1).


## 5. Second-pass changes (2026-12-16)

- Own controls (`ui/controls.slint`): `AmsCheckBox`, `AmsSwitch`, `AmsProgress` replace the stock widgets; each reads `Tokens.accent`, has a role, label, checked state or value, a drawn focus ring, and reports disabled while a sheet is open (`in-sheet` switch for controls inside a sheet). Count: 43 building blocks and 6 globals (`Probe` mirrors the scroll offset of each raw pane for the tests).
- `AmsButton`: `max-height` equals the button token, `return-key` names a sheet invoker, `in-sheet` marks sheet buttons; page buttons report disabled while `Nav.modal`.
- `Nav`: `invoker` and `restored` carry the focus-return handshake; `AppWindow` has a 60 ms fallback timer that focuses the main region when no invoker took focus.
- `Tokens`: scaling tokens (`k`, `chip-h`, `badge-h`, `crumb-h`, `banner-h`, `gallery-h`, `diff-row-h`, `card-h`, `sem-row-h`, `check-size`, `nav-w`) and spacing tokens (`letter`, `line-factor`, `space-scale`).
- Page body in a `ScrollView`; nested lists and the grid have minimum heights; the narrow layout starts at 720 px x text scale.
- `ApplyReview` resets its acknowledgements and the raw diff toggle on every opening.

## 6. Text spacing and size changes (AMS-Q65, AMS-Q66)

- Heights that hold text use `Tokens.kh` (text size x line factor); chips, badges, cells and list rows grow with the line height.
- Grid cells, headers, `MarkBadge` and the Skills and Activity list rows wrap instead of eliding. Skills and Activity rows size from their content with the old height as the minimum.
- Banner: one row at the design size; two rows from `Tokens.banner-two-rows` (row 2: last-change action and the two status chips).
- Page bodies of Clients, Inventory, Skills and Activity use a `GridLayout`; the detail panel moves under the list from `Tokens.stack-columns`.
- Coverage: the matrix is shown while `stack-columns` is off (text load below 1.25); otherwise the same data is the list.
- `CompareScreen` is a `Rectangle` root with the content's minimum width, so the page scrolls sideways when the content is wider than the window.
- Limit: Slint 1.19.1 has no word-spacing property, so WCAG word spacing cannot be applied or tested.
