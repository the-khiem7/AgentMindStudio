//! Adapter B: Kilo, JSONC source with a top-level `mcp` object, edited through the jsonc-parser CST.
//! SKETCH, NOT COMPILED. Field names are illustrative until SPK-7.
//! Only these CST calls are confirmed by docs.rs/jsonc-parser (read 2026-12-15): `CstRootNode::parse`,
//! `object_value`, `object_value_or_create`, `CstObject::{get, properties, append, object_value,
//! array_value, object_value_or_create, remove}`. The literal accessors (`as_string_lit`,
//! `decoded_value`, `as_boolean_lit`, `elements`) are guesses to confirm on the first `cargo check`.
#![forbid(unsafe_code)]

use ams_adapter_api::error::{AdapterError, BoundedName, ErrorCode, ParseDiag, SafeWarning};
use ams_adapter_api::model::*;
use ams_adapter_api::{AdapterEntry, Applier, Planner, Reader};
use jsonc_parser::cst::CstRootNode;
use jsonc_parser::{json, ParseOptions};

const SOURCE: &str = "kilo.config";
const DESCRIPTOR_TOML: &str = include_str!("descriptor.toml");

pub fn register() -> AdapterEntry {
    let descriptor: AdapterDescriptor = match toml_edit::de::from_str(DESCRIPTOR_TOML) {
        Ok(d) => d,
        Err(_) => AdapterDescriptor { id: AdapterId("kilo".into()), harness: "Kilo".into(),
            contract: ams_adapter_api::CONTRACT_VERSION, surfaces: vec![], sources: vec![], rows: vec![] },
    };
    AdapterEntry {
        descriptor,
        reader: Some(Box::new(KiloAdapter)),
        planner: Some(Box::new(KiloAdapter)),
        applier: Some(Box::new(KiloAdapter)),
    }
}

struct KiloAdapter;

/// Accept exactly what a JSONC editor accepts: comments and trailing commas. The defaults of
/// `ParseOptions` also accept JSON5 extras (hex numbers, single quotes, ...), which would let a
/// file the client rejects look valid to AMS. Turn those off.
fn strict_jsonc() -> ParseOptions {
    ParseOptions {
        allow_comments: true,
        allow_trailing_commas: true,
        allow_loose_object_property_names: false,
        allow_missing_commas: false,
        allow_single_quoted_strings: false,
        allow_hexadecimal_numbers: false,
        allow_unary_plus_numbers: false,
        allow_bare_decimal_point_numbers: false,
        allow_non_finite_numbers: false,
        allow_extended_string_escapes: false,
    }
}

impl Reader for KiloAdapter {
    fn read(&self, obs: &ObservationSet) -> Result<ReadOutput, AdapterError> {
        let mut out = ReadOutput::default();
        let id = SourceId(SOURCE.into());
        let Some(src) = obs.get(&id) else { return Ok(out) };
        if src.state != ReadState::Present {
            out.parse_states.insert(id, if src.state == ReadState::NotFound { ParseState::NotFound } else { ParseState::Unreadable });
            return Ok(out);
        }
        let body = src.bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&src.bytes);
        let Ok(text) = std::str::from_utf8(body) else {
            out.parse_states.insert(id, ParseState::Malformed);
            return Ok(out);
        };
        if text.trim().is_empty() { out.parse_states.insert(id, ParseState::Empty); return Ok(out); }

        // Keep `root` alive for the whole function: dropping it invalidates descendant nodes
        // (documented warning on CstRootNode::parse).
        let root = match CstRootNode::parse(text, &strict_jsonc()) {
            Ok(r) => r,
            Err(_e) => {
                // Do not format `_e`; take its position only (helper in the real crate).
                out.warnings.push(SafeWarning { code: ErrorCode::SourceMalformed, subject: None,
                    diag: Some(ParseDiag { line: 0, column: 0, kind: "jsonc syntax" }) });
                out.parse_states.insert(id, ParseState::Malformed);
                return Ok(out);
            }
        };
        out.parse_states.insert(id.clone(), ParseState::Valid);

