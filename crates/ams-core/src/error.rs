//! Errors of the mutation engine: one enum, stable `AMS-ENG-NNN` codes, no free text and no value of
//! a client file (INV-13, INV-15, INV-33). Every variant maps to a four-part user text in
//! `present::user_facing`.

use ams_adapter_api::error::AdapterError;
use thiserror::Error;

/// The cause code stored when a start-up finds an operation that a crash left half done.
pub const CODE_INTERRUPTED: &str = "AMS-ENG-016";

#[derive(Debug, Error)]
pub enum EngineError {
    #[error("AMS-ENG-001 the plan is unknown or was already dropped")]
    UnknownPlan,
    #[error("AMS-ENG-002 the plan was not confirmed")]
    NotConfirmed,
    #[error("AMS-ENG-003 the confirmation is missing, wrong or already used")]
    BadToken,
    #[error("AMS-ENG-004 a warning that needs acknowledgement was not acknowledged")]
    AckMissing,
    #[error("AMS-ENG-005 a file changed after the plan was made")]
    ExternalChange,
    /// The capability row does not allow the write. `rule` names the missing proof.
    #[error("AMS-ENG-006 the capability row does not allow this write ({rule})")]
    NotWritable { rule: &'static str },
    #[error("AMS-ENG-007 instruction sources are never written")]
    InstructionSource,
    #[error("AMS-ENG-008 a linked file is never written through")]
    LinkedSource,
    #[error("AMS-ENG-009 the source cannot be written ({reason})")]
    SourceBlocked { reason: &'static str },
    #[error("AMS-ENG-010 the snapshot could not be made or verified")]
    SnapshotFailed,
    #[error("AMS-ENG-011 a file could not be written")]
    WriteFailed,
    #[error("AMS-ENG-012 the check after the write failed")]
    VerifyFailed,
    #[error("AMS-ENG-013 cancelled before any file was written")]
    Cancelled,
    #[error("AMS-ENG-014 this operation is not available yet")]
    Unsupported,
    #[error("AMS-ENG-015 the operation journal failed")]
    Journal,
    #[error("AMS-ENG-016 the process was interrupted")]
    Interrupted,
    #[error("AMS-ENG-017 the entry or target was not found")]
    TargetNotFound,
    #[error("AMS-ENG-018 the candidate changes more than the plan allows")]
    Envelope,
    #[error("AMS-ENG-019 nothing would change")]
    NothingToDo,
    #[error("AMS-ENG-020 the sources could not be read")]
    Discovery,
    #[error("AMS-ENG-021 the text is not valid for this source")]
    RawInvalid,
    #[error("AMS-ENG-022 the compatibility of the plan does not allow a write")]
    CompatBlocked,
    #[error("AMS-ENG-023 this operation cannot be restored")]
    RestoreUnavailable,
    #[error("AMS-ENG-024 this operation does not need recovery")]
    NotRecoverable,
    #[error("AMS-ENG-025 an entry with this name already exists and needs a decision")]
    Conflict,
    #[error("AMS-ENG-026 the request is not valid")]
    BadRequest,
    #[error("AMS-ENG-027 AMS is in read-only mode")]
    ReadOnly,
    #[error("AMS-ENG-028 the text still holds a redaction marker")]
    RedactionMarker,
    /// The detected client version lies outside the verified range of the row, or is unknown. It
    /// carries the adapter catalogue code AMS-ADP-002 (plan-time gate, INV-7).
    #[error("AMS-ADP-002 the client version is not verified for this write")]
    VersionUnverified,
    #[error("{0}")]
    Adapter(AdapterError),
}

impl EngineError {
    /// The stable code, `AMS-ENG-NNN` or the adapter's own `AMS-ADP-NNN`.
    pub fn code(&self) -> &'static str {
        match self {
            Self::UnknownPlan => "AMS-ENG-001",
            Self::NotConfirmed => "AMS-ENG-002",
            Self::BadToken => "AMS-ENG-003",
            Self::AckMissing => "AMS-ENG-004",
            Self::ExternalChange => "AMS-ENG-005",
            Self::NotWritable { .. } => "AMS-ENG-006",
            Self::InstructionSource => "AMS-ENG-007",
            Self::LinkedSource => "AMS-ENG-008",
            Self::SourceBlocked { .. } => "AMS-ENG-009",
            Self::SnapshotFailed => "AMS-ENG-010",
            Self::WriteFailed => "AMS-ENG-011",
            Self::VerifyFailed => "AMS-ENG-012",
            Self::Cancelled => "AMS-ENG-013",
            Self::Unsupported => "AMS-ENG-014",
            Self::Journal => "AMS-ENG-015",
            Self::Interrupted => CODE_INTERRUPTED,
            Self::TargetNotFound => "AMS-ENG-017",
            Self::Envelope => "AMS-ENG-018",
            Self::NothingToDo => "AMS-ENG-019",
            Self::Discovery => "AMS-ENG-020",
            Self::RawInvalid => "AMS-ENG-021",
            Self::CompatBlocked => "AMS-ENG-022",
            Self::RestoreUnavailable => "AMS-ENG-023",
            Self::NotRecoverable => "AMS-ENG-024",
            Self::Conflict => "AMS-ENG-025",
            Self::BadRequest => "AMS-ENG-026",
            Self::ReadOnly => "AMS-ENG-027",
            Self::RedactionMarker => "AMS-ENG-028",
            Self::VersionUnverified => "AMS-ADP-002",
            Self::Adapter(e) => e.code().as_str(),
        }
    }
}

impl From<AdapterError> for EngineError {
    fn from(e: AdapterError) -> Self {
        Self::Adapter(e)
    }
}

impl From<crate::txports::JournalError> for EngineError {
    fn from(_: crate::txports::JournalError) -> Self {
        Self::Journal
    }
}

impl From<crate::txports::PortFailure> for EngineError {
    fn from(_: crate::txports::PortFailure) -> Self {
        Self::Discovery
    }
}

/// What happened to the files when an apply failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Recovery {
    /// No file had been written.
    NotNeeded,
    /// A file had been written and every written file was restored and verified.
    Recovered,
    /// Some file could not be restored; the paths are in the operation record.
    Partial,
}

