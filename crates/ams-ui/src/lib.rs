//! UI layer: Slint screens and view-model binding. Receives only redacted, pre-formatted view data
//! and talks to the application through the service API. No filesystem, process or network
//! authority (INV-9, AMS-D32). This is the only crate that depends on Slint.

/// The generated Slint module. Generated code uses `unwrap` and `panic`, so the lints are relaxed
/// for this module only.
#[allow(
    clippy::all,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::print_stdout,
    missing_debug_implementations
)]
mod generated {
    slint::include_modules!();
}

pub use generated::AppWindow;

#[cfg(test)]
mod tests {
    use super::AppWindow;
    use slint::ComponentHandle;

    /// Builds the main window on the Slint testing backend. No OS window is created or shown.
    #[test]
    fn main_window_builds_without_an_event_loop() {
        i_slint_backend_testing::init_no_event_loop();
        let window = AppWindow::new().expect("the window component is created");
        assert!(!window.window().is_visible());
    }
}
