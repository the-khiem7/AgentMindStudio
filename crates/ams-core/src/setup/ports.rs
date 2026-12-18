//! The port of the setup file: a bounded read of a file the user picked and a create-new or atomic
//! replace write. The real implementation is `ams-platform::setupfile`; [`super::fakes::FakeSetupFile`]
//! is the in-memory one. Every failure is a [`SetupError`]; none carries a path.

use super::error::SetupError;

/// The bytes of one bounded read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SetupRead {
    /// At most `MAX_BYTES + 1` bytes: one byte past the limit says "too large" without reading to
    /// the end of the file.
    pub bytes: Vec<u8>,
}

pub trait SetupFilePort: Send + Sync {
    /// Reads at most `MAX_BYTES + 1` bytes and follows no reparse point. A file that cannot be opened
    /// or read, or is a reparse point, is `ReadFailed`.
    fn read_bounded(&self, path: &str) -> Result<SetupRead, SetupError>;

    /// Writes `bytes` to `path` by a same-folder temporary file and a replace. The path is validated
    /// first (`OutputPathRefused`); an existing file without `overwrite` is `OutputExists`; any failure
    /// is `WriteFailed` with no partial file and the old file intact.
    fn write_atomic(&self, path: &str, bytes: &[u8], overwrite: bool) -> Result<(), SetupError>;
}
