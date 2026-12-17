//! Phase 3 view models: what the Coverage matrix offers on a missing or present binding, the
//! portable structure of an item shown apart from the per-client credential overrides, the
//! compatibility class with its plain-language text, and the restart or reload guidance per client
//! after an apply.
//!
//! These types only add to the Phase 1 and Phase 2 models; no earlier type changed. The same rules
//! hold: every text is a [`SafeText`], a credential value has no text form (a binding carries a name
//! and a [`RedactedValue`]), and nothing here holds a path as `String` (INV-17, INV-18).
//!
//! INV-7: a write is offered only where the target row is verified. [`ClientCapabilityView`] is the
//! one place that says so, and [`CoverageActionsView::offered`] is the one function that turns it into
//! the operations a screen may show.

use crate::{
    ArtifactKind, ClientId, CompatView, CoverageState, CredentialBinding, DetailField, ItemKey,
    OpId, SafeText,
};

/// An operation a Coverage cell can offer. Add and Remove change one client; Enable and Disable keep
/// the entry and flip it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RowOp {
    Add,
    Enable,
    Disable,
    Remove,
}

impl RowOp {
    /// The verb on the button.
    pub const fn verb(self) -> &'static str {
        match self {
            RowOp::Add => "Add",
            RowOp::Enable => "Enable",
            RowOp::Disable => "Disable",
            RowOp::Remove => "Remove",
        }
    }
}

/// Whether AMS may change the client's files for this row (INV-7).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowWrite {
    /// The row is verified and has at least one explicit mutation operation.
    Writable,
    /// The client's files are read, never changed.
    ReadOnly,
    /// The client or its version was not verified on this computer (AMS-D27).
    Unverified,
}

/// What one client row allows. The service builds it from the adapter registry; a screen never
/// infers a capability itself.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClientCapabilityView {
    pub client: ClientId,
    pub write: RowWrite,
    /// The operations the row implements. Empty unless `write` is `Writable`.
    pub ops: Vec<RowOp>,
    /// Why the row offers nothing, in words. `None` uses [`ClientCapabilityView::default_reason`].
    pub reason: Option<SafeText>,
}

impl ClientCapabilityView {
    /// A row that is not writable, with the standard reason.
    pub fn closed(client: ClientId, write: RowWrite) -> Self {
        ClientCapabilityView {
            client,
            write,
            ops: Vec::new(),
            reason: None,
        }
    }

    /// A verified row with the given operations.
    pub fn writable(client: ClientId, ops: Vec<RowOp>) -> Self {
        ClientCapabilityView {
            client,
            write: RowWrite::Writable,
            ops,
            reason: None,
        }
    }

    /// Whether `op` may be offered on this row.
    pub fn allows(&self, op: RowOp) -> bool {
        self.write == RowWrite::Writable && self.ops.contains(&op)
    }

    /// The fixed sentence for a row that is not writable, such as
    /// "Copilot CLI: not verified on this computer".
    pub const fn default_reason(client: ClientId, write: RowWrite) -> &'static str {
        match (client, write) {
            (ClientId::CopilotCli, RowWrite::Unverified) => {
                "Copilot CLI: not verified on this computer"
            }
            (ClientId::CopilotVsCode, RowWrite::Unverified) => {
                "Copilot VS Code: not verified on this computer"
            }
            (ClientId::Codex, RowWrite::Unverified) => "Codex: not verified on this computer",
            (ClientId::Kiro, RowWrite::Unverified) => "Kiro: not verified on this computer",
            (ClientId::Kilo, RowWrite::Unverified) => "Kilo: not verified on this computer",
            (ClientId::ClaudeCode, RowWrite::Unverified) => {
                "Claude Code: not verified on this computer"
            }
            (ClientId::Cursor, RowWrite::Unverified) => "Cursor: not verified on this computer",
            (ClientId::Cline, RowWrite::Unverified) => "Cline: not verified on this computer",
            (ClientId::CopilotCli, _) => "Copilot CLI: read only, AMS does not change its files",
            (ClientId::CopilotVsCode, _) => {
                "Copilot VS Code: read only, AMS does not change its files"
            }
            (ClientId::Codex, _) => "Codex: read only, AMS does not change its files",
            (ClientId::Kiro, _) => "Kiro: read only, AMS does not change its files",
            (ClientId::Kilo, _) => "Kilo: read only, AMS does not change its files",
            (ClientId::ClaudeCode, _) => "Claude Code: read only, AMS does not change its files",
            (ClientId::Cursor, _) => "Cursor: read only, AMS does not change its files",
            (ClientId::Cline, _) => "Cline: read only, AMS does not change its files",
        }
    }

    /// The reason text a screen shows next to a missing action.
    pub fn reason_text(&self) -> SafeText {
        match &self.reason {
            Some(t) => t.clone(),
            None => SafeText::from_catalogue(Self::default_reason(self.client, self.write)),
        }
    }
}

/// One cell of the action matrix: its coverage state and the binding it stands for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CellActionView {
    pub state: CoverageState,
    /// The binding in this client, when the cell is present. Enable, Disable and Remove act on it.
    pub binding: Option<ItemKey>,
    /// Whether the binding is enabled; `None` when the client has no such flag.
    pub enabled: Option<bool>,
    /// The cell holds a binding that is shown and never written (a read-only layer or a
    /// deprecated location): the sentence that says so. `None` for a binding that can be changed.
    pub read_only: Option<SafeText>,
}

