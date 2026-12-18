//! The Phase 3 answers of the write service: what the Coverage matrix may offer on each cell, the
//! portable structure of an item apart from its credential overrides with the compatibility class
//! per target, and the reload guidance of an applied operation. Everything is built from the
//! adapter registry (INV-7), the last scan and the detected client versions; nothing is read from a
//! client file again and no credential value is held (INV-18).

use ams_adapter_api::capability::{CapabilityRow, Maturity, Operation as CapOp, Reload};
use ams_adapter_api::compat::EntryShape;
use ams_adapter_api::model::{AdapterId, ArtifactKind, Compat, CredentialForm, ScopeKind};
use ams_core::inventory::{ItemBody, ItemId, ItemKind, McpView, RelationKind, TransportKind};
use ams_core::txports::OperationRecord;
use ams_registry::Registry;
use ams_registry::compat::{MatrixCell, matrix};
use ams_registry::detect::Detection;
use ams_registry::range::{RangeStatus, client_range_status};
use ams_view::{
    CellActionView, ClientCapabilityView, ClientCompatView, ClientId, ClientOverrideView,
    ClientReloadView, CompareView, CompatView, CoverageActionRow, CoverageActionsView,
    CredentialBinding, DetailField, ItemKey, OpId, RedactedValue, ReloadAction, ReloadGuidanceView,
    RowOp, RowWrite,
};

use super::inventory::{cell_for, field};
use super::model::{Key, Text, adapter_of_client, clients_of, encode_key, kind_of_view};
use super::phase6;
use super::scanned::{Group, Scanned};

fn adapter_of(c: ClientId) -> AdapterId {
    AdapterId(adapter_of_client(c).to_owned())
}

/// The detected version text of one surface, `None` when nobody could read it.
pub(crate) fn version_of<'a>(
    detections: &'a [Detection],
    adapter: &AdapterId,
    surface: &ams_adapter_api::model::SurfaceId,
) -> Option<&'a str> {
    detections
        .iter()
        .find(|d| &d.adapter == adapter && &d.surface == surface)
        .and_then(|d| d.version.as_ref())
        .map(|v| v.text.as_str())
}

fn mcp_rows<'r>(
    registry: &'r Registry,
    adapter: &AdapterId,
) -> impl Iterator<Item = &'r CapabilityRow> {
    registry
        .adapter(adapter)
        .into_iter()
        .flat_map(|e| e.descriptor.rows.iter())
        .filter(|r| r.artifact == ArtifactKind::McpServer && r.scope == ScopeKind::User)
}

fn row_ops(row: &CapabilityRow) -> Vec<RowOp> {
    let Some(w) = &row.write else {
        return Vec::new();
    };
    let has = |o: CapOp| w.operations.contains(&o);
    let mut ops = Vec::new();
    if has(CapOp::AddBinding) {
        ops.push(RowOp::Add);
    }
    if has(CapOp::UpdateBinding) {
        ops.push(RowOp::Enable);
    }
    if has(CapOp::DisableBinding) {
        ops.push(RowOp::Disable);
    }
    if has(CapOp::RemoveBinding) {
        ops.push(RowOp::Remove);
    }
    ops
}

