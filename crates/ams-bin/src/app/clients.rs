//! The Overview and Clients screens: one `ClientView` per surface of the matrix, with its
//! detection, health, confidence and global layers, built from a finished scan.

use std::collections::BTreeSet;

use ams_adapter_api::capability::Reload;
use ams_adapter_api::model::{
    AdapterId, ArtifactKind as AdapterKind, Format, ParseState, ScopeKind,
};
use ams_core::inventory::{Diagnostic, Inventory, Ownership as CoreOwnership, Source, Visibility};
use ams_registry::Registry;
use ams_registry::custom::CustomPath;
use ams_registry::detect::{ClientStatus, Detection, Presence, VersionEvidence};
use ams_view::{
    ClientId, ClientView, ClientsView, Confidence, Detection as ViewDetection, Freshness, Health,
    LayerView, Ownership, ParseState as ViewParse, SafeText, Scope, SourceDiagnostic,
};

use super::model::{Key, Text, adapter_confidence, adapter_of_client, encode_key, view_confidence};
use super::phase6;
use super::scanned::{display_path, source_diagnostic};

/// The known global locations a scan reads, as token templates (FLOW-1).
pub(crate) fn locations(registry: &Registry) -> Vec<String> {
    let set: BTreeSet<String> = registry
        .entries()
        .iter()
        .flat_map(|e| e.descriptor.sources.iter().map(|s| s.template.clone()))
        .collect();
    set.into_iter().collect()
}

pub(crate) fn format_word(f: Format) -> &'static str {
    match f {
        Format::Json => "JSON",
        Format::Jsonc => "JSONC",
        Format::Toml => "TOML",
        Format::MarkdownFrontMatter | Format::Markdown => "Markdown",
    }
}

pub(crate) fn reload_word(r: Reload) -> &'static str {
    match r {
        Reload::None => "no reload needed",
        Reload::Automatic => "automatic",
        Reload::ReloadWindow => "reload the window",
        Reload::RestartClient => "restart the client",
        Reload::NewSession => "new session",
        Reload::Unknown => "not known",
    }
}

fn scope_of(s: ScopeKind) -> Scope {
    match s {
        ScopeKind::Managed => Scope::Managed,
        ScopeKind::User | ScopeKind::RuntimeState | ScopeKind::PluginProvided => Scope::User,
    }
}

/// Core ownership to the view: the client's own state and plugin content belong to the client.
pub(crate) fn ownership_of(o: CoreOwnership) -> Ownership {
    match o {
        CoreOwnership::User => Ownership::You,
        CoreOwnership::Managed => Ownership::Organization,
        CoreOwnership::RuntimeState | CoreOwnership::PluginProvided => Ownership::Client,
    }
}

pub(crate) fn scope_view(s: ScopeKind) -> Scope {
    scope_of(s)
}

pub(crate) fn parse_of(s: &Source) -> ViewParse {
    match s.state {
        ParseState::Valid if s.notes.is_empty() => ViewParse::Valid,
        ParseState::Valid => ViewParse::Warning,
        ParseState::Empty => ViewParse::Valid,
        ParseState::NotFound => ViewParse::NotFound,
        ParseState::Malformed
        | ParseState::Unreadable
        | ParseState::UnsupportedSchema
        | ParseState::Ambiguous => ViewParse::Invalid,
    }
}

fn is_bad(s: ParseState) -> bool {
    matches!(
        s,
        ParseState::Malformed
            | ParseState::Unreadable
            | ParseState::UnsupportedSchema
            | ParseState::Ambiguous
    )
}

fn artifact_word(k: AdapterKind) -> &'static str {
    match k {
        AdapterKind::McpServer => "MCP config",
        AdapterKind::Skill => "Skills",
        AdapterKind::Instruction => "Instructions",
    }
}

/// What a declared source of an adapter holds, from the capability rows.
fn source_artifact(registry: &Registry, adapter: &str, decl: &str) -> Option<AdapterKind> {
    registry
        .adapter(&AdapterId(adapter.to_owned()))?
        .descriptor
        .rows
        .iter()
        .find(|r| r.source.0 == decl)
        .map(|r| r.artifact)
}

fn source_reload(registry: &Registry, adapter: &str, decl: &str) -> Reload {
    registry
        .adapter(&AdapterId(adapter.to_owned()))
        .and_then(|e| e.descriptor.rows.iter().find(|r| r.source.0 == decl))
        .map_or(Reload::Unknown, |r| r.reload)
}

fn presence_word(p: Presence) -> &'static str {
    match p {
        Presence::Present => "found",
        Presence::Absent => "not found",
        Presence::Unknown => "not checked",
    }
}

