//! Process runner: process-wrap job object, bounded readers, timeout and cancellation. The run
//! specification, outcome and cancellation token are shared with the fakes and live in `ams-core`.
use std::io::Read;
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use process_wrap::std::{
    ChildWrapper, CommandWrap, CreationFlags, JobObject, JobObjectChild, KillOnDrop,
};

pub use ams_core::process::{CancelToken, Outcome, RunSpec, Stop};
/// Locks a mutex and keeps going when a panicking thread poisoned it: the guarded values are plain data.
fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

pub const CREATE_NO_WINDOW: u32 = 0x0800_0000;

fn reader(
    mut r: impl Read + Send + 'static,
    cap: usize,
    limit_hit: Arc<AtomicBool>,
) -> std::thread::JoinHandle<Vec<u8>> {
    std::thread::spawn(move || {
        let mut out = Vec::new();
        let mut buf = [0u8; 8192];
        loop {
            match r.read(&mut buf) {
                Ok(0) | Err(_) => break,
                Ok(n) => {
                    let room = cap.saturating_sub(out.len());
                    out.extend_from_slice(&buf[..n.min(room)]);
                    if out.len() >= cap && n > room {
                        limit_hit.store(true, Ordering::SeqCst);
                        break; // stop reading; the runner kills the tree
                    }
                }
            }
        }
        out
    })
}

pub fn run(spec: &RunSpec, cancel: &CancelToken) -> std::io::Result<Outcome> {
    let started = Instant::now();
    let mut cw = CommandWrap::with_new(&spec.exe, |c| {
        c.args(&spec.args);
        c.env_clear();
        for (k, v) in &spec.env {
            c.env(k, v);
        }
        if let Some(cwd) = &spec.cwd {
            c.current_dir(cwd);
        }
        c.stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
    });
    cw.wrap(KillOnDrop)
        .wrap(CreationFlags(CREATE_NO_WINDOW))
        .wrap(JobObject);
    let mut child: Box<dyn ChildWrapper> = cw.spawn()?;
    let job = (child.as_ref() as &dyn std::any::Any)
        .downcast_ref::<JobObjectChild>()
        .ok_or_else(|| std::io::Error::other("the job object wrapper is missing"))?
        .job_handle()
        .clone();
    let pid = child.id();
    let limit_hit = Arc::new(AtomicBool::new(false));
    let out_h = reader(
        child
            .stdout()
            .take()
            .ok_or_else(|| std::io::Error::other("the stdout pipe is missing"))?,
        spec.stdout_cap,
        limit_hit.clone(),
    );
    let err_h = reader(
        child
            .stderr()
            .take()
            .ok_or_else(|| std::io::Error::other("the stderr pipe is missing"))?,
        spec.stderr_cap,
        limit_hit.clone(),
    );
    let (tx, rx) = crossbeam_channel::bounded(1);
    let status = Arc::new(Mutex::new(None));
    let st2 = status.clone();
    let waiter = std::thread::spawn(move || {
        let r = child.wait();
        *lock(&st2) = Some(r.as_ref().ok().and_then(|s| s.code()));
        let _ = tx.send(());
    });
    let mut stop = Stop::Exited;
    let mut kill_at = None;
    loop {
        if rx.recv_timeout(Duration::from_millis(5)).is_ok() {
            break;
        }
        let reason = if cancel.is_cancelled() {
            Some(Stop::Cancelled)
        } else if limit_hit.load(Ordering::SeqCst) {
            Some(Stop::OutputLimit)
        } else if started.elapsed() >= spec.timeout {
            Some(Stop::Timeout)
        } else {
            None
        };
        if let Some(r) = reason {
            stop = r;
            kill_at = Some(Instant::now());
            let _ = job.terminate(1);
            let _ = rx.recv();
            break;
        }
    }
    // a reader that hit the cap closes its pipe, so the child can end by itself before the loop looked at
    // the flag: that is still the output limit, not a normal exit with cut output
    if stop == Stop::Exited && limit_hit.load(Ordering::SeqCst) {
        stop = Stop::OutputLimit;
    }
    let kill_latency = kill_at.map(|t| t.elapsed());
    let _ = waiter.join();
    let stdout = out_h.join().unwrap_or_default();
    let stderr = err_h.join().unwrap_or_default();
    let code = lock(&status).flatten();
    Ok(Outcome {
        pid,
        code,
        stdout,
        stderr,
        stop,
        elapsed: started.elapsed(),
        kill_latency,
    })
}

/// Is a process with this pid still running?
pub fn pid_alive(pid: u32) -> bool {
    use windows::Win32::Foundation::{CloseHandle, WAIT_TIMEOUT};
    use windows::Win32::System::Threading::{
        OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject,
    };
    unsafe {
        match OpenProcess(PROCESS_SYNCHRONIZE, false, pid) {
            Ok(h) => {
                let r = WaitForSingleObject(h, 0);
                let _ = CloseHandle(h);
                r == WAIT_TIMEOUT
            }
            Err(_) => false,
        }
    }
}
