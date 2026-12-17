//! The Inventory, Coverage and detail screens: logical items with their bindings per client and
//! layer, the six-state coverage matrix and the structured, redacted detail of one item.

use ams_adapter_api::model::{Activation, ArtifactNote, ParseState, ScopeKind};
use ams_core::inventory::{
    Item, ItemBody, ItemId, ItemKind, LayerKind, RelationKind, TransportKind, Visibility,
};
use ams_registry::Registry;
use ams_view::{
    ClientId, Confidence, CoverageCell, CoverageColumn, CoverageRowView, CoverageState,
    CoverageView, CredentialBinding, DetailField, Freshness, InventoryNode, InventoryQuery,
    InventoryTree, ItemDetail, ItemKey, NodeKind, RedactedValue, SafeText,
};

use super::clients::{ownership_of, scope_view};
use super::model::{
    Key, Text, adapter_kind, adapter_reads, clients_of, encode_key, view_confidence, view_kind,
};
use super::phase6;
use super::scanned::{Group, Scanned, item_display_path, source_diagnostic};

fn layer_phrase(item: &Item) -> String {
    if item.layer.kind == LayerKind::Custom {
        item.layer.name.clone()
    } else if item.scope == ScopeKind::Managed {
        "managed policy".to_owned()
    } else {
        "user layer".to_owned()
    }
}

fn state_word(s: ParseState) -> &'static str {
    match s {
        ParseState::Valid => "Present",
        ParseState::Empty => "Empty",
        ParseState::Malformed => "Cannot be parsed",
        ParseState::Unreadable => "Cannot be read",
        ParseState::UnsupportedSchema => "Unsupported format",
        ParseState::Ambiguous => "Two config files, not resolved",
        ParseState::NotFound => "Missing reference",
    }
}

fn item_status(item: &Item) -> String {
    let mut s = state_word(item.state).to_owned();
    if item
        .visibility
        .iter()
        .any(|v| matches!(v.visibility, Visibility::Shadowed { .. }))
    {
        s.push_str(", shadowed by a closer layer");
    } else if item
        .visibility
        .iter()
        .any(|v| matches!(v.visibility, Visibility::Contested))
    {
        s.push_str(", contested");
    }
    if item.linked {
        s.push_str(", linked file");
    }
    s
}

/// The small note under a cell and whether its binding sits in a deprecated location. A binding in
/// a deprecated location is always named (the client may copy it over the written file); otherwise
/// a cell with one written binding has no note, and one that holds only read-only bindings names
/// the first place.
fn cell_access(
    registry: &Registry,
    sc: &Scanned,
    mine: &[ItemId],
    client: ClientId,
) -> (String, bool) {
    if !phase6::shows_access(client) {
        return (String::new(), false);
    }
    let facts: Vec<phase6::BindingFacts> = mine
        .iter()
        .filter_map(|id| sc.item(*id))
        .filter_map(|i| phase6::binding_facts(registry, sc, i, client))
        .collect();
    if let Some(d) = facts.iter().find(|f| f.deprecated) {
        return (phase6::cell_note(d), true);
    }
    match facts.first() {
        Some(f) if !facts.iter().any(|f| f.access.writable()) => (phase6::cell_note(f), false),
        _ => (String::new(), false),
    }
}

fn capitalize(s: &str) -> String {
    let mut c = s.chars();
    c.next()
        .map(|f| f.to_uppercase().collect::<String>() + c.as_str())
        .unwrap_or_default()
}

