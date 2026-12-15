//! Adapter A: Codex, TOML source `mcp_servers.<name>` tables, edited through toml_edit.
//! SKETCH, NOT COMPILED. Field names (`command`, `args`, `env`, `url`) are illustrative until SPK-7.
#![forbid(unsafe_code)]

use ams_adapter_api::error::{AdapterError, BoundedName, ErrorCode, ParseDiag, SafeWarning};
use ams_adapter_api::model::*;
use ams_adapter_api::tokens::TokenDef;
use ams_adapter_api::{AdapterEntry, Applier, Planner, Reader};
use toml_edit::{value, Array, DocumentMut, Item, Table};

pub const TOKENS: [TokenDef; 1] =
    [TokenDef { token: "CODEX_HOME", env_var: "CODEX_HOME", default_under: "HOME", default_dir: ".codex" }];

const SOURCE: &str = "codex.config";
const DESCRIPTOR_TOML: &str = include_str!("descriptor.toml");

/// The one exported function. Core never names this crate; the aggregation crate does.
pub fn register() -> AdapterEntry {
    let descriptor: AdapterDescriptor = match toml_edit::de::from_str(DESCRIPTOR_TOML) {
        Ok(d) => d,
        // A broken embedded descriptor is a build defect; a test asserts it parses.
        Err(_) => AdapterDescriptor { id: AdapterId("codex".into()), harness: "Codex".into(),
            contract: ams_adapter_api::CONTRACT_VERSION, surfaces: vec![], sources: vec![], rows: vec![] },
    };
    AdapterEntry {
        descriptor,
        reader: Some(Box::new(CodexAdapter)),
        planner: Some(Box::new(CodexAdapter)),
        applier: Some(Box::new(CodexAdapter)),
    }
}

struct CodexAdapter;

fn diag_of(e: &toml_edit::TomlError) -> ParseDiag {
    // NEVER format `e`: its Display prints a source excerpt. Use the span only.
    // Line/column are recomputed by the caller from the byte offset; here a placeholder 0:0
    // stands for "offset known, position computed by a helper in the real crate".
    let _ = e.span();
    ParseDiag { line: 0, column: 0, kind: "toml syntax" }
}

impl Reader for CodexAdapter {
    fn read(&self, obs: &ObservationSet) -> Result<ReadOutput, AdapterError> {
        let mut out = ReadOutput::default();
        let id = SourceId(SOURCE.into());
        let Some(src) = obs.get(&id) else { return Ok(out) };
        let state = match src.state {
            ReadState::NotFound => ParseState::NotFound,
            ReadState::Unreadable | ReadState::TooLarge => ParseState::Unreadable,
            ReadState::Present => ParseState::Valid,
        };
        if state != ParseState::Valid { out.parse_states.insert(id, state); return Ok(out); }

        let text = match std::str::from_utf8(strip_bom(&src.bytes)) {
            Ok(t) => t,
            Err(_) => { out.parse_states.insert(id, ParseState::Malformed); return Ok(out); }
        };
        if text.trim().is_empty() { out.parse_states.insert(id, ParseState::Empty); return Ok(out); }

        let doc = match text.parse::<DocumentMut>() {
            Ok(d) => d,
            Err(e) => {
                out.warnings.push(SafeWarning { code: ErrorCode::SourceMalformed, subject: None, diag: Some(diag_of(&e)) });
                out.parse_states.insert(id, ParseState::Malformed);
                return Ok(out);
            }
        };
        out.parse_states.insert(id.clone(), ParseState::Valid);

        if let Some(servers) = doc.get("mcp_servers").and_then(Item::as_table_like) {
            for (name, item) in servers.iter() {
                let Some(t) = item.as_table_like() else { continue };
                let transport = if let Some(u) = t.get("url").and_then(Item::as_str) {
                    Transport::Remote { url: u.to_owned() }
                } else {
                    let cmd = t.get("command").and_then(Item::as_str).unwrap_or_default().to_owned();
                    let args = t.get("args").and_then(Item::as_array)
                        .map(|a| a.iter().filter_map(|v| v.as_str().map(str::to_owned)).collect())
                        .unwrap_or_default();
                    Transport::Local { command: cmd, args }
                };
                // credentials: KEY NAMES of the env table only, never values (AMS-D6, INV-17)
                let mut creds: Vec<CredentialRef> = t.get("env").and_then(Item::as_table_like)
                    .map(|e| e.iter().map(|(k, _)| CredentialRef { form: CredentialForm::EnvValueBinding, name: k.to_owned() }).collect())
                    .unwrap_or_default();
                creds.sort();
                const KNOWN: [&str; 5] = ["command", "args", "env", "url", "enabled"];
                let unknown = t.iter().map(|(k, _)| k).filter(|k| !KNOWN.contains(k)).map(str::to_owned).collect();
                out.mcp.push(McpArtifact {
                    name: name.to_owned(),
                    source: id.clone(),
                    pointer: NativePointer(format!("mcp_servers.{name}")),
                    transport,
                    enabled: t.get("enabled").and_then(Item::as_bool),
                    credential_refs: creds,
                    unknown_fields: unknown,
                });
            }
        }
        Ok(out)
    }
}

