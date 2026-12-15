// Headless harness: the Slint testing backend with the software renderer. No window is created, no
// operating-system input is sent and nothing takes the foreground. Layout, key handling, the
// accessibility tree and snapshots all run in the test process.
use crate::gallery::Config;
use crate::AppWindow;
use i_slint_backend_testing::{AccessibleRole, ElementHandle, ElementRoot, TestingBackend, TestingBackendOptions};
use i_slint_core::accessibility::AccessibleStringProperty;
use i_slint_core::item_tree::ParentItemTraversalMode;
use i_slint_core::window::WindowInner;
use slint::platform::{Key, WindowEvent};
use slint::{ComponentHandle, SharedString};
use std::cell::Cell;
use std::ops::ControlFlow;
use std::time::Duration;

thread_local! { static INIT: Cell<bool> = const { Cell::new(false) }; }

/// Installs the testing platform for this thread (once). Mock time, no event loop, software renderer
/// with the system fonts, so text metrics match what the software renderer draws.
pub fn init() {
    INIT.with(|done| {
        if !done.get() {
            done.set(true);
            slint::platform::set_platform(Box::new(TestingBackend::new(TestingBackendOptions {
                mock_time: true,
                threading: false,
                renderer_name: Some("software".into()),
            })))
            .expect("platform already initialised on this thread");
        }
    });
}

/// Advances the mock clock so animations (sheet slide 220 ms, badge 160 ms) finish, then lets timers run.
pub fn settle() {
    i_slint_backend_testing::mock_elapsed_time(Duration::from_millis(600));
    slint::platform::update_timers_and_animations();
}

/// Creates the gallery window with `cfg`, shows it on the testing backend and lets animations finish.
pub fn open(cfg: &Config) -> AppWindow {
    init();
    let ui = AppWindow::new().expect("create window");
    cfg.apply(&ui);
    ui.show().expect("show");
    let w = ui.window();
    w.dispatch_event(WindowEvent::ScaleFactorChanged { scale_factor: cfg.scale_factor });
    w.dispatch_event(WindowEvent::WindowActiveChanged(true));
    // Slint 1.19.1 testing backend: with a scale factor other than 1 the snapshot buffer is sized from the unscaled
    // size and the software renderer panics ("buffer ... is too small to handle a window of size ..."). Layout,
    // keys and the accessibility tree work at any scale factor; snapshots only at 1.0 (see results.md, proof 7.1).
    w.set_size(slint::LogicalSize::new(cfg.size.0, cfg.size.1));
    settle();
    ui
}

/// Renders the window into a buffer with the software renderer (no window shown).
pub fn snapshot(ui: &AppWindow) -> slint::SharedPixelBuffer<slint::Rgba8Pixel> {
    ui.window().take_snapshot().expect("snapshot")
}

pub fn save_png(ui: &AppWindow, path: &std::path::Path) -> (u32, u32, u64) {
    let buf = snapshot(ui);
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).expect("create output directory");
    }
    image::save_buffer(path, buf.as_bytes(), buf.width(), buf.height(), image::ColorType::Rgba8).expect("save png");
    (buf.width(), buf.height(), std::fs::metadata(path).map(|m| m.len()).unwrap_or(0))
}

// ---- keys -------------------------------------------------------------------------------------

fn send(ui: &AppWindow, mods: &[Key], text: impl Into<SharedString>) {
    let w = ui.window();
    let text: SharedString = text.into();
    for m in mods {
        w.dispatch_event(WindowEvent::KeyPressed { text: (*m).into() });
    }
    w.dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
    w.dispatch_event(WindowEvent::KeyReleased { text });
    for m in mods.iter().rev() {
        w.dispatch_event(WindowEvent::KeyReleased { text: (*m).into() });
    }
    settle();
}

/// One key (or one typed character) with no modifier.
pub fn key(ui: &AppWindow, k: Key) {
    send(ui, &[], k);
}
pub fn space(ui: &AppWindow) {
    send(ui, &[], " ");
}
pub fn tab(ui: &AppWindow) {
    send(ui, &[], Key::Tab);
}
pub fn shift_tab(ui: &AppWindow) {
    send(ui, &[Key::Shift], Key::Tab);
}
pub fn ctrl(ui: &AppWindow, k: Key) {
    send(ui, &[Key::Control], k);
}

// ---- focus ------------------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Focus {
    pub role: String,
    pub label: String,
}

impl std::fmt::Display for Focus {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} | {}", self.role, self.label)
    }
}

/// The focused element as a screen reader sees it: the nearest accessible element at or above the
/// item that holds keyboard focus. `None` when nothing has focus.
pub fn focused(ui: &AppWindow) -> Option<Focus> {
    let inner = WindowInner::from_pub(ui.window());
    let mut item = inner.focus_item.borrow().upgrade()?;
    loop {
        let role = item.accessible_role();
        if role != AccessibleRole::None {
            let label = item.accessible_string_property(AccessibleStringProperty::Label).unwrap_or_default();
            return Some(Focus { role: format!("{role:?}"), label: label.to_string() });
        }
        item = item.parent_item(ParentItemTraversalMode::StopAtPopups)?;
    }
}

pub fn focus_label(ui: &AppWindow) -> String {
    focused(ui).map(|f| f.label).unwrap_or_else(|| "(none)".into())
}

/// Presses Tab until the focused label contains `needle`; returns the number of presses, or `None`
/// when `max` presses did not reach it.
pub fn tab_to(ui: &AppWindow, needle: &str, max: usize) -> Option<usize> {
    for n in 0..=max {
        if focus_label(ui).contains(needle) {
            return Some(n);
        }
        tab(ui);
    }
    None
}

// ---- tree -------------------------------------------------------------------------------------

pub fn all(ui: &AppWindow) -> Vec<ElementHandle> {
    let mut out = Vec::new();
    ui.root_element().visit_descendants(|e: ElementHandle| {
        out.push(e);
        ControlFlow::<()>::Continue(())
    });
    out
}

/// First element whose accessible label equals `label`.
pub fn find(ui: &AppWindow, label: &str) -> Option<ElementHandle> {
    ElementHandle::find_by_accessible_label(ui, label).next()
}

/// First element whose accessible label starts with `prefix`.
pub fn find_prefix(ui: &AppWindow, prefix: &str) -> Option<ElementHandle> {
    all(ui).into_iter().find(|e| e.accessible_label().is_some_and(|l| l.starts_with(prefix)))
}

pub fn role_of(e: &ElementHandle) -> String {
    e.accessible_role().map(|r| format!("{r:?}")).unwrap_or_else(|| "None".into())
}

/// Elements below `root` (all of them, with their role and label), for tree dumps.
pub fn descendants(root: &ElementHandle) -> Vec<ElementHandle> {
    let mut out = Vec::new();
    root.visit_descendants(|e| {
        out.push(e);
        ControlFlow::<()>::Continue(())
    });
    out
}
