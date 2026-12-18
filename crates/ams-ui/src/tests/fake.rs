//! A fake service for the headless tests. Its data has the shapes of `fixtures/clients/` (the five
//! surfaces, three layers for Codex, the primary-alias and local-tool MCP servers, the skills and
//! instruction families). It keeps a planted secret in its own "domain" data and applies a small
//! redactor before anything becomes a `SafeText`, the way the real service applies the central one.

use ams_service_api::{CancelToken, Service, ServiceError};
use ams_view::*;
use std::sync::Mutex;

/// A value the redaction test plants in the service's raw data. It must never reach the UI.
pub(crate) const PLANTED: &str = "sk-planted-4f9c1d7ab2e84";

/// What the fake does on the next calls. Tests set it before building the window.
#[derive(Clone, Debug, Default)]
pub(crate) struct Behavior {
    pub none_detected: bool,
    pub stale: bool,
    pub unscanned: bool,
    pub empty_inventory: bool,
    pub empty_coverage: bool,
    pub fail: Option<&'static str>,
    pub update: Option<UpdateOutcome>,
    pub long_names: bool,
}

#[derive(Clone, Debug)]
pub(crate) enum UpdateOutcome {
    UpToDate,
    Available,
    NewerBuild,
    NoRelease,
    Error,
}

pub(crate) struct FakeService {
    pub behavior: Mutex<Behavior>,
    settings: Mutex<SettingsView>,
    pub calls: Mutex<Vec<String>>,
}

pub(crate) fn t(s: &str) -> SafeText {
    SafeText::__from_redactor(s.to_owned())
}

/// The test redactor: a value is replaced when its key names a credential. Names are kept.
pub(crate) fn redact_line(line: &str) -> String {
    let lower = line.to_lowercase();
    let sensitive = [
        "token",
        "secret",
        "password",
        "api_key",
        "apikey",
        "authorization",
    ]
    .iter()
    .any(|k| lower.contains(k));
    if !sensitive {
        return line.to_owned();
    }
    for sep in [": ", "= ", "="] {
        if let Some(at) = line.find(sep) {
            let (key, rest) = line.split_at(at + sep.len());
            let comma = if rest.trim_end().ends_with(',') {
                ","
            } else {
                ""
            };
            return format!("{key}\"Redacted value\"{comma}");
        }
    }
    line.to_owned()
}

fn err(code: &'static str, what: &str) -> ServiceError {
    UserFacingError {
        code,
        what_failed: t(what),
        what_was_protected: t("Read-only mode. No client file was created or changed."),
        cause: Some(t("The adapter could not read the source within its limit.")),
        next_action: t("Rescan, then open Diagnostics if the problem stays."),
    }
}

#[allow(clippy::too_many_arguments)]
fn layer(
    i: u64,
    name: &str,
    path: &str,
    format: &str,
    scope: Scope,
    owner: Ownership,
    writable: bool,
    parse: ParseState,
) -> LayerView {
    LayerView {
        key: ItemKey(100 + i),
        name: t(name),
        path: t(path),
        format: t(format),
        scope,
        ownership: owner,
        writable,
        reload: t("new session"),
        parse,
        consumers: t("CLI, desktop, IDE (one file, parsed once)"),
        confidence: Confidence::Verified,
        shadowed: i == 1,
        diagnostics: vec![],
        badge: t(""),
        badge_warn: false,
        deprecated: false,
        note: t(""),
        access: t(""),
        plan_warning: t(""),
    }
}

/// A layer of one of the three newer clients: the version chip, the note and the Writable row.
#[allow(clippy::too_many_arguments)]
fn layer_p6(
    i: u64,
    name: &str,
    path: &str,
    scope: Scope,
    owner: Ownership,
    writable: bool,
    parse: ParseState,
    extra: (&str, &str, &str),
) -> LayerView {
    let mut l = layer(i, name, path, "JSON", scope, owner, writable, parse);
    l.shadowed = false;
    l.badge = t(extra.0);
    l.note = t(extra.1);
    l.access = t(extra.2);
    l
}

