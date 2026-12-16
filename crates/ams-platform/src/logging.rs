//! Logging and the panic hook (AMS-D44).
//!
//! - `tracing` with a daily rolling file in the app data folder; 15 files are kept (the 14
//!   previous days and the current one, AMS-D30).
//! - A non-blocking writer that applies backpressure instead of dropping lines: when the queue is
//!   full the logging call waits (`lossy(false)`, AMS-Q63).
//! - Every field, the message included, passes through the central redactor in a `FormatFields`
//!   wrapper. Code should log through `log_event` with typed `SafeField`s; the wrapper is the
//!   safety net, and each change it makes is counted as a defect (`Logging::defects`).
//! - The panic hook logs the code, the source location, the thread name and an incident id. It
//!   never reads the panic payload and never prints a backtrace. A panic on the main thread ends
//!   logging after the line is written, so the file is flushed before the process dies.

use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use ams_core::redact::{Redactor, SafeField, render_fields};
use tracing::Dispatch;
use tracing_appender::non_blocking::{ErrorCounter, NonBlockingBuilder, WorkerGuard};
use tracing_appender::rolling::{RollingFileAppender, Rotation};
use tracing_subscriber::field::RecordFields;
use tracing_subscriber::fmt::FormatFields;
use tracing_subscriber::fmt::format::{DefaultFields, Writer};

/// Log files kept: the 14 previous days and the current one.
pub const RETAINED_FILES: usize = 15;
/// Folder name of the product below the per-user local data folder.
pub const APP_FOLDER: &str = "AgentMindStudio";

/// Why logging could not start.
#[derive(Debug, thiserror::Error)]
pub enum LogError {
    /// AMS-PLT-020
    #[error("AMS-PLT-020: the log folder could not be opened ({0}).")]
    Open(String),
    /// AMS-PLT-021
    #[error("AMS-PLT-021: logging was already started in this process.")]
    AlreadyStarted,
    /// AMS-PLT-022
    #[error("AMS-PLT-022: the per-user data folder is not available.")]
    NoDataFolder,
}

/// The per-user app data folder: `%LOCALAPPDATA%\AgentMindStudio`. Not created here.
pub fn default_data_dir() -> Result<PathBuf, LogError> {
    directories::BaseDirs::new()
        .map(|d| d.data_local_dir().join(APP_FOLDER))
        .ok_or(LogError::NoDataFolder)
}

/// The log folder inside an app data folder.
pub fn log_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("logs")
}

/// Settings of the log files.
#[derive(Debug, Clone)]
pub struct LogConfig {
    pub dir: PathBuf,
    pub rotation: Rotation,
    /// File name prefix; files are named `<prefix>.<date>.<suffix>`.
    pub prefix: String,
    pub suffix: String,
    pub max_files: usize,
    /// Lines the queue holds before callers wait. `None` is the library default (128,000).
    pub buffered_lines_limit: Option<usize>,
    pub max_level: tracing::Level,
}

impl LogConfig {
    /// The product settings for a log folder.
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        LogConfig {
            dir: dir.into(),
            rotation: Rotation::DAILY,
            prefix: "ams".to_string(),
            suffix: "log".to_string(),
            max_files: RETAINED_FILES,
            buffered_lines_limit: None,
            max_level: tracing::Level::INFO,
        }
    }
}

/// Wraps the default field formatter and redacts the result. Anything the redactor changes is a
/// defect in the calling code and is counted.
pub struct RedactingFields {
    inner: DefaultFields,
    redactor: Redactor,
    defects: Arc<AtomicU64>,
}

impl fmt::Debug for RedactingFields {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RedactingFields").finish_non_exhaustive()
    }
}

impl RedactingFields {
    pub fn new(defects: Arc<AtomicU64>) -> Self {
        RedactingFields {
            inner: DefaultFields::new(),
            redactor: Redactor::new(),
            defects,
        }
    }
}

impl<'writer> FormatFields<'writer> for RedactingFields {
    fn format_fields<R: RecordFields>(
        &self,
        mut writer: Writer<'writer>,
        fields: R,
    ) -> fmt::Result {
        let mut raw = String::new();
        self.inner.format_fields(Writer::new(&mut raw), fields)?;
        let clean = self.redactor.redact_text(&raw);
        if clean.as_str() != raw {
            self.defects.fetch_add(1, Ordering::Relaxed);
        }
        // A log record is one line: a line break in a field would let one value forge a record.
        let one_line = clean.as_str().replace(['\r', '\n'], " ");
        writer.write_str(&one_line)
    }
}

/// A started logger that is not yet the process default.
pub struct Logging {
    dispatch: Dispatch,
    guard: WorkerGuard,
    defects: Arc<AtomicU64>,
    errors: ErrorCounter,
}

