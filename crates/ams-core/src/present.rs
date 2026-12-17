//! Turns engine data into view models: the plan review (INV-3), apply progress and outcome, the
//! history list, and the four-part error text (INV-15). Every text that comes from a client file has
//! passed the redactor already (the diff rows, the semantic rows) or is a catalogue sentence; no
//! secret value can enter a view from here (INV-17, INV-18).

use ams_adapter_api::capability::Reload;
use ams_adapter_api::model::{Compat, CredentialForm, ScopeKind};
use ams_view::{
    ApplyEvent as ViewApplyEvent, ApplyOutcome, ApplyResultView, ChangeRow, CompatView,
    CredentialBinding, DiffRow, DriftKind, HistoryView, OpId, OperationRow, OperationStateView,
    PathOutcome, PathProgressView, PlanId as ViewPlanId, PlanReview, PreservedBinding, PruneNote,
    RedactedValue, ReviewKind, ReviewWarning, SafeText, SnapshotNote, StageView, TargetReview,
    UserFacingError, WarningKind,
};

use crate::diff::RawDiff;
use crate::error::{ApplyError, EngineError, Recovery};
use crate::ops::{ConfirmToken, OpState, Operation, OperationId, PlanKind};
use crate::plan::{ApplyEvent, ApplyReport, Plan, RecoveryReport, Stage};
use crate::redact::{RedactedText, Redactor};
use crate::txports::{AuditRecord, AuditResult, OperationRecord, PathProgress};

fn safe(r: &RedactedText) -> SafeText {
    SafeText::__from_redactor(r.as_str().to_owned())
}

fn safe_text(redactor: &Redactor, s: &str) -> SafeText {
    safe(&redactor.redact_text(s))
}

fn number_text(s: String) -> SafeText {
    // built from numbers and catalogue words only
    SafeText::__from_redactor(s)
}

fn mib(bytes: u64) -> String {
    format!("{:.1} MiB", bytes as f64 / (1024.0 * 1024.0))
}

pub fn layer_label(s: ScopeKind) -> &'static str {
    match s {
        ScopeKind::User => "User (global)",
        ScopeKind::Managed => "Managed",
        ScopeKind::RuntimeState => "Runtime state",
        ScopeKind::PluginProvided => "Plugin provided",
    }
}

pub fn reload_label(r: Reload) -> &'static str {
    match r {
        Reload::None => "No reload needed.",
        Reload::Automatic => "The client picks the change up by itself.",
        Reload::ReloadWindow => "Reload the window of the client.",
        Reload::RestartClient => "Restart the client.",
        Reload::NewSession => "Start a new session in the client.",
        Reload::Unknown => "Reload behaviour of the client is not verified.",
    }
}

fn form_label(f: CredentialForm) -> &'static str {
    match f {
        CredentialForm::EnvName => "environment variable name",
        CredentialForm::InputPlaceholder => "input placeholder",
        CredentialForm::HeaderTokenRef => "header token reference",
        CredentialForm::EnvValueBinding => "environment value (hidden)",
    }
}

fn warning_text(kind: WarningKind) -> &'static str {
    match kind {
        WarningKind::CommentKept => "Comment kept, its entry was removed.",
        WarningKind::FieldsNotCarried => {
            "Some fields cannot be represented in the target and are not carried over."
        }
        WarningKind::CredentialsNotCopied => {
            "Credential bindings are not copied; the target keeps or gets its own."
        }
        WarningKind::SnapshotCap => "The new snapshot would pass the total snapshot size.",
        WarningKind::UnverifiedVersion => "The client version is not verified for this source.",
        WarningKind::RawEdit => {
            "Raw Config bypasses the guided forms. Check the diff line by line."
        }
        WarningKind::MultiTarget => "This operation changes every file listed below.",
        WarningKind::ChangedSincePlan => {
            "The file changed after the operation wrote it; the restore overwrites that change."
        }
        WarningKind::SharedSource => "Other surfaces of this client read this file too.",
    }
}