/// The failure of an apply: the cause and what became of the files.
#[derive(Debug)]
pub struct ApplyError {
    pub error: EngineError,
    pub recovery: Recovery,
    pub operation: Option<crate::ops::OperationId>,
}

impl std::fmt::Display for ApplyError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} (recovery: {:?})", self.error, self.recovery)
    }
}

impl std::error::Error for ApplyError {}

impl From<EngineError> for ApplyError {
    fn from(error: EngineError) -> Self {
        Self {
            error,
            recovery: Recovery::NotNeeded,
            operation: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_engine_code_is_unique_and_in_the_catalogue_shape() {
        let all = [
            EngineError::UnknownPlan,
            EngineError::NotConfirmed,
            EngineError::BadToken,
            EngineError::AckMissing,
            EngineError::ExternalChange,
            EngineError::NotWritable { rule: "x" },
            EngineError::InstructionSource,
            EngineError::LinkedSource,
            EngineError::SourceBlocked { reason: "x" },
            EngineError::SnapshotFailed,
            EngineError::WriteFailed,
            EngineError::VerifyFailed,
            EngineError::Cancelled,
            EngineError::Unsupported,
            EngineError::Journal,
            EngineError::Interrupted,
            EngineError::TargetNotFound,
            EngineError::Envelope,
            EngineError::NothingToDo,
            EngineError::Discovery,
            EngineError::RawInvalid,
            EngineError::CompatBlocked,
            EngineError::RestoreUnavailable,
            EngineError::NotRecoverable,
            EngineError::Conflict,
            EngineError::BadRequest,
            EngineError::ReadOnly,
            EngineError::RedactionMarker,
        ];
        let mut seen = std::collections::BTreeSet::new();
        for (i, e) in all.iter().enumerate() {
            let code = e.code();
            assert_eq!(code, format!("AMS-ENG-{:03}", i + 1));
            assert!(seen.insert(code));
            assert!(e.to_string().starts_with(code), "{e}");
        }
    }
}
