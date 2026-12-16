//! Headless harness: the Slint testing backend with the software renderer. No window is created, no
//! operating-system input is sent and nothing takes the foreground. Layout, key handling, the
//! accessibility tree and snapshots all run inside the test process.

use super::fake::{Behavior, FakeService};
use crate::AppWindow;
use crate::controller::{Controller, Runner};
use crate::generated::{Actions, FocusProbe, Nav, PageState, Route, SheetKind, Store, Tokens};
use i_slint_backend_testing::{
    AccessibleRole, ElementHandle, ElementRoot, TestingBackend, TestingBackendOptions,
};
use slint::platform::{Key, WindowEvent};
use slint::{ComponentHandle, SharedString};
use std::cell::Cell;
use std::collections::VecDeque;
use std::ops::ControlFlow;
use std::sync::{Arc, Mutex};
use std::time::Duration;

thread_local! { static INIT: Cell<bool> = const { Cell::new(false) }; }

/// Installs the testing platform for this thread (once): mock time, no event loop, software renderer.
pub(crate) fn init() {
    INIT.with(|done| {
        if !done.get() {
            done.set(true);
            let platform = TestingBackend::new(TestingBackendOptions {
                mock_time: true,
                threading: false,
                renderer_name: Some("software".into()),
            });
            slint::platform::set_platform(Box::new(platform))
                .expect("the testing platform is installed once per thread");
        }
    });
}

/// Advances the mock clock so animations (sheet 220 ms, badge 160 ms) and the 60 ms focus timer finish.
pub(crate) fn settle() {
    i_slint_backend_testing::mock_elapsed_time(Duration::from_millis(600));
    slint::platform::update_timers_and_animations();
}

/// Runs a service call inline, so one `settle` completes a load.
pub(crate) struct InlineRunner;

impl Runner for InlineRunner {
    fn submit(
        &self,
        work: Box<dyn FnOnce() -> crate::controller::Reply + Send>,
        done: Box<dyn FnOnce(crate::controller::Reply) + Send>,
    ) {
        done(work());
    }
}

type Held = (
    crate::controller::Reply,
    Box<dyn FnOnce(crate::controller::Reply) + Send>,
);

/// Holds service calls until the test lets them finish, to look at the busy and loading states.
#[derive(Default)]
pub(crate) struct ManualRunner {
    queue: Mutex<VecDeque<Held>>,
}

impl ManualRunner {
    /// Delivers every held reply.
    pub(crate) fn run_all(&self) {
        loop {
            let next = self.queue.lock().expect("queue lock").pop_front();
            match next {
                Some((reply, done)) => done(reply),
                None => break,
            }
        }
    }
}

impl Runner for ManualRunner {
    fn submit(
        &self,
        work: Box<dyn FnOnce() -> crate::controller::Reply + Send>,
        done: Box<dyn FnOnce(crate::controller::Reply) + Send>,
    ) {
        // The call itself runs now (the fake is instant); only the delivery to the UI waits.
        let reply = work();
        self.queue
            .lock()
            .expect("queue lock")
            .push_back((reply, done));
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ColorSet {
    Dark,
    Light,
    HighContrast,
}

/// The configuration a test opens the window with.
#[derive(Clone, Debug)]
pub(crate) struct Config {
    pub route: Route,
    pub set: ColorSet,
    pub size: (f32, f32),
    pub text_scale: f32,
    /// Letter spacing in px, line-height factor, spacing scale.
    pub spacing: (f32, f32, f32),
}

impl Default for Config {
    fn default() -> Self {
        Config {
            route: Route::Overview,
            set: ColorSet::Dark,
            size: (1280.0, 800.0),
            text_scale: 1.0,
            spacing: (0.0, 1.0, 1.0),
        }
    }
}

/// WCAG 1.4.12 values: letter spacing 0.12 x the largest text token (20 px title), line height 1.5, spacing scale 2.
pub(crate) const WCAG_SPACING: (f32, f32, f32) = (2.4, 1.5, 2.0);

pub(crate) struct Rig {
    pub ui: AppWindow,
    pub svc: Arc<FakeService>,
}

impl Rig {
    pub(crate) fn open(behavior: Behavior, cfg: &Config) -> Rig {
        Self::open_with(behavior, cfg, Arc::new(InlineRunner))
    }

    pub(crate) fn open_with(behavior: Behavior, cfg: &Config, runner: Arc<dyn Runner>) -> Rig {
        init();
        let svc = Arc::new(FakeService::with(behavior));
        let ui = AppWindow::new().expect("create the window");
        let tokens = ui.global::<Tokens>();
        tokens.set_high_contrast(cfg.set == ColorSet::HighContrast);
        tokens.set_scheme_override(if cfg.set == ColorSet::Light { 1 } else { 2 });
        tokens.set_text_scale(cfg.text_scale);
        tokens.set_letter(cfg.spacing.0);
        tokens.set_line_factor(cfg.spacing.1);
        tokens.set_space_scale(cfg.spacing.2);
        ui.invoke_apply_scheme();
        ui.global::<Nav>().set_route(cfg.route);
        Controller::install(&ui, svc.clone(), runner);
        // the theme comes from the settings reply; keep the colour set of the test
        tokens.set_scheme_override(if cfg.set == ColorSet::Light { 1 } else { 2 });
        ui.invoke_apply_scheme();
        ui.show().expect("show on the testing backend");
        let w = ui.window();
        w.dispatch_event(WindowEvent::WindowActiveChanged(true));
        w.set_size(slint::LogicalSize::new(cfg.size.0, cfg.size.1));
        let rig = Rig { ui, svc };
        settle();
        rig
    }

    pub(crate) fn nav(&self) -> Nav<'_> {
        self.ui.global::<Nav>()
    }

    pub(crate) fn store(&self) -> Store<'_> {
        self.ui.global::<Store>()
    }

