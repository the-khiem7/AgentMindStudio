//! Adapter for GitHub Copilot Chat in VS Code (placeholder crate). The adapter fills in discovery, parsing, normalization and
//! candidate rendering for this client in a later phase; this crate holds its final name and its allowed
//! dependency edge, which is the adapter API only. Pure: no filesystem, process or network authority.
#![forbid(unsafe_code)]

/// Identifier of the client this adapter will serve.
pub const CLIENT_ID: &str = "copilot-vscode";

/// Contract version this crate is built against.
pub const CONTRACT: ams_adapter_api::ContractVersion = ams_adapter_api::CONTRACT_VERSION;

#[cfg(test)]
mod tests {
    #[test]
    fn placeholder_is_built_against_the_current_contract() {
        assert_eq!(super::CONTRACT, ams_adapter_api::CONTRACT_VERSION);
        assert!(!super::CLIENT_ID.is_empty());
    }
}
