//! Adapter for Kiro IDE and Kiro CLI: reads `$KIRO_HOME/settings/mcp.json` (JSON, strict),
//! the skill roots and the steering folder. Both surfaces consume the same user root, so one
//! parse feeds both. Read only: no planner and no applier until the Kiro write rows are proven.
//! Pure: bytes in, data out.
#![forbid(unsafe_code)]

use ams_adapter_api::error::AdapterError;
use ams_adapter_api::markdown::{InstructionFlavor, read_markdown_dir, read_skill_root};
use ams_adapter_api::mcpjson::{CommandShape, Dialect, EnabledField, Layout, read_source};
use ams_adapter_api::model::*;
use ams_adapter_api::tokens::TokenDef;
use ams_adapter_api::{AdapterEntry, Reader};

/// Identifier of the client this adapter serves.
pub const CLIENT_ID: &str = "kiro";

/// Contract version this crate is built against.
pub const CONTRACT: ams_adapter_api::ContractVersion = ams_adapter_api::CONTRACT_VERSION;

/// `$KIRO_HOME`: the `KIRO_HOME` variable, else the `.kiro` folder of the profile.
pub const TOKENS: [TokenDef; 1] = [TokenDef {
    token: "KIRO_HOME",
    env_var: "KIRO_HOME",
    default_under: "HOME",
    default_dir: ".kiro",
}];

const DESCRIPTOR_TOML: &str = include_str!("descriptor.toml");

const LAYOUT: Layout = Layout {
    servers_key: "mcpServers",
    command: CommandShape::StringAndArgs,
    env_key: "env",
    enabled: EnabledField::Disabled,
    known: &[
        "command",
        "args",
        "env",
        "url",
        "headers",
        "oauth",
        "oauthScopes",
        "disabled",
        "autoApprove",
        "disabledTools",
        "timeout",
    ],
};

/// The one exported function; the wiring crate collects it into the registry.
pub fn register() -> AdapterEntry {
    let descriptor: AdapterDescriptor = match toml_edit::de::from_str(DESCRIPTOR_TOML) {
        Ok(d) => d,
        // A broken embedded descriptor is a build defect; a test asserts it parses.
        Err(_) => AdapterDescriptor {
            id: AdapterId(CLIENT_ID.into()),
            harness: "Kiro".into(),
            contract: CONTRACT,
            surfaces: vec![],
            sources: vec![],
            rows: vec![],
            detect: vec![],
        },
    };
    AdapterEntry {
        descriptor,
        tokens: TOKENS.to_vec(),
        reader: Some(Box::new(KiroAdapter)),
        planner: None,
        applier: None,
    }
}

struct KiroAdapter;

impl Reader for KiroAdapter {
    fn read(&self, obs: &ObservationSet) -> Result<ReadOutput, AdapterError> {
        let mut out = ReadOutput::default();
        out.merge(read_source(
            &SourceId("kiro.mcp".into()),
            obs,
            Dialect::Json,
            &LAYOUT,
        ));
        out.merge(read_skill_root(&SourceId("kiro.skills".into()), obs));
        out.merge(read_skill_root(&SourceId("kiro.skills.agents".into()), obs));
        out.merge(read_markdown_dir(
            &SourceId("kiro.steering".into()),
            obs,
            InstructionFlavor::Kiro,
        ));
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn descriptor_parses_and_is_built_against_the_current_contract() {
        let e = register();
        assert_eq!(e.descriptor.contract, ams_adapter_api::CONTRACT_VERSION);
        assert_eq!(e.descriptor.id.0, "kiro");
        assert_eq!(e.descriptor.rows.len(), 6);
        assert_eq!(e.descriptor.sources.len(), 4);
        assert_eq!(e.descriptor.detect.len(), 2);
        assert!(e.planner.is_none() && e.applier.is_none());
    }
}
