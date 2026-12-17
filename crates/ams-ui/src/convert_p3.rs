//! View model to Slint struct conversion for the Phase 3 panels: the Coverage actions, the portable
//! structure with the credential overrides and the compatibility of each client, and the reload
//! guidance. As in `convert_write`, every string is a `SafeText` or a fixed catalogue word, and a
//! credential binding becomes its non-secret name and the words "Redacted value" (INV-17, INV-18).

use crate::convert_write::model;
use crate::generated as g;
use ams_view as v;
use slint::{ModelRc, SharedString};

/// What a row of `Store.cov-actions` stands for, kept by the controller so a click carries only an
/// index: the logical item (the source of an Add), the binding in the client and the client.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ActTarget {
    pub item: v::ItemKey,
    pub binding: Option<v::ItemKey>,
    pub client: v::ClientId,
    pub label: String,
}

fn state_word(s: v::CoverageState) -> &'static str {
    match s {
        v::CoverageState::Present => "Present",
        v::CoverageState::Missing => "Missing",
        v::CoverageState::LinkedAlias => "Linked alias",
        v::CoverageState::Conflict => "Conflict",
        v::CoverageState::Incompatible => "Incompatible",
        v::CoverageState::IntentionalOverride => "Intentional override",
    }
}

/// One entry per missing binding (with its operations or the reason it has none) and one per present
/// binding that can be changed. The operations come from [`v::CoverageActionsView::offered`], so a
/// read-only or unverified row has none however the view was filled (INV-7).
pub(crate) fn act_rows(view: &v::CoverageActionsView) -> (Vec<g::ActRow>, Vec<ActTarget>) {
    let mut rows = Vec::new();
    let mut targets = Vec::new();
    for row in &view.rows {
        for client in v::ClientId::ALL {
            let ops = view.offered(row, client);
            let cell = &row.cells[client.index()];
            let missing = cell.state == v::CoverageState::Missing;
            if ops.is_empty() && !missing && cell.read_only.is_none() {
                continue;
            }
            let cap = view.capability(client);
            let reason: SharedString = if !ops.is_empty() {
                SharedString::default()
            } else if let Some(r) = &cell.read_only {
                r.as_str().into()
            } else if cap.write == v::RowWrite::Writable {
                format!("{}: this operation is not available", client.label()).into()
            } else {
                cap.reason_text().as_str().into()
            };
            rows.push(g::ActRow {
                item: row.label.as_str().into(),
                client: client.label().into(),
                state: state_word(cell.state).into(),
                can_add: ops.contains(&v::RowOp::Add),
                can_enable: ops.contains(&v::RowOp::Enable),
                can_disable: ops.contains(&v::RowOp::Disable),
                can_remove: ops.contains(&v::RowOp::Remove),
                reason,
            });
            targets.push(ActTarget {
                item: row.key,
                binding: cell.binding,
                client,
                label: row.label.as_str().to_owned(),
            });
        }
    }
    (rows, targets)
}

pub(crate) fn kv_rows(fields: &[v::DetailField]) -> ModelRc<g::KvRow> {
    model(
        fields
            .iter()
            .map(|f| g::KvRow {
                k: f.name.as_str().into(),
                v: f.value.as_str().into(),
                mono: f.mono,
            })
            .collect(),
    )
}

pub(crate) fn override_rows(overrides: &[v::ClientOverrideView]) -> ModelRc<g::OverrideRow> {
    model(
        overrides
            .iter()
            .flat_map(|o| {
                o.bindings.iter().map(move |b| g::OverrideRow {
                    client: o.client.label().into(),
                    name: b.name.as_str().into(),
                    note: b.value.label().into(),
                })
            })
            .collect(),
    )
}

pub(crate) fn compat_rows(compat: &[v::ClientCompatView]) -> ModelRc<g::CompatRow> {
    model(
        compat
            .iter()
            .map(|c| g::CompatRow {
                client: c.client.label().into(),
                word: c.class.label().into(),
                text: c.text.as_str().into(),
                lossy: model(c.lossy.iter().map(|l| l.as_str().into()).collect()),
            })
            .collect(),
    )
}

pub(crate) fn reload_rows(clients: &[v::ClientReloadView]) -> ModelRc<g::ReloadRow> {
    model(
        clients
            .iter()
            .map(|c| g::ReloadRow {
                client: c.client.label().into(),
                action: c.action.label().into(),
                text: c.text.as_str().into(),
            })
            .collect(),
    )
}
