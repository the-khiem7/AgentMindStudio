//! Command line of `ams`.
//!
//! `--version` (`-V`) and `--help` (`-h`) are answered before anything else happens. Any other
//! option starting with `--` is a usage error. Remaining arguments (for example a path to open) are
//! passed on to the user interface; a second start forwards them to the running instance.

/// What the command line asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    Version,
    Help,
    /// Start the application (or hand the arguments to the running instance).
    Start(Vec<String>),
}

/// A command line that cannot be used. The text never repeats the offending argument, because an
/// argument can carry a secret.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum CliError {
    /// AMS-BIN-005
    #[error("AMS-BIN-005: unknown option. Run `ams --help` for the options.")]
    UnknownOption,
}

/// Parses the arguments after the program name.
pub fn parse(args: &[String]) -> Result<Command, CliError> {
    match args.first().map(String::as_str) {
        Some("--version" | "-V") => return Ok(Command::Version),
        Some("--help" | "-h") => return Ok(Command::Help),
        _ => {}
    }
    // Everything after a lone `--` is an argument, whatever it looks like.
    if args
        .iter()
        .take_while(|a| a.as_str() != "--")
        .any(|a| a.starts_with("--"))
    {
        return Err(CliError::UnknownOption);
    }
    Ok(Command::Start(args.to_vec()))
}

/// The text printed by `ams --help`.
pub const HELP: &str = "AgentMindStudio: view and manage the settings of your AI clients.\n\
\n\
Usage: ams [PATH...]\n\
\n\
Options:\n\
  -V, --version   print the version and exit\n\
  -h, --help      print this help and exit\n\
\n\
A second start hands its arguments to the running window and exits.\n";

#[cfg(test)]
mod tests {
    use super::*;

    fn p(a: &[&str]) -> Result<Command, CliError> {
        parse(&a.iter().map(|s| s.to_string()).collect::<Vec<_>>())
    }

    #[test]
    fn version_and_help_are_recognized() {
        assert_eq!(p(&["--version"]), Ok(Command::Version));
        assert_eq!(p(&["-V"]), Ok(Command::Version));
        assert_eq!(p(&["--help"]), Ok(Command::Help));
        assert_eq!(p(&["-h"]), Ok(Command::Help));
    }

    #[test]
    fn plain_arguments_start_the_application() {
        assert_eq!(p(&[]), Ok(Command::Start(vec![])));
        assert_eq!(
            p(&["a b", "ü"]),
            Ok(Command::Start(vec!["a b".into(), "ü".into()]))
        );
        assert_eq!(
            p(&["--", "--odd-name"]),
            Ok(Command::Start(vec!["--".into(), "--odd-name".into()]))
        );
    }

    #[test]
    fn unknown_options_are_a_usage_error_that_does_not_echo_them() {
        let e = p(&["--token=abc123"]).unwrap_err();
        assert_eq!(e, CliError::UnknownOption);
        assert!(!e.to_string().contains("abc123"));
        assert!(p(&["x", "--bogus"]).is_err());
    }
}
