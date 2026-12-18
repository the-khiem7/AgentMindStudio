//! UI layer: Slint screens and view-model binding. Receives only redacted, pre-formatted view data
//! and talks to the application through the service API. No filesystem, process or network
//! authority (INV-9, AMS-D32). This is the only crate that depends on Slint.
//!
//! The read screens are Overview, Clients, Inventory with structured detail, Coverage, Settings and the
//! redacted Raw view, plus the About dialog. The write flow adds Compare, Plan, Activity, Restore and
//! Raw Config and the apply review sheet. They reach a client file only through a `WriteService` and
//! only in Standard mode; without one the write pages stay empty. The Skills page reaches the skills runner
//! only through a `SkillsService`, and a skill plan is applied only through the same apply review.
//!
//! [`run`] is the one entry the shell calls. Tests build the window through the same controller on the
//! Slint testing backend and never call it.

mod controller;
mod convert;
mod convert_p3;
mod convert_setup;
mod convert_write;
#[cfg(feature = "headless")]
pub mod headless;
mod placement;
mod setupctl;
mod skillsctl;
mod writectl;

/// The generated Slint module. Generated code uses `unwrap` and `panic`, so the lints are relaxed
/// for this module only.
#[allow(
    clippy::all,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::print_stdout,
    missing_debug_implementations,
    dead_code
)]
mod generated {
    slint::include_modules!();
}

pub use generated::AppWindow;
pub use placement::{Geometry, Screen};
pub use setupctl::FilePicker;

use ams_service_api::{Service, SetupService, SkillsService, WriteService};
use generated::Tokens;
use slint::ComponentHandle;
use std::sync::Arc;

/// Appearance facts the host reads from Windows and hands to the UI, because the UI crate has no
/// operating-system authority.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Appearance {
    /// Whether Windows apps use the dark theme; None when it could not be read (the toolkit decides).
    pub dark: Option<bool>,
    /// A Windows contrast theme is active (A11Y-7).
    pub high_contrast: bool,
    /// The Windows animation setting is off.
    pub reduce_motion: bool,
    /// Windows text size factor, 1.0 to 2.25 (AMS-D66).
    pub text_scale: f32,
}

impl Default for Appearance {
    fn default() -> Self {
        Appearance {
            dark: None,
            high_contrast: false,
            reduce_motion: false,
            text_scale: 1.0,
        }
    }
}

/// Creates the main window, loads the first data through `service` and runs the event loop until the
/// window closes. The service is called on worker threads, never on the UI thread.
pub fn run(service: impl Service) -> Result<(), slint::PlatformError> {
    run_with(service, Appearance::default())
}

/// [`run`] with the appearance facts of the host.
pub fn run_with(service: impl Service, appearance: Appearance) -> Result<(), slint::PlatformError> {
    run_hosted(service, appearance, Host::none())
}

/// What the shell lends the window: where it was last, where to remember it, and the second-start
/// hand-over. The UI crate has no operating-system authority, so each is a function the shell passes.
pub struct Host {
    /// The geometry saved by the last run, already read from the settings.
    pub geometry: Option<Geometry>,
    /// The virtual screen the saved geometry is fitted to.
    pub screen: Option<Screen>,
    /// Called with the geometry when the window closes.
    pub save_geometry: Box<dyn Fn(Geometry)>,
    /// Polled about five times a second on the UI thread: true when a second start asked for the window.
    pub raise_requested: Box<dyn FnMut() -> bool>,
    /// Brings the window to the front (the shell calls the operating system).
    pub raise: Box<dyn Fn()>,
}

impl Host {
    /// No saved geometry and no second-start hand-over.
    pub fn none() -> Self {
        Host {
            geometry: None,
            screen: None,
            save_geometry: Box::new(|_| {}),
            raise_requested: Box::new(|| false),
            raise: Box::new(|| {}),
        }
    }
}

impl std::fmt::Debug for Host {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Host")
            .field("geometry", &self.geometry)
            .finish_non_exhaustive()
    }
}

/// How often the window asks whether a second start wants it.
const RAISE_POLL: std::time::Duration = std::time::Duration::from_millis(200);

/// The window with the shell's help: restores the geometry, saves it when the window closes and
/// brings the window to the front when a second start hands over.
pub fn run_hosted(
    service: impl Service,
    appearance: Appearance,
    host: Host,
) -> Result<(), slint::PlatformError> {
    run_inner(Arc::new(service), None, None, None, appearance, host)
}

/// [`run_hosted`] with the write side: Compare, Plan, Activity, Restore, Raw Config and the apply
/// review reach the files through `write`, which the UI calls on worker threads.
pub fn run_writable(
    service: impl Service,
    write: impl WriteService,
    appearance: Appearance,
    host: Host,
) -> Result<(), slint::PlatformError> {
    run_inner(
        Arc::new(service),
        Some(Arc::new(write)),
        None,
        None,
        appearance,
        host,
    )
}

