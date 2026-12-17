//! View model to Slint struct conversion for the write flow. Like `convert`, this is the only place
//! where text of a plan review crosses into a Slint `string`: every string it passes is a `SafeText`
//! or a fixed catalogue word, a preserved credential binding converts to its non-secret name and the
//! words "Redacted value", and a number is formatted here (INV-17, INV-18, A11Y-4).

use crate::generated as g;
use ams_view as v;
use slint::{ModelRc, SharedString, VecModel};

/// Stable code of "a file changed after the plan was made" (AMS-ENG-005). The UI layer cannot depend
/// on the engine, so the one code that selects the conflict state is named here.
pub(crate) const CODE_EXTERNAL_CHANGE: &str = "AMS-ENG-005";

fn s(t: &v::SafeText) -> SharedString {
    t.as_str().into()
}

pub(crate) fn model<T: Clone + 'static>(items: Vec<T>) -> ModelRc<T> {
    ModelRc::new(VecModel::from(items))
}

pub(crate) fn warning_word(k: v::WarningKind) -> &'static str {
    match k {
        v::WarningKind::CommentKept => "Comment kept, its entry was removed",
        v::WarningKind::FieldsNotCarried => "Fields not carried over",
        v::WarningKind::CredentialsNotCopied => "Credentials not copied",
        v::WarningKind::SnapshotCap => "Snapshot size cap",
        v::WarningKind::UnverifiedVersion => "Client version not verified",
        v::WarningKind::RawEdit => "Raw Config edit",
        v::WarningKind::MultiTarget => "Several files change",
        v::WarningKind::ChangedSincePlan => "A file changed since the plan was made",
        v::WarningKind::SharedSource => "Other surfaces read this file too",
    }
}

/// A warning of loss must be acknowledged whatever the engine flagged (INV-3: Apply stays inert until
/// the loss and the targets are acknowledged).
pub(crate) fn needs_ack(w: &v::ReviewWarning) -> bool {
    w.needs_ack || w.kind == v::WarningKind::FieldsNotCarried
}

pub(crate) fn compat_word(c: v::CompatView) -> &'static str {
    match c {
        v::CompatView::Exact => "Exact",
        v::CompatView::Convertible => "Convertible",
        v::CompatView::Partial => "Partial, some fields are not carried over",
        v::CompatView::Unsupported => "Unsupported",
        v::CompatView::Blocked => "Blocked",
    }
}

pub(crate) fn warn_row(w: &v::ReviewWarning, acked: bool) -> g::WarnRow {
    g::WarnRow {
        word: warning_word(w.kind).into(),
        text: s(&w.text),
        needs_ack: needs_ack(w),
        acked,
        kept: w.kind == v::WarningKind::CommentKept,
    }
}

pub(crate) fn warn_rows(ws: &[v::ReviewWarning], acked: &[bool]) -> ModelRc<g::WarnRow> {
    model(
        ws.iter()
            .enumerate()
            .map(|(i, w)| warn_row(w, acked.get(i).copied().unwrap_or(false)))
            .collect(),
    )
}

pub(crate) fn change_rows(rows: &[v::ChangeRow]) -> ModelRc<g::ChangeLineRow> {
    model(
        rows.iter()
            .map(|c| g::ChangeLineRow {
                entry: s(&c.entry),
                field: s(&c.field),
                before: s(&c.before),
                after: s(&c.after),
            })
            .collect(),
    )
}

pub(crate) fn preserved_rows(rows: &[v::PreservedBinding]) -> ModelRc<g::PreservedRow> {
    model(
        rows.iter()
            .map(|p| g::PreservedRow {
                entry: s(&p.entry),
                name: s(&p.binding.name),
                form: s(&p.form),
            })
            .collect(),
    )
}

fn join(items: &[v::SafeText]) -> String {
    items
        .iter()
        .map(v::SafeText::as_str)
        .collect::<Vec<_>>()
        .join(", ")
}

pub(crate) fn target_rows(ts: &[v::TargetReview]) -> ModelRc<g::TargetRow> {
    model(
        ts.iter()
            .map(|t| g::TargetRow {
                name: join(&t.surfaces).into(),
                layer: s(&t.layer),
                display_path: s(&t.display_path),
                resolved_path: s(&t.resolved_path),
                digests: format!(
                    "{} before, {} after",
                    t.digest_before.as_str(),
                    t.digest_after.as_str()
                )
                .into(),
                reload: s(&t.reload),
                lines: i32::try_from(t.diff.len()).unwrap_or(i32::MAX),
                truncated: t.diff_truncated,
            })
            .collect(),
    )
}

pub(crate) fn target_names(ts: &[v::TargetReview]) -> ModelRc<SharedString> {
    model(
        ts.iter()
            .map(|t| {
                let name = join(&t.surfaces);
                SharedString::from(format!("{name}: {}", t.display_path.as_str()))
            })
            .collect(),
    )
}

fn mark(k: v::DiffKind) -> g::DiffMark {
    match k {
        v::DiffKind::Context => g::DiffMark::Context,
        v::DiffKind::Added => g::DiffMark::Added,
        v::DiffKind::Removed => g::DiffMark::Removed,
        v::DiffKind::Redacted => g::DiffMark::Redacted,
        v::DiffKind::Gap => g::DiffMark::Gap,
    }
}

