//! S8 logging: rolling file appender + non-blocking writer + redacting FormatFields safety net.
use std::fmt;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use tracing::Dispatch;
use tracing_appender::non_blocking::{NonBlockingBuilder, WorkerGuard};
use tracing_appender::rolling::{RollingFileAppender, Rotation};
use tracing_subscriber::fmt::format::{DefaultFields, Writer};
use tracing_subscriber::fmt::FormatFields;
use tracing_subscriber::field::RecordFields;

use crate::redact::{Redactor, SafeField, render_fields};

/// Wraps the default field formatter; any value the redactor changes counts as a defect.
pub struct RedactingFields {
    inner: DefaultFields,
    redactor: Redactor,
    pub defects: Arc<AtomicU64>,
}

impl RedactingFields {
    pub fn new(defects: Arc<AtomicU64>) -> Self {
        RedactingFields { inner: DefaultFields::new(), redactor: Redactor::new(), defects }
    }
}

impl<'writer> FormatFields<'writer> for RedactingFields {
    fn format_fields<R: RecordFields>(&self, mut writer: Writer<'writer>, fields: R) -> fmt::Result {
        let mut s = String::new();
        self.inner.format_fields(Writer::new(&mut s), fields)?;
        let red = self.redactor.redact_text(&s);
        if red.as_str() != s {
            self.defects.fetch_add(1, Ordering::Relaxed);
        }
        writer.write_str(red.as_str())
    }
}

pub struct LogHandle {
    pub dispatch: Dispatch,
    pub guard: WorkerGuard,
    pub defects: Arc<AtomicU64>,
    pub errors: tracing_appender::non_blocking::ErrorCounter,
}

pub struct LogConfig<'a> {
    pub dir: &'a Path,
    pub rotation: Rotation,
    pub prefix: &'a str,
    pub suffix: &'a str,
    pub max_files: usize,
    pub lossy: bool,
    pub buffered_lines_limit: Option<usize>,
}

pub fn build(cfg: &LogConfig) -> LogHandle {
    let appender = RollingFileAppender::builder()
        .rotation(cfg.rotation.clone())
        .filename_prefix(cfg.prefix)
        .filename_suffix(cfg.suffix)
        .max_log_files(cfg.max_files)
        .build(cfg.dir)
        .expect("appender");
    let mut b = NonBlockingBuilder::default().lossy(cfg.lossy);
    if let Some(n) = cfg.buffered_lines_limit {
        b = b.buffered_lines_limit(n);
    }
    let (nb, guard) = b.finish(appender);
    let errors = nb.error_counter();
    let defects = Arc::new(AtomicU64::new(0));
    let sub = tracing_subscriber::fmt()
        .with_writer(nb)
        .with_ansi(false)
        .fmt_fields(RedactingFields::new(defects.clone()))
        .finish();
    LogHandle { dispatch: Dispatch::new(sub), guard, defects, errors }
}

/// Typed log helper: only `SafeField` values are accepted.
pub fn log_event(code: &'static str, fields: &[SafeField]) {
    let rendered = render_fields(fields);
    tracing::info!(code, fields = %rendered);
}
