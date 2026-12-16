# SPK-1 - Slint foundation: licence, backend, renderer, shell lifecycle, helpers

Status: desk research complete; hands-on proofs run on 2026-12-15 on the reference host (results in sections 14 to 16). Author: spike SPK-1. Recommendations are advice; section 15 states which ones the proofs confirmed.

Companion files: `widget-inventory.md` (AMS screens against Slint controls), `accessibility.md` (the Slint part of SPK-9), the probe project `spikes/hello-window/`.

Source tags like [S3] refer to the table at the end. Every source was read on 2026-12-15.

## 1. Questions answered

| Id | Question | Answer in this document |
|---|---|---|
| AMS-Q1 | Slint licence and its distribution consequences | section 2 |
| AMS-Q2 | Backend and renderer | section 3 |
| AMS-Q4 | Application shell and lifecycle | section 4 |
| AMS-Q16 | Component set and enforcing component API rules | section 5 and `widget-inventory.md` |
| AMS-Q23 | Table, matrix and large-list implementation | section 5.2 and `widget-inventory.md` |
| AMS-Q25 | Markdown and skill preview | section 6 |
| AMS-Q26 | Platform helpers (clipboard, open in explorer, dialogs, notifications) | section 7 |
| AMS-Q27 | Localization | section 8 |
| AMS-Q17 (SPK-9 part) | Slint accessibility | `accessibility.md` |

Version baseline found today: `slint` 1.19.1 (released 2026-11-24 [S9][S22]), `slint-build` 1.19.1, `i-slint-backend-winit` 1.19.1, `winit` 0.30.13, `accesskit` 0.25.2, `accesskit_windows` 0.35.3, `accesskit_winit` 0.34.3. Slint 1.19.1 declares `rust-version = 1.95` on crates.io [S9]. Stable Rust today is 1.100.1 (2026-11-25) [S23].

## 2. Licence (AMS-Q1)

Slint is offered under three licences, at the user's choice [S1]:

| | Royalty-free licence 2.0 | GNU GPLv3 | Commercial |
|---|---|---|---|
| Cost | none | none | paid plans (Micro, Small, Enterprise) [S4] |
| Allowed for | proprietary desktop, mobile and web applications; embedded systems excluded [S1][S2] | open-source software under GPL-compatible terms, any platform incl. embedded [S1] | proprietary applications on any platform incl. embedded [S1] |
| Condition | attribution: show the `AboutSlint` widget in an About screen reachable from the top-level menu (or the splash screen if there is no About screen), or show the Slint badge on a public web page where binaries are offered [S2] | the combined work must be licensed under the GPL; the program's own files may stay MIT or Apache-2.0 [S3] | none beyond the licence; eligibility by company size on paid tiers [S4] |
| Other limits | may not distribute Slint alone; may not distribute an application that exposes Slint APIs; licence notices must stay [S2] | normal GPL source-offer duties when distributing binaries | per plan |

Pricing page also lists an "Individual" royalty-free tier "for one person, for their own projects" with no credit required, and the plain "Royalty-Free" column with credit required [S4]. The page text extracted without layout is ambiguous about which column has which obligation; read the live page before relying on the Individual tier.

What each means for AMS:

- Public repository, no binaries distributed: any of the three works for building from source. Under the Royalty-free licence the repository can use any licence for AMS's own files; a fork that distributes binaries chooses its own Slint licence [S3].
- Distributed Windows binary under Royalty-free: AMS qualifies as a Desktop Application [S1]. Obligation is satisfied by an About screen with `AboutSlint`, or by the badge on the download page. The About screen is part of the accessibility scope (name, role, keyboard reach). AMS must never expose Slint APIs to its users (no plugin host that passes Slint types through).
- Distributed binary under GPLv3: the whole distributed work is GPL, so the AMS source must be offered to every binary recipient. Choose this only if the owner wants AMS itself to be GPL. It rules out a closed fork by the owner later unless a different Slint licence is then taken.
- Commercial: needed only if AMS becomes embedded (not the case) or the owner wants no attribution and no GPL. Not needed for the MVP.
- Private MVP (AMS-D17): the Royalty-free obligation applies when software is distributed. A private build kept on the owner's machine needs no attribution step, but building the About screen early costs one component and keeps the later public step small.

Licence facts for the dependency policy (SPK-2): crates.io lists the `slint` licence expression as `GPL-3.0-only OR LicenseRef-Slint-Royalty-free-2.0 OR LicenseRef-Slint-Software-3.0` [S9], while the current repository text names the commercial licence `LicenseRef-Slint-Software-4.0` [S1]. The mismatch must be checked against the vendored crate's `LICENSES` folder. cargo-deny treats `LicenseRef-` identifiers as custom, and GNU licences pedantically (`GPL-3.0-only` is its own identifier) [S24]; the policy must therefore name the Slint choice explicitly (see SPK-2).

Open risk: licence terms can change between Slint releases. The repository states a commitment to provide a royalty-free option [S3]; pin the release and re-read the licence file at each Slint upgrade (gate invalidation trigger).

This is a reading of the published text, not legal advice. Confirm wording with the owner before public release.

Recommendation (AMS-Q1): use the Royalty-free licence, add an About screen with `AboutSlint` from the first screen set, and keep AMS's own licence a separate owner decision. Confidence: high for "Royalty-free fits a private MVP and a public binary", medium for the final choice because it depends on whether the owner wants AMS source GPL (then GPLv3 is the cheaper path).

