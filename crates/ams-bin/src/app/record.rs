//! Maps a finished scan to the rows of the metadata store (AMS-D43). The store holds observations,
//! not content: fingerprints, states, tokenized paths, names and diagnostic codes with positions.
//! Everything that could carry a value (a name with an address in it, a path with a user name) is
//! reduced here before the store validates it again.

use std::collections::BTreeMap;

use ams_adapter_api::capability::Confidence as AdapterConfidence;
use ams_adapter_api::model::{Format, ParseState, ReadState, ScopeKind};
use ams_core::inventory::{
    FingerprintView, Inventory, Item, ItemBody, ItemKind, Source, confidence_rank,
};
use ams_registry::Registry;
use ams_registry::custom::CustomPath;
use ams_registry::detect::{ClientStatus, Detection};
use ams_store::observation as db;
use sha2::{Digest, Sha256};

use super::scanned::display_path;

fn lower_id(s: &str) -> String {
    let mapped: String = s
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '_'
            }
        })
        .collect();
    let mapped = if mapped.starts_with(|c: char| c.is_ascii_lowercase()) {
        mapped
    } else {
        format!("s{mapped}")
    };
    mapped.chars().take(40).collect()
}

fn version_ok(v: &str) -> Option<String> {
    (!v.is_empty()
        && v.len() <= 64
        && v.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '+' | '_' | '-')))
    .then(|| v.to_owned())
}

/// A name for the store: no control characters, no address or `@`, at most 200 bytes.
fn clean_name(s: &str) -> String {
    let mut out: String = s
        .replace("://", "_")
        .chars()
        .map(|c| if c.is_control() || c == '@' { '_' } else { c })
        .collect();
    while out.len() > 200 {
        out.pop();
    }
    if out.is_empty() { "_".to_owned() } else { out }
}

fn clean_token(s: &str) -> String {
    let mut out = s.replace('\\', "/").replace("://", "_");
    out = out
        .chars()
        .map(|c| if c.is_control() { '_' } else { c })
        .collect();
    let out = out.trim_start_matches('/').replace("/../", "/_/");
    let out = if out.starts_with("../") || out == ".." {
        out.replacen("..", "_", 1)
    } else {
        out
    };
    let drive =
        out.len() >= 2 && out.as_bytes()[0].is_ascii_alphabetic() && out.as_bytes()[1] == b':';
    let mut out = if drive { format!("rel_{out}") } else { out };
    while out.len() > 400 {
        out.pop();
    }
    if out.is_empty() {
        "rel:unknown".to_owned()
    } else {
        out
    }
}

fn store_scope(s: ScopeKind) -> db::Scope {
    match s {
        ScopeKind::User => db::Scope::User,
        ScopeKind::Managed => db::Scope::Managed,
        ScopeKind::RuntimeState => db::Scope::RuntimeState,
        ScopeKind::PluginProvided => db::Scope::PluginProvided,
    }
}

fn ownership_code(s: ScopeKind) -> &'static str {
    match s {
        ScopeKind::User => "user",
        ScopeKind::Managed => "managed",
        ScopeKind::RuntimeState => "runtime_state",
        ScopeKind::PluginProvided => "plugin_provided",
    }
}

fn store_format(f: Format) -> db::Format {
    match f {
        Format::Json => db::Format::Json,
        Format::Jsonc => db::Format::Jsonc,
        Format::Toml => db::Format::Toml,
        Format::MarkdownFrontMatter => db::Format::MarkdownFrontMatter,
        Format::Markdown => db::Format::Markdown,
    }
}

fn store_confidence(c: AdapterConfidence) -> db::Confidence {
    match c {
        AdapterConfidence::Verified => db::Confidence::Verified,
        AdapterConfidence::Compatible => db::Confidence::Compatible,
        AdapterConfidence::Unverified => db::Confidence::Unverified,
        AdapterConfidence::Unknown => db::Confidence::Unknown,
    }
}

fn store_read(s: ReadState) -> db::ReadState {
    match s {
        ReadState::Present => db::ReadState::Present,
        ReadState::NotFound => db::ReadState::NotFound,
        ReadState::Unreadable => db::ReadState::Unreadable,
        ReadState::TooLarge => db::ReadState::TooLarge,
    }
}

/// An ambiguous source is stored as valid; its diagnostic `AMS-ADP-016` records the ambiguity.
fn store_parse(s: ParseState) -> db::ParseState {
    match s {
        ParseState::Valid | ParseState::Ambiguous => db::ParseState::Valid,
        ParseState::Empty => db::ParseState::Empty,
        ParseState::Malformed => db::ParseState::Malformed,
        ParseState::Unreadable => db::ParseState::Unreadable,
        ParseState::NotFound => db::ParseState::NotFound,
        ParseState::UnsupportedSchema => db::ParseState::UnsupportedSchema,
    }
}

