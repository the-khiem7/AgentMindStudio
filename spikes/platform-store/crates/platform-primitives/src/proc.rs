//! Process runner proof: process-wrap JobObject + bounded readers + timeout + cancel.
use std::ffi::OsString;
use std::io::Read;
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use process_wrap::std::{ChildWrapper, CommandWrap, CreationFlags, JobObject, JobObjectChild, KillOnDrop};

pub const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Clone)]
pub struct RunSpec {
    pub exe: PathBuf,
    pub args: Vec<OsString>,
    pub cwd: Option<PathBuf>,
    /// explicit environment allowlist (the runner always starts from `env_clear`)
    pub env: Vec<(OsString, OsString)>,
    pub timeout: Duration,
    pub stdout_cap: usize,
    pub stderr_cap: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stop {
    Exited,
    Timeout,
    OutputLimit,
    Cancelled,
}

#[derive(Debug)]
pub struct Outcome {
    pub pid: u32,
    pub code: Option<i32>,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
    pub stop: Stop,
    pub elapsed: Duration,
    /// time from the kill decision until the wait returned
    pub kill_latency: Option<Duration>,
}

#[derive(Default, Clone)]
pub struct CancelToken(pub Arc<AtomicBool>);
impl CancelToken {
    pub fn cancel(&self) {
        self.0.store(true, Ordering::SeqCst);
    }
    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }
}

fn reader(mut r: impl Read + Send + 'static, cap: usize, limit_hit: Arc<AtomicBool>) -> std::thread::JoinHandle<Vec<u8>> {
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
        c.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    });
    cw.wrap(KillOnDrop).wrap(CreationFlags(CREATE_NO_WINDOW)).wrap(JobObject);
    let mut child: Box<dyn ChildWrapper> = cw.spawn()?;
    let job = (child.as_ref() as &dyn std::any::Any)
        .downcast_ref::<JobObjectChild>()
        .expect("JobObject is the outermost wrapper")
        .job_handle()
        .clone();
    let pid = child.id();
    let limit_hit = Arc::new(AtomicBool::new(false));
    let out_h = reader(child.stdout().take().unwrap(), spec.stdout_cap, limit_hit.clone());
    let err_h = reader(child.stderr().take().unwrap(), spec.stderr_cap, limit_hit.clone());
    let (tx, rx) = crossbeam_channel::bounded(1);
    let status = Arc::new(Mutex::new(None));
    let st2 = status.clone();
    let waiter = std::thread::spawn(move || {
        let r = child.wait();
        *st2.lock().unwrap() = Some(r.as_ref().ok().and_then(|s| s.code()));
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
    let kill_latency = kill_at.map(|t| t.elapsed());
    let _ = waiter.join();
    let stdout = out_h.join().unwrap_or_default();
    let stderr = err_h.join().unwrap_or_default();
    let code = status.lock().unwrap().flatten();
    Ok(Outcome { pid, code, stdout, stderr, stop, elapsed: started.elapsed(), kill_latency })
}

/// Is a process with this pid still running?
pub fn pid_alive(pid: u32) -> bool {
    use windows::Win32::Foundation::{CloseHandle, WAIT_TIMEOUT};
    use windows::Win32::System::Threading::{OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE};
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