## 3. Backend and renderer (AMS-Q2)

Facts:

- Backends: `winit` (built in by default), `qt` (opt-in), `linuxkms` (not relevant). Run-time selection order is custom, then `SLINT_BACKEND`, then qt, winit, linuxkms [S5].
- Winit backend renderers on Windows: FemtoVG (OpenGL), FemtoVG-wgpu (Direct3D, Vulkan), Skia (OpenGL, Direct3D, or software), Skia software, and the software renderer. Without an explicit choice the backend tries Skia if compiled in, then FemtoVG, then software [S6].
- Crate defaults of 1.19.1: `accessibility`, `backend-default`, `compat-1-2`, `renderer-femtovg`, `renderer-software`, `std`, `system-tray`, `compat-1-18` [S8]. Skia is opt-in via `renderer-skia` (and `-opengl`, `-software`, `-vulkan`) [S8].
- Qt backend: software rendering only, no GPU acceleration; needs a Qt installation found through the qttypes crate [S7].
- Skia: heavy disk footprint; on Windows the build can fail when `CARGO_HOME` has spaces or paths are too long, fixed by setting `CARGO_HOME` and `CARGO_TARGET_DIR` to short paths without spaces [S5]. skia-bindings downloads prebuilt binaries for `x86_64-pc-windows-msvc`; building Skia from source needs LLVM, Python 3 and Ninja [S18].
- Software renderer: works anywhere without a GPU; documented limits are no rotation or scaling, and text rendering "currently limited to western scripts" [S5].
- Vello: experimental, never auto-selected, needs compute shaders, no software fallback [S5]. Out of scope.

Comparison for AMS (dimensions from AMS-Q2):

| Dimension | winit + FemtoVG (default) | winit + Skia | winit + software | Qt backend |
|---|---|---|---|---|
| Build effort on Windows | none beyond Rust + MSVC | prebuilt binary download; source build needs LLVM, Python, Ninja; path pitfalls [S5][S18] | none | needs Qt install; extra system dependency |
| Binary size | smallest GPU option (not measured) | largest (documented "heavy") [S5] | smallest (not measured) | Qt DLLs shipped |
| GPU-less or remote session | falls back to software at run time only if FemtoVG initialisation fails and software is compiled in [S6]; not yet verified on RDP | Skia software available as fallback [S6] | always works | software only [S7] |
| Text quality | documented "sometimes sub-optimal" [S5] | expected best (unmeasured) | possible script limits [S5] | QPainter |
| Accessibility bridge | AccessKit in the winit backend, independent of renderer [S25] | same | same | Qt's own bridge, not assessed |
| Distribution burden | none | none | none | Qt licence obligations in addition to Slint's |

No number in this table is measured. AMS-Q2 asks to decide from measured results; section 10 gives the measurement procedure.

Recommendation (AMS-Q2): compile the winit backend with FemtoVG and the software renderer (the crate defaults), keep Skia as a measured candidate, drop the Qt backend. Plan the release build with `winit-femtovg` preferred and automatic fallback to software, then confirm the fallback on a GPU-less and a remote-session run. Treat "text in the software renderer for non-Latin file names" as a go/no-go check, because AMS shows user paths and skill names. Confidence: medium (until the Skia comparison and the fallback run are done).

Also record: the `windows_subsystem = "windows"` attribute for release builds, and the 8 MB main-thread stack link argument in `.cargo/config.toml` for MSVC debug builds, both from Slint's Windows guide [S10].

## 4. Shell lifecycle (AMS-Q4)

| Topic | Finding | Recommendation |
|---|---|---|
| Window lifecycle | `Window::on_close_requested` returns `CloseRequestResponse` (hide or keep open); `hide()`, `set_minimized`, `set_maximized`, `set_fullscreen`, `position()`, `size()`, `scale_factor()` exist [S12]. Default close hides the window; the event loop ends when no window is visible unless kept alive. | Use close-requested to guard unsaved plan edits. Quit via `slint::quit_event_loop()` after workers are cancelled. |
| Clean exit (TST-49) | Exit code and handle cleanup need a run. | Proof 3 below. |
| System tray | Native `SystemTrayIcon` element since 1.17; on Windows it uses `Shell_NotifyIconW`; 1.19.1 re-adds the icon after an Explorer restart [S11][S26]. Enabled by default feature `system-tray` [S8]. | No tray in the MVP: AMS is an operator tool, not a resident agent, and a tray adds a second exit path. The element exists if a later phase wants background watching. Keep the feature on or off by owner choice; off removes a dependency. |
| Single instance | Windows guidance: a named mutex can be pre-created by another user to block the app; use a randomly named mutex or a locked file in the user profile for per-user single instance [S19]. The `single-instance` crate 0.3.3 was last released 2021-12-16 and uses a named mutex [S9]. | Own small module on `windows` 0.101 (`CreateMutexW`, name derived per user, `ERROR_ALREADY_EXISTS` check) plus a way to wake the first instance (named event or local pipe) so a second launch focuses the window. Behind a platform interface. Alternative: lock file in app data with `fs4` 1.1.1. |
| Elevation | Needs a token query (`TokenElevation`) via the `windows` crate. | Detect and show a blocking notice; do not run mutations elevated (files written elevated into the user profile can end up with different ownership). Product decision; propose "refuse to start elevated, with a message" for the MVP. |
| High DPI | Slint reports `scale_factor()`; layouts are in logical pixels [S12]. Per-monitor behaviour comes from winit 0.30. | Check at 100, 150, 200 percent and when dragging between monitors (proof 4). |
| Window state persistence | `position()`, `size()`, `is_maximized()` available [S12]. | Store in the settings file; validate against current monitor bounds before restoring; fall back to default. |
| Console window | Without the `windows` subsystem a console opens; with it stdout is lost [S10]. | Release uses the windows subsystem; logging goes to a file (SPK-9). |

