# hello-window

Cargo + Slint probe for SPK-1 (renderer, high DPI, theming, About dialog, accessibility tree), SPK-9 (Slint accessibility) and SPK-11 (portable zip, per-user MSI).

Built and run on the reference host with Rust 1.100.1 and Slint 1.19.1. Results are in `docs/spikes/spk-01-slint-foundation/README.md` (section 14) and `docs/spikes/spk-11-packaging-signing/README.md` (section 11).

- Standalone package (empty `[workspace]` table), pinned `slint =1.19.1`, `Cargo.lock` kept.
- Default features: winit backend, FemtoVG and software renderers, accessibility, system tray.
- `--features skia` adds the Skia renderer; `--features qt` adds the Qt backend (needs a Qt install, not built).
- Select at run time with `SLINT_BACKEND=winit-femtovg | winit-software | winit-skia | winit-skia-software`.
- `SLINT_SCALE_FACTOR=<n>` emulates a display scale without changing system settings.
- `HELLO_METRICS_FILE=<file>` appends timing and scale lines; `HELLO_AUTOEXIT_MS=<ms>` quits after a delay.
- The About button opens a second window that shows the `AboutSlint` widget (Royalty-free licence attribution).

Folders and scripts:

| Path | Purpose |
|---|---|
| `scripts/run-renderer.ps1` | five timed runs per renderer: exit code, wall time, first frame, working set |
| `scripts/capture.ps1` | launch, optionally click a control by automation id, save a PNG of the window |
| `scripts/uia-tree.ps1` | dump the UI Automation tree and the Tab focus order |
| `scripts/uia-editor-tab.ps1` | tabs List, Editor, Markdown; Tab key leaves the editor |
| `uia-probe/` | Rust program: LiveSetting of the status text and LiveRegionChanged events |
| `packaging/` | `about.toml` and `about.hbs` for cargo-about, `make-portable.ps1` for the zip |
| `wix/main.wxs` | per-user MSI source for cargo-wix |
