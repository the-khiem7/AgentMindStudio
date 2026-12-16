//! AgentMindStudio entry point: the wiring crate. It builds the application from the product
//! crates. The window comes in a later step; for now the binary answers `--version` and exits.
#![allow(clippy::print_stdout)]

use std::process::ExitCode;

/// Builds the adapter registry from the adapters compiled into this binary. This is the only place
/// that names clients (INV-10); adding a client is adding one line here.
fn registry() -> Result<ams_registry::Registry, Vec<ams_registry::Finding>> {
    ams_registry::Registry::new(&[ams_adapter_codex::register, ams_adapter_kilo::register])
}

/// The text printed by `ams --version`.
fn version_line() -> String {
    format!("ams {}", env!("CARGO_PKG_VERSION"))
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("--version" | "-V") => {
            println!("{}", version_line());
            ExitCode::SUCCESS
        }
        _ => match registry() {
            Ok(_) => ExitCode::SUCCESS,
            Err(findings) => {
                eprintln!(
                    "the adapter registry is invalid: {} finding(s)",
                    findings.len()
                );
                ExitCode::FAILURE
            }
        },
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
}
