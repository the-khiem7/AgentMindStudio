#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::print_stdout
)]
//! TST-49 on the release-form build: the window of the packaged `ams.exe` opens, stays up for a few
//! seconds and closes through its close request, and the process ends with exit code 0 and was not
//! elevated. It is the only test that starts the application with a window, so it is ignored and
//! needs the owner's yes per run (AMS-D111): the window is shown in the owner's remote session.
//!
//! What it may change: the window appears for at most 10 s and takes the foreground of that session.
//! The data folder of the run is a sandbox under `%TEMP%` that the test creates and deletes, the
//! instance key is its own, and no client file, no skill folder and nothing of the user's profile is
//! read or written (the application starts read-only and no scan is pressed). Rollback: close the
//! window by hand if the test is stopped; nothing else remains.
//!
//! Run (after `cargo xtask package`, with the folder of the unzipped package, or the shared release
//! folder of the build):
//! `$env:AMS_RELEASE_DIR = '<folder that holds the packaged exe>'; cargo test -p agentmindstudio --test release_window -- --ignored --nocapture tst_49`
//! The default folder is `target\release` of the workspace.

use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

/// The window stays up for this long before the test asks it to close.
const SHOWN: Duration = Duration::from_secs(4);
/// The whole run, from the start to the end of the process.
const LIMIT: Duration = Duration::from_secs(10);

struct Kill(Child);
impl Drop for Kill {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn release_dir() -> PathBuf {
    std::env::var_os("AMS_RELEASE_DIR").map_or_else(
        || {
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .ancestors()
                .nth(2)
                .map(|r| r.join("target").join("release"))
                .unwrap_or_default()
        },
        PathBuf::from,
    )
}

#[test]
#[ignore = "opens the release window for at most 10 s and takes the foreground; needs the owner's yes per run"]
fn tst_49_the_release_window_opens_and_closes_cleanly() {
    let exe = release_dir().join(["ams", ".exe"].concat());
    assert!(exe.is_file(), "no packaged exe at {}", exe.display());
    let data = tempfile::tempdir().unwrap();
    let key = format!("tst49-{}", std::process::id());
    let started = Instant::now();
    let mut child = Kill(
        Command::new(&exe)
            .env_remove("AMS_NO_WINDOW")
            .env("AMS_DATA_DIR", data.path())
            .env("AMS_INSTANCE_KEY", &key)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("the packaged exe starts"),
    );
    let pid = child.0.id();
    // the window is up: wait for it, then keep it for a few seconds
    while ams_platform::window::windows_of(pid) == 0 {
        assert!(
            child.0.try_wait().unwrap().is_none(),
            "the process ended before a window was shown"
        );
        assert!(
            started.elapsed() < LIMIT - Duration::from_secs(4),
            "no window within the time limit"
        );
        std::thread::sleep(Duration::from_millis(100));
    }
    println!("window shown after {} ms", started.elapsed().as_millis());
    std::thread::sleep(SHOWN);
    let asked = ams_platform::window::close_windows_of(pid);
    assert!(asked >= 1, "no window was asked to close");
    let status = loop {
        if let Some(s) = child.0.try_wait().unwrap() {
            break s;
        }
        assert!(
            started.elapsed() < LIMIT,
            "the process did not end within {} s of its start",
            LIMIT.as_secs()
        );
        std::thread::sleep(Duration::from_millis(50));
    };
    println!(
        "closed after {} ms, exit {:?}",
        started.elapsed().as_millis(),
        status.code()
    );
    // exit 0 is a clean end; 6 is the code of a refused elevated start (AMS-BIN-001)
    assert_eq!(status.code(), Some(0), "a clean exit is code 0");
    let logs = data.path().join("logs");
    assert!(
        logs.is_dir(),
        "the run wrote its log in the sandbox data folder"
    );
}
