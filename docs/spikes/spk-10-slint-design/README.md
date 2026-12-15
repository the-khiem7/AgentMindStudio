# SPK-10 - Native Slint design exploration: direction, diff and preview, apply review

Date: 2026-12-15. Answers AMS-Q15 (visual design and exploration method), AMS-Q24 (diff engine and renderer) and supplies the evidence for the open design gate GT-07. Inputs: the pack introduction and use guide (flows FLOW-1 to FLOW-17, screens SCR-1 to SCR-12, accessibility criteria A11Y-1 to A11Y-7), `docs/spikes/spk-01-slint-foundation/` (widget inventory, accessibility limits, theming) and `fixtures/clients/` (the data the screens show).

Status: proofs run on 2026-12-15 on the reference host (Slint 1.19.1, rustc 1.100.1) and re-run headless on 2026-12-16 (`results.md`, section "Second pass"). The Slint sources in `spikes/design-studio/` compile, every screen and state renders in dark, light and high contrast, the keyboard walk passes headless (22 of 22), the layout defects of proof 2 are fixed, the three own controls replace the stock ones, and focus returns to the invoker. Open: no UIA landmark type (deferred, Slint 1.19.1 and AccessKit), the page behind a sheet is disabled but not removed from the tree, WCAG text spacing fails, Narrator and NVDA are blocked. GT-07 does not hold yet (section 2).

Decision: the design direction is C, Patchbay, because it gives the coverage matrix (the primary screen) and the safety routine (plan, interlock, snapshot, apply, restore) one visual vocabulary, and it uses what Slint draws well. Ledger (A) and Strata (B) stay below as the compared options; parts of both are reused inside Patchbay.

Files in this spike

| File | What it holds |
|---|---|
| `README.md` | This file: three directions, the pick, answers, confidence, gate evidence, sources |
| `tokens.md` | Design tokens (colour in dark, light and high contrast, type, spacing, radius, motion) with computed contrast tables |
| `screens.md` | App shell, navigation, every screen and every state, screen list mapped to flows, fixture data used |
| `diff-and-preview.md` | Diff and preview in detail, apply review placement, rollback reach, diff engine (AMS-Q24) |
| `components.md` | Custom components, how each meets the SPK-1 accessibility limits, test hooks |
| `proofs.md` | Proof procedures (renders, keyboard walk, screen reader, high DPI), known sketch risks, GT-07 status |
| `results.md` | Proof results: commands, outcomes, numbers, fixes made to the sketches |
| `shots/` | 58 PNG renders: every screen ready per colour set, the sheets, all Coverage states, proof 7 captures |
| `evidence/` | Keyboard-walk transcripts (proofs 3 and 5) |
| `spikes/design-studio/` (repository root) | Slint sources `ui/*.slint`, the gallery host, proof scripts and tests |

## 1. Three directions

The product is a control room: many AI clients each keep their own configuration files, the user needs to see them side by side, change one thing deliberately, and always be able to undo it. Three designs follow from three different readings of that.

### A. Ledger (the record book)

- Reading: the product's value is trust and audit, so everything is a ruled, numbered entry. Reversal is a counter-entry.
- Character: calm, typographic, paper-like in light mode, a dark ledger with amber ink in dark mode. Monospace columns, line numbers on everything, thin rules, almost no fills. Status is a stamp (a boxed word).
- Slint strengths used: `ListView` rows, text-heavy layout, very cheap to render, strong with the 24 px mono diff rows.
- Weakness: it makes the cross-client picture (the coverage matrix) look like a spreadsheet. The five-column comparison, the core promise, gets no visual idea of its own. Risk of looking like a log viewer.

### B. Strata (the layer cut)

- Reading: the hard part of client configuration is layers: managed, user, project, plugin, with precedence. Draw every client as a cross-section of horizontal bands, nearest layer on top.
- Character: earthy, quiet, deep tones in bands, a depth gauge on the left edge. A change is shown as a band that gains or loses a seam.
- Slint strengths used: nested `Rectangle` and `Path`, states and transitions for expand and shadow.
- Weakness: it explains one client well and says nothing about portability across clients. Sync and the apply review have no natural home in the metaphor.