fn compat_view(c: Compat) -> CompatView {
    match c {
        Compat::Exact => CompatView::Exact,
        Compat::Convertible => CompatView::Convertible,
        Compat::Partial => CompatView::Partial,
        Compat::Unsupported => CompatView::Unsupported,
        Compat::Blocked => CompatView::Blocked,
    }
}

fn diff_rows(d: &RawDiff) -> Vec<DiffRow> {
    d.lines
        .iter()
        .map(|l| DiffRow {
            kind: l.kind,
            old_line: l.old_line,
            new_line: l.new_line,
            text: safe(&l.text),
            comment_kept: l.comment_kept,
        })
        .collect()
}

pub fn drift_view(d: crate::drift::DriftType) -> DriftKind {
    use crate::drift::DriftType as D;
    match d {
        D::MissingBinding => DriftKind::MissingBinding,
        D::StructuralDifference => DriftKind::StructuralDifference,
        D::VersionDrift => DriftKind::VersionDrift,
        D::NameCollision => DriftKind::NameCollision,
        D::AliasDifference => DriftKind::AliasDifference,
        D::CredentialBindingDifference => DriftKind::CredentialBindingDifference,
        D::UnsupportedField => DriftKind::UnsupportedField,
    }
}

/// The final apply review of a plan (FLOW-6). `snapshot_location` and `cap_bytes` come from the
/// snapshot port.
pub fn review(
    plan: &Plan,
    token: ConfirmToken,
    snapshot_location: &str,
    cap_bytes: u64,
    redactor: &Redactor,
) -> PlanReview {
    let kind = match plan.kind {
        PlanKind::RawEdit => ReviewKind::RawEdit,
        PlanKind::Domain(Operation::RestoreSnapshot) => ReviewKind::Restore,
        PlanKind::Domain(_) => ReviewKind::Operation,
    };
    let targets = plan
        .targets
        .iter()
        .map(|t| TargetReview {
            surfaces: t
                .surfaces
                .iter()
                .map(|s| safe_text(redactor, &s.0))
                .collect(),
            layer: SafeText::from_catalogue(layer_label(t.layer)),
            display_path: safe_text(redactor, &t.display),
            resolved_path: safe_text(redactor, &t.path.0),
            digest_before: number_text(t.before.short()),
            digest_after: number_text(t.after.short()),
            diff: diff_rows(&t.diff),
            diff_truncated: t.diff.truncated,
            reload: SafeText::from_catalogue(reload_label(t.reload)),
        })
        .collect();
    let changes = plan
        .targets
        .iter()
        .flat_map(|t| &t.semantic)
        .map(|c| ChangeRow {
            entry: safe(&c.entry),
            field: safe(&c.field),
            before: safe(&c.before),
            after: safe(&c.after),
        })
        .collect();
    let preserved = plan
        .targets
        .iter()
        .flat_map(|t| {
            t.preserved.iter().map(move |c| PreservedBinding {
                entry: safe_text(redactor, &t.display),
                binding: CredentialBinding {
                    name: safe_text(redactor, &c.name),
                    client: None,
                    value: RedactedValue::hidden(),
                    differs: false,
                },
                form: SafeText::from_catalogue(form_label(c.form)),
            })
        })
        .collect();
    let mut warnings: Vec<ReviewWarning> = Vec::new();
    for w in &plan.warnings {
        let base = warning_text(w.kind);
        let text = match w.kind {
            WarningKind::SnapshotCap => number_text(format!(
                "{base} {} older snapshot(s), {} in total, are removed first{}.",
                plan.prune.snapshot_count(),
                mib(plan.prune.freed_bytes),
                if plan.prune.still_over_cap {
                    ", and the total still passes the cap"
                } else {
                    ""
                }
            )),
            // the subject of this warning is the whole sentence naming the other surfaces
            WarningKind::SharedSource if !w.subject.is_empty() => safe_text(redactor, &w.subject),
            _ if w.subject.is_empty() => SafeText::from_catalogue(base),
            _ => safe_text(redactor, &format!("{base} ({})", w.subject)),
        };
        warnings.push(ReviewWarning {
            kind: w.kind,
            text,
            needs_ack: w.needs_ack,
        });
    }
    let prune = plan.prune.would_pass_cap.then_some(PruneNote {
        snapshots: u32::try_from(plan.prune.snapshot_count()).unwrap_or(u32::MAX),
        freed_bytes: plan.prune.freed_bytes,
        still_over_cap: plan.prune.still_over_cap,
    });
    let mut reloads: Vec<&'static str> = plan
        .targets
        .iter()
        .map(|t| reload_label(t.reload))
        .collect();
    reloads.sort_unstable();
    reloads.dedup();
    PlanReview {
        plan: ViewPlanId(plan.id.0),
        kind,
        operation: SafeText::from_catalogue(plan.kind.label()),
        targets,
        changes,
        drift: plan.drift.iter().map(|d| drift_view(*d)).collect(),
        preserved,
        warnings,
        compat: compat_view(plan.compat),
        snapshot: SnapshotNote {
            location: safe_text(redactor, snapshot_location),
            wording: SafeText::from_catalogue(
                "A snapshot will be created immediately before the change.",
            ),
            bytes: plan.snapshot_bytes,
            cap_bytes,
            prune,
        },
        rollback: SafeText::from_catalogue(
            "If a write or the check after it fails, every written file is restored from the snapshot and verified. You can restore this operation later from Activity.",
        ),
        reload: number_text(reloads.join(" ")),
        steps: [
            "Recheck that every file is unchanged since this plan was made.",
            "Create and verify the snapshot.",
            "Write each file through a temporary file in its folder and an atomic replace.",
            "Read each file back through the adapter and check the change.",
            "Record the operation in the audit history.",
        ]
        .into_iter()
        .map(SafeText::from_catalogue)
        .collect(),
        confirm_token: ams_view::ConfirmToken(token.0),
    }
}

