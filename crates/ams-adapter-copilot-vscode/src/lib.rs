//! Adapter for GitHub Copilot in VS Code: the default-profile `mcp.json` (JSONC), the profile
//! candidates found through `storage.json`, the personal skill roots and the profile `prompts`
//! folder. The active profile is never guessed (AMS-Q19): every candidate is listed and the
//! source carries an `ActiveProfileUnknown` note. Read only. Pure: bytes in, data out.
#![forbid(unsafe_code)]

use ams_adapter_api::error::AdapterError;
use ams_adapter_api::markdown::{
    InstructionFlavor, parse_instruction, read_markdown_dir, read_skill_root,
};
use ams_adapter_api::mcpjson::{
    CommandShape, Dialect, EnabledField, Json, Layout, parse, read_observed, read_source,
};
use ams_adapter_api::model::*;
use ams_adapter_api::{AdapterEntry, Reader};

/// Identifier of the client this adapter serves.
pub const CLIENT_ID: &str = "copilot-vscode";

/// Contract version this crate is built against.
pub const CONTRACT: ams_adapter_api::ContractVersion = ams_adapter_api::CONTRACT_VERSION;

const DESCRIPTOR_TOML: &str = include_str!("descriptor.toml");
const MCP: &str = "copilot-vscode.mcp";
const PROFILES: &str = "copilot-vscode.profiles";
const INSTRUCTIONS: &str = "copilot-vscode.instructions";

const LAYOUT: Layout = Layout {
    servers_key: "servers",
    command: CommandShape::StringAndArgs,
    env_key: "env",
    enabled: EnabledField::None,
    known: &[
        "type", "url", "headers", "command", "args", "env", "envFile", "gallery", "version",
    ],
};