### C. Patchbay (the signal room) - chosen

- Reading: a binding is a plug. Each client is a socket panel, each reusable asset (an MCP server, a skill) is a cable that is plugged into some sockets and not others. Coverage is the panel; a missing binding is an empty socket; a linked alias is two jacks on one cable; a sync plan is a route set up before power is applied.
- Character: instrument-panel hardware in a dim control room. Dark mode is the primary look: graphite panels (`#161C23` on a `#10151A` floor), crisp 1 px edges, one cold signal accent (`#5BC0F8`), state lamps (round, with a glyph inside and a word beside). Light mode is the same panel printed on cream paper (`#F3F0E8`), not an inverted dark theme. Corners are small (3 to 4 px), lamps are round, nothing floats or glows. Type: Segoe UI Variable for words, Cascadia Mono for paths, commands and diffs.
- The one idea that carries across the app: nothing moves until the route is set. The apply review is an interlock: Apply is inert until the loss and the targets are acknowledged, and the steps run in a visible order (check, snapshot, write, verify).
- Slint strengths used: `Path` for glyphs and for the cables that draw a sync route, `Rectangle` borders for sockets and lamps, property bindings so one `Tokens` global re-colours everything, `states` and `animate` for lamps, sheets and the read-only to standard switch, `FocusScope` with explicit key handling for the roving-focus grid, a global for the shell state.
- Weakness: a metaphor can slide into decoration. Rule applied here: the drawing only reinforces what the text already says (every glyph has a word, every cable has a target row beside it), and cables appear on one screen only (the plan), so the cost of the idea is bounded.

### Why C

1. It matches the user's actual task. The coverage matrix is the product's primary screen (P0) and a patch panel is a matrix that people already read at a glance: sockets across, assets down.
2. It gives the safety story a shape. Read-only first, plan, interlock, snapshot, apply, restore are steps of one routine, so the same visual vocabulary carries FLOW-6 and FLOW-16 without special cases.
3. It uses what Slint is good at (drawn glyphs, bindings, small animations, own focus handling) and avoids what it is weak at (rich text, native tables, generic web-like card dashboards).
4. State is carried by shape and word before colour: lamp glyph, word, then tint. That is the A11Y-3 rule built into the metaphor, and it still reads in forced colours.
5. It borrows the best of the other two without adopting their weakness: the mono, numbered, ruled rows of Ledger for diffs, and the layer stack of Strata for the single-client view (`LayerStack`).

Not chosen: A as the whole app (the matrix is the main screen and A gives it no identity); B as the whole app (it has no story for the cross-client flows, which are the product).

## 2. Answers

### AMS-Q15 - Visual design and exploration method (open design gate GT-07)

- Direction: C, Patchbay. Tokens in `tokens.md` and `spikes/design-studio/ui/tokens.slint`; all 12 screens and the seven page states in `screens.md`; the diff and apply review in `diff-and-preview.md`.
- Apply review placement (the pack puts this under AMS-Q15; the task text attaches it to AMS-Q24, so it is answered here and in `diff-and-preview.md`): a modal in-window side sheet over the comparison, 560 px wide, full window below 720 px, with an explicit focus trap, Cancel before Apply, initial focus on Cancel. Not a `PopupWindow`, not a separate window.
- Exploration method: hand-written Slint sketches in `spikes/design-studio/` with a gallery switcher (route x state x scheme), reviewed with `slint-viewer` (crate `slint-viewer` 1.19.1, crates.io, read 2026-12-15) for fast iteration and with a host binary for real behaviour. Review output is the 12 x 7 x 3 render set in `proofs.md`.
- Direction: decided (Patchbay), see the decision line at the top. Proof 1 shows it is expressible in Slint 1.19.1 without dropping a construct; proof 2 renders it in all three colour sets.
- Apply review as an in-window side sheet with a focus trap, Cancel first and initial focus on Cancel: confirmed by proofs 3, 5.2 and 5.3 (headless: Tab and Shift+Tab never leave the sheet, with Apply disabled and enabled; focus returns to the invoking button in 12 of 12 open and close combinations), with one limit that stays open. Slint 1.19.1 cannot remove the page behind from the accessibility tree (nodes carry only their own disabled and hidden flags; no modal flag, no Dialog role), so the page controls report themselves disabled instead (0 enabled controls behind four sheets, proof 5.1). Gap: whether a screen reader skips disabled controls, which needs Narrator or NVDA.
- Exploration method: changed. Hand-written Slint sources plus a gallery host with environment switches; renders, keyboard walks, focus checks and scroll measurements run headless as `cargo test` on the Slint testing backend with the software renderer, so no window opens and no operating-system input is sent. `slint-viewer` was not needed; the `build.rs` loop took about 1.5 minutes per change in the first pass and a few seconds for the opt-level 1 debug build in the second. The render set is 11 routes x 7 states x 3 colour sets plus 7 sheet views per set (252 images, `scripts/render-gallery.ps1 -All`); `shots/` keeps 61.
- Tokens and contrast: confirmed by proofs 6.1 and 6.2 (129 pairs pass, tightest 3.02; rendered pixels equal the token hex values).
- Confidence: medium-high for the direction and structure; medium for accessibility until landmarks, the page behind the sheet and text scaling are solved.

