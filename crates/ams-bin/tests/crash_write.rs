#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::print_stdout
)]
//! TST-43 with a real crash: a child process (this test binary, started again with one ignored
//! test selected) applies a two-file plan on a sandbox profile through the real service, the real
//! ports and the real store, and stops at a chosen step. The parent kills it there
//! (`TerminateProcess`), opens the service again on the same profile and checks that the start
//! shows the operation as recovery required and that the recovery action brings every file back.
//! The child has a hard timeout and a kill-on-drop guard; nothing opens a window.
mod common;

use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::sync::mpsc;
use std::time::Duration;

use ams_app::app::WriteHooks;
use ams_platform::filesnap::SnapPoint;
use ams_platform::filewrite::WritePoint;
use ams_service_api::{CancelToken, WriteService};
use ams_view::{ApplyResultView, ClientId, Mode, OperationStateView, PathProgressView};
use common::Profile;
use common::write::*;

const CHILD_ENV: &str = "AMS_CRASH_CHILD_SANDBOX";
const STEP_ENV: &str = "AMS_CRASH_CHILD_STEP";

struct KillOnDrop(Child);
impl Drop for KillOnDrop {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Blocks the calling thread for good: the parent kills the process while it waits here.
fn hold(tag: &str) -> ! {
    println!("HOLD {tag}");
    let _ = std::io::stdout().flush();
    loop {
        std::thread::sleep(Duration::from_secs(1));
    }
}

/// The child side. It does nothing unless the parent started it with the sandbox variable.
#[test]
#[ignore = "started by the crash tests as a child process"]
fn crash_child() {
    let Ok(root) = std::env::var(CHILD_ENV) else {
        return;
    };
    let step = std::env::var(STEP_ENV).unwrap_or_default();
    let p = std::mem::ManuallyDrop::into_inner(Profile::existing(Path::new(&root)));
    let step2 = step.clone();
    let mut hooks = WriteHooks::default();
    let written = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let w2 = Arc::clone(&written);
    hooks.write = Some(Arc::new(move |point, _path| {
        let n = || w2.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        match (step2.as_str(), point) {
            // the first file is replaced; the process dies before the second is touched
            ("between-files", WritePoint::AfterReplace) if n() == 0 => hold("between-files"),
            // the second file has its temporary file written and not yet replaced
            ("second-temp", WritePoint::TempWritten) if n() == 1 => hold("second-temp"),
            _ => {}
        }
        None
    }));
    if step == "snapshot" {
        hooks.snapshot = Some(Arc::new(|point| {
            if point == SnapPoint::AfterEntry(1) {
                hold("snapshot");
            }
            None
        }));
    }
    let w = World::over(p, hooks);
    w.standard();
    let k = w.binding(ClientId::Codex, "local-tool");
    let kilo = w.binding(ClientId::Kilo, "local-tool");
    let review = w
        .write
        .create_plan(remove_everywhere(vec![k, kilo]))
        .unwrap();
    println!("PLANNED {}", review.targets.len());
    let _ = w.apply_review(&review);
    // the hook did not stop the run: tell the parent and leave without removing the sandbox
    println!("FINISHED");
    let _ = std::io::stdout().flush();
    std::process::exit(3);
}

/// Starts the child on `root` at `step`; returns the guard once it holds (60 s limit).
fn start_child(root: &Path, step: &str) -> KillOnDrop {
    let mut child = Command::new(std::env::current_exe().unwrap())
        .args([
            "crash_child",
            "--exact",
            "--ignored",
            "--nocapture",
            "--test-threads=1",
        ])
        .env(CHILD_ENV, root)
        .env(STEP_ENV, step)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let out = child.stdout.take().unwrap();
    let guard = KillOnDrop(child);
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        for line in BufReader::new(out).lines().map_while(Result::ok) {
            let done = line.starts_with("HOLD") || line.starts_with("FINISHED");
            let _ = tx.send(line);
            if done {
                break;
            }
        }
    });
    loop {
        let line = rx
            .recv_timeout(Duration::from_secs(60))
            .expect("the child did not reach its step within 60 s");
        if line.starts_with("FINISHED") {
            panic!("the child finished without stopping at {step}");
        }
        if line.starts_with(&format!("HOLD {step}")) {
            return guard;
        }
    }
}

fn hashes(w: &World) -> (String, String) {
    (sha(&w.codex_path()), sha(&w.kilo_path()))
}