/// [`run_writable`] with the skills command center: the Skills page reaches the runner through `skills`,
/// and a skill plan is applied through the apply review of `write`.
pub fn run_full(
    service: impl Service,
    write: impl WriteService,
    skills: impl SkillsService,
    appearance: Appearance,
    host: Host,
) -> Result<(), slint::PlatformError> {
    run_inner(
        Arc::new(service),
        Some(Arc::new(write)),
        Some(Arc::new(skills)),
        None,
        appearance,
        host,
    )
}

/// [
/// [`run_full`] with the setup file sheets: Export and Import reach the setup service through `setup`, an
/// import plan is applied through write, and picker is the host's file chooser (none: path field only).
pub fn run_complete(
    service: impl Service,
    write: impl WriteService,
    skills: impl SkillsService,
    setup: impl SetupService,
    picker: Option<Arc<dyn FilePicker>>,
    appearance: Appearance,
    host: Host,
) -> Result<(), slint::PlatformError> {
    run_inner(
        Arc::new(service),
        Some(Arc::new(write)),
        Some(Arc::new(skills)),
        Some((Arc::new(setup), picker)),
        appearance,
        host,
    )
}

/// The setup service and the host's file chooser, as the window takes them.
pub(crate) type SetupPort = (Arc<dyn SetupService>, Option<Arc<dyn FilePicker>>);

fn run_inner(
    service: Arc<dyn Service>,
    write: Option<Arc<dyn WriteService>>,
    skills: Option<Arc<dyn SkillsService>>,
    setup: Option<SetupPort>,
    appearance: Appearance,
    host: Host,
) -> Result<(), slint::PlatformError> {
    let ui = AppWindow::new()?;
    apply_appearance(&ui, appearance);
    let controller =
        controller::Controller::install(&ui, service, Arc::new(controller::ThreadRunner));
    let write_port = write.clone();
    let writes = write.map(|w| writectl::WriteController::install(&ui, Arc::clone(&controller), w));
    let _setup = setup.map(|(s, picker)| {
        setupctl::SetupController::install(
            &ui,
            Arc::clone(&controller),
            s,
            write_port,
            writes.clone(),
            picker,
        )
    });
    let _skills = skills.map(|s| {
        skillsctl::SkillsController::install(&ui, Arc::clone(&controller), s, writes.clone())
    });
    let hosted = install_host(&ui, host);
    let result = ui.run();
    hosted.save_now(&ui);
    result
}

/// What `install_host` keeps alive for the window: the poll timer and the geometry saver.
pub(crate) struct Hosted {
    _timer: slint::Timer,
    save: std::rc::Rc<dyn Fn(Geometry)>,
}

impl Hosted {
    /// Saves the geometry of the window as it is now.
    pub(crate) fn save_now(&self, ui: &AppWindow) {
        (self.save)(current_geometry(ui));
    }
}

fn current_geometry(ui: &AppWindow) -> Geometry {
    let w = ui.window();
    let (p, s) = (w.position(), w.size());
    Geometry {
        x: p.x,
        y: p.y,
        width: s.width,
        height: s.height,
        maximized: w.is_maximized(),
    }
}

/// Connects the shell's hooks to a window: restores the saved geometry, saves it when the window
/// is closed, and polls for a second start that wants the window in front.
pub(crate) fn install_host(ui: &AppWindow, host: Host) -> Hosted {
    let Host {
        geometry,
        screen,
        save_geometry,
        mut raise_requested,
        raise,
    } = host;
    if let Some(g) = geometry.zip(screen).and_then(|(g, s)| g.fit(s)) {
        let w = ui.window();
        w.set_size(slint::PhysicalSize::new(g.width, g.height));
        w.set_position(slint::PhysicalPosition::new(g.x, g.y));
        if g.maximized {
            w.set_maximized(true);
        }
    }
    let save: std::rc::Rc<dyn Fn(Geometry)> = std::rc::Rc::from(save_geometry);
    let weak = ui.as_weak();
    let on_close = std::rc::Rc::clone(&save);
    ui.window().on_close_requested(move || {
        if let Some(ui) = weak.upgrade() {
            on_close(current_geometry(&ui));
        }
        slint::CloseRequestResponse::HideWindow
    });
    let weak = ui.as_weak();
    let timer = slint::Timer::default();
    timer.start(slint::TimerMode::Repeated, RAISE_POLL, move || {
        if raise_requested()
            && let Some(ui) = weak.upgrade()
        {
            ui.window().set_minimized(false);
            raise();
        }
    });
    Hosted {
        _timer: timer,
        save,
    }
}

/// Ends the event loop of [`run_hosted`] from another thread (tests and the shell's shutdown).
pub fn quit_event_loop() {
    let _ = slint::quit_event_loop();
}
fn apply_appearance(ui: &AppWindow, a: Appearance) {
    let tokens = ui.global::<Tokens>();
    tokens.set_high_contrast(a.high_contrast);
    tokens.set_reduce_motion(a.reduce_motion);
    tokens.set_text_scale(a.text_scale.clamp(1.0, 2.25));
    tokens.set_system_scheme(match a.dark {
        Some(true) => 2,
        Some(false) => 1,
        None => 0,
    });
    ui.invoke_apply_scheme();
}

#[cfg(test)]
mod tests;
