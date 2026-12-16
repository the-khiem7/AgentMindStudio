//! Kilo Code adapter: the JSONC config with a top-level `mcp` object (read through the shared
//! JSONC reader, edited through the jsonc-parser CST), the instruction references it holds, and
//! the skill roots. `kilo.jsonc` and `kilo.json` side by side is an ambiguity state (AMS-D29).
//! The CST calls used here compile against jsonc-parser 0.34.2 (SPK-5 proof P5-1).
#![forbid(unsafe_code)]

use ams_adapter_api::error::{AdapterError, BoundedName, ErrorCode, SafeWarning};
use ams_adapter_api::markdown::{
    InstructionFlavor, parse_instruction, read_markdown_dir, read_skill_root,
};
use ams_adapter_api::mcpjson::{CommandShape, Dialect, EnabledField, Json, Layout, read_source};
use ams_adapter_api::model::*;
use ams_adapter_api::{AdapterEntry, Applier, Planner, Reader};
use jsonc_parser::cst::CstRootNode;
use jsonc_parser::{ParseOptions, json};

const SOURCE: &str = "kilo.config";
const DESCRIPTOR_TOML: &str = include_str!("descriptor.toml");

pub fn register() -> AdapterEntry {
    let descriptor: AdapterDescriptor = match toml_edit::de::from_str(DESCRIPTOR_TOML) {
        Ok(d) => d,
        Err(_) => AdapterDescriptor {
            id: AdapterId("kilo".into()),
            harness: "Kilo".into(),
            contract: ams_adapter_api::CONTRACT_VERSION,
            surfaces: vec![],
            sources: vec![],
            rows: vec![],
            detect: vec![],
        },
    };
    AdapterEntry {
        descriptor,
        tokens: Vec::new(),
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

/// Where an appended `mcp` property may land: from the end of the last property (or just after
/// `{`) to just before `}`. `None` when `mcp` does not exist yet (then the whole file is allowed).
fn append_envelope(text: &str) -> Option<std::ops::Range<usize>> {
    let parsed = jsonc_parser::parse_to_ast(
        text,
        &jsonc_parser::CollectOptions::default(),
        &strict_jsonc(),
    )
    .ok()?;
    let jsonc_parser::ast::Value::Object(root) = parsed.value? else {
        return None;
    };
    let mcp = root.properties.iter().find(|p| p.name.as_str() == "mcp")?;
    let jsonc_parser::ast::Value::Object(o) = &mcp.value else {
        return None;
    };
    Some(
        o.properties
            .last()
            .map_or(o.range.start + 1, |p| p.range.end)..o.range.end - 1,
    )
}

const CONFIG_JSON: &str = "kilo.config.json";
const RULES_OLDER: &str = "kilo.rules.older";
const SKILL_SOURCES: [&str; 4] = [
    "kilo.skills",
    "kilo.skills.agents",
    "kilo.skills.claude",
    "kilo.skills.older",
];

const LAYOUT: Layout = Layout {
    servers_key: "mcp",
    command: CommandShape::Array,
    env_key: "environment",
    enabled: EnabledField::Enabled,
    known: &[
        "type",
        "url",
        "headers",
        "command",
        "environment",
        "enabled",
        "timeout",
        "oauth",
    ],
};

/// Reads one config file (`kilo.jsonc` or `kilo.json`): the MCP servers and the instruction
/// references, which only core can resolve and which therefore leave as follow-ups.
fn read_config(id: &SourceId, obs: &ObservationSet) -> ReadOutput {
    let mut out = read_source(id, obs, Dialect::Jsonc, &LAYOUT);
    if out.parse_states.get(id) == Some(&ParseState::Malformed) {
        return out;
    }
    let Some(src) = obs.get(id) else { return out };
    let Ok(Some(root)) = mcpjson_parse(&src.bytes) else {
        return out;
    };
    let mut refs = 0;
    match root.get("instructions") {
        None => {}
        Some(Json::Arr(items)) => {
            for glob in items.iter().filter_map(Json::as_str) {
                refs += 1;
                out.followups.push(FollowUp {
                    source: id.clone(),
                    glob: glob.to_owned(),
                });
            }
        }
        Some(_) => out.notes.push(SourceNote {
            source: id.clone(),
            entry: String::new(),
            note: ArtifactNote::InstructionsNotArray,
        }),
    }
    // A config that declares neither a server nor an instruction reference is empty (TST-1). A
    // config with a malformed instructions value is not empty: it is valid with a warning.
    let flagged = out
        .notes
        .iter()
        .any(|n| n.note == ArtifactNote::InstructionsNotArray);
    if (refs > 0 || flagged) && out.parse_states.get(id) == Some(&ParseState::Empty) {
        out.parse_states.insert(id.clone(), ParseState::Valid);
    }
    out
}

fn mcpjson_parse(bytes: &[u8]) -> Result<Option<Json>, ams_adapter_api::error::ParseDiag> {
    ams_adapter_api::mcpjson::parse(bytes, Dialect::Jsonc)
}

impl Reader for KiloAdapter {
    fn read_followup(
        &self,
        first: &ReadOutput,
        more: &ObservationSet,
    ) -> Result<ReadOutput, AdapterError> {
        // One instruction per referenced file, in reference order; a missing file stays visible
        // as a warning (TST-26). The bodies stay bytes-in, bytes-out.
        let mut out = ReadOutput::default();
        for o in &more.sources {
            let Some(idx) = o.followup.filter(|i| *i < first.followups.len()) else {
                continue;
            };
            let title = o.entry.rsplit('/').next().unwrap_or(&o.entry);
            let mut a = parse_instruction(&o.source, title, o, InstructionFlavor::AlwaysOn);
            a.activation = Activation::OrderedReference {
                order: u32::try_from(idx).unwrap_or(u32::MAX),
            };
            if o.state == ReadState::NotFound {
                a.title = o.entry.clone();
                a.notes.push(ArtifactNote::MissingReference);
            }
            out.instructions.push(a);
        }
        Ok(out)
    }

    fn read(&self, obs: &ObservationSet) -> Result<ReadOutput, AdapterError> {
        let primary = SourceId(SOURCE.into());
        let secondary = SourceId(CONFIG_JSON.into());
        let mut out = read_config(&primary, obs);
        out.merge(read_config(&secondary, obs));
        // Both extensions present is an ambiguity, not a choice (AMS-D29, TST-39): both are read
        // and listed, both carry the state, and no file is picked.
        let present = |id: &SourceId| obs.get(id).is_some_and(|o| o.state == ReadState::Present);
        if present(&primary) && present(&secondary) {
            for id in [&primary, &secondary] {
                out.parse_states.insert(id.clone(), ParseState::Ambiguous);
            }
            out.warnings.push(SafeWarning {
                code: ErrorCode::SourceAmbiguous,
                subject: None,
                diag: None,
            });
        }
        for s in SKILL_SOURCES {
            out.merge(read_skill_root(&SourceId(s.into()), obs));
        }
        out.merge(read_markdown_dir(
            &SourceId(RULES_OLDER.into()),
            obs,
            InstructionFlavor::Listed,
        ));
        Ok(out)
    }
}
impl Planner for KiloAdapter {
    fn plan(&self, req: &PlanRequest<'_>) -> Result<PlanOutput, AdapterError> {
        let src = req
            .base
            .get(&SourceId(SOURCE.into()))
            .ok_or(AdapterError::ExternalChange {
                source_id: BoundedName::new(SOURCE),
            })?;
        let edits = match &req.intent {
            Intent::AddBinding { artifact } => vec![PlannedEdit::InsertNode {
                source: SourceId(SOURCE.into()),
                pointer: NativePointer(format!("mcp.{}", artifact.name)),
            }],
            Intent::DisableBinding { pointer } | Intent::UpdateBinding { pointer, .. } => {
                vec![PlannedEdit::SetField {
                    source: SourceId(SOURCE.into()),
                    pointer: pointer.clone(),
                    field: "enabled".into(),
                }]
            }
            Intent::RemoveBinding { pointer } => vec![PlannedEdit::RemoveNode {
                source: SourceId(SOURCE.into()),
                pointer: pointer.clone(),
            }],
        };
        Ok(PlanOutput {
            edits,
            preconditions: vec![Precondition {
                source: SourceId(SOURCE.into()),
                sha256: src.sha256,
            }],
            compat: Compat::Exact,
            loss: vec![],
            changes: vec![],
            preserved: vec![],
        })
    }
}

impl Applier for KiloAdapter {
    fn apply(&self, plan: &PlanOutput, base: &ObservationSet) -> Result<Candidate, AdapterError> {
        let src = base
            .get(&SourceId(SOURCE.into()))
            .ok_or(AdapterError::Internal {
                site: "kilo.apply.source",
            })?;
        let has_bom = src.bytes.starts_with(&[0xEF, 0xBB, 0xBF]);
        let body = if has_bom {
            &src.bytes[3..]
        } else {
            &src.bytes[..]
        };
        let text = std::str::from_utf8(body)
            .map_err(|_| AdapterError::ValidationFailed { rule: "utf8" })?;
        let root = CstRootNode::parse(text, &strict_jsonc()).map_err(|_| {
            AdapterError::ValidationFailed {
                rule: "jsonc reparse",
            }
        })?;
        let obj = root
            .object_value_or_create()
            .ok_or(AdapterError::LossyWriteBlocked {
                field: BoundedName::new("<root>"),
            })?;
        let mcp = obj
            .object_value_or_create("mcp")
            .ok_or(AdapterError::LossyWriteBlocked {
                field: BoundedName::new("mcp"),
            })?;

        for edit in &plan.edits {
            if let PlannedEdit::InsertNode { pointer, .. } = edit {
                let name = pointer
                    .0
                    .strip_prefix("mcp.")
                    .ok_or(AdapterError::Internal {
                        site: "kilo.pointer",
                    })?;
                // Appending keeps every existing comment and the file's trailing-comma habit
                // (documented behaviour of the CST for appended properties).
                mcp.append(
                    name,
                    json!({ "type": "local", "command": ["placeholder"], "enabled": true }),
                );
            }
        }
        let mut bytes = if has_bom {
            vec![0xEF, 0xBB, 0xBF]
        } else {
            Vec::new()
        };
        bytes.extend_from_slice(root.to_string().as_bytes());
        let only_inserts = plan
            .edits
            .iter()
            .all(|e| matches!(e, PlannedEdit::InsertNode { .. }));
        let shift = if has_bom { 3 } else { 0 };
        let envelope = match append_envelope(text) {
            Some(r) if only_inserts => std::iter::once(r.start + shift..r.end + shift).collect(),
            _ => std::iter::once(0..src.bytes.len()).collect(),
        };
        Ok(Candidate {
            flags: vec![],
            files: vec![CandidateFile {
                source: SourceId(SOURCE.into()),
                bytes,
                envelope,
            }],
        })
    }

    fn verify(
        &self,
        _plan: &PlanOutput,
        reread: &ObservationSet,
    ) -> Result<Verification, AdapterError> {
        let out = KiloAdapter.read(reread)?;
        let ok = matches!(
            out.parse_states.get(&SourceId(SOURCE.into())),
            Some(ParseState::Valid | ParseState::Empty)
        );
        Ok(Verification {
            reread_matches_plan: ok,
            findings: out.warnings,
        })
    }
}
