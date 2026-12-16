//! The process life cycle (AMS-Q4, AMS-D69).
//!
//! Start sequence of `run`:
//!
//! 1. Parse the command line. `--version` and `--help` print and end with `Exit::Ok`; an unknown
//!    option ends with `Exit::Usage`. Nothing else has happened yet.
//! 2. Refuse an elevated start: message on stderr and `Exit::Elevated`. When the elevation state
//!    cannot be read the start is refused too (`Exit::Failure`).
//! 3. Take the per-user named mutex. A second start forwards its working directory and arguments to
//!    the first one through the named pipe and ends: `Exit::Ok` when the first answered `OK`,
//!    `Exit::InstanceNoResponse` after the 3 s limit without a pipe, `Exit::InstanceNoAck`,
//!    `Exit::InstanceForwardFailed`.
//! 4. The first start opens the log in the app data folder, installs the panic hook, serves the pipe
//!    and calls the user-interface entry with an `AppContext`.
//! 5. The one shutdown path runs whatever the entry returned or whether it panicked: stop the pipe
//!    server (bounded wait), write the `shutdown` record, release the instance name, flush the log.

use std::io::{self, Write};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::time::Duration;

use ams_platform::logging::{self, LogConfig, LogGuard, Logging};
use ams_platform::single_instance::{
    ForwardError, InstanceNames, PipeServer, Primary, Role, acquire, forward, serve,
};
use ams_platform::winenv;

use crate::cli::{self, Command};
use crate::exit::Exit;

/// Key of the product's own instance. Tests use their own keys.
pub const DEFAULT_INSTANCE_KEY: &str = "main";
/// Longest wait of a second start for the first one (AMS-D69).
pub const FORWARD_LIMIT: Duration = Duration::from_secs(3);
/// Longest wait for the pipe thread at shutdown.
const SERVER_STOP_LIMIT: Duration = Duration::from_secs(1);

/// What a start wants: the working directory of the process that was started and its arguments.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StartRequest {
    pub cwd: String,
    pub args: Vec<String>,
}

impl StartRequest {
    fn from_forwarded(mut parts: Vec<String>) -> StartRequest {
        let cwd = if parts.is_empty() {
            String::new()
        } else {
            parts.remove(0)
        };
        StartRequest { cwd, args: parts }
    }
}

/// How the user interface asks the shell to end the process. Cloneable; every clone shares the flag.
#[derive(Debug, Clone, Default)]
pub struct Shutdown(Arc<AtomicBool>);

impl Shutdown {
    /// Asks for shutdown (Quit button, window close, minimized close: one path).
    pub fn request(&self) {
        self.0.store(true, Ordering::SeqCst);
    }
    pub fn is_requested(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }
}

/// What the user-interface entry gets.
#[derive(Debug)]
pub struct AppContext {
    /// The arguments and working directory of this (first) start.
    pub start: StartRequest,
    /// Later starts of the same user: the window should be raised and the arguments handled.
    pub forwarded: Receiver<StartRequest>,
    pub shutdown: Shutdown,
    pub data_dir: PathBuf,
    pub log_dir: PathBuf,
}

/// How the user interface ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UiOutcome {
    Quit,
    Failed,
}

/// Settings of one run. The defaults are the product's; tests change them.
#[derive(Debug, Clone)]
pub struct Options {
    /// Name part of the mutex and the pipe.
    pub instance_key: String,
    /// App data folder; `None` is `%LOCALAPPDATA%\AgentMindStudio`.
    pub data_dir: Option<PathBuf>,
    /// Open the log and install the panic hook. They are process-wide, so tests that run several
    /// starts in one process turn this off.
    pub init_logging: bool,
    pub is_elevated: fn() -> io::Result<bool>,
    pub forward_limit: Duration,
    /// `AMS_NO_WINDOW=1`: a test and scripting switch. The shell runs the headless entry instead
    /// of the user-interface entry it was given, so no window and no event loop is ever created.
    pub no_window: bool,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            instance_key: DEFAULT_INSTANCE_KEY.to_string(),
            data_dir: None,
            init_logging: true,
            is_elevated: winenv::is_elevated,
            forward_limit: FORWARD_LIMIT,
            no_window: false,
        }
    }
}

