// Probe program for SPK-1 and SPK-9: minimal Slint window with About dialog, theme toggle,
// live-region trigger, and measurement hooks driven by environment variables.
//   HELLO_METRICS_FILE   append one line per metric (the release build has no console)
//   HELLO_AUTOEXIT_MS    quit the event loop after this many milliseconds (timing runs)
// Release builds use the Windows GUI subsystem so no console window opens (Slint Windows guide).
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::cell::Cell;
use std::io::Write;
use std::rc::Rc;
use std::time::{Duration, Instant};

use slint::{ComponentHandle, ModelRc, SharedString, StandardListViewItem, StyledText, VecModel};

slint::include_modules!();

fn metric(line: &str) {
    if let Ok(path) = std::env::var("HELLO_METRICS_FILE") {
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
            let _ = writeln!(f, "{line}");
        }
    }
}

fn main() -> Result<(), slint::PlatformError> {
    let t0 = Instant::now();
    let ui = MainWindow::new()?;
    metric(&format!("window_created_ms={}", t0.elapsed().as_millis()));

    // Probe: first rendered frame. Only GL-based renderers accept a rendering notifier;
    // the software renderer returns an error, which is itself a renderer indicator.
    let first = Rc::new(Cell::new(false));
    let weak = ui.as_weak();
    let f2 = first.clone();
    match ui.window().set_rendering_notifier(move |state, _api| {
        if let slint::RenderingState::AfterRendering = state {
            if !f2.replace(true) {
                let scale = weak.upgrade().map(|u| u.window().scale_factor()).unwrap_or(0.0);
                metric(&format!(
                    "first_frame_ms={} scale_factor={scale:.2}",
                    t0.elapsed().as_millis()
                ));
            }
        }
    }) {
        Ok(()) => metric("rendering_notifier=installed (GL-based renderer)"),
        Err(e) => metric(&format!("rendering_notifier=unsupported ({e:?})")),
    }

    ui.set_info_text(
        format!("scale factor before show: {:.2}", ui.window().scale_factor()).into(),
    );

    // List model for StandardListView.
    let items: Vec<StandardListViewItem> = (1..=2000)
        .map(|i| {
            let mut item = StandardListViewItem::default();
            item.text = SharedString::from(format!("item {i}"));
            item
        })
        .collect();
    ui.set_list_items(ModelRc::new(VecModel::from(items)));

    // Runtime Markdown. Headings are rejected by StyledText::from_markdown in 1.19.1,
    // so the app must transform them before calling it.
    let md = "**bold**, *italic*, `code`, ~~gone~~, <u>underline</u>\n\n\
              * list item one\n* list item two\n\n[a link](https://example.invalid/)";
    match StyledText::from_markdown(md) {
        Ok(styled) => ui.set_preview(styled),
        Err(e) => ui.set_preview(StyledText::from_plain_text(&format!("markdown error: {e}"))),
    }
    match StyledText::from_markdown("# heading") {
        Ok(_) => ui.set_status_text("unexpected: heading accepted".into()),
        Err(e) => ui.set_status_text(format!("heading result (expected error): {e}").into()),
    }

    ui.window().on_close_requested(|| slint::CloseRequestResponse::HideWindow);

    // About dialog: AboutSlint widget (Royalty-free licence attribution).
    let about = AboutWindow::new()?;
    {
        let about_weak = about.as_weak();
        about.on_close_clicked(move || {
            if let Some(a) = about_weak.upgrade() {
                let _ = a.hide();
            }
        });
        let about_weak = about.as_weak();
        ui.on_about_clicked(move || {
            if let Some(a) = about_weak.upgrade() {
                let _ = a.show();
            }
        });
    }

    // Live region trigger: each click writes a new status text.
    let counter = Rc::new(Cell::new(0u32));
    {
        let weak = ui.as_weak();
        ui.on_status_clicked(move || {
            counter.set(counter.get() + 1);
            if let Some(u) = weak.upgrade() {
                u.set_status_text(format!("status update number {}", counter.get()).into());
            }
        });
    }

    ui.on_copy_clicked(|| {});
    ui.on_open_dialog_clicked(|| {});
    ui.on_quit_clicked(|| {
        slint::quit_event_loop().unwrap();
    });

    // Scale factor after show (the value before show is the default for the first monitor).
    let weak = ui.as_weak();
    slint::Timer::single_shot(Duration::from_millis(300), move || {
        if let Some(u) = weak.upgrade() {
            let w = u.window();
            let sf = w.scale_factor();
            let size = w.size();
            metric(&format!(
                "after_show scale_factor={sf:.2} physical_size={}x{}",
                size.width, size.height
            ));
            u.set_info_text(format!("scale factor: {sf:.2}, physical {}x{}", size.width, size.height).into());
        }
    });

    if let Ok(ms) = std::env::var("HELLO_AUTOEXIT_MS") {
        if let Ok(ms) = ms.parse::<u64>() {
            slint::Timer::single_shot(Duration::from_millis(ms), || {
                let _ = slint::quit_event_loop();
            });
        }
    }

    let r = ui.run();
    metric(&format!("event_loop_returned_ms={}", t0.elapsed().as_millis()));
    r
}