fn client(
    id: ClientId,
    health: Health,
    detection: Detection,
    conf: Confidence,
    note: &str,
    layers: Vec<LayerView>,
) -> ClientView {
    ClientView {
        id,
        name: t(id.label()),
        harness: t(id.label()),
        detection,
        health,
        confidence: conf,
        version_note: t("config marker only"),
        evidence: t("config marker"),
        note: t(note),
        layers,
        client_line: t(""),
        version_state: t(""),
        deprecated_notice: t(""),
        not_readable: t(""),
    }
}

fn cell(state: CoverageState, detail: &str) -> CoverageCell {
    CoverageCell {
        state,
        detail: t(detail),
        note: t(""),
        deprecated: false,
    }
}

/// A cell with the small note under its state; `deprecated` draws it in the warning colour.
fn cell_note(state: CoverageState, detail: &str, note: &str, deprecated: bool) -> CoverageCell {
    CoverageCell {
        state,
        detail: t(detail),
        note: t(note),
        deprecated,
    }
}

/// The five cells of the earlier clients and the three of the newer ones, in matrix order.
fn eight(five: [CoverageCell; 5], more: [CoverageCell; 3]) -> [CoverageCell; ClientId::COUNT] {
    let [a, b, c, d, e] = five;
    let [f, g, h] = more;
    [a, b, c, d, e, f, g, h]
}

/// Claude Code 2.1.341: the layers nearest first, the user layer the one that is written.
fn claude_code() -> ClientView {
    let mut c = client(
        ClientId::ClaudeCode,
        Health::Ready,
        Detection::Detected,
        Confidence::Verified,
        "2 of 4 sources found",
        vec![
            layer_p6(
                10,
                "Managed policy",
                "$PROGRAMFILES/ClaudeCode/managed-mcp.json",
                Scope::Managed,
                Ownership::Organization,
                false,
                ParseState::NotFound,
                ("", "Not present.", ""),
            ),
            layer_p6(
                11,
                "Local layer",
                "$HOME/.claude.json \u{203a} projects.<path>.mcpServers",
                Scope::User,
                Ownership::Client,
                false,
                ParseState::Valid,
                ("", "Read only. Written by the client.", "No. Read only"),
            ),
            layer_p6(
                12,
                "Project layer",
                "$HOME/.mcp.json",
                Scope::Project,
                Ownership::You,
                false,
                ParseState::Valid,
                ("", "Read only.", "No. Read only"),
            ),
            layer_p6(
                13,
                "User layer",
                "$HOME/.claude.json \u{203a} mcpServers",
                Scope::User,
                Ownership::You,
                true,
                ParseState::Valid,
                (
                    "Verified 2.1.341",
                    "Only this text is edited.",
                    "Yes, through plan review (file hash checked)",
                ),
            ),
        ],
    );
    c.client_line = t("Claude Code, VS Code extension 2.1.341");
    c.version_state = t("Verified for 2.1.341");
    c.layers[3].plan_warning = t(
        ".claude.json also holds the client's own account and app state. A write changes only the mcpServers text, and it is refused if the file changed since the plan.",
    );
    c.not_readable = t(
        "Not readable (kept by the client outside files): the per-project on and off choice of a server; the on and off switch of each rule and skill.",
    );
    c
}

/// Cursor 3.34.23: one layer.
fn cursor() -> ClientView {
    let mut c = client(
        ClientId::Cursor,
        Health::Ready,
        Detection::Detected,
        Confidence::Verified,
        "1 of 6 sources found",
        vec![layer_p6(
            20,
            "User layer",
            "$HOME/.cursor/mcp.json",
            Scope::User,
            Ownership::You,
            true,
            ParseState::Valid,
            ("Verified 3.34.23", "", "Yes, through plan review"),
        )],
    );
    c.client_line = t("Cursor, application 3.34.23");
    c.version_state = t("Verified for 3.34.23");
    c.not_readable = t(
        "Not readable (kept by the client outside files): the User Rules of the editor; the Sync Skills for Cloud Agents setting; the on and off switch of each rule and skill.",
    );
    c
}

