//! View model to Slint struct conversion. This is the only place where text crosses into a Slint
//! `string`, and every string it passes is a `SafeText` or a fixed catalogue word. A credential
//! binding converts to its non-secret name and the words "Redacted value": `RedactedValue` has no
//! text to pass on (INV-17, INV-18, A11Y-4).

use crate::generated as g;
use ams_view as v;
use slint::{ModelRc, SharedString, VecModel};

fn s(t: &v::SafeText) -> SharedString {
    t.as_str().into()
}

fn model<T: Clone + 'static>(items: Vec<T>) -> ModelRc<T> {
    ModelRc::new(VecModel::from(items))
}

pub(crate) fn health(h: v::Health) -> g::Health {
    match h {
        v::Health::Ready => g::Health::Ready,
        v::Health::NotConfigured => g::Health::NotConfigured,
        v::Health::Partial => g::Health::Partial,
        v::Health::Unverified => g::Health::Unverified,
        v::Health::Blocked => g::Health::Blocked,
        v::Health::NotDetected => g::Health::NotDetected,
    }
}

pub(crate) fn cell_state(c: v::CoverageState) -> g::CellState {
    match c {
        v::CoverageState::Present => g::CellState::Present,
        v::CoverageState::Missing => g::CellState::Missing,
        v::CoverageState::LinkedAlias => g::CellState::Linked,
        v::CoverageState::Conflict => g::CellState::Conflict,
        v::CoverageState::Incompatible => g::CellState::Incompatible,
        v::CoverageState::IntentionalOverride => g::CellState::Intentional,
    }
}

fn detection_word(d: v::Detection) -> &'static str {
    match d {
        v::Detection::Detected => "Detected",
        v::Detection::NotDetected => "Not detected",
        v::Detection::Ambiguous => "Two config sources found, not resolved",
    }
}

fn severity_word(s: v::Severity) -> &'static str {
    match s {
        v::Severity::Info => "Note",
        v::Severity::Warning => "Warning",
        v::Severity::Blocked => "Blocked",
    }
}

pub(crate) fn diag_row(d: &v::SourceDiagnostic) -> g::DiagRow {
    g::DiagRow {
        source: s(&d.source),
        severity: severity_word(d.severity).into(),
        code: d.code.into(),
        text: s(&d.message),
    }
}

fn diag_model(d: &[v::SourceDiagnostic]) -> ModelRc<g::DiagRow> {
    model(d.iter().map(diag_row).collect())
}

pub(crate) fn layer_row(l: &v::LayerView) -> g::LayerRow {
    g::LayerRow {
        name: s(&l.name),
        path: s(&l.path),
        format: s(&l.format),
        ownership: l.ownership.label().into(),
        scope: l.scope.label().into(),
        writable: l.writable,
        reload: s(&l.reload),
        parse: l.parse.label().into(),
        consumers: s(&l.consumers),
        confidence: l.confidence.label().into(),
        shadowed: l.shadowed,
        diagnostics: diag_model(&l.diagnostics),
        badge: s(&l.badge),
        badge_warn: l.badge_warn,
        deprecated: l.deprecated,
        note: s(&l.note),
        access: s(&l.access),
        plan_warning: s(&l.plan_warning),
    }
}

pub(crate) fn client_row(c: &v::ClientView) -> g::ClientRow {
    g::ClientRow {
        name: s(&c.name),
        harness: s(&c.harness),
        detection: detection_word(c.detection).into(),
        health: health(c.health),
        confidence: c.confidence.label().into(),
        version: s(&c.version_note),
        evidence: s(&c.evidence),
        note: s(&c.note),
        layers: model(c.layers.iter().map(layer_row).collect()),
        client_line: s(&c.client_line),
        version_state: s(&c.version_state),
        deprecated_notice: s(&c.deprecated_notice),
        not_readable: s(&c.not_readable),
    }
}

pub(crate) fn client_rows(view: &v::ClientsView) -> ModelRc<g::ClientRow> {
    model(view.clients.iter().map(client_row).collect())
}

pub(crate) fn diagnostics_of(view: &v::ClientsView) -> ModelRc<g::DiagRow> {
    let mut all: Vec<g::DiagRow> = view.diagnostics.iter().map(diag_row).collect();
    for c in &view.clients {
        for l in &c.layers {
            all.extend(l.diagnostics.iter().map(diag_row));
        }
    }
    model(all)
}

fn kind_word(k: v::NodeKind) -> &'static str {
    match k {
        v::NodeKind::Group => "group",
        v::NodeKind::Logical => "item",
        v::NodeKind::Binding => "binding",
    }
}

fn meta(scope: v::Scope, ownership: v::Ownership, confidence: v::Confidence) -> String {
    format!(
        "{}, owned by {}, adapter confidence {}",
        scope.label(),
        ownership.label(),
        confidence.label()
    )
}

