//! The failure taxonomy of the skills gateway: one enum, stable `AMS-SKL-NNN` codes, fixed sentences, no
//! free text and no value of a package, a path or a credential. The `Display` text holds the code and a
//! fixed sentence only (INV-15, INV-18); the redacted runner output is carried separately and shown only
//! after the redactor.

use ams_view::{SafeText, UserFacingError};

/// What went wrong, in the user's terms.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, thiserror::Error)]
pub enum SkillsFailure {
    #[error("AMS-SKL-001 Node was not found")]
    NodeMissing,
    #[error("AMS-SKL-002 Node is older than 22.20")]
    NodeTooOld,
    #[error("AMS-SKL-003 the skills runner is not installed")]
    RunnerMissing,
    #[error("AMS-SKL-004 the skills runner is not the pinned version")]
    RunnerVersionMismatch,
    #[error("AMS-SKL-005 this source is not accepted")]
    SourceRefused,
    #[error("AMS-SKL-006 a link install is not offered")]
    ModeRefused,
    #[error("AMS-SKL-007 this runner argument is not allowed")]
    ArgumentRefused,
    #[error("AMS-SKL-008 the runner could not be started")]
    SpawnFailed,
    #[error("AMS-SKL-009 the runner did not finish in time")]
    Timeout,
    #[error("AMS-SKL-010 the run was cancelled")]
    Cancelled,
    #[error("AMS-SKL-011 the runner printed more than the limit")]
    OutputLimit,
    #[error("AMS-SKL-012 the source was not found")]
    SourceNotFound,
    #[error("AMS-SKL-013 the source was not found or is not authorized")]
    NotFoundOrNotAuthorized,
    #[error("AMS-SKL-014 the source could not be fetched")]
    FetchFailed,
    #[error("AMS-SKL-015 the runner output no longer matches the pinned shape")]
    ContractChange,
    #[error("AMS-SKL-016 the runner reported a failure")]
    RunnerFailed,
    #[error("AMS-SKL-017 the package check blocked the install")]
    GateBlocked,
    #[error("AMS-SKL-018 the telemetry choice has not been confirmed")]
    TelemetryNotConfirmed,
    #[error("AMS-SKL-019 the runner installed nothing")]
    NothingInstalled,
    #[error("AMS-SKL-020 the staging folder could not be prepared")]
    StagingFailed,
    #[error("AMS-SKL-021 the runner reported an install it did not track")]
    UntrackedInstall,
    #[error("AMS-SKL-022 the install plan could not be made")]
    PlanFailed,
    #[error("AMS-SKL-023 the target is not available")]
    TargetUnavailable,
    #[error("AMS-SKL-024 the preview is unknown or was dropped")]
    UnknownPreview,
    #[error("AMS-SKL-025 the source could not be installed")]
    InstallFailed,
}

