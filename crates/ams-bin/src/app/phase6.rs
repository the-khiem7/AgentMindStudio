//! What the Clients, Inventory and Coverage screens say about Claude Code, Cursor and Cline
//! (AMS-D129): which layer or location is written and which only shown, the version a write row is
//! verified for, a deprecated location, and the state a client keeps outside files.
//!
//! Every statement comes from the adapter descriptors (rows, write tables, declared sources), the
//! detected client versions and the finished scan. Nothing is a stored sample, and no file is read
//! again here. The five earlier clients keep the screens they had: [`shows_access`] is false for
//! them, so none of the lines below is added to their cards, rows or cells.

use ams_adapter_api::capability::{CapabilityRow, Reload};
use ams_adapter_api::model::{
    AdapterId, ArtifactKind as AdapterKind, ParseState, ScopeKind, SourceDecl,
};
use ams_core::inventory::{Inventory, Item, Source};
use ams_registry::Registry;
use ams_registry::custom::CustomPath;
use ams_registry::detect::{Detection, VersionEvidence};
use ams_registry::range::{RangeStatus, client_range_status};
use ams_view::{ClientId, Confidence, LayerView, ParseState as ViewParse, SourceDiagnostic};

use super::clients::{format_word, is_shadowed, ownership_of, parse_of, reload_word, scope_view};
use super::model::{Key, Text, adapter_confidence, encode_key, view_confidence};
use super::scanned::{Scanned, display_path, source_diagnostic};

/// The clients whose screens carry the access lines of AMS-D129.
pub(crate) const fn shows_access(c: ClientId) -> bool {
    matches!(c, ClientId::ClaudeCode | ClientId::Cursor | ClientId::Cline)
}

/// Kilo shows the line of its one proved MCP write row (version and range) on the Clients and
/// Coverage screens, as the three clients above do, but keeps its earlier layer screens: only the
/// client chip and the column header read the proved row. Its instruction rows stay unverified
/// (AMS-D27) and are said on a line of their own.
pub(crate) const fn shows_proved(c: ClientId) -> bool {
    matches!(c, ClientId::Kilo)
}

/// What the state of the client outside its files hides from AMS (AMS-D119).
pub(crate) const fn not_readable(c: ClientId) -> &'static [&'static str] {
    match c {
        ClientId::ClaudeCode => &[
            "the per-project on and off choice of a server",
            "the on and off switch of each rule and skill",
        ],
        ClientId::Cursor => &[
            "the User Rules of the editor",
            "the Sync Skills for Cloud Agents setting",
            "the on and off switch of each rule and skill",
        ],
        ClientId::Cline => &["the on and off switch of each rule and skill"],
        _ => &[],
    }
}

/// Whether AMS may write a location through one declaration, from the row, the detected version
/// and the declaration itself.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Access {
    /// A verified write row, and the detected version lies inside its range.
    Writable { version: String },
    /// A verified write row exists, but the version is outside its range or was not read.
    Blocked { version: Option<String> },
    /// No write row names this declaration, or it is deprecated.
    ReadOnly,
}

impl Access {
    pub(crate) fn writable(&self) -> bool {
        matches!(self, Access::Writable { .. })
    }
}

fn adapter_id(adapter: &str) -> AdapterId {
    AdapterId(adapter.to_owned())
}

/// The declaration of one source of an adapter.
pub(crate) fn decl_of<'r>(
    registry: &'r Registry,
    adapter: &str,
    decl: &str,
) -> Option<&'r SourceDecl> {
    registry
        .adapter(&adapter_id(adapter))?
        .descriptor
        .sources
        .iter()
        .find(|s| s.id.0 == decl)
}

fn version_of<'a>(
    dets: &'a [Detection],
    adapter: &str,
    row: &CapabilityRow,
) -> Option<&'a ams_registry::detect::Version> {
    dets.iter()
        .find(|d| d.adapter.0 == adapter && d.surface == row.surface)
        .and_then(|d| d.version.as_ref())
}

