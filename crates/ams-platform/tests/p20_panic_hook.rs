#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)] // test code
//! P20 (AMS-D44): the panic hook logs the code, location, thread and incident id, never the
//! payload, and flushes the file when the main thread panics. One test only: the hook and the
//! logger are process-wide.
//! Run: cargo test -p ams-platform --test p20_panic_hook
use ams_platform::logging::{LogConfig, Logging, last_incident};

const SENTINEL: &str = "AMSSENTINEL-9f3c71d2-sk-live-DoNotLog";

#[test]
fn a_panic_is_logged_without_its_payload_and_the_file_is_flushed() {
    let dir = tempfile::tempdir().unwrap();
    let guard = Logging::build(&LogConfig::new(dir.path()))
        .unwrap()
        .install_global()
        .unwrap();

    // A worker thread: the process lives on and the payload stays out of the log.
    let worker = std::thread::Builder::new()
        .name("worker-1".into())
        .spawn(|| panic!("worker failed with {SENTINEL}"))
        .unwrap();
    assert!(worker.join().is_err());
    let worker_incident = last_incident().expect("an incident id");
    assert_eq!(worker_incident.len(), 8);

    // A thread named like the main thread: the hook writes the queue out before the thread dies.
    let main_like = std::thread::Builder::new()
        .name("main".into())
        .spawn(|| panic!("main failed with {SENTINEL}"))
        .unwrap();
    assert!(main_like.join().is_err());
    let main_incident = last_incident().unwrap();
    assert_ne!(main_incident, worker_incident);

    // The hook closed the writer, so the file already holds both records.
    let mut text = String::new();
    for e in std::fs::read_dir(dir.path()).unwrap().flatten() {
        text.push_str(&std::fs::read_to_string(e.path()).unwrap());
    }
    drop(guard);
    assert!(
        !text.contains(SENTINEL),
        "the payload reached the log:\n{text}"
    );
    assert!(!text.contains("backtrace") && !text.contains("stack backtrace"));
    assert!(
        text.contains("code=\"panic\"") || text.contains("code=panic"),
        "{text}"
    );
    assert!(
        text.contains("worker-1") && text.contains(&worker_incident),
        "{text}"
    );
    assert!(text.contains(&main_incident), "{text}");
    assert!(text.contains("p20_panic_hook.rs"), "{text}");
}
