//! Codex adapter: the TOML source `$CODEX_HOME/config.toml` (`mcp_servers.<name>` tables, edited
//! through toml_edit), the shared user skill root and the global `AGENTS.md` files. One config
//! file feeds the desktop app, the CLI and the IDE extension.
#![forbid(unsafe_code)]

mod write;

use ams_adapter_api::error::{AdapterError, ErrorCode, ParseDiag, SafeWarning, line_col};
use ams_adapter_api::markdown::{InstructionFlavor, read_markdown_file, read_skill_root};
use ams_adapter_api::model::*;
use ams_adapter_api::tokens::TokenDef;
use ams_adapter_api::{AdapterEntry, Applier, Planner, Reader};
use toml_edit::{DocumentMut, Item};

pub const TOKENS: [TokenDef; 1] = [TokenDef {
    token: "CODEX_HOME",
    env_var: "CODEX_HOME",
    default_under: "HOME",
    default_dir: ".codex",
}];

pub(crate) const SOURCE: &str = "codex.config";
const SKILLS: &str = "codex.skills";
const BASE_SOURCE: &str = "codex.agents";
const OVERRIDE_SOURCE: &str = "codex.agents.override";
const DESCRIPTOR_TOML: &str = include_str!("descriptor.toml");

/// The one exported function. Core never names this crate; the aggregation crate does.
pub fn register() -> AdapterEntry {
    let descriptor: AdapterDescriptor = match toml_edit::de::from_str(DESCRIPTOR_TOML) {
        Ok(d) => d,
        // A broken embedded descriptor is a build defect; a test asserts it parses.
        Err(_) => AdapterDescriptor {
            id: AdapterId("codex".into()),
            harness: "Codex".into(),
            contract: ams_adapter_api::CONTRACT_VERSION,
            surfaces: vec![],
            sources: vec![],
            rows: vec![],
            detect: vec![],
            skill_writes: vec![],
            mcp_facts: None,
        },
    };
    AdapterEntry {
        descriptor,
        tokens: TOKENS.to_vec(),
        reader: Some(Box::new(CodexAdapter)),
        planner: Some(Box::new(CodexAdapter)),
        applier: Some(Box::new(CodexAdapter)),
    }
}

pub(crate) struct CodexAdapter;

fn diag_of(e: &toml_edit::TomlError, text: &str) -> ParseDiag {
    // NEVER format `e`: its Display prints a source excerpt. Use the span only.
    let offset = e.span().map_or(0, |s| s.start);
    let (line, column) = line_col(text, offset);
    ParseDiag {
        line,
        column,
        kind: "toml syntax",
    }
}

const KNOWN: [&str; 15] = [
    "command",
    "args",
    "env",
    "env_vars",
    "url",
    "enabled",
    "startup_timeout_sec",
    "tool_timeout_sec",
    "bearer_token_env_var",
    "http_headers",
    "env_http_headers",
    "enabled_tools",
    "disabled_tools",
    "default_tools_approval_mode",
    "tools",
];