impl fmt::Debug for Logging {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Logging").finish_non_exhaustive()
    }
}

impl Logging {
    /// Opens the rolling file and builds the subscriber.
    pub fn build(cfg: &LogConfig) -> Result<Logging, LogError> {
        let appender = RollingFileAppender::builder()
            .rotation(cfg.rotation.clone())
            .filename_prefix(&cfg.prefix)
            .filename_suffix(&cfg.suffix)
            .max_log_files(cfg.max_files)
            .build(&cfg.dir)
            .map_err(|e| LogError::Open(e.to_string()))?;
        let mut builder = NonBlockingBuilder::default().lossy(false);
        if let Some(n) = cfg.buffered_lines_limit {
            builder = builder.buffered_lines_limit(n);
        }
        let (writer, guard) = builder.finish(appender);
        let errors = writer.error_counter();
        let defects = Arc::new(AtomicU64::new(0));
        let subscriber = tracing_subscriber::fmt()
            .with_writer(writer)
            .with_ansi(false)
            .with_max_level(cfg.max_level)
            .fmt_fields(RedactingFields::new(Arc::clone(&defects)))
            .finish();
        Ok(Logging {
            dispatch: Dispatch::new(subscriber),
            guard,
            defects,
            errors,
        })
    }

    /// The subscriber, for `tracing::dispatcher::with_default` in tests.
    pub fn dispatch(&self) -> &Dispatch {
        &self.dispatch
    }

    /// Number of field strings the safety net had to change.
    pub fn defects(&self) -> u64 {
        self.defects.load(Ordering::Relaxed)
    }

    /// Number of lines the writer could not queue or write. Stays 0 with backpressure on.
    pub fn dropped_lines(&self) -> usize {
        self.errors.dropped_lines()
    }

    /// Makes this logger the process default and installs the panic hook. The returned guard
    /// flushes the file when dropped; keep it until the end of the shutdown path.
    pub fn install_global(self) -> Result<LogGuard, LogError> {
        tracing::dispatcher::set_global_default(self.dispatch.clone())
            .map_err(|_| LogError::AlreadyStarted)?;
        *GUARD.lock().unwrap_or_else(PoisonError::into_inner) = Some(self.guard);
        install_panic_hook();
        Ok(LogGuard {
            defects: self.defects,
            errors: self.errors,
        })
    }

    /// Flushes and closes the file (drops the writer guard).
    pub fn finish(self) {
        drop(self.guard);
    }
}

static GUARD: Mutex<Option<WorkerGuard>> = Mutex::new(None);

fn flush_and_close() {
    let guard = GUARD.lock().unwrap_or_else(PoisonError::into_inner).take();
    drop(guard);
}

/// Keeps the process logger alive. Dropping it flushes the log file.
pub struct LogGuard {
    defects: Arc<AtomicU64>,
    errors: ErrorCounter,
}

impl fmt::Debug for LogGuard {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LogGuard").finish_non_exhaustive()
    }
}

impl LogGuard {
    /// Number of field strings the safety net had to change.
    pub fn defects(&self) -> u64 {
        self.defects.load(Ordering::Relaxed)
    }
    /// Number of lines that were lost. Stays 0 with backpressure on.
    pub fn dropped_lines(&self) -> usize {
        self.errors.dropped_lines()
    }
}

impl Drop for LogGuard {
    fn drop(&mut self) {
        flush_and_close();
    }
}

/// Logs one stable code with typed fields; no raw string can enter.
pub fn log_event(code: &'static str, fields: &[SafeField]) {
    let rendered = render_fields(fields);
    tracing::info!(code, fields = %rendered);
}

static LAST_INCIDENT: Mutex<Option<String>> = Mutex::new(None);

/// The incident id of the latest panic in this process.
pub fn last_incident() -> Option<String> {
    LAST_INCIDENT
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone()
}