Recommendation (AMS-Q4): no tray, own single-instance module behind a platform interface, refuse elevated start, persist window geometry with a validity check, quit through one shutdown path. Confidence: medium (design is clear; behaviour needs proofs 3 to 5).

## 5. Component set (AMS-Q16, AMS-Q23)

Standard widgets in 1.19 [S27]: Button, CheckBox, ComboBox, ProgressIndicator, RadioGroup, Slider, SpinBox, Spinner, StandardButton, Switch; views LineEdit, ListView, ScrollView, StandardListView, StandardTableView, TabWidget, TextEdit; layouts GridBox, GroupBox, HorizontalBox, VerticalBox; misc AboutSlint, DatePickerPopup, TimePickerPopup. Elements: Dialog, PopupWindow, ContextMenuArea, SystemTrayIcon, Tooltip, StyledText, Text, TextInput, Flickable, Timer, DragArea/DropArea, MenuBar [S27]. There is no tree view widget in the list, no split-pane widget, no breadcrumb, no badge, no toast, no collapsible, no navigation rail, no side sheet, no search box (a `LineEdit` with `accessible-role: search` landmark is possible), no toggle group. `widget-inventory.md` maps each of the 12 screens (SCR-1 to SCR-12) onto this list.

### 5.1 Styles and theming

Styles in 1.19: `fluent` (default everywhere), `material`, `cupertino`, `cosmic`, `qt`, plus a `native` alias that resolves to `fluent` on Windows [S16]. The style name "cosevka" does not exist; the task's "cosevka" is read as `cosmic` (the Cosmic desktop style) [S16]. The style is chosen at compile time (`SLINT_STYLE` or build configuration), so it cannot be switched at run time; light and dark follow the system by default and can be forced with `Palette.color-scheme` or a `-light`/`-dark` style variant [S16][S17]. `Palette` exposes background, foreground, alternate, control, accent, selection and border brushes [S17]; there is no high-contrast or forced-colours mode (see `accessibility.md`).

Recommendation: `fluent` (matches Windows 11), with all AMS colours going through one design-system global that reads `Palette`, so a later custom theme is a one-file change. The visual design stays open until GT-07 (SPK-10).

### 5.2 Table (AMS-Q23)

`StandardTableView` offers columns with titles and sorting callbacks, rows of text items, row selection (`current-row`), `row-pointer-event`, and `set-current-row` [S14]. There is no cell-level focus, no per-cell widgets, no icon inside a cell, and (accessibility) no row, cell or column-header semantics: Slint issue 14965 (open, 2026-11-14) and issue 15291 (closed 2026-12-07) record this [S28][S29]. The coverage matrix (SCR-4, A11Y-1, A11Y-3) needs cell navigation, icon plus text plus accessible name per cell, so it cannot use `StandardTableView`. It must be a custom grid on `ListView`/`Flickable` with its own focus model and accessible properties. `ListView` virtualises long models; `StandardListView` is single-column text.

Recommendation (AMS-Q23): custom grid component for the matrix; `StandardTableView` only for plain read lists where row selection is enough (Inventory), with the accessibility caveat documented. A paged model is not needed for the sizes in the introduction but the model must be a Rust `Model` so large lists stay virtual. Confidence: medium. Proof 6.

### 5.3 Enforcing component API rules (AMS-Q16)

- Redaction: pass only view-model structs whose string fields are already redacted. The Slint component API cannot hold a secret if no secret-carrying type crosses the UI crate boundary. Enforce with the crate graph (SPK-2): the UI crate depends on a `view` crate with redacted types only.
- Instruction screen without mutation callbacks (TST-54): build SCR-9 from components that declare no callbacks for apply, edit, sync, remove or raw-write. A Rust test can enumerate component callbacks through `slint-interpreter` (`ComponentDefinition::callbacks()`), which lists callback names of an exported component. Not yet run.
- TST-56 expressibility: the testing backend (`i-slint-backend-testing` 1.19.1) can read accessible labels and values from the item tree (`ElementQuery::match_accessible_label` added in 1.19.0) [S30]; so "accessible names never hold secrets" is testable in `cargo test`. The paid UI Testing add-on is not needed for this [S20].

Recommendation (AMS-Q16): mixed approach: std widgets with the `fluent` style for buttons, inputs, tabs, dialogs, progress; custom components for matrix, badge, alert banner, toast, collapsible, breadcrumb, navigation, split pane; a shared design-system module. Confidence: medium-high.

## 6. Markdown and skill preview (AMS-Q25)

