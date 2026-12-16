//! Adapter error model (AMS-Q14, INV-13, INV-15). One enum, stable codes, bounded non-secret fields.
//! No variant carries a free `String`. Parser errors are mapped to `ParseDiag` and then dropped:
//! `toml_edit::TomlError` Display prints a source excerpt, and serde errors can embed the offending
//! value (`serde::de::Unexpected::Str`), so neither may be formatted into a message.
use serde::Serialize;
use thiserror::Error;

/// Stable user-facing codes, one per INV-13 code. Append only; never renumber or reuse.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
pub enum ErrorCode {
    ContractMismatch,       // AMS-ADP-001
    VersionUnverified,      // AMS-ADP-002
    SourceNotFound,         // AMS-ADP-003
    SourceUnreadable,       // AMS-ADP-004
    SourceMalformed,        // AMS-ADP-005
    SchemaUnsupported,      // AMS-ADP-006
    ArtifactUnsupported,    // AMS-ADP-007
    WriteUnsupported,       // AMS-ADP-008
    WriteBlocked,           // AMS-ADP-009
    LossyWriteBlocked,      // AMS-ADP-010
    PreservationUnproven,   // AMS-ADP-011
    ValidationFailed,       // AMS-ADP-012
    ExternalChange,         // AMS-ADP-013
    SecretRedactionFailed,  // AMS-ADP-014
    InternalAdapterFailure, // AMS-ADP-015
    SourceAmbiguous,        // AMS-ADP-016 (AMS-D29)
}

impl ErrorCode {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ContractMismatch => "AMS-ADP-001",
            Self::VersionUnverified => "AMS-ADP-002",
            Self::SourceNotFound => "AMS-ADP-003",
            Self::SourceUnreadable => "AMS-ADP-004",
            Self::SourceMalformed => "AMS-ADP-005",
            Self::SchemaUnsupported => "AMS-ADP-006",
            Self::ArtifactUnsupported => "AMS-ADP-007",
            Self::WriteUnsupported => "AMS-ADP-008",
            Self::WriteBlocked => "AMS-ADP-009",
            Self::LossyWriteBlocked => "AMS-ADP-010",
            Self::PreservationUnproven => "AMS-ADP-011",
            Self::ValidationFailed => "AMS-ADP-012",
            Self::ExternalChange => "AMS-ADP-013",
            Self::SecretRedactionFailed => "AMS-ADP-014",
            Self::InternalAdapterFailure => "AMS-ADP-015",
            Self::SourceAmbiguous => "AMS-ADP-016",
        }
    }
}

/// Position-only parser diagnostic. Built from a parser error by reading its span, never its text.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct ParseDiag {
    pub line: u32,
    pub column: u32,
    /// Closed set of reasons chosen by the adapter, for example "unterminated string".
    pub kind: &'static str,
}

/// 1-based line and column (in characters) of a byte offset. Offsets past the end clamp to the end,
/// and an offset inside a character rounds down to the character start. Never panics.
pub fn line_col(text: &str, offset: usize) -> (u32, u32) {
    let mut end = offset.min(text.len());
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    let before = &text[..end];
    let line = before.matches('\n').count() + 1;
    let col = before.rsplit('\n').next().map_or(0, |l| l.chars().count()) + 1;
    (
        u32::try_from(line).unwrap_or(u32::MAX),
        u32::try_from(col).unwrap_or(u32::MAX),
    )
}

/// A bounded, charset-checked name (field or server name). Constructor lives in this crate.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct BoundedName(String);
impl BoundedName {
    /// Keeps at most 64 chars and replaces anything outside `[A-Za-z0-9_.@/-]` with `?`.
    pub fn new(raw: &str) -> Self {
        let s: String = raw
            .chars()
            .take(64)
            .map(|c| {
                if c.is_ascii_alphanumeric() || "_.@/-".contains(c) {
                    c
                } else {
                    '?'
                }
            })
            .collect();
        Self(s)
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Debug, Error)]
pub enum AdapterError {
    #[error("{} contract mismatch (adapter {adapter_major}.{adapter_minor}, host {host_major}.{host_minor})",
            ErrorCode::ContractMismatch.as_str())]
    ContractMismatch {
        adapter_major: u16,
        adapter_minor: u16,
        host_major: u16,
        host_minor: u16,
    },

    #[error("{} source malformed at line {}, column {}", ErrorCode::SourceMalformed.as_str(), .diag.line, .diag.column)]
    SourceMalformed { diag: ParseDiag },

    #[error("{} write unsupported for {}", ErrorCode::WriteUnsupported.as_str(), .row.as_str())]
    WriteUnsupported { row: BoundedName },

    /// A write the adapter refuses for a closed reason (two config sources, a linked or missing
    /// source, a malformed file). `reason` is a static identifier, never file text.
    #[error("{} write blocked: {}", ErrorCode::WriteBlocked.as_str(), .reason)]
    WriteBlocked { reason: &'static str },

    #[error("{} lossy write blocked for {}", ErrorCode::LossyWriteBlocked.as_str(), .field.as_str())]
    LossyWriteBlocked { field: BoundedName },

    #[error("{} preservation unproven for {}", ErrorCode::PreservationUnproven.as_str(), .row.as_str())]
    PreservationUnproven { row: BoundedName },

    #[error("{} validation failed: {}", ErrorCode::ValidationFailed.as_str(), .rule)]
    ValidationFailed { rule: &'static str },

    #[error("{} source changed after the plan was created", ErrorCode::ExternalChange.as_str())]
    ExternalChange { source_id: BoundedName },

    #[error("{} internal adapter failure ({})", ErrorCode::InternalAdapterFailure.as_str(), .site)]
    Internal { site: &'static str },
}

impl AdapterError {
    pub fn code(&self) -> ErrorCode {
        match self {
            Self::ContractMismatch { .. } => ErrorCode::ContractMismatch,
            Self::SourceMalformed { .. } => ErrorCode::SourceMalformed,
            Self::WriteUnsupported { .. } => ErrorCode::WriteUnsupported,
            Self::WriteBlocked { .. } => ErrorCode::WriteBlocked,
            Self::LossyWriteBlocked { .. } => ErrorCode::LossyWriteBlocked,
            Self::PreservationUnproven { .. } => ErrorCode::PreservationUnproven,
            Self::ValidationFailed { .. } => ErrorCode::ValidationFailed,
            Self::ExternalChange { .. } => ErrorCode::ExternalChange,
            Self::Internal { .. } => ErrorCode::InternalAdapterFailure,
        }
    }
}

/// Non-fatal finding (warning). Same rule: code plus bounded fields.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct SafeWarning {
    pub code: ErrorCode,
    pub subject: Option<BoundedName>,
    pub diag: Option<ParseDiag>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ambiguous_source_has_the_sixteenth_code() {
        assert_eq!(ErrorCode::SourceAmbiguous.as_str(), "AMS-ADP-016");
    }

    #[test]
    fn every_code_string_is_unique_and_numbered_in_order() {
        use ErrorCode::*;
        let all = [
            ContractMismatch,
            VersionUnverified,
            SourceNotFound,
            SourceUnreadable,
            SourceMalformed,
            SchemaUnsupported,
            ArtifactUnsupported,
            WriteUnsupported,
            WriteBlocked,
            LossyWriteBlocked,
            PreservationUnproven,
            ValidationFailed,
            ExternalChange,
            SecretRedactionFailed,
            InternalAdapterFailure,
            SourceAmbiguous,
        ];
        for (i, c) in all.iter().enumerate() {
            assert_eq!(c.as_str(), format!("AMS-ADP-{:03}", i + 1));
        }
    }
}