fn evidence_word(e: VersionEvidence) -> &'static str {
    match e {
        VersionEvidence::FileResource => "file version",
        VersionEvidence::PackageManifest => "package manifest",
        VersionEvidence::ExtensionFolderName => "extension folder name",
    }
}

fn status_rank(s: ClientStatus) -> u8 {
    match s {
        ClientStatus::Ready => 3,
        ClientStatus::DetectedNotConfigured => 2,
        ClientStatus::UserDataOnly => 1,
        ClientStatus::NotDetected => 0,
    }
}

pub(crate) fn is_shadowed(inv: &Inventory, src_idx: usize) -> bool {
    inv.items.iter().any(|i| {
        i.source == src_idx
            && i.visibility
                .iter()
                .any(|v| matches!(v.visibility, Visibility::Shadowed { .. }))
    })
}

pub(crate) fn clients_view(
    t: &Text,
    registry: &Registry,
    inv: &Inventory,
    dets: &[Detection],
    custom: &[CustomPath],
    generation: u64,
    scanned: bool,
) -> ClientsView {
    let clients = ClientId::ALL
        .into_iter()
        .map(|c| client_view(t, registry, inv, dets, custom, generation, c))
        .collect();
    let diagnostics = inv
        .diagnostics
        .iter()
        .filter(|d| !diagnostic_has_source(inv, d))
        .map(|d| source_diagnostic(t, inv, custom, d))
        .collect();
    ClientsView {
        generation,
        freshness: Freshness::Fresh,
        scanned,
        locations: locations(registry).iter().map(|l| t.s(l)).collect(),
        clients,
        diagnostics,
    }
}

fn diagnostic_has_source(inv: &Inventory, d: &Diagnostic) -> bool {
    d.path
        .as_deref()
        .is_some_and(|p| inv.sources.iter().any(|s| s.path == p))
}