/// One row of the matrix. `key` is the logical item: the source of an Add.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CoverageActionRow {
    pub key: ItemKey,
    pub label: SafeText,
    /// One cell per client, in [`ClientId::ALL`] order.
    pub cells: [CellActionView; ClientId::COUNT],
}

/// The operations the Coverage matrix may offer, per cell, with the capability that allows them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CoverageActionsView {
    pub generation: u64,
    pub kind: ArtifactKind,
    /// One capability per client, in [`ClientId::ALL`] order.
    pub capabilities: [ClientCapabilityView; ClientId::COUNT],
    pub rows: Vec<CoverageActionRow>,
}

impl CoverageActionsView {
    /// The capability of `client`.
    pub fn capability(&self, client: ClientId) -> &ClientCapabilityView {
        &self.capabilities[client.index()]
    }

    /// The operations a screen may offer on the cell of `row` for `client`. Empty when the row is
    /// read-only or unverified (INV-7), when the artifact is an instruction (INV-8: instructions are
    /// compared, never written), and for skills until their phase. A missing binding offers Add; a
    /// present binding offers Enable or Disable by its state, and Remove.
    pub fn offered(&self, row: &CoverageActionRow, client: ClientId) -> Vec<RowOp> {
        let cap = self.capability(client);
        if self.kind != ArtifactKind::Mcp || cap.write != RowWrite::Writable {
            return Vec::new();
        }
        let cell = &row.cells[client.index()];
        let mut ops = Vec::new();
        match cell.state {
            CoverageState::Missing => ops.push(RowOp::Add),
            CoverageState::Present
            | CoverageState::IntentionalOverride
            | CoverageState::Conflict
                if cell.binding.is_some() =>
            {
                match cell.enabled {
                    Some(true) => ops.push(RowOp::Disable),
                    Some(false) => ops.push(RowOp::Enable),
                    None => {}
                }
                ops.push(RowOp::Remove);
            }
            _ => {}
        }
        ops.retain(|op| cap.allows(*op));
        ops
    }
}

/// The overrides one client holds for an item: credential bindings by name, values hidden. They stay
/// with the client and are never part of the portable structure (AMS-D6).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClientOverrideView {
    pub client: ClientId,
    pub bindings: Vec<CredentialBinding>,
}

/// The compatibility of the item with one target client.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClientCompatView {
    pub client: ClientId,
    pub class: CompatView,
    /// Plain-language sentence for the class, for this target.
    pub text: SafeText,
    /// What a conversion would lose, one sentence each. Empty for exact and convertible.
    pub lossy: Vec<SafeText>,
}

/// Compare for one item: the portable MCP structure, the per-client credential overrides and the
/// compatibility with each target.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CompareView {
    pub item: ItemKey,
    pub title: SafeText,
    /// Transport, endpoint or command, arguments, enabled flag: what moves between clients.
    pub portable: Vec<DetailField>,
    pub overrides: Vec<ClientOverrideView>,
    pub compat: Vec<ClientCompatView>,
}

impl CompatView {
    /// The class name.
    pub const fn label(self) -> &'static str {
        match self {
            CompatView::Exact => "Exact",
            CompatView::Convertible => "Convertible",
            CompatView::Partial => "Partial",
            CompatView::Unsupported => "Unsupported",
            CompatView::Blocked => "Blocked",
        }
    }

    /// The class in plain words (introduction 3.3).
    pub const fn plain_text(self) -> &'static str {
        match self {
            CompatView::Exact => "The target reads this entry as it is. Nothing is lost.",
            CompatView::Convertible => {
                "The target needs the entry in another form. AMS converts it and nothing is lost."
            }
            CompatView::Partial => {
                "The target can hold part of this entry. The fields listed below are not carried over."
            }
            CompatView::Unsupported => {
                "The target cannot hold this kind of entry. AMS does not write it."
            }
            CompatView::Blocked => {
                "The target cannot be changed now. The reason is shown with the client."
            }
        }
    }
}

/// What the user does so the client reads the change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReloadAction {
    /// The client reads the file each time it needs it.
    Nothing,
    /// Start a new session or conversation.
    NewSession,
    /// Reload the editor window.
    ReloadWindow,
    /// Quit and start the client again.
    RestartClient,
}

impl ReloadAction {
    pub const fn label(self) -> &'static str {
        match self {
            ReloadAction::Nothing => "Nothing to do",
            ReloadAction::NewSession => "Start a new session",
            ReloadAction::ReloadWindow => "Reload the window",
            ReloadAction::RestartClient => "Restart the client",
        }
    }
}

/// Guidance for one client touched by an apply.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClientReloadView {
    pub client: ClientId,
    pub action: ReloadAction,
    /// The full sentence, such as "Codex reads its config when a session starts. Start a new session."
    pub text: SafeText,
}

/// Restart or reload guidance per client for one applied operation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReloadGuidanceView {
    pub operation: OpId,
    pub clients: Vec<ClientReloadView>,
}
