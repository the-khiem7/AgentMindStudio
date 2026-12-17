//! Claude Code adapter: MCP servers of the user file `.claude.json` (strict JSON, edited through
//! the jsonc-parser CST), the read-only local scope of the same file, the project file
//! `.mcp.json` and the managed file, the skill folders, the single-file commands, `CLAUDE.md` and
//! the rules folder. Pure: bytes in, data out (INV-9).
//!
//! `.claude.json` is also the client's own state file, so a write touches only the text of the
//! top-level `mcpServers` object under a file-hash precondition (AMS-D117, see `write`).
#![forbid(unsafe_code)]

mod write;

use ams_adapter_api::error::{AdapterError, ErrorCode, SafeWarning};
use ams_adapter_api::frontmatter::{self, FrontMatter, YamlValue};
use ams_adapter_api::markdown::{
    InstructionFlavor, read_markdown_dir, read_markdown_file, read_skill_root,
};
use ams_adapter_api::mcpjson::{
    CommandShape, Dialect, EnabledField, Json, Layout, parse, read_servers, read_source,
};
use ams_adapter_api::model::*;
use ams_adapter_api::tokens::TokenDef;
use ams_adapter_api::{AdapterEntry, Applier, Planner, Reader};
use jsonc_parser::ParseOptions;

/// Identifier of the client this adapter serves.
pub const CLIENT_ID: &str = "claude-code";

pub(crate) const SOURCE: &str = "claude.mcp";
pub(crate) const SOURCE_DIR: &str = "claude.mcp.config-dir";
const LOCAL: &str = "claude.mcp.local";
const PROJECT: &str = "claude.mcp.project";
const MANAGED: &str = "claude.mcp.managed";
const SKILLS: &str = "claude.skills";
const SKILLS_HOME: &str = "claude.skills.home";
const COMMANDS: &str = "claude.commands";
const INSTRUCTIONS: &str = "claude.instructions";
const RULES: &str = "claude.rules";

/// `$CLAUDE_CONFIG_DIR` replaces the client home folder; `$PROGRAMFILES` is the base of the
/// managed-policy folder `ClaudeCode`.
pub const TOKENS: [TokenDef; 2] = [
    TokenDef {
        token: "CLAUDE_CONFIG_DIR",
        env_var: "CLAUDE_CONFIG_DIR",
        default_under: "HOME",
        default_dir: ".claude",
    },
    TokenDef {
        token: "PROGRAMFILES",
        env_var: "ProgramFiles",
        default_under: "HOME",
        default_dir: "Program Files",
    },
];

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
        "type",
        "command",
        "args",
        "env",
        "url",
        "headers",
        "headersHelper",
        "oauth",
    ],
};