/// The write rows that name a declaration.
fn write_rows<'r>(
    registry: &'r Registry,
    adapter: &str,
    decl: &SourceDecl,
) -> Vec<&'r CapabilityRow> {
    registry
        .adapter(&adapter_id(adapter))
        .into_iter()
        .flat_map(|e| e.descriptor.rows.iter())
        .filter(|r| r.source == decl.id && r.write.is_some())
        .collect()
}

/// Access through one declaration (INV-7): a deprecated location and a declaration without a write
/// row are read-only; a write row is open only for a detected version inside its verified range.
pub(crate) fn access_of(
    registry: &Registry,
    dets: &[Detection],
    adapter: &str,
    decl: &SourceDecl,
) -> Access {
    if decl.deprecated {
        return Access::ReadOnly;
    }
    let rows = write_rows(registry, adapter, decl);
    if rows.is_empty() {
        return Access::ReadOnly;
    }
    let mut seen: Option<String> = None;
    for row in rows {
        let version = version_of(dets, adapter, row).map(|v| v.text.clone());
        match client_range_status(row, version.as_deref()) {
            RangeStatus::Inside => {
                return Access::Writable {
                    version: version.unwrap_or_default(),
                };
            }
            _ => seen = seen.or(version),
        }
    }
    Access::Blocked { version: seen }
}

/// The declaration an item came from. One file can carry several declarations, such as the user
/// and the local scope of `.claude.json`: an item of a file source that has an entry (the project
/// key of the local scope) comes from the declaration whose `inside` names a per-key part, and any
/// other item from one that does not. Among those, the one whose scope matches the item wins.
pub(crate) fn decl_of_item<'r>(
    registry: &'r Registry,
    inv: &Inventory,
    item: &Item,
    adapter: &str,
) -> Option<&'r SourceDecl> {
    let src = inv.sources.get(item.source)?;
    let ids: Vec<&str> = src
        .consumers
        .iter()
        .filter(|c| c.adapter.0 == adapter)
        .map(|c| c.decl.0.as_str())
        .collect();
    let decls: Vec<&SourceDecl> = ids
        .iter()
        .filter_map(|id| decl_of(registry, adapter, id))
        .collect();
    let keyed = |d: &SourceDecl| d.inside.as_deref().is_some_and(|i| i.contains('<'));
    let per_entry =
        src.shape == ams_adapter_api::model::SourceShape::File && !item.entry.is_empty();
    let fitting: Vec<&SourceDecl> = decls
        .iter()
        .copied()
        .filter(|d| keyed(d) == per_entry)
        .filter(|d| !(d.scope == ScopeKind::RuntimeState && d.inside.is_none()))
        .collect();
    fitting
        .iter()
        .copied()
        .find(|d| d.scope == item.scope)
        .or_else(|| fitting.first().copied())
        .or_else(|| decls.first().copied())
}

/// What one binding of a client is, for the Inventory and Coverage screens.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct BindingFacts {
    /// `user layer`, `local layer`, `project layer`, `older location`.
    pub place: String,
    pub access: Access,
    pub deprecated: bool,
}

/// Name of the place in a sentence: the declared label without what follows a colon.
fn place_of(decl: &SourceDecl, item: &Item) -> String {
    match &decl.label {
        Some(l) => l.split(':').next().unwrap_or(l).trim().to_lowercase(),
        None if item.scope == ScopeKind::Managed => "managed policy".to_owned(),
        None => "user layer".to_owned(),
    }
}

/// The facts of the binding `item` has in `client`; `None` for a client that shows no access lines.
pub(crate) fn binding_facts(
    registry: &Registry,
    sc: &Scanned,
    item: &Item,
    client: ClientId,
) -> Option<BindingFacts> {
    if shows_access(client) {
        binding_facts_any(registry, sc, item, client)
    } else {
        None
    }
}