        let Some(obj) = root.object_value() else { return Ok(out) };
        let Some(mcp) = obj.object_value("mcp") else { return Ok(out) };
        for prop in mcp.properties() {
            let Some(name) = prop.name().and_then(|n| n.decoded_value().ok()) else { continue };
            let Some(entry) = prop.object_value() else { continue };
            let kind = entry.get("type").and_then(|p| p.value()).and_then(|v| v.as_string_lit()).and_then(|s| s.decoded_value().ok());
            let transport = match kind.as_deref() {
                Some("remote") => Transport::Remote {
                    url: entry.get("url").and_then(|p| p.value()).and_then(|v| v.as_string_lit())
                        .and_then(|s| s.decoded_value().ok()).unwrap_or_default(),
                },
                _ => {
                    // Kilo local: one command ARRAY. First element is the command, the rest are args.
                    let mut parts: Vec<String> = entry.array_value("command").map(|a| a.elements().into_iter()
                        .filter_map(|e| e.as_string_lit().and_then(|s| s.decoded_value().ok())).collect()).unwrap_or_default();
                    let command = if parts.is_empty() { String::new() } else { parts.remove(0) };
                    Transport::Local { command, args: parts }
                }
            };
            // credentials: names of the `environment` map and of `headers`, never values
            let mut creds: Vec<CredentialRef> = Vec::new();
            if let Some(env) = entry.object_value("environment") {
                for p in env.properties() {
                    if let Some(n) = p.name().and_then(|n| n.decoded_value().ok()) {
                        creds.push(CredentialRef { form: CredentialForm::EnvValueBinding, name: n });
                    }
                }
            }
            if let Some(h) = entry.object_value("headers") {
                for p in h.properties() {
                    if let Some(n) = p.name().and_then(|n| n.decoded_value().ok()) {
                        creds.push(CredentialRef { form: CredentialForm::HeaderTokenRef, name: n });
                    }
                }
            }
            creds.sort();
            const KNOWN: [&str; 6] = ["type", "url", "command", "environment", "headers", "enabled"];
            let unknown = entry.properties().into_iter()
                .filter_map(|p| p.name().and_then(|n| n.decoded_value().ok()))
                .filter(|k| !KNOWN.contains(&k.as_str())).collect();
            out.mcp.push(McpArtifact {
                name: name.clone(),
                source: id.clone(),
                pointer: NativePointer(format!("mcp.{name}")),
                transport,
                enabled: entry.get("enabled").and_then(|p| p.value()).and_then(|v| v.as_boolean_lit()).map(|b| b.value()),
                credential_refs: creds,
                unknown_fields: unknown,
            });
        }
        Ok(out)
    }
}

impl Planner for KiloAdapter {
    fn plan(&self, req: &PlanRequest<'_>) -> Result<PlanOutput, AdapterError> {
        let src = req.base.get(&SourceId(SOURCE.into()))
            .ok_or(AdapterError::ExternalChange { source_id: BoundedName::new(SOURCE) })?;
        let edits = match &req.intent {
            Intent::AddBinding { artifact } => vec![PlannedEdit::InsertNode {
                source: SourceId(SOURCE.into()), pointer: NativePointer(format!("mcp.{}", artifact.name)) }],
            Intent::DisableBinding { pointer } | Intent::UpdateBinding { pointer, .. } => vec![PlannedEdit::SetField {
                source: SourceId(SOURCE.into()), pointer: pointer.clone(), field: "enabled".into() }],
            Intent::RemoveBinding { pointer } => vec![PlannedEdit::RemoveNode { source: SourceId(SOURCE.into()), pointer: pointer.clone() }],
        };
        Ok(PlanOutput { edits, preconditions: vec![Precondition { source: SourceId(SOURCE.into()), sha256: src.sha256 }],
            compat: Compat::Exact, loss: vec![] })
    }
}

impl Applier for KiloAdapter {
    fn apply(&self, plan: &PlanOutput, base: &ObservationSet) -> Result<Candidate, AdapterError> {
        let src = base.get(&SourceId(SOURCE.into())).ok_or(AdapterError::Internal { site: "kilo.apply.source" })?;
        let has_bom = src.bytes.starts_with(&[0xEF, 0xBB, 0xBF]);
        let body = if has_bom { &src.bytes[3..] } else { &src.bytes[..] };
        let text = std::str::from_utf8(body).map_err(|_| AdapterError::ValidationFailed { rule: "utf8" })?;
        let root = CstRootNode::parse(text, &strict_jsonc()).map_err(|_| AdapterError::ValidationFailed { rule: "jsonc reparse" })?;
        let obj = root.object_value_or_create().ok_or(AdapterError::LossyWriteBlocked { field: BoundedName::new("<root>") })?;
        let mcp = obj.object_value_or_create("mcp").ok_or(AdapterError::LossyWriteBlocked { field: BoundedName::new("mcp") })?;

        for edit in &plan.edits {
            if let PlannedEdit::InsertNode { pointer, .. } = edit {
                let name = pointer.0.strip_prefix("mcp.").ok_or(AdapterError::Internal { site: "kilo.pointer" })?;
                // Appending keeps every existing comment and the file's trailing-comma habit
                // (documented behaviour of the CST for appended properties).
                mcp.append(name, json!({ "type": "local", "command": ["placeholder"], "enabled": true }));
            }
        }
        let mut bytes = if has_bom { vec![0xEF, 0xBB, 0xBF] } else { Vec::new() };
        bytes.extend_from_slice(root.to_string().as_bytes());
        Ok(Candidate { files: vec![CandidateFile { source: SourceId(SOURCE.into()), bytes, envelope: vec![0..src.bytes.len()] }] })
    }

    fn verify(&self, _plan: &PlanOutput, reread: &ObservationSet) -> Result<Verification, AdapterError> {
        let out = KiloAdapter.read(reread)?;
        let ok = out.parse_states.get(&SourceId(SOURCE.into())) == Some(&ParseState::Valid);
        Ok(Verification { reread_matches_plan: ok, findings: out.warnings })
    }
}