fn number(n: Option<u32>) -> SharedString {
    n.map(|n| n.to_string()).unwrap_or_default().into()
}

pub(crate) fn diff_rows(rows: &[v::DiffRow]) -> ModelRc<g::DiffLineRow> {
    model(
        rows.iter()
            .map(|r| g::DiffLineRow {
                mark: mark(r.kind),
                old_no: number(r.old_line),
                new_no: number(r.new_line),
                text: s(&r.text),
                kept: r.comment_kept,
            })
            .collect(),
    )
}

/// "1.5 MiB" style size, one decimal above 1 KiB.
pub(crate) fn human_bytes(b: u64) -> String {
    const K: f64 = 1024.0;
    // a size for display, so the float conversion may round
    #[allow(clippy::cast_precision_loss)]
    let f = b as f64;
    if f < K {
        format!("{b} bytes")
    } else if f < K * K {
        format!("{:.1} KiB", f / K)
    } else if f < K * K * K {
        format!("{:.1} MiB", f / (K * K))
    } else {
        format!("{:.1} GiB", f / (K * K * K))
    }
}

/// The cap warning of AMS-D30 in words, or empty when the new snapshot fits.
pub(crate) fn cap_warning(note: &v::SnapshotNote) -> String {
    match note.prune {
        None => String::new(),
        Some(p) => format!(
            "The new snapshot would pass the total snapshot size cap of {}. {} older snapshot(s), {} in all, are removed first{}.",
            human_bytes(note.cap_bytes),
            p.snapshots,
            human_bytes(p.freed_bytes),
            if p.still_over_cap {
                ", and the total still passes the cap"
            } else {
                ""
            }
        ),
    }
}

pub(crate) fn state_word(st: v::OperationStateView) -> &'static str {
    match st {
        v::OperationStateView::Planned => "Planned",
        v::OperationStateView::Confirmed => "Confirmed",
        v::OperationStateView::Snapshotting => "Creating the snapshot",
        v::OperationStateView::Applying => "Writing",
        v::OperationStateView::Verifying => "Verifying",
        v::OperationStateView::Succeeded => "Succeeded",
        v::OperationStateView::Failed => "Failed",
        v::OperationStateView::RecoveryRequired => "Recovery required",
        v::OperationStateView::Recovering => "Recovering",
        v::OperationStateView::Recovered => "Recovered",
        v::OperationStateView::PartialRecovery => "Partly recovered",
    }
}

fn needs_attention(st: v::OperationStateView) -> bool {
    matches!(
        st,
        v::OperationStateView::RecoveryRequired
            | v::OperationStateView::PartialRecovery
            | v::OperationStateView::Failed
    )
}

pub(crate) fn op_rows(rows: &[v::OperationRow]) -> ModelRc<g::OpRow> {
    model(
        rows.iter()
            .map(|r| g::OpRow {
                what: s(&r.what),
                when: s(&r.when),
                state: state_word(r.state).into(),
                attention: needs_attention(r.state),
                targets: join(&r.targets).into(),
                code: r.code.unwrap_or_default().into(),
                can_restore: r.can_restore,
                can_recover: r.state == v::OperationStateView::RecoveryRequired,
                attempts: if r.recovery_attempts > 0 {
                    format!("Recovery attempts: {}.", r.recovery_attempts).into()
                } else {
                    SharedString::default()
                },
            })
            .collect(),
    )
}

pub(crate) fn path_state_word(p: v::PathProgressView) -> &'static str {
    match p {
        v::PathProgressView::Pending => "Waiting",
        v::PathProgressView::Snapshotted => "Snapshot made",
        v::PathProgressView::Written => "Written",
        v::PathProgressView::Verified => "Verified",
        v::PathProgressView::RolledBack => "Restored from the snapshot",
        v::PathProgressView::RollbackFailed => "Could not be restored",
    }
}

pub(crate) fn path_rows(paths: &[v::PathOutcome]) -> ModelRc<g::PathRow> {
    model(
        paths
            .iter()
            .map(|p| g::PathRow {
                path: s(&p.path),
                state: path_state_word(p.progress).into(),
            })
            .collect(),
    )
}

/// The position of a pipeline stage among the five steps the review lists (recheck, snapshot, write,
/// reparse, audit), or none for a stage before the confirmation.
pub(crate) fn step_of(stage: v::StageView) -> Option<usize> {
    match stage {
        v::StageView::Recheck => Some(0),
        v::StageView::Snapshot => Some(1),
        v::StageView::AtomicWrite => Some(2),
        v::StageView::Reparse => Some(3),
        v::StageView::Audit => Some(4),
        _ => None,
    }
}

pub(crate) fn step_rows(steps: &[v::SafeText], state: &[i32]) -> ModelRc<g::StepRow> {
    model(
        steps
            .iter()
            .enumerate()
            .map(|(i, t)| g::StepRow {
                text: s(t),
                state: state.get(i).copied().unwrap_or(0),
            })
            .collect(),
    )
}