`StyledText` renders a subset of CommonMark: italics, bold, strikethrough, inline code, links, ordered and unordered lists, underline via `<u>`, colour via `<font color>`; headings, images, tables, block quotes, sub/superscripts, horizontal rules, footnotes and other HTML are unsupported [S13]. Runtime strings are accepted through `slint::StyledText::from_markdown(&str) -> Result<_, StyledTextFromMarkdownError>`, and the error for a heading is "Markdown headings are not supported" [S31]. The `styled-text` property type needs edition 1.19 (`CompilerConfiguration::with_edition((1,19))` in `build.rs`) [S32]. Links emit `link-clicked`; text is selectable with `selectable` and `copy()` since 1.19.0 [S13][S26]. No code-block rendering, no syntax highlighting.

Recommendation (AMS-Q25): parse skill Markdown with `pulldown-cmark` 0.13.6 (MIT) in the application layer and transform unsupported blocks (headings to bold paragraph, fenced code to indented plain text, tables to plain rows) before `StyledText::from_markdown`; link clicks go through an allowlist before opening anything. Provide an "open in default editor" action for the raw file. Do not embed a web view (AMS-Q25). Content is untrusted, so never interpolate raw skill text into `@markdown` format strings; use the runtime function. Confidence: medium. Proof 7 (long file, lists, unsupported blocks).

## 7. Platform helpers (AMS-Q26)

| Helper | Option | Version found | Note |
|---|---|---|---|
| Clipboard inside text inputs | Slint `TextEdit`/`LineEdit`/`StyledText` `copy()`, `cut()`, `paste()` [S15][S13] | built in | covers selection copy |
| Clipboard from a button ("copy redacted representation") | `arboard` | 3.7.0, MIT OR Apache-2.0 [S9] | same crate Slint's winit backend uses [S33]; payload comes only from the redacted view model (INV-18) |
| Open in Explorer / default app | `opener` 0.9.0, or `ShellExecuteW`/`explorer /select,` through `windows` 0.101 | | the process layer rules (argument arrays) apply; prefer `windows` calls behind a platform interface |
| File and folder dialogs | `rfd` 0.18.0 (MIT) | | native dialogs; parent window handle from Slint's raw-window-handle feature; async use through `slint::spawn_local`. Slint has no built-in file dialog. |
| Notifications | in-app only for the MVP; `notify-rust` 4.19.0 exists | | OS toasts add install and AUMID concerns; skip |
| Recycle bin delete | `trash` 5.4.2 | | not needed; AMS restores from snapshots |

Recommendation (AMS-Q26): arboard for explicit copy buttons, rfd for dialogs, `windows` crate calls for open-in-Explorer, in-app notifications only. All behind platform ports. Confidence: medium (dialog parent handle and arboard on the same thread as the event loop need proof 8).

## 8. Localization (AMS-Q27)

Slint supports `@tr()` with gettext catalogues behind the `gettext` feature [S8]. AMS-Q27 recommends English-only for MVP with all strings in one place. Using `@tr("...")` in `.slint` from day one costs nothing now and keeps the later catalogue path open; strings built in Rust go through one `strings` module. Recommendation: English only, `@tr()` for every UI literal, no catalogue work. Confidence: high. Owner confirmation needed (AMS-Q27 says so).

## 9. Overall recommendation

| Question | Recommendation | Confidence |
|---|---|---|
| AMS-Q1 | Royalty-free licence, About screen with `AboutSlint`; GPLv3 only if the owner wants AMS source GPL | high for fit, medium for final choice |
| AMS-Q2 | winit with FemtoVG and software fallback; Skia measured as candidate; no Qt | medium |
| AMS-Q4 | No tray; own single-instance module; refuse elevated start; persist geometry; one shutdown path | medium |
| AMS-Q16 | std widgets for basics, custom components for matrix, badge, alert, toast, breadcrumb, split, collapsible; design-system module; redaction by crate graph | medium-high |
| AMS-Q23 | custom grid for the matrix; `StandardTableView` for plain lists | medium |
| AMS-Q25 | pulldown-cmark transform then `StyledText::from_markdown` | medium |
| AMS-Q26 | arboard, rfd, `windows` calls, in-app notices | medium |
| AMS-Q27 | English only, `@tr()` everywhere | high |

## 10. Proof procedure (run on 2026-12-15; results in section 14)

Prerequisites are in the SPK-2 document (rustup stable-msvc, Build Tools components). Run from `spikes/hello-window/` in a non-elevated PowerShell. Record machine, Windows build, GPU, Slint and Rust versions with every result. Steps 2 and 3 are scripted in `spikes/hello-window/scripts/` (`run-renderer.ps1`, `clean-exit.ps1`).

