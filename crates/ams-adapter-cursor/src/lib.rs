//! Cursor adapter: MCP servers of `.cursor/mcp.json` (strict JSON, edited through the
//! jsonc-parser CST), the skill folders, and the `.mdc` rules folder. Pure: bytes in, data out
//! (INV-9).
//!
//! Only the user file's `mcpServers` text is written, under a file-hash precondition (see
//! `write`). Anything the client keeps outside files, such as the editor's User Rules in a state
//! database, is not readable and no source names it (AMS-D119, `NOT_READABLE`).
#![forbid(unsafe_code)]

mod write;

use ams_adapter_api::error::{AdapterError, ErrorCode, SafeWarning};
use ams_adapter_api::frontmatter::{self, FrontMatter, YamlValue};
use ams_adapter_api::markdown::{InstructionFlavor, read_markdown_dir, read_skill_root};
use ams_adapter_api::mcpjson::{
    CommandShape, Dialect, EnabledField, Json, Layout, parse, read_source, references,
};
use ams_adapter_api::model::*;
use ams_adapter_api::tokens::TokenDef;
use ams_adapter_api::{AdapterEntry, Applier, Planner, Reader};
use jsonc_parser::ParseOptions;

/// Identifier of the client this adapter serves.
pub const CLIENT_ID: &str = "cursor";

pub(crate) const SOURCE: &str = "cursor.mcp";
/// The same file seen as client state: a read-only declaration that guards the Raw Config path.
pub(crate) const STATE: &str = "cursor.mcp.state";
const SKILL_ROOTS: [&str; 4] = [
    "cursor.skills",
    "cursor.skills.agents",
    "cursor.skills.claude",
    "cursor.skills.codex",
];
const RULES: &str = "cursor.rules";

/// Client state that lives outside files and is therefore reported as "not readable" (AMS-D119).
/// AMS never opens a client state database; no source of this adapter names one.
pub const NOT_READABLE: [&str; 3] = [
    "User Rules of the editor (kept in the application state database)",
    "the Sync Skills for Cloud Agents setting",
    "per-rule and per-skill switches",
];

/// Cursor has no home-folder override: every location is below the profile folder.
pub const TOKENS: [TokenDef; 0] = [];

const DESCRIPTOR_TOML: &str = include_str!("descriptor.toml");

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

pub(crate) const LAYOUT: Layout = Layout {
    servers_key: "mcpServers",
    command: CommandShape::StringAndArgs,
    env_key: "env",
    enabled: EnabledField::None,
    known: &[
        "type", "command", "args", "env", "envFile", "url", "headers", "auth",
    ],
};