/// [`binding_facts`] for any client, for the count of written bindings of a logical item.
fn binding_facts_any(
    registry: &Registry,
    sc: &Scanned,
    item: &Item,
    client: ClientId,
) -> Option<BindingFacts> {
    let adapter = super::model::adapter_of_client(client);
    let decl = decl_of_item(registry, &sc.inv, item, adapter)?;
    let mut access = access_of(registry, &sc.detections, adapter, decl);
    if item.read_only || item.linked {
        access = Access::ReadOnly;
    }
    Some(BindingFacts {
        place: place_of(decl, item),
        access,
        deprecated: decl.deprecated,
    })
}

/// The `Present, read-only` style tail of a binding row.
pub(crate) fn binding_status(base: &str, facts: &BindingFacts) -> String {
    if facts.deprecated {
        "Deprecated, read-only".to_owned()
    } else if facts.access.writable() {
        base.to_owned()
    } else {
        format!("{base}, read-only")
    }
}

// ---------------------------------------------------------------------------------- Clients

/// The primary write row of an adapter's MCP file: the first row that has a write table.
fn primary_row<'r>(registry: &'r Registry, adapter: &str) -> Option<&'r CapabilityRow> {
    registry
        .adapter(&adapter_id(adapter))?
        .descriptor
        .rows
        .iter()
        .find(|r| r.artifact == AdapterKind::McpServer && r.write.is_some())
}

/// Facts of one client: the line naming the verified surface and its version, the version state,
/// and whether the write row is open. `None` for a client without a write row.
pub(crate) struct ClientFacts {
    pub line: String,
    pub state: String,
    pub access: Access,
}

pub(crate) fn client_facts(
    registry: &Registry,
    dets: &[Detection],
    client: ClientId,
) -> Option<ClientFacts> {
    let adapter = super::model::adapter_of_client(client);
    let row = primary_row(registry, adapter)?;
    let range = row.write.as_ref()?.verified_client_range.as_ref()?;
    let det = dets
        .iter()
        .find(|d| d.adapter.0 == adapter && d.surface == row.surface);
    let version = det.and_then(|d| d.version.as_ref());
    let status = client_range_status(row, version.map(|v| v.text.as_str()));
    let what = match version.map(|v| v.evidence) {
        Some(VersionEvidence::ExtensionFolderName) => "VS Code extension",
        Some(VersionEvidence::PackageManifest) => "application",
        Some(VersionEvidence::FileResource) => "program",
        None => "",
    };
    let verified_for = if range.min == range.max {
        range.min.clone()
    } else {
        format!("{} to {}", range.min, range.max)
    };
    let line = match version {
        Some(v) => format!("{}, {what} {}", client.label(), v.text),
        None => format!("{}, version not read", client.label()),
    };
    let (state, access) = match status {
        RangeStatus::Inside => (
            format!("Verified for {verified_for}"),
            Access::Writable {
                version: version.map(|v| v.text.clone()).unwrap_or_default(),
            },
        ),
        RangeStatus::Outside => (
            format!(
                "Version {} is not verified (verified for {verified_for}). Writes blocked",
                version.map(|v| v.text.as_str()).unwrap_or_default()
            ),
            Access::Blocked {
                version: version.map(|v| v.text.clone()),
            },
        ),
        _ => (
            format!("Version unverified (verified for {verified_for}). Writes blocked"),
            Access::Blocked { version: None },
        ),
    };
    Some(ClientFacts {
        line,
        state,
        access,
    })
}

/// The confidence a client shows: verified when the verified surface is detected at a version
/// inside its range; the lowest row confidence otherwise.
pub(crate) fn client_confidence(
    registry: &Registry,
    dets: &[Detection],
    client: ClientId,
) -> Confidence {
    let adapter = super::model::adapter_of_client(client);
    match client_facts(registry, dets, client) {
        Some(f) if f.access.writable() => Confidence::Verified,
        _ => view_confidence(adapter_confidence(registry, adapter, None)),
    }
}

