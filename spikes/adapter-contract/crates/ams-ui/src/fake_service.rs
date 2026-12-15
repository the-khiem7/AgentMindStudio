//! Simulated service side of the boundary. It holds only a `Weak` window handle and owned data;
//! every UI change goes through `upgrade_in_event_loop`.
use crate::MainWindow;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

/// Latest-wins progress cell with at most one pending UI closure, refreshed about every 33 ms.
#[derive(Default)]
pub struct Coalescer {
    latest: AtomicU64,
    pending: AtomicBool,
    last_post: Mutex<Option<Instant>>,
    pub posted: AtomicU64,
    pub applied: AtomicU64,
}

impl Coalescer {
    pub fn progress(self: &std::sync::Arc<Self>, w: &slint::Weak<MainWindow>, v: u64, force: bool) {
        self.latest.store(v, Ordering::Relaxed);
        if self.pending.load(Ordering::Acquire) && !force {
            return;
        }
        let due = match self.last_post.lock() {
            Ok(mut g) => {
                let due = force || g.is_none_or(|t| t.elapsed() >= Duration::from_millis(33));
                if due {
                    *g = Some(Instant::now());
                }
                due
            }
            Err(_) => false,
        };
        if !due || self.pending.swap(true, Ordering::AcqRel) && !force {
            return;
        }
        self.posted.fetch_add(1, Ordering::Relaxed);
        let me = self.clone();
        let _ = w.upgrade_in_event_loop(move |ui| {
            me.pending.store(false, Ordering::Release);
            me.applied.fetch_add(1, Ordering::Relaxed);
            ui.set_done(i32::try_from(me.latest.load(Ordering::Relaxed) % 1_000_000).unwrap_or(0));
            ui.set_total(1_000_000);
        });
    }
}

/// Produce progress at full speed for `dur`; returns the number of events produced.
pub fn run_coalesced(co: &std::sync::Arc<Coalescer>, w: &slint::Weak<MainWindow>, dur: Duration) -> u64 {
    let start = Instant::now();
    let mut n = 0u64;
    while start.elapsed() < dur {
        for _ in 0..1000 {
            n += 1;
            co.progress(w, n, false);
        }
    }
    co.progress(w, n, true);
    n
}

/// The control: one closure per event, no coalescing.
pub fn run_naive(w: &slint::Weak<MainWindow>, events: u64) {
    for i in 0..events {
        let _ = w.upgrade_in_event_loop(move |ui| {
            ui.set_done(i32::try_from(i).unwrap_or(0));
            ui.set_total(i32::try_from(events).unwrap_or(0));
        });
    }
}