struct Crash {
    snapshot_folders: usize,
    temp_files_after_kill: usize,
    paths: Vec<PathProgressView>,
}

fn kill_and_recover(step: &str) -> Crash {
    let p = Profile::new(&format!("crash-{step}"));
    p.five_surfaces();
    let root: PathBuf = p.sandbox.root.clone();
    let before = {
        let w = World::over(p, WriteHooks::default());
        let h = hashes(&w);
        // hand the sandbox to the child: keep the folder, drop this service
        let World { p, svc, write, .. } = w;
        drop(write);
        drop(svc);
        std::mem::forget(p);
        h
    };
    let guard = start_child(&root, step);
    drop(guard); // TerminateProcess while the operation is in flight

    // the next start: read-only, the operation shows as recovery required
    let p = Profile::existing(&root);
    let w = World::over(std::mem::ManuallyDrop::into_inner(p), WriteHooks::default());
    assert_eq!(
        ams_service_api::Service::settings(&*w.svc).unwrap().mode,
        Mode::ReadOnly
    );
    let temp_files_after_kill =
        w.temp_files(&w.codex_path()).len() + w.temp_files(&w.kilo_path()).len();
    let h = w.history();
    assert_eq!(h.recovery_required, 1, "{step}: {:?}", h.rows);
    let row = h.rows[0].clone();
    assert_eq!(row.state, OperationStateView::RecoveryRequired);
    assert_eq!(row.code, Some("AMS-ENG-016"));
    // the recovery action needs Standard mode, then brings every file back
    assert!(w.write.recover(row.operation).is_err());
    w.standard();
    let out = w.write.recover(row.operation).unwrap();
    assert_eq!(out.result, ApplyResultView::Recovered, "{step}");
    assert_eq!(hashes(&w), before, "{step}: the originals are back");
    let after = w.history();
    assert_eq!(after.recovery_required, 0);
    assert_eq!(after.rows[0].state, OperationStateView::Recovered);
    assert_eq!(
        w.count("SELECT count(*) FROM audit_history WHERE result = 'recovered'"),
        1
    );
    // a new plan on the same files works after the recovery, and its write sweeps the
    // temporary file the dead process left next to its target
    w.rescan();
    let k = w.binding(ClientId::Codex, "local-tool");
    let kilo = w.binding(ClientId::Kilo, "local-tool");
    let (r, _) = w.run(remove_everywhere(vec![k, kilo]));
    assert_eq!(r.unwrap().result, ApplyResultView::Applied);
    assert!(w.temp_files(&w.codex_path()).is_empty(), "{step}");
    assert!(w.temp_files(&w.kilo_path()).is_empty(), "{step}");
    let snapshot_folders = std::fs::read_dir(w.p.data.join("snapshots"))
        .map(|rd| rd.count())
        .unwrap_or(0);
    Crash {
        snapshot_folders,
        temp_files_after_kill,
        paths: out.paths.iter().map(|p| p.progress).collect(),
    }
}

#[test]
fn tst_43_a_kill_between_two_files_is_recovered_at_the_next_start() {
    let Crash { paths, .. } = kill_and_recover("between-files");
    assert!(paths.contains(&PathProgressView::RolledBack), "{paths:?}");
    println!("TST-43 kill between files: recovery_required at start, recovered, paths {paths:?}");
}

#[test]
fn tst_43_a_kill_with_a_temporary_file_written_is_recovered_and_the_temp_file_swept() {
    let c = kill_and_recover("second-temp");
    let paths = c.paths;
    assert!(paths.contains(&PathProgressView::RolledBack), "{paths:?}");
    assert_eq!(
        c.temp_files_after_kill, 1,
        "the dead process left its temporary file"
    );
    println!("TST-43 kill after the second temp file: recovered, temp file swept, paths {paths:?}");
}

#[test]
fn tst_43_a_kill_during_the_snapshot_is_recovered_and_the_orphan_folder_removed() {
    let Crash {
        snapshot_folders: folders,
        paths,
        ..
    } = kill_and_recover("snapshot");
    assert!(
        !paths.contains(&PathProgressView::RolledBack),
        "nothing was written: {paths:?}"
    );
    // one snapshot of the new plan; the orphan of the killed copy is gone
    assert_eq!(folders, 1);
    println!("TST-43 kill during the snapshot: recovered with no write, orphan folder removed");
}

#[allow(dead_code)]
fn _unused(_: &dyn WriteService, _: CancelToken) {}
