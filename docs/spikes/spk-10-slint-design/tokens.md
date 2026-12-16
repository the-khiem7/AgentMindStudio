# SPK-10 - Design tokens (Patchbay)

Date: 2026-12-15. Source: `spikes/design-studio/ui/tokens.slint` (a Slint `global` named `Tokens`). Contrast ratios below were computed on 2026-12-15 with the WCAG 2.x relative-luminance formula (sRGB, ratio = (L1 + 0.05) / (L2 + 0.05)) over the exact hex values in the file. They are computed from token values; proof 6 (2026-12-15) re-computed all 129 pairs from the compiled `Tokens` global and found every token hex value unchanged in the rendered pixels, so the tables hold for solid areas (`results.md`). Thresholds: text 4.5:1 (AA), large text 3:1, non-text parts that identify a control or state 3:1 (A11Y-5, WCAG AA).

## 1. Rules

1. No component hard-codes a colour, a size, a duration or a font. Everything reads `Tokens`.
2. Colour never carries meaning alone (A11Y-3): every state has a glyph and a word; tints only support.
3. Three colour sets in one place: dark (primary look), light (paper, not an inversion), high contrast.
4. Dark or light follows the system through the style palette (`Palette.color-scheme`), which is also writable, so a Settings choice (system, light, dark) is a single assignment (palette.mdx, read 2026-12-15). High contrast is a separate boolean set by AMS code from the Windows contrast flag, because Slint exposes no such signal (SPK-1 A11Y-7).
5. Text size, density and motion are inputs: `text-scale`, `density`, `reduce-motion`.

## 2. Colour

Hex values per set. HC = high contrast defaults; the application should overwrite them with system colours when it has them.

### Surfaces and lines

| Token | Dark | Light | HC |
|---|---|---|---|
| `base` (window floor) | `#10151A` | `#F3F0E8` | `#000000` |
| `panel` (cards, nav) | `#161C23` | `#FFFFFF` | `#000000` |
| `raised` (sheets, selected) | `#1E2630` | `#FAF8F3` | `#000000` |
| `inset` (wells, code, empty sockets) | `#0B0F13` | `#E7E3D8` | `#000000` |
| `hover` | `#262F3B` | `#EDE9DE` | `#2B2B2B` |
| `line` (decorative only) | `#2C3642` | `#CFC9BA` | `#FFFFFF` |
| `line-strong` (control edges) | `#6C7B89` | `#77838F` | `#FFFFFF` |
| `scrim` | `#000000B3` | `#000000B3` | `#000000E6` |

### Text and signals

| Token | Dark | Light | HC | Use |
|---|---|---|---|---|
| `text` | `#E9EEF3` | `#14191E` | `#FFFFFF` | body, labels |
| `text-2` | `#B4C0CB` | `#3C4853` | `#FFFFFF` | secondary |
| `text-muted` | `#97A5B2` | `#55616D` | `#FFFFFF` | captions, column labels |
| `accent` | `#5BC0F8` | `#0A5C9E` | `#FFFF00` | primary action, selection |
| `on-accent` | `#06202F` | `#FFFFFF` | `#000000` | text on accent |
| `ok` (present) | `#56D68F` | `#126A3A` | `#00FF7F` | |
| `warn` (collision, pending) | `#F3BE55` | `#7F5300` | `#FFB000` | |
| `danger` (blocked, failed) | `#FF8585` | `#A02020` | `#FF7070` | |
| `pin` (intentional override, redacted) | `#C8AAFF` | `#5A36A0` | `#E0B0FF` | |
| `link` (linked alias, info) | `#8DB8FF` | `#1550B8` | `#00FFFF` | |
| `*-tint` ok / warn / danger / pin / link | `#12301F` `#33290F` `#3A1717` `#2A2040` `#14253F` | `#DDF0E3` `#F8EACB` `#F7DADA` `#E6DDF5` `#DCE6F8` | `#000000` | backgrounds only |
| `focus` | `#FFD84D` | `#003E9C` | `#00FFFF` | focus ring, 2 px (3 px in HC), 2 px gap |

### Computed contrast (ratio:1)

Text tokens on surfaces (needs 4.5):

