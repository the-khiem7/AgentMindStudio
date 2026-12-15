// Minimal host that only opens the gallery window. No product logic lives here.
// Environment switches used by the proof procedure (docs/spikes/spk-10-slint-design/proofs.md):
//   AMS_GALLERY_HC    = 1                          high-contrast token set
//   AMS_GALLERY_ROUTE = overview | clients | inventory | coverage | compare | plan | skills |
//                       activity | settings | raw | instructions
//   AMS_GALLERY_STATE = ready | loading | empty | error | busy | conflict | stale
//   AMS_GALLERY_SCHEME = dark | light            force the colour set (default: follow the system)
//   AMS_GALLERY_SHEET  = apply | restore | confirm-link | confirm-remove | about   open a sheet
//   AMS_GALLERY_PHASE  = 0..3                    apply sheet phase (review, applying, done, failed and restored)
//   AMS_GALLERY_SIZE   = <w>x<h>                 logical window size (default 1280x800)
//   AMS_GALLERY_SHOT   = <file.png>              save a snapshot after the first frames, print the scale factor, quit
//   AMS_GALLERY_MODE   = standard                start in Standard mode
//   AMS_GALLERY_TEXT_SCALE = <f>                 override the Windows text size factor
//   AMS_GALLERY_DIFF_LINES = <n>                 replace the sample raw diff by n synthetic lines (proof 7.5)
//   AMS_GALLERY_FRAMES = 1                       record frame times, print them when the window closes
//   AMS_GALLERY_QUIT_AFTER = <seconds>           close the window after this time
slint::include_modules!();

mod host;

fn main() -> Result<(), slint::PlatformError> {
    let ui = AppWindow::new()?;
    let nav = ui.global::<Nav>();
    let tokens = ui.global::<Tokens>();

    match std::env::var("AMS_GALLERY_SCHEME").as_deref() {
        Ok("light") => tokens.set_scheme_override(1),
        Ok("dark") => tokens.set_scheme_override(2),
        _ => {}
    }
    // Windows accessibility settings (A11Y-7): contrast theme, animation effects, text size.
    let sys = host::read_settings();
    println!("host: high_contrast={} animations={} text_scale={:.2}", sys.high_contrast, sys.animations, sys.text_scale);
    if sys.high_contrast || std::env::var("AMS_GALLERY_HC").as_deref() == Ok("1") {
        tokens.set_high_contrast(true);
    }
    tokens.set_reduce_motion(!sys.animations);
    tokens.set_text_scale(
        std::env::var("AMS_GALLERY_TEXT_SCALE").ok().and_then(|v| v.parse().ok()).unwrap_or(sys.text_scale),
    );
    // AMS_GALLERY_FONT = <family> puts one family on every text token (font fallback probe, proof 6.5)
    if let Ok(f) = std::env::var("AMS_GALLERY_FONT") {
        tokens.set_font_ui(f.clone().into());
        tokens.set_font_head(f.clone().into());
        tokens.set_font_mono(f.into());
    }
    if let Some(n) = std::env::var("AMS_GALLERY_DIFF_LINES").ok().and_then(|v| v.parse::<usize>().ok()) {
        ui.global::<Sample>().set_raw_lines(host::synthetic_diff(n));
    }
    nav.set_route(match std::env::var("AMS_GALLERY_ROUTE").as_deref() {
        Ok("clients") => Route::Clients,
        Ok("inventory") => Route::Inventory,
        Ok("coverage") => Route::Coverage,
        Ok("compare") => Route::Compare,
        Ok("plan") => Route::Plan,
        Ok("skills") => Route::Skills,
        Ok("activity") => Route::Activity,
        Ok("settings") => Route::Settings,
        Ok("raw") => Route::Raw,
        Ok("instructions") => Route::Instructions,
        _ => Route::Overview,
    });
    nav.set_page_state(match std::env::var("AMS_GALLERY_STATE").as_deref() {
        Ok("loading") => PageState::Loading,
        Ok("empty") => PageState::Empty,
        Ok("error") => PageState::Error,
        Ok("busy") => PageState::Busy,
        Ok("conflict") => PageState::Conflict,
        Ok("stale") => PageState::Stale,
        _ => PageState::Ready,
    });
    if std::env::var("AMS_GALLERY_MODE").as_deref() == Ok("standard") {
        nav.set_read_only(false);
    }
    nav.set_phase(std::env::var("AMS_GALLERY_PHASE").ok().and_then(|v| v.parse().ok()).unwrap_or(0));
    match std::env::var("AMS_GALLERY_SHEET").as_deref() {
        Ok("apply") => nav.set_sheet(SheetKind::Apply),
        Ok("restore") => nav.set_sheet(SheetKind::Restore),
        Ok("confirm-link") => nav.set_sheet(SheetKind::ConfirmLink),
        Ok("confirm-remove") => nav.set_sheet(SheetKind::ConfirmRemove),
        Ok("about") => nav.set_sheet(SheetKind::About),
        _ => {}
    }
    ui.invoke_apply_scheme();
    if let Ok(size) = std::env::var("AMS_GALLERY_SIZE") {
        if let Some((w, h)) = size.split_once('x') {
            if let (Ok(w), Ok(h)) = (w.parse::<f32>(), h.parse::<f32>()) {
                ui.window().set_size(slint::LogicalSize::new(w, h));
            }
        }
    }

    if let Ok(path) = std::env::var("AMS_GALLERY_SHOT") {
        ui.show()?;
        let weak = ui.as_weak();
        slint::Timer::single_shot(std::time::Duration::from_millis(900), move || {
            if let Some(ui) = weak.upgrade() {
                let buf = ui.window().take_snapshot().expect("snapshot");
                println!("scale_factor={} snapshot={}x{}", ui.window().scale_factor(), buf.width(), buf.height());
                image::save_buffer(&path, buf.as_bytes(), buf.width(), buf.height(), image::ColorType::Rgba8)
                    .expect("save png");
            }
            slint::quit_event_loop().ok();
        });
        return slint::run_event_loop();
    }

    let frames = std::rc::Rc::new(std::cell::RefCell::new(Vec::<std::time::Instant>::new()));
    if std::env::var("AMS_GALLERY_FRAMES").as_deref() == Ok("1") {
        let f = frames.clone();
        ui.window()
            .set_rendering_notifier(move |state, _| {
                if let slint::RenderingState::AfterRendering = state {
                    f.borrow_mut().push(std::time::Instant::now());
                }
            })
            .map_err(|e| slint::PlatformError::Other(format!("rendering notifier: {e:?}")))?;
    }
    let quit_timer = slint::Timer::default();
    if let Some(secs) = std::env::var("AMS_GALLERY_QUIT_AFTER").ok().and_then(|v| v.parse::<f32>().ok()) {
        quit_timer.start(slint::TimerMode::SingleShot, std::time::Duration::from_secs_f32(secs), || {
            slint::quit_event_loop().ok();
        });
    }
    ui.show()?;
    // right after show() the window still reports 1.0; the real factor arrives with the first frames
    println!("scale_factor_at_show={}", ui.window().scale_factor());
    let weak = ui.as_weak();
    slint::Timer::single_shot(std::time::Duration::from_millis(500), move || {
        if let Some(ui) = weak.upgrade() {
            println!("scale_factor_after_500ms={}", ui.window().scale_factor());
        }
    });
    slint::run_event_loop()?;
    host::print_frame_stats(&frames.borrow());
    Ok(())
}