### AMS-Q24 - Diff engine and renderer

- Engine split: semantic diff is AMS's own differ over the normalized MCP and skill models (it must speak in fields, not lines). Raw diff uses the `similar` crate, 3.3.0, licence Apache-2.0 (crates.io API, read 2026-12-15), with its documented line diff (`TextDiff::from_lines`, change tags insert, delete, equal, and a "missing newline" flag; docs.rs similar 3.3.0, read 2026-12-15). Word-level spans inside a changed line come from its inline-change support; docs.rs text read did not list the feature flag, so confirm in proof 7 that the needed API is enabled by a feature.
- Compared: `similar` 3.3.0 (Apache-2.0; Myers default, patience available, unified diff and 3-way merge helpers); `imara-diff` 0.2.0 (Apache-2.0; Myers and Histogram, faster on large inputs, token-interned, hunk iterator and a unified-diff printer, no word-level helper; docs.rs read 2026-12-15); `diffy` 0.5.2 (MIT OR Apache-2.0; Myers, create, parse and apply patches, 3-way merge with conflict markers; docs.rs read 2026-12-15). AMS diffs are small (config files, `SKILL.md` files), so diff speed is not a deciding factor. Word-level inline spans and a simple API are, which favours `similar`. `diffy` is the candidate if AMS ever needs to apply a stored patch for rollback preview, but AMS restores from byte-exact snapshots instead (AMS-Q29), so that need is not expected.
- Renderer: styled-line Slint model. Each line is a struct (mark, two line numbers, segments of text with an emphasis flag, a note). A `ListView` virtualises the rows. A row is a horizontal layout of one `Text` per segment, so a changed word gets its own background without rich text. No `StyledText` in diff rows (its documented subset has no per-word background, and the pack wants a sign and a word, not only colour). Side-by-side is two panes over the same model with hatched padding on the side that has no line, scroll positions bound together; unified is one pane. No syntax highlighting in MVP.
- Order of operations that makes the privacy rule hold (TST-56): parse, normalize, plan, diff, mark preserved comments, redact, build the view model, then Slint. Redaction happens before the diff text exists in the view model, so no Slint string, label or description can contain a secret.
- Raw diff with `similar` 3.3.0 and styled-line rows in a virtualised `ListView`: confirmed by proof 7.5. The inline-change API is behind the `inline` feature (`TextDiff::iter_inline_changes`, `iter_strings_lossy`). 5,000 lines scroll with a median frame gap of 16.4 ms and p95 19.6 ms; working set 135 to 150 MB.
- Side-by-side panes with bound scroll positions: confirmed by proof 7.5 (second pass): on Compare the two panes show the same offset at all 12 measured notches, scrolling either pane moves both, and 25 rows are laid out per pane for 400 lines.
- Own semantic differ and no highlighting for MVP: unconfirmed (no proof covers the differ itself).
- Confidence: medium-high for the raw renderer; medium for the semantic differ.