/// Order of the layers of a client, nearest first: a managed policy, the deprecated locations,
/// the local layer, the other read-only files, then the one that is written.
fn layer_class(decl: &SourceDecl, access: &Access) -> u8 {
    if decl.scope == ScopeKind::Managed {
        0
    } else if decl.deprecated {
        1
    } else if decl.scope == ScopeKind::RuntimeState {
        2
    } else if matches!(access, Access::ReadOnly) {
        3
    } else {
        4
    }
}

fn kind_order(k: Option<AdapterKind>) -> u8 {
    match k {
        Some(AdapterKind::McpServer) | None => 0,
        Some(AdapterKind::Skill) => 1,
        Some(AdapterKind::Instruction) => 2,
    }
}

fn file_name(path: &str) -> &str {
    path.rsplit(['/', '\\']).next().unwrap_or(path)
}

/// One card per declaration that reads a source: the declarations that share a file (the user and
/// the local scope of one file) are separate layers, and a state declaration that reads the same
/// text as the user declaration is folded into it.
#[allow(clippy::too_many_arguments)]
pub(crate) fn layers(
    t: &Text,
    registry: &Registry,
    inv: &Inventory,
    dets: &[Detection],
    custom: &[CustomPath],
    generation: u64,
    adapter: &str,
    mine: &[(usize, &Source)],
) -> Vec<LayerView> {
    struct Row {
        class: u8,
        kind: u8,
        path: String,
        view: LayerView,
    }
    let mut rows: Vec<Row> = Vec::new();
    for (idx, s) in mine {
        let mut seen: Vec<&str> = Vec::new();
        for c in s.consumers.iter().filter(|c| c.adapter.0 == adapter) {
            if seen.contains(&c.decl.0.as_str()) {
                continue;
            }
            seen.push(c.decl.0.as_str());
            let Some(decl) = decl_of(registry, adapter, &c.decl.0) else {
                continue;
            };
            if decl.scope == ScopeKind::RuntimeState && decl.inside.is_none() {
                continue;
            }
            let access = access_of(registry, dets, adapter, decl);
            let kind = kind_of_decl(registry, adapter, decl);
            // the stack shows the MCP layers, as the screen is drawn; skill and instruction sources
            // are listed on Inventory and counted in the client note
            if kind != Some(AdapterKind::McpServer) || !shown(registry, inv, adapter, s, decl, kind)
            {
                continue;
            }
            let view = layer_view(
                t,
                registry,
                inv,
                custom,
                generation,
                adapter,
                *idx,
                s,
                decl,
                &access,
                kind,
                seen.len() - 1,
            );
            rows.push(Row {
                class: layer_class(decl, &access),
                kind: kind_order(kind),
                path: view.path.as_str().to_owned(),
                view,
            });
        }
    }
    rows.sort_by(|a, b| (a.kind, a.class, &a.path).cmp(&(b.kind, b.class, &b.path)));
    rows.into_iter().map(|r| r.view).collect()
}

/// What a declaration holds: the artifact of its row, or, for a declaration no row names (a
/// project file, an older location, a second skill root), what its shape and format say.
pub(crate) fn kind_of_decl(
    registry: &Registry,
    adapter: &str,
    decl: &SourceDecl,
) -> Option<AdapterKind> {
    if let Some(k) = registry
        .adapter(&adapter_id(adapter))
        .and_then(|e| e.descriptor.rows.iter().find(|r| r.source == decl.id))
        .map(|r| r.artifact)
    {
        return Some(k);
    }
    use ams_adapter_api::model::{Format, SourceShape};
    Some(match (decl.shape, decl.format) {
        (SourceShape::SkillRoot, _) => AdapterKind::Skill,
        (_, Format::Json | Format::Jsonc | Format::Toml) => AdapterKind::McpServer,
        // a folder of single-file skills (`commands/<name>.md`) is read as skills
        (SourceShape::MarkdownDir, Format::MarkdownFrontMatter)
            if decl.id.0.ends_with(".commands") =>
        {
            AdapterKind::Skill
        }
        _ => AdapterKind::Instruction,
    })
}