/// State and sentence of one client's cell for a logical item.
pub(crate) fn cell_for(
    t: &Text,
    registry: &Registry,
    sc: &Scanned,
    g: &Group,
    client: ClientId,
) -> CoverageCell {
    let mine = sc.client_items(g, client);
    let (state, detail) = if mine.is_empty() {
        if adapter_reads(
            registry,
            super::model::adapter_of_client(client),
            adapter_kind(g.kind),
        ) {
            (
                CoverageState::Missing,
                format!("Not present in {}.", client.label()),
            )
        } else {
            (
                CoverageState::Incompatible,
                format!("{} has no readable source for this kind.", client.label()),
            )
        }
    } else if sc.has_relation(g, RelationKind::NameCollision, Some(&mine)) {
        (
            CoverageState::Conflict,
            format!(
                "{} has the same name with different content than another client.",
                client.label()
            ),
        )
    } else {
        let names: Vec<String> = mine
            .iter()
            .filter_map(|id| sc.item(*id))
            .filter(|i| !i.name.eq_ignore_ascii_case(&g.label))
            .map(|i| i.name.clone())
            .collect();
        let all_alias = !names.is_empty() && names.len() == mine.len();
        if all_alias {
            (
                CoverageState::LinkedAlias,
                format!("{} names it {}.", client.label(), names.join(", ")),
            )
        } else {
            let differs = sc.has_relation(g, RelationKind::CredentialBindingsDiffer, Some(&mine));
            (
                CoverageState::Present,
                if differs {
                    format!(
                        "Present in {}. Credential bindings differ, values redacted.",
                        client.label()
                    )
                } else {
                    format!("Present in {}.", client.label())
                },
            )
        }
    };
    let (note, deprecated) = cell_access(registry, sc, &mine, client);
    let detail = if note.is_empty() {
        detail
    } else {
        format!("{detail} {}.", capitalize(&note))
    };
    CoverageCell {
        state,
        detail: t.s(&detail),
        note: t.s(&note),
        deprecated,
    }
}

fn status_of_group(
    t: &Text,
    registry: &Registry,
    sc: &Scanned,
    g: &Group,
) -> (String, [CoverageCell; ClientId::COUNT]) {
    let cells = ClientId::ALL.map(|c| cell_for(t, registry, sc, g, c));
    let count = |s: CoverageState| cells.iter().filter(|c| c.state == s).count();
    let status = if count(CoverageState::Conflict) > 0 {
        format!(
            "Same name, different content in {} clients",
            count(CoverageState::Conflict)
        )
    } else if count(CoverageState::LinkedAlias) > 0 {
        "Linked aliases".to_owned()
    } else {
        let n = count(CoverageState::Present);
        format!("Present in {n} client{}", if n == 1 { "" } else { "s" })
    };
    (status, cells)
}

pub(crate) fn tree(
    t: &Text,
    registry: &Registry,
    sc: &Scanned,
    kind: ItemKind,
    q: &InventoryQuery,
) -> InventoryTree {
    let needle = q.text.trim().to_lowercase();
    let mut nodes = Vec::new();
    let mut logical = 0usize;
    let mut bindings = 0usize;
    let mut body = Vec::new();
    for (gi, g) in sc.groups_of(kind).iter().enumerate() {
        let name_hit = needle.is_empty()
            || g.label.to_lowercase().contains(&needle)
            || g.items
                .iter()
                .filter_map(|id| sc.item(*id))
                .any(|i| i.name.to_lowercase().contains(&needle));
        if !name_hit {
            continue;
        }
        // bindings: one per (item, client that reads it)
        let mut rows: Vec<(&Item, ClientId)> = Vec::new();
        for item in g.items.iter().filter_map(|id| sc.item(*id)) {
            for c in clients_of(item) {
                if q.client.is_none_or(|f| f == c) {
                    rows.push((item, c));
                }
            }
        }
        if rows.is_empty() {
            continue;
        }
        rows.sort_by(|a, b| {
            (a.1, std::cmp::Reverse(a.0.layer.rank), a.0.id).cmp(&(
                b.1,
                std::cmp::Reverse(b.0.layer.rank),
                b.0.id,
            ))
        });
        let (status, _) = status_of_group(t, registry, sc, g);
        let first = rows[0].0;
        logical += 1;
        bindings += rows.len();
        body.push(InventoryNode {
            key: encode_key(
                sc.generation,
                Key::Group(kind, u32::try_from(gi).unwrap_or(u32::MAX)),
            ),
            depth: 1,
            kind: NodeKind::Logical,
            label: t.s(&g.label),
            status: t.s(&status),
            expandable: true,
            expanded: true,
            client: None,
            source_path: t.s(&item_display_path(&sc.inv, &sc.custom, first)),
            scope: scope_view(first.scope),
            ownership: ownership_of(first.ownership),
            confidence: view_confidence(first.confidence),
        });
        for (item, client) in rows {
            let facts = phase6::binding_facts(registry, sc, item, client);
            let place = facts
                .as_ref()
                .map_or_else(|| layer_phrase(item), |f| f.place.clone());
            let status = match &facts {
                Some(f) => phase6::binding_status(&item_status(item), f),
                None => item_status(item),
            };
            let alias = if item.name.eq_ignore_ascii_case(&g.label) {
                String::new()
            } else {
                format!(" (named {})", item.name)
            };
            body.push(InventoryNode {
                key: encode_key(sc.generation, Key::Item(item.id.0, Some(client))),
                depth: 2,
                kind: NodeKind::Binding,
                label: t.s(&format!("{}, {place}{alias}", client.label())),
                status: t.s(&status),
                expandable: false,
                expanded: false,
                client: Some(client),
                source_path: t.s(&item_display_path(&sc.inv, &sc.custom, item)),
                scope: scope_view(item.scope),
                ownership: ownership_of(item.ownership),
                confidence: view_confidence(item.confidence),
            });
        }
    }
    let vk = view_kind(kind);
    nodes.push(InventoryNode {
        key: encode_key(sc.generation, Key::Header(kind)),
        depth: 0,
        kind: NodeKind::Group,
        label: t.s(vk.label()),
        status: t.s(&format!("{logical} logical, {bindings} bindings")),
        expandable: true,
        expanded: true,
        client: None,
        source_path: SafeText::from_catalogue(""),
        scope: ams_view::Scope::User,
        ownership: ams_view::Ownership::You,
        confidence: Confidence::Unknown,
    });
    nodes.extend(body);
    if logical == 0 {
        nodes.clear();
    }
    InventoryTree {
        generation: sc.generation,
        freshness: Freshness::Fresh,
        kind: vk,
        nodes,
    }
}