    /// Forces one page state on the page of the current route (the pages read their state from `Store`).
    pub(crate) fn force_state(&self, st: PageState) {
        let s = self.store();
        s.set_overview_state(st);
        s.set_inventory_state(st);
        s.set_coverage_state(st);
        s.set_settings_state(st);
        s.set_raw_state(st);
        settle();
    }

    pub(crate) fn go(&self, r: Route) {
        self.nav().set_route(r);
        settle();
    }

    /// Opens the detail of the second inventory row (primary-alias) and then its redacted raw view.
    pub(crate) fn open_raw(&self) {
        self.go(Route::Inventory);
        let a = self.ui.global::<Actions>();
        a.invoke_open_node(1);
        a.invoke_open_raw();
        settle();
    }

    pub(crate) fn about(&self) {
        self.nav().set_sheet(SheetKind::About);
        settle();
    }
}

// ---- keys -----------------------------------------------------------------------------------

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

pub(crate) fn key(ui: &AppWindow, k: Key) {
    send(ui, &[], k);
}
pub(crate) fn space(ui: &AppWindow) {
    send(ui, &[], " ");
}
pub(crate) fn tab(ui: &AppWindow) {
    send(ui, &[], Key::Tab);
}
pub(crate) fn shift_tab(ui: &AppWindow) {
    send(ui, &[Key::Shift], Key::Tab);
}
pub(crate) fn ctrl(ui: &AppWindow, k: Key) {
    send(ui, &[Key::Control], k);
}

// ---- tree and focus --------------------------------------------------------------------------

pub(crate) fn all(ui: &AppWindow) -> Vec<ElementHandle> {
    let mut out = Vec::new();
    ui.root_element().visit_descendants(|e: ElementHandle| {
        out.push(e);
        ControlFlow::<()>::Continue(())
    });
    out
}

pub(crate) fn find(ui: &AppWindow, label: &str) -> Option<ElementHandle> {
    ElementHandle::find_by_accessible_label(ui, label).next()
}

pub(crate) fn find_prefix(ui: &AppWindow, prefix: &str) -> Option<ElementHandle> {
    all(ui)
        .into_iter()
        .find(|e| e.accessible_label().is_some_and(|l| l.starts_with(prefix)))
}

pub(crate) fn role_of(e: &ElementHandle) -> String {
    e.accessible_role()
        .map(|r| format!("{r:?}"))
        .unwrap_or_else(|| "None".into())
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Focus {
    pub role: String,
    pub label: String,
}

impl std::fmt::Display for Focus {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} | {}", self.role, self.label)
    }
}

/// The accessible element that holds keyboard focus. The Slint testing API cannot read the focus
/// item, so every focus stop writes its accessible label to `FocusProbe`; the role comes from the
/// first element with that label. `None` when nothing has focus yet.
pub(crate) fn focused(ui: &AppWindow) -> Option<Focus> {
    let label = ui.global::<FocusProbe>().get_label().to_string();
    if label.is_empty() {
        return None;
    }
    let role = find(ui, &label)
        .map(|e| role_of(&e))
        .unwrap_or_else(|| "None".into());
    Some(Focus { role, label })
}
pub(crate) fn focus_label(ui: &AppWindow) -> String {
    focused(ui)
        .map(|f| f.label)
        .unwrap_or_else(|| "(none)".into())
}

pub(crate) fn focus_str(ui: &AppWindow) -> String {
    focused(ui)
        .map(|f| f.to_string())
        .unwrap_or_else(|| "(no focus)".into())
}

/// Presses Tab until the focus label starts with `needle`. Returns the number of presses.
pub(crate) fn tab_to(ui: &AppWindow, needle: &str, max: usize) -> Option<usize> {
    for n in 0..=max {
        if focus_label(ui).starts_with(needle) {
            return Some(n);
        }
        tab(ui);
    }
    None
}