/// Replaces the panic hook with the logging one. The payload is never read.
pub fn install_panic_hook() {
    std::panic::set_hook(Box::new(|info| {
        let incident: String = uuid::Uuid::new_v4()
            .simple()
            .to_string()
            .chars()
            .take(8)
            .collect();
        let (file, line) = info
            .location()
            .map(|l| (l.file().to_string(), l.line()))
            .unwrap_or_default();
        let thread = std::thread::current();
        let name = thread.name().unwrap_or("unnamed").to_string();
        tracing::error!(code = "panic", file = %file, line, thread = %name, incident_id = %incident);
        *LAST_INCIDENT.lock().unwrap_or_else(PoisonError::into_inner) = Some(incident);
        if name == "main" {
            // The main thread is the one that ends the process: write the queue out now.
            flush_and_close();
        }
    }));
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    fn read_logs(dir: &Path) -> String {
        let mut out = String::new();
        for e in std::fs::read_dir(dir).unwrap().flatten() {
            out.push_str(&std::fs::read_to_string(e.path()).unwrap());
        }
        out
    }

    #[test]
    fn the_product_settings_are_daily_and_15_files() {
        let c = LogConfig::new("x");
        assert_eq!(c.rotation, Rotation::DAILY);
        assert_eq!(c.max_files, 15);
        assert_eq!(c.prefix, "ams");
    }

    #[test]
    fn files_are_named_by_day_in_the_log_folder() {
        let dir = tempfile::tempdir().unwrap();
        let logs = Logging::build(&LogConfig::new(dir.path())).unwrap();
        tracing::dispatcher::with_default(logs.dispatch(), || tracing::info!(code = "started"));
        logs.finish();
        let names: Vec<String> = std::fs::read_dir(dir.path())
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(names.len(), 1, "{names:?}");
        assert!(
            names[0].starts_with("ams.") && names[0].ends_with(".log"),
            "{names:?}"
        );
    }

    #[test]
    fn a_planted_secret_in_any_field_is_redacted_and_counted() {
        let dir = tempfile::tempdir().unwrap();
        let logs = Logging::build(&LogConfig::new(dir.path())).unwrap();
        let secret = "AMSSENTINEL-9f3c71d2-sk-live-DoNotLog";
        tracing::dispatcher::with_default(logs.dispatch(), || {
            tracing::info!(token = secret, "plain message");
            tracing::info!("Authorization: Bearer {secret}");
            tracing::info!(url = %format!("https://user:{secret}@example.test/x"), "fetching");
            tracing::info!(code = "multi", note = %format!("first\nAPI_KEY={secret}"));
        });
        let defects = logs.defects();
        logs.finish();
        let text = read_logs(dir.path());
        assert!(!text.contains(secret), "secret reached the file:\n{text}");
        assert!(text.contains("plain message"));
        assert!(defects >= 4, "defects = {defects}");
        // One record per line even when a field value held a line break.
        assert_eq!(text.lines().count(), 4, "{text}");
    }

    #[test]
    fn typed_fields_log_without_a_defect() {
        let dir = tempfile::tempdir().unwrap();
        let logs = Logging::build(&LogConfig::new(dir.path())).unwrap();
        tracing::dispatcher::with_default(logs.dispatch(), || {
            log_event(
                "scan_done",
                &[
                    SafeField::Num("clients", 5),
                    SafeField::Code("outcome", "ok"),
                ],
            );
        });
        assert_eq!(logs.defects(), 0);
        logs.finish();
        let text = read_logs(dir.path());
        assert!(
            text.contains("scan_done") && text.contains("clients=5"),
            "{text}"
        );
    }

    #[test]
    fn no_line_is_dropped_when_the_queue_is_full() {
        let dir = tempfile::tempdir().unwrap();
        let mut cfg = LogConfig::new(dir.path());
        cfg.buffered_lines_limit = Some(16); // a tiny queue forces callers to wait
        let logs = Logging::build(&cfg).unwrap();
        let dispatch = logs.dispatch().clone();
        let threads: Vec<_> = (0..4)
            .map(|t| {
                let d = dispatch.clone();
                std::thread::spawn(move || {
                    tracing::dispatcher::with_default(&d, || {
                        for i in 0..2_500u32 {
                            tracing::info!(code = "flood", thread = t, i);
                        }
                    });
                })
            })
            .collect();
        for t in threads {
            t.join().unwrap();
        }
        assert_eq!(logs.dropped_lines(), 0);
        logs.finish();
        assert_eq!(read_logs(dir.path()).lines().count(), 10_000);
    }

    #[test]
    fn an_unwritable_folder_is_an_error_not_a_panic() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a-file");
        std::fs::write(&file, b"x").unwrap();
        let r = Logging::build(&LogConfig::new(file.join("logs")));
        assert!(matches!(r, Err(LogError::Open(_))));
    }

    #[test]
    fn the_data_folder_is_below_local_app_data() {
        let d = default_data_dir().unwrap();
        assert!(d.ends_with(APP_FOLDER));
        assert_eq!(log_dir(&d), d.join("logs"));
    }

    #[test]
    fn dropping_the_log_writer_waits_for_the_queue() {
        // The guard flush is bounded; a short sleep before reading is not needed.
        let dir = tempfile::tempdir().unwrap();
        let logs = Logging::build(&LogConfig::new(dir.path())).unwrap();
        tracing::dispatcher::with_default(logs.dispatch(), || tracing::info!(code = "last_line"));
        std::thread::sleep(Duration::from_millis(1));
        logs.finish();
        assert!(read_logs(dir.path()).contains("last_line"));
    }
}