| Text | Surface | Dark | Light |
|---|---|---|---|
| `text` | base / panel / raised / inset / hover | 15.72 / 14.69 / 13.08 / 16.47 / 11.59 | 15.53 / 17.68 / 16.66 / 13.79 / 14.58 |
| `text-2` | base / panel / raised / inset / hover | 9.91 / 9.26 / 8.25 / 10.39 / 7.31 | 8.22 / 9.36 / 8.82 / 7.30 / 7.71 |
| `text-muted` | base / panel / raised / inset / hover | 7.29 / 6.81 / 6.07 / 7.64 / 5.37 | 5.56 / 6.33 / 5.97 / 4.94 / 5.22 |
| `accent` (text or glyph) | panel / raised | 8.44 / 7.52 | 6.91 / 6.51 |
| `link` (breadcrumb text) | panel / link-tint | 8.52 / 7.64 | 7.31 / 5.82 |
| `ok`, `warn`, `danger`, `pin` as text on panel | panel | 9.32, 10.05, 7.31, 8.70 | 6.67, 6.69, 7.71, 8.50 |
| `on-accent` on `accent` (primary button, selected segment) | accent | 8.24 | 6.91 |
| `text` on `ok-tint`, `warn-tint`, `danger-tint`, `pin-tint`, `link-tint` | tints | 12.25, 12.28, 13.68, 13.04, 13.17 | 14.86, 14.84, 13.47, 13.49, 14.08 |
| signal on its own tint (`ok` on `ok-tint`, `warn` on `warn-tint`, `danger` on `danger-tint`, `pin` on `pin-tint`) | tints | 7.77, 8.40, 6.80, 7.72 | 5.61, 5.61, 5.88, 6.49 |

Non-text parts (needs 3):

| Part | Against | Dark | Light |
|---|---|---|---|
| `line-strong` (control edge, grid cell edge where it is the only cue) | panel / raised / inset / base | 3.95 / 3.51 / 4.43 / 4.22 | 3.87 / 3.65 / 3.02 / 3.40 |
| `accent` (selected border, current-page bar) | panel | 8.44 | 6.91 |
| `focus` ring | panel / raised / base / hover / inset | 12.40 / 11.04 / 13.27 / 9.78 / 13.90 | 9.68 / 9.12 / 8.50 / 7.98 / 7.55 |

HC: every signal on black is at least 7.8 (`danger` 7.80, `ok` 15.61, `warn` 11.46, `pin` 11.82, `link` 16.75, `accent` 19.56, `focus` 16.75); white on black is 21. `hover` `#2B2B2B` with white text is 14.16.

Design notes taken from the numbers:

- The focus ring is drawn outside the control with a 2 px gap, so it is always read against a surface, never against the accent fill. Against the accent fill the ring would only reach 1.47:1 in dark.
- `line` is decorative and is not used as the only boundary of an interactive part. Interactive edges use `line-strong`.
- Light `line-strong` on `inset` is 3.02, the tightest pair in the set. Keep inset wells free of interactive edges in light mode or darken `line-strong` by one step (`#6E7A86`, not computed). Proof 6 found no miss: the pair holds at 3.02.
- Light `text-muted` on `inset` is 4.94, just over 4.5. Do not lighten it.

## 3. Type

Families: UI `Segoe UI Variable Text`, headings `Segoe UI Variable Display`, code `Cascadia Mono`. All ship with Windows 11; proof 6.5 found Segoe UI Variable, Cascadia Mono and Cascadia Code installed on the reference host. "Segoe UI Variable Text" and "Segoe UI Variable Display" resolve (and render identically to each other); a missing family falls back to Segoe UI. Scale is a 1.2 ratio around a 14 px body, multiplied by `text-scale` (Windows text size, 1.0 to 2.25), so the whole interface honours increased text size (A11Y-7).

| Token | px at scale 1.0 | Use |
|---|---|---|
| `t-caption` | 12 | labels in capitals, grid sub-line, tags |
| `t-small` | 13 | secondary text, badges, mono in tables |
| `t-body` | 14 | default |
| `t-lead` | 16 | card titles, callout titles |
| `t-title` | 20 | page headings, sheet titles |
| `t-display` | 28 | reserved (first-run only) |
| `t-mono` | 13 | paths, commands, diff lines |