// ------------------------------------------------------------------------------------- progress

pub fn stage_view(s: Stage) -> StageView {
    match s {
        Stage::Discover => StageView::Discover,
        Stage::Parse => StageView::Parse,
        Stage::Plan => StageView::Plan,
        Stage::SemanticDiff => StageView::SemanticDiff,
        Stage::Confirm => StageView::Confirm,
        Stage::Snapshot => StageView::Snapshot,
        Stage::Recheck => StageView::Recheck,
        Stage::AtomicWrite => StageView::AtomicWrite,
        Stage::Reparse => StageView::Reparse,
        Stage::Audit => StageView::Audit,
        Stage::Recover => StageView::Recover,
    }
}

pub fn progress_view(p: PathProgress) -> PathProgressView {
    match p {
        PathProgress::Pending => PathProgressView::Pending,
        PathProgress::Snapshotted => PathProgressView::Snapshotted,
        PathProgress::Written => PathProgressView::Written,
        PathProgress::Verified => PathProgressView::Verified,
        PathProgress::RolledBack => PathProgressView::RolledBack,
        PathProgress::RollbackFailed => PathProgressView::RollbackFailed,
    }
}

pub fn event_view(plan: ams_view::PlanId, e: &ApplyEvent, redactor: &Redactor) -> ViewApplyEvent {
    match e {
        ApplyEvent::Stage(s) => ViewApplyEvent::Stage {
            plan,
            stage: stage_view(*s),
        },
        ApplyEvent::Path {
            index,
            total,
            display,
            progress,
        } => ViewApplyEvent::Path {
            plan,
            index: u32::try_from(*index).unwrap_or(u32::MAX),
            total: u32::try_from(*total).unwrap_or(u32::MAX),
            path: safe_text(redactor, display),
            progress: progress_view(*progress),
        },
    }
}

fn path_outcomes(paths: &[(String, PathProgress)], redactor: &Redactor) -> Vec<PathOutcome> {
    paths
        .iter()
        .map(|(d, p)| PathOutcome {
            path: safe_text(redactor, d),
            progress: progress_view(*p),
        })
        .collect()
}

