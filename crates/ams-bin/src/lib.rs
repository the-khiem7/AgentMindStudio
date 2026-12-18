//! AgentMindStudio application shell: the wiring crate. It builds the application from the product
//! crates and owns the process life cycle (AMS-Q4, AMS-D69): argument handling, the refusal of an
//! elevated start, single instance, logging, one shutdown path and the exit codes.
//!
//! `shell::run` takes the user-interface entry as a function: the binary passes `ui_entry`, which
//! opens the application service and runs the window of `ams-ui`; tests pass their own entry.

use std::sync::Arc;

pub mod app;
pub mod cli;
pub mod exit;
pub mod shell;

/// Builds the adapter registry from the adapters compiled into this binary. This is the only place
/// that names clients (INV-10); adding a client is adding one line here.
pub fn build_registry() -> Result<ams_registry::Registry, Vec<ams_registry::Finding>> {
    ams_registry::Registry::new(&[
        ams_adapter_copilot_cli::register,
        ams_adapter_copilot_vscode::register,
        ams_adapter_codex::register,
        ams_adapter_kiro::register,
        ams_adapter_kilo::register,
        ams_adapter_claude_code::register,
        ams_adapter_cursor::register,
        ams_adapter_cline::register,
    ])
}

/// The text printed by `ams --version`.
pub fn version_line() -> String {
    format!("ams {}", env!("CARGO_PKG_VERSION"))
}

/// Title of the main window, also used to find it when a second start hands over.
pub const WINDOW_TITLE: &str = "AgentMindStudio";

/// The Windows appearance the window follows, read once at start.
fn appearance() -> ams_ui::Appearance {
    let a = ams_platform::hostenv::read_appearance();
    ams_ui::Appearance {
        dark: a.dark,
        high_contrast: a.high_contrast,
        reduce_motion: a.reduce_motion,
        text_scale: a.text_scale,
    }
}

fn screen() -> Option<ams_ui::Screen> {
    let (x, y, w, h) = ams_platform::window::virtual_screen();
    Some(ams_ui::Screen {
        x,
        y,
        width: u32::try_from(w).ok()?,
        height: u32::try_from(h).ok()?,
    })
}

/// The user-interface entry of the product: opens the application service on the real profile,
/// restores the window where it was, and runs the window until it closes. A second start of AMS
/// arrives on `ctx.forwarded` and brings this window to the front.
pub fn ui_entry(ctx: shell::AppContext) -> shell::UiOutcome {
    let service = match app::AppService::open_real(&ctx.data_dir) {
        Ok(s) => Arc::new(s),
        Err(e) => {
            tracing::error!(code = e.code, "the application service did not open");
            return shell::UiOutcome::Failed;
        }
    };
    let saver = Arc::clone(&service);
    let forwarded = ctx.forwarded;
    let host = ams_ui::Host {
        geometry: service.saved_geometry(),
        screen: screen(),
        save_geometry: Box::new(move |g| saver.save_geometry(g)),
        raise_requested: Box::new(move || drain_requests(&forwarded)),
        raise: Box::new(|| {
            if !ams_platform::window::raise_own_window(WINDOW_TITLE) {
                tracing::warn!(code = "raise_refused");
            }
        }),
    };
    let write = service.write_service();
    let skills = service.skills_service();
    let setup = service.setup_service();
    // no native file chooser yet (AMS-Q26): the sheets take the path in a field
    let result = ams_ui::run_complete(service, write, skills, setup, None, appearance(), host);
    ctx.shutdown.request();
    match result {
        Ok(()) => shell::UiOutcome::Quit,
        Err(_) => {
            tracing::error!(code = "window_failed");
            shell::UiOutcome::Failed
        }
    }
}

/// Takes every start request a second start handed over; true when there was at least one. The
/// window comes to the front once for all requests that arrived since the last poll.
pub fn drain_requests(rx: &std::sync::mpsc::Receiver<shell::StartRequest>) -> bool {
    let mut any = false;
    while rx.try_recv().is_ok() {
        any = true;
    }
    any
}

/// The entry for runs without a window: checks that the adapter registry builds and quits.
pub fn headless_entry(_ctx: shell::AppContext) -> shell::UiOutcome {
    match build_registry() {
        Ok(_) => shell::UiOutcome::Quit,
        Err(findings) => {
            tracing::error!(code = "registry_invalid", findings = findings.len());
            shell::UiOutcome::Failed
        }
    }
}
#[cfg(test)]
mod tests {
    #[test]
    fn version_line_names_the_binary_and_the_package_version() {
        assert_eq!(
            super::version_line(),
            format!("ams {}", env!("CARGO_PKG_VERSION"))
        );
    }

    #[test]
    fn the_registry_builds_with_the_eight_adapters() {
        let r = super::build_registry().unwrap();
        assert_eq!(r.entries().len(), 8);
    }

    #[test]
    fn forwarded_starts_are_drained_into_one_raise() {
        let (tx, rx) = std::sync::mpsc::channel();
        assert!(!super::drain_requests(&rx));
        for a in ["a", "b"] {
            tx.send(super::shell::StartRequest {
                cwd: String::new(),
                args: vec![a.into()],
            })
            .unwrap();
        }
        assert!(super::drain_requests(&rx));
        assert!(!super::drain_requests(&rx), "nothing left");
    }
}
