//! View models of the portable setup file of MCP servers (Phase 7, AMS-D133 to AMS-D138): what the
//! Export sheet and the Import sheet show. Every text is a [`SafeText`] or a number; no type holds a
//! secret value, a value length, raw file text or a path as `String`. A finding names a server and a
//! field and the rule, never the value (AMS-D134).

use crate::{ClientId, CompatView, ConflictChoice, ItemKey, SafeText, UserFacingError};

/// An opaque handle to a setup file that was read and checked. The UI echoes it back; it cannot build
/// or read it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct SetupReadId(pub u64);

/// One MCP server of the inventory that an export can include.
#[derive(Clone, Debug)]
pub struct SetupExportRow {
    pub item: ItemKey,
    pub name: SafeText,
    /// "Local" or "Remote".
    pub transport: SafeText,
    /// Source client and layer in words.
    pub source: SafeText,
    /// How many names of secrets the file would carry (references found in the config).
    pub secrets_needed: u32,
}

/// The Export sheet before the user picks: the servers as a checklist.
#[derive(Clone, Debug)]
pub struct SetupExportPreview {
    pub servers: Vec<SetupExportRow>,
    /// The default file name, `ams-setup.amssetup.json`.
    pub default_name: SafeText,
}

/// Why an export is blocked (`AMS-SET-005`, `AMS-SET-006`): server, field and rule. No value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SetupFindingView {
    pub server: SafeText,
    /// `env.<KEY>`, `header.<NAME>`, `command`, `args[<n>]` or `url`.
    pub field: SafeText,
    /// `AMS-SET-005` or `AMS-SET-006`.
    pub rule: &'static str,
    pub sentence: SafeText,
}

/// A refused export: the four-part error and every finding at once.
#[derive(Clone, Debug)]
pub struct SetupExportError {
    pub error: UserFacingError,
    pub findings: Vec<SetupFindingView>,
}

/// An export that wrote the file.
#[derive(Clone, Debug)]
pub struct SetupExportResult {
    /// The file name only, never the folder.
    pub file_name: SafeText,
    pub bytes: u64,
    /// SHA-256 of the file as lowercase hex, shown as text.
    pub sha256: SafeText,
    pub servers: u32,
    pub secret_names: u32,
    /// "Absolute path on the source machine, may not exist on the target", one per field.
    pub warnings: Vec<SafeText>,
    /// "No secret values written."
    pub note: SafeText,
}

/// What the export asks for. The output path is what the user typed.
#[derive(Clone, Debug)]
pub struct SetupExportRequest {
    pub items: Vec<ItemKey>,
    pub path: String,
    /// The user confirmed that an existing file at the path is replaced.
    pub overwrite: bool,
}

/// The cell of one server for one client: the class and the sentence of the compatibility matrix and
/// the plain list of fields not carried.
#[derive(Clone, Debug)]
pub struct SetupClientCell {
    pub client: ClientId,
    pub class: CompatView,
    pub sentence: SafeText,
    pub fields_not_carried: Vec<SafeText>,
}

/// One server of a setup file.
#[derive(Clone, Debug)]
pub struct SetupServerView {
    /// The position in the file, echoed back in a request.
    pub index: u32,
    pub name: SafeText,
    pub transport: SafeText,
    pub enabled: bool,
    /// The names of the secrets, never values: "needs a binding in the target client".
    pub secret_names: Vec<SafeText>,
    /// "Absolute path on the source machine" when the command or an argument holds one.
    pub warnings: Vec<SafeText>,
    pub per_client: Vec<SetupClientCell>,
}

/// A client as a target of an import (AMS-D136): pickable, or the reason it is not.
#[derive(Clone, Debug)]
pub struct SetupTargetView {
    pub client: ClientId,
    pub name: SafeText,
    pub pickable: bool,
    /// "Read only: no verified write row", "Unverified version: writes blocked" or "Not detected".
    pub reason: Option<SafeText>,
}

/// A setup file that was read and passed every check.
#[derive(Clone, Debug)]
pub struct SetupImportView {
    pub read: SetupReadId,
    pub format: u32,
    pub tool_version: SafeText,
    /// SHA-256 of the file as read, shown as text.
    pub sha256: SafeText,
    pub servers: Vec<SetupServerView>,
    pub targets: Vec<SetupTargetView>,
}

/// One server picked for an import, with the decision for a name that exists on the target. The
/// default is keep target (AMS-D135).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SetupPick {
    pub index: u32,
    pub on_conflict: ConflictChoice,
}