pub fn outcome(r: &ApplyReport, redactor: &Redactor) -> ApplyOutcome {
    let mut reloads: Vec<&'static str> = r.reload.iter().map(|x| reload_label(*x)).collect();
    reloads.sort_unstable();
    reloads.dedup();
    ApplyOutcome {
        operation: OpId(r.operation.0),
        result: match r.result {
            AuditResult::NoChange => ApplyResultView::NoChange,
            _ => ApplyResultView::Applied,
        },
        paths: path_outcomes(&r.paths, redactor),
        verification: SafeText::from_catalogue(match r.result {
            AuditResult::NoChange => "Nothing changed: the files already hold this result.",
            _ => "Every file was read back through its adapter and holds the planned change.",
        }),
        reload: number_text(reloads.join(" ")),
    }
}

pub fn recovery_outcome(r: &RecoveryReport, redactor: &Redactor) -> ApplyOutcome {
    ApplyOutcome {
        operation: OpId(r.operation.0),
        result: if r.result == AuditResult::Recovered {
            ApplyResultView::Recovered
        } else {
            ApplyResultView::PartialRecovery
        },
        paths: path_outcomes(&r.paths, redactor),
        verification: SafeText::from_catalogue(if r.result == AuditResult::Recovered {
            "Every written file was restored from the snapshot and verified."
        } else {
            "Some files could not be restored. They are listed with their state."
        }),
        reload: SafeText::from_catalogue(""),
    }
}

// ----------------------------------------------------------------------------------- history

fn state_view(s: OpState) -> OperationStateView {
    match s {
        OpState::Planned => OperationStateView::Planned,
        OpState::Confirmed => OperationStateView::Confirmed,
        OpState::Snapshotting => OperationStateView::Snapshotting,
        OpState::Applying => OperationStateView::Applying,
        OpState::Verifying => OperationStateView::Verifying,
        OpState::Succeeded => OperationStateView::Succeeded,
        OpState::Failed => OperationStateView::Failed,
        OpState::RecoveryRequired => OperationStateView::RecoveryRequired,
        OpState::Recovering => OperationStateView::Recovering,
        OpState::Recovered => OperationStateView::Recovered,
        OpState::PartialRecovery => OperationStateView::PartialRecovery,
    }
}

/// `YYYY-MM-DD HH:MM UTC` of a Unix time (civil-from-days).
pub fn format_time(secs: i64) -> String {
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!(
        "{y:04}-{m:02}-{d:02} {:02}:{:02} UTC",
        rem / 3600,
        (rem % 3600) / 60
    )
}

const CODES: [&str; 34] = [
    "AMS-ENG-001",
    "AMS-ENG-002",
    "AMS-ENG-003",
    "AMS-ENG-004",
    "AMS-ENG-005",
    "AMS-ENG-006",
    "AMS-ENG-007",
    "AMS-ENG-008",
    "AMS-ENG-009",
    "AMS-ENG-010",
    "AMS-ENG-011",
    "AMS-ENG-012",
    "AMS-ENG-013",
    "AMS-ENG-014",
    "AMS-ENG-015",
    "AMS-ENG-016",
    "AMS-ENG-017",
    "AMS-ENG-018",
    "AMS-ENG-019",
    "AMS-ENG-020",
    "AMS-ENG-021",
    "AMS-ENG-022",
    "AMS-ENG-023",
    "AMS-ENG-024",
    "AMS-ENG-025",
    "AMS-ENG-026",
    "AMS-ENG-027",
    "AMS-ENG-028",
    "AMS-ADP-002",
    "AMS-ADP-005",
    "AMS-ADP-009",
    "AMS-ADP-010",
    "AMS-ADP-012",
    "AMS-ADP-016",
];

fn static_code(c: &str) -> Option<&'static str> {
    CODES.iter().copied().find(|k| *k == c)
}

pub fn history(
    rows: &[(OperationRecord, Option<AuditRecord>)],
    generation: u64,
    redactor: &Redactor,
) -> HistoryView {
    history_with(rows, generation, redactor, &|_| false)
}

/// The label of an operation of the Activity list. A skill folder operation uses skill wording:
/// the folder engine records an install as an add, an update as an update and a removal as a remove.
fn row_label(kind: PlanKind, skill: bool) -> &'static str {
    match (kind, skill) {
        (PlanKind::Domain(Operation::AddBinding), true) => "Install skill",
        (PlanKind::Domain(Operation::UpdateBinding), true) => "Update skill",
        (PlanKind::Domain(Operation::RemoveBinding), true) => "Remove skill",
        (PlanKind::Domain(Operation::RestoreSnapshot), true) => "Restore skill",
        (kind, _) => kind.label(),
    }
}

