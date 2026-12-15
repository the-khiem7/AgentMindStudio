# hello-window

Minimal Cargo + Slint probe for SPK-1 (renderer, widgets, Markdown, DPI) and the Slint part of SPK-9 (accessibility tree).

Status: source only. Not yet built or run: toolchain absent on the research machine. The exact procedure is in `docs/spikes/spk-01-slint-foundation/README.md`, section "Proof procedure".

- Standalone package (empty `[workspace]` table), pinned `slint =1.19.1`.
- Default features: winit backend, FemtoVG and software renderers, accessibility, system tray.
- `--features skia` adds the Skia renderer; `--features qt` adds the Qt backend (needs a Qt install).
- Select at run time with `SLINT_BACKEND=winit-femtovg | winit-software | winit-skia | winit-skia-software`.
