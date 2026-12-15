//! Capability types for read-only mode (P12): no `WriteRoot` without a `WriteAuthority`.
use std::io;
use std::path::Path;

use cap_std::ambient_authority;
use cap_std::fs::Dir;

/// Created only by the mode switch after the user's confirmation.
pub struct WriteAuthority(());

pub struct ModeSwitch;
impl ModeSwitch {
    /// Stand-in for "the user confirmed that writing is allowed".
    pub fn grant_write_after_confirmation() -> WriteAuthority {
        WriteAuthority(())
    }
}

pub struct ReadRoot {
    dir: Dir,
}

impl ReadRoot {
    pub fn open(path: &Path) -> io::Result<Self> {
        Ok(ReadRoot { dir: Dir::open_ambient_dir(path, ambient_authority())? })
    }
    pub fn read(&self, rel: &str) -> io::Result<Vec<u8>> {
        self.dir.read(rel)
    }
    pub fn dir(&self) -> &Dir {
        &self.dir
    }
}

pub struct WriteRoot {
    dir: Dir,
}

impl WriteRoot {
    pub fn open(path: &Path, _auth: &WriteAuthority) -> io::Result<Self> {
        Ok(WriteRoot { dir: Dir::open_ambient_dir(path, ambient_authority())? })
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
