//! Shared helpers of the write-side port tests. Every file lives in a sandbox under `%TEMP%` that
//! the test creates and deletes.
#![allow(dead_code, clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicI64, AtomicU64, Ordering};

use ams_core::ops::TargetPath;
use ams_core::txports::ClockIds;
use ams_platform::fsx::verbatim;

/// A clock the test moves by hand; identifiers count up from one.
#[derive(Debug, Default)]
pub struct TestClock {
    now: AtomicI64,
    next: AtomicU64,
}

impl TestClock {
    pub fn at(now: i64) -> Self {
        Self {
            now: AtomicI64::new(now),
            next: AtomicU64::new(0),
        }
    }
    pub fn set(&self, now: i64) {
        self.now.store(now, Ordering::SeqCst);
    }
}

impl ClockIds for TestClock {
    fn now(&self) -> i64 {
        self.now.load(Ordering::SeqCst)
    }
    fn next_id(&self) -> u64 {
        self.next.fetch_add(1, Ordering::SeqCst) + 1
    }
    fn mint_token(&self) -> u128 {
        0
    }
}

pub fn target(p: &Path) -> TargetPath {
    TargetPath(p.to_string_lossy().replace('/', "\\"))
}

pub fn win(p: &Path) -> PathBuf {
    PathBuf::from(p.to_string_lossy().replace('/', "\\"))
}

pub fn put(p: &Path, bytes: &[u8]) {
    let v = verbatim(&win(p));
    if let Some(parent) = v.parent() {
        std::fs::create_dir_all(parent).unwrap();
    }
    std::fs::write(v, bytes).unwrap();
}

pub fn get(p: &Path) -> Vec<u8> {
    std::fs::read(verbatim(&win(p))).unwrap()
}

pub fn set_read_only(p: &Path, ro: bool) {
    let v = verbatim(&win(p));
    let mut perm = std::fs::metadata(&v).unwrap().permissions();
    #[allow(clippy::permissions_set_readonly_false)]
    perm.set_readonly(ro);
    std::fs::set_permissions(&v, perm).unwrap();
}

pub fn is_read_only(p: &Path) -> bool {
    std::fs::metadata(verbatim(&win(p)))
        .unwrap()
        .permissions()
        .readonly()
}

/// Names in the folder of `p` that are not `p` itself (temporary files, stray files).
pub fn others(p: &Path) -> Vec<String> {
    let me = p.file_name().unwrap().to_owned();
    let mut v: Vec<String> = std::fs::read_dir(verbatim(&win(p.parent().unwrap())))
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .filter(|n| *n != me && n != "ams-data" && n != "locks")
        .map(|n| n.to_string_lossy().into_owned())
        .collect();
    v.sort();
    v
}

/// A folder path longer than the classic 260-character limit below `base`.
pub fn long_dir(base: &Path) -> PathBuf {
    let mut p = base.to_path_buf();
    while p.as_os_str().len() < 300 {
        p.push("a-rather-long-folder-name-for-the-path-limit");
    }
    p
}
