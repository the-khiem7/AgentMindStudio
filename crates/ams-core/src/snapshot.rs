//! Snapshot index types shared by the filesystem snapshot writer (`ams-platform`) and the
//! snapshot index in the metadata store (`ams-store`): one entry per copied file or skipped link,
//! with an integer `ordinal` that fixes the creation order (AMS-D54). The entry key is an opaque
//! file name and is never an ordering source.

use std::io;

/// What a snapshot entry stands for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryKind {
    /// A regular file copied byte for byte.
    File,
    /// A link or reparse point that was recorded and not followed.
    Link,
}

impl EntryKind {
    /// The stored spelling (`file` or `link`).
    pub fn as_str(self) -> &'static str {
        match self {
            EntryKind::File => "file",
            EntryKind::Link => "link",
        }
    }

    /// Parses the stored spelling.
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "file" => Some(EntryKind::File),
            "link" => Some(EntryKind::Link),
            _ => None,
        }
    }
}

/// One snapshot entry.
#[derive(Debug, Clone)]
pub struct Entry {
    /// Opaque file name stem of the copy inside the snapshot folder (`e0001`).
    pub key: String,
    /// Creation order, starting at 1. Restore reads and verifies entries ordered by it.
    pub ordinal: u64,
    /// Path of the entry below the snapshot root, with `/` separators.
    pub token: String,
    pub kind: EntryKind,
    pub len: u64,
    /// SHA-256 of the content.
    pub digest: [u8; 32],
}

/// Snapshot failures. Carries no file content and no secret.
#[derive(Debug, PartialEq, Eq)]
pub enum SnapErr {
    /// The manifest is missing: the copy never finished.
    Incomplete,
    Corrupt(String),
    /// The snapshot belongs to another target.
    WrongTarget,
    /// The manifest and the database index disagree.
    IndexMismatch,
    Io(String),
}

impl From<io::Error> for SnapErr {
    fn from(e: io::Error) -> Self {
        SnapErr::Io(e.to_string())
    }
}

/// Lower-case hexadecimal text of a byte slice.
pub fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kinds_round_trip_through_their_stored_spelling() {
        for k in [EntryKind::File, EntryKind::Link] {
            assert_eq!(EntryKind::parse(k.as_str()), Some(k));
        }
        assert_eq!(EntryKind::parse("dir"), None);
    }

    #[test]
    fn hex_is_lower_case_and_zero_padded() {
        assert_eq!(hex(&[0x00, 0x0f, 0xa0, 0xff]), "000fa0ff");
    }
}
