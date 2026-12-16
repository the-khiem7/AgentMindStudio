#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)] // test code
//! The first start opens the log in the app data folder, redacts what the entry logs and writes
//! the `start` and `shutdown` records. One test: the logger is process-wide.
//! Run: cargo test -p agentmindstudio --test shell_logging
use ams_app::exit::Exit;
use ams_app::shell::{Options, UiOutcome, run};

const SENTINEL: &str = "AMSSENTINEL-9f3c71d2-sk-live-DoNotLog";

#[test]
fn the_log_holds_start_and_shutdown_and_no_secret() {
    let dir = tempfile::tempdir().unwrap();
    let opts = Options {
        instance_key: format!("t{}-log", std::process::id()),
        data_dir: Some(dir.path().to_path_buf()),
        ..Options::default()
    };
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let exit = run(
        &["opened-file".to_string()],
        opts,
        |ctx| {
            assert_eq!(ctx.log_dir, dir.path().join("logs"));
            tracing::info!(token = SENTINEL, "entry running");
            UiOutcome::Failed
        },
        &mut out,
        &mut err,
    );
    assert_eq!(exit, Exit::Failure);

    let logs = dir.path().join("logs");
    let mut text = String::new();
    for e in std::fs::read_dir(&logs).unwrap().flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        assert!(name.starts_with("ams.") && name.ends_with(".log"), "{name}");
        text.push_str(&std::fs::read_to_string(e.path()).unwrap());
    }
    assert!(text.contains("start"), "{text}");
    assert!(text.contains("entry running"), "{text}");
    assert!(
        text.contains("shutdown") && text.contains("exit=1"),
        "{text}"
    );
    assert!(!text.contains(SENTINEL), "{text}");
    // The argument count is logged, never the arguments.
    assert!(!text.contains("opened-file"), "{text}");
}