/// Cline 4.1.30: two older locations above the user layer.
fn cline() -> ClientView {
    let mut older_docs = layer_p6(
        30,
        "Older location: Documents",
        "$HOME/Documents/Cline/MCP/cline_mcp_settings.json",
        Scope::User,
        Ownership::You,
        false,
        ParseState::Valid,
        (
            "",
            "Read only. Never written, never moved.",
            "No. Deprecated location, never written",
        ),
    );
    older_docs.deprecated = true;
    let mut older_code = layer_p6(
        31,
        "Older location: VS Code storage",
        "$APPDATA/Code/User/globalStorage/saoudrizwan.claude-dev/settings/cline_mcp_settings.json",
        Scope::User,
        Ownership::You,
        false,
        ParseState::NotFound,
        ("", "Not present.", "No. Deprecated location, never written"),
    );
    older_code.deprecated = true;
    let mut c = client(
        ClientId::Cline,
        Health::Ready,
        Detection::Detected,
        Confidence::Verified,
        "2 of 9 sources found",
        vec![
            older_docs,
            older_code,
            layer_p6(
                32,
                "User layer",
                "$CLINE_DIR/data/settings/cline_mcp_settings.json",
                Scope::User,
                Ownership::You,
                true,
                ParseState::Valid,
                ("Verified 4.1.30", "", "Yes, through plan review"),
            ),
        ],
    );
    c.client_line = t("Cline, VS Code extension 4.1.30");
    c.version_state = t("Verified for 4.1.30");
    c.deprecated_notice = t(
        "Cline still reads two older settings files and copies them into the current file when it starts. AMS shows them as read-only sources and does not move them. The client may overwrite this file.",
    );
    c.not_readable = t(
        "Not readable (kept by the client outside files): the on and off switch of each rule and skill.",
    );
    c
}

impl FakeService {
    pub(crate) fn new() -> Self {
        FakeService {
            behavior: Mutex::new(Behavior::default()),
            settings: Mutex::new(SettingsView {
                mode: Mode::ReadOnly,
                theme: Theme::Dark,
                custom_folders: vec![],
            }),
            calls: Mutex::new(vec![]),
        }
    }

    pub(crate) fn with(b: Behavior) -> Self {
        let s = Self::new();
        if let Ok(mut g) = s.behavior.lock() {
            *g = b;
        }
        s
    }

    fn b(&self) -> Behavior {
        self.behavior.lock().map(|g| g.clone()).unwrap_or_default()
    }

    fn note(&self, what: &str) {
        if let Ok(mut c) = self.calls.lock() {
            c.push(what.to_owned());
        }
    }

    fn check(&self, what: &'static str) -> Result<(), ServiceError> {
        if self.b().fail == Some(what) {
            return Err(err(
                "AMS-ADP-012",
                &format!("AMS could not read the {what} data"),
            ));
        }
        Ok(())
    }

    /// Raw text of the fixture shapes, with the planted value in it before redaction.
    fn raw_source(&self) -> String {
        format!(
            "[mcp_servers.primary-alias]\nurl = \"https://shared.example.invalid/mcp\"\nbearer_token_env_var = \"{PLANTED}\"\n# comment above the next server\n[mcp_servers.local-tool]\ncommand = \"ams-fake-tool\"\nargs = [\"--mode\", \"read\"]\n"
        )
    }