Weights: 400, 600, 700. Letter spacing 0.6 px only on the capital labels. Slint `Text` has `line-height-factor` and `letter-spacing`; wrapped text rows size from `preferred-height`. Proof 7.2 found the exception: `row-h`, `cell-h` and `button-h` are fixed and clip text at text size 2.25, so they must scale with `text-scale`.

## 4. Space, size, radius

| Token | Value | Note |
|---|---|---|
| `s1` to `s7` | 4, 8, 12, 16, 24, 32, 48 px | 4 px unit |
| `row-h` | 40 px comfortable, 32 px high density | A11Y-5: dense rows keep at least 32 px |
| `button-h` | 44 px comfortable, 36 px high density | A11Y-5 asks 44 px for primary actions where layout permits. The 36 px compact size is a recorded exception, still open |
| `cell-h` | 48 px comfortable, 36 px high density | coverage grid cell |
| `nav-w` | 216 px | |
| `sheet-w` | 560 px | side sheet; full width below 720 px |
| `r-panel` | 4 px | cards, sheets |
| `r-control` | 3 px | buttons, inputs, focus ring base |
| `r-lamp` | 999 px | lamps, chips, jacks |

Layout widths are logical pixels; Slint reports the OS scale factor through `Window::scale_factor()` (SPK-1). The minimum window is 320 px logical width, which is a 1280 px window at 400 percent.

## 5. Motion

| Token | Normal | `reduce-motion` | Use |
|---|---|---|---|
| `d-instant` | 0 ms | 0 ms | |
| `d-fast` | 90 ms | 0 | hover, press, focus ring change |
| `d-base` | 160 ms | 0 | badge tint, expand, opacity of a busy page |
| `d-sheet` | 220 ms | 0 | side sheet slide and scrim fade |
| `d-slow` | 320 ms | 0 | toast, plan cable opacity |
| `d-loop` | 1400 ms | 0 | skeleton sweep (frozen at the midpoint when motion is reduced) |

Easing is written inline at each `animate` block: `ease-out` for things that arrive, `ease` for colour changes. Motion shows state changes only; nothing moves continuously except the loading skeleton and the indeterminate progress bar, and both stop under `reduce-motion`. `reduce-motion` is set from Settings and from the Windows animation setting by the host (not yet implemented; proof 6 includes a check).

## 6. How the pack criteria map to tokens

| Criterion | Token or rule |
|---|---|
| A11Y-2 visible high-contrast focus indicator | `focus`, `focus-width`, `focus-gap`; 7.55:1 or better on every surface in both themes |
| A11Y-3 state is not colour only | the glyph set in `parts.slint` (`StateGlyph`, `MarkBadge`) plus words from `StateWords` and `MarkWords` |
| A11Y-5 contrast and size | tables above; `row-h`, `button-h`, `cell-h` |
| A11Y-7 high contrast, 200 and 400 percent, text spacing | `high-contrast` set, `text-scale`, no fixed text heights, `min-width` 320 px |
| Theming without style rebuild | one `Tokens` global; the Slint style stays `fluent` for standard widgets (SPK-1) |

A test that should exist once a toolchain does: a Rust unit test that reads `Tokens` through the generated API for each scheme and asserts every pair in section 2 against its threshold, so the contrast table cannot drift from the file.

## 7. Text spacing and size tokens (AMS-Q65, AMS-Q66)

| Token | Value | Use |
|---|---|---|
| `kl` | max(1, `line-factor`) | line-height multiplier for heights |
| `kh` | `k` x `kl` | multiplier of `row-h`, `cell-h` (48 px comfortable, 36 px high density), `chip-h`, `badge-h`, `crumb-h`, `banner-h`, `diff-row-h`, `card-h`, `sem-row-h` |
| `text-load` | `text-scale` x (1 + `letter` / 7 px) | how much wider text runs than the design |
| `banner-two-rows-at` | 1.25 | threshold on `text-load` |
| `banner-two-rows` | `text-load` >= 1.25 | banner second row |
| `stack-columns` | `text-load` >= 1.25 | two-column bodies become one column; Coverage matrix becomes the list |
| `nav-w` | 216 px x max(`k`, `text-load`) | navigation width |

Largest supported text scale: 2.25. WCAG 1.4.12 test values: letter 2.4 px (0.12 of the 20 px title; 0.12 of 14 px body is 1.68 px), line factor 1.5, spacing scale 2. Word spacing: no Slint 1.19.1 property; documented, not tested.
