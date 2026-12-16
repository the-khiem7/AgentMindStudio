//! Clipboard copy helper (AMS-D67).
//!
//! - Redacted text only: `ClipboardService::copy` takes a `&RedactedText`, which only the central
//!   redactor can build, so a plain string does not compile.
//! - Every copy asks for the three Windows privacy formats: exclude from monitor processing, not in
//!   clipboard history, not uploaded to the cloud clipboard.
//! - Auto-clear is optional. The clipboard sequence number is recorded right after the copy and the
//!   clipboard is cleared at the timeout only while the number is still equal to it (equality, not
//!   "+1", because one copy raises the number by several steps).
//! - When another process holds the clipboard the write is retried every 10 ms for up to 3 s. All
//!   of it runs on a worker thread; the caller gets `ClipboardEvent`s through a callback and posts
//!   them to the UI itself.
//! - Nothing of the user's clipboard is saved or restored.
//!
//! The logic runs over the `ClipboardBackend` trait. Tests use a fake; `ArboardBackend` is the
//! Windows implementation.
//!
//! ```compile_fail
//! // A plain string cannot be copied.
//! use ams_platform::clipboard::*;
//! fn needs_redacted<B: ClipboardBackend>(s: &ClipboardService<B>) {
//!     s.copy("a plain string", None);
//! }
//! ```

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use ams_core::redact::RedactedText;

/// Delay between two write attempts while another process holds the clipboard.
pub const RETRY_INTERVAL: Duration = Duration::from_millis(10);
/// Longest time spent on one copy before it reports "busy".
pub const RETRY_LIMIT: Duration = Duration::from_secs(3);

/// The privacy options a copy asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PrivacyFormats {
    pub exclude_from_monitoring: bool,
    pub exclude_from_history: bool,
    pub exclude_from_cloud: bool,
}

impl PrivacyFormats {
    /// All three formats; the only value the service uses.
    pub const ALL: PrivacyFormats = PrivacyFormats {
        exclude_from_monitoring: true,
        exclude_from_history: true,
        exclude_from_cloud: true,
    };
}

/// Why a backend call failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BackendError {
    /// Another process holds the clipboard; try again.
    Busy,
    /// Any other failure; retrying does not help.
    Failed,
}

/// The clipboard operations the helper needs.
pub trait ClipboardBackend: Send + Sync + 'static {
    /// Replaces the clipboard content with `text`, carrying the requested privacy formats.
    fn write(&self, text: &str, formats: PrivacyFormats) -> Result<(), BackendError>;
    /// The clipboard sequence number (`GetClipboardSequenceNumber`).
    fn sequence_number(&self) -> u32;
    /// Empties the clipboard.
    fn clear(&self) -> Result<(), BackendError>;
}

/// What happened to a copy or to its auto-clear. Carries no text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClipboardEvent {
    Copied,
    /// The clipboard stayed busy for the whole retry limit ("clipboard busy, try again").
    Busy,
    Failed,
    /// The auto-clear emptied the clipboard.
    AutoCleared,
    /// The auto-clear left the clipboard alone because something else was copied meanwhile.
    AutoClearSkipped,
    AutoClearFailed,
}

/// Retry timing; the defaults are the product values.
#[derive(Debug, Clone, Copy)]
pub struct Timing {
    pub retry_interval: Duration,
    pub retry_limit: Duration,
}

impl Default for Timing {
    fn default() -> Self {
        Timing {
            retry_interval: RETRY_INTERVAL,
            retry_limit: RETRY_LIMIT,
        }
    }
}

type Sink = Arc<dyn Fn(ClipboardEvent) + Send + Sync>;

struct Inner<B> {
    backend: B,
    timing: Timing,
    sink: Sink,
    /// Serialises the write attempts of concurrent copies.
    write_lock: Mutex<()>,
    /// Number of the latest copy; an older copy never schedules an auto-clear.
    generation: AtomicU64,
    /// Cancels the pending auto-clear of the previous copy.
    pending_clear: Mutex<Option<Sender<()>>>,
}