impl SkillsFailure {
    pub const fn code(self) -> &'static str {
        match self {
            Self::NodeMissing => "AMS-SKL-001",
            Self::NodeTooOld => "AMS-SKL-002",
            Self::RunnerMissing => "AMS-SKL-003",
            Self::RunnerVersionMismatch => "AMS-SKL-004",
            Self::SourceRefused => "AMS-SKL-005",
            Self::ModeRefused => "AMS-SKL-006",
            Self::ArgumentRefused => "AMS-SKL-007",
            Self::SpawnFailed => "AMS-SKL-008",
            Self::Timeout => "AMS-SKL-009",
            Self::Cancelled => "AMS-SKL-010",
            Self::OutputLimit => "AMS-SKL-011",
            Self::SourceNotFound => "AMS-SKL-012",
            Self::NotFoundOrNotAuthorized => "AMS-SKL-013",
            Self::FetchFailed => "AMS-SKL-014",
            Self::ContractChange => "AMS-SKL-015",
            Self::RunnerFailed => "AMS-SKL-016",
            Self::GateBlocked => "AMS-SKL-017",
            Self::TelemetryNotConfirmed => "AMS-SKL-018",
            Self::NothingInstalled => "AMS-SKL-019",
            Self::StagingFailed => "AMS-SKL-020",
            Self::UntrackedInstall => "AMS-SKL-021",
            Self::PlanFailed => "AMS-SKL-022",
            Self::TargetUnavailable => "AMS-SKL-023",
            Self::UnknownPreview => "AMS-SKL-024",
            Self::InstallFailed => "AMS-SKL-025",
        }
    }

    /// The sentence that says what failed.
    pub const fn what_failed(self) -> &'static str {
        match self {
            Self::NodeMissing => "Node.js was not found on this PC.",
            Self::NodeTooOld => "The installed Node.js is older than version 22.20.",
            Self::RunnerMissing => "The skills runner is not installed.",
            Self::RunnerVersionMismatch => {
                "The installed skills runner is not the supported version."
            }
            Self::SourceRefused => "This source is not accepted.",
            Self::ModeRefused => "A link install is not offered; skills are installed as copies.",
            Self::ArgumentRefused => "The skills command was refused before it ran.",
            Self::SpawnFailed => "The skills runner could not be started.",
            Self::Timeout => "The skills runner did not finish in time and was stopped.",
            Self::Cancelled => "The skills run was cancelled.",
            Self::OutputLimit => "The skills runner printed more than the limit and was stopped.",
            Self::SourceNotFound => "The source was not found.",
            Self::NotFoundOrNotAuthorized => "The source was not found, or it is not authorized.",
            Self::FetchFailed => "The source could not be fetched.",
            Self::ContractChange => {
                "The skills runner answered in a form this version of the app does not know."
            }
            Self::RunnerFailed => "The skills runner reported a failure.",
            Self::GateBlocked => "The package check blocked this install.",
            Self::TelemetryNotConfirmed => "The telemetry choice has not been confirmed yet.",
            Self::NothingInstalled => "The skills runner installed nothing.",
            Self::StagingFailed => "The staging folder could not be prepared.",
            Self::UntrackedInstall => "The skills runner reported an install it did not track.",
            Self::PlanFailed => "The install plan could not be made.",
            Self::TargetUnavailable => "The chosen client skill folder cannot be written.",
            Self::UnknownPreview => "The preview is unknown or was already dropped.",
            Self::InstallFailed => "The source could not be installed.",
        }
    }

    /// What the app protected: nothing is written to a real folder before the review.
    pub const fn what_was_protected(self) -> &'static str {
        match self {
            Self::GateBlocked | Self::ContractChange | Self::UntrackedInstall => {
                "Nothing was installed and no skill folder was changed."
            }
            _ => "No skill folder was changed.",
        }
    }

    pub const fn next_action(self) -> &'static str {
        match self {
            Self::NodeMissing | Self::NodeTooOld => {
                "Install Node.js 22.20 or later, then check again."
            }
            Self::RunnerMissing | Self::RunnerVersionMismatch => {
                "Install the supported skills runner from the Skills screen, then try again."
            }
            Self::SourceRefused | Self::ArgumentRefused | Self::ModeRefused => {
                "Check the source and try again."
            }
            Self::TelemetryNotConfirmed => "Choose the telemetry setting, then try again.",
            Self::Timeout | Self::SpawnFailed | Self::OutputLimit => "Try again later.",
            Self::Cancelled => "Nothing to do. Start again when you are ready.",
            Self::ContractChange => {
                "Update the app; this runner version is not supported by this app version."
            }
            Self::GateBlocked => "Read the findings and choose another package.",
            Self::UnknownPreview => "Preview the source again.",
            _ => "Check the source and try again.",
        }
    }

    /// The four-part error of INV-15.
    pub fn user_error(self) -> UserFacingError {
        UserFacingError {
            code: self.code(),
            what_failed: SafeText::__from_redactor(self.what_failed().to_owned()),
            what_was_protected: SafeText::__from_redactor(self.what_was_protected().to_owned()),
            cause: None,
            next_action: SafeText::__from_redactor(self.next_action().to_owned()),
        }
    }

    /// The category of a `[SKILLS_*]` code the runner printed. Unknown codes are a runner failure, not a
    /// contract change: the code list of 1.11.0 is pinned by the contract test, so a new code is caught there.
    pub fn from_runner_code(code: &str) -> Self {
        match code {
            "SKILLS_LOCAL_PATH_NOT_FOUND" | "SKILLS_WELLKNOWN_INDEX_NOT_FOUND" => {
                Self::SourceNotFound
            }
            "SKILLS_GIT_AUTH_FAILED" | "SKILLS_GIT_SAML_SSO_BLOCKED" => {
                Self::NotFoundOrNotAuthorized
            }
            "SKILLS_GIT_CLONE_FAILED"
            | "SKILLS_GIT_CLONE_TIMEOUT"
            | "SKILLS_SOURCE_FETCH_FAILED"
            | "SKILLS_DOWNLOAD_HTTP_ERROR"
            | "SKILLS_DOWNLOAD_EMPTY"
            | "SKILLS_DOWNLOAD_NO_BODY"
            | "SKILLS_WELLKNOWN_FILE_FETCH_FAILED"
            | "SKILLS_WELLKNOWN_INDEX_RATE_LIMITED"
            | "SKILLS_SEARCH_FAILED" => Self::FetchFailed,
            "SKILLS_UNKNOWN_COMMAND" | "SKILLS_UNKNOWN_OPTION" | "SKILLS_INVALID_OPTION_VALUE" => {
                Self::ArgumentRefused
            }
            "SKILLS_UNSUPPORTED_GIT_TRANSPORT" => Self::SourceRefused,
            "SKILLS_NO_VALID_SKILLS" | "SKILLS_NO_MATCHING_SKILLS" => Self::NothingInstalled,
            "SKILLS_LOCK_WRITE_FAILED" => Self::UntrackedInstall,
            _ => Self::RunnerFailed,
        }
    }
}

