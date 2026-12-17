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
    /// Metadata-only detection facts per surface (AMS-Q18). Empty means "cannot detect".
    #[serde(default)]
    pub detect: Vec<SurfaceDetect>,
    /// What a skill write is per surface (target root, folder layout, files it may create). Data
    /// for the folder writer; empty means no skill write is declared.
    #[serde(default)]
    pub skill_writes: Vec<crate::capability::SkillWriteDecl>,
    /// How the client spells a portable MCP entry; input of the compatibility matrix (TST-42).
    #[serde(default)]
    pub mcp_facts: Option<crate::compat::McpFacts>,
}

/// How a source maps onto the file system.
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum SourceShape {
    /// One file at the template path.
    #[default]
    File,
    /// A folder whose children are skill folders (`<name>/SKILL.md`).
    SkillRoot,
    /// A folder of Markdown files whose names end in `suffix`.
    MarkdownDir,
}

/// Detection facts of one surface. Pure data: the registry runs them through an injected probe.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SurfaceDetect {
    pub surface: SurfaceId,
    /// Path templates whose existence means "user data present".
    #[serde(default)]
    pub user_data: Vec<String>,
    /// Install evidence, tried in order; the first that matches decides `installed` and the version.
    #[serde(default)]
    pub install: Vec<InstallProbe>,
}

/// One metadata-only install check. None of them starts a process.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum InstallProbe {
    /// An executable found on `PATH`; the version is its file-version resource.
    ExecutableOnPath { name: String },
    /// A `package.json` at the template path; the version is its `version` key.
    PackageManifest { template: String },
    /// A folder named `<prefix><version>` below the parent template (an editor extension).
    ExtensionFolder { parent: String, prefix: String },
    /// A folder that exists; no version.
    Folder { template: String },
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
    /// File (default), skill root or Markdown folder.
    #[serde(default)]
    pub shape: SourceShape,
    /// File-name suffix of a `MarkdownDir` source, for example `.instructions.md`.
    #[serde(default)]
    pub suffix: Option<String>,
    /// Name the Clients screen shows for the layer, such as `Local layer` or `Older location:
    /// VS Code storage`. Absent: the screen derives one from the scope.
    #[serde(default)]
    pub label: Option<String>,
    /// The client still reads this location but has replaced it. AMS shows it read-only with a
    /// warning and never writes or moves it (AMS-D118).
    #[serde(default)]
    pub deprecated: bool,
    /// The part of the file this declaration reads, such as `mcpServers`, when the file also holds
    /// other state of the client. Absent: the declaration reads the whole file.
    #[serde(default)]
    pub inside: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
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
    /// Path of the file below the source (folder shapes) or below the folder of the base source
    /// (follow-ups), with `/` separators. Empty for a plain file source.
    pub entry: String,
    /// The file or one of its folders is a link or reparse point: shown read-only (AMS-D38).
    pub linked: bool,
    /// Index into `ReadOutput::followups` that produced this entry.
    pub followup: Option<usize>,
}

impl ObservedSource {
    /// A present plain-file observation with no link and no follow-up.
    pub fn present(source: SourceId, bytes: Vec<u8>, sha256: [u8; 32]) -> Self {
        Self {
            source,
            state: ReadState::Present,
            bytes,
            sha256,
            entry: String::new(),
            linked: false,
            followup: None,
        }
    }

    /// A plain-file observation that is not present.
    pub fn absent(source: SourceId, state: ReadState) -> Self {
        Self {
            source,
            state,
            bytes: Vec::new(),
            sha256: [0; 32],
            entry: String::new(),
            linked: false,
            followup: None,
        }
    }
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