fn store_kind(k: ItemKind) -> db::ArtefactKind {
    match k {
        ItemKind::Mcp => db::ArtefactKind::McpServer,
        ItemKind::Skill => db::ArtefactKind::Skill,
        ItemKind::Instruction => db::ArtefactKind::Instruction,
    }
}

fn from_hex(h: &str) -> Option<[u8; 32]> {
    if h.len() != 64 {
        return None;
    }
    let mut out = [0u8; 32];
    for (i, b) in out.iter_mut().enumerate() {
        *b = u8::from_str_radix(h.get(i * 2..i * 2 + 2)?, 16).ok()?;
    }
    Some(out)
}

fn item_fingerprint(item: &Item) -> [u8; 32] {
    if let ItemBody::Mcp(m) = &item.body
        && let FingerprintView::Computed { hash, .. } = &m.fingerprint
        && let Some(f) = from_hex(hash)
    {
        return f;
    }
    let mut h = Sha256::new();
    h.update(item.name.as_bytes());
    h.update([0]);
    h.update(item.content_hash.as_deref().unwrap_or("").as_bytes());
    h.finalize().into()
}

fn source_confidence(registry: &Registry, s: &Source) -> AdapterConfidence {
    s.consumers
        .iter()
        .flat_map(|c| {
            registry
                .adapter(&c.adapter)
                .into_iter()
                .flat_map(|e| e.descriptor.rows.iter())
                .filter(move |r| r.source == c.decl && r.surface == c.surface)
        })
        .map(|r| r.read_confidence)
        .min_by_key(|c| confidence_rank(*c))
        .unwrap_or(AdapterConfidence::Unknown)
}

pub(crate) struct RunInfo {
    pub id: db::Id,
    pub state: db::RunState,
    pub reason_code: Option<String>,
    pub started_at: i64,
    pub finished_at: i64,
}

pub(crate) fn scan_record(
    registry: &Registry,
    inv: &Inventory,
    dets: &[Detection],
    custom: &[CustomPath],
    run: RunInfo,
) -> db::ScanRecord {
    let clients = dets
        .iter()
        .map(|d| db::ClientRecord {
            surface_id: lower_id(&d.surface.0),
            version: d.version.as_ref().and_then(|v| version_ok(&v.text)),
            state: if d.status == ClientStatus::NotDetected {
                db::DetectionState::NotFound
            } else {
                db::DetectionState::Detected
            },
        })
        .collect();
    let mut sources = Vec::new();
    for (idx, s) in inv.sources.iter().enumerate() {
        let Some(first) = s.consumers.first() else {
            continue;
        };
        let contract = registry.adapter(&first.adapter).map(|e| {
            format!(
                "{}.{}",
                e.descriptor.contract.major, e.descriptor.contract.minor
            )
        });
        let fingerprint = s.sha256.as_deref().and_then(from_hex);
        let byte_length = fingerprint.and(s.byte_length);
        let mut seen: BTreeMap<(&str, String), u32> = BTreeMap::new();
        let items = inv
            .items
            .iter()
            .filter(|i| i.source == idx)
            .map(|i| {
                let base = clean_name(&i.name);
                let n = seen
                    .entry((store_kind(i.kind).as_str(), base.clone()))
                    .or_default();
                *n += 1;
                let identity = if *n == 1 { base } else { format!("{base}#{n}") };
                db::ItemRecord {
                    kind: store_kind(i.kind),
                    identity,
                    fingerprint: item_fingerprint(i),
                    aliases: Vec::new(),
                }
            })
            .collect();
        let diagnostics = inv
            .diagnostics
            .iter()
            .filter(|d| d.path.as_deref() == Some(s.path.as_str()))
            .map(|d| db::DiagnosticRecord {
                code: d.code.as_str().to_owned(),
                line: d.position.map(|p| p.0),
                column: d.position.map(|p| p.1),
            })
            .collect();
        sources.push(db::SourceRecord {
            key: format!("{}.{idx}", first.decl.0),
            surface_id: lower_id(&first.surface.0),
            path_token: clean_token(&display_path(s, custom)),
            scope: store_scope(s.scope),
            ownership: ownership_code(s.scope).to_owned(),
            format: store_format(s.format),
            confidence: store_confidence(source_confidence(registry, s)),
            read_state: store_read(s.read_state),
            parse_state: store_parse(s.state),
            byte_length,
            fingerprint,
            adapter_version: contract.and_then(|v| version_ok(&v)),
            items,
            diagnostics,
        });
    }
    db::ScanRecord {
        id: run.id,
        state: run.state,
        reason_code: run.reason_code,
        started_at: run.started_at,
        finished_at: run.finished_at,
        clients,
        sources,
    }
}
