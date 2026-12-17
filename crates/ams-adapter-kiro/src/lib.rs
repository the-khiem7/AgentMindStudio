//! Adapter for Kiro IDE and Kiro CLI: reads `$KIRO_HOME/settings/mcp.json` (JSON, strict),
//! the skill roots and the steering folder. Both surfaces consume the same user root, so one
//! parse feeds both. The MCP source also has a planner and an applier (jsonc-parser CST edits over
//! the strict JSON file); the skill and steering sources are read only. Pure: bytes in, data out.
#![forbid(unsafe_code)]

mod write;

use ams_adapter_api::error::AdapterError;
use ams_adapter_api::markdown::{InstructionFlavor, read_markdown_dir, read_skill_root};
use ams_adapter_api::mcpjson::{CommandShape, Dialect, EnabledField, Layout, read_source};
use ams_adapter_api::model::*;
use ams_adapter_api::tokens::TokenDef;
use ams_adapter_api::{AdapterEntry, Applier, Planner, Reader};
use jsonc_parser::ParseOptions;

pub(crate) const SOURCE: &str = "kiro.mcp";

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
            skill_writes: vec![],
            mcp_facts: None,
        },
    };
    AdapterEntry {
        descriptor,
        tokens: TOKENS.to_vec(),
        reader: Some(Box::new(KiroAdapter)),
        planner: Some(Box::new(KiroAdapter)),
        applier: Some(Box::new(KiroAdapter)),
    }
}

pub(crate) struct KiroAdapter;

impl Reader for KiroAdapter {
    fn read(&self, obs: &ObservationSet) -> Result<ReadOutput, AdapterError> {
        let mut out = ReadOutput::default();
        out.merge(read_source(
            &SourceId(SOURCE.into()),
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

impl Planner for KiroAdapter {
    fn plan(&self, req: &PlanRequest<'_>) -> Result<PlanOutput, AdapterError> {
        self.plan_write(req)
    }
}

impl Applier for KiroAdapter {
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
        assert_eq!(e.descriptor.id.0, "kiro");
        assert_eq!(e.descriptor.rows.len(), 6);
        assert_eq!(e.descriptor.sources.len(), 4);
        assert_eq!(e.descriptor.detect.len(), 2);
        assert!(e.planner.is_some() && e.applier.is_some());
    }
}
