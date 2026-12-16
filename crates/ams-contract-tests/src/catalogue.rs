//! Error catalogue (AMS-Q14, INV-15): one four-part user text per adapter error code. The `match`
//! has no wildcard arm, so a new `ErrorCode` variant or a deleted arm is a compile error (P5-13).
use ams_adapter_api::error::ErrorCode;
use ams_view::{SafeText, UserFacingError};

fn t(s: &str) -> SafeText {
    SafeText::__from_redactor(s.to_owned())
}

/// Four texts per code: what failed, what was protected, the cause, the next action.
const fn texts(c: ErrorCode) -> [&'static str; 4] {
    match c {
        ErrorCode::ContractMismatch => [
            "An adapter does not match this version of the app.",
            "Nothing was read or written.",
            "The adapter was built for another contract version.",
            "Update the app or remove the adapter.",
        ],
        ErrorCode::VersionUnverified => [
            "The client version has not been verified.",
            "Nothing was changed.",
            "The installed client is outside the tested range.",
            "Review the plan carefully or wait for a verified release.",
        ],
        ErrorCode::SourceNotFound => [
            "The configuration file was not found.",
            "Nothing was changed.",
            "The client may not be installed or has no configuration yet.",
            "Install the client or create its configuration, then rescan.",
        ],
        ErrorCode::SourceUnreadable => [
            "The configuration file could not be read.",
            "Nothing was changed.",
            "The file is locked, too large or not accessible.",
            "Close the client or fix the permissions, then rescan.",
        ],
        ErrorCode::SourceMalformed => [
            "The configuration file is not valid.",
            "The file was not changed.",
            "The file has a syntax problem at the reported line and column.",
            "Fix the syntax in the file or restore a backup, then rescan.",
        ],
        ErrorCode::SchemaUnsupported => [
            "The configuration layout is not supported.",
            "Nothing was changed.",
            "The file uses a layout this version does not know.",
            "Edit the file by hand or update the app.",
        ],
        ErrorCode::ArtifactUnsupported => [
            "This kind of item is not supported.",
            "Nothing was changed.",
            "The app does not model this item for this client.",
            "Manage the item in the client itself.",
        ],
        ErrorCode::WriteUnsupported => [
            "Changes to this client are not supported.",
            "Nothing was written.",
            "No verified write capability exists for this item.",
            "Use the read-only view or edit the client directly.",
        ],
        ErrorCode::WriteBlocked => [
            "The change was blocked.",
            "Nothing was written.",
            "A policy, permission or managed layer prevents the write.",
            "Change the policy or choose another target.",
        ],
        ErrorCode::LossyWriteBlocked => [
            "The change would lose information.",
            "The file was not changed.",
            "A comment, unknown field or credential binding could not be preserved.",
            "Use Raw Config after reviewing the snapshot warning.",
        ],
        ErrorCode::PreservationUnproven => [
            "The change is not proven safe for this file.",
            "Nothing was written.",
            "Preservation of unknown fields has not been verified for this client version.",
            "Wait for a verified release or edit the file by hand.",
        ],
        ErrorCode::ValidationFailed => [
            "The new file did not pass validation.",
            "The original file was restored.",
            "The candidate did not re-read as planned.",
            "Review the plan and try again.",
        ],
        ErrorCode::ExternalChange => [
            "The configuration changed after the plan was created.",
            "Nothing was written.",
            "Another program edited the file.",
            "Rescan the target and review a new plan.",
        ],
        ErrorCode::SecretRedactionFailed => [
            "A value could not be safely hidden.",
            "Nothing was shown or written.",
            "The redactor could not classify a field.",
            "Report the problem with the error code.",
        ],
        ErrorCode::InternalAdapterFailure => [
            "An internal error occurred.",
            "Nothing was written.",
            "A defect in the adapter.",
            "Report the problem with the error code.",
        ],
        ErrorCode::SourceAmbiguous => [
            "Two configuration files exist for one target.",
            "Nothing was changed and no file was chosen.",
            "The client reads both files and the app cannot tell which one wins.",
            "Keep one of the files or merge them by hand, then rescan.",
        ],
    }
}

/// Builds the user-facing error for a code. `code` is the stable `AMS-ADP-NNN` text.
pub fn present(c: ErrorCode) -> UserFacingError {
    let [what, prot, cause, next] = texts(c);
    UserFacingError {
        code: c.as_str(),
        what_failed: t(what),
        what_was_protected: t(prot),
        cause: Some(t(cause)),
        next_action: t(next),
    }
}
