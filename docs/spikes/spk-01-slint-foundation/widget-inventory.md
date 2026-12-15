# SPK-1 - Widget inventory against the AMS screens

Date: 2026-12-15. Slint 1.19.1, style `fluent`. Sources: see the table in `README.md` (tags S13 to S17, S27). Status: desk research; each "custom" verdict is a design judgement from the documented widget properties, to be confirmed by proofs 6 and 7 of `README.md`.

Legend: **std** = a standard widget or element is enough; **std+** = standard with a known gap that a small wrapper fills; **custom** = must be built by AMS.

## 1. Control inventory (AMS-Q16 list)

The control list is the one named in AMS-Q16, plus the controls the task names.

| Control | Slint 1.19.1 | Verdict | Note |
|---|---|---|---|
| Navigation (primary) | no navigation rail or sidebar widget; `TabWidget` is a tab strip; landmark roles `navigation`, `main`, `banner`, `search`, `region`, `complementary`, `contentinfo` exist | custom | list of buttons in a `VerticalLayout` with `accessible-role: navigation`; selection state and focus ring custom |
| Breadcrumb | none | custom | row of buttons; `accessible-role: navigation` with a label |
| Tree view | `AccessibleRole::Tree` exists but is documented "Not provided yet"; no tree widget | custom | flattened model with depth, expand/collapse, `accessible-expanded`; or avoid trees (see SCR-2, SCR-3) |
| List | `ListView` (virtualised custom rows), `StandardListView` (text only) | std / std+ | `ListView` with a custom row for icon + text + state |
| Table | `StandardTableView`: columns, sort callbacks, row selection | std+ for plain lists | no cell focus, no per-cell widget, no semantics (issues 14965, 15291) |
| Coverage matrix / grid | none | custom | per-cell focus, arrow keys, accessible label per cell; see `accessibility.md` |
| Tabs | `TabWidget` with `Tab`; roles `tab`, `tab-list`, `tab-panel` mapped | std | keyboard behaviour of Slint's tab widget to be checked in proof 6 |
| Split pane | none | custom | draggable divider with `TouchArea`, keyboard resize with arrow keys, `accessible-role: slider`-like value |
| Text editor (raw config) | `TextEdit`: multi-line, undo, redo, copy, cut, paste, read-only, selection offsets, `key-pressed` hook | std+ | no syntax highlight, no line numbers, no find; a plain editor is enough for the raw editor (SCR-12) if the owner accepts no highlighting |
| Read-only text / diff lines | `Text`, `StyledText`, `TextEdit` with `read-only` | std+ | diff needs one `Text` row per line with a text marker "+ Added"/"- Removed"/"~ Changed" (A11Y-3); virtualise through `ListView` |
| Markdown view | `StyledText` (subset of CommonMark) | std+ | no headings, tables, images, code blocks; transform in Rust first (README section 6) |
| Toggle group | none; `RadioGroup`, `Switch`, `CheckBox` exist | custom or std (radio) | segmented control for read-only/standard mode: `RadioGroup` is enough |
| Badge / status chip | none | custom | icon + text + accessible label; shape-based, not colour only (A11Y-3) |
| Alert / banner | none | custom | needs `accessible-live-region` (assertive for blocking errors, polite for scan completion) |
| Dialog | `Dialog` element and `PopupWindow` | std | focus return to invoker must be checked (A11Y-2); popup accessibility tree work is in progress upstream (issues 7209 closed, 15057 open) |
| Side sheet | none | custom | an overlay panel inside the window (not a separate window) |
| Tooltip | `Tooltip` element | std | hover only; keyboard access not assumed |
| Progress | `ProgressIndicator`, `Spinner` | std | |
| Collapsible / expander | none | custom | `accessible-expandable`/`accessible-expanded` exist |
| Toast | none | custom | in-app, `accessible-live-region: polite` |
| Radio group, checkbox, switch | `RadioGroup`, `CheckBox`, `Switch` | std | |
| Search box | `LineEdit` with `placeholder-text`; landmark `search` | std | |
| Context menu | `ContextMenuArea` | std | |
| Menu bar | `MenuBar` (native menus via muda on Windows by default) | std, not needed | AMS uses nav + page header |
| Clipboard | text inputs have `copy/cut/paste`; app-level button needs arboard | std+ | README section 7 |
| File and folder dialogs | none in Slint | helper crate | `rfd` 0.18.0 |
| About with attribution | `AboutSlint` | std | required for the Royalty-free option (a) |

## 2. AMS screens

| Screen | Controls needed | Verdict |
|---|---|---|
| SCR-1 Overview / scan health | cards per surface (expand with Enter/Space, A11Y-1), badges, "Scan now" button, progress, alert | cards, badges, alert custom; button and progress std |
| SCR-2 Clients and client detail | list of layers with precedence, key/value detail, badges, expand sections | `ListView` + custom row; collapsible custom; no tree needed if layers are a flat ordered list |
| SCR-3 Inventory | filter bar (search, combo, checkboxes), list or table, structured detail, redacted raw view | filter controls std; list `ListView` or `StandardTableView`; detail uses Text + custom collapsible; raw view `TextEdit` read-only |
| SCR-4 Coverage matrix | grid with row and column headers, per-cell state (icon + text + accessible name), arrow-key navigation, Home/End, Ctrl+Home/End, a plain table alternative (A11Y-1) | custom grid and custom plain-table alternative; highest risk screen |
| SCR-5 Comparison workspace | semantic diff panel, raw diff panel, conflict and alias panels, split view | split pane custom; diff rows custom over `ListView`; panels custom |
| SCR-6 Plan and apply review | list of steps and paths, field choices (radio, checkbox), warnings, confirm | std widgets + custom alert; exact paths in selectable `Text` |
| SCR-7 Skills catalog | search, result list, detail with Markdown preview, file list, install progress with streamed log | list std+, Markdown std+ (transform), streamed log custom `ListView` rows with live region |
| SCR-8 Operation error panel | four-part explanation, safe actions | alert custom; actions std buttons |
| SCR-9 Instruction comparison (read-only) | layered diagram or list, precedence text | custom components with no mutation callbacks (TST-54) |
| SCR-10 Activity / History | audit list, restore preview, restore execute | `ListView` + dialog |
| SCR-11 Settings | mode toggle, path list with add/remove, telemetry switch, diagnostics export | std widgets, `rfd` folder dialog |
| SCR-12 Raw Config editor | `TextEdit`, save through pipeline, diff before save | `TextEdit` std+; no highlighting |

## 3. What must be custom-built (summary)

Navigation, breadcrumb, split pane, coverage grid and its plain-table alternative, badge and status chip, alert banner, toast, collapsible, side sheet, diff row component, design-system module (colours, spacing, focus ring, density), and optionally a tree. Estimated count: about 12 components, of which the grid, the diff list and the split pane carry most of the risk. This is a count of listed controls, not an effort estimate.

## 4. Verdict on StandardTableView for AMS

Use only for lists where row selection and a header are enough (for example the plain-table alternative of the matrix, and the inventory list), and accept that a screen reader reads it as a flat list of text until upstream issue 14965 lands (open, no milestone on 2026-12-15, [S28]). Do not rely on it for A11Y-1 coverage grid navigation.
