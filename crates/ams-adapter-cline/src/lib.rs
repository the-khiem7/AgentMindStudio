//! Cline adapter: MCP servers of `cline_mcp_settings.json` (strict JSON, edited through the
//! jsonc-parser CST), the two older MCP locations as read-only deprecated sources, the skill
//! folders and the rules folders. Pure: bytes in, data out (INV-9).
//!
//! Each server of the file holds a `transport` object and an optional `disabled` flag. Only the
//! current file's `mcpServers` text is written, under a file-hash precondition (see `write`). The
//! two older locations are read, shown with a warning and never written or moved (AMS-D118).
//! Anything the client keeps outside files, such as the per-rule and per-skill switches, is not
//! readable and no source names it (AMS-D119, `NOT_READABLE`).
#![forbid(unsafe_code)]

mod write;

use ams_adapter_api::error::{AdapterError, BoundedName, ErrorCode, SafeWarning};
use ams_adapter_api::markdown::{
    InstructionFlavor, read_markdown_dir, read_markdown_file, read_skill_root,
};
use ams_adapter_api::mcpjson::{
    CommandShape, Dialect, EnabledField, Json, Layout, parse, read_source, references,
};
use ams_adapter_api::model::*;
use ams_adapter_api::tokens::TokenDef;
use ams_adapter_api::{AdapterEntry, Applier, Planner, Reader};
use jsonc_parser::ParseOptions;

/// Identifier of the client this adapter serves.
pub const CLIENT_ID: &str = "cline";

/// The current settings file: the one source a write may target.
pub(crate) const SOURCE: &str = "cline.mcp";
/// The same file seen as client state: a read-only declaration that guards the Raw Config path.
pub(crate) const STATE: &str = "cline.mcp.state";
/// Older settings files, read-only and deprecated (AMS-D118).
pub const OLDER: [&str; 2] = ["cline.mcp.older.vscode", "cline.mcp.older.documents"];
const SKILL_ROOTS: [&str; 2] = ["cline.skills", "cline.skills.agents"];
const RULE_DIRS: [&str; 3] = ["cline.rules", "cline.rules.documents", "cline.rules.home"];
const AGENTS_MD: &str = "cline.agents";

/// Client state that lives outside files and is therefore reported as "not readable" (AMS-D119).
/// AMS never opens a client state database or a secrets file; no source of this adapter names one.
pub const NOT_READABLE: [&str; 3] = [
    "per-rule switches (kept in the client's own state)",
    "per-skill switches (kept in the client's own state)",
    "the flag that records the copy from the older settings locations",
];

/// `CLINE_DIR` replaces the `.cline` folder below the profile folder.
pub const TOKENS: [TokenDef; 1] = [TokenDef {
    token: "CLINE_DIR",
    env_var: "CLINE_DIR",
    default_under: "HOME",
    default_dir: ".cline",
}];

const DESCRIPTOR_TOML: &str = include_str!("descriptor.toml");

/// Members of a server entry the adapter models.
const SERVER_KNOWN: [&str; 2] = ["disabled", "transport"];
/// Members of the `transport` object (or, in the older flat spelling, of the entry) it models.
const TRANSPORT_KNOWN: [&str; 6] = ["type", "command", "args", "env", "url", "headers"];