/// The one exported function; the wiring crate collects it into the registry.
pub fn register() -> AdapterEntry {
    let descriptor: AdapterDescriptor = match toml_edit::de::from_str(DESCRIPTOR_TOML) {
        Ok(d) => d,
        // A broken embedded descriptor is a build defect; a test asserts it parses.
        Err(_) => AdapterDescriptor {
            id: AdapterId(CLIENT_ID.into()),
            harness: "Cursor".into(),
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
        reader: Some(Box::new(CursorAdapter)),
        planner: Some(Box::new(CursorAdapter)),
        applier: Some(Box::new(CursorAdapter)),
    }
}

pub(crate) struct CursorAdapter;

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

/// Interpolation names of Cursor that stand for a folder or a separator, not for a credential.
const BUILTIN_INTERPOLATION: [&str; 4] = [
    "userHome",
    "workspaceFolder",
    "workspaceFolderBasename",
    "pathSeparator",
];

/// Reference names in one value. Cursor spells an environment reference `${env:NAME}`; the shared
/// reader would drop it, so the prefix is removed first. Folder and separator forms are not
/// credentials. Default texts and everything else in the value are dropped.
fn cursor_references(value: &str) -> Vec<CredentialRef> {
    references(&value.replace("${env:", "${"))
        .into_iter()
        .filter(|(_, n)| !BUILTIN_INTERPOLATION.contains(&n.as_str()))
        .map(|(form, name)| CredentialRef { form, name })
        .collect()
}

/// Credential names of one string map: a reference gives the referenced names, a literal value
/// gives the key. Values never leave this function.
fn map_credentials(map: Option<&Json>, literal: CredentialForm, out: &mut Vec<CredentialRef>) {
    let Some(members) = map.and_then(Json::as_obj) else {
        return;
    };
    for (key, v) in members {
        let refs = v.as_str().map(cursor_references).unwrap_or_default();
        if refs.is_empty() {
            out.push(CredentialRef {
                form: literal,
                name: key.clone(),
            });
        } else {
            for mut r in refs {
                if r.form == CredentialForm::EnvName && literal == CredentialForm::HeaderTokenRef {
                    r.form = CredentialForm::HeaderTokenRef;
                }
                out.push(r);
            }
        }
    }
}

/// Replaces the credential names of every server of `id` by the Cursor reading: `${env:NAME}` in
/// `env` and `headers`, and the `auth` object of a remote server (`CLIENT_ID`, `CLIENT_SECRET`).
fn fix_credentials(id: &SourceId, obs: &ObservationSet, out: &mut ReadOutput) {
    let Some(src) = obs.get(id).filter(|o| o.state == ReadState::Present) else {
        return;
    };
    let Ok(Some(root)) = parse(&src.bytes, Dialect::Json) else {
        return;
    };
    let Some(servers) = root.get("mcpServers").and_then(Json::as_obj) else {
        return;
    };
    for m in out.mcp.iter_mut().filter(|m| &m.source == id) {
        let Some(srv) = servers
            .iter()
            .rev()
            .find(|(k, _)| k == &m.name)
            .map(|(_, v)| v)
        else {
            continue;
        };
        let mut creds = Vec::new();
        map_credentials(srv.get("env"), CredentialForm::EnvValueBinding, &mut creds);
        map_credentials(
            srv.get("headers"),
            CredentialForm::HeaderTokenRef,
            &mut creds,
        );
        map_credentials(srv.get("auth"), CredentialForm::EnvValueBinding, &mut creds);
        creds.sort();
        creds.dedup();
        m.credential_refs = creds;
    }
}

/// The user file. The state declaration observes the same file; when a Raw Config edit puts new
/// bytes under the user source only, the two differ, and a change outside the text of
/// `mcpServers` is refused here as an unsupported schema, so the raw path cannot touch any other
/// state the file holds (AMS-D117).
fn read_user(obs: &ObservationSet) -> ReadOutput {
    let primary = SourceId(SOURCE.into());
    let state = SourceId(STATE.into());
    let mut out = read_source(&primary, obs, Dialect::Json, &LAYOUT);
    fix_credentials(&primary, obs, &mut out);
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

/// Cursor rules: `alwaysApply: true` loads the rule in every session; `globs` makes it a
/// file-match rule; a `description` alone lets the agent choose it; none of the three leaves it
/// to a manual at-mention. A rule without front matter states no activation. An unusable
/// front-matter block is a warning.
fn read_rules(obs: &ObservationSet) -> ReadOutput {
    let id = SourceId(RULES.into());
    let mut out = read_markdown_dir(&id, obs, InstructionFlavor::Listed);
    for a in &mut out.instructions {
        if a.state != ParseState::Valid {
            continue;
        }
        let Some(o) = obs.entries(&id).find(|o| o.entry == a.entry) else {
            continue;
        };
        match frontmatter::parse(&o.bytes) {
            FrontMatter::Absent { .. } => {}
            FrontMatter::Invalid { .. } => a.notes.push(ArtifactNote::InvalidFrontMatter),
            FrontMatter::Valid { entries, .. } => {
                let get = |k: &str| entries.iter().find(|(n, _)| n == k).map(|(_, v)| v);
                let always = get("alwaysApply")
                    .and_then(YamlValue::as_text)
                    .is_some_and(|t| t.trim().eq_ignore_ascii_case("true"));
                let globs = match get("globs") {
                    Some(YamlValue::List(l)) if !l.is_empty() => Some(l.join(", ")),
                    Some(YamlValue::Text(t)) if !t.trim().is_empty() => Some(t.trim().to_owned()),
                    _ => None,
                };
                let described = get("description")
                    .and_then(YamlValue::as_text)
                    .is_some_and(|t| !t.trim().is_empty());
                a.activation = if always {
                    Activation::Always
                } else if let Some(pattern) = globs {
                    Activation::FileMatch {
                        pattern: Some(pattern),
                    }
                } else if described {
                    Activation::Semantic
                } else {
                    Activation::Manual
                };
            }
        }
    }
    out
}

impl Reader for CursorAdapter {
    fn read(&self, obs: &ObservationSet) -> Result<ReadOutput, AdapterError> {
        let mut out = read_user(obs);
        for id in SKILL_ROOTS {
            out.merge(read_skill_root(&SourceId(id.into()), obs));
        }
        out.merge(read_rules(obs));
        Ok(out)
    }
}

impl Planner for CursorAdapter {
    fn plan(&self, req: &PlanRequest<'_>) -> Result<PlanOutput, AdapterError> {
        self.plan_write(req)
    }
}

impl Applier for CursorAdapter {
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
        assert_eq!(e.descriptor.id.0, "cursor");
        assert_eq!(e.descriptor.surfaces.len(), 2);
        assert_eq!(e.descriptor.sources.len(), 7);
        assert_eq!(e.descriptor.rows.len(), 7);
        assert_eq!(e.descriptor.detect.len(), 2);
        assert!(e.descriptor.mcp_facts.is_some());
        assert!(e.planner.is_some() && e.applier.is_some());
    }

    #[test]
    fn env_references_and_folder_forms_are_told_apart() {
        let r = cursor_references("Bearer ${env:AMS_FAKE_KEY}");
        assert_eq!(r.len(), 1);
        assert_eq!(r[0].name, "AMS_FAKE_KEY");
        assert!(cursor_references("${userHome}${/}tools${pathSeparator}x").is_empty());
        assert!(cursor_references("${workspaceFolder}/.env").is_empty());
    }
}