pub(crate) fn inv_node(n: &v::InventoryNode, expanded: bool) -> g::InvNode {
    let is_group = n.kind == v::NodeKind::Group;
    g::InvNode {
        depth: i32::from(n.depth),
        expandable: n.expandable,
        expanded,
        label: s(&n.label),
        kind: kind_word(n.kind).into(),
        status: s(&n.status),
        source: if is_group {
            SharedString::default()
        } else {
            s(&n.source_path)
        },
        meta: if is_group {
            SharedString::default()
        } else {
            meta(n.scope, n.ownership, n.confidence).into()
        },
    }
}

fn kv(k: &str, val: &str, mono: bool) -> g::KvRow {
    g::KvRow {
        k: k.into(),
        v: val.into(),
        mono,
    }
}

/// The detail lines: the four facts every item shows first, then the adapter's own fields.
pub(crate) fn detail_fields(d: &v::ItemDetail) -> ModelRc<g::KvRow> {
    let mut rows = vec![
        kv("Source path", d.source_path.as_str(), true),
        kv("Scope", d.scope.label(), false),
        kv("Owner", d.ownership.label(), false),
        kv("Adapter confidence", d.confidence.label(), false),
    ];
    rows.extend(d.fields.iter().map(|f| g::KvRow {
        k: s(&f.name),
        v: s(&f.value),
        mono: f.mono,
    }));
    model(rows)
}

pub(crate) fn credential_rows(d: &v::ItemDetail) -> ModelRc<g::CredRow> {
    model(
        d.credentials
            .iter()
            .map(|c| {
                let who = c
                    .client
                    .map(|id| format!(" ({})", id.label()))
                    .unwrap_or_default();
                let differs = if c.differs {
                    ", binding differs, values redacted"
                } else {
                    ""
                };
                g::CredRow {
                    name: s(&c.name),
                    note: format!("{}{who}{differs}", c.value.label()).into(),
                }
            })
            .collect(),
    )
}

pub(crate) fn detail_notices(d: &v::ItemDetail) -> ModelRc<SharedString> {
    text_model(&d.notices)
}

pub(crate) fn detail_diagnostics(d: &v::ItemDetail) -> ModelRc<g::DiagRow> {
    diag_model(&d.diagnostics)
}

/// The word of a state, the same word the Slint `StateWords` shows.
fn state_word(c: v::CoverageState) -> &'static str {
    match c {
        v::CoverageState::Present => "Present",
        v::CoverageState::Missing => "Missing",
        v::CoverageState::LinkedAlias => "Linked aliases",
        v::CoverageState::Conflict => "Name collision",
        v::CoverageState::Incompatible => "Incompatible",
        v::CoverageState::IntentionalOverride => "Intentional override",
    }
}

/// Column names of a coverage view: its own headers, or the clients in matrix order.
pub(crate) fn column_names(view: &v::CoverageView) -> Vec<SharedString> {
    if view.columns.is_empty() {
        v::ClientId::ALL.iter().map(|c| c.label().into()).collect()
    } else {
        view.columns.iter().map(|c| s(&c.name)).collect()
    }
}

/// The version state under each column header.
pub(crate) fn column_states(view: &v::CoverageView) -> Vec<SharedString> {
    if view.columns.is_empty() {
        v::ClientId::ALL
            .iter()
            .map(|_| SharedString::default())
            .collect()
    } else {
        view.columns.iter().map(|c| s(&c.version_state)).collect()
    }
}

pub(crate) fn coverage_rows(view: &v::CoverageView) -> ModelRc<g::CoverageRow> {
    let names = column_names(view);
    model(
        view.rows
            .iter()
            .map(|r| {
                let mut summary = r
                    .cells
                    .iter()
                    .zip(names.iter())
                    .map(|(c, n)| format!("{} in {n}", state_word(c.state)))
                    .collect::<Vec<_>>()
                    .join(", ");
                summary.push('.');
                g::CoverageRow {
                    label: s(&r.label),
                    sub: s(&r.sub),
                    credential_differs: r.credential_differs,
                    cells: model(
                        r.cells
                            .iter()
                            .map(|c| g::Cell {
                                state: cell_state(c.state),
                                detail: s(&c.detail),
                                note: s(&c.note),
                                deprecated: c.deprecated,
                            })
                            .collect(),
                    ),
                    summary: summary.into(),
                }
            })
            .collect(),
    )
}

pub(crate) fn folder_rows(view: &v::SettingsView) -> ModelRc<g::FolderRow> {
    model(
        view.custom_folders
            .iter()
            .map(|f| g::FolderRow {
                display: s(&f.display),
                status: s(&f.status),
            })
            .collect(),
    )
}

pub(crate) fn error_info(e: &v::UserFacingError) -> g::ErrorInfo {
    g::ErrorInfo {
        code: e.code.into(),
        title: s(&e.what_failed),
        protection: s(&e.what_was_protected),
        cause: e.cause.as_ref().map(s).unwrap_or_default(),
        next: s(&e.next_action),
    }
}

pub(crate) fn text_model(items: &[v::SafeText]) -> ModelRc<SharedString> {
    model(items.iter().map(s).collect())
}

pub(crate) fn health_text(view: &v::ClientsView) -> String {
    if !view.scanned {
        return "Scan not run yet".into();
    }
    let (ready, warning, none) = view.health_counts();
    format!("{ready} ready, {warning} warning, {none} not detected")
}
