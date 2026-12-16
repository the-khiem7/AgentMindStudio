//! AgentMindStudio entry point. All behaviour lives in the `ams_app` library; this file only
//! connects the process to it: `ams_app::ui_entry` opens the window.
#![allow(clippy::print_stdout)]

use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let exit = ams_app::shell::run(
        &args,
        ams_app::shell::Options::from_environment(),
        ams_app::ui_entry,
        &mut std::io::stdout(),
        &mut std::io::stderr(),
    );
    exit.into()
}