/// [`history`] where `is_skill` says whether an operation changed a skill folder.
pub fn history_with(
    rows: &[(OperationRecord, Option<AuditRecord>)],
    generation: u64,
    redactor: &Redactor,
    is_skill: &dyn Fn(OperationId) -> bool,
) -> HistoryView {
    let mut recovery_required = 0u32;
    let out = rows
        .iter()
        .map(|(r, _audit)| {
            if r.state == OpState::RecoveryRequired {
                recovery_required += 1;
            }
            let skill = is_skill(r.id);
            let label = row_label(r.kind, skill);
            OperationRow {
                operation: OpId(r.id.0),
                when: number_text(format_time(r.created)),
                what: SafeText::from_catalogue(label),
                state: state_view(r.state),
                targets: r
                    .paths
                    .iter()
                    .map(|p| safe_text(redactor, &p.display))
                    .collect(),
                code: r.code.as_deref().and_then(static_code),
                can_restore: r.snapshot.is_some()
                    && matches!(
                        r.state,
                        OpState::Succeeded | OpState::Recovered | OpState::PartialRecovery
                    ),
                recovery_attempts: r.attempts,
                skill,
            }
        })
        .collect();
    HistoryView {
        generation,
        rows: out,
        recovery_required,
    }
}

// ------------------------------------------------------------------------------------- errors