/// Every string a screen reader or a pixel could show: accessible label, description, value, id and
/// every testable property of every element.
pub(crate) fn all_strings(ui: &AppWindow) -> Vec<String> {
    let mut out = Vec::new();
    for e in all(ui) {
        for s in [
            e.accessible_label(),
            e.accessible_description(),
            e.accessible_value(),
            e.accessible_id(),
            e.accessible_placeholder_text(),
        ]
        .into_iter()
        .flatten()
        {
            if !s.is_empty() {
                out.push(s.to_string());
            }
        }
        if let Some(props) = e.testable_properties() {
            for (_, v) in props {
                if !v.is_empty() {
                    out.push(v.to_string());
                }
            }
        }
    }
    out
}

/// Invokes the default action of the first element with this label (the focus-free "click").
pub(crate) fn press(ui: &AppWindow, label: &str) {
    let e = find(ui, label).unwrap_or_else(|| panic!("no element labelled {label:?}"));
    e.invoke_accessible_default_action();
    settle();
}

/// Like `press`, for the last element with this label: the one inside an open sheet.
pub(crate) fn press_in_sheet(ui: &AppWindow, label: &str) {
    let e = all(ui)
        .into_iter()
        .rfind(|e| {
            e.accessible_role() == Some(AccessibleRole::Button)
                && e.accessible_label().is_some_and(|l| l == label)
        })
        .unwrap_or_else(|| panic!("no element labelled {label:?}"));
    e.invoke_accessible_default_action();
    settle();
}

/// Role and label of every interactive element (button, switch, check box, radio button, combo box, text input).
pub(crate) fn interactive(ui: &AppWindow) -> Vec<(String, String)> {
    all(ui)
        .into_iter()
        .filter_map(|e| {
            let role = role_of(&e);
            let label = e.accessible_label()?;
            matches!(
                role.as_str(),
                "Button" | "Switch" | "Checkbox" | "RadioButton" | "Combobox" | "TextInput"
            )
            .then(|| (role, label.to_string()))
        })
        .collect()
}

// ---- snapshots -------------------------------------------------------------------------------

pub(crate) fn snapshot(ui: &AppWindow) -> slint::SharedPixelBuffer<slint::Rgba8Pixel> {
    ui.window().take_snapshot().expect("snapshot")
}

fn crc32(bytes: &[u8]) -> u32 {
    let mut table = [0u32; 256];
    for (i, slot) in table.iter_mut().enumerate() {
        let mut c = i as u32;
        for _ in 0..8 {
            c = if c & 1 == 1 {
                0xEDB8_8320 ^ (c >> 1)
            } else {
                c >> 1
            };
        }
        *slot = c;
    }
    !bytes.iter().fold(!0u32, |c, b| {
        table[((c ^ u32::from(*b)) & 0xFF) as usize] ^ (c >> 8)
    })
}

fn adler32(bytes: &[u8]) -> u32 {
    let (mut a, mut b) = (1u32, 0u32);
    for x in bytes {
        a = (a + u32::from(*x)) % 65521;
        b = (b + a) % 65521;
    }
    (b << 16) | a
}

fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    let mut body = kind.to_vec();
    body.extend_from_slice(data);
    out.extend_from_slice(&body);
    out.extend_from_slice(&crc32(&body).to_be_bytes());
}

/// Encodes RGBA8 pixels as a PNG with stored (uncompressed) deflate blocks. Test evidence only.
pub(crate) fn png_bytes(width: u32, height: u32, rgba: &[u8]) -> Vec<u8> {
    let mut raw = Vec::with_capacity((width as usize * 4 + 1) * height as usize);
    for row in rgba.chunks(width as usize * 4) {
        raw.push(0);
        raw.extend_from_slice(row);
    }
    let mut z = vec![0x78, 0x01];
    let mut blocks = raw.chunks(65535).peekable();
    while let Some(b) = blocks.next() {
        z.push(u8::from(blocks.peek().is_none()));
        z.extend_from_slice(&(b.len() as u16).to_le_bytes());
        z.extend_from_slice(&(!(b.len() as u16)).to_le_bytes());
        z.extend_from_slice(b);
    }
    z.extend_from_slice(&adler32(&raw).to_be_bytes());
    let mut out = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    let mut ihdr = Vec::new();
    ihdr.extend_from_slice(&width.to_be_bytes());
    ihdr.extend_from_slice(&height.to_be_bytes());
    ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);
    chunk(&mut out, b"IHDR", &ihdr);
    chunk(&mut out, b"IDAT", &z);
    chunk(&mut out, b"IEND", &[]);
    out
}

/// Renders the window headless and writes a PNG to `path` (scratch folder under the temp directory).
#[allow(clippy::disallowed_methods)] // test evidence goes to a scratch folder, never to the repository
pub(crate) fn save_png(ui: &AppWindow, path: &std::path::Path) -> (u32, u32) {
    let buf = snapshot(ui);
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).expect("create the output folder");
    }
    std::fs::write(path, png_bytes(buf.width(), buf.height(), buf.as_bytes()))
        .expect("write the png");
    (buf.width(), buf.height())
}
