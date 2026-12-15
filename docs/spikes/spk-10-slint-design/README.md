# SPK-10 - Native Slint design exploration: direction, diff and preview, apply review

Date: 2026-12-15. Answers AMS-Q15 (visual design and exploration method), AMS-Q24 (diff engine and renderer) and supplies the evidence for the open design gate GT-07. Inputs: the pack introduction and use guide (flows FLOW-1 to FLOW-17, screens SCR-1 to SCR-12, accessibility criteria A11Y-1 to A11Y-7), `docs/spikes/spk-01-slint-foundation/` (widget inventory, accessibility limits, theming) and `fixtures/clients/` (the data the screens show).

Status: desk design. Nothing here has been compiled or rendered: the reference host had no Rust toolchain at research time and no MSVC Build Tools. The deliverable is a design plus Slint sources written by hand in `spikes/design-studio/` (not built). Every claim about how it will look or behave is a design intent until the proofs in `proofs.md` run. Recommend only; the product owner decides.

Files in this spike

| File | What it holds |
|---|---|
| `README.md` | This file: three directions, the pick, answers, confidence, gate evidence, sources |
| `tokens.md` | Design tokens (colour in dark, light and high contrast, type, spacing, radius, motion) with computed contrast tables |
| `screens.md` | App shell, navigation, every screen and every state, screen list mapped to flows, fixture data used |
| `diff-and-preview.md` | Diff and preview in detail, apply review placement, rollback reach, diff engine (AMS-Q24) |
| `components.md` | Custom components, how each meets the SPK-1 accessibility limits, test hooks |
| `proofs.md` | Proofs to run once a toolchain exists (renders, keyboard walk, screen reader, high DPI), known sketch risks |
| `spikes/design-studio/` (repository root) | Slint source sketches: `ui/*.slint`, a minimal Cargo project that would load them |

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

### C. Patchbay (the signal room) - recommended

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
- Recommendation: adopt direction C and the apply-review-as-side-sheet decision, subject to proof 1 (the sketches compile) and proofs 2 to 6.
- Confidence: medium. The direction and the screen structure are well grounded in the pack. Visual quality, contrast of drawn glyphs and the Slint syntax of about 2,400 lines of sketches are unproven until built (the sketches were written without a compiler; expect syntax corrections).

### AMS-Q24 - Diff engine and renderer

- Engine split: semantic diff is AMS's own differ over the normalized MCP and skill models (it must speak in fields, not lines). Raw diff uses the `similar` crate, 3.3.0, licence Apache-2.0 (crates.io API, read 2026-12-15), with its documented line diff (`TextDiff::from_lines`, change tags insert, delete, equal, and a "missing newline" flag; docs.rs similar 3.3.0, read 2026-12-15). Word-level spans inside a changed line come from its inline-change support; docs.rs text read did not list the feature flag, so confirm in proof 7 that the needed API is enabled by a feature.
- Compared: `similar` 3.3.0 (Apache-2.0; Myers default, patience available, unified diff and 3-way merge helpers); `imara-diff` 0.2.0 (Apache-2.0; Myers and Histogram, faster on large inputs, token-interned, hunk iterator and a unified-diff printer, no word-level helper; docs.rs read 2026-12-15); `diffy` 0.5.2 (MIT OR Apache-2.0; Myers, create, parse and apply patches, 3-way merge with conflict markers; docs.rs read 2026-12-15). AMS diffs are small (config files, `SKILL.md` files), so diff speed is not a deciding factor. Word-level inline spans and a simple API are, which favours `similar`. `diffy` is the candidate if AMS ever needs to apply a stored patch for rollback preview, but AMS restores from byte-exact snapshots instead (AMS-Q29), so that need is not expected.
- Renderer: styled-line Slint model. Each line is a struct (mark, two line numbers, segments of text with an emphasis flag, a note). A `ListView` virtualises the rows. A row is a horizontal layout of one `Text` per segment, so a changed word gets its own background without rich text. No `StyledText` in diff rows (its documented subset has no per-word background, and the pack wants a sign and a word, not only colour). Side-by-side is two panes over the same model with hatched padding on the side that has no line, scroll positions bound together; unified is one pane. No syntax highlighting in MVP.
- Order of operations that makes the privacy rule hold (TST-56): parse, normalize, plan, diff, mark preserved comments, redact, build the view model, then Slint. Redaction happens before the diff text exists in the view model, so no Slint string, label or description can contain a secret.
- Recommendation: own semantic differ plus `similar` for raw lines, styled-line rows, no highlighting for MVP.
- Confidence: medium. The structure is sound; the inline-span API and `ListView` performance on a few thousand lines are unproven (proof 7).