pub(crate) fn coverage(
    t: &Text,
    registry: &Registry,
    sc: &Scanned,
    kind: ItemKind,
) -> CoverageView {
    let rows = sc
        .groups_of(kind)
        .iter()
        .enumerate()
        .map(|(gi, g)| {
            let (_, cells) = status_of_group(t, registry, sc, g);
            let aliases: Vec<String> = g
                .items
                .iter()
                .filter_map(|id| sc.item(*id))
                .map(|i| i.name.clone())
                .filter(|n| !n.eq_ignore_ascii_case(&g.label))
                .collect::<std::collections::BTreeSet<_>>()
                .into_iter()
                .collect();
            let sub = if aliases.is_empty() {
                let n = sc.clients_in(g).len();
                format!("{n} client{}", if n == 1 { "" } else { "s" })
            } else {
                format!("also named {}", aliases.join(", "))
            };
            CoverageRowView {
                key: encode_key(
                    sc.generation,
                    Key::Group(kind, u32::try_from(gi).unwrap_or(u32::MAX)),
                ),
                label: t.s(&g.label),
                sub: t.s(&sub),
                credential_differs: sc.has_relation(
                    g,
                    RelationKind::CredentialBindingsDiffer,
                    None,
                ),
                cells,
            }
        })
        .collect();
    CoverageView {
        generation: sc.generation,
        freshness: Freshness::Fresh,
        kind: view_kind(kind),
        rows,
        columns: ClientId::ALL
            .into_iter()
            .map(|c| CoverageColumn {
                client: c,
                name: t.s(c.label()),
                version_state: t.s(&phase6::column_state(registry, &sc.detections, c)),
            })
            .collect(),
        footnote: t.s(&phase6::footnote()),
    }
}

fn camel_words(name: &str) -> String {
    let mut out = String::new();
    for (i, c) in name.chars().enumerate() {
        if c.is_ascii_uppercase() {
            if i > 0 {
                out.push(' ');
            }
            out.push(c.to_ascii_lowercase());
        } else {
            out.push(c);
        }
    }
    out
}

fn note_words(notes: &[ArtifactNote]) -> String {
    notes
        .iter()
        .map(|n| camel_words(&format!("{n:?}")))
        .collect::<Vec<_>>()
        .join(", ")
}