fn client_view(
    t: &Text,
    registry: &Registry,
    inv: &Inventory,
    dets: &[Detection],
    custom: &[CustomPath],
    generation: u64,
    id: ClientId,
) -> ClientView {
    let adapter = adapter_of_client(id);
    let mine: Vec<(usize, &Source)> = inv
        .sources
        .iter()
        .enumerate()
        .filter(|(_, s)| s.consumers.iter().any(|c| c.adapter.0 == adapter))
        .collect();
    let own = |s: &Source| s.consumers.iter().all(|c| c.adapter.0 == adapter);
    let ambiguous = mine.iter().any(|(_, s)| s.state == ParseState::Ambiguous);
    let bad = mine.iter().any(|(_, s)| is_bad(s.state));
    let own_present = mine
        .iter()
        .any(|(_, s)| own(s) && s.state != ParseState::NotFound);
    let my_dets: Vec<&Detection> = dets.iter().filter(|d| d.adapter.0 == adapter).collect();
    let best = my_dets
        .iter()
        .map(|d| d.status)
        .max_by_key(|s| status_rank(*s))
        .unwrap_or(ClientStatus::NotDetected);
    let detected = best != ClientStatus::NotDetected || own_present;
    let detection = if ambiguous {
        ViewDetection::Ambiguous
    } else if detected {
        ViewDetection::Detected
    } else {
        ViewDetection::NotDetected
    };
    let proved = phase6::shows_proved(id);
    let confidence = if phase6::shows_access(id) || proved {
        phase6::client_confidence(registry, dets, id)
    } else {
        view_confidence(adapter_confidence(registry, adapter, None))
    };
    let health = if !detected {
        Health::NotDetected
    } else if bad {
        Health::Partial
    } else if !own_present {
        Health::NotConfigured
    } else if confidence != Confidence::Verified {
        Health::Unverified
    } else {
        Health::Ready
    };

    let version = my_dets.iter().find_map(|d| d.version.as_ref());
    let version_note = match version {
        Some(v) => format!("version {} ({})", v.text, evidence_word(v.evidence)),
        None if my_dets.iter().any(|d| d.installed == Presence::Present) => {
            "installed, version not read".to_owned()
        }
        None if detected => "install not located, version not read".to_owned(),
        None => "not found on this PC".to_owned(),
    };
    let mut ev: Vec<String> = my_dets
        .iter()
        .map(|d| {
            format!(
                "{}: install {}, user data {}",
                d.surface.0,
                presence_word(d.installed),
                presence_word(d.user_data)
            )
        })
        .collect();
    ev.dedup();
    let found = mine
        .iter()
        .filter(|(_, s)| s.state != ParseState::NotFound)
        .count();
    let mut note = format!("{found} of {} sources found", mine.len());
    if proved {
        note.push_str("; instructions unverified");
    }
    if ambiguous {
        note.push_str("; two config files exist for one target");
    } else if bad {
        note.push_str("; at least one source could not be read");
    }
    let note = if detected {
        note
    } else {
        "No trace of this client was found. This is not an error.".to_owned()
    };

    if phase6::shows_access(id) {
        let layers = phase6::layers(t, registry, inv, dets, custom, generation, adapter, &mine);
        let facts = phase6::client_facts(registry, dets, id);
        let notice = phase6::deprecated_notice(id, &layers);
        return ClientView {
            id,
            name: t.s(id.label()),
            harness: t.s(&registry
                .adapter(&AdapterId(adapter.to_owned()))
                .map_or_else(|| id.label().to_owned(), |e| e.descriptor.harness.clone())),
            detection,
            health,
            confidence,
            version_note: t.s(&version_note),
            evidence: t.s(&if ev.is_empty() {
                "no detection facts".to_owned()
            } else {
                ev.join("; ")
            }),
            note: t.s(&note),
            layers,
            client_line: t.s(&facts.as_ref().map(|f| f.line.clone()).unwrap_or_default()),
            version_state: t.s(&facts.map(|f| f.state).unwrap_or_default()),
            deprecated_notice: t.s(&notice),
            not_readable: t.s(&phase6::not_readable_note(id)),
        };
    }
    let facts = if proved {
        phase6::client_facts(registry, dets, id)
    } else {
        None
    };
    let mut layers: Vec<LayerView> = mine
        .iter()
        .map(|(idx, s)| layer_view(t, registry, inv, custom, generation, adapter, *idx, s))
        .collect();
    // closest layer first, then the order of the paths
    let mut order: Vec<(u8, String, usize)> = mine
        .iter()
        .enumerate()
        .map(|(i, (_, s))| (255 - s.layer.rank, display_path(s, custom), i))
        .collect();
    order.sort();
    let mut sorted = Vec::with_capacity(layers.len());
    for (_, _, i) in order {
        sorted.push(layers[i].clone());
    }
    layers = sorted;

    ClientView {
        id,
        name: t.s(id.label()),
        harness: t.s(&registry
            .adapter(&AdapterId(adapter.to_owned()))
            .map_or_else(|| id.label().to_owned(), |e| e.descriptor.harness.clone())),
        detection,
        health,
        confidence,
        version_note: t.s(&version_note),
        evidence: t.s(&if ev.is_empty() {
            "no detection facts".to_owned()
        } else {
            ev.join("; ")
        }),
        note: t.s(&note),
        layers,
        client_line: t.s(&facts.as_ref().map(|f| f.line.clone()).unwrap_or_default()),
        version_state: t.s(&facts.map(|f| f.state).unwrap_or_default()),
        deprecated_notice: SafeText::from_catalogue(""),
        not_readable: SafeText::from_catalogue(""),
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
) -> LayerView {
    let mine: Vec<&ams_core::inventory::Consumer> = s
        .consumers
        .iter()
        .filter(|c| c.adapter.0 == adapter)
        .collect();
    let decl = mine.first().map_or("", |c| c.decl.0.as_str());
    let kind = source_artifact(registry, adapter, decl);
    let layer_name = if s.layer.kind == ams_core::inventory::LayerKind::Custom {
        s.layer.name.clone()
    } else if s.scope == ScopeKind::Managed {
        "Managed policy".to_owned()
    } else {
        "User layer".to_owned()
    };
    let name = match kind {
        Some(k) => format!("{layer_name}, {}", artifact_word(k)),
        None => layer_name,
    };
    let surfaces: Vec<&str> = mine.iter().map(|c| c.surface.0.as_str()).collect();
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
        .map(|d| source_diagnostic(t, inv, custom, d))
        .collect();
    diagnostics.dedup();
    let confidence = view_confidence(adapter_confidence(registry, adapter, kind));
    LayerView {
        key: encode_key(
            generation,
            Key::Layer(u32::try_from(idx).unwrap_or(u32::MAX)),
        ),
        name: t.s(&name),
        path: t.s(&display_path(s, custom)),
        format: t.s(&if s.linked {
            format!("{} (linked)", format_word(s.format))
        } else {
            format_word(s.format).to_owned()
        }),
        scope: scope_of(s.scope),
        ownership: ownership_of(s.scope.into()),
        writable: false,
        reload: t.s(reload_word(source_reload(registry, adapter, decl))),
        parse: parse_of(s),
        consumers: t.s(&consumers),
        confidence,
        shadowed: is_shadowed(inv, idx),
        diagnostics,
        badge: SafeText::from_catalogue(""),
        badge_warn: false,
        deprecated: false,
        note: SafeText::from_catalogue(""),
        access: SafeText::from_catalogue(""),
        plan_warning: SafeText::from_catalogue(""),
    }
}
