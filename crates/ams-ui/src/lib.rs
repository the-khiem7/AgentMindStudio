//! UI layer: Slint screens and view-model binding. Receives only redacted, pre-formatted view data
//! and talks to the application through the service API. No filesystem, process or network
//! authority (INV-9, AMS-D32). This is the only crate that depends on Slint.
//!
//! The Phase 1 screens are Overview, Clients, Inventory with structured detail, Coverage, Settings and
//! the redacted Raw view, plus the About dialog. They write nothing: Compare, Plan, Skills and Activity
//! have no navigation entry until the release that builds them.
//!
//! [`run`] is the one entry the shell calls. Tests build the window through the same controller on the
//! Slint testing backend and never call it.

mod controller;
mod convert;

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

use ams_service_api::Service;
use generated::Tokens;
use slint::ComponentHandle;
use std::sync::Arc;

/// Appearance facts the host reads from Windows and hands to the UI, because the UI crate has no
/// operating-system authority.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Appearance {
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
    let ui = AppWindow::new()?;
    apply_appearance(&ui, appearance);
    let _controller =
        controller::Controller::install(&ui, Arc::new(service), Arc::new(controller::ThreadRunner));
    ui.run()
}

fn apply_appearance(ui: &AppWindow, a: Appearance) {
    let tokens = ui.global::<Tokens>();
    tokens.set_high_contrast(a.high_contrast);
    tokens.set_reduce_motion(a.reduce_motion);
    tokens.set_text_scale(a.text_scale.clamp(1.0, 2.25));
}

#[cfg(test)]
mod tests;