fn activation_word(a: &Activation) -> String {
    match a {
        Activation::Always => "always".into(),
        Activation::AllFiles => "all files".into(),
        Activation::FileMatch { pattern: Some(p) } => format!("files matching {p}"),
        Activation::FileMatch { pattern: None } => {
            "files matching a pattern that is missing".into()
        }
        Activation::Manual => "manual".into(),
        Activation::Auto { complete: true } => "when the description matches the task".into(),
        Activation::Auto { complete: false } => "when the description matches (incomplete)".into(),
        Activation::Semantic => "by meaning".into(),
        other => camel_words(&format!("{other:?}")),
    }
}

pub(crate) fn field(t: &Text, name: &str, value: &str, mono: bool) -> DetailField {
    DetailField {
        name: t.s(name),
        value: t.s(value),
        mono,
    }
}

fn kind_name(k: ItemKind) -> &'static str {
    match k {
        ItemKind::Mcp => "MCP server",
        ItemKind::Skill => "Skill",
        ItemKind::Instruction => "Instruction",
    }
}

/// The detail of one item (a binding row) or of a logical group (its first item stands for it).
pub(crate) fn detail(
    t: &Text,
    registry: &Registry,
    sc: &Scanned,
    id: ItemId,
    client: Option<ClientId>,
    group_key: Option<(ItemKey, &Group)>,
) -> Option<ItemDetail> {
    let item = sc.item(id)?;
    let group = group_key
        .map(|(_, g)| g)
        .or_else(|| sc.group_of(id).map(|(_, g)| g));
    let clients: Vec<ClientId> = group
        .map(|g| sc.clients_in(g))
        .unwrap_or_else(|| clients_of(item));
    let mut fields = vec![
        field(t, "Kind", kind_name(item.kind), false),
        field(
            t,
            "Found in",
            &clients
                .iter()
                .map(|c| c.label())
                .collect::<Vec<_>>()
                .join(", "),
            false,
        ),
        field(t, "Layer", &layer_phrase(item), false),
        field(t, "State", &item_status(item), false),
    ];
    if !item.entry.is_empty() {
        fields.push(field(t, "Entry", &item.entry, true));
    }
    let mut credentials = Vec::new();
    match &item.body {
        ItemBody::Mcp(m) => {
            fields.push(field(
                t,
                "Transport",
                match m.transport {
                    TransportKind::Remote => "Remote (address)",
                    TransportKind::Local => "Local (command)",
                },
                false,
            ));
            if let Some(e) = &m.endpoint {
                fields.push(field(t, "Endpoint", e.as_str(), true));
            }
            if let Some(c) = &m.command {
                fields.push(field(t, "Command", c.as_str(), true));
            }
            if !m.args.is_empty() {
                let args: Vec<&str> = m.args.iter().map(|a| a.as_str()).collect();
                fields.push(field(t, "Arguments", &args.join(" "), true));
            }
            let enabled = match m.enabled {
                Some(true) => "yes",
                Some(false) => "no",
                None => "not stated",
            };
            let enabled = if clients.contains(&ClientId::ClaudeCode) {
                format!("{enabled}. Claude Code per-project choice: not readable")
            } else {
                enabled.to_owned()
            };
            fields.push(field(t, "Enabled", &enabled, false));
            if let ams_core::inventory::FingerprintView::Computed {
                version,
                quality,
                hash,
            } = &m.fingerprint
            {
                let short: String = hash.chars().take(12).collect();
                fields.push(field(
                    t,
                    "Endpoint fingerprint",
                    &format!(
                        "{} quality, version {version}, {short}",
                        camel_words(&format!("{quality:?}"))
                    ),
                    true,
                ));
            }
            if m.credential_in_url {
                fields.push(field(
                    t,
                    "Credential in the address",
                    "A user name and password in the address were found and removed from this view.",
                    false,
                ));
            }
            if !m.unknown_fields.is_empty() {
                fields.push(field(
                    t,
                    "Other fields",
                    &m.unknown_fields.join(", "),
                    false,
                ));
            }
            let touching = [id];
            let differs = group.is_some_and(|g| {
                sc.has_relation(g, RelationKind::CredentialBindingsDiffer, Some(&touching))
            });
            for c in &m.credential_refs {
                credentials.push(CredentialBinding {
                    name: t.s(&c.name),
                    client: client.or_else(|| {
                        let cs = clients_of(item);
                        (cs.len() == 1).then(|| cs[0])
                    }),
                    value: RedactedValue::hidden(),
                    differs,
                });
            }
        }
        ItemBody::Skill(s) => {
            if let Some(n) = &s.name {
                fields.push(field(t, "Name", n.as_str(), false));
            }
            fields.push(field(t, "Folder", s.dir_name.as_str(), true));
            if let Some(d) = &s.description {
                fields.push(field(t, "Description", d.as_str(), false));
            }
            if !s.unknown_fields.is_empty() {
                fields.push(field(
                    t,
                    "Other fields",
                    &s.unknown_fields.join(", "),
                    false,
                ));
            }
        }
        ItemBody::Instruction(i) => {
            fields.push(field(t, "Title", i.title.as_str(), false));
            fields.push(field(
                t,
                "Activation",
                &activation_word(&i.activation),
                false,
            ));
            if let Some(p) = i.precedence {
                fields.push(field(t, "Precedence", &p.to_string(), false));
            }
            match i.selected {
                Some(true) => fields.push(field(t, "Selected", "yes, this file wins", false)),
                Some(false) => fields.push(field(
                    t,
                    "Selected",
                    "no, another file of the folder wins",
                    false,
                )),
                None => {}
            }
        }
    }
    if !item.notes.is_empty() {
        fields.push(field(t, "Notes", &note_words(&item.notes), false));
    }
    let mut notices: Vec<String> = Vec::new();
    let scope_items: Vec<&Item> = match group {
        Some(g) if group_key.is_some() => g.items.iter().filter_map(|i| sc.item(*i)).collect(),
        _ => vec![item],
    };
    if group_key.is_some()
        && let Some(row) = phase6::binding_access_row(registry, sc, &scope_items)
    {
        fields.push(field(t, "Binding access", &row, false));
    }
    for it in &scope_items {
        for c in clients_of(it)
            .into_iter()
            .filter(|c| client.is_none_or(|x| x == *c))
        {
            let Some(f) = phase6::binding_facts(registry, sc, it, c) else {
                continue;
            };
            if client.is_some() && group_key.is_none() {
                let text = if f.deprecated {
                    "Deprecated, read-only. Never written or moved".to_owned()
                } else if f.access.writable() {
                    "Writable, through plan review".to_owned()
                } else {
                    format!("Read-only ({})", f.place)
                };
                fields.push(field(t, "Binding access", &text, false));
            }
            if f.deprecated {
                notices.push(format!(
                    "{}, {}: this binding comes from a deprecated file. It is shown, never written or moved.",
                    c.label(),
                    f.place
                ));
            }
        }
    }
    notices.dedup();
    let src = sc.inv.sources.get(item.source);
    let diagnostics = sc
        .inv
        .diagnostics
        .iter()
        .filter(|d| {
            src.is_some_and(|s| d.path.as_deref() == Some(s.path.as_str()))
                && (d.entry.is_empty() || d.entry == item.entry)
        })
        .map(|d| source_diagnostic(t, &sc.inv, &sc.custom, d))
        .collect();
    let state = group
        .zip(client.or_else(|| clients.first().copied()))
        .map(|(g, c)| cell_for(t, registry, sc, g, c).state);
    let (key, title) = match group_key {
        Some((k, g)) => (k, g.label.clone()),
        None => (
            encode_key(sc.generation, Key::Item(id.0, client)),
            item.name.clone(),
        ),
    };
    Some(ItemDetail {
        key,
        title: t.s(&title),
        kind: view_kind(item.kind),
        state,
        fields,
        credentials,
        source_path: t.s(&item_display_path(&sc.inv, &sc.custom, item)),
        scope: scope_view(item.scope),
        ownership: ownership_of(item.ownership),
        confidence: view_confidence(item.confidence),
        diagnostics,
        has_raw: item.state != ParseState::NotFound,
        notices: notices.iter().map(|n| t.s(n)).collect(),
    })
}