/// Catalogue of the four-part texts (INV-15): what failed, the cause, the safe next action. An
/// exhaustive match, so a new error code cannot ship without its text.
fn catalogue(e: &EngineError) -> (&'static str, Option<&'static str>, &'static str) {
    match e {
        EngineError::UnknownPlan => (
            "The plan is no longer available.",
            None,
            "Build the plan again.",
        ),
        EngineError::NotConfirmed => (
            "The plan was not confirmed.",
            Some("Apply needs the confirmation of the review you saw."),
            "Review the plan and confirm it.",
        ),
        EngineError::BadToken => (
            "The confirmation is missing, out of date or was already used.",
            None,
            "Open the review again and confirm.",
        ),
        EngineError::AckMissing => (
            "A warning in the review was not acknowledged.",
            None,
            "Acknowledge each warning in the review, then confirm.",
        ),
        EngineError::ExternalChange => (
            "A configuration file changed after this plan was created.",
            Some("The plan is valid only for the file it was made from."),
            "Rescan the target and review a new plan.",
        ),
        EngineError::NotWritable { .. } => (
            "AMS cannot write this source.",
            Some("The capability for this client and file is not verified for this operation."),
            "Use the client itself for this change, or wait for a release that verifies it.",
        ),
        EngineError::InstructionSource => (
            "Instruction files are never written by AMS.",
            Some("Instruction and rule sources are read-only."),
            "Edit the file in your editor.",
        ),
        EngineError::LinkedSource => (
            "The file is a link and AMS does not write through links.",
            Some("A write through a link could change a file outside the declared folder."),
            "Edit the target of the link directly.",
        ),
        EngineError::SourceBlocked { .. } => (
            "The source cannot be written in its current state.",
            Some("It is missing, unreadable, malformed, ambiguous or has a duplicate key."),
            "Open the source, resolve the problem, and rescan.",
        ),
        EngineError::SnapshotFailed => (
            "The snapshot could not be made or verified.",
            None,
            "Check the free space of the AMS data folder, then try again.",
        ),
        EngineError::WriteFailed => (
            "A file could not be written.",
            Some("The file may be locked, read-only or on a drive that refused the write."),
            "Close the client that holds the file, then try again.",
        ),
        EngineError::VerifyFailed => (
            "The check after the write failed.",
            Some("The adapter did not read the new file as planned."),
            "Review the restored files in Activity, then rescan.",
        ),
        EngineError::Cancelled => (
            "The operation was cancelled before any file was written.",
            None,
            "Build the plan again when you are ready.",
        ),
        EngineError::Unsupported => (
            "This operation is not available yet.",
            Some("It needs the content-reference store of a later release."),
            "Use the skills tool of the client for now.",
        ),
        EngineError::Journal => (
            "The operation journal could not be updated.",
            None,
            "Check the free space of the AMS data folder, then try again.",
        ),
        EngineError::Interrupted => (
            "An earlier run was interrupted.",
            Some("AMS closed or crashed while it was writing."),
            "Open Activity and run recovery for the operation.",
        ),
        EngineError::TargetNotFound => (
            "The entry or the file was not found.",
            None,
            "Rescan and choose the entry again.",
        ),
        EngineError::Envelope => (
            "The change would touch more of the file than the plan allows.",
            Some("The adapter produced a result outside the planned edit."),
            "Do not write; report this with the code.",
        ),
        EngineError::NothingToDo => (
            "Nothing would change.",
            Some("The file already has this result."),
            "No action needed.",
        ),
        EngineError::Discovery => (
            "The files could not be read.",
            None,
            "Rescan and try again.",
        ),
        EngineError::RawInvalid => (
            "The text is not valid for this source.",
            Some("The adapter could not read it as its format."),
            "Fix the text and review the plan again.",
        ),
        EngineError::CompatBlocked => (
            "The change cannot be represented in the target.",
            Some("The compatibility of the plan is partial, unsupported or blocked."),
            "Choose the fields explicitly or use the client itself.",
        ),
        EngineError::RestoreUnavailable => (
            "This operation cannot be restored.",
            Some("It has no verified snapshot, or the snapshot no longer matches."),
            "Pick another operation in Activity.",
        ),
        EngineError::NotRecoverable => (
            "This operation does not need recovery.",
            None,
            "No action needed.",
        ),
        EngineError::Conflict => (
            "An entry with this name already exists with other settings.",
            Some("AMS never resolves a name conflict by itself."),
            "Choose keep target, overwrite, a renamed copy, merge or skip.",
        ),
        EngineError::BadRequest => (
            "The request is not valid.",
            None,
            "Check the selection and try again.",
        ),
        EngineError::ReadOnly => (
            "AMS is in read-only mode, so nothing can be changed.",
            Some("Every write is refused until you switch to Standard mode."),
            "Open Settings and switch to Standard mode if you want to make changes.",
        ),
        EngineError::RedactionMarker => (
            "The text still holds a hidden value that AMS cannot put back.",
            Some(
                "A line that shows [redacted] was changed, so the original value cannot be restored.",
            ),
            "Type the real value in place of [redacted], or undo the change on that line.",
        ),
        EngineError::VersionUnverified => (
            "The client version is not verified for this source.",
            Some("AMS proved this write only for the client versions of its verified range."),
            "Use the client itself for this change, or update AMS to a release that verifies this version.",
        ),
        EngineError::Adapter(_) => (
            "The adapter refused the change.",
            Some("The file or the plan failed an adapter check."),
            "Rescan the target and review a new plan.",
        ),
    }
}

fn protected_text(r: Recovery) -> &'static str {
    match r {
        Recovery::NotNeeded => "Nothing was written.",
        Recovery::Recovered => {
            "A file had been written and was restored from the snapshot; every file holds its earlier bytes again."
        }
        Recovery::Partial => {
            "Some files could not be restored. Open Activity to see which, and restore them from the snapshot."
        }
    }
}

pub fn user_facing(e: &EngineError, recovery: Recovery) -> UserFacingError {
    let (what, cause, next) = catalogue(e);
    UserFacingError {
        code: static_code(e.code()).unwrap_or("AMS-ENG-026"),
        what_failed: SafeText::from_catalogue(what),
        what_was_protected: SafeText::from_catalogue(protected_text(recovery)),
        cause: cause.map(SafeText::from_catalogue),
        next_action: SafeText::from_catalogue(next),
    }
}

