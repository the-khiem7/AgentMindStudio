//! The normalized inventory (sourcecode 1.3): installation facts are in the registry, this module
//! holds Source (resolved path with consumers), Layer, Artifact (`Item`), Alias and relation data
//! that the UI and the store read. Everything here is already redacted: URLs, command lines,
//! descriptions and titles are `RedactedText`, credential values never enter the model, and
//! credential references are names only (INV-17, INV-18).
use ams_adapter_api::capability::Confidence;
use ams_adapter_api::error::ErrorCode;
use ams_adapter_api::model::{
    Activation, AdapterId, ArtifactNote, CredentialRef, Format, ParseState, ReadState, ScopeKind,
    SourceId, SourceShape, SurfaceId,
};
use ams_adapter_api::tokens::Origin;

use crate::fingerprint::{Quality, Unfingerprintable};
use crate::redact::RedactedText;

/// Which kind of layer a source belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum LayerKind {
    /// The client's own user root.
    User,
    /// A root the user added (AMS-D3); closer than the user layer.
    Custom,
}

/// A layer keeps its identity: layers are never flattened (introduction 5.1).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Layer {
    pub name: String,
    pub kind: LayerKind,
    /// Higher is closer. The user layer is 0.
    pub rank: u8,
}

impl Layer {
    pub fn user() -> Self {
        Self {
            name: "user".into(),
            kind: LayerKind::User,
            rank: 0,
        }
    }
}

/// One surface that reads a source.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Consumer {
    pub adapter: AdapterId,
    pub surface: SurfaceId,
    /// The adapter's own id for the source.
    pub decl: SourceId,
}

/// A resolved path with every consumer attached (INV-36, INV-12).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Source {
    /// Case-folded dedupe key of the resolved path.
    pub key: String,
    pub path: String,
    /// The same path with a token prefix (`$HOME/...`) for display, when a token base matches.
    pub token_path: Option<String>,
    /// `Default`, or the name (never the value) of the variable that overrode the location.
    pub origin: Origin,
    pub shape: SourceShape,
    pub format: Format,
    pub scope: ScopeKind,
    pub layer: Layer,
    pub consumers: Vec<Consumer>,
    pub state: ParseState,
    /// The file or folder is a link or reparse point: shown read-only (AMS-D38).
    pub linked: bool,
    /// How reading the source ended (a folder source is Present when the folder was listed).
    pub read_state: ReadState,
    /// Bytes read: the file length, or the sum of the entry lengths of a folder source.
    pub byte_length: Option<u64>,
    /// SHA-256 of the file as read, lower-case hex. A folder source holds the digest of its entry
    /// names and entry digests, in name order.
    pub sha256: Option<String>,
    pub notes: Vec<ArtifactNote>,
    /// Paths of the other config files of the same target when the state is `Ambiguous`.
    pub ambiguous_with: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ItemId(pub u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum ItemKind {
    Mcp,
    Skill,
    Instruction,
}

/// Who owns the content (introduction 3.5 rule 4).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ownership {
    User,
    Managed,
    RuntimeState,
    PluginProvided,
}

