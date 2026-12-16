//! Adapter B: Kilo, JSONC source with a top-level `mcp` object, edited through the jsonc-parser CST.
//! Field names are illustrative until SPK-7.
//! The CST calls used here compile against jsonc-parser 0.34.2 (SPK-5 proof P5-1).
#![forbid(unsafe_code)]

use ams_adapter_api::error::{
    AdapterError, BoundedName, ErrorCode, ParseDiag, SafeWarning, line_col,
};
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
        },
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

impl Reader for KiloAdapter {
    fn read_followup(
        &self,
        _first: &ReadOutput,
        more: &ObservationSet,
    ) -> Result<ReadOutput, AdapterError> {
        // One parse state per instruction file core resolved; the bodies stay bytes-in, bytes-out.
        let mut out = ReadOutput::default();
        for s in &more.sources {
            let st = match s.state {
                ReadState::NotFound => ParseState::NotFound,
                ReadState::Unreadable | ReadState::TooLarge => ParseState::Unreadable,
                ReadState::Present if s.bytes.iter().all(u8::is_ascii_whitespace) => {
                    ParseState::Empty
                }
                ReadState::Present => ParseState::Valid,
            };
            out.parse_states.insert(s.source.clone(), st);
        }
        Ok(out)
    }

    fn read(&self, obs: &ObservationSet) -> Result<ReadOutput, AdapterError> {
        let mut out = ReadOutput::default();
        let id = SourceId(SOURCE.into());
        let Some(src) = obs.get(&id) else {
            return Ok(out);
        };
        if src.state != ReadState::Present {
            out.parse_states.insert(
                id,
                if src.state == ReadState::NotFound {
                    ParseState::NotFound
                } else {
                    ParseState::Unreadable
                },
            );
            return Ok(out);
        }
        let body = src
            .bytes
            .strip_prefix(&[0xEF, 0xBB, 0xBF])
            .unwrap_or(&src.bytes);
        let Ok(text) = std::str::from_utf8(body) else {
            out.parse_states.insert(id, ParseState::Malformed);
            return Ok(out);
        };
        if text.trim().is_empty() {
            out.parse_states.insert(id, ParseState::Empty);
            return Ok(out);
        }

        // Keep `root` alive for the whole function: dropping it invalidates descendant nodes
        // (documented warning on CstRootNode::parse).
        let root = match CstRootNode::parse(text, &strict_jsonc()) {
            Ok(r) => r,
            Err(e) => {
                // Do not format `e`; take its byte offset only.
                let (line, column) = line_col(text, e.range().start);
                out.warnings.push(SafeWarning {
                    code: ErrorCode::SourceMalformed,
                    subject: None,
                    diag: Some(ParseDiag {
                        line,
                        column,
                        kind: "jsonc syntax",
                    }),
                });
                out.parse_states.insert(id, ParseState::Malformed);
                return Ok(out);
            }
        };
        out.parse_states.insert(id.clone(), ParseState::Valid);

        let Some(obj) = root.object_value() else {
            return Ok(out);
        };
        // Instruction references are only nameable after reading: hand them to core as follow-ups.
        // Core resolves each glob with its own bounded discovery and calls `read_followup`.
        if let Some(list) = obj.array_value("instructions") {
            for e in list.elements() {
                if let Some(glob) = e.as_string_lit().and_then(|s| s.decoded_value().ok()) {
                    out.followups.push(FollowUp {
                        source: id.clone(),
                        glob,
                    });
                }
            }
        }
        let Some(mcp) = obj.object_value("mcp") else {
            return Ok(out);
        };
        for prop in mcp.properties() {
            let Some(name) = prop.name().and_then(|n| n.decoded_value().ok()) else {
                continue;
            };
            let Some(entry) = prop.object_value() else {
                continue;
            };
            let kind = entry
                .get("type")
                .and_then(|p| p.value())
                .and_then(|v| v.as_string_lit())
                .and_then(|s| s.decoded_value().ok());
            let transport = match kind.as_deref() {
                Some("remote") => Transport::Remote {
                    url: entry
                        .get("url")
                        .and_then(|p| p.value())
                        .and_then(|v| v.as_string_lit())
                        .and_then(|s| s.decoded_value().ok())
                        .unwrap_or_default(),
                },
                _ => {
                    // Kilo local: one command ARRAY. First element is the command, the rest are args.
                    let mut parts: Vec<String> = entry
                        .array_value("command")
                        .map(|a| {
                            a.elements()
                                .into_iter()
                                .filter_map(|e| {
                                    e.as_string_lit().and_then(|s| s.decoded_value().ok())
                                })
                                .collect()
                        })
                        .unwrap_or_default();
                    let command = if parts.is_empty() {
                        String::new()
                    } else {
                        parts.remove(0)
                    };
                    Transport::Local {
                        command,
                        args: parts,
                    }
                }
            };
            // credentials: names of the `environment` map and of `headers`, never values
            let mut creds: Vec<CredentialRef> = Vec::new();
            if let Some(env) = entry.object_value("environment") {
                for p in env.properties() {
                    if let Some(n) = p.name().and_then(|n| n.decoded_value().ok()) {
                        creds.push(CredentialRef {
                            form: CredentialForm::EnvValueBinding,
                            name: n,
                        });
                    }
                }
            }
            if let Some(h) = entry.object_value("headers") {
                for p in h.properties() {
                    if let Some(n) = p.name().and_then(|n| n.decoded_value().ok()) {
                        creds.push(CredentialRef {
                            form: CredentialForm::HeaderTokenRef,
                            name: n,
                        });
                    }
                }
            }
            creds.sort();
            const KNOWN: [&str; 6] = [
                "type",
                "url",
                "command",
                "environment",
                "headers",
                "enabled",
            ];
            let unknown = entry
                .properties()
                .into_iter()
                .filter_map(|p| p.name().and_then(|n| n.decoded_value().ok()))
                .filter(|k| !KNOWN.contains(&k.as_str()))
                .collect();
            out.mcp.push(McpArtifact {
                name: name.clone(),
                source: id.clone(),
                pointer: NativePointer(format!("mcp.{name}")),
                transport,
                enabled: entry
                    .get("enabled")
                    .and_then(|p| p.value())
                    .and_then(|v| v.as_boolean_lit())
                    .map(|b| b.value()),
                credential_refs: creds,
                unknown_fields: unknown,
            });
        }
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
        let ok = out.parse_states.get(&SourceId(SOURCE.into())) == Some(&ParseState::Valid);
        Ok(Verification {
            reread_matches_plan: ok,
            findings: out.warnings,
        })
    }
}
