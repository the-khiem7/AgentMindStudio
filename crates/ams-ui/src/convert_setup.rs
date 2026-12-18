//! View model to Slint struct conversion for the setup file sheets (Phase 7). Like `convert_write`, this is
//! the only place where text of a setup file or an export crosses into a Slint `string`: every string it
//! passes is a `SafeText` or a fixed catalogue word, a secret is only a name, and a count is formatted here
//! (INV-17, INV-18, TST-70). No value, no value length and no raw file text reaches a sheet.

use crate::convert_write::{human_bytes, model};
use crate::generated as g;
use ams_view as v;
use slint::{ModelRc, SharedString};

fn s(t: &v::SafeText) -> SharedString {
    t.as_str().into()
}

/// "No secret names", "1 secret name needed" or "n secret names needed".
pub(crate) fn secrets_words(n: u32) -> String {
    match n {
        0 => "No secret names".to_owned(),
        1 => "1 secret name needed".to_owned(),
        n => format!("{n} secret names needed"),
    }
}

pub(crate) fn export_rows(rows: &[v::SetupExportRow], checked: &[bool]) -> ModelRc<g::SetupExRow> {
    model(
        rows.iter()
            .enumerate()
            .map(|(i, r)| g::SetupExRow {
                name: s(&r.name),
                transport: s(&r.transport),
                source: s(&r.source),
                secrets: secrets_words(r.secrets_needed).into(),
                checked: checked.get(i).copied().unwrap_or(false),
            })
            .collect(),
    )
}

pub(crate) fn findings(fs: &[v::SetupFindingView]) -> ModelRc<g::SetupFinding> {
    model(
        fs.iter()
            .map(|f| g::SetupFinding {
                server: s(&f.server),
                field: s(&f.field),
                rule: f.rule.into(),
                sentence: s(&f.sentence),
            })
            .collect(),
    )
}

pub(crate) fn class_word(c: v::CompatView) -> &'static str {
    match c {
        v::CompatView::Exact => "Exact",
        v::CompatView::Convertible => "Convertible",
        v::CompatView::Partial => "Partial",
        v::CompatView::Unsupported => "Unsupported",
        v::CompatView::Blocked => "Blocked",
    }
}

fn cells(cs: &[v::SetupClientCell]) -> ModelRc<g::SetupCell> {
    model(
        cs.iter()
            .map(|c| g::SetupCell {
                client: c.client.label().into(),
                word: class_word(c.class).into(),
                sentence: s(&c.sentence),
                not_carried: c
                    .fields_not_carried
                    .iter()
                    .map(v::SafeText::as_str)
                    .collect::<Vec<_>>()
                    .join(" ")
                    .into(),
            })
            .collect(),
    )
}

/// One row of the Servers step. `target` is the index into the targets of the read, `conflict` 0 to 2.
pub(crate) fn server_rows(
    view: &v::SetupImportView,
    picked: &[bool],
    target: &[Option<usize>],
    conflict: &[i32],
) -> ModelRc<g::SetupSrv> {
    model(
        view.servers
            .iter()
            .enumerate()
            .map(|(i, sv)| g::SetupSrv {
                name: s(&sv.name),
                transport: s(&sv.transport),
                secrets: sv
                    .secret_names
                    .iter()
                    .map(v::SafeText::as_str)
                    .collect::<Vec<_>>()
                    .join(", ")
                    .into(),
                warning: sv
                    .warnings
                    .first()
                    .map(s)
                    .unwrap_or_default(),
                picked: picked.get(i).copied().unwrap_or(false),
                target: target
                    .get(i)
                    .copied()
                    .flatten()
                    .and_then(|t| view.targets.get(t))
                    .map(|t| s(&t.name))
                    .unwrap_or_default(),
                conflict: conflict.get(i).copied().unwrap_or(0),
                cells: cells(&sv.per_client),
            })
            .collect(),
    )
}

/// The targets of the read for the server in focus; `selected` is the one it has.
pub(crate) fn target_rows(
    ts: &[v::SetupTargetView],
    selected: Option<usize>,
) -> ModelRc<g::SetupTgt> {
    model(
        ts.iter()
            .enumerate()
            .map(|(i, t)| g::SetupTgt {
                name: s(&t.name),
                pickable: t.pickable,
                reason: t.reason.as_ref().map(s).unwrap_or_default(),
                selected: selected == Some(i),
            })
            .collect(),
    )
}

/// Puts `items` into `current` row by row when both have the same length, so the controls of the rows keep their
/// keyboard focus; a list of another length is replaced.
pub(crate) fn merge<T: Clone + 'static>(current: ModelRc<T>, items: ModelRc<T>) -> ModelRc<T> {
    use slint::Model;
    if current.row_count() == items.row_count() && current.row_count() > 0 {
        for i in 0..items.row_count() {
            if let Some(r) = items.row_data(i) {
                current.set_row_data(i, r);
            }
        }
        current
    } else {
        items
    }
}

pub(crate) fn names(items: &[String]) -> ModelRc<SharedString> {
    model(items.iter().map(|x| SharedString::from(x.as_str())).collect())
}

pub(crate) fn done_rows(items: &[(v::OpId, String, bool)]) -> ModelRc<g::SetupDone> {
    model(
        items
            .iter()
            .map(|(_, text, can)| g::SetupDone {
                text: text.as_str().into(),
                can_restore: *can,
            })
            .collect(),
    )
}

pub(crate) fn size_words(bytes: u64) -> String {
    format!("{} ({bytes} bytes)", human_bytes(bytes))
}