### GT-07 - evidence this spike supplies

| GT-07 condition (roadmap) | Evidence here | State |
|---|---|---|
| Accepted native Slint design for the flows | `screens.md`; sources compile (proof 1); 252 renders, 54 of them in `shots/` (proof 2) | layout defects fixed (second pass); 61 renders in `shots/`; owner review of the per-screen proposal in `results.md` pending |
| A11Y-1 to A11Y-7 achievable in the chosen Slint version | keyboard walk 22 of 22 after fixes (proof 3); UIA tree check (proof 4); sheets (proof 5); contrast (proof 6) | partly: landmark type deferred (AccessKit), page behind a sheet disabled but present, text size scaling partial, text spacing fails, Narrator and NVDA blocked |
| Redaction rule holds in the component API | TST-56: 231 trees, 28,557 strings, no value-like string; TST-54: Instructions offers copy and open only (proof 8) | holds |
| Component inventory confirmed | 40 building blocks and 5 globals after compile (estimate 38); see section 3 | holds; grows by 3 if proof 9 is decided as "replace" |
| Renderer decision record | owned by SPK-1; the render set ran on the default renderer selection of the winit backend | open (SPK-1) |

Proposed exit evidence for GT-07: the render set (done: `shots/`, PNG; WebP conversion is a later choice) with a Keep, Revise or Discuss review per screen (proposal written, owner review missing); the keyboard-walk log (done: `evidence/`, first-pass UIA transcripts and the headless transcripts); a Narrator and NVDA transcript for the coverage grid and the apply sheet (missing, blocked on the reference host); high-DPI captures at 100, 150 and 200 percent (done, simulated scales, first pass); the enumeration test output (done, proof 8); a fix or recorded deferral for landmarks, the page behind the sheet and text scaling (done: deferral, partial fix, fix; results.md items 3 and 4); the proof 9 widget decision (done: replace the three, built and tested). GT-07 does not hold yet: Narrator and NVDA, the owner review, and the text-spacing fail remain.

## 3. Findings

