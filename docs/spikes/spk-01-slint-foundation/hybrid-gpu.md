# SPK-1 addendum: hybrid GPU proof (G1 to G5)

Run on 2026-12-15 on the reference host: Windows 11 Pro 23H2 (build 22631) x64, 8-core AMD Ryzen 7 6800H laptop CPU, 24 GB RAM, one 1920x1080 display at 115 percent scale. Two GPUs:

| GPU | Role | Driver |
|---|---|---|
| AMD Radeon(TM) Graphics (integrated) | drives the display | 31.0.12024.2005 |
| NVIDIA GeForce RTX 3050 Laptop GPU, 4 GB | render offload only, no display attached | 32.0.15.6607 |

Slint 1.19.1 (pinned with `=`), Rust 1.100.1, release build (`opt-level 3`, thin LTO), non-elevated shell.

## Method

`spikes/gpu-probe/` is a standalone Slint window with a 5,000-line `ListView`. It reads `GL_VENDOR`, `GL_RENDERER` and `GL_VERSION` through `Window::set_rendering_notifier` when the renderer is OpenGL, reads the wgpu adapter name when the renderer is Skia on Direct3D, records the first rendered frame, and scrolls the list at 40,000 px per second for 2 s, recording the gap between rendered frames (median and p95).
`spikes/gpu-probe/scripts/run-probe.ps1` runs one configuration 5 times, bounded (the probe quits itself; the script stops it after 60 s), samples the working set and the per-process counters `\GPU Process Memory(*)\Dedicated Usage` and `\GPU Engine(*)\Utilization Percentage` filtered by process id, maps each counter LUID to an adapter name through `HKLM\SOFTWARE\Microsoft\DirectX` (read only), and prints the median. Raw rows of every run are in `spikes/gpu-probe/results/runs.txt`.

Renderers, selected at run time:

| Name | Selection | Notes |
|---|---|---|
| FemtoVG (OpenGL) | `SLINT_BACKEND=winit-femtovg` | the crate default |
| Skia OpenGL | `SLINT_BACKEND=winit-skia-opengl` | |
| Skia Direct3D 12 | `SLINT_BACKEND=winit-skia` and `BackendSelector::require_d3d()` | the `renderer-skia` feature draws through wgpu on Direct3D 12 |
| Skia, no API requested | `SLINT_BACKEND=winit-skia` | see G1: falls back to CPU rendering |

Frame gaps use the rendering notifier. Skia without a requested API has no GPU surface, so it reports no frames. The first-frame time of run 1 of each set includes a cold start and is higher; medians absorb it.

## G1 Adapter in use

Median of 5 runs, no preference set, no export. The adapter is the one named by `GL_RENDERER` (OpenGL) or by wgpu (Direct3D), confirmed by the per-process counters.

| Renderer | Adapter that renders | Evidence |
|---|---|---|
| FemtoVG (OpenGL) | AMD Radeon(TM) Graphics | `GL_VENDOR=ATI Technologies Inc.`, `GL_RENDERER=AMD Radeon(TM) Graphics`, `GL_VERSION=OpenGL ES 2.0.0 OGLP-220906`; counters only on the AMD LUID |
| Skia (OpenGL) | AMD Radeon(TM) Graphics | `GL_RENDERER=AMD Radeon(TM) Graphics`, `GL_VERSION=OpenGL ES 3.0.0 OGLP-220906` |
| Skia (Direct3D 12) | AMD Radeon(TM) Graphics | wgpu `backend=Dx12 adapter=AMD Radeon(TM) Graphics device_type=IntegratedGpu` |
| Skia, no API requested | none (CPU) | Slint logs "Failed to initialize Skia wgpu surface: Unsupported WGPU backend for use with Skia: vulkan . Falling back to the next surface candidate", then `Skia renderer (skia backend software; surface: 24 bpp)`; GPU counters are 0 on all adapters |

Direct3D exists as a Skia feature in 1.19.1 (`renderer-skia` plus `require_d3d()`); FemtoVG has no Direct3D path here (its wgpu variant, `renderer-femtovg-wgpu`, was not built).

## G2 Default behaviour

With no preference and no export, all three GPU renderers render on the integrated GPU, and the process has 0 MB dedicated memory and 0 percent engine use on the NVIDIA adapter in every one of the 5 runs of each set (the Direct3D run enumerates the adapter list and shows a 0 MB instance for the NVIDIA LUID, no use). The NVIDIA GPU stays asleep. Skia selected without a graphics API does not use any GPU. The registry key `HKCU\Software\Microsoft\DirectX\UserGpuPreferences` did not exist before the runs.

## G3 Forced discrete

Per-app preference: a copy of the exe under `%TEMP%`, value name = full exe path, data `GpuPreference=2;`, value deleted after the runs (the key did not exist before and was removed too; verified that no value is left). Export: a separate binary `gpu-probe-nv` (built from the same source plus `#[unsafe(no_mangle)] #[used] pub static NvOptimusEnablement: u32 = 1;` and the link argument `/EXPORT:NvOptimusEnablement,DATA`, set only for that binary in `build.rs`). `dumpbin /exports` lists `NvOptimusEnablement` in `gpu-probe-nv.exe` and nothing in `gpu-probe.exe`. No registry value was set for the export runs.