/// The one exported function; the wiring crate collects it into the registry.
pub fn register() -> AdapterEntry {
    let descriptor: AdapterDescriptor = match toml_edit::de::from_str(DESCRIPTOR_TOML) {
        Ok(d) => d,
        // A broken embedded descriptor is a build defect; a test asserts it parses.
        Err(_) => AdapterDescriptor {
            id: AdapterId(CLIENT_ID.into()),
            harness: "GitHub Copilot in VS Code".into(),
            contract: CONTRACT,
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
        tokens: Vec::new(),
        reader: Some(Box::new(CopilotVsCodeAdapter)),
        planner: None,
        applier: None,
    }
}

struct CopilotVsCodeAdapter;

/// Profile folder names listed in `userDataProfiles[].location`. Only the `location` member is
/// read; names and every other member stay unread.
fn profile_locations(root: &Json) -> Vec<String> {
    root.get("userDataProfiles")
        .and_then(Json::as_arr)
        .map(|a| {
            a.iter()
                .filter_map(|p| p.get("location").and_then(Json::as_str))
                // a location is one folder name: anything else could climb out of the root
                .filter(|l| {
                    !l.is_empty() && !l.contains(['/', '\\', ':']) && *l != "." && *l != ".."
                })
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default()
}

impl Reader for CopilotVsCodeAdapter {
    fn read(&self, obs: &ObservationSet) -> Result<ReadOutput, AdapterError> {
        let mut out = ReadOutput::default();
        let mcp = SourceId(MCP.into());
        out.merge(read_source(&mcp, obs, Dialect::Jsonc, &LAYOUT));
        out.merge(read_skill_root(
            &SourceId("copilot-vscode.skills".into()),
            obs,
        ));
        out.merge(read_skill_root(
            &SourceId("copilot-vscode.skills.claude".into()),
            obs,
        ));
        out.merge(read_skill_root(
            &SourceId("copilot-vscode.skills.agents".into()),
            obs,
        ));
        out.merge(read_markdown_dir(
            &SourceId(INSTRUCTIONS.into()),
            obs,
            InstructionFlavor::CopilotVsCode,
        ));

        // Profile candidates found by listing the profile folders: files are read as candidates
        // only, and the user data folder is listed, never guessed from the default profile.
        out.followups.push(FollowUp {
            source: mcp.clone(),
            glob: "profiles/*/mcp.json".into(),
        });
        out.followups.push(FollowUp {
            source: mcp.clone(),
            glob: "profiles/*/prompts/*.instructions.md".into(),
        });

        // Profile candidates from the metadata: Every follow-up is relative to the folder of `mcp`\n        // (the user data folder), so the profile prompts folders hang off the same base.
        let profiles = SourceId(PROFILES.into());
        let Some(p) = obs.get(&profiles) else {
            return Ok(out);
        };
        let note = |out: &mut ReadOutput, n| {
            out.notes.push(SourceNote {
                source: profiles.clone(),
                entry: String::new(),
                note: n,
            })
        };
        match p.state {
            ReadState::NotFound => {
                out.parse_states.insert(profiles, ParseState::NotFound);
            }
            ReadState::Unreadable | ReadState::TooLarge => {
                out.parse_states
                    .insert(profiles.clone(), ParseState::Unreadable);
                note(&mut out, ArtifactNote::ActiveProfileUnknown);
            }
            ReadState::Present => match parse(&p.bytes, Dialect::Json) {
                Ok(Some(root)) => {
                    out.parse_states.insert(profiles.clone(), ParseState::Valid);
                    let locations = profile_locations(&root);
                    if !locations.is_empty() {
                        note(&mut out, ArtifactNote::ActiveProfileUnknown);
                    }
                    for l in locations {
                        out.followups.push(FollowUp {
                            source: mcp.clone(),
                            glob: format!("profiles/{l}/mcp.json"),
                        });
                        out.followups.push(FollowUp {
                            source: mcp.clone(),
                            glob: format!("profiles/{l}/prompts/*.instructions.md"),
                        });
                    }
                }
                Ok(None) => {
                    out.parse_states.insert(profiles, ParseState::Empty);
                }
                Err(_) => {
                    out.parse_states
                        .insert(profiles.clone(), ParseState::Malformed);
                    note(&mut out, ArtifactNote::ActiveProfileUnknown);
                }
            },
        }
        Ok(out)
    }

    fn read_followup(
        &self,
        first: &ReadOutput,
        more: &ObservationSet,
    ) -> Result<ReadOutput, AdapterError> {
        let mut out = ReadOutput::default();
        for o in &more.sources {
            let Some(f) = o.followup.and_then(|i| first.followups.get(i)) else {
                continue;
            };
            if f.glob.ends_with("/mcp.json") {
                if o.state == ReadState::NotFound {
                    out.entry_states.push(EntryState {
                        source: o.source.clone(),
                        entry: o.entry.clone(),
                        state: ParseState::NotFound,
                    });
                    out.notes.push(SourceNote {
                        source: o.source.clone(),
                        entry: o.entry.clone(),
                        note: ArtifactNote::ProfileWithoutOwnFile,
                    });
                } else {
                    out.merge(read_observed(&o.source, o, Dialect::Jsonc, &LAYOUT));
                }
            } else {
                let title = o.entry.rsplit('/').next().unwrap_or(&o.entry);
                out.instructions.push(parse_instruction(
                    &o.source,
                    title,
                    o,
                    InstructionFlavor::CopilotVsCode,
                ));
            }
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ams_adapter_api::capability::Confidence;

    #[test]
    fn descriptor_parses_and_only_the_mcp_row_has_evidence() {
        let e = register();
        assert_eq!(e.descriptor.contract, ams_adapter_api::CONTRACT_VERSION);
        assert_eq!(e.descriptor.rows.len(), 3);
        let unknown = e
            .descriptor
            .rows
            .iter()
            .filter(|r| r.read_confidence == Confidence::Unknown)
            .count();
        assert_eq!(unknown, 2);
    }

    #[test]
    fn profile_locations_reject_path_like_values() {
        let up = format!("{}{}x", "..", "/");
        let doc = format!(
            r#"{{"userDataProfiles":[{{"location":"-1a2b"}},{{"location":"{up}"}},{{"location":"a/b"}}]}}"#
        );
        let root = parse(doc.as_bytes(), Dialect::Json).unwrap().unwrap();
        assert_eq!(profile_locations(&root), ["-1a2b"]);
    }
}