/// The first `[SKILLS_*]` code of a text.
pub fn runner_code_of(s: &str) -> Option<&str> {
    let i = s.find("[SKILLS_")?;
    let j = s[i..].find(']')?;
    Some(&s[i + 1..i + j])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_are_unique_and_sequential() {
        let all = [
            SkillsFailure::NodeMissing,
            SkillsFailure::NodeTooOld,
            SkillsFailure::RunnerMissing,
            SkillsFailure::RunnerVersionMismatch,
            SkillsFailure::SourceRefused,
            SkillsFailure::ModeRefused,
            SkillsFailure::ArgumentRefused,
            SkillsFailure::SpawnFailed,
            SkillsFailure::Timeout,
            SkillsFailure::Cancelled,
            SkillsFailure::OutputLimit,
            SkillsFailure::SourceNotFound,
            SkillsFailure::NotFoundOrNotAuthorized,
            SkillsFailure::FetchFailed,
            SkillsFailure::ContractChange,
            SkillsFailure::RunnerFailed,
            SkillsFailure::GateBlocked,
            SkillsFailure::TelemetryNotConfirmed,
            SkillsFailure::NothingInstalled,
            SkillsFailure::StagingFailed,
            SkillsFailure::UntrackedInstall,
            SkillsFailure::PlanFailed,
            SkillsFailure::TargetUnavailable,
            SkillsFailure::UnknownPreview,
            SkillsFailure::InstallFailed,
        ];
        for (i, f) in all.iter().enumerate() {
            assert_eq!(f.code(), format!("AMS-SKL-{:03}", i + 1));
            assert!(f.to_string().starts_with(f.code()));
            assert!(!f.what_failed().is_empty() && !f.next_action().is_empty());
        }
    }

    #[test]
    fn runner_codes_map_to_categories() {
        assert_eq!(
            SkillsFailure::from_runner_code("SKILLS_GIT_AUTH_FAILED"),
            SkillsFailure::NotFoundOrNotAuthorized
        );
        assert_eq!(
            SkillsFailure::from_runner_code("SKILLS_LOCAL_PATH_NOT_FOUND"),
            SkillsFailure::SourceNotFound
        );
        assert_eq!(
            SkillsFailure::from_runner_code("SKILLS_SOMETHING_NEW"),
            SkillsFailure::RunnerFailed
        );
        assert_eq!(
            runner_code_of("x [SKILLS_UNKNOWN_COMMAND] y"),
            Some("SKILLS_UNKNOWN_COMMAND")
        );
    }
}
