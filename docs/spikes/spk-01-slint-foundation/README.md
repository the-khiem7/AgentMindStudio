# SPK-1 - Slint foundation: licence, backend, renderer, shell lifecycle, helpers

Status: desk research complete; hands-on proofs not yet run (toolchain absent on the research machine). Date of research: 2026-12-15. Author: Phase 0 research worker. The product owner decides; every recommendation below is advice.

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

## 10. Proof procedure (all steps: not yet run: toolchain absent)

Prerequisites are in the SPK-2 document (rustup stable-msvc, Build Tools components). Run from `spikes/hello-window/` in a non-elevated PowerShell. Record machine, Windows build, GPU, Slint and Rust versions with every result.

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
