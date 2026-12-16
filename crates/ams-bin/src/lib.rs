//! AgentMindStudio application shell: the wiring crate. It builds the application from the product
//! crates and owns the process life cycle (AMS-Q4, AMS-D69): argument handling, the refusal of an
//! elevated start, single instance, logging, one shutdown path and the exit codes.
//!
//! The window is not here. `shell::run` takes the user-interface entry as a function, so the
//! integration step connects `ams-ui` without changing the life cycle; until then the binary
//! passes `headless_entry`.

pub mod cli;
pub mod exit;
pub mod shell;

/// Builds the adapter registry from the adapters compiled into this binary. This is the only place
/// that names clients (INV-10); adding a client is adding one line here.
pub fn build_registry() -> Result<ams_registry::Registry, Vec<ams_registry::Finding>> {
    ams_registry::Registry::new(&[ams_adapter_codex::register, ams_adapter_kilo::register])
}

/// The text printed by `ams --version`.
pub fn version_line() -> String {
    format!("ams {}", env!("CARGO_PKG_VERSION"))
}

/// The entry used until the window is wired: checks the adapter registry and quits.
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
    fn the_registry_builds() {
        assert!(super::build_registry().is_ok());
    }
}