/// The copy helper. Cheap to clone.
pub struct ClipboardService<B: ClipboardBackend> {
    inner: Arc<Inner<B>>,
}

impl<B: ClipboardBackend> Clone for ClipboardService<B> {
    fn clone(&self) -> Self {
        ClipboardService {
            inner: Arc::clone(&self.inner),
        }
    }
}

impl<B: ClipboardBackend> std::fmt::Debug for ClipboardService<B> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ClipboardService")
            .field("timing", &self.inner.timing)
            .finish_non_exhaustive()
    }
}

fn retry<T>(
    timing: Timing,
    mut attempt: impl FnMut() -> Result<T, BackendError>,
) -> Result<T, BackendError> {
    let start = Instant::now();
    loop {
        match attempt() {
            Err(BackendError::Busy) if start.elapsed() < timing.retry_limit => {
                thread::sleep(timing.retry_interval);
            }
            other => return other,
        }
    }
}

impl<B: ClipboardBackend> ClipboardService<B> {
    /// A service with the product timing. `on_event` is called on the worker thread.
    pub fn new(backend: B, on_event: impl Fn(ClipboardEvent) + Send + Sync + 'static) -> Self {
        Self::with_timing(backend, Timing::default(), on_event)
    }

    /// A service with explicit timing (tests use short values).
    pub fn with_timing(
        backend: B,
        timing: Timing,
        on_event: impl Fn(ClipboardEvent) + Send + Sync + 'static,
    ) -> Self {
        ClipboardService {
            inner: Arc::new(Inner {
                backend,
                timing,
                sink: Arc::new(on_event),
                write_lock: Mutex::new(()),
                generation: AtomicU64::new(0),
                pending_clear: Mutex::new(None),
            }),
        }
    }

    /// Copies redacted text with the privacy formats on a worker thread and returns at once.
    /// With `auto_clear`, the clipboard is emptied after that time unless something else was
    /// copied in between.
    pub fn copy(&self, text: &RedactedText, auto_clear: Option<Duration>) {
        let text = text.as_str().to_string();
        let inner = Arc::clone(&self.inner);
        let generation = inner.generation.fetch_add(1, Ordering::SeqCst) + 1;
        // A new copy cancels the pending auto-clear of the previous one.
        let cancel_rx = {
            let mut pending = inner
                .pending_clear
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            *pending = None;
            auto_clear.map(|_| {
                let (tx, rx) = mpsc::channel::<()>();
                *pending = Some(tx);
                rx
            })
        };
        let spawned = thread::Builder::new()
            .name("ams-clipboard".into())
            .spawn(move || run_copy(&inner, &text, generation, auto_clear, cancel_rx));
        if spawned.is_err() {
            (self.inner.sink)(ClipboardEvent::Failed);
        }
    }

    /// Cancels a pending auto-clear without touching the clipboard.
    pub fn cancel_auto_clear(&self) {
        *self
            .inner
            .pending_clear
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = None;
    }
}

fn run_copy<B: ClipboardBackend>(
    inner: &Inner<B>,
    text: &str,
    generation: u64,
    auto_clear: Option<Duration>,
    cancel_rx: Option<mpsc::Receiver<()>>,
) {
    let sequence = {
        let _w = inner
            .write_lock
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        match retry(inner.timing, || {
            inner.backend.write(text, PrivacyFormats::ALL)
        }) {
            Ok(()) => inner.backend.sequence_number(),
            Err(BackendError::Busy) => return (inner.sink)(ClipboardEvent::Busy),
            Err(BackendError::Failed) => return (inner.sink)(ClipboardEvent::Failed),
        }
    };
    (inner.sink)(ClipboardEvent::Copied);
    let (Some(delay), Some(rx)) = (auto_clear, cancel_rx) else {
        return;
    };
    // The sender is dropped when a newer copy or `cancel_auto_clear` replaces it: that cancels.
    if !matches!(rx.recv_timeout(delay), Err(RecvTimeoutError::Timeout)) {
        return;
    }
    if inner.generation.load(Ordering::SeqCst) != generation {
        return;
    }
    let _w = inner
        .write_lock
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    if inner.backend.sequence_number() != sequence {
        return (inner.sink)(ClipboardEvent::AutoClearSkipped);
    }
    match retry(inner.timing, || inner.backend.clear()) {
        Ok(()) => (inner.sink)(ClipboardEvent::AutoCleared),
        Err(_) => (inner.sink)(ClipboardEvent::AutoClearFailed),
    }
}

