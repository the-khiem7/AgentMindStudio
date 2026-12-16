//! Capability rows (AMS-D11, INV-7, INV-8). A row is data. A missing row means unknown.
use crate::model::{ArtifactKind, ScopeKind, SourceId, SurfaceId};
use serde::{Deserialize, Serialize};

/// Support level vocabulary from the introduction, section 3.3.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Support {
    Supported,
    ReadOnly,
    Unsupported,
    Blocked,
    Unknown,
}

/// Status words of AMS-D20. `Supported` needs the full evidence chain.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Maturity {
    Planned,
    Implemented,
    Verified,
    Supported,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Confidence {
    Verified,
    Compatible,
    Unverified,
    /// Nothing is known; the default, so a row never claims more than its data says.
    #[default]
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Reload {
    None,
    Automatic,
    ReloadWindow,
    RestartClient,
    NewSession,
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Operation {
    AddBinding,
    UpdateBinding,
    DisableBinding,
    RemoveBinding,
    RestoreSnapshot,
}

/// Semver-like range as plain strings; comparison belongs to core (the `semver` crate), not here.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VersionRange {
    pub min: String,
    pub max: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Preservation {
    pub unknown_fields: bool,
    pub credential_bindings: bool,
    pub comments: bool,
}

/// Write side of a row. There is no default: a row without a `write` table is read-only.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WriteDecl {
    pub operations: Vec<Operation>,
    pub verified_client_range: Option<VersionRange>,
    pub schema_confidence: Confidence,
    pub preservation: Preservation,
    /// Ids such as `TST-41` that prove round trip and restore. Empty means not proven.
    pub proof_tests: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CapabilityRow {
    pub surface: SurfaceId,
    pub artifact: ArtifactKind,
    pub scope: ScopeKind,
    pub source: SourceId,
    pub read: Support,
    /// How well the read path is evidenced (AMS-D27): rows of a surface with no install or no
    /// official source stay `unknown`.
    #[serde(default)]
    pub read_confidence: Confidence,
    pub maturity: Maturity,
    pub reload: Reload,
    pub write: Option<WriteDecl>,
    /// Evidence reference such as a fixture manifest id. Free text is not allowed here.
    pub evidence: Vec<String>,
}

/// Lookup result. There is deliberately no `bool` and no `Option<&Row>` at call sites that
/// decide a write: `Unknown` is its own case and must be handled.
#[derive(Debug)]
pub enum Lookup<'r> {
    Known(&'r CapabilityRow),
    Unknown,
}