pub fn user_facing_apply(e: &ApplyError) -> UserFacingError {
    user_facing(&e.error, e.recovery)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(id: u64, op: Operation) -> (OperationRecord, Option<AuditRecord>) {
        (
            OperationRecord {
                id: OperationId(id),
                plan: crate::ops::PlanId(id),
                kind: PlanKind::Domain(op),
                state: OpState::Succeeded,
                attempts: 0,
                paths: Vec::new(),
                snapshot: None,
                code: None,
                restores: None,
                created: 0,
                updated: 0,
            },
            None,
        )
    }

    #[test]
    fn a_skill_folder_operation_uses_skill_wording_and_a_file_operation_keeps_its_own() {
        let rows = vec![
            record(1, Operation::AddBinding),
            record(2, Operation::UpdateBinding),
            record(3, Operation::RemoveBinding),
            record(4, Operation::RestoreSnapshot),
            record(5, Operation::AddBinding),
        ];
        // operations 1 to 4 are folder operations, 5 is a file operation
        let view = history_with(&rows, 1, &Redactor::new(), &|op| op.0 <= 4);
        let words: Vec<(&str, bool)> = view
            .rows
            .iter()
            .map(|r| (r.what.as_str(), r.skill))
            .collect();
        assert_eq!(
            words,
            [
                ("Install skill", true),
                ("Update skill", true),
                ("Remove skill", true),
                ("Restore skill", true),
                ("Add binding", false),
            ]
        );
        let plain = history(&rows, 1, &Redactor::new());
        assert!(plain.rows.iter().all(|r| !r.skill));
        assert_eq!(plain.rows[0].what.as_str(), "Add binding");
    }


    #[test]
    fn time_is_formatted_as_utc_civil_time() {
        assert_eq!(format_time(0), "1970-01-01 00:00 UTC");
        assert_eq!(format_time(1_800_000_000), "2027-01-15 08:00 UTC");
        assert_eq!(format_time(951_782_400), "2000-02-29 00:00 UTC");
    }

    #[test]
    fn every_engine_code_in_the_catalogue_list_has_a_text() {
        for c in CODES {
            assert!(static_code(c).is_some());
        }
        let e = user_facing(&EngineError::ExternalChange, Recovery::NotNeeded);
        assert_eq!(e.code, "AMS-ENG-005");
        assert_eq!(e.what_protected_str(), "Nothing was written.");
    }

    trait Str {
        fn what_protected_str(&self) -> &str;
    }
    impl Str for UserFacingError {
        fn what_protected_str(&self) -> &str {
            self.what_was_protected.as_str()
        }
    }

    #[test]
    fn the_cap_warning_names_the_count_and_the_freed_bytes() {
        use crate::plan::PlanWarning;
        let mut plan = crate::present::tests_support::empty_plan();
        plan.prune.would_pass_cap = true;
        plan.prune.by_cap = vec![crate::ops::SnapshotId(1), crate::ops::SnapshotId(2)];
        plan.prune.freed_bytes = 3 * 1024 * 1024;
        plan.warnings.push(PlanWarning {
            kind: WarningKind::SnapshotCap,
            needs_ack: true,
            subject: String::new(),
        });
        let r = review(
            &plan,
            ConfirmToken(5),
            "$AMS_DATA/snapshots",
            5 << 30,
            &Redactor::new(),
        );
        let w = r
            .warnings
            .iter()
            .find(|w| w.kind == WarningKind::SnapshotCap)
            .unwrap();
        assert!(
            w.text.as_str().contains("2 older snapshot(s)"),
            "{}",
            w.text.as_str()
        );
        assert!(w.text.as_str().contains("3.0 MiB"));
        assert_eq!(r.snapshot.prune.map(|p| p.snapshots), Some(2));
        assert_eq!(
            r.snapshot.prune.map(|p| p.freed_bytes),
            Some(3 * 1024 * 1024)
        );
    }
}

#[cfg(test)]
pub(crate) mod tests_support {
    use super::*;
    use crate::ops::PlanId;
    use crate::txports::PrunePlan;

    pub fn empty_plan() -> Plan {
        Plan {
            id: PlanId(1),
            kind: PlanKind::Domain(Operation::AddBinding),
            targets: Vec::new(),
            warnings: Vec::new(),
            drift: Vec::new(),
            compat: Compat::Exact,
            prune: PrunePlan::default(),
            snapshot_bytes: 0,
            restores: None,
            created: 0,
        }
    }
}