1. Build: `cargo build --release` then `cargo build --release --features skia`. Record build time, `target\release\hello-window.exe` size for each, and `dumpbin /dependents` output. Pass: both build; note CARGO_HOME path issues if Skia fails.
2. Cold start and renderer selection: for each of `SLINT_BACKEND` = `winit-femtovg`, `winit-software`, `winit-skia`, `winit-skia-software`: launch, time to first visible window with `Measure-Command { Start-Process .\target\release\hello-window.exe -Wait }` after pressing Quit (clean-exit time) and a stopwatch or ETW trace for first frame; record memory (Task Manager working set). Compare text sharpness at 100 and 200 percent with a screenshot each.
3. Clean exit (TST-49): press Quit and the window close button; verify `$LASTEXITCODE` is 0 and no `hello-window` process remains; repeat with the window minimised.
4. High DPI: set display scale to 100, 150, 200 percent; check layout, `scale_factor()` after show, and drag between two monitors if available.
5. GPU-less and remote session: run in a VM without GPU acceleration or through a Remote Desktop session; run with no `SLINT_BACKEND` and confirm the automatic fallback to software; capture any initialisation error. Repeat with `SLINT_BACKEND=winit-femtovg` to see the failure mode.
6. Table and matrix probe: with the Table tab, tab through with the keyboard, observe selection and focus; then build a minimal custom grid (cells in a `GridLayout` inside a `Flickable`, per-cell `FocusScope`, accessible labels) and compare the accessibility tree with Accessibility Insights (see `accessibility.md`).
7. Markdown: feed three real skill files (long, with headings, a table, a fenced block) through a pulldown-cmark transform and `StyledText::from_markdown`; record failures and scrolling behaviour with a 200 KB file.
8. Helpers: add arboard (copy button) and rfd (open dialog with parent from `ui.window()`), test on the event-loop thread, test a path with spaces and a non-ASCII name.
9. Single instance and elevation: implement the mutex module, launch twice, verify the second instance exits and the first is raised; launch from an elevated shell and verify the notice.
10. Tray (optional): add the upstream system-tray example's `SystemTrayIcon` (needs `#[edition = "1.19"]`), verify show, hide, quit and Explorer restart.
11. Licence: after step 1, open `%CARGO_HOME%\registry\src\*\slint-1.19.1\LICENSES` and record which commercial licence file name ships; run `cargo about` or `cargo deny check licenses` in the SPK-2 skeleton.

## 11. Still needing a hands-on proof

Cold start numbers, binary sizes, Skia versus FemtoVG text quality, software fallback on a GPU-less host, high-DPI behaviour, non-Latin text in the software renderer, `StandardTableView` and custom grid keyboard behaviour, Markdown limits on real skill files, arboard and rfd with Slint's event loop, single-instance wake-up, and the vendored licence file names.

## 12. Proposed gate exit evidence

- GT-01 (with SPK-2): release build of the chosen Slint configuration launches non-elevated and exits cleanly (steps 1 and 3), with versions recorded.
- GT-07 input: renderer decision record with measured table from step 2 and 5; component inventory with the custom list from `widget-inventory.md` confirmed by steps 6 and 7; the redaction rule shown for the view-model boundary (section 5.3).
- AMS-Q1 closure: owner choice recorded, About screen built, licence file names from step 11 recorded in the hallucination document.

## 13. Sources (all read 2026-12-15)

| Tag | URL |
|---|---|
| S1 | https://raw.githubusercontent.com/slint-ui/slint/master/LICENSE.md |
| S2 | https://raw.githubusercontent.com/slint-ui/slint/master/LICENSES/LicenseRef-Slint-Royalty-free-2.0.md |
| S3 | https://raw.githubusercontent.com/slint-ui/slint/master/FAQ.md |
| S4 | https://slint.dev/pricing |
| S5 | https://raw.githubusercontent.com/slint-ui/slint/master/docs/astro/src/content/docs/guide/backends-and-renderers/backends_and_renderers.mdx |
| S6 | https://raw.githubusercontent.com/slint-ui/slint/master/docs/astro/src/content/docs/guide/backends-and-renderers/backend_winit.md |
| S7 | https://raw.githubusercontent.com/slint-ui/slint/v1.19.1/docs/astro/src/content/docs/guide/backends-and-renderers/backend_qt.mdx |
| S8 | https://docs.rs/crate/slint/1.19.1/features |
| S9 | https://crates.io/api/v1/crates/slint (and per-crate version endpoints for arboard, rfd, single-instance, pulldown-cmark, windows) |
| S10 | https://raw.githubusercontent.com/slint-ui/slint/v1.19.1/docs/astro/src/content/docs/guide/platforms/desktop/windows/general.mdx |
| S11 | https://raw.githubusercontent.com/slint-ui/slint/v1.19.1/internal/core/items/system_tray.rs and examples/system-tray in the same tag |
| S12 | https://docs.rs/slint/1.19.1/slint/struct.Window.html |
| S13 | https://docs.slint.dev/latest/docs/slint/reference/elements/styledtext/ (page marked as next-version docs; behaviour confirmed against tag v1.19.1 tests) |
| S14 | https://docs.slint.dev/latest/docs/slint/reference/std-widgets/views/standardtableview/ |
| S15 | https://docs.slint.dev/latest/docs/slint/reference/std-widgets/views/textedit/ |
| S16 | https://raw.githubusercontent.com/slint-ui/slint/master/docs/astro/src/content/docs/reference/std-widgets/style.mdx |
| S17 | https://raw.githubusercontent.com/slint-ui/slint/v1.19.1/docs/astro/src/content/docs/reference/std-widgets/globals/palette.mdx |
| S18 | https://raw.githubusercontent.com/rust-skia/rust-skia/master/README.md |
| S19 | https://learn.microsoft.com/en-us/windows/win32/api/synchapi/nf-synchapi-createmutexw |
| S20 | https://raw.githubusercontent.com/slint-ui/slint/v1.19.1/docs/astro/src/content/docs/guide/development/ui-testing.mdx |
| S22 | https://raw.githubusercontent.com/slint-ui/slint/v1.19.1/CHANGELOG.md |
| S23 | https://static.rust-lang.org/dist/channel-rust-stable.toml |
| S24 | https://embarkstudios.github.io/cargo-deny/checks/licenses/cfg.html |
| S25 | https://raw.githubusercontent.com/slint-ui/slint/v1.19.1/internal/backends/winit/accesskit.rs |
| S26 | CHANGELOG, same as S22 (entries 1.17.0, 1.18.0, 1.19.0, 1.19.1) |
| S27 | https://docs.slint.dev/latest/docs/slint/reference/elements/styledtext/ navigation tree, and the v1.19.1 widget folder https://api.github.com/repos/slint-ui/slint/git/trees/v1.19.1?recursive=1 |
| S28 | https://github.com/slint-ui/slint/issues/14965 |
| S29 | https://github.com/slint-ui/slint/issues/15291 |
| S30 | CHANGELOG 1.19.0 entry "Testing: Added `ElementQuery::match_accessible_label()`" (S22); crate https://crates.io/api/v1/crates/i-slint-backend-testing |
| S31 | https://raw.githubusercontent.com/slint-ui/slint/v1.19.1/api/rs/slint/tests/styled_text.rs |
| S32 | https://raw.githubusercontent.com/slint-ui/slint/v1.19.1/docs/astro/src/content/docs/guide/language/concepts/editions.mdx |
| S33 | https://raw.githubusercontent.com/slint-ui/slint/v1.19.1/internal/backends/winit/Cargo.toml |