/// Whether a declaration gets its own card. A source that was found always does. One that was not
/// found does only when it is an MCP place the screen names: a managed policy, an older location,
/// a labelled layer, or the file that is written when no other declaration of the same text was
/// found (the `$CLAUDE_CONFIG_DIR` form of a file is shown only when it is the one in use).
fn shown(
    registry: &Registry,
    inv: &Inventory,
    adapter: &str,
    s: &Source,
    decl: &SourceDecl,
    kind: Option<AdapterKind>,
) -> bool {
    if s.state != ParseState::NotFound {
        return true;
    }
    if kind != Some(AdapterKind::McpServer) {
        return false;
    }
    if decl.scope == ScopeKind::Managed || decl.deprecated || decl.label.is_some() {
        return true;
    }
    // an alternative spelling of a found declaration (same scope, same text) is not listed
    let twin_found = inv.sources.iter().any(|o| {
        o.state != ParseState::NotFound
            && o.consumers.iter().any(|c| {
                c.adapter.0 == adapter
                    && c.decl != decl.id
                    && decl_of(registry, adapter, &c.decl.0).is_some_and(|d| {
                        d.scope == decl.scope
                            && d.inside == decl.inside
                            && !d.deprecated
                            && kind_of_decl(registry, adapter, d) == Some(AdapterKind::McpServer)
                    })
            })
    });
    !twin_found
}

/// Confidence of one layer: verified when its write row is open at the detected version, else the
/// lowest read confidence of the rows that name the declaration, else that of the adapter.
fn decl_confidence(
    registry: &Registry,
    adapter: &str,
    decl: &SourceDecl,
    access: &Access,
    kind: Option<AdapterKind>,
) -> Confidence {
    if access.writable() {
        return Confidence::Verified;
    }
    registry
        .adapter(&adapter_id(adapter))
        .into_iter()
        .flat_map(|e| e.descriptor.rows.iter())
        .filter(|r| r.source == decl.id)
        .map(|r| r.read_confidence)
        .min_by_key(|c| ams_core::inventory::confidence_rank(*c))
        .map_or_else(
            || view_confidence(adapter_confidence(registry, adapter, kind)),
            view_confidence,
        )
}

fn artifact_suffix(k: Option<AdapterKind>) -> &'static str {
    match k {
        Some(AdapterKind::Skill) => ", Skills",
        Some(AdapterKind::Instruction) => ", Instructions",
        _ => "",
    }
}

