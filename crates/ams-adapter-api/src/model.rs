//! Owned data types that cross the adapter boundary. No `std::path::Path`, no file handles.
use crate::ContractVersion;
use crate::capability::CapabilityRow;
use crate::error::SafeWarning;
use crate::tokens::EnvSnapshot;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

macro_rules! id_newtype {
    ($name:ident) => {
        #[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
        #[serde(transparent)]
        pub struct $name(pub String);
    };
}
id_newtype!(AdapterId);
id_newtype!(SurfaceId);
id_newtype!(SourceId);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ArtifactKind {
    McpServer,
    Skill,
    Instruction,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScopeKind {
    User,
    Managed,
    RuntimeState,
    PluginProvided,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Format {
    Json,
    Jsonc,
    Toml,
    MarkdownFrontMatter,
    Markdown,
}

/// Declarative half of an adapter: who it is, which sources it reads, which rows it claims.
/// Loaded from embedded TOML and validated at startup and in CI (AMS-Q13).
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AdapterDescriptor {
    pub id: AdapterId,
    pub harness: String,
    pub contract: ContractVersion,
    pub surfaces: Vec<SurfaceId>,
    pub sources: Vec<SourceDecl>,
    pub rows: Vec<CapabilityRow>,
}

/// One resolved-path template plus the surfaces that consume it (INV-12, INV-36).
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SourceDecl {
    pub id: SourceId,
    /// Token template such as `$CODEX_HOME/config.toml`. Resolved by `tokens::resolve`.
    pub template: String,
    pub format: Format,
    pub consumers: Vec<SurfaceId>,
    pub scope: ScopeKind,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReadState {
    Present,
    NotFound,
    Unreadable,
    TooLarge,
}

/// One source as core observed it. `bytes` is empty unless `state == Present`.
#[derive(Clone, Debug)]
pub struct ObservedSource {
    pub source: SourceId,
    pub state: ReadState,
    pub bytes: Vec<u8>,
    /// SHA-256 computed by core over `bytes` (algorithm choice belongs to SPK-4 / AMS-Q32).
    pub sha256: [u8; 32],
}

#[derive(Clone, Debug)]
pub struct ObservationSet {
    pub sources: Vec<ObservedSource>,
    pub env: EnvSnapshot,
}

impl ObservationSet {
    pub fn get(&self, id: &SourceId) -> Option<&ObservedSource> {
        self.sources.iter().find(|s| &s.source == id)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ParseState {
    Valid,
    Empty,
    Malformed,
    Unreadable,
    NotFound,
    UnsupportedSchema,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Transport {
    Remote { url: String },
    Local { command: String, args: Vec<String> },
}

/// Names only. Values never leave the source bytes (AMS-D6, INV-17).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct CredentialRef {
    pub form: CredentialForm,
    pub name: String,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CredentialForm {
    EnvName,
    InputPlaceholder,
    HeaderTokenRef,
    EnvValueBinding,
}

/// Locates a node inside the native document, for example `mcp.docs` or `mcp_servers.docs`.
/// Opaque to core; only the adapter that produced it interprets it.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct NativePointer(pub String);

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct McpArtifact {
    pub name: String,
    pub source: SourceId,
    pub pointer: NativePointer,
    pub transport: Transport,
    pub enabled: Option<bool>,
    pub credential_refs: Vec<CredentialRef>,
    /// Field names (not values) the adapter does not model. They must survive a round trip (TST-6).
    pub unknown_fields: Vec<String>,
}

#[derive(Clone, Debug, Default)]
pub struct ReadOutput {
    /// One parse state per source the adapter looked at (valid, empty, malformed, ...).
    pub parse_states: BTreeMap<SourceId, ParseState>,
    pub mcp: Vec<McpArtifact>,
    pub warnings: Vec<SafeWarning>,
    pub followups: Vec<FollowUp>,
}

#[derive(Clone, Debug)]
pub struct FollowUp {
    pub source: SourceId,
    pub glob: String,
}

// ---- plan and apply -------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub enum Intent {
    AddBinding {
        artifact: McpArtifactSpec,
    },
    UpdateBinding {
        pointer: NativePointer,
        set_enabled: Option<bool>,
    },
    DisableBinding {
        pointer: NativePointer,
    },
    RemoveBinding {
        pointer: NativePointer,
    },
}

/// Portable structure only. Credential bindings are never part of a spec unless the user
/// explicitly selects a replacement (AMS-D6).
#[derive(Clone, Debug)]
pub struct McpArtifactSpec {
    pub name: String,
    pub transport: Transport,
    pub enabled: Option<bool>,
}

#[derive(Debug)]
pub struct PlanRequest<'a> {
    pub intent: Intent,
    pub base: &'a ObservationSet,
}

/// Declarative description of one edit, independent of the file format.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PlannedEdit {
    InsertNode {
        source: SourceId,
        pointer: NativePointer,
    },
    SetField {
        source: SourceId,
        pointer: NativePointer,
        field: String,
    },
    RemoveNode {
        source: SourceId,
        pointer: NativePointer,
    },
}

#[derive(Clone, Debug)]
pub struct Precondition {
    pub source: SourceId,
    pub sha256: [u8; 32],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Compat {
    Exact,
    Convertible,
    Partial,
    Unsupported,
    Blocked,
}

#[derive(Clone, Debug)]
pub struct PlanOutput {
    pub edits: Vec<PlannedEdit>,
    pub preconditions: Vec<Precondition>,
    pub compat: Compat,
    pub loss: Vec<SafeWarning>,
}

#[derive(Clone, Debug)]
pub struct CandidateFile {
    pub source: SourceId,
    pub bytes: Vec<u8>,
    /// Byte ranges of the ORIGINAL file the edit is allowed to touch. Core diffs original against
    /// `bytes` and rejects the candidate when a changed range falls outside the envelope
    /// (minimal-diff check, TST-41).
    pub envelope: Vec<std::ops::Range<usize>>,
}

#[derive(Clone, Debug)]
pub struct Candidate {
    pub files: Vec<CandidateFile>,
}

#[derive(Clone, Debug)]
pub struct Verification {
    pub reread_matches_plan: bool,
    pub findings: Vec<SafeWarning>,
}
