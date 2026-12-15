// Probe program for SPK-1 and SPK-9. Not yet built: toolchain absent on the research machine.
// Release builds use the Windows GUI subsystem so no console window opens (Slint Windows guide).
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use slint::{ModelRc, SharedString, StandardListViewItem, StyledText, VecModel};

slint::include_modules!();

fn main() -> Result<(), slint::PlatformError> {
    let ui = MainWindow::new()?;

    // Probe 1: scale factor and window state values the app would persist.
    // The scale factor is only meaningful after the window is shown; a real app reads it again
    // from a callback or timer. Here it is set once before show and printed in the info line.
    ui.set_info_text(
        format!(
            "scale factor before show: {:.2} (read again after show in the proof procedure)",
            ui.window().scale_factor()
        )
        .into(),
    );

    // Probe 2: list model for StandardListView.
    let items: Vec<StandardListViewItem> = (1..=2000)
        .map(|i| {
            let mut item = StandardListViewItem::default();
            item.text = SharedString::from(format!("item {i}"));
            item
        })
        .collect();
    ui.set_list_items(ModelRc::new(VecModel::from(items)));

    // Probe 3: runtime Markdown. Headings are rejected by StyledText::from_markdown in 1.19.1,
    // so the app must transform them (for example to bold text) before calling it.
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

    // Probe 4: close request. HideWindow is the default; the callback shows where a
    // hide-to-tray or unsaved-changes prompt would plug in.
    ui.window().on_close_requested(|| slint::CloseRequestResponse::HideWindow);

    ui.on_copy_clicked(|| {
        // Clipboard probe goes here in the proof procedure (arboard 3.7.0, see SPK-1 document).
        println!("copy clicked");
    });
    ui.on_open_dialog_clicked(|| {
        // File dialog probe goes here in the proof procedure (rfd 0.18.0, see SPK-1 document).
        println!("open dialog clicked");
    });
    ui.on_quit_clicked(|| {
        slint::quit_event_loop().unwrap();
    });

    ui.run()
}