#[allow(clippy::too_many_arguments)]
fn layer_view(
    t: &Text,
    registry: &Registry,
    inv: &Inventory,
    custom: &[CustomPath],
    generation: u64,
    adapter: &str,
    idx: usize,
    s: &Source,
    decl: &SourceDecl,
    access: &Access,
    kind: Option<AdapterKind>,
    ordinal: usize,
) -> LayerView {
    let base = match &decl.label {
        Some(l) => l.clone(),
        None if decl.scope == ScopeKind::Managed => "Managed policy".to_owned(),
        None => "User layer".to_owned(),
    };
    let name = if decl.label.is_some() || decl.scope == ScopeKind::Managed {
        base
    } else {
        format!("{base}{}", artifact_suffix(kind))
    };
    let shown = display_path(s, custom);
    let path = match &decl.inside {
        Some(inside) => format!("{shown} \u{203a} {inside}"),
        None => shown.clone(),
    };
    let surfaces: Vec<&str> = {
        let mut v: Vec<&str> = s
            .consumers
            .iter()
            .filter(|c| c.adapter.0 == adapter && c.decl == decl.id)
            .map(|c| c.surface.0.as_str())
            .collect();
        v.dedup();
        v
    };
    let shared = s.consumers.iter().any(|c| c.adapter.0 != adapter);
    let consumers = format!(
        "{}{}",
        surfaces.join(", "),
        if shared {
            " (shared source, parsed once)"
        } else {
            ""
        }
    );
    let mut diagnostics: Vec<SourceDiagnostic> = inv
        .diagnostics
        .iter()
        .filter(|d| d.path.as_deref() == Some(s.path.as_str()))
        .filter(|d| d.adapter.as_ref().is_none_or(|a| a.0 == adapter))
        .filter(|d| d.decl.as_ref().is_none_or(|x| *x == decl.id))
        .map(|d| source_diagnostic(t, inv, custom, d))
        .collect();
    diagnostics.dedup();
    let mcp = matches!(kind, Some(AdapterKind::McpServer));
    let (badge, badge_warn) = match access {
        Access::Writable { version } => (format!("Verified {version}"), false),
        Access::Blocked { .. } => ("Version unverified. Writes blocked".to_owned(), true),
        Access::ReadOnly => (String::new(), false),
    };
    let missing = s.state == ParseState::NotFound;
    let note = if decl.deprecated && !missing {
        "Read only. Never written, never moved."
    } else if missing && mcp {
        "Not present."
    } else if !mcp {
        ""
    } else if matches!(access, Access::Writable { .. }) && decl.inside.is_some() {
        "Only this text is edited."
    } else if matches!(access, Access::Blocked { .. }) {
        "Read only until the version is verified."
    } else if decl.scope == ScopeKind::RuntimeState {
        "Read only. Written by the client."
    } else if decl.scope == ScopeKind::Managed {
        "Read only. Set by the organization."
    } else if matches!(access, Access::ReadOnly) && mcp {
        "Read only."
    } else {
        ""
    };
    let writable_text = match (access, decl.inside.is_some()) {
        (Access::Writable { .. }, true) => "Yes, through plan review (file hash checked)",
        (Access::Writable { .. }, false) => "Yes, through plan review",
        (Access::Blocked { .. }, _) => "No. The version is not verified, so writes are blocked",
        (Access::ReadOnly, _) if decl.deprecated => "No. Deprecated location, never written",
        (Access::ReadOnly, _) => "No. Read only",
    };
    let access_text = if mcp { writable_text } else { "" };
    let format_text = match (access.writable(), &decl.inside) {
        (true, Some(inside)) => format!(
            "{}, only the {inside} text is edited",
            format_word(s.format)
        ),
        _ => format_word(s.format).to_owned(),
    };
    let plan_warning = match (&decl.inside, access.writable()) {
        (Some(inside), true) => format!(
            "{} also holds the client's own account and app state. A write changes only the {inside} text, and it is refused if the file changed since the plan.",
            file_name(&shown)
        ),
        _ => String::new(),
    };
    LayerView {
        key: encode_key(
            generation,
            Key::Layer(u32::try_from(idx * 8 + ordinal.min(7)).unwrap_or(u32::MAX)),
        ),
        name: t.s(&name),
        path: t.s(&path),
        format: t.s(&if s.linked {
            format!("{format_text} (linked)")
        } else {
            format_text
        }),
        scope: scope_view(decl.scope),
        ownership: ownership_of(decl.scope.into()),
        writable: access.writable(),
        reload: t.s(reload_word(
            registry
                .adapter(&adapter_id(adapter))
                .and_then(|e| e.descriptor.rows.iter().find(|r| r.source == decl.id))
                .map_or(Reload::Unknown, |r| r.reload),
        )),
        parse: parse_of(s),
        consumers: t.s(&consumers),
        confidence: decl_confidence(registry, adapter, decl, access, kind),
        shadowed: is_shadowed(inv, idx),
        diagnostics,
        badge: t.s(&badge),
        badge_warn,
        deprecated: decl.deprecated,
        note: t.s(note),
        access: t.s(access_text),
        plan_warning: t.s(&plan_warning),
    }
}