// ---------------------------------------------------------------- Windows backend

#[link(name = "user32")]
unsafe extern "system" {
    fn GetClipboardSequenceNumber() -> u32;
}

/// The Windows clipboard through `arboard`.
#[derive(Debug, Default)]
pub struct ArboardBackend;

fn map_arboard(e: &arboard::Error) -> BackendError {
    match e {
        arboard::Error::ClipboardOccupied => BackendError::Busy,
        _ => BackendError::Failed,
    }
}

impl ClipboardBackend for ArboardBackend {
    fn write(&self, text: &str, formats: PrivacyFormats) -> Result<(), BackendError> {
        use arboard::SetExtWindows;
        let mut clipboard = arboard::Clipboard::new().map_err(|e| map_arboard(&e))?;
        let mut set = clipboard.set();
        if formats.exclude_from_monitoring {
            set = set.exclude_from_monitoring();
        }
        if formats.exclude_from_cloud {
            set = set.exclude_from_cloud();
        }
        if formats.exclude_from_history {
            set = set.exclude_from_history();
        }
        set.text(text.to_string()).map_err(|e| map_arboard(&e))
    }

    fn sequence_number(&self) -> u32 {
        // SAFETY: `GetClipboardSequenceNumber` takes no argument and has no precondition.
        unsafe { GetClipboardSequenceNumber() }
    }

