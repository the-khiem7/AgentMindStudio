//! Adapter for GitHub Copilot CLI: `$COPILOT_HOME/mcp-config.json` (JSON, strict), the personal
//! skill roots and the personal instruction files. Read only, and every row reports `unknown`
//! confidence because no install exists to observe (AMS-D27). Pure: bytes in, data out.
#![forbid(unsafe_code)]

use ams_adapter_api::error::AdapterError;
use ams_adapter_api::markdown::{
    InstructionFlavor, read_markdown_dir, read_markdown_file, read_skill_root,
};
use ams_adapter_api::mcpjson::{CommandShape, Dialect, EnabledField, Layout, read_source};
use ams_adapter_api::model::*;
use ams_adapter_api::tokens::TokenDef;
use ams_adapter_api::{AdapterEntry, Reader};

/// Identifier of the client this adapter serves.
pub const CLIENT_ID: &str = "copilot-cli";

/// Contract version this crate is built against.
pub const CONTRACT: ams_adapter_api::ContractVersion = ams_adapter_api::CONTRACT_VERSION;

/// `$COPILOT_HOME` replaces the whole `.copilot` path (`COPILOT_HOME`), else `.copilot` in the profile.
pub const TOKENS: [TokenDef; 1] = [TokenDef {
    token: "COPILOT_HOME",
    env_var: "COPILOT_HOME",
    default_under: "HOME",
    default_dir: ".copilot",
}];

const DESCRIPTOR_TOML: &str = include_str!("descriptor.toml");

const LAYOUT: Layout = Layout {
    servers_key: "mcpServers",
    command: CommandShape::StringAndArgs,
    env_key: "env",
    enabled: EnabledField::None,
    known: &[
        "type", "url", "command", "args", "env", "headers", "tools", "cwd", "timeout",
    ],
};

/// The one exported function; the wiring crate collects it into the registry.
pub fn register() -> AdapterEntry {
    let descriptor: AdapterDescriptor = match toml_edit::de::from_str(DESCRIPTOR_TOML) {
        Ok(d) => d,
        // A broken embedded descriptor is a build defect; a test asserts it parses.
        Err(_) => AdapterDescriptor {
            id: AdapterId(CLIENT_ID.into()),
            harness: "GitHub Copilot CLI".into(),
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
        tokens: TOKENS.to_vec(),
        reader: Some(Box::new(CopilotCliAdapter)),
        planner: None,
        applier: None,
    }
}

struct CopilotCliAdapter;

impl Reader for CopilotCliAdapter {
    fn read(&self, obs: &ObservationSet) -> Result<ReadOutput, AdapterError> {
        let mut out = ReadOutput::default();
        out.merge(read_source(
            &SourceId("copilot-cli.mcp".into()),
            obs,
            Dialect::Json,
            &LAYOUT,
        ));
        out.merge(read_skill_root(&SourceId("copilot-cli.skills".into()), obs));
        out.merge(read_skill_root(
            &SourceId("copilot-cli.skills.agents".into()),
            obs,
        ));
        out.merge(read_markdown_file(
            &SourceId("copilot-cli.instructions".into()),
            "copilot-instructions.md",
            obs,
            InstructionFlavor::AlwaysOn,
        ));
        out.merge(read_markdown_dir(
            &SourceId("copilot-cli.instructions.dir".into()),
            obs,
            InstructionFlavor::AlwaysOn,
        ));
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ams_adapter_api::capability::Confidence;

    #[test]
    fn descriptor_parses_and_every_row_is_unknown_confidence() {
        let e = register();
        assert_eq!(e.descriptor.contract, ams_adapter_api::CONTRACT_VERSION);
        assert_eq!(e.descriptor.rows.len(), 3);
        assert!(
            e.descriptor
                .rows
                .iter()
                .all(|r| r.read_confidence == Confidence::Unknown)
        );
        assert!(e.planner.is_none() && e.applier.is_none());
    }
}