/// What one client allows (INV-7). A client is writable when one of its MCP rows is verified, the
/// detected version of that row's surface lies in its verified range, and the row names an
/// explicit operation. A verified row whose client version is outside the range or unknown, and a
/// client no row of which is verified (the Copilot surfaces), is unverified and says why.
pub(crate) fn capability(
    t: &Text,
    registry: &Registry,
    detections: &[Detection],
    client: ClientId,
) -> ClientCapabilityView {
    let adapter = adapter_of(client);
    let rows: Vec<&CapabilityRow> = mcp_rows(registry, &adapter).collect();
    let write_rows: Vec<&CapabilityRow> =
        rows.iter().copied().filter(|r| r.write.is_some()).collect();
    if write_rows.is_empty() {
        let unverified = !rows.is_empty() && rows.iter().all(|r| r.maturity < Maturity::Verified);
        return ClientCapabilityView::closed(
            client,
            if unverified {
                RowWrite::Unverified
            } else {
                RowWrite::ReadOnly
            },
        );
    }
    let mut first_reason: Option<String> = None;
    for row in &write_rows {
        let version = version_of(detections, &adapter, &row.surface);
        match client_range_status(row, version) {
            RangeStatus::Inside => {
                let ops = row_ops(row);
                if ops.is_empty() {
                    continue;
                }
                let siblings: Vec<&str> = registry
                    .adapter(&adapter)
                    .into_iter()
                    .flat_map(|e| e.descriptor.sources.iter())
                    .filter(|s| s.id == row.source)
                    .flat_map(|s| s.consumers.iter())
                    .filter(|c| **c != row.surface)
                    .map(|c| c.0.as_str())
                    .collect();
                let mut view = ClientCapabilityView::writable(client, ops);
                if !siblings.is_empty() {
                    view.reason = Some(t.s(&format!(
                        "{}: only the {} surface is verified. {} read the same file and stay read only.",
                        client.label(),
                        row.surface.0,
                        siblings.join(", ")
                    )));
                }
                return view;
            }
            status => {
                let range = row
                    .write
                    .as_ref()
                    .and_then(|w| w.verified_client_range.as_ref());
                let text = match (status, version, range) {
                    (RangeStatus::Outside, Some(v), Some(r)) => format!(
                        "{}: version {v} is outside the verified range {} to {}, so writing is not offered",
                        client.label(),
                        r.min,
                        r.max
                    ),
                    _ => format!(
                        "{}: the version of {} could not be read, so writing is not offered",
                        client.label(),
                        row.surface.0
                    ),
                };
                first_reason.get_or_insert(text);
            }
        }
    }
    ClientCapabilityView {
        client,
        write: RowWrite::Unverified,
        ops: Vec::new(),
        reason: first_reason.map(|r| t.s(&r)),
    }
}

/// The capability of the five clients, in `ClientId::ALL` order.
pub(crate) fn capabilities(
    t: &Text,
    registry: &Registry,
    detections: &[Detection],
) -> [ClientCapabilityView; ClientId::COUNT] {
    ClientId::ALL.map(|c| capability(t, registry, detections, c))
}

fn mcp_enabled(sc: &Scanned, id: ItemId) -> Option<bool> {
    match &sc.item(id)?.body {
        ItemBody::Mcp(m) => m.enabled,
        _ => None,
    }
}

/// The binding of one group in one client: the item of the closest layer.
fn binding_of(registry: &Registry, sc: &Scanned, g: &Group, client: ClientId) -> Option<ItemId> {
    sc.client_items(g, client)
        .into_iter()
        .filter_map(|id| sc.item(id))
        .filter(|i| i.scope == ScopeKind::User)
        .filter(|i| {
            !phase6::shows_access(client)
                || phase6::binding_facts(registry, sc, i, client)
                    .is_some_and(|f| f.access.writable())
        })
        .min_by_key(|i| (std::cmp::Reverse(i.layer.rank), i.id))
        .map(|i| i.id)
}

/// The sentence for a cell whose bindings are all read-only: which place, and that it is never written.
fn read_only_sentence(
    t: &Text,
    registry: &Registry,
    sc: &Scanned,
    g: &Group,
    client: ClientId,
) -> Option<ams_view::SafeText> {
    if !phase6::shows_access(client) {
        return None;
    }
    let facts: Vec<phase6::BindingFacts> = sc
        .client_items(g, client)
        .into_iter()
        .filter_map(|id| sc.item(id))
        .filter_map(|i| phase6::binding_facts(registry, sc, i, client))
        .collect();
    let first = facts.first()?;
    let text = if first.deprecated {
        format!(
            "{}, {}: this binding is shown and never written or moved",
            client.label(),
            first.place
        )
    } else {
        format!(
            "{}, {}: this binding is read-only and is never written",
            client.label(),
            first.place
        )
    };
    Some(t.s(&text))
}

pub(crate) fn coverage_actions(
    t: &Text,
    registry: &Registry,
    sc: &Scanned,
    kind: ams_view::ArtifactKind,
) -> CoverageActionsView {
    let item_kind = kind_of_view(kind);
    let capabilities = capabilities(t, registry, &sc.detections);
    let rows = sc
        .groups_of(item_kind)
        .iter()
        .enumerate()
        .map(|(gi, g)| {
            let key = encode_key(
                sc.generation,
                Key::Group(item_kind, u32::try_from(gi).unwrap_or(u32::MAX)),
            );
            let cells = ClientId::ALL.map(|client| {
                let state = cell_for(t, registry, sc, g, client).state;
                let found = binding_of(registry, sc, g, client);
                let read_only = match found {
                    Some(_) => None,
                    None => read_only_sentence(t, registry, sc, g, client),
                };
                CellActionView {
                    state,
                    binding: found
                        .map(|id| encode_key(sc.generation, Key::Item(id.0, Some(client)))),
                    enabled: found.and_then(|id| mcp_enabled(sc, id)),
                    read_only,
                }
            });
            CoverageActionRow {
                key,
                label: t.s(&g.label),
                cells,
            }
        })
        .collect();
    CoverageActionsView {
        generation: sc.generation,
        kind,
        capabilities,
        rows,
    }
}

