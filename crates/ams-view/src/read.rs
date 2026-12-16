//! Read-only view models of Phase 1: everything the Overview, Clients, Inventory, Coverage, detail,
//! raw and Settings screens and the About dialog show.
//!
//! Every text field is a [`SafeText`]. A credential value has no text form at all: a
//! [`CredentialBinding`] carries the binding name and a [`RedactedValue`], which can only say that a
//! value exists and is hidden (INV-17, INV-18, A11Y-4). A secret therefore cannot reach a Slint
//! `string` property through these types.

use crate::{ItemKey, SafeText};

/// The five surfaces, in the column order of the Coverage matrix.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ClientId {
    CopilotCli,
    CopilotVsCode,
    Codex,
    Kiro,
    Kilo,
}

impl ClientId {
    /// The five surfaces in matrix column order.
    pub const ALL: [ClientId; 5] = [
        ClientId::CopilotCli,
        ClientId::CopilotVsCode,
        ClientId::Codex,
        ClientId::Kiro,
        ClientId::Kilo,
    ];

    /// The name shown to users.
    pub fn label(self) -> &'static str {
        match self {
            ClientId::CopilotCli => "Copilot CLI",
            ClientId::CopilotVsCode => "Copilot VS Code",
            ClientId::Codex => "Codex",
            ClientId::Kiro => "Kiro",
            ClientId::Kilo => "Kilo",
        }
    }

    /// Position in [`ClientId::ALL`].
    pub fn index(self) -> usize {
        Self::ALL.iter().position(|c| *c == self).unwrap_or(0)
    }
}

/// Artifact families of the Inventory and Coverage screens.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ArtifactKind {
    #[default]
    Mcp,
    Skill,
    Instruction,
}

impl ArtifactKind {
    pub const ALL: [ArtifactKind; 3] = [
        ArtifactKind::Mcp,
        ArtifactKind::Skill,
        ArtifactKind::Instruction,
    ];

    pub fn label(self) -> &'static str {
        match self {
            ArtifactKind::Mcp => "MCP servers",
            ArtifactKind::Skill => "Skills",
            ArtifactKind::Instruction => "Instructions",
        }
    }
}

/// Status vocabulary of one surface (introduction, section 3.3).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Health {
    Ready,
    NotConfigured,
    Partial,
    Unverified,
    Blocked,
    NotDetected,
}

/// Whether the surface was found. `Ambiguous` is two config sources for one target (AMS-D29).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Detection {
    Detected,
    NotDetected,
    Ambiguous,
}

/// How far an adapter's reading of a source is trusted (AMS-D27).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Confidence {
    Verified,
    Unverified,
    Unknown,
}

impl Confidence {
    pub fn label(self) -> &'static str {
        match self {
            Confidence::Verified => "verified",
            Confidence::Unverified => "unverified",
            Confidence::Unknown => "unknown",
        }
    }
}

/// Where a layer sits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope {
    User,
    Managed,
    Project,
}

impl Scope {
    pub fn label(self) -> &'static str {
        match self {
            Scope::User => "user layer",
            Scope::Managed => "managed layer",
            Scope::Project => "project layer",
        }
    }
}

/// Who owns the content of a source.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ownership {
    You,
    Organization,
    Client,
}

impl Ownership {
    pub fn label(self) -> &'static str {
        match self {
            Ownership::You => "you",
            Ownership::Organization => "organization",
            Ownership::Client => "the client",
        }
    }
}

/// Parse result of one source.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParseState {
    Valid,
    Warning,
    Invalid,
    NotFound,
}

impl ParseState {
    pub fn label(self) -> &'static str {
        match self {
            ParseState::Valid => "valid",
            ParseState::Warning => "parsed with warnings",
            ParseState::Invalid => "cannot be parsed",
            ParseState::NotFound => "not found",
        }
    }
}

/// The six Coverage states (FLOW-2). Each is drawn as glyph, word and accessible name.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CoverageState {
    Present,
    Missing,
    LinkedAlias,
    Conflict,
    Incompatible,
    IntentionalOverride,
}

/// Whether the data still matches the files on disk.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Freshness {
    Fresh,
    /// A source changed after the last scan (FLOW-15). The page says so and offers a rescan.
    Stale,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Severity {
    Info,
    Warning,
    Blocked,
}

/// One metadata-only finding about one source. It never carries file content (FLOW-1).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceDiagnostic {
    /// Tokenized path such as `$CODEX_HOME/config.toml`.
    pub source: SafeText,
    pub severity: Severity,
    /// Catalogue code such as `AMS-ADP-012`.
    pub code: &'static str,
    pub message: SafeText,
}

/// One global layer of a client, nearest to the client first.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LayerView {
    pub key: ItemKey,
    pub name: SafeText,
    /// Tokenized path, never a resolved user path.
    pub path: SafeText,
    pub format: SafeText,
    pub scope: Scope,
    pub ownership: Ownership,
    pub writable: bool,
    pub reload: SafeText,
    pub parse: ParseState,
    pub consumers: SafeText,
    pub confidence: Confidence,
    /// A higher-precedence layer defines the same item (effective view).
    pub shadowed: bool,
    pub diagnostics: Vec<SourceDiagnostic>,
}

