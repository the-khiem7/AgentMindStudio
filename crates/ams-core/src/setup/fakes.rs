//! In-memory [`SetupFilePort`] with failure injection, for tests of the core and of the service.

use std::collections::BTreeMap;
use std::sync::Mutex;

use super::error::SetupError;
use super::format::MAX_BYTES;
use super::ports::{SetupFilePort, SetupRead};

#[derive(Debug, Default)]
struct State {
    files: BTreeMap<String, Vec<u8>>,
    reparse: Vec<String>,
    fail_write: bool,
    reads: usize,
    writes: usize,
    last_read_len: usize,
}

/// A fake file system of setup files. Paths are compared as given.
#[derive(Debug, Default)]
pub struct FakeSetupFile {
    state: Mutex<State>,
}

impl FakeSetupFile {
    pub fn new() -> Self {
        Self::default()
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|p| p.into_inner())
    }

    pub fn put(&self, path: &str, bytes: &[u8]) {
        self.lock().files.insert(path.to_owned(), bytes.to_vec());
    }

    pub fn mark_reparse(&self, path: &str) {
        self.lock().reparse.push(path.to_owned());
    }

    /// The next writes fail as if the disk refused them, leaving no partial file.
    pub fn fail_writes(&self, on: bool) {
        self.lock().fail_write = on;
    }

    pub fn get(&self, path: &str) -> Option<Vec<u8>> {
        self.lock().files.get(path).cloned()
    }

    pub fn file_count(&self) -> usize {
        self.lock().files.len()
    }

    pub fn reads(&self) -> usize {
        self.lock().reads
    }

    pub fn writes(&self) -> usize {
        self.lock().writes
    }

    /// How many bytes the last read handed out (never more than `MAX_BYTES + 1`).
    pub fn last_read_len(&self) -> usize {
        self.lock().last_read_len
    }
}

impl SetupFilePort for FakeSetupFile {
    fn read_bounded(&self, path: &str) -> Result<SetupRead, SetupError> {
        let mut s = self.lock();
        s.reads += 1;
        if s.reparse.iter().any(|p| p == path) {
            return Err(SetupError::ReadFailed);
        }
        let Some(data) = s.files.get(path) else {
            return Err(SetupError::ReadFailed);
        };
        let n = data.len().min(MAX_BYTES + 1);
        let bytes = data[..n].to_vec();
        s.last_read_len = bytes.len();
        Ok(SetupRead { bytes })
    }

    fn write_atomic(&self, path: &str, bytes: &[u8], overwrite: bool) -> Result<(), SetupError> {
        let mut s = self.lock();
        if !path.ends_with(".amssetup.json") || path.is_empty() {
            return Err(SetupError::OutputPathRefused);
        }
        if s.files.contains_key(path) && !overwrite {
            return Err(SetupError::OutputExists);
        }
        if s.fail_write {
            return Err(SetupError::WriteFailed);
        }
        s.writes += 1;
        s.files.insert(path.to_owned(), bytes.to_vec());
        Ok(())
    }
}