    fn clear(&self) -> Result<(), BackendError> {
        arboard::Clipboard::new()
            .and_then(|mut c| c.clear())
            .map_err(|e| map_arboard(&e))
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::AtomicU32;
    use std::sync::mpsc::Receiver;

    use ams_core::redact::Redactor;

    use super::*;

    /// In-memory clipboard. A write raises the sequence number by 3, like the real one.
    #[derive(Default)]
    struct FakeClipboard {
        state: Mutex<FakeState>,
        busy_for: AtomicU32,
        always_busy: std::sync::atomic::AtomicBool,
        write_attempts: AtomicU32,
    }

    #[derive(Default)]
    struct FakeState {
        text: Option<String>,
        formats: Option<PrivacyFormats>,
        sequence: u32,
        clears: u32,
    }

    impl FakeClipboard {
        fn user_copies(&self, text: &str) {
            let mut s = self.state.lock().unwrap();
            s.text = Some(text.to_string());
            s.formats = None;
            s.sequence += 3;
        }
        fn text(&self) -> Option<String> {
            self.state.lock().unwrap().text.clone()
        }
    }

    impl ClipboardBackend for Arc<FakeClipboard> {
        fn write(&self, text: &str, formats: PrivacyFormats) -> Result<(), BackendError> {
            self.write_attempts.fetch_add(1, Ordering::SeqCst);
            if self.always_busy.load(Ordering::SeqCst) {
                return Err(BackendError::Busy);
            }
            let left = self.busy_for.load(Ordering::SeqCst);
            if left > 0 {
                self.busy_for.store(left - 1, Ordering::SeqCst);
                return Err(BackendError::Busy);
            }
            let mut s = self.state.lock().unwrap();
            s.text = Some(text.to_string());
            s.formats = Some(formats);
            s.sequence += 3;
            Ok(())
        }
        fn sequence_number(&self) -> u32 {
            self.state.lock().unwrap().sequence
        }
        fn clear(&self) -> Result<(), BackendError> {
            let mut s = self.state.lock().unwrap();
            s.text = None;
            s.sequence += 1;
            s.clears += 1;
            Ok(())
        }
    }

    const FAST: Timing = Timing {
        retry_interval: Duration::from_millis(1),
        retry_limit: Duration::from_millis(60),
    };

    fn service(
        fake: &Arc<FakeClipboard>,
    ) -> (
        ClipboardService<Arc<FakeClipboard>>,
        Receiver<ClipboardEvent>,
    ) {
        let (tx, rx) = mpsc::channel();
        let tx = Mutex::new(tx);
        let s = ClipboardService::with_timing(Arc::clone(fake), FAST, move |e| {
            let _ = tx.lock().unwrap().send(e);
        });
        (s, rx)
    }

    fn next(rx: &Receiver<ClipboardEvent>) -> ClipboardEvent {
        rx.recv_timeout(Duration::from_secs(5)).expect("an event")
    }

    fn redacted(s: &str) -> RedactedText {
        Redactor::new().redact_text(s)
    }

    #[test]
    fn the_product_timing_is_10_ms_for_3_s() {
        assert_eq!(RETRY_INTERVAL, Duration::from_millis(10));
        assert_eq!(RETRY_LIMIT, Duration::from_secs(3));
        let t = Timing::default();
        assert_eq!(
            (t.retry_interval, t.retry_limit),
            (RETRY_INTERVAL, RETRY_LIMIT)
        );
    }

    #[test]
    fn a_copy_writes_the_redacted_text_with_all_three_privacy_formats() {
        let fake = Arc::new(FakeClipboard::default());
        let (svc, rx) = service(&fake);
        let secret = "sk-live-AMSSENTINEL1234567890abcdef";
        svc.copy(&redacted(&format!("API_KEY={secret}\nname=a")), None);
        assert_eq!(next(&rx), ClipboardEvent::Copied);
        let text = fake.text().unwrap();
        assert!(!text.contains(secret), "{text}");
        assert!(text.contains("name=a"));
        let formats = fake.state.lock().unwrap().formats.unwrap();
        assert_eq!(formats, PrivacyFormats::ALL);
        assert!(
            formats.exclude_from_monitoring
                && formats.exclude_from_history
                && formats.exclude_from_cloud
        );
    }

    #[test]
    fn a_busy_clipboard_is_retried_until_it_is_free() {
        let fake = Arc::new(FakeClipboard::default());
        fake.busy_for.store(5, Ordering::SeqCst);
        let (svc, rx) = service(&fake);
        svc.copy(&redacted("hello"), None);
        assert_eq!(next(&rx), ClipboardEvent::Copied);
        assert_eq!(fake.write_attempts.load(Ordering::SeqCst), 6);
        assert_eq!(fake.text().as_deref(), Some("hello"));
    }

    #[test]
    fn a_clipboard_busy_for_the_whole_limit_reports_busy_and_writes_nothing() {
        let fake = Arc::new(FakeClipboard::default());
        fake.always_busy.store(true, Ordering::SeqCst);
        let (svc, rx) = service(&fake);
        let t = Instant::now();
        svc.copy(&redacted("hello"), None);
        assert_eq!(next(&rx), ClipboardEvent::Busy);
        assert!(t.elapsed() >= FAST.retry_limit);
        assert!(fake.write_attempts.load(Ordering::SeqCst) > 3);
        assert_eq!(fake.text(), None);
    }

    #[test]
    fn auto_clear_empties_an_untouched_clipboard() {
        let fake = Arc::new(FakeClipboard::default());
        let (svc, rx) = service(&fake);
        svc.copy(&redacted("secret-ish"), Some(Duration::from_millis(30)));
        assert_eq!(next(&rx), ClipboardEvent::Copied);
        assert_eq!(next(&rx), ClipboardEvent::AutoCleared);
        assert_eq!(fake.text(), None);
    }

    #[test]
    fn auto_clear_leaves_a_later_user_copy_alone() {
        let fake = Arc::new(FakeClipboard::default());
        let (svc, rx) = service(&fake);
        svc.copy(&redacted("ours"), Some(Duration::from_millis(100)));
        assert_eq!(next(&rx), ClipboardEvent::Copied);
        fake.user_copies("USER-COPIED-LATER");
        assert_eq!(next(&rx), ClipboardEvent::AutoClearSkipped);
        assert_eq!(fake.text().as_deref(), Some("USER-COPIED-LATER"));
        assert_eq!(fake.state.lock().unwrap().clears, 0);
    }

    #[test]
    fn the_sequence_number_is_compared_for_equality_not_plus_one() {
        // The fake raises the number by 3 per write; a "+1" rule would never clear.
        let fake = Arc::new(FakeClipboard::default());
        let (svc, rx) = service(&fake);
        svc.copy(&redacted("x"), Some(Duration::from_millis(10)));
        assert_eq!(next(&rx), ClipboardEvent::Copied);
        assert_eq!(next(&rx), ClipboardEvent::AutoCleared);
        assert_eq!(fake.state.lock().unwrap().sequence, 4);
    }

    #[test]
    fn without_auto_clear_nothing_is_cleared() {
        let fake = Arc::new(FakeClipboard::default());
        let (svc, rx) = service(&fake);
        svc.copy(&redacted("keep"), None);
        assert_eq!(next(&rx), ClipboardEvent::Copied);
        assert!(rx.recv_timeout(Duration::from_millis(150)).is_err());
        assert_eq!(fake.text().as_deref(), Some("keep"));
    }

    #[test]
    fn a_new_copy_cancels_the_pending_auto_clear_of_the_old_one() {
        let fake = Arc::new(FakeClipboard::default());
        let (svc, rx) = service(&fake);
        svc.copy(&redacted("first"), Some(Duration::from_millis(80)));
        assert_eq!(next(&rx), ClipboardEvent::Copied);
        svc.copy(&redacted("second"), None);
        assert_eq!(next(&rx), ClipboardEvent::Copied);
        assert!(rx.recv_timeout(Duration::from_millis(250)).is_err());
        assert_eq!(fake.text().as_deref(), Some("second"));
        assert_eq!(fake.state.lock().unwrap().clears, 0);
    }

    #[test]
    fn cancel_auto_clear_keeps_the_text() {
        let fake = Arc::new(FakeClipboard::default());
        let (svc, rx) = service(&fake);
        svc.copy(&redacted("stay"), Some(Duration::from_millis(80)));
        assert_eq!(next(&rx), ClipboardEvent::Copied);
        svc.cancel_auto_clear();
        assert!(rx.recv_timeout(Duration::from_millis(250)).is_err());
        assert_eq!(fake.text().as_deref(), Some("stay"));
    }

    #[test]
    fn the_copy_call_does_not_wait_for_a_busy_clipboard() {
        let fake = Arc::new(FakeClipboard::default());
        fake.always_busy.store(true, Ordering::SeqCst);
        let slow = Timing {
            retry_interval: Duration::from_millis(10),
            retry_limit: Duration::from_millis(400),
        };
        let svc = ClipboardService::with_timing(Arc::clone(&fake), slow, |_| {});
        let t = Instant::now();
        svc.copy(&redacted("x"), None);
        assert!(
            t.elapsed() < Duration::from_millis(100),
            "copy blocked the caller"
        );
    }

    /// Writes the real Windows clipboard, so it needs an owner yes before anyone runs it: it
    /// replaces whatever the user has copied. Run on demand with
    /// `cargo test -p ams-platform --lib clipboard -- --ignored` after the owner agrees.
    #[test]
    #[ignore = "writes the real clipboard; needs an owner yes"]
    fn real_clipboard_round_trip_with_auto_clear() {
        let (tx, rx) = mpsc::channel();
        let tx = Mutex::new(tx);
        let svc = ClipboardService::new(ArboardBackend, move |e| {
            let _ = tx.lock().unwrap().send(e);
        });
        svc.copy(
            &redacted("AMS clipboard test"),
            Some(Duration::from_millis(500)),
        );
        assert_eq!(next(&rx), ClipboardEvent::Copied);
        assert_eq!(next(&rx), ClipboardEvent::AutoCleared);
    }
}