impl From<ScopeKind> for Ownership {
    fn from(s: ScopeKind) -> Self {
        match s {
            ScopeKind::User => Self::User,
            ScopeKind::Managed => Self::Managed,
            ScopeKind::RuntimeState => Self::RuntimeState,
            ScopeKind::PluginProvided => Self::PluginProvided,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TransportKind {
    Remote,
    Local,
}

/// Fingerprint of an MCP endpoint (AMS-D39). Only version, quality and hash are kept: the
/// canonical text can hold a path or an argument and stays inside the core.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FingerprintView {
    Computed {
        version: u8,
        quality: Quality,
        hash: String,
    },
    Unfingerprintable(Unfingerprintable),
}

impl FingerprintView {
    /// `(version, quality, hash)` when two items can be compared by endpoint.
    pub fn identity(&self) -> Option<(u8, Quality, &str)> {
        match self {
            Self::Computed {
                version,
                quality,
                hash,
            } => Some((*version, *quality, hash)),
            Self::Unfingerprintable(_) => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct McpView {
    pub transport: TransportKind,
    /// Redacted URL of a remote server.
    pub endpoint: Option<RedactedText>,
    /// Redacted command of a local server.
    pub command: Option<RedactedText>,
    /// Redacted arguments: credential-looking values are replaced.
    pub args: Vec<RedactedText>,
    /// `None` when the client has no such flag or the file does not state it.
    pub enabled: Option<bool>,
    /// Reference names only, with the form noted (TST-10).
    pub credential_refs: Vec<CredentialRef>,
    pub unknown_fields: Vec<String>,
    pub fingerprint: FingerprintView,
    /// The URL carried `user:password@`; the value was dropped.
    pub credential_in_url: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SkillView {
    pub name: Option<RedactedText>,
    pub dir_name: RedactedText,
    pub description: Option<RedactedText>,
    pub unknown_fields: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InstructionView {
    pub title: RedactedText,
    pub activation: Activation,
    pub precedence: Option<u32>,
    pub selected: Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ItemBody {
    Mcp(McpView),
    Skill(SkillView),
    Instruction(InstructionView),
}

/// Whether an item is the one a surface uses (effective-layer analysis).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Visibility {
    Effective,
    /// A closer layer defines the same name; this one stays visible but is not used.
    Shadowed {
        by: ItemId,
    },
    /// More than one candidate and no documented winner: nothing is invented (TST-16).
    Contested,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SurfaceVisibility {
    pub surface: SurfaceId,
    pub visibility: Visibility,
}

/// One MCP server, skill or instruction file with its provenance.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    pub id: ItemId,
    pub kind: ItemKind,
    pub name: String,
    /// Index into `Inventory::sources`.
    pub source: usize,
    /// Path of the file that holds the item.
    pub path: String,
    pub entry: String,
    pub adapters: Vec<AdapterId>,
    pub surfaces: Vec<SurfaceId>,
    pub layer: Layer,
    pub scope: ScopeKind,
    pub ownership: Ownership,
    /// The lowest read confidence among the rows of the consuming surfaces.
    pub confidence: Confidence,
    pub state: ParseState,
    pub notes: Vec<ArtifactNote>,
    pub linked: bool,
    /// Never writable here: linked sources and every instruction (INV-8, AMS-D38).
    pub read_only: bool,
    /// SHA-256 of the file that holds the item, lower-case hex.
    pub content_hash: Option<String>,
    pub body: ItemBody,
    pub visibility: Vec<SurfaceVisibility>,
}

/// Relations between items (introduction 3.2, 3.3). They describe and never merge (AMS-D8).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum RelationKind {
    /// Same name, same endpoint fingerprint.
    SameLogical,
    /// Same name, different endpoint (or different skill content).
    NameCollision,
    /// Different names, same endpoint fingerprint.
    LinkedAliasCandidate,
    /// On top of an alias or same-logical pair: the credential reference names differ.
    /// Values are never compared or shown (TST-5).
    CredentialBindingsDiffer,
    /// Same skill name and same content in two places.
    PossibleDuplicate,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Relation {
    pub kind: RelationKind,
    pub a: ItemId,
    pub b: ItemId,
}

/// Codes of the read service: adapter codes pass through, the rest are `AMS-CORE-NNN`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum DiagCode {
    Adapter(ErrorCode),
    PathUnresolved,
    OutsideDeclaredRoots,
    EntryLimit,
    FollowupRejected,
    AdapterFailed,
    Cancelled,
    SourceTooLarge,
}

impl DiagCode {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Adapter(c) => c.as_str(),
            Self::PathUnresolved => "AMS-CORE-001",
            Self::OutsideDeclaredRoots => "AMS-CORE-002",
            Self::EntryLimit => "AMS-CORE-003",
            Self::FollowupRejected => "AMS-CORE-004",
            Self::AdapterFailed => "AMS-CORE-005",
            Self::Cancelled => "AMS-CORE-006",
            Self::SourceTooLarge => "AMS-CORE-007",
        }
    }
}

/// A finding about one source or adapter. It holds a stable code, ids and a path, and never any
/// text of a file (INV-13, INV-33).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Diagnostic {
    pub code: DiagCode,
    pub adapter: Option<AdapterId>,
    pub decl: Option<SourceId>,
    pub path: Option<String>,
    pub entry: String,
    /// 1-based line and column from the parser, when it gave one.
    pub position: Option<(u32, u32)>,
}

/// The result of a scan.
#[derive(Clone, Debug, Default)]
pub struct Inventory {
    pub sources: Vec<Source>,
    pub items: Vec<Item>,
    pub relations: Vec<Relation>,
    pub diagnostics: Vec<Diagnostic>,
}

impl Inventory {
    pub fn item(&self, id: ItemId) -> Option<&Item> {
        self.items.get(id.0 as usize)
    }

    pub fn items_of(&self, kind: ItemKind) -> impl Iterator<Item = &Item> {
        self.items.iter().filter(move |i| i.kind == kind)
    }

    /// The first item of a kind with this name (tests and detail views).
    pub fn find(&self, kind: ItemKind, name: &str) -> Option<&Item> {
        self.items_of(kind).find(|i| i.name == name)
    }

    pub fn relations_of(&self, kind: RelationKind) -> impl Iterator<Item = &Relation> {
        self.relations.iter().filter(move |r| r.kind == kind)
    }
}

/// Order of confidence values, lowest first.
pub fn confidence_rank(c: Confidence) -> u8 {
    match c {
        Confidence::Unknown => 0,
        Confidence::Unverified => 1,
        Confidence::Compatible => 2,
        Confidence::Verified => 3,
    }
}