/// The block that names deprecated locations in use. Empty when no deprecated file exists.
pub(crate) fn deprecated_notice(client: ClientId, layers: &[LayerView]) -> String {
    let found = layers
        .iter()
        .filter(|l| l.deprecated && l.parse != ViewParse::NotFound)
        .count();
    if found == 0 {
        return String::new();
    }
    format!(
        "{} still reads {} older settings {} and copies {} into the current file when it starts. AMS shows {} as read-only sources and does not move {}. The client may overwrite this file.",
        client.label(),
        if found == 1 { "an" } else { "two" },
        if found == 1 { "file" } else { "files" },
        if found == 1 { "it" } else { "them" },
        if found == 1 { "it" } else { "them" },
        if found == 1 { "it" } else { "them" },
    )
}

/// The state the client keeps outside files, as one sentence. Empty for a client that has none.
pub(crate) fn not_readable_note(client: ClientId) -> String {
    let items = not_readable(client);
    if items.is_empty() {
        return String::new();
    }
    format!(
        "Not readable (kept by the client outside files): {}.",
        items.join("; ")
    )
}

// ---------------------------------------------------------------------------------- Coverage

/// The version state under a Coverage column header.
pub(crate) fn column_state(registry: &Registry, dets: &[Detection], client: ClientId) -> String {
    let adapter = super::model::adapter_of_client(client);
    if shows_access(client) || shows_proved(client) {
        return match client_facts(registry, dets, client) {
            Some(f) => match f.access {
                Access::Writable { version } => format!("verified {version}"),
                _ => "unverified".to_owned(),
            },
            None => "unverified".to_owned(),
        };
    }
    match view_confidence(adapter_confidence(registry, adapter, None)) {
        Confidence::Verified => "verified".to_owned(),
        _ => "unverified".to_owned(),
    }
}

/// The footnote under the matrix: what a read-only note means and what is not readable.
pub(crate) fn footnote() -> String {
    let mut s = String::from(
        "Read-only and not readable. A read-only note under a cell means the layer or location is shown and never written.",
    );
    let parts: Vec<String> = ClientId::ALL
        .into_iter()
        .filter(|c| shows_access(*c))
        .map(|c| format!("{}: {}", c.label(), not_readable(c).join(", ")))
        .collect();
    s.push_str(" Not readable (kept by the client outside files): ");
    s.push_str(&parts.join("; "));
    s.push('.');
    s
}

/// The note under a Coverage cell for a binding the client reads from a read-only place.
pub(crate) fn cell_note(facts: &BindingFacts) -> String {
    if facts.deprecated {
        "older location, read-only".to_owned()
    } else if !facts.access.writable() && facts.place != "user layer" {
        format!("{}, read-only", facts.place)
    } else if !facts.access.writable() {
        "read-only".to_owned()
    } else {
        String::new()
    }
}

/// The text of the `Binding access` row of a logical item: how many bindings are written, and
/// which are read-only.
pub(crate) fn binding_access_row(
    registry: &Registry,
    sc: &Scanned,
    items: &[&Item],
) -> Option<String> {
    let mut writable = 0usize;
    let mut read_only: Vec<String> = Vec::new();
    let mut any_new = false;
    for item in items {
        for client in super::model::clients_of(item) {
            any_new |= shows_access(client);
            if let Some(f) = binding_facts_any(registry, sc, item, client) {
                if f.access.writable() {
                    writable += 1;
                } else {
                    read_only.push(format!("{} {}", client.label(), f.place));
                }
            }
        }
    }
    if !any_new {
        return None;
    }
    read_only.sort();
    read_only.dedup();
    let mut text = format!(
        "Writable in {writable} binding{}.",
        if writable == 1 { "" } else { "s" }
    );
    if !read_only.is_empty() {
        text.push_str(&format!(
            " Read-only in {}: {}",
            read_only.len(),
            read_only.join(", ")
        ));
    }
    Some(text)
}
