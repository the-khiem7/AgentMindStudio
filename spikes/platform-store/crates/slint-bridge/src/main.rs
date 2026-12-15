//! P11 Slint bridge probe.
//!   slint-bridge <variant> <fixture-root>
//!   variants: idle | A (upgrade_in_event_loop per file) | B (coalesced to 20 Hz) | C (tokio runtime, spawn_blocking, cancel)
use std::cell::RefCell;
use std::io::Read;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use platform_primitives::scan::scan_std;
use sha2::{Digest, Sha256};

slint::include_modules!();

struct Shared {
    sent: AtomicU64,
    processed: AtomicU64,
}

fn hash_file(p: &std::path::Path, buf: &mut Vec<u8>, h: &mut Sha256) {
    if let Ok(mut f) = std::fs::File::open(p) {
        buf.resize(1 << 20, 0);
        loop {
            match f.read(buf) {
                Ok(0) | Err(_) => break,
                Ok(n) => h.update(&buf[..n]),
            }
        }
    }
}

/// Worker: scans, hashes every file and reports progress through `report(done, total_hint)`.
fn worker(root: PathBuf, total: u64, cancel: Arc<AtomicBool>, mut report: impl FnMut(u64, bool)) -> (u64, bool) {
    let mut done = 0u64;
    let mut buf = Vec::new();
    let mut h = Sha256::new();
    let st = scan_std(&root, 32, 10_000_000, &cancel, &mut |p, _| {
        hash_file(p, &mut buf, &mut h);
        done += 1;
        report(done, false);
    })
    .unwrap();
    let _ = total;
    report(done, true);
    (done, st.cancelled)
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let variant = a[1].clone();
    let root = PathBuf::from(&a[2]);
    let total = 100_000u64;
    let ui = Bridge::new().unwrap();
    ui.show().unwrap();
    let shared = Arc::new(Shared { sent: AtomicU64::new(0), processed: AtomicU64::new(0) });
    let gaps: Arc<std::sync::Mutex<Vec<f64>>> = Arc::new(std::sync::Mutex::new(Vec::new()));
    let peak_queue = Arc::new(AtomicU64::new(0));
    let last = Rc::new(RefCell::new(Instant::now()));
    let max_secs: u64 = std::env::var("AMS_BRIDGE_TIMEOUT").ok().and_then(|s| s.parse().ok()).unwrap_or(120);
    let timer = slint::Timer::default();
    {
        let (gaps, last, sh, pq) = (gaps.clone(), last.clone(), shared.clone(), peak_queue.clone());
        timer.start(slint::TimerMode::Repeated, Duration::from_millis(16), move || {
            let now = Instant::now();
            gaps.lock().unwrap().push(now.duration_since(*last.borrow()).as_secs_f64() * 1000.0);
            *last.borrow_mut() = now;
            let q = sh.sent.load(Ordering::Relaxed).saturating_sub(sh.processed.load(Ordering::Relaxed));
            pq.fetch_max(q, Ordering::Relaxed);
        });
    }
    let started = Instant::now();
    let cancel = Arc::new(AtomicBool::new(false));
    let weak = ui.as_weak();
    let finish_weak = ui.as_weak();
    let variant2 = variant.clone();
    let result = Arc::new(std::sync::Mutex::new(String::new()));
    let result2 = result.clone();
    let finish = {
        let sh = shared.clone();
        move |files: u64, cancelled: bool, extra: String| {
            let elapsed = started.elapsed();
            let sent = sh.sent.load(Ordering::Relaxed);
            *result2.lock().unwrap() = format!("worker finished: files={files} cancelled={cancelled} elapsed={elapsed:?} events_sent={sent} {extra}");
            let _ = finish_weak.upgrade_in_event_loop(|_| {
                let _ = slint::quit_event_loop();
            });
        }
    };

    match variant.as_str() {
        "idle" => {
            let fw = ui.as_weak();
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_secs(10));
                let _ = fw.upgrade_in_event_loop(|_| {
                    let _ = slint::quit_event_loop();
                });
            });
            *result.lock().unwrap() = "idle 10 s, no worker".into();
        }
        "A" => {
            let (sh, c) = (shared.clone(), cancel.clone());
            std::thread::spawn(move || {
                let (files, cancelled) = worker(root, total, c, |done, last| {
                    if last {
                        return;
                    }
                    sh.sent.fetch_add(1, Ordering::Relaxed);
                    let sh2 = sh.clone();
                    let _ = weak.upgrade_in_event_loop(move |ui| {
                        ui.set_progress(done as f32 / 100_000.0);
                        ui.set_label(format!("{done} files").into());
                        sh2.processed.fetch_add(1, Ordering::Relaxed);
                    });
                });
                finish(files, cancelled, String::new());
            });
        }
        "B" => {
            let (sh, c) = (shared.clone(), cancel.clone());
            std::thread::spawn(move || {
                let mut last_sent = Instant::now() - Duration::from_secs(1);
                let (files, cancelled) = worker(root, total, c, |done, last| {
                    if last || last_sent.elapsed() < Duration::from_millis(50) {
                        return;
                    }
                    last_sent = Instant::now();
                    sh.sent.fetch_add(1, Ordering::Relaxed);
                    let sh2 = sh.clone();
                    let _ = weak.upgrade_in_event_loop(move |ui| {
                        ui.set_progress(done as f32 / 100_000.0);
                        ui.set_label(format!("{done} files").into());
                        sh2.processed.fetch_add(1, Ordering::Relaxed);
                    });
                });
                finish(files, cancelled, String::new());
            });
        }
        "C" => {
            // tokio runtime owned by the app; the scan runs in spawn_blocking and is cancelled after 2 s
            let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_time().build().unwrap();
            let (sh, c) = (shared.clone(), cancel.clone());
            let c_for_timer = cancel.clone();
            let cancel_requested: Arc<std::sync::Mutex<Option<Instant>>> = Arc::new(std::sync::Mutex::new(None));
            let cr = cancel_requested.clone();
            rt.spawn(async move {
                tokio::time::sleep(Duration::from_secs(2)).await;
                *cr.lock().unwrap() = Some(Instant::now());
                c_for_timer.store(true, Ordering::SeqCst);
            });
            let root2 = root.clone();
            let h = rt.spawn_blocking(move || {
                let mut last_sent = Instant::now() - Duration::from_secs(1);
                let r = worker(root2, total, c, |done, last| {
                    if last || last_sent.elapsed() < Duration::from_millis(50) {
                        return;
                    }
                    last_sent = Instant::now();
                    sh.sent.fetch_add(1, Ordering::Relaxed);
                    let sh2 = sh.clone();
                    let _ = weak.upgrade_in_event_loop(move |ui| {
                        ui.set_progress(done as f32 / 100_000.0);
                        ui.set_label(format!("{done} files").into());
                        sh2.processed.fetch_add(1, Ordering::Relaxed);
                    });
                });
                (r, Instant::now())
            });
            // second task: a blocking loop WITHOUT a cooperative check, aborted from outside
            let counter = Arc::new(AtomicU64::new(0));
            let c2 = counter.clone();
            let h2 = rt.spawn_blocking(move || {
                let t = Instant::now();
                while t.elapsed() < Duration::from_secs(3) {
                    c2.fetch_add(1, Ordering::Relaxed);
                    std::thread::sleep(Duration::from_millis(1));
                }
            });
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(500));
                h2.abort();
                let at_abort = counter.load(Ordering::Relaxed);
                std::thread::sleep(Duration::from_millis(500));
                let after = counter.load(Ordering::Relaxed);
                let abort_note = format!("abort_demo: spawn_blocking loop without a cooperative check, abort() called at {at_abort} iterations, 500 ms later {after} iterations (still running={})", after > at_abort);
                let ((files, cancelled), stopped) = rt.block_on(h).unwrap();
                let lat = cancel_requested.lock().unwrap().map(|r| stopped.saturating_duration_since(r));
                finish(files, cancelled, format!("cancel_to_stop={lat:?} {abort_note}"));
                rt.shutdown_background();
            });
        }
        _ => panic!("variant"),
    }
    let summarize = {
        let (gaps, pq, result, variant) = (gaps.clone(), peak_queue.clone(), result.clone(), variant.clone());
        move |tag: &str| {
            let g = gaps.lock().unwrap();
            let mut s: Vec<f64> = g.clone();
            s.sort_by(|a, b| a.partial_cmp(b).unwrap());
            let over50 = g.iter().filter(|x| **x > 50.0).count();
            let over100 = g.iter().filter(|x| **x > 100.0).count();
            println!(
                "RESULT P11.{variant}{tag} {} | timer ticks={} median_gap={:.1} ms p99_gap={:.1} ms max_gap={:.1} ms gaps>50ms={over50} gaps>100ms={over100} | peak_queue(events sent - processed, sampled per tick)={}",
                result.lock().unwrap(),
                g.len(),
                s[s.len() / 2],
                s[(s.len() as f64 * 0.99) as usize],
                s[s.len() - 1],
                pq.load(Ordering::Relaxed)
            );
        }
    };
    // watchdog: if the event loop is starved or the run is too long, print what we have and exit
    {
        let (sum2, sh, cancel2) = (summarize.clone(), shared.clone(), cancel.clone());
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(max_secs));
            cancel2.store(true, Ordering::SeqCst);
            std::thread::sleep(Duration::from_secs(5));
            println!("watchdog: run exceeded {max_secs} s; events sent={} processed={}", sh.sent.load(Ordering::Relaxed), sh.processed.load(Ordering::Relaxed));
            sum2(" (WATCHDOG)");
            std::process::exit(2);
        });
    }
    ui.run().unwrap();
    summarize("");
}