fn valid_key(k: &str) -> bool {
    !k.is_empty()
        && k.len() <= 32
        && k.chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

impl Options {
    /// The defaults with the environment overrides: `AMS_INSTANCE_KEY` (a separate instance name,
    /// for side-by-side runs and tests), `AMS_DATA_DIR` (a portable app data folder) and
    /// `AMS_NO_WINDOW=1` (no window, for tests and scripts).
    pub fn from_environment() -> Self {
        let mut o = Options::default();
        if let Ok(k) = std::env::var("AMS_INSTANCE_KEY")
            && valid_key(&k)
        {
            o.instance_key = k;
        }
        if let Some(d) = std::env::var_os("AMS_DATA_DIR").filter(|d| !d.is_empty()) {
            o.data_dir = Some(PathBuf::from(d));
        }
        o.no_window = std::env::var("AMS_NO_WINDOW").is_ok_and(|v| v == "1");
        o
    }
}

fn say(w: &mut dyn Write, text: &str) {
    let _ = writeln!(w, "{text}");
    let _ = w.flush();
}

/// Runs the process life cycle. See the module text for the sequence.
pub fn run<F>(
    args: &[String],
    opts: Options,
    ui_entry: F,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Exit
where
    F: FnOnce(AppContext) -> UiOutcome,
{
    let start_args = match cli::parse(args) {
        Ok(Command::Version) => {
            say(out, &crate::version_line());
            return Exit::Ok;
        }
        Ok(Command::Help) => {
            let _ = out.write_all(cli::HELP.as_bytes());
            return Exit::Ok;
        }
        Ok(Command::Start(a)) => a,
        Err(e) => {
            say(err, &e.to_string());
            return Exit::Usage;
        }
    };

    match (opts.is_elevated)() {
        Ok(false) => {}
        Ok(true) => {
            say(
                err,
                "AMS-BIN-001: AgentMindStudio does not run as administrator. Close this window and start it from a normal (non-elevated) session.",
            );
            return Exit::Elevated;
        }
        Err(_) => {
            say(
                err,
                "AMS-BIN-007: AgentMindStudio could not check whether it runs as administrator and does not start.",
            );
            return Exit::Failure;
        }
    }

    let names = match InstanceNames::for_current_user(&opts.instance_key) {
        Ok(n) => n,
        Err(_) => {
            say(
                err,
                "AMS-BIN-006: AgentMindStudio could not identify the current user and does not start.",
            );
            return Exit::Failure;
        }
    };
    let primary = match acquire(&names) {
        Ok(Role::Primary(p)) => p,
        Ok(Role::Secondary) => return hand_over(&names, &start_args, opts.forward_limit, err),
        Err(_) => {
            say(
                err,
                "AMS-BIN-006: AgentMindStudio could not create its instance name and does not start.",
            );
            return Exit::Failure;
        }
    };

    let data_dir = match opts
        .data_dir
        .clone()
        .map(Ok)
        .unwrap_or_else(logging::default_data_dir)
    {
        Ok(d) => d,
        Err(e) => {
            say(err, &e.to_string());
            return Exit::Failure;
        }
    };
    let log_dir = logging::log_dir(&data_dir);
    let log_guard = if opts.init_logging {
        open_log(&log_dir, err)
    } else {
        None
    };
    tracing::info!(
        code = "start",
        version = env!("CARGO_PKG_VERSION"),
        args = start_args.len()
    );

    let (tx, rx) = mpsc::channel::<StartRequest>();
    let server = serve(&names, move |parts| {
        let _ = tx.send(StartRequest::from_forwarded(parts));
    });
    let server = match server {
        Ok(s) => Some(s),
        Err(_) => {
            // The window still works; a second start will report "does not respond".
            tracing::error!(code = "pipe_unavailable");
            None
        }
    };

    let shutdown = Shutdown::default();
    let cwd = std::env::current_dir()
        .map(|p| p.display().to_string())
        .unwrap_or_default();
    let ctx = AppContext {
        start: StartRequest {
            cwd,
            args: start_args,
        },
        forwarded: rx,
        shutdown,
        data_dir,
        log_dir,
    };
    let no_window = opts.no_window;
    let outcome = catch_unwind(AssertUnwindSafe(|| {
        if no_window {
            crate::headless_entry(ctx)
        } else {
            ui_entry(ctx)
        }
    }));
    let exit = match outcome {
        Ok(UiOutcome::Quit) => Exit::Ok,
        Ok(UiOutcome::Failed) => Exit::Failure,
        Err(_) => Exit::Panicked,
    };
    finish(exit, server, primary, log_guard)
}

/// The second start: forward and map the result to an exit code.
fn hand_over(names: &InstanceNames, args: &[String], limit: Duration, err: &mut dyn Write) -> Exit {
    let mut parts = vec![
        std::env::current_dir()
            .map(|p| p.display().to_string())
            .unwrap_or_default(),
    ];
    parts.extend(args.iter().cloned());
    match forward(names, &parts, limit) {
        Ok(_) => Exit::Ok,
        Err(ForwardError::NoPipe(_)) => {
            say(
                err,
                "AMS-BIN-002: AgentMindStudio is already running but does not respond.",
            );
            Exit::InstanceNoResponse
        }
        Err(ForwardError::NoAck) => {
            say(
                err,
                "AMS-BIN-003: AgentMindStudio is already running but did not confirm the request.",
            );
            Exit::InstanceNoAck
        }
        Err(ForwardError::TooLarge | ForwardError::Io(_)) => {
            say(
                err,
                "AMS-BIN-004: the request could not be handed to the running AgentMindStudio.",
            );
            Exit::InstanceForwardFailed
        }
    }
}

fn open_log(dir: &std::path::Path, err: &mut dyn Write) -> Option<LogGuard> {
    let started = std::fs::create_dir_all(dir)
        .map_err(|e| logging::LogError::Open(e.kind().to_string()))
        .and_then(|()| Logging::build(&LogConfig::new(dir)))
        .and_then(Logging::install_global);
    match started {
        Ok(g) => Some(g),
        Err(logging::LogError::AlreadyStarted) => None,
        Err(e) => {
            // The application runs without a log rather than not at all.
            say(err, &e.to_string());
            None
        }
    }
}

/// The one shutdown path.
fn finish(exit: Exit, server: Option<PipeServer>, primary: Primary, log: Option<LogGuard>) -> Exit {
    if let Some(server) = server {
        // Dropping the server joins its thread, which a hung client could block: bound the wait.
        let (done_tx, done_rx) = mpsc::channel::<()>();
        let stopper = std::thread::Builder::new()
            .name("ams-pipe-stop".into())
            .spawn(move || {
                drop(server);
                let _ = done_tx.send(());
            });
        if stopper.is_err() || done_rx.recv_timeout(SERVER_STOP_LIMIT).is_err() {
            tracing::warn!(code = "pipe_stop_timeout");
        }
    }
    tracing::info!(code = "shutdown", exit = exit.code());
    drop(primary); // the instance name is free from here on
    drop(log); // flushes the log file
    exit
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn instance_keys_are_plain_names() {
        assert!(valid_key("main"));
        assert!(valid_key("test-1_a"));
        assert!(!valid_key(""));
        assert!(!valid_key("a b"));
        assert!(!valid_key("a\\b"));
        assert!(!valid_key(&"x".repeat(33)));
    }

    #[test]
    fn a_forwarded_message_is_the_working_directory_then_the_arguments() {
        let r = StartRequest::from_forwarded(vec!["C:\\work".into(), "a".into(), "b c".into()]);
        assert_eq!(r.cwd, "C:\\work");
        assert_eq!(r.args, ["a", "b c"]);
        assert_eq!(StartRequest::from_forwarded(vec![]).cwd, "");
    }

    #[test]
    fn shutdown_requests_are_shared_between_clones() {
        let s = Shutdown::default();
        let c = s.clone();
        assert!(!s.is_requested());
        c.request();
        assert!(s.is_requested());
    }

    #[test]
    fn the_forward_limit_is_the_three_seconds_of_the_decision() {
        assert_eq!(FORWARD_LIMIT, Duration::from_secs(3));
    }
}