impl Planner for CodexAdapter {
    fn plan(&self, req: &PlanRequest<'_>) -> Result<PlanOutput, AdapterError> {
        let src = req.base.get(&SourceId(SOURCE.into()))
            .ok_or(AdapterError::ExternalChange { source_id: BoundedName::new(SOURCE) })?;
        let edits = match &req.intent {
            Intent::AddBinding { artifact } => vec![PlannedEdit::InsertNode {
                source: SourceId(SOURCE.into()),
                pointer: NativePointer(format!("mcp_servers.{}", artifact.name)),
            }],
            Intent::DisableBinding { pointer } | Intent::UpdateBinding { pointer, .. } => vec![PlannedEdit::SetField {
                source: SourceId(SOURCE.into()), pointer: pointer.clone(), field: "enabled".into(),
            }],
            Intent::RemoveBinding { pointer } => vec![PlannedEdit::RemoveNode { source: SourceId(SOURCE.into()), pointer: pointer.clone() }],
        };
        Ok(PlanOutput {
            edits,
            preconditions: vec![Precondition { source: SourceId(SOURCE.into()), sha256: src.sha256 }],
            compat: Compat::Exact,
            loss: vec![],
        })
    }
}

impl Applier for CodexAdapter {
    fn apply(&self, plan: &PlanOutput, base: &ObservationSet) -> Result<Candidate, AdapterError> {
        let src = base.get(&SourceId(SOURCE.into())).ok_or(AdapterError::Internal { site: "codex.apply.source" })?;
        let (bom, body) = split_bom(&src.bytes);
        let text = std::str::from_utf8(body).map_err(|_| AdapterError::ValidationFailed { rule: "utf8" })?;
        let mut doc = text.parse::<DocumentMut>().map_err(|_| AdapterError::ValidationFailed { rule: "toml reparse" })?;

        for edit in &plan.edits {
            if let PlannedEdit::InsertNode { pointer, .. } = edit {
                let name = pointer.0.strip_prefix("mcp_servers.").ok_or(AdapterError::Internal { site: "codex.pointer" })?;
                let servers = doc.entry("mcp_servers").or_insert_with(|| Item::Table(Table::new()))
                    .as_table_mut().ok_or(AdapterError::LossyWriteBlocked { field: BoundedName::new("mcp_servers") })?;
                servers.set_implicit(true);
                let mut t = Table::new();
                t["command"] = value("placeholder"); // real values come from the spec carried by the plan
                let mut a = Array::new(); a.push("-y");
                t["args"] = value(a);
                servers.insert(name, Item::Table(t));
            }
            // SetField and RemoveNode follow the same pattern: locate by pointer, edit one key.
        }
        let new_text = doc.to_string();
        // Envelope: the real implementation derives byte ranges from toml_edit spans before the edit.
        let mut bytes = bom.to_vec();
        bytes.extend_from_slice(new_text.as_bytes());
        Ok(Candidate { files: vec![CandidateFile { source: SourceId(SOURCE.into()), bytes, envelope: vec![0..src.bytes.len()] }] })
    }

    fn verify(&self, _plan: &PlanOutput, reread: &ObservationSet) -> Result<Verification, AdapterError> {
        let out = CodexAdapter.read(reread)?;
        let ok = out.parse_states.get(&SourceId(SOURCE.into())) == Some(&ParseState::Valid);
        Ok(Verification { reread_matches_plan: ok, findings: out.warnings })
    }
}

fn strip_bom(b: &[u8]) -> &[u8] { b.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(b) }
fn split_bom(b: &[u8]) -> (&[u8], &[u8]) {
    if b.starts_with(&[0xEF, 0xBB, 0xBF]) { b.split_at(3) } else { b.split_at(0) }
}