### GT-07 - evidence this spike supplies

| GT-07 condition (roadmap) | Evidence here | State |
|---|---|---|
| Accepted native Slint design for the flows | `screens.md` maps FLOW-1 to FLOW-16 to screens and states; sketches in `spikes/design-studio/` | desk design; needs proofs 1 and 2 and owner acceptance |
| A11Y-1 to A11Y-7 achievable in the chosen Slint version | `components.md` per-criterion table, built on SPK-1 `accessibility.md` | achievable or workaround on paper; needs proofs 3 to 6 |
| Redaction rule holds in the component API | view-model structs carry only redacted strings; no component has a reveal path except Raw Config's explicit switch; proof 8 enumerates callbacks and accessible strings (TST-54, TST-56) | designed; unproven |
| Component inventory confirmed | 38 custom building blocks listed in `components.md` against the 12 estimated in SPK-1 | count revised upward, see section 3 |
| Renderer decision record | owned by SPK-1; this spike adds the 12 x 7 x 3 render set to test it | open |

Proposed exit evidence for GT-07 (all of it new work, none of it done): the render set committed as WebP under `docs/spikes/spk-10-slint-design/renders/`, a keyboard-walk log, a Narrator and NVDA transcript for the coverage grid and the apply sheet, a high-DPI capture at 100, 150, 200 percent, the callback and accessible-string enumeration test output, and the owner's written acceptance of direction C.

## 3. Findings the owner should know

- The custom component count is higher than SPK-1's estimate. SPK-1 estimated about 12; this design needs 38 building blocks (list in `components.md`), because every screen state, the focus ring, the glyph set, the sheet frame, the segmented control and the diff rows are custom. Most are small (under 60 lines in the sketch). The three that carry the risk are unchanged: the coverage grid, the diff list, and the sheet focus trap.
- The Slint standard widgets (`CheckBox`, `Switch`, `ComboBox`, `LineEdit`, `TextEdit`, `ProgressIndicator`, `ListView`, `ScrollView`) keep the `fluent` look and read `Palette`, not `Tokens`. The accent colour of those widgets will not match `Tokens.accent` exactly. Options: accept, or wrap each in an AMS component later. Proof 9 looks at how bad it is.
- High contrast is a token set (`Tokens.high-contrast`), set by AMS code from the Windows flag, because Slint has no high-contrast signal (SPK-1 A11Y-7). The values in `tokens.slint` are defaults; the Rust side should overwrite the `hc` colours with system colours.
- `Palette.color-scheme` is read-write in Slint 1.19.1 (set it to force light or dark; palette.mdx, read 2026-12-15), so a Settings theme choice (follow system, light, dark) is a one-line binding, not a style rebuild.
- Several constructs in the sketches are used from memory of the Slint language and are marked in `proofs.md` "Known sketch risks": `animation-tick()`, `AccessibleLiveness` as an expression value, `@children` inside `if`, an array-valued ternary for `stroke-dash-array`, `String.to-uppercase()`, global `public function`s called from child components, `changed` callbacks on `FocusScope` ids. Each is small; proof 1 will find any that are wrong.
- Newer docs (docs.slint.dev "latest") show a `KeyBinding` element and `@keys(...)` inside `FocusScope`. The sketch uses `key-pressed` only, which is documented in the same page and is the older, safer API for 1.19.1. Check whether `KeyBinding` exists in 1.19.1 before adopting it (it would shorten the grid).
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