Claims marked "not measured" or "expected" are not sourced and are listed in section 11. The `ComponentDefinition::callbacks()` remark in section 5.3 is from memory of the `slint-interpreter` API and must be confirmed on docs.rs when the proof is run.

## 14. Proof results (2026-12-15)

Host: the reference host, Windows 11 Pro 23H2 (build 22631) x64, 8-core AMD Ryzen 7 6800H laptop CPU, integrated AMD Radeon GPU (driver 31.0.12024.2005) that drives the display, a discrete NVIDIA GeForce RTX 3050 Laptop GPU with 4 GB (driver 32.0.15.6607) with no display attached (render offload only), 24 GB RAM, one 1920x1080 display at 115 percent scale (registry AppliedDPI 110; Slint reports scale factor 1.15). Shell not elevated (Medium integrity). Toolchain: rustc 1.100.1, cargo 1.100.1, `stable-x86_64-pc-windows-msvc`, Visual Studio Build Tools 2022 (MSVC 14.44.35207). Slint 1.19.1 is the latest 1.x release on crates.io (`cargo search slint` on the day of the run). Resolved by `Cargo.lock` of `spikes/hello-window/` (561 packages): `slint` and `slint-build` 1.19.1, `i-slint-backend-winit` 1.19.1, `winit` 0.30.13, `femtovg` 0.28.0, `accesskit` 0.25.2, `accesskit_windows` 0.35.3, `accesskit_winit` 0.34.3, `arboard` 3.7.0 (pulled in by the backend). Other processes were compiling on the host during part of the run; timings below were repeated at about 8 percent CPU load and the cold outliers are listed as such.

Probe changes made to `spikes/hello-window/`: an `AboutWindow` component with `AboutSlint` opened by an About button (replaces the earlier About tab); a Toggle theme button (writes `Palette.color-scheme`); a Change status button that sets a new live-region text; `HELLO_METRICS_FILE`, `HELLO_AUTOEXIT_MS` hooks; a first-frame timer through `set_rendering_notifier`; the scale factor read again 300 ms after show.

### Procedure corrections

| Where | Problem | Fix |
|---|---|---|
| `ui/main.slint` | Slint 1.19.1 rejects `accessible-id` on an element without `accessible-role` (`The accessible-id property can only be set in combination to accessible-role`), hit on the `StyledText` probe | added `accessible-role: text` |
| Step 2 | the `Measure-Command` form measures the whole run including the Quit press | `scripts/run-renderer.ps1`: auto-exit timer, metrics file, five runs per renderer |
| Step 1 | `dumpbin` is not on `PATH` | called by full path from the Build Tools folder (no PATH change) |

### Results table