| Method | FemtoVG (OpenGL) | Skia (OpenGL) | Skia (Direct3D 12) |
|---|---|---|---|
| Per-app `GpuPreference=2;` | works: `GL_RENDERER=NVIDIA GeForce RTX 3050 Laptop GPU/PCIe/SSE2` | works: same string | works: wgpu `adapter=NVIDIA GeForce RTX 3050 Laptop GPU device_type=DiscreteGpu` |
| `NvOptimusEnablement = 1` export | works: same string | works: same string | works: same adapter |

Both methods work for OpenGL and for Direct3D 12. Skia with no API requested still renders on the CPU, and under the per-app preference only the 6.1 MB NVIDIA presentation memory shows.

## G4 Numbers (median of 5 runs, release build)

First frame is measured from the start of `main`. Dedicated memory is the peak sampled for the process on the adapter that renders. Frame gap is during the 2 s, 5,000-line list scroll (60 Hz display, so 16.7 ms is the floor).

| Renderer and GPU | First frame | Working set | Dedicated GPU memory | Frame gap median / p95 |
|---|---|---|---|---|
| FemtoVG, AMD (default) | 473 ms | 144 MB | 3.0 MB | 16.28 / 17.33 ms |
| Skia OpenGL, AMD (default) | 190 ms | 140 MB | 6.4 MB | 16.31 / 16.90 ms |
| Skia Direct3D 12, AMD (default) | 1,288 ms | 253 MB | 2.9 MB | 16.50 / 17.48 ms |
| Skia, no API (CPU) | not reported | 49 MB | 0 | not reported |
| FemtoVG, NVIDIA (per-app) | 1,151 ms | 100 MB | 37.1 MB (+4.2 MB on AMD for presentation) | 16.35 / 16.95 ms |
| FemtoVG, NVIDIA (export) | 1,156 ms | 94 MB | 37.1 MB | 16.35 / 17.43 ms |
| Skia OpenGL, NVIDIA (per-app) | 1,197 ms | 99 MB | 38.1 MB | 16.27 / 17.05 ms |
| Skia OpenGL, NVIDIA (export) | 1,117 ms | 98 MB | 38.1 MB | 16.32 / 17.16 ms |
| Skia Direct3D 12, NVIDIA (per-app) | 1,261 ms | 168 MB | 112.2 MB | 16.50 / 17.33 ms |
| Skia Direct3D 12, NVIDIA (export) | 1,287 ms | 163 MB | 115.3 MB | 16.56 / 17.30 ms |

Engine utilization never exceeded about 3 percent on either GPU (counter resolution is about 1 s). The working set differs between GPUs because the NVIDIA driver keeps its buffers in dedicated memory instead of shared system memory.

The 5,000-line diff of `spikes/design-studio/` was not run. Its scroll proof needs synthetic mouse-wheel input and the foreground on the interactive desktop, and it compiles only FemtoVG and the software renderer, so it cannot compare Skia. The probe's 5,000-line list is the stand-in; it measures the same quantity (frame gap while scrolling 5,000 text rows).

## G5 Recommendation

- Decision: AMS uses the default GPU choice of Windows, which on a hybrid laptop is the integrated GPU, because it renders at the display refresh rate (median gap 16.3 ms, p95 17.3 ms), starts 2.4 times faster than on the NVIDIA GPU (473 ms against 1,151 ms for FemtoVG) and leaves the discrete GPU asleep (battery use was not measured). Rendering a text and list interface needs no discrete GPU: the frame gap is identical on both.
- The product must never export `NvOptimusEnablement` or `AmdPowerXpressRequestHighPerformance` from the default build. The export forces the NVIDIA GPU for every user, wakes it, and costs 0.7 s of start time and 37 to 115 MB of NVIDIA dedicated memory for no visible gain. The `gpu-probe-nv` binary exists only to prove the export works.
- The product does not need code for GPU selection. Document the Windows per-app setting for users who want it (Settings > System > Display > Graphics > AgentMindStudio > Options > High performance or Power saving). Both the per-app setting and a user's own driver profile override the default, and all renderers follow them.
- If a Skia renderer is ever added, request the graphics API explicitly (`require_opengl()` or `require_d3d()`); selecting `skia` without one silently renders on the CPU on the reference host because wgpu picks the Vulkan backend, which Skia rejects.
- AMS-D34 (FemtoVG default) still holds. On this hybrid host FemtoVG (OpenGL) renders on the integrated GPU with the same frame pacing as Skia; see the note below.

Note on AMS-D34: FemtoVG first frame is 473 ms against Skia OpenGL 190 ms, and its working set (144 MB) matches Skia OpenGL (140 MB) in this probe. Both render on the same GPU and reach the display refresh rate, so the hybrid-GPU result does not favour either renderer. The earlier P1.1 to P1.3 findings (exe size, working set, no measured gain) remain the basis of AMS-D34; the first-frame gap is a point to re-measure in the SPK-1 renderer comparison.

## Reproduce

```powershell
cd spikes/gpu-probe
cargo build --release                 # gpu-probe.exe and gpu-probe-nv.exe
cd scripts
.\run-probe.ps1 -Exe ..\target\release\gpu-probe.exe -Backend winit-femtovg -Runs 5
.\run-probe.ps1 -Exe ..\target\release\gpu-probe.exe -Backend winit-skia -Api d3d -Runs 5
```

For the per-app preference, copy the exe under `%TEMP%`, add `HKCU\Software\Microsoft\DirectX\UserGpuPreferences` value `<full exe path>` = `GpuPreference=2;`, run, and delete the value. Run `cargo clean` afterwards (the build is 2.4 GB).