    /// Every observation of one source, in order (folder shapes and follow-ups have many).
    pub fn entries<'a>(&'a self, id: &'a SourceId) -> impl Iterator<Item = &'a ObservedSource> {
        self.sources.iter().filter(move |s| &s.source == id)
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
    /// Two config sources of one target are present (for example `kilo.jsonc` and `kilo.json`);
    /// the adapter reports both and makes no choice (AMS-D29, TST-39).
    Ambiguous,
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
    /// File below the source that declared the server (empty for a plain file source).
    pub entry: String,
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
    pub skills: Vec<SkillArtifact>,
    pub instructions: Vec<InstructionArtifact>,
    /// Findings about a whole source that no artifact carries (duplicate key, byte-order mark).
    pub notes: Vec<SourceNote>,
    /// Parse state of one file below a folder source or a follow-up (ntry is never empty).
    pub entry_states: Vec<EntryState>,
    pub warnings: Vec<SafeWarning>,
    pub followups: Vec<FollowUp>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EntryState {
    pub source: SourceId,
    pub entry: String,
    pub state: ParseState,
}

impl ReadOutput {
    /// Appends everything `other` holds. Parse states of `other` win on a clash.
    pub fn merge(&mut self, other: ReadOutput) {
        self.parse_states.extend(other.parse_states);
        self.mcp.extend(other.mcp);
        self.skills.extend(other.skills);
        self.instructions.extend(other.instructions);
        self.notes.extend(other.notes);
        self.entry_states.extend(other.entry_states);
        self.warnings.extend(other.warnings);
        self.followups.extend(other.followups);
    }
}

/// A source the adapter can only name after reading. `glob` is relative to the folder of
/// `source`; `*` matches within one segment, a literal path names one file.
#[derive(Clone, Debug)]
pub struct FollowUp {
    pub source: SourceId,
    pub glob: String,
}

/// Closed set of non-secret findings an adapter attaches to a source or an artifact.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ArtifactNote {
    /// A UTF-8 byte-order mark precedes the content; tolerated.
    Bom,
    NoFrontMatter,
    /// Front matter exists but is not valid (unterminated, too large, not a mapping).
    InvalidFrontMatter,
    /// The YAML block does not parse under the strict rules.
    YamlInvalid,
    InvalidName,
    MissingDescription,
    NameDirMismatch,
    EmptyInstruction,
    MissingActivationField,
    UnknownActivationValue,
    MissingReference,
    DuplicateKey,
    /// A server references an inputs id that no inputs entry declares.
    UndeclaredInput,
    InstructionsNotArray,
    /// The active VS Code profile cannot be derived from files (AMS-Q19).
    ActiveProfileUnknown,
    /// A profile exists but has no MCP file of its own; inheritance is not verified.
    ProfileWithoutOwnFile,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceNote {
    pub source: SourceId,
    pub entry: String,
    pub note: ArtifactNote,
}

/// How an instruction applies (introduction 3.3, read-only classification).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Activation {
    Always,
    AllFiles,
    /// A glob; `None` when the field that must carry it is missing.
    FileMatch {
        pattern: Option<String>,
    },
    Manual,
    /// Applies when the description matches the task; `complete` is false when name or
    /// description is missing.
    Auto {
        complete: bool,
    },
    Semantic,
    OrderedReference {
        order: u32,
    },
    NotStated,
    /// The front matter names a mode this adapter does not know.
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SkillArtifact {
    pub source: SourceId,
    /// `<dir>/SKILL.md` below the source root.
    pub entry: String,
    pub dir_name: String,
    /// The manifest name as written (a name that fails the name rule is still listed here).
    pub name: Option<String>,
    pub description: Option<String>,
    pub state: ParseState,
    pub notes: Vec<ArtifactNote>,
    /// Front-matter keys the adapter does not model; they survive a round trip.
    pub unknown_fields: Vec<String>,
    pub linked: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InstructionArtifact {
    pub source: SourceId,
    pub entry: String,
    /// File name, or the reference text for a missing reference.
    pub title: String,
    pub activation: Activation,
    /// Position among alternatives (Codex: base 0, override 1).
    pub precedence: Option<u32>,
    /// `Some(false)` when another file of the same directory wins; `None` when not applicable.
    pub selected: Option<bool>,
    pub state: ParseState,
    pub notes: Vec<ArtifactNote>,
    pub linked: bool,
}

// ---- plan and apply -------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub enum Intent {
    AddBinding {
        artifact: McpArtifactSpec,
    },
    UpdateBinding {
        pointer: NativePointer,
        change: BindingChange,
    },
    DisableBinding {
        pointer: NativePointer,
    },
    RemoveBinding {
        pointer: NativePointer,
    },
}

/// The portable fields an update may change. A credential binding is never part of it: an update
/// leaves every environment value, header and token reference of the target as it is (AMS-D6).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BindingChange {
    pub set_enabled: Option<bool>,
    pub set_transport: Option<Transport>,
}

/// Portable structure only. Credential bindings are never part of a spec unless the user
/// explicitly selects a replacement (AMS-D6).
#[derive(Clone, Debug, PartialEq, Eq)]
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

/// A non-secret field value of a planned change. Credential-bearing fields (`env`, headers, token
/// references) never appear as a `FieldChange`: they are preserved, not edited (AMS-D6, INV-17).
/// A URL or an argument can still carry a credential, so core redacts every text before it is shown.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FieldValue {
    Bool(bool),
    Text(String),
    List(Vec<String>),
}