| Proof | Command | Outcome | Observed |
|---|---|---|---|
| P1.1 build, default | `cargo build --release` | pass | exe 15,389,696 bytes (thin LTO, `strip = "symbols"`); first build with all dependencies about 2 minutes, rebuild of the probe 50 s. `dumpbin /dependents`: system DLLs (kernel32, user32, gdi32, shell32, ole32, oleaut32, comctl32, uxtheme, dwmapi, dwrite, opengl32, uiautomationcore, imm32, bcryptprimitives, advapi32, shlwapi, ntdll) plus `VCRUNTIME140.dll` and the `api-ms-win-crt-*` (UCRT) forwarders |
| P1.1 build, Skia | `cargo build --release --features skia` with a short target folder on the system drive | pass | 216 s, exe 26,015,232 bytes (+10.6 MB against FemtoVG); prebuilt Skia binaries downloaded, no LLVM, Python or Ninja needed; no path problem seen with the short folder. A long repository path was not tried |
| P1.1 build, static CRT | `RUSTFLAGS=-C target-feature=+crt-static cargo build --release` | pass | 200 s, exe 15,568,896 bytes (+179 KB); `dumpbin /dependents` lists no `VCRUNTIME140.dll`; the exe runs (exit 0) |
| P1.1 build, Qt | `--features qt` | blocked | needs a Qt installation (system software). Unblock: a Qt install on a build host |
| P1.2 renderers | `scripts/run-renderer.ps1`, five runs each, auto-exit after 2.5 s, 1.5 s sample for memory | pass | unset `SLINT_BACKEND`: GL renderer selected (rendering notifier accepted), first frame 772 to 1,571 ms (median 914), working set 136 to 159 MB. `winit-femtovg`: first frame 796 to 1,013 ms (median 925), 159 MB. `winit-software`: notifier refused (`Unsupported`), no first-frame number, 24.5 MB. Skia build: `winit-skia` 241 to 242 MB, `winit-skia-software` 27 MB; the first-frame hook did not fire for Skia, so no first-frame number. Cold outliers while other builds ran: 7,047 ms and 7,315 ms to first frame on the first launches |
| P1.2 text sharpness | `scripts/capture.ps1`, FemtoVG and software, 115 percent | partial | screenshots `fluent-femtovg-115.png`, `fluent-software-115.png`: no visible difference for Latin text at this size. Not run: 100 and 200 percent side by side, Skia screenshots, non-Latin file names in the software renderer |
| P1.3 clean exit | `scripts/clean-exit.ps1` and the auto-exit runs | pass | exit code 0 and no process left for: Quit button (invoked through UI Automation, 120 ms), window close (`CloseMainWindow`, 123 ms), minimized then close (95 ms), and 25 timer-driven exits. Closing the main window with the About window open was not tested |
| P1.4 high DPI | display at 115 percent; `SLINT_SCALE_FACTOR=1, 2, 3` | partial | real 115 percent: logical 960x640 becomes physical 1101x734, `scale_factor()` 1.15 before and after show, layout intact (`fluent-femtovg-115.png`). Emulated 1.0: 960x640 intact. Emulated 2.0: physical 1920x1280, taller than the 1080-pixel screen; Slint does not clamp the window to the screen, the visible part is intact. Emulation does not exercise Windows DPI awareness or the DPI-changed message |
| P1.5 GPU-less and remote | none | blocked | needs a VM without GPU acceleration or a remote desktop session; neither can be opened here. Unblock: a Windows VM with a basic display adapter, or an RDP loop-back from a second account. Default selection on this host picks the GL renderer; the automatic switch to software on a failed GL start is not shown |
| P1.6 table keyboard and tree | `scripts/uia-tree.ps1` | partial | the `StandardTableView` appears as a UIA Table with three header Text children and one List holding nine Text cells; no row, cell or column-header elements (section A8). Keyboard focus lands on the table as one stop. Custom-grid half not built |
| P1.7 Markdown | built into `main.rs` | partial | `StyledText::from_markdown` accepts bold, italic, inline code, strikethrough, `<u>`, list, link; a heading returns the error `Markdown headings are not supported` (Display text also carries `Paragraph not started`). Not run: the three real skill files and the 200 KB file |
| P1.8 helpers (arboard, rfd) | none | not run | outside the assignment of this pass |
| P1.9 single instance, elevation | `cargo test --release -p single-instance-app -- --nocapture --test-threads=1` (`spikes/platform-store/crates/single-instance-app`); details in `spk-03-platform-primitives/results.md`, section P18 | partial: single instance **pass**, elevation not run | no window, Slint testing backend. A per-user named mutex (`Local\AgentMindStudio.<key>.<SID hash>`) picks the primary and a named pipe (first-instance flag, remote clients rejected, only the user's SID allowed) carries the second start's arguments. A second process exited 0 in 75 ms after the primary received its arguments intact (spaces, non-ASCII); five starts at once gave 1 primary, 4 secondaries and 4 forwards in 115 ms; a primary killed with `TerminateProcess` left no stale lock (the next start was primary after 17 ms); a primary that holds the mutex but serves no pipe makes the second start give up with exit code 3 after 3,089 ms (3 s limit); 70,000-byte lists are refused before sending. Not shown: raising the first window (needs a visible window), refusing an elevated start, two sessions of one user (`Local\` is per session) |
| P1.10 tray | none | not run | outside the assignment of this pass |
| P1.14 debug build stack (/STACK) without a window | cargo test and the headless gallery host of spikes/design-studio built with opt-level = 0 for every crate; spikes/toolchain-skeleton/scripts/stack-check.ps1; details in spk-02-toolchain-workspace/README.md, section 14 | partial: headless **pass**, window path not run | no stack overflow at the default 1 MiB main-thread stack: 252 headless renders ran on the main thread with ditbin /STACK values from 8 KiB to 7,813 KiB (about 8,000,000 bytes), the 26 passing headless tests need a test-thread stack of 128 to 132 KiB or more. The Slint window with the winit event loop was not run (needs a visible window) |
| P1.11 licence | read the vendored crate folders; `cargo deny check licenses` in the SPK-2 skeleton | pass | `slint-1.19.1` and `i-slint-core-1.19.1` ship `LICENSES/GPL-3.0-only.txt`, `LICENSES/LicenseRef-Slint-Royalty-free-2.0.md`, `LICENSES/LicenseRef-Slint-Software-3.0.md`; the manifest expression is `GPL-3.0-only OR LicenseRef-Slint-Royalty-free-2.0 OR LicenseRef-Slint-Software-3.0`. So the commercial file name in 1.19.1 is `Software-3.0`, not 4.0. cargo-deny 0.22.3 accepts it with only `LicenseRef-Slint-Royalty-free-2.0` on the allow list. cargo-about 0.9.3 finds no licence text for the Slint crates by itself ("has no license file"), so the Royalty-free text must be copied into the release package (done in the SPK-11 zip) |
| P1.12 About dialog | `scripts/capture.ps1 -ClickId probe-about` | pass | clicking About opens a second window titled "About AMS hello window"; `AboutSlint` renders the Slint logo, "#MadeWithSlint", "Version 1.19.1" and "https://slint.dev/" (`screenshots/about-dialog-115.png`) |
| P1.13 theming | Toggle theme button, `scripts/capture.ps1 -ClickId probe-theme` | pass | the window starts in the system scheme (dark on the reference host); writing `Palette.color-scheme` switches every std widget at run time (`theme-light-115.png` against `fluent-femtovg-115.png`). The `fluent` style is the default. Not run: the `material`, `cupertino` and `cosmic` styles (compile-time choice), Windows high-contrast theme |

Screenshots are in `docs/spikes/spk-01-slint-foundation/screenshots/`: `fluent-femtovg-115.png`, `fluent-software-115.png`, `theme-light-115.png`, `about-dialog-115.png`, `scale-100.png`, `scale-200.png` (capture is cut at the screen edge).

Accessibility results (probes A1 to A9 of `accessibility.md` section 5) are in `accessibility.md` section 9.

## 15. Recommendation status

| Question | Recommendation | Status |
|---|---|---|
| AMS-Q1 | Royalty-free licence, About screen with `AboutSlint` | confirmed by proofs P1.11, P1.12 (technical part). The licence choice itself stays a product decision; the Royalty-free text must be copied into every release package |
| AMS-Q2 | winit with FemtoVG, software compiled in, Skia as candidate, no Qt | confirmed for FemtoVG as the default renderer by P1.1, P1.2, P1.3 (Skia costs +10.6 MB exe and about +80 MB working set for no measured gain; the software renderer runs at 24.5 MB). Unconfirmed: automatic fallback on a GPU-less host and remote session (P1.5 blocked), non-Latin text in the software renderer, Qt (not built) |
| AMS-Q4 | no tray, own single-instance module, refuse elevated start, geometry persistence, one shutdown path | unconfirmed as a whole. Confirmed: one shutdown path exits 0 from Quit, close and minimized close (P1.3); **the single-instance module (named mutex plus named pipe, own code, no crate) confirmed by P1.9 / P18**: second start exits and the primary receives its arguments, a kill leaves no stale lock, a hung primary is bounded by a 3 s limit. Not run: raising the first window, refusing an elevated start, geometry persistence, tray (P1.10) |
| AMS-Q16 | std widgets plus custom components, design-system module, redaction by crate graph | unconfirmed. The crate-graph half is shown in SPK-2 (layering test catches a forbidden edge); the custom-component half is not built |
| AMS-Q23 | custom grid for the matrix, `StandardTableView` for plain lists | confirmed for the premise: `StandardTableView` exposes no row, cell or header elements in 1.19.1 (P1.6, A8). Unconfirmed: that a custom grid reaches acceptable semantics |
| AMS-Q25 | pulldown-cmark transform, then `StyledText::from_markdown` | unconfirmed: the Slint half works as documented (P1.7); the transform and real skill files were not run. New finding: a `StyledText` element has an empty UIA name, so an `accessible-label` is needed |
| AMS-Q26 | arboard, rfd, `windows` calls, in-app notices | unconfirmed (P1.8 not run) |
| AMS-Q27 | English only, `@tr()` everywhere | unconfirmed (not run; low risk) |

## 16. Gate exit evidence

- GT-01 (SPK-1 and SPK-2 share it): holds for the window half. A release build of the chosen Slint configuration launches non-elevated and exits with code 0 from every path tried (P1.1, P1.3); versions are recorded in section 14. The `cargo xtask check` half is in SPK-2.
- GT-01 additions of 2026-12-16: single instance holds (P1.9 / P18, no window); the debug-build stack check holds for the headless path (P1.14), the winit window path was not run. The elevated start and raising the first window remain open.
- GT-07 input: does not hold yet. Present: measured renderer table (P1.2), About dialog (P1.12), theme switch (P1.13), the UIA tree and the table gap (A1, A8). Missing: fallback run on a GPU-less host (P1.5), custom-grid semantics, high-contrast workaround (blocked: needs the Windows contrast theme switched on), Narrator and NVDA observations.

## 17. Hybrid GPU proof

The reference host has two GPUs, so the renderer choice also decides which GPU renders. Proofs G1 to G5, the numbers and the recommendation are in [hybrid-gpu.md](hybrid-gpu.md). Short form: FemtoVG (OpenGL) and Skia (OpenGL, Direct3D 12) render on the integrated AMD GPU by default and never wake the NVIDIA GPU; AMS must not export NvOptimusEnablement; Skia selected without a graphics API falls back to CPU rendering on the reference host; AMS-D34 (FemtoVG default) still holds.