// ------------------------------------------------------------------------------------ compare

fn shapes_of(m: &McpView) -> Vec<EntryShape> {
    let remote = m.transport == TransportKind::Remote;
    let mut v = vec![if remote {
        EntryShape::RemotePlain
    } else {
        EntryShape::LocalPlain
    }];
    if m.enabled == Some(false) {
        v.push(EntryShape::DisabledEntry);
    }
    let has = |f: CredentialForm| m.credential_refs.iter().any(|c| c.form == f);
    if remote && (has(CredentialForm::HeaderTokenRef) || m.credential_in_url) {
        v.push(EntryShape::RemoteWithHeaders);
    }
    if !remote && (has(CredentialForm::EnvName) || has(CredentialForm::EnvValueBinding)) {
        v.push(EntryShape::LocalWithEnv);
    }
    if has(CredentialForm::InputPlaceholder) {
        v.push(EntryShape::InputPlaceholder);
    }
    if !m.unknown_fields.is_empty() {
        v.push(EntryShape::ClientOnlyField);
    }
    v
}

pub(crate) fn compat_view(c: Compat) -> CompatView {
    match c {
        Compat::Exact => CompatView::Exact,
        Compat::Convertible => CompatView::Convertible,
        Compat::Partial => CompatView::Partial,
        Compat::Unsupported => CompatView::Unsupported,
        Compat::Blocked => CompatView::Blocked,
    }
}

pub(crate) const fn severity(c: Compat) -> u8 {
    match c {
        Compat::Exact => 0,
        Compat::Convertible => 1,
        Compat::Partial => 2,
        Compat::Unsupported => 3,
        Compat::Blocked => 4,
    }
}

fn mcp_item(sc: &Scanned, id: ItemId) -> Option<(&ams_core::inventory::Item, &McpView)> {
    let item = sc.item(id)?;
    match &item.body {
        ItemBody::Mcp(m) => Some((item, m)),
        _ => None,
    }
}