/// One field of one entry, before and after the edit. `None` means "absent".
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FieldChange {
    pub pointer: NativePointer,
    pub field: String,
    pub before: Option<FieldValue>,
    pub after: Option<FieldValue>,
}

#[derive(Clone, Debug)]
pub struct PlanOutput {
    pub edits: Vec<PlannedEdit>,
    pub preconditions: Vec<Precondition>,
    pub compat: Compat,
    pub loss: Vec<SafeWarning>,
    /// The semantic changes the candidate must show after a re-read.
    pub changes: Vec<FieldChange>,
    /// Credential bindings of the touched entry that stay as they are (names only).
    pub preserved: Vec<CredentialRef>,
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

/// A fact about the candidate that the apply review must show (INV-3).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ApplyFlag {
    /// A comment above a removed entry stays in the file: "comment kept, its entry was removed"
    /// (AMS-D28).
    CommentKept { pointer: NativePointer },
}

#[derive(Clone, Debug)]
pub struct Candidate {
    pub files: Vec<CandidateFile>,
    pub flags: Vec<ApplyFlag>,
}

#[derive(Clone, Debug)]
pub struct Verification {
    pub reread_matches_plan: bool,
    pub findings: Vec<SafeWarning>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ambiguity_is_its_own_parse_state() {
        let s = serde_json::to_string(&ParseState::Ambiguous).unwrap();
        assert_eq!(s, "\"ambiguous\"");
        assert_ne!(ParseState::Ambiguous, ParseState::Valid);
    }

    #[test]
    fn descriptor_new_fields_default_so_old_descriptors_still_parse() {
        let src = r#"
id = "x"
harness = "X"
contract = { major = 1, minor = 0 }
surfaces = ["x-cli"]
[[sources]]
id = "x.config"
template = "$HOME/x.json"
format = "json"
consumers = ["x-cli"]
scope = "user"
"#;
        let d: AdapterDescriptor = toml_edit_free_parse(src);
        assert_eq!(d.sources[0].shape, SourceShape::File);
        assert!(d.sources[0].suffix.is_none());
        assert!(d.detect.is_empty());
        // the display facts of the Clients screen default too (AMS-D130)
        assert!(d.sources[0].label.is_none());
        assert!(!d.sources[0].deprecated);
        assert!(d.sources[0].inside.is_none());
    }

    #[test]
    fn source_display_facts_parse_when_given() {
        let json = r#"{"id":"x.old","template":"$HOME/old.json","format":"json",
            "consumers":["x-cli"],"scope":"user","label":"Older location: Documents",
            "deprecated":true,"inside":"mcpServers"}"#;
        let s: SourceDecl = serde_json::from_str(json).unwrap();
        assert_eq!(s.label.as_deref(), Some("Older location: Documents"));
        assert!(s.deprecated);
        assert_eq!(s.inside.as_deref(), Some("mcpServers"));
    }

    // The API crate has no TOML parser; JSON carries the same serde shapes for this check.
    fn toml_edit_free_parse(_toml: &str) -> AdapterDescriptor {
        let json = r#"{"id":"x","harness":"X","contract":{"major":1,"minor":0},
            "surfaces":["x-cli"],"rows":[],
            "sources":[{"id":"x.config","template":"$HOME/x.json","format":"json",
            "consumers":["x-cli"],"scope":"user"}]}"#;
        serde_json::from_str(json).unwrap()
    }

    #[test]
    fn install_probe_tags_round_trip() {
        let p = InstallProbe::ExtensionFolder {
            parent: "$HOME/.vscode/extensions".into(),
            prefix: "kilocode.kilo-code-".into(),
        };
        let j = serde_json::to_string(&p).unwrap();
        assert!(j.contains("\"kind\":\"extension_folder\""));
        assert_eq!(serde_json::from_str::<InstallProbe>(&j).unwrap(), p);
    }
}
