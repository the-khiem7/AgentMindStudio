// Hybrid-GPU probe. Environment variables:
//   PROBE_METRICS_FILE  append one line per metric (the release build has no console)
//   PROBE_SCROLL_MS     scroll the 5,000-line list for this long, starting 3 s after the first frame
//   PROBE_EXIT_MS       quit this many milliseconds after the scroll ends (default 1500)
slint::include_modules!();

use std::cell::{Cell, RefCell};
use std::ffi::{CStr, c_void};
use std::io::Write;
use std::rc::Rc;
use std::time::{Duration, Instant};

fn metric(line: &str) {
    if let Ok(path) = std::env::var("PROBE_METRICS_FILE") {
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
            let _ = writeln!(f, "{line}");
        }
    }
}

unsafe fn gl_string(get: &dyn Fn(&CStr) -> *const c_void, name: u32) -> String {
    let f = get(c"glGetString");
    if f.is_null() {
        return "(glGetString missing)".into();
    }
    let f: extern "system" fn(u32) -> *const std::ffi::c_char = unsafe { std::mem::transmute(f) };
    let p = f(name);
    if p.is_null() { "(null)".into() } else { unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned() }
}

pub fn run() -> Result<(), slint::PlatformError> {
    use slint::ComponentHandle;
    let t0 = Instant::now();
    metric(&format!("pid={} backend_env={:?}", std::process::id(), std::env::var("SLINT_BACKEND").ok()));
    // PROBE_API=d3d|vulkan|opengl asks Slint for that graphics API with the Skia renderer.
    if let Ok(api) = std::env::var("PROBE_API") {
        let sel = slint::BackendSelector::new().backend_name("winit".into()).renderer_name("skia".into());
        let sel = match api.as_str() { "d3d" => sel.require_d3d(), "vulkan" => sel.require_vulkan(), _ => sel.require_opengl() };
        sel.select()?;
    }
    let ui = ProbeWindow::new()?;
    metric(&format!("window_created_ms={}", t0.elapsed().as_millis()));
    let lines: Vec<slint::SharedString> =
        (1..=5000).map(|i| format!("{i:5}  @@ line {i}: the quick brown fox jumps over the lazy dog").into()).collect();
    ui.set_lines(slint::ModelRc::new(slint::VecModel::from(lines)));

    let frames: Rc<RefCell<Vec<Instant>>> = Rc::new(RefCell::new(Vec::new()));
    let first = Rc::new(Cell::new(false));
    let f2 = frames.clone();
    let fr = first.clone();
    let notifier = ui.window().set_rendering_notifier(move |state, api| {
        match state {
            slint::RenderingState::RenderingSetup => {
                if let slint::GraphicsAPI::NativeOpenGL { get_proc_address } = api {
                    // GL_VENDOR 0x1F00, GL_RENDERER 0x1F01, GL_VERSION 0x1F02
                    unsafe {
                        metric(&format!("GL_VENDOR={}", gl_string(get_proc_address, 0x1F00)));
                        metric(&format!("GL_RENDERER={}", gl_string(get_proc_address, 0x1F01)));
                        metric(&format!("GL_VERSION={}", gl_string(get_proc_address, 0x1F02)));
                    }
                } else if let slint::GraphicsAPI::WGPU30 { device, .. } = api {
                    let i = device.adapter_info();
                    metric(&format!("graphics_api=wgpu backend={:?} adapter={} device_type={:?} driver={}", i.backend, i.name, i.device_type, i.driver_info));
                } else {
                    metric(&format!("graphics_api={api:?}"));
                }
            }
            slint::RenderingState::AfterRendering => {
                if !fr.replace(true) {
                    metric(&format!("first_frame_ms={}", t0.elapsed().as_millis()));
                }
                f2.borrow_mut().push(Instant::now());
            }
            _ => {}
        }
    });
    match notifier {
        Ok(()) => metric("rendering_notifier=installed"),
        Err(e) => metric(&format!("rendering_notifier=unsupported ({e:?})")),
    }

    let scroll_ms: u64 = std::env::var("PROBE_SCROLL_MS").ok().and_then(|v| v.parse().ok()).unwrap_or(0);
    let exit_ms: u64 = std::env::var("PROBE_EXIT_MS").ok().and_then(|v| v.parse().ok()).unwrap_or(1500);
    let timer = slint::Timer::default();
    let weak = ui.as_weak();
    let f3 = frames.clone();
    let start = Rc::new(Cell::new(None::<Instant>));
    let gap_from = Rc::new(Cell::new(0usize));
    // Poll every 4 ms; after the first frame plus 3 s, advance the viewport by wall-clock time.
    // 5,000 rows of about 17 px is 85,000 px; the sweep covers roughly 40,000 px per second.
    let (st, gf) = (start.clone(), gap_from.clone());
    let t_after_first = Rc::new(Cell::new(None::<Instant>));
    timer.start(slint::TimerMode::Repeated, Duration::from_millis(4), move || {
        let Some(ui) = weak.upgrade() else { return };
        // Renderers without a rendering notifier (Skia on Direct3D) never report a frame: run the schedule on wall-clock time.
        if t_after_first.get().is_none() && t0.elapsed() > Duration::from_secs(2) && f3.borrow().is_empty() {
            metric("no_frames_reported=true");
            t_after_first.set(Some(Instant::now()));
        }
        if t_after_first.get().is_none() {
            if let Some(&t) = f3.borrow().first() {
                t_after_first.set(Some(t));
            }
            return;
        }
        let since = t_after_first.get().unwrap().elapsed();
        if scroll_ms > 0 && since >= Duration::from_secs(3) && st.get().is_none() {
            st.set(Some(Instant::now()));
            gf.set(f3.borrow().len());
        }
        if let Some(s) = st.get() {
            let e = s.elapsed().as_millis() as u64;
            if e <= scroll_ms {
                ui.set_scroll_y(-((e as f32 * 40.0) % 80000.0));
            } else if e > scroll_ms + exit_ms {
                let fs = f3.borrow();
                let mut gaps: Vec<f64> = fs[gf.get()..].windows(2).map(|w| (w[1] - w[0]).as_secs_f64() * 1000.0).collect();
                gaps.sort_by(|a, b| a.partial_cmp(b).unwrap());
                if !gaps.is_empty() {
                    let med = gaps[gaps.len() / 2];
                    let p95 = gaps[(gaps.len() * 95 / 100).min(gaps.len() - 1)];
                    metric(&format!("scroll_frames={} gap_median_ms={med:.2} gap_p95_ms={p95:.2} gap_max_ms={:.2}", gaps.len() + 1, gaps[gaps.len() - 1]));
                }
                let _ = slint::quit_event_loop();
            }
        } else if scroll_ms == 0 && since >= Duration::from_secs(3) {
            let _ = slint::quit_event_loop();
        }
    });
    ui.show()?;
    let r = slint::run_event_loop();
    metric(&format!("event_loop_returned_ms={}", t0.elapsed().as_millis()));
    r
}