pub(crate) fn compare_view(
    t: &Text,
    registry: &Registry,
    sc: &Scanned,
    key: ItemKey,
    decoded: Key,
) -> Option<CompareView> {
    // the group the key stands for, or the group of the binding
    let (g, picked): (&Group, Option<ClientId>) = match decoded {
        Key::Group(kind, n) => (sc.groups_of(kind).get(usize::try_from(n).ok()?)?, None),
        Key::Item(n, client) => (sc.group_of(ItemId(n))?.1, client),
        _ => return None,
    };
    if g.kind != ItemKind::Mcp {
        return None;
    }
    // the source of the comparison: the binding picked, else the first item of the group
    let first = picked
        .and_then(|c| binding_of(registry, sc, g, c))
        .or_else(|| g.items.first().copied())?;
    let (item, m) = mcp_item(sc, first)?;
    let mut portable: Vec<DetailField> = vec![field(
        t,
        "Transport",
        match m.transport {
            TransportKind::Remote => "Remote (address)",
            TransportKind::Local => "Local (command)",
        },
        false,
    )];
    if let Some(e) = &m.endpoint {
        portable.push(field(t, "Endpoint", e.as_str(), true));
    }
    if let Some(c) = &m.command {
        portable.push(field(t, "Command", c.as_str(), true));
    }
    if !m.args.is_empty() {
        let args: Vec<&str> = m.args.iter().map(|a| a.as_str()).collect();
        portable.push(field(t, "Arguments", &args.join(" "), true));
    }
    portable.push(field(
        t,
        "Enabled",
        match m.enabled {
            Some(true) => "yes",
            Some(false) => "no",
            None => "not stated",
        },
        false,
    ));

    // the per-client credential overrides: names only, values hidden
    let mut overrides = Vec::new();
    for client in ClientId::ALL {
        let Some(id) = binding_of(registry, sc, g, client) else {
            continue;
        };
        let Some((_, cm)) = mcp_item(sc, id) else {
            continue;
        };
        if cm.credential_refs.is_empty() {
            continue;
        }
        let touching = [id];
        let differs = sc.has_relation(g, RelationKind::CredentialBindingsDiffer, Some(&touching));
        overrides.push(ClientOverrideView {
            client,
            bindings: cm
                .credential_refs
                .iter()
                .map(|c| CredentialBinding {
                    name: t.s(&c.name),
                    client: Some(client),
                    value: RedactedValue::hidden(),
                    differs,
                })
                .collect(),
        });
    }

    // the compatibility with each target, from the shape matrix of the source client
    let cells: Vec<MatrixCell> = matrix(registry);
    let from: Vec<AdapterId> = {
        let mine = clients_of(item);
        let mut v: Vec<AdapterId> = mine.into_iter().map(adapter_of).collect();
        if v.is_empty() {
            v = item.adapters.clone();
        }
        v
    };
    let shapes = shapes_of(m);
    let compat = ClientId::ALL
        .into_iter()
        .map(|target| {
            let to = adapter_of(target);
            let mut found: Vec<&MatrixCell> = cells
                .iter()
                .filter(|c| c.to == to && from.contains(&c.from) && shapes.contains(&c.shape))
                .collect();
            found.sort_by_key(|c| std::cmp::Reverse(severity(c.class)));
            match found.first() {
                Some(worst) => ClientCompatView {
                    client: target,
                    class: compat_view(worst.class),
                    text: t.s(&worst.text),
                    lossy: found
                        .iter()
                        .filter(|c| matches!(c.class, Compat::Partial | Compat::Unsupported))
                        .map(|c| t.s(&c.text))
                        .collect(),
                },
                None => ClientCompatView {
                    client: target,
                    class: CompatView::Blocked,
                    text: t.s(&format!(
                        "{} has no description of how it spells this entry, so AMS can compare it but not write it.",
                        target.label()
                    )),
                    lossy: Vec::new(),
                },
            }
        })
        .collect();
    Some(CompareView {
        item: key,
        title: t.s(&g.label),
        portable,
        overrides,
        compat,
    })
}

// ------------------------------------------------------------------------------------- reload

fn action_of(r: Reload) -> ReloadAction {
    match r {
        Reload::None | Reload::Automatic => ReloadAction::Nothing,
        Reload::NewSession => ReloadAction::NewSession,
        Reload::ReloadWindow => ReloadAction::ReloadWindow,
        // a client whose behaviour is not known is never told "nothing to do"
        Reload::RestartClient | Reload::Unknown => ReloadAction::RestartClient,
    }
}

fn client_of_adapter(adapter: &AdapterId) -> Option<ClientId> {
    ClientId::ALL
        .into_iter()
        .find(|c| adapter_of_client(*c) == adapter.0)
}

/// The guidance of every client the operation changed, one entry each, in matrix column order.
pub(crate) fn reload_guidance(
    t: &Text,
    registry: &Registry,
    record: &OperationRecord,
) -> ReloadGuidanceView {
    let mut by_client: Vec<(ClientId, Reload)> = Vec::new();
    for p in &record.paths {
        let Some(client) = client_of_adapter(&p.adapter) else {
            continue;
        };
        let Some(entry) = registry.adapter(&p.adapter) else {
            continue;
        };
        let rows = entry
            .descriptor
            .rows
            .iter()
            .filter(|r| r.source == p.source && r.artifact != ArtifactKind::Instruction);
        let reload = rows
            .clone()
            .find(|r| r.write.is_some())
            .or_else(|| rows.clone().next())
            .map_or(Reload::Unknown, |r| r.reload);
        by_client.push((client, reload));
    }
    by_client.sort_by_key(|(c, _)| c.index());
    by_client.dedup_by_key(|(c, _)| *c);
    let clients = by_client
        .into_iter()
        .map(|(client, reload)| {
            let g = ams_core::reload::guidance(reload);
            ClientReloadView {
                client,
                action: action_of(reload),
                text: t.s(&format!("{}: {}", client.label(), g.text)),
            }
        })
        .collect();
    ReloadGuidanceView {
        operation: OpId(record.id.0),
        clients,
    }
}