/// Parse options of the CST edit: strict JSON, no comments and no JSON5 extras. The CST parser
/// does not reject comments by itself (SPK-6 J15), so the reader's strict parse runs first.
pub(crate) fn strict_json() -> ParseOptions {
    ParseOptions {
        allow_comments: false,
        allow_trailing_commas: false,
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

/// The shared reader lists the servers and their `disabled` flag; the transport, the credential
/// names and the unknown members are read again from the nested shape by `fix_shape`.
pub(crate) const LAYOUT: Layout = Layout {
    servers_key: "mcpServers",
    command: CommandShape::StringAndArgs,
    env_key: "env",
    enabled: EnabledField::Disabled,
    known: &SERVER_KNOWN,
};

/// The one exported function; the wiring crate collects it into the registry.
pub fn register() -> AdapterEntry {
    let descriptor: AdapterDescriptor = match toml_edit::de::from_str(DESCRIPTOR_TOML) {
        Ok(d) => d,
        // A broken embedded descriptor is a build defect; a test asserts it parses.
        Err(_) => AdapterDescriptor {
            id: AdapterId(CLIENT_ID.into()),
            harness: "Cline".into(),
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
        reader: Some(Box::new(ClineAdapter)),
        planner: Some(Box::new(ClineAdapter)),
        applier: Some(Box::new(ClineAdapter)),
    }
}

pub(crate) struct ClineAdapter;

/// The text of the file with the value of the top-level `mcpServers` member cut out, or `None`
/// when the file does not parse as an object.
fn outside_servers(bytes: &[u8]) -> Option<Vec<u8>> {
    use jsonc_parser::common::Ranged;
    let bom = if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
        3
    } else {
        0
    };
    let text = std::str::from_utf8(&bytes[bom..]).ok()?;
    let parsed = jsonc_parser::parse_to_ast(
        text,
        &jsonc_parser::CollectOptions::default(),
        &strict_json(),
    )
    .ok()?;
    let Some(jsonc_parser::ast::Value::Object(root)) = parsed.value else {
        return None;
    };
    let mut out = bytes.to_vec();
    if let Some(p) = root
        .properties
        .iter()
        .find(|p| p.name.as_str() == "mcpServers")
    {
        let r = p.value.range();
        out.drain(r.start + bom..r.end + bom);
    }
    Some(out)
}

/// Credential names of one string map: a reference gives the referenced names, a literal value
/// gives the key. Values never leave this function.
fn map_credentials(map: Option<&Json>, literal: CredentialForm, out: &mut Vec<CredentialRef>) {
    let Some(members) = map.and_then(Json::as_obj) else {
        return;
    };
    for (key, v) in members {
        let refs = v.as_str().map(references).unwrap_or_default();
        if refs.is_empty() {
            out.push(CredentialRef {
                form: literal,
                name: key.clone(),
            });
        } else {
            for (form, name) in refs {
                let form = if form == CredentialForm::EnvName
                    && literal == CredentialForm::HeaderTokenRef
                {
                    CredentialForm::HeaderTokenRef
                } else {
                    form
                };
                out.push(CredentialRef { form, name });
            }
        }
    }
}

fn strings(v: Option<&Json>) -> Vec<String> {
    v.and_then(Json::as_arr)
        .map(|a| {
            a.iter()
                .filter_map(|e| e.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default()
}

/// The object that holds the transport members of a server: its `transport` member, or, in the
/// older flat spelling, the server itself (`true` in the second field).
fn transport_object(srv: &Json) -> (&Json, bool) {
    match srv.get("transport") {
        Some(t @ Json::Obj(_)) => (t, false),
        _ => (srv, true),
    }
}

/// Replaces the transport, the credential names and the unknown members of every server of `id`
/// by the Cline reading (the nested `transport` object). Returns true when a server is spelled
/// in the older flat shape, which is listed but not supported (AMS-D118).
fn fix_shape(id: &SourceId, obs: &ObservationSet, out: &mut ReadOutput) -> bool {
    let Some(src) = obs.get(id).filter(|o| o.state == ReadState::Present) else {
        return false;
    };
    let Ok(Some(root)) = parse(&src.bytes, Dialect::Json) else {
        return false;
    };
    let Some(servers) = root.get("mcpServers").and_then(Json::as_obj) else {
        return false;
    };
    let mut flat = false;
    for m in out.mcp.iter_mut().filter(|m| &m.source == id) {
        let Some(srv) = servers
            .iter()
            .rev()
            .find(|(k, _)| k == &m.name)
            .map(|(_, v)| v)
        else {
            continue;
        };
        let (t, is_flat) = transport_object(srv);
        flat |= is_flat;
        m.transport = match t.get("url").and_then(Json::as_str) {
            Some(url) => Transport::Remote {
                url: url.to_owned(),
            },
            None => Transport::Local {
                command: t
                    .get("command")
                    .and_then(Json::as_str)
                    .unwrap_or_default()
                    .to_owned(),
                args: strings(t.get("args")),
            },
        };
        let mut creds = Vec::new();
        map_credentials(t.get("env"), CredentialForm::EnvValueBinding, &mut creds);
        map_credentials(t.get("headers"), CredentialForm::HeaderTokenRef, &mut creds);
        creds.sort();
        creds.dedup();
        m.credential_refs = creds;
        let mut unknown = Vec::new();
        if let Some(members) = srv.as_obj() {
            for (k, _) in members {
                let known = SERVER_KNOWN.contains(&k.as_str())
                    || (is_flat && TRANSPORT_KNOWN.contains(&k.as_str()));
                if !known {
                    unknown.push(k.clone());
                }
            }
        }
        if !is_flat && let Some(members) = t.as_obj() {
            for (k, _) in members {
                if !TRANSPORT_KNOWN.contains(&k.as_str()) {
                    unknown.push(format!("transport.{k}"));
                }
            }
        }
        m.unknown_fields = unknown;
    }
    flat
}

/// A settings file read under the Cline shape. An older flat spelling is listed, but the file is
/// marked unsupported with a warning: the extension 4.1.30 is not shown to read it (AMS-D118).
fn read_settings(id: &SourceId, obs: &ObservationSet) -> ReadOutput {
    let mut out = read_source(id, obs, Dialect::Json, &LAYOUT);
    if fix_shape(id, obs, &mut out) && out.parse_states.get(id) == Some(&ParseState::Valid) {
        out.parse_states
            .insert(id.clone(), ParseState::UnsupportedSchema);
        out.warnings.push(SafeWarning {
            code: ErrorCode::SchemaUnsupported,
            subject: None,
            diag: None,
        });
    }
    out
}

/// The current file. The state declaration observes the same file; when a Raw Config edit puts new
/// bytes under the user source only, the two differ, and a change outside the text of
/// `mcpServers` is refused here as an unsupported schema, so the raw path cannot touch any other
/// state the file holds.
fn read_user(obs: &ObservationSet) -> ReadOutput {
    let primary = SourceId(SOURCE.into());
    let state = SourceId(STATE.into());
    let mut out = read_settings(&primary, obs);
    if let (Some(a), Some(b)) = (
        obs.get(&primary).filter(|o| o.state == ReadState::Present),
        obs.get(&state).filter(|o| o.state == ReadState::Present),
    ) && a.sha256 != b.sha256
        && outside_servers(&a.bytes) != outside_servers(&b.bytes)
        && out.parse_states.get(&primary) != Some(&ParseState::Malformed)
    {
        out.parse_states
            .insert(primary.clone(), ParseState::UnsupportedSchema);
        out.warnings.push(SafeWarning {
            code: ErrorCode::SchemaUnsupported,
            subject: None,
            diag: None,
        });
    }
    // the state declaration reports the parse state of the file and lists no server of its own
    let shown = match obs.get(&state).map(|o| o.state) {
        None => None,
        Some(ReadState::NotFound) => Some(ParseState::NotFound),
        Some(ReadState::Unreadable | ReadState::TooLarge) => Some(ParseState::Unreadable),
        Some(ReadState::Present) => out.parse_states.get(&primary).copied(),
    };
    if let Some(s) = shown {
        out.parse_states.insert(state, s);
    }
    out
}

/// The two older files, read-only. Each one that exists gets a deprecation warning: the extension
/// copies it into the current file when it starts, and AMS never moves it (AMS-D118).
fn read_older(obs: &ObservationSet) -> ReadOutput {
    let mut out = ReadOutput::default();
    for id in OLDER {
        let id = SourceId(id.into());
        out.merge(read_settings(&id, obs));
        if obs.get(&id).is_some_and(|o| o.state == ReadState::Present) {
            out.warnings.push(SafeWarning {
                code: ErrorCode::WriteUnsupported,
                subject: Some(BoundedName::new("deprecated-location")),
                diag: None,
            });
        }
    }
    out
}

impl Reader for ClineAdapter {
    fn read(&self, obs: &ObservationSet) -> Result<ReadOutput, AdapterError> {
        let mut out = read_user(obs);
        out.merge(read_older(obs));
        for id in SKILL_ROOTS {
            out.merge(read_skill_root(&SourceId(id.into()), obs));
        }
        for id in RULE_DIRS {
            out.merge(read_markdown_dir(
                &SourceId(id.into()),
                obs,
                InstructionFlavor::Listed,
            ));
        }
        out.merge(read_markdown_file(
            &SourceId(AGENTS_MD.into()),
            "AGENTS.md",
            obs,
            InstructionFlavor::Listed,
        ));
        Ok(out)
    }
}

impl Planner for ClineAdapter {
    fn plan(&self, req: &PlanRequest<'_>) -> Result<PlanOutput, AdapterError> {
        self.plan_write(req)
    }
}

impl Applier for ClineAdapter {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn descriptor_parses_and_is_built_against_the_current_contract() {
        let e = register();
        assert_eq!(e.descriptor.contract, ams_adapter_api::CONTRACT_VERSION);
        assert_eq!(e.descriptor.id.0, "cline");
        assert_eq!(e.descriptor.surfaces.len(), 2);
        assert_eq!(e.descriptor.sources.len(), 10);
        assert_eq!(e.descriptor.rows.len(), 7);
        assert_eq!(e.descriptor.detect.len(), 2);
        assert!(e.descriptor.mcp_facts.is_some());
        assert!(e.planner.is_some() && e.applier.is_some());
    }

    #[test]
    fn the_nested_transport_and_the_flat_spelling_are_told_apart() {
        let nested = parse(
            br#"{"transport":{"type":"stdio","command":"a","args":["x"]},"disabled":true}"#,
            Dialect::Json,
        )
        .unwrap()
        .unwrap();
        assert!(!transport_object(&nested).1);
        let flat = parse(br#"{"command":"a"}"#, Dialect::Json)
            .unwrap()
            .unwrap();
        assert!(transport_object(&flat).1);
    }
}
