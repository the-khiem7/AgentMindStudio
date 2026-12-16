//! Process execution types shared by the `RunPort` implementations: the run specification, the
//! stop reason, the outcome and the cancellation token. The runner itself is in `ams-platform`.

use std::ffi::OsString;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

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

#[derive(Debug, Default, Clone)]
pub struct CancelToken(pub Arc<AtomicBool>);
impl CancelToken {
    pub fn cancel(&self) {
        self.0.store(true, Ordering::SeqCst);
    }
    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }
}