/// One surface with its detection state, confidence and layers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClientView {
    pub id: ClientId,
    pub name: SafeText,
    pub harness: SafeText,
    pub detection: Detection,
    pub health: Health,
    pub confidence: Confidence,
    pub version_note: SafeText,
    pub evidence: SafeText,
    pub note: SafeText,
    pub layers: Vec<LayerView>,
}

/// Overview and Clients screens.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClientsView {
    pub generation: u64,
    pub freshness: Freshness,
    /// False before the first scan: the Overview lists the places that will be read.
    pub scanned: bool,
    /// The known global locations a scan reads (FLOW-1).
    pub locations: Vec<SafeText>,
    pub clients: Vec<ClientView>,
    pub diagnostics: Vec<SourceDiagnostic>,
}

impl ClientsView {
    /// Counts for the banner: ready, warning, not detected.
    pub fn health_counts(&self) -> (usize, usize, usize) {
        let ready = self
            .clients
            .iter()
            .filter(|c| c.health == Health::Ready)
            .count();
        let none = self
            .clients
            .iter()
            .filter(|c| c.health == Health::NotDetected)
            .count();
        (ready, self.clients.len().saturating_sub(ready + none), none)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NodeKind {
    Group,
    Logical,
    Binding,
}

/// One row of the inventory tree, flattened with its depth. The UI shows source path, scope,
/// ownership and adapter confidence for every item (Phase 1 exit criterion).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InventoryNode {
    pub key: ItemKey,
    pub depth: u8,
    pub kind: NodeKind,
    pub label: SafeText,
    pub status: SafeText,
    pub expandable: bool,
    pub expanded: bool,
    pub client: Option<ClientId>,
    pub source_path: SafeText,
    pub scope: Scope,
    pub ownership: Ownership,
    pub confidence: Confidence,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InventoryTree {
    pub generation: u64,
    pub freshness: Freshness,
    pub kind: ArtifactKind,
    pub nodes: Vec<InventoryNode>,
}

/// Filter of the inventory list. Names and ids only: user input never reaches a path.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct InventoryQuery {
    pub text: String,
    pub client: Option<ClientId>,
}

/// A value that exists and is hidden. It has no text and no way to read the value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RedactedValue(());

impl RedactedValue {
    /// What a screen reader says for any hidden value (A11Y-4).
    pub const LABEL: &'static str = "Redacted value";

    pub const fn hidden() -> Self {
        RedactedValue(())
    }

    pub const fn label(self) -> &'static str {
        Self::LABEL
    }
}

/// A credential binding: the non-secret name and a hidden value. `differs` is the separate
/// "binding differs" indicator (FR-COV-3), not part of the structural state.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CredentialBinding {
    pub name: SafeText,
    pub client: Option<ClientId>,
    pub value: RedactedValue,
    pub differs: bool,
}

/// A labelled line of the structured detail.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DetailField {
    pub name: SafeText,
    pub value: SafeText,
    /// Draw the value in the monospace face (paths, commands, endpoints).
    pub mono: bool,
}

/// Structured detail of one inventory item.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ItemDetail {
    pub key: ItemKey,
    pub title: SafeText,
    pub kind: ArtifactKind,
    pub state: Option<CoverageState>,
    pub fields: Vec<DetailField>,
    pub credentials: Vec<CredentialBinding>,
    pub source_path: SafeText,
    pub scope: Scope,
    pub ownership: Ownership,
    pub confidence: Confidence,
    pub diagnostics: Vec<SourceDiagnostic>,
    pub has_raw: bool,
}

/// The redacted raw text of one source. Read only in Phase 1: there is no edit field and no save.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RawView {
    pub key: ItemKey,
    pub title: SafeText,
    pub source_path: SafeText,
    pub text: SafeText,
    pub line_count: u32,
    /// The source was longer than the read limit and is shown cut (INV-25).
    pub truncated: bool,
    pub confidence: Confidence,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CoverageCell {
    pub state: CoverageState,
    /// Accessible description and tooltip: alias name, credential note.
    pub detail: SafeText,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CoverageRowView {
    pub key: ItemKey,
    pub label: SafeText,
    pub sub: SafeText,
    pub credential_differs: bool,
    /// One cell per client, in [`ClientId::ALL`] order.
    pub cells: [CoverageCell; 5],
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CoverageView {
    pub generation: u64,
    pub freshness: Freshness,
    pub kind: ArtifactKind,
    pub rows: Vec<CoverageRowView>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    ReadOnly,
    Standard,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Theme {
    System,
    Light,
    Dark,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CustomFolder {
    pub id: ItemKey,
    pub display: SafeText,
    pub status: SafeText,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SettingsView {
    pub mode: Mode,
    pub theme: Theme,
    pub custom_folders: Vec<CustomFolder>,
}

/// Text of the About dialog.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AboutView {
    pub version: SafeText,
    pub licence: SafeText,
    pub notices: Vec<SafeText>,
}

/// Result of the user-triggered update check (AMS-D25, FLOW-18). An error is a `UserFacingError`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UpdateCheck {
    UpToDate {
        running: SafeText,
    },
    Available {
        latest: SafeText,
        release_url: SafeText,
    },
    NewerBuild {
        running: SafeText,
        latest: SafeText,
    },
    NoRelease,
}
