//! The errors of the setup file: one enum, stable `AMS-SET-NNN` codes, no path, no value and no file
//! text in any of them (INV-13, INV-15). Each has the four-part user text.

use ams_view::{SafeText, UserFacingError};

#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum SetupError {
    #[error("AMS-SET-001 unknown format")]
    UnknownFormat,
    #[error("AMS-SET-002 bad checksum")]
    BadChecksum,
    #[error("AMS-SET-003 too large")]
    TooLarge,
    #[error("AMS-SET-004 malformed")]
    Malformed,
    #[error("AMS-SET-005 export blocked: a plaintext secret was found")]
    SecretFound,
    #[error("AMS-SET-006 export blocked: a path under the user profile was found")]
    UserPathFound,
    #[error("AMS-SET-007 the output file exists")]
    OutputExists,
    #[error("AMS-SET-008 the output path is refused")]
    OutputPathRefused,
    #[error("AMS-SET-009 the output file could not be written")]
    WriteFailed,
    #[error("AMS-SET-010 the setup file cannot be read")]
    ReadFailed,
    #[error("AMS-SET-011 no server is selected")]
    NoServerSelected,
    #[error("AMS-SET-012 the setup file changed after it was read")]
    SourceChanged,
}

/// Every code, in order.
pub const ALL: [SetupError; 12] = [
    SetupError::UnknownFormat,
    SetupError::BadChecksum,
    SetupError::TooLarge,
    SetupError::Malformed,
    SetupError::SecretFound,
    SetupError::UserPathFound,
    SetupError::OutputExists,
    SetupError::OutputPathRefused,
    SetupError::WriteFailed,
    SetupError::ReadFailed,
    SetupError::NoServerSelected,
    SetupError::SourceChanged,
];

impl SetupError {
    /// The stable code.
    pub fn code(self) -> &'static str {
        match self {
            Self::UnknownFormat => "AMS-SET-001",
            Self::BadChecksum => "AMS-SET-002",
            Self::TooLarge => "AMS-SET-003",
            Self::Malformed => "AMS-SET-004",
            Self::SecretFound => "AMS-SET-005",
            Self::UserPathFound => "AMS-SET-006",
            Self::OutputExists => "AMS-SET-007",
            Self::OutputPathRefused => "AMS-SET-008",
            Self::WriteFailed => "AMS-SET-009",
            Self::ReadFailed => "AMS-SET-010",
            Self::NoServerSelected => "AMS-SET-011",
            Self::SourceChanged => "AMS-SET-012",
        }
    }

    /// (what failed, what was protected, cause, next action), all catalogue text.
    fn text(self) -> (&'static str, &'static str, &'static str, &'static str) {
        match self {
            Self::UnknownFormat => (
                "This is not a setup file that this version of AMS can read.",
                "Nothing was imported and no client file was changed.",
                "The format number of the file is missing or is not 1.",
                "Export the setup again with this version of AMS, or open the file with the version that wrote it.",
            ),
            Self::BadChecksum => (
                "The setup file does not match its checksum.",
                "Nothing was imported and no client file was changed.",
                "The file was edited or damaged after it was written.",
                "Get a fresh copy of the file from its sender, or export it again.",
            ),
            Self::TooLarge => (
                "The setup file is larger than AMS accepts.",
                "Nothing was imported and the file was not read to its end.",
                "The file, the number of servers, or one field is over its limit.",
                "Export fewer servers, or shorten the field that is too long.",
            ),
            Self::Malformed => (
                "The setup file is not in the shape AMS expects.",
                "Nothing was imported and no client file was changed.",
                "The file is cut short, is not valid JSON, or has a missing, unknown or repeated member.",
                "Get a complete copy of the file from its sender, or export it again.",
            ),
            Self::SecretFound => (
                "The export was stopped because a server holds a secret in plain text.",
                "No file was written, so the secret did not leave the client configuration.",
                "A value in a hidden position of a selected server is not a reference to a variable.",
                "In the client, replace the value with a variable reference such as ${NAME}, then export again.",
            ),
            Self::UserPathFound => (
                "The export was stopped because a server holds a path under your user profile.",
                "No file was written, so your user name did not leave the client configuration.",
                "A command, an argument or an address of a selected server names a folder of your profile.",
                "Use a path that does not depend on your profile, or leave this server out.",
            ),
            Self::OutputExists => (
                "A file with this name already exists.",
                "The existing file was not changed.",
                "The output path points at a file that is already there.",
                "Choose another file name, or confirm that the existing file may be replaced.",
            ),
            Self::OutputPathRefused => (
                "This output path cannot be used.",
                "No file was written.",
                "The path must be absolute, end in .amssetup.json, avoid client and AMS data folders and avoid reserved names.",
                "Type a full path to a normal folder, ending in .amssetup.json.",
            ),
            Self::WriteFailed => (
                "The setup file could not be written.",
                "No partial file was left, and an existing file was not changed.",
                "The folder may be read-only, full or not reachable.",
                "Choose another folder and export again.",
            ),
            Self::ReadFailed => (
                "The setup file could not be opened or read.",
                "Nothing was imported and no client file was changed.",
                "The file is missing, is locked, cannot be read, or is a link to another place.",
                "Check the path and the permissions, or choose a regular file.",
            ),
            Self::NoServerSelected => (
                "No server is selected.",
                "No file was written.",
                "An export needs at least one server.",
                "Tick one or more servers and export again.",
            ),
            Self::SourceChanged => (
                "The setup file changed after it was read.",
                "Nothing was imported and no client file was changed.",
                "Another program edited or replaced the file while the plan was being made.",
                "Read the file again and review a new plan.",
            ),
        }
    }

    /// The four-part text of INV-13.
    pub fn user_facing(self) -> UserFacingError {
        let (what, protected, cause, next) = self.text();
        UserFacingError {
            code: self.code(),
            what_failed: SafeText::from_catalogue(what),
            what_was_protected: SafeText::from_catalogue(protected),
            cause: Some(SafeText::from_catalogue(cause)),
            next_action: SafeText::from_catalogue(next),
        }
    }
}