pub(crate) fn string_list(item: Option<&Item>) -> Vec<String> {
    item.and_then(Item::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|v| v.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default()
}

/// Credential references of one server: names only, never values (AMS-D6, INV-17).
pub(crate) fn credentials(t: &dyn toml_edit::TableLike) -> Vec<CredentialRef> {
    let mut creds = Vec::new();
    if let Some(n) = t.get("bearer_token_env_var").and_then(Item::as_str) {
        creds.push(CredentialRef {
            form: CredentialForm::EnvName,
            name: n.to_owned(),
        });
    }
    for n in string_list(t.get("env_vars")) {
        creds.push(CredentialRef {
            form: CredentialForm::EnvName,
            name: n,
        });
    }
    if let Some(e) = t.get("env").and_then(Item::as_table_like) {
        for (k, _) in e.iter() {
            creds.push(CredentialRef {
                form: CredentialForm::EnvValueBinding,
                name: k.to_owned(),
            });
        }
    }
    if let Some(h) = t.get("http_headers").and_then(Item::as_table_like) {
        for (k, _) in h.iter() {
            creds.push(CredentialRef {
                form: CredentialForm::HeaderTokenRef,
                name: k.to_owned(),
            });
        }
    }
    if let Some(h) = t.get("env_http_headers").and_then(Item::as_table_like) {
        for (_, v) in h.iter() {
            if let Some(n) = v.as_str() {
                creds.push(CredentialRef {
                    form: CredentialForm::HeaderTokenRef,
                    name: n.to_owned(),
                });
            }
        }
    }
    creds.sort();
    creds.dedup();
    creds
}

fn read_config(obs: &ObservationSet) -> ReadOutput {
    let mut out = ReadOutput::default();
    let id = SourceId(SOURCE.into());
    let Some(src) = obs.get(&id) else {
        return out;
    };
    let state = match src.state {
        ReadState::NotFound => ParseState::NotFound,
        ReadState::Unreadable | ReadState::TooLarge => ParseState::Unreadable,
        ReadState::Present => ParseState::Valid,
    };
    if state != ParseState::Valid {
        out.parse_states.insert(id, state);
        return out;
    }
    if src.bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
        out.notes.push(SourceNote {
            source: id.clone(),
            entry: String::new(),
            note: ArtifactNote::Bom,
        });
    }
    let Ok(text) = std::str::from_utf8(strip_bom(&src.bytes)) else {
        out.parse_states.insert(id, ParseState::Malformed);
        return out;
    };
    if text.trim().is_empty() {
        out.parse_states.insert(id, ParseState::Empty);
        return out;
    }
    let doc = match text.parse::<DocumentMut>() {
        Ok(d) => d,
        Err(e) => {
            out.warnings.push(SafeWarning {
                code: ErrorCode::SourceMalformed,
                subject: None,
                diag: Some(diag_of(&e, text)),
            });
            out.parse_states.insert(id, ParseState::Malformed);
            return out;
        }
    };
    if let Some(servers) = doc.get("mcp_servers").and_then(Item::as_table_like) {
        for (name, item) in servers.iter() {
            let Some(t) = item.as_table_like() else {
                continue;
            };
            let transport = if let Some(u) = t.get("url").and_then(Item::as_str) {
                Transport::Remote { url: u.to_owned() }
            } else {
                Transport::Local {
                    command: t
                        .get("command")
                        .and_then(Item::as_str)
                        .unwrap_or_default()
                        .to_owned(),
                    args: string_list(t.get("args")),
                }
            };
            out.mcp.push(McpArtifact {
                name: name.to_owned(),
                source: id.clone(),
                pointer: NativePointer(format!("mcp_servers.{name}")),
                entry: String::new(),
                transport,
                enabled: t.get("enabled").and_then(Item::as_bool),
                credential_refs: credentials(t),
                unknown_fields: t
                    .iter()
                    .map(|(k, _)| k)
                    .filter(|k| !KNOWN.contains(k))
                    .map(str::to_owned)
                    .collect(),
            });
        }
    }
    let state = if out.mcp.is_empty() {
        ParseState::Empty
    } else {
        ParseState::Valid
    };
    out.parse_states.insert(id, state);
    out
}

/// Instruction files of `$CODEX_HOME`: the override file and the base file. Vendor text: only the
/// first non-empty file at this level is used, so an empty override leaves the base selected.
fn read_instructions(obs: &ObservationSet) -> ReadOutput {
    let mut out = ReadOutput::default();
    for (id, title, precedence) in [
        (OVERRIDE_SOURCE, "AGENTS.override.md", 1),
        (BASE_SOURCE, "AGENTS.md", 0),
    ] {
        let part = read_markdown_file(
            &SourceId(id.into()),
            title,
            obs,
            InstructionFlavor::AlwaysOn,
        );
        out.merge(part);
        if let Some(a) = out.instructions.last_mut()
            && a.source.0 == id
        {
            a.precedence = Some(precedence);
        }
    }
    // Override first: the first valid file wins, everything after it is listed and not selected.
    let mut ordered: Vec<&mut InstructionArtifact> = out.instructions.iter_mut().collect();
    ordered.sort_by_key(|a| std::cmp::Reverse(a.precedence));
    let mut chosen = false;
    for a in ordered {
        if !chosen && a.state == ParseState::Valid {
            a.selected = Some(true);
            chosen = true;
        } else {
            a.selected = Some(false);
        }
    }
    out
}

impl Reader for CodexAdapter {
    fn read(&self, obs: &ObservationSet) -> Result<ReadOutput, AdapterError> {
        let mut out = read_config(obs);
        out.merge(read_skill_root(&SourceId(SKILLS.into()), obs));
        out.merge(read_instructions(obs));
        Ok(out)
    }
}
impl Planner for CodexAdapter {
    fn plan(&self, req: &PlanRequest<'_>) -> Result<PlanOutput, AdapterError> {
        self.plan_write(req)
    }
}

impl Applier for CodexAdapter {
    fn apply(&self, plan: &PlanOutput, base: &ObservationSet) -> Result<Candidate, AdapterError> {
        self.apply_write(plan, base)
    }

    fn verify(
        &self,
        plan: &PlanOutput,
        reread: &ObservationSet,
    ) -> Result<Verification, AdapterError> {
        self.verify_write(plan, reread)
    }
}
fn strip_bom(b: &[u8]) -> &[u8] {
    b.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(b)
}
