//! Capability types for read-only mode (INV-16): no `WriteRoot` without a `WriteAuthority`.
use std::io;
use std::path::Path;

use cap_std::ambient_authority;
use cap_std::fs::Dir;

pub use ams_core::mode::{ModeSwitch, WriteAuthority};

#[derive(Debug)]
pub struct ReadRoot {
    dir: Dir,
}

impl ReadRoot {
    pub fn open(path: &Path) -> io::Result<Self> {
        Ok(ReadRoot {
            dir: Dir::open_ambient_dir(path, ambient_authority())?,
        })
    }
    pub fn read(&self, rel: &str) -> io::Result<Vec<u8>> {
        self.dir.read(rel)
    }
    pub fn dir(&self) -> &Dir {
        &self.dir
    }
}

#[derive(Debug)]
pub struct WriteRoot {
    dir: Dir,
}

impl WriteRoot {
    pub fn open(path: &Path, _auth: &WriteAuthority) -> io::Result<Self> {
        Ok(WriteRoot {
            dir: Dir::open_ambient_dir(path, ambient_authority())?,
        })
    }
    pub fn replace(&self, rel: &str, bytes: &[u8]) -> io::Result<()> {
        self.dir.write(rel, bytes)
    }
}

/// Ports that read-only code receives; the fakes in the tests count calls.
pub trait ProcessPort {
    fn run(&self, exe: &str) -> io::Result<()>;
}
pub trait NetworkPort {
    fn get(&self, url: &str) -> io::Result<Vec<u8>>;
}