/// The one exported function; the wiring crate collects it into the registry.
pub fn register() -> AdapterEntry {
    let descriptor: AdapterDescriptor = match toml_edit::de::from_str(DESCRIPTOR_TOML) {
        Ok(d) => d,
        // A broken embedded descriptor is a build defect; a test asserts it parses.
        Err(_) => AdapterDescriptor {
            id: AdapterId(CLIENT_ID.into()),
            harness: "Claude Code".into(),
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
        reader: Some(Box::new(ClaudeAdapter)),
        planner: Some(Box::new(ClaudeAdapter)),
        applier: Some(Box::new(ClaudeAdapter)),
    }
}

pub(crate) struct ClaudeAdapter;

fn present(obs: &ObservationSet, id: &str) -> Option<[u8; 32]> {
    obs.get(&SourceId(id.into()))
        .filter(|o| o.state == ReadState::Present)
        .map(|o| o.sha256)
}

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

/// The user scope: `.claude.json` at the profile folder and the same file under
/// `$CLAUDE_CONFIG_DIR`. Both present with different content is an ambiguity, not a choice
/// (TST-39). Both present with the same content is one file seen through two declarations (a
/// custom folder resolves both templates to one path) and is read once.
fn read_user(obs: &ObservationSet) -> ReadOutput {
    let primary = SourceId(SOURCE.into());
    let second = SourceId(SOURCE_DIR.into());
    let mut out = read_source(&primary, obs, Dialect::Json, &LAYOUT);
    // The local-scope declaration observes the same file. When a Raw Config edit puts new bytes
    // under the user source only, the two differ: a change outside the text of `mcpServers` is
    // refused here as an unsupported schema, so the raw path cannot touch the state in the file.
    if let (Some(a), Some(b)) = (
        obs.get(&primary).filter(|o| o.state == ReadState::Present),
        obs.get(&SourceId(LOCAL.into()))
            .filter(|o| o.state == ReadState::Present),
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
    match (present(obs, SOURCE), present(obs, SOURCE_DIR)) {
        (Some(a), Some(b)) if a == b => {
            if let Some(state) = out.parse_states.get(&primary).copied() {
                out.parse_states.insert(second, state);
            }
        }
        (Some(_), Some(_)) => {
            out.merge(read_source(&second, obs, Dialect::Json, &LAYOUT));
            for id in [&primary, &second] {
                out.parse_states.insert(id.clone(), ParseState::Ambiguous);
            }
            out.warnings.push(SafeWarning {
                code: ErrorCode::SourceAmbiguous,
                subject: None,
                diag: None,
            });
        }
        _ => out.merge(read_source(&second, obs, Dialect::Json, &LAYOUT)),
    }
    out
}

/// The local scope: every `projects.<path>.mcpServers` of the user file, one read-only layer per
/// project. Only the keys needed are read; the rest of the file (account details, caches) is never
/// copied. The pointer carries the project key, so no write can address it as a user entry.
fn read_local(obs: &ObservationSet) -> ReadOutput {
    let id = SourceId(LOCAL.into());
    let mut out = ReadOutput::default();
    let Some(src) = obs.get(&id) else { return out };
    if src.state != ReadState::Present {
        let state = match src.state {
            ReadState::NotFound => ParseState::NotFound,
            _ => ParseState::Unreadable,
        };
        out.parse_states.insert(id, state);
        return out;
    }
    let root = match parse(&src.bytes, Dialect::Json) {
        Ok(Some(r @ Json::Obj(_))) => r,
        Ok(None) => {
            out.parse_states.insert(id, ParseState::Empty);
            return out;
        }
        // the user source already reports a malformed or non-object file
        Ok(Some(_)) => {
            out.parse_states.insert(id, ParseState::UnsupportedSchema);
            return out;
        }
        Err(_) => {
            out.parse_states.insert(id, ParseState::Malformed);
            return out;
        }
    };
    if let Some(projects) = root.get("projects").and_then(Json::as_obj) {
        for (key, project) in projects {
            if project.get("mcpServers").is_none() {
                continue;
            }
            let entry = format!("projects/{key}");
            let mut tmp = ReadOutput::default();
            read_servers(&id, &entry, project, &LAYOUT, &mut tmp);
            for m in &mut tmp.mcp {
                m.pointer = NativePointer(format!("projects.{key}.mcpServers.{}", m.name));
            }
            out.merge(tmp);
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

/// Rules: no `paths` key means the rule loads at session start; `paths` makes it a file-match
/// rule. A `paths` value that is not a list of globs, or an unusable front-matter block, is a
/// warning and states no activation.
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
            FrontMatter::Absent { .. } => a.activation = Activation::Always,
            FrontMatter::Invalid { .. } => a.notes.push(ArtifactNote::InvalidFrontMatter),
            FrontMatter::Valid { entries, .. } => {
                match entries.iter().find(|(k, _)| k == "paths").map(|(_, v)| v) {
                    None => a.activation = Activation::Always,
                    Some(YamlValue::List(l)) if !l.is_empty() => {
                        a.activation = Activation::FileMatch {
                            pattern: Some(l.join(", ")),
                        };
                    }
                    Some(YamlValue::Text(t)) if !t.trim().is_empty() => {
                        a.activation = Activation::FileMatch {
                            pattern: Some(t.trim().to_owned()),
                        };
                    }
                    Some(_) => a.notes.push(ArtifactNote::InvalidFrontMatter),
                }
            }
        }
    }
    out
}

/// `commands/<name>.md`: the single-file form of a skill. Listed as a skill named after the file;
/// the name rule and the folder layout of a skill folder do not apply.
fn read_commands(obs: &ObservationSet) -> ReadOutput {
    let id = SourceId(COMMANDS.into());
    let mut out = ReadOutput::default();
    let marker = obs.entries(&id).find(|o| o.entry.is_empty());
    let state = match marker.map(|o| o.state) {
        None | Some(ReadState::NotFound) => ParseState::NotFound,
        Some(ReadState::Unreadable | ReadState::TooLarge) => ParseState::Unreadable,
        Some(ReadState::Present) if obs.entries(&id).all(|o| o.entry.is_empty()) => {
            ParseState::Empty
        }
        Some(ReadState::Present) => ParseState::Valid,
    };
    out.parse_states.insert(id.clone(), state);
    if state != ParseState::Valid {
        return out;
    }
    for o in obs.entries(&id).filter(|o| !o.entry.is_empty()) {
        let stem = o.entry.rsplit('/').next().unwrap_or(&o.entry);
        let stem = stem.strip_suffix(".md").unwrap_or(stem).to_owned();
        let mut art = SkillArtifact {
            source: id.clone(),
            entry: o.entry.clone(),
            dir_name: stem.clone(),
            name: Some(stem),
            description: None,
            state: match o.state {
                ReadState::Present => ParseState::Valid,
                ReadState::NotFound => ParseState::NotFound,
                _ => ParseState::Unreadable,
            },
            notes: Vec::new(),
            unknown_fields: Vec::new(),
            linked: o.linked,
        };
        if o.state == ReadState::Present {
            let fm = frontmatter::parse(&o.bytes);
            if fm.bom() {
                art.notes.push(ArtifactNote::Bom);
            }
            if let FrontMatter::Valid { entries, .. } = fm {
                art.description = entries
                    .iter()
                    .find(|(k, _)| k == "description")
                    .and_then(|(_, v)| v.as_text())
                    .map(str::trim)
                    .filter(|d| !d.is_empty())
                    .map(str::to_owned);
            }
        }
        out.skills.push(art);
    }
    out
}

impl Reader for ClaudeAdapter {
    fn read(&self, obs: &ObservationSet) -> Result<ReadOutput, AdapterError> {
        let mut out = read_user(obs);
        out.merge(read_local(obs));
        out.merge(read_source(
            &SourceId(PROJECT.into()),
            obs,
            Dialect::Json,
            &LAYOUT,
        ));
        out.merge(read_source(
            &SourceId(MANAGED.into()),
            obs,
            Dialect::Json,
            &LAYOUT,
        ));
        out.merge(read_skill_root(&SourceId(SKILLS.into()), obs));
        out.merge(read_skill_root(&SourceId(SKILLS_HOME.into()), obs));
        out.merge(read_commands(obs));
        out.merge(read_markdown_file(
            &SourceId(INSTRUCTIONS.into()),
            "CLAUDE.md",
            obs,
            InstructionFlavor::AlwaysOn,
        ));
        out.merge(read_rules(obs));
        Ok(out)
    }
}

impl Planner for ClaudeAdapter {
    fn plan(&self, req: &PlanRequest<'_>) -> Result<PlanOutput, AdapterError> {
        self.plan_write(req)
    }
}

impl Applier for ClaudeAdapter {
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
        assert_eq!(e.descriptor.id.0, "claude-code");
        assert_eq!(e.descriptor.surfaces.len(), 4);
        assert_eq!(e.descriptor.sources.len(), 10);
        assert_eq!(e.descriptor.rows.len(), 14);
        assert_eq!(e.descriptor.detect.len(), 2);
        assert!(e.descriptor.mcp_facts.is_some());
        assert!(e.planner.is_some() && e.applier.is_some());
    }
}