- The custom component count is higher than SPK-1's estimate. SPK-1 estimated about 12; the design estimate was 38 building blocks. After making the sketch compile the count is 40 component declarations besides the 11 screens and the window (39 from the sketch plus the new `AboutSheet`) and 5 globals (`Tokens`, `Nav`, `Sample`, `StateWords`, `MarkWords`). No component had to be added to make it compile. Replacing the standard check box, switch and progress bar (proof 9) added 3 (second pass: 43 building blocks, 6 globals). The three that carry the risk are unchanged: the coverage grid, the diff list and the sheet focus trap; the focus trap needed the most fixes (proofs 3 and 5).
- The Slint standard widgets keep the `fluent` look. Proof 9: `CheckBox`, `Switch` and `ProgressIndicator` take the user's Windows accent (amber `#F5B203` on the reference host, whose accent is `#FFB900`), not `Tokens.accent`, and ignore the high-contrast set; the fluent accent is derived from the system accent and cannot be set from `.slint`. Decision: replace those three with AMS components (`ui/controls.slint`, built and tested headless, fill equals `Tokens.accent` in all three colour sets), keep `ComboBox`.
- Accessibility structure (proof 4): Slint 1.19.1 exposes `banner`, `navigation`, `main` and `region` as named UIA groups without a landmark type; headings have no heading level (the word "heading" is in the name); live regions work (polite 1, assertive 2) but an assertive panel passes the setting to every descendant.
- Text size (proof 7.2): at 2.25 the fixed `row-h`, `cell-h` and `button-h` clipped text; they now scale (`Tokens.k`), and the narrow layout starts at 720 px x k. Overview, Coverage and Settings are clean at 2.25; six routes still collide (results.md item 3). Text spacing (proof 7.4): fail at the WCAG values; `letter-spacing` and `line-height-factor` exist in Slint 1.19.1, word spacing does not.
- `Window::scale_factor()` reads 1.0 right after `show()` and the real 1.1458334 after the first frames (proof 7.1).
- High contrast is a token set (`Tokens.high-contrast`), set by AMS code from the Windows flag, because Slint has no high-contrast signal (SPK-1 A11Y-7). The values in `tokens.slint` are defaults; the Rust side should overwrite the `hc` colours with system colours.
- `Palette.color-scheme` is read-write in Slint 1.19.1 (set it to force light or dark; palette.mdx, read 2026-12-15), so a Settings theme choice (follow system, light, dark) is a one-line binding, not a style rebuild.
- Of the constructs marked "Known sketch risks" in `proofs.md`, two failed to compile and were reshaped: `@children` inside `if` (now an always-present wrapper) and an array-valued ternary for `stroke-dash-array` (now one `Path` per dash style). `animation-tick()`, `AccessibleLiveness` as an expression value, `String.to-uppercase()`, global `public function`s and `changed` callbacks compiled unchanged.
- Newer docs (docs.slint.dev "latest") show a `KeyBinding` element and `@keys(...)` inside `FocusScope`. The sketch uses `key-pressed` only, which is documented in the same page and is the older, safer API for 1.19.1. Check whether `KeyBinding` exists in 1.19.1 before adopting it (it would shorten the grid).
- About and update check (design sketches, added in this run): the navigation column ends with "Check for updates" and "About AgentMindStudio" below a divider. Both open `AboutSheet` (`sheets.slint`), an in-window sheet with the version, an "Updates" panel with a status line (not checked, checking, up to date, newer version found; a polite live region) and a "Check for updates" button that only cycles the status, and the `AboutSlint` widget from `std-widgets` under "Built with", with the line "The Slint user interface toolkit is used under the Slint Royalty-free License 2.0." No network request is made; the update source and channel are not designed. Renders: `shots/<set>-sheet-about.png`.
- Not designed in this pass, to avoid inventing behaviour: FLOW-17 (profiles, post-MVP), the four removal commands as separate buttons beyond the confirmation sheet (FR-MCP-11), localization (AMS-Q27, English-only recommended elsewhere; strings are inline in the sketch and would be wrapped with `@tr` or moved to one file when Q27 closes), the "Use once" and "Update" sub-flows of the skills area beyond the detail pane and the error panel.

## 4. Sources (all read 2026-12-15)

| Tag | URL |
|---|---|
| D1 | https://docs.slint.dev/latest/docs/slint/reference/keyboard-input/focusscope/ (FocusScope, key-pressed, capture-key-pressed, focus-on-tab-navigation, KeyBinding) |
| D2 | https://docs.slint.dev/latest/docs/slint/reference/elements/path/ (Path: SVG commands string, stroke and dash properties, viewbox) |
| D3 | https://raw.githubusercontent.com/slint-ui/slint/v1.19.1/docs/astro/src/content/docs/reference/std-widgets/globals/palette.mdx (Palette properties, writable color-scheme) |
| D4 | https://raw.githubusercontent.com/slint-ui/slint/v1.19.1/docs/astro/src/content/docs/reference/common.mdx (accessible-* properties, `AccessibleLiveness`) |
| D5 | https://docs.rs/slint/1.19.1/slint/struct.Window.html (`Window::take_snapshot` listed) |
| C1 | https://crates.io/api/v1/crates/slint, /slint-viewer, /i-slint-backend-testing (1.19.1, 2026-11-24) |
| C2 | https://crates.io/api/v1/crates/similar (3.3.0, Apache-2.0), /imara-diff (0.2.0, Apache-2.0), /diffy (0.5.2, MIT OR Apache-2.0), /pulldown-cmark (0.13.6, MIT) |
| C3 | https://docs.rs/similar/3.3.0/similar/ |
| C4 | https://docs.rs/imara-diff/0.2.0/imara_diff/ |
| C5 | https://docs.rs/diffy/0.5.2/diffy/ |
| I1 | `docs/spikes/spk-01-slint-foundation/accessibility.md` and `widget-inventory.md` (SPK-1, read in this repository) |

Claims not backed by a source above are marked as design intent, "unknown" or "to verify".