    fn clients_view(&self) -> ClientsView {
        let b = self.b();
        let long = if b.long_names {
            " with a very long note that has to wrap instead of being cut to an ellipsis at large text sizes"
        } else {
            ""
        };
        let mut clients = vec![
            client(
                ClientId::CopilotCli,
                Health::Ready,
                Detection::Detected,
                Confidence::Verified,
                &format!("user layer readable{long}"),
                vec![layer(
                    0,
                    "User layer",
                    "$COPILOT_HOME/mcp-config.json",
                    "JSON",
                    Scope::User,
                    Ownership::You,
                    true,
                    ParseState::Valid,
                )],
            ),
            client(
                ClientId::CopilotVsCode,
                Health::Partial,
                Detection::Detected,
                Confidence::Verified,
                "2 profiles, 1 without its own mcp.json",
                vec![layer(
                    0,
                    "Profile layer",
                    "$APPDATA/Code/User/mcp.json",
                    "JSONC",
                    Scope::User,
                    Ownership::You,
                    true,
                    ParseState::Warning,
                )],
            ),
            client(
                ClientId::Codex,
                Health::Ready,
                Detection::Detected,
                Confidence::Verified,
                "AGENTS.md is a reparse point",
                vec![
                    layer(
                        0,
                        "Project layer",
                        "<repo>/.codex/config.toml",
                        "TOML",
                        Scope::Project,
                        Ownership::You,
                        false,
                        ParseState::Valid,
                    ),
                    layer(
                        1,
                        "User layer",
                        "$CODEX_HOME/config.toml",
                        "TOML",
                        Scope::User,
                        Ownership::You,
                        true,
                        ParseState::Valid,
                    ),
                    layer(
                        2,
                        "Managed policy",
                        "not present",
                        "none",
                        Scope::Managed,
                        Ownership::Organization,
                        false,
                        ParseState::NotFound,
                    ),
                ],
            ),
            client(
                ClientId::Kiro,
                Health::Unverified,
                Detection::Detected,
                Confidence::Unverified,
                "version outside the verified range",
                vec![layer(
                    0,
                    "User layer",
                    "$KIRO_HOME/settings/mcp.json",
                    "JSON",
                    Scope::User,
                    Ownership::You,
                    true,
                    ParseState::Valid,
                )],
            ),
            client(
                ClientId::Kilo,
                Health::NotDetected,
                Detection::NotDetected,
                Confidence::Unknown,
                "not detected",
                vec![],
            ),
            claude_code(),
            cursor(),
            cline(),
        ];
        if b.none_detected {
            for c in &mut clients {
                c.health = Health::NotDetected;
                c.detection = Detection::NotDetected;
                c.layers.clear();
            }
        }
        ClientsView {
            generation: 1,
            freshness: if b.stale {
                Freshness::Stale
            } else {
                Freshness::Fresh
            },
            scanned: !b.unscanned,
            locations: [
                "$CODEX_HOME",
                "$KIRO_HOME",
                "$COPILOT_HOME",
                "$HOME/.config/kilo",
                "$HOME/.agents/skills",
                "$APPDATA/Code/User",
            ]
            .iter()
            .map(|s| t(s))
            .collect(),
            clients,
            diagnostics: vec![SourceDiagnostic {
                source: t("$APPDATA/Code/User/mcp.json"),
                severity: Severity::Warning,
                code: "AMS-ADP-021",
                message: t(
                    "A comment was found where the adapter expects none. Parsed with warnings.",
                ),
            }],
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn node(
        key: u64,
        depth: u8,
        kind: NodeKind,
        label: &str,
        status: &str,
        expandable: bool,
        expanded: bool,
        client: Option<ClientId>,
    ) -> InventoryNode {
        InventoryNode {
            key: ItemKey(key),
            depth,
            kind,
            label: t(label),
            status: t(status),
            expandable,
            expanded,
            client,
            source_path: t(if client == Some(ClientId::Kiro) {
                "$KIRO_HOME/settings/mcp.json"
            } else {
                "$CODEX_HOME/config.toml"
            }),
            scope: Scope::User,
            ownership: Ownership::You,
            confidence: if client == Some(ClientId::Kiro) {
                Confidence::Unverified
            } else {
                Confidence::Verified
            },
        }
    }

    fn tree(&self, kind: ArtifactKind, q: &InventoryQuery) -> InventoryTree {
        let b = self.b();
        let mut nodes = match kind {
            ArtifactKind::Mcp => vec![
                Self::node(
                    1,
                    0,
                    NodeKind::Group,
                    "MCP servers",
                    "4 logical, 11 bindings",
                    true,
                    true,
                    None,
                ),
                Self::node(
                    2,
                    1,
                    NodeKind::Logical,
                    "primary-alias",
                    "Linked aliases in Kiro",
                    true,
                    true,
                    None,
                ),
                Self::node(
                    40,
                    2,
                    NodeKind::Binding,
                    "Claude Code, user layer",
                    "Present, token A",
                    false,
                    false,
                    Some(ClientId::ClaudeCode),
                ),
                Self::node(
                    41,
                    2,
                    NodeKind::Binding,
                    "Claude Code, local layer",
                    "Present, read-only",
                    false,
                    false,
                    Some(ClientId::ClaudeCode),
                ),
                Self::node(
                    42,
                    2,
                    NodeKind::Binding,
                    "Cursor, user layer",
                    "Present, token A",
                    false,
                    false,
                    Some(ClientId::Cursor),
                ),
                Self::node(
                    43,
                    2,
                    NodeKind::Binding,
                    "Cline, user layer",
                    "Present, token A",
                    false,
                    false,
                    Some(ClientId::Cline),
                ),
                Self::node(
                    44,
                    2,
                    NodeKind::Binding,
                    "Cline, older location",
                    "Deprecated, read-only",
                    false,
                    false,
                    Some(ClientId::Cline),
                ),
                Self::node(
                    3,
                    2,
                    NodeKind::Binding,
                    "Codex, user layer",
                    "Present, token A",
                    false,
                    false,
                    Some(ClientId::Codex),
                ),
                Self::node(
                    4,
                    2,
                    NodeKind::Binding,
                    "Kiro, user layer (secondary-alias)",
                    "Present, token B",
                    false,
                    false,
                    Some(ClientId::Kiro),
                ),
                Self::node(
                    5,
                    1,
                    NodeKind::Logical,
                    "local-tool",
                    "Missing in 2 clients",
                    true,
                    false,
                    None,
                ),
                Self::node(
                    6,
                    2,
                    NodeKind::Binding,
                    "Copilot CLI, user layer",
                    "Present",
                    false,
                    false,
                    Some(ClientId::CopilotCli),
                ),
                Self::node(
                    7,
                    1,
                    NodeKind::Logical,
                    "collision",
                    "Name collision in Kiro",
                    false,
                    false,
                    None,
                ),
            ],
            ArtifactKind::Skill => vec![
                Self::node(
                    21,
                    0,
                    NodeKind::Group,
                    "Skills",
                    "2 logical",
                    true,
                    true,
                    None,
                ),
                Self::node(
                    22,
                    1,
                    NodeKind::Logical,
                    "ams-valid-skill",
                    "Present in 5 clients",
                    false,
                    false,
                    None,
                ),
                Self::node(
                    23,
                    1,
                    NodeKind::Logical,
                    "ams-dup-skill",
                    "Same name in two roots",
                    false,
                    false,
                    None,
                ),
            ],
            ArtifactKind::Instruction => vec![
                Self::node(
                    31,
                    0,
                    NodeKind::Group,
                    "Instructions (read-only)",
                    "5 sources",
                    true,
                    true,
                    None,
                ),
                Self::node(
                    32,
                    1,
                    NodeKind::Logical,
                    "Global guidance",
                    "AGENTS.md selected over AGENTS.override.md",
                    false,
                    false,
                    None,
                ),
            ],
        };
        if b.long_names {
            nodes[0].label =
                t("MCP servers with a long group name that must keep its words in the tree pane");
        }
        if !q.text.is_empty() {
            let needle = q.text.to_lowercase();
            nodes.retain(|n| {
                n.kind == NodeKind::Group || n.label.as_str().to_lowercase().contains(&needle)
            });
        }
        if let Some(c) = q.client {
            nodes.retain(|n| n.client.is_none() || n.client == Some(c));
        }
        if b.empty_inventory {
            nodes.clear();
        }
        InventoryTree {
            generation: 1,
            freshness: if b.stale {
                Freshness::Stale
            } else {
                Freshness::Fresh
            },
            kind,
            nodes,
        }
    }
}

impl Service for FakeService {
    fn clients(&self) -> Result<ClientsView, ServiceError> {
        self.note("clients");
        self.check("clients")?;
        Ok(self.clients_view())
    }

    fn scan(&self, cancel: &CancelToken) -> Result<ClientsView, ServiceError> {
        self.note("scan");
        self.check("scan")?;
        if cancel.is_cancelled() {
            return Err(err("AMS-SVC-001", "The scan was cancelled"));
        }
        let mut v = self.clients_view();
        v.scanned = true;
        Ok(v)
    }

    fn inventory(
        &self,
        kind: ArtifactKind,
        query: &InventoryQuery,
    ) -> Result<InventoryTree, ServiceError> {
        self.note("inventory");
        self.check("inventory")?;
        Ok(self.tree(kind, query))
    }

    fn detail(&self, item: ItemKey) -> Result<ItemDetail, ServiceError> {
        self.note("detail");
        self.check("detail")?;
        Ok(ItemDetail {
            key: item,
            title: t("primary-alias"),
            kind: ArtifactKind::Mcp,
            state: Some(CoverageState::LinkedAlias),
            fields: vec![
                DetailField {
                    name: t("Transport"),
                    value: t("Remote HTTP"),
                    mono: false,
                },
                DetailField {
                    name: t("Endpoint"),
                    value: t("https://shared.example.invalid/mcp"),
                    mono: true,
                },
                DetailField {
                    name: t("Enabled"),
                    value: t("Unknown in Copilot CLI, true in Kilo"),
                    mono: false,
                },
            ],
            credentials: vec![
                CredentialBinding {
                    name: t("bearer_token_env_var"),
                    client: Some(ClientId::Codex),
                    value: RedactedValue::hidden(),
                    differs: true,
                },
                CredentialBinding {
                    name: t("AMS_FAKE_TOKEN_B"),
                    client: Some(ClientId::Kiro),
                    value: RedactedValue::hidden(),
                    differs: true,
                },
            ],
            source_path: t("$CODEX_HOME/config.toml"),
            scope: Scope::User,
            ownership: Ownership::You,
            confidence: Confidence::Verified,
            diagnostics: vec![],
            has_raw: true,
            notices: vec![],
        })
    }

    fn raw(&self, item: ItemKey) -> Result<RawView, ServiceError> {
        self.note("raw");
        self.check("raw")?;
        let text: Vec<String> = self.raw_source().lines().map(redact_line).collect();
        Ok(RawView {
            key: item,
            title: t("primary-alias"),
            source_path: t("$CODEX_HOME/config.toml"),
            line_count: u32::try_from(text.len()).unwrap_or(0),
            text: t(&text.join("\n")),
            truncated: false,
            confidence: Confidence::Verified,
        })
    }

    fn coverage(&self, kind: ArtifactKind) -> Result<CoverageView, ServiceError> {
        self.note("coverage");
        self.check("coverage")?;
        let b = self.b();
        use CoverageState as S;
        let rows = match kind {
            ArtifactKind::Mcp => vec![
                CoverageRowView {
                    key: ItemKey(2),
                    label: t("collision"),
                    sub: t("remote https://one.example.invalid/mcp"),
                    credential_differs: false,
                    cells: eight(
                        [
                            cell(S::Present, "token reference AMS_FAKE_TOKEN_ONE"),
                            cell(S::Present, "input reference ams-fake-token-one"),
                            cell(S::Present, "bearer_token_env_var AMS_FAKE_TOKEN_ONE"),
                            cell(
                                S::Conflict,
                                "same name, endpoint https://two.example.invalid/mcp differs",
                            ),
                            cell(S::Present, "env reference AMS_FAKE_TOKEN_ONE"),
                        ],
                        [
                            cell(S::Present, "env AMS_FAKE_TOKEN_ONE"),
                            cell(S::Present, "env AMS_FAKE_TOKEN_ONE"),
                            cell(S::Present, "env AMS_FAKE_TOKEN_ONE"),
                        ],
                    ),
                },
                CoverageRowView {
                    key: ItemKey(2),
                    label: t("primary-alias"),
                    sub: t("remote https://shared.example.invalid/mcp"),
                    credential_differs: true,
                    cells: eight(
                        [
                            cell(S::Present, "header X-Fake-Header"),
                            cell(S::Present, "input ams-fake-token-a"),
                            cell(S::Present, "bearer_token_env_var AMS_FAKE_TOKEN_A"),
                            cell(S::LinkedAlias, "also named secondary-alias, same endpoint"),
                            cell(S::Present, "env reference AMS_FAKE_TOKEN_A"),
                        ],
                        [
                            cell(S::Present, "env AMS_FAKE_TOKEN_A"),
                            cell(S::Present, "env AMS_FAKE_TOKEN_A"),
                            cell_note(
                                S::Present,
                                "env AMS_FAKE_TOKEN_A in the older location",
                                "older location, read-only",
                                true,
                            ),
                        ],
                    ),
                },
                CoverageRowView {
                    key: ItemKey(5),
                    label: t("local-tool"),
                    sub: t("local ams-fake-tool --mode read"),
                    credential_differs: false,
                    cells: eight(
                        [
                            cell(S::Present, "env AMS_FAKE_LOCAL_TOKEN"),
                            cell(S::Present, "stdio"),
                            cell(
                                S::IntentionalOverride,
                                "extra env AMS_FAKE_MODE kept on purpose",
                            ),
                            cell(S::Missing, "present in Copilot CLI, missing in Kiro"),
                            cell(S::Missing, "present in Copilot CLI, missing in Kilo"),
                        ],
                        [
                            cell_note(
                                S::Present,
                                "in the local layer",
                                "local layer, read-only",
                                false,
                            ),
                            cell(S::Missing, "present in Copilot CLI, missing in Cursor"),
                            cell(S::Missing, "present in Copilot CLI, missing in Cline"),
                        ],
                    ),
                },
                CoverageRowView {
                    key: ItemKey(8),
                    label: t("project-only"),
                    sub: t("local ams-fake-tool --mode scan"),
                    credential_differs: false,
                    cells: eight(
                        [
                            cell(S::Missing, ""),
                            cell(S::Missing, ""),
                            cell(S::Missing, ""),
                            cell(S::Missing, ""),
                            cell(S::Missing, ""),
                        ],
                        [
                            cell_note(
                                S::Present,
                                "in the project layer",
                                "project layer, read-only",
                                false,
                            ),
                            cell(S::Missing, ""),
                            cell(S::Missing, ""),
                        ],
                    ),
                },
                CoverageRowView {
                    key: ItemKey(7),
                    label: t("remote-beta"),
                    sub: t("remote transport"),
                    credential_differs: false,
                    cells: eight(
                        [
                            cell(S::Present, ""),
                            cell(S::Present, ""),
                            cell(
                                S::Incompatible,
                                "client cannot represent a field of this definition",
                            ),
                            cell(S::Missing, ""),
                            cell(S::Missing, ""),
                        ],
                        [
                            cell(S::Present, ""),
                            cell(S::Present, ""),
                            cell(S::Present, ""),
                        ],
                    ),
                },
            ],
            ArtifactKind::Skill => vec![CoverageRowView {
                key: ItemKey(22),
                label: t("ams-valid-skill"),
                sub: t("license MIT"),
                credential_differs: false,
                cells: eight(
                    [
                        cell(S::Present, "$COPILOT_HOME/skills"),
                        cell(S::Present, ""),
                        cell(S::Present, "$HOME/.agents/skills"),
                        cell(S::Present, "$KIRO_HOME/skills"),
                        cell(S::Present, ""),
                    ],
                    [
                        cell(S::Present, "$HOME/.claude/skills"),
                        cell(S::Present, "$HOME/.cursor/skills"),
                        cell(S::Missing, ""),
                    ],
                ),
            }],
            ArtifactKind::Instruction => vec![CoverageRowView {
                key: ItemKey(32),
                label: t("Global guidance"),
                sub: t("AGENTS.md, steering"),
                credential_differs: false,
                cells: eight(
                    [
                        cell(S::Present, "copilot-instructions.md"),
                        cell(S::Present, "user-profile instructions"),
                        cell(S::Present, "AGENTS.override.md selected"),
                        cell(S::Present, "steering"),
                        cell(S::Present, "kilo.jsonc references"),
                    ],
                    [
                        cell(S::Present, "CLAUDE.md"),
                        cell(S::Present, "rules folder"),
                        cell(S::Present, "rules folder"),
                    ],
                ),
            }],
        };
        Ok(CoverageView {
            generation: 1,
            freshness: if b.stale {
                Freshness::Stale
            } else {
                Freshness::Fresh
            },
            kind,
            rows: if b.empty_coverage { vec![] } else { rows },
            columns: ClientId::ALL
                .iter()
                .map(|c| CoverageColumn {
                    client: *c,
                    name: t(c.label()),
                    version_state: t(match c {
                        ClientId::CopilotCli | ClientId::CopilotVsCode => "unverified",
                        ClientId::ClaudeCode => "verified 2.1.341",
                        ClientId::Cursor => "verified 3.34.23",
                        ClientId::Cline => "verified 4.1.30",
                        _ => "verified",
                    }),
                })
                .collect(),
            footnote: t(
                "Read-only and not readable. A read-only note under a cell means the layer or location is shown and never written. Not readable (kept by the client outside files): Claude Code: the per-project on and off choice of a server; Cursor: the User Rules of the editor.",
            ),
        })
    }

    fn settings(&self) -> Result<SettingsView, ServiceError> {
        self.note("settings");
        self.check("settings")?;
        Ok(self
            .settings
            .lock()
            .map(|g| g.clone())
            .unwrap_or(SettingsView {
                mode: Mode::ReadOnly,
                theme: Theme::System,
                custom_folders: vec![],
            }))
    }

    fn set_mode(&self, mode: Mode) -> Result<SettingsView, ServiceError> {
        self.note("set_mode");
        if let Ok(mut s) = self.settings.lock() {
            s.mode = mode;
        }
        self.settings()
    }

    fn set_theme(&self, theme: Theme) -> Result<SettingsView, ServiceError> {
        self.note("set_theme");
        if let Ok(mut s) = self.settings.lock() {
            s.theme = theme;
        }
        self.settings()
    }

    fn add_custom_folder(&self, input: &str) -> Result<SettingsView, ServiceError> {
        self.note("add_custom_folder");
        if input.contains("..") {
            return Err(err("AMS-PLT-004", "That folder path was refused"));
        }
        if let Ok(mut s) = self.settings.lock() {
            let id = ItemKey(900 + s.custom_folders.len() as u64);
            s.custom_folders.push(CustomFolder {
                id,
                display: t(input),
                status: t("Readable, no recursive search"),
            });
        }
        self.settings()
    }

    fn remove_custom_folder(&self, id: ItemKey) -> Result<SettingsView, ServiceError> {
        self.note("remove_custom_folder");
        if let Ok(mut s) = self.settings.lock() {
            s.custom_folders.retain(|f| f.id != id);
        }
        self.settings()
    }

    fn about(&self) -> AboutView {
        AboutView {
            version: t("0.2.0"),
            licence: t("Apache-2.0"),
            notices: vec![
                t(
                    "Slint 1.19.1, Slint Royalty-free License 2.0. The licence text is in LICENSES\\LicenseRef-Slint-Royalty-free-2.0.md next to the application.",
                ),
                t(
                    "Every other third-party component and its licence is listed in THIRD-PARTY-NOTICES.txt next to the application.",
                ),
            ],
        }
    }

    fn check_for_updates(&self, cancel: &CancelToken) -> Result<UpdateCheck, ServiceError> {
        self.note("check_for_updates");
        if cancel.is_cancelled() {
            return Err(err("AMS-SVC-001", "The check was cancelled"));
        }
        match self.b().update.unwrap_or(UpdateOutcome::UpToDate) {
            UpdateOutcome::UpToDate => Ok(UpdateCheck::UpToDate {
                running: t("0.2.0"),
            }),
            UpdateOutcome::Available => Ok(UpdateCheck::Available {
                latest: t("0.2.0"),
                release_url: t(
                    "https://github.com/example-org/agentmindstudio/releases/tag/v0.2.0",
                ),
            }),
            UpdateOutcome::NewerBuild => Ok(UpdateCheck::NewerBuild {
                running: t("0.3.0"),
                latest: t("0.2.0"),
            }),
            UpdateOutcome::NoRelease => Ok(UpdateCheck::NoRelease),
            UpdateOutcome::Error => {
                Err(err("AMS-NET-007", "AMS could not reach the release server"))
            }
        }
    }

    fn open_release_page(&self) -> Result<(), ServiceError> {
        self.note("open_release_page");
        Ok(())
    }
}
