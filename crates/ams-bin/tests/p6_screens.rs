#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::print_stdout
)]
//! The Clients, Inventory and Coverage screens for Claude Code, Cursor and Cline (AMS-D129), on the
//! real service over a sandbox profile under `%TEMP%` built from the client fixtures. The view
//! models are read from the service; the screens run headless on the Slint testing backend, so no
//! window opens and no operating-system input is sent. No client program is started and no real
//! client file is read or written.
mod common;

use ams_app::app::WriteHooks;
use ams_service_api::{Service, WriteService};
use ams_ui::Appearance;
use ams_ui::headless::{Headless, Page};
use ams_view::{
    ArtifactKind, ClientId, ClientView, ClientsView, CoverageState, CoverageView, InventoryQuery,
    InventoryTree, ItemKey, NodeKind,
};
use common::Profile;
use common::write::World;

const CLAUDE_VERSION: &str = "2.1.341";
const CURSOR_VERSION: &str = "3.34.23";
const CLINE_VERSION: &str = "4.1.30";

fn install(p: &Profile, claude: &str, cursor: &str, cline: &str) {
    p.write(
        &format!(".vscode/extensions/anthropic.claude-code-{claude}-win32-x64/package.json"),
        format!("{{\"name\":\"claude-code\",\"version\":\"{claude}\"}}").as_bytes(),
    );
    p.write(
        "AppData/Local/Programs/cursor/resources/app/package.json",
        format!("{{\"name\":\"cursor\",\"version\":\"{cursor}\"}}").as_bytes(),
    );
    p.write(
        &format!(".vscode/extensions/saoudrizwan.claude-dev-{cline}/package.json"),
        format!("{{\"name\":\"claude-dev\",\"version\":\"{cline}\"}}").as_bytes(),
    );
}

/// The five earlier surfaces, then Claude Code (with its project file), Cursor and Cline (with a
/// file at each older location), from the fixtures, at the verified versions unless given.
fn sandbox_with(tag: &str, claude: &str, cursor: &str, cline: &str) -> World {
    sandbox_kilo(tag, claude, cursor, cline, &[])
}

/// The same, with one Kilo extension folder per version given.
fn sandbox_kilo(tag: &str, claude: &str, cursor: &str, cline: &str, kilo: &[&str]) -> World {
    let p = Profile::new(tag);
    if !kilo.is_empty() {
        // plant the installs here, so the world keeps these Kilo versions and adds no other
        p.install_client_versions("0.125.0", kilo[0]);
    }
    for v in kilo {
        p.write(
            &format!(".vscode/extensions/kilocode.kilo-code-{v}-win32-x64/package.json"),
            format!("{{\"name\":\"kilo-code\",\"version\":\"{v}\"}}").as_bytes(),
        );
    }
    p.five_surfaces();
    p.copy_case("claude-code", "mcp", "valid-layers");
    // the project file of the fixture, with one server only the project layer holds (a generated case)
    let project = std::fs::read(
        common::fixtures_clients()
            .join("claude-code/mcp/cases/valid-layers/project-layer/.mcp.json"),
    )
    .unwrap();
    let mut doc: serde_json::Value = serde_json::from_slice(&project).unwrap();
    doc["mcpServers"]["project-only"] = serde_json::json!({
        "type": "stdio",
        "command": "ams-fake-tool",
        "args": ["--mode", "scan"]
    });
    p.write(".mcp.json", &serde_json::to_vec_pretty(&doc).unwrap());
    p.copy_case("claude-code", "instruction", "claude-md-only");
    p.copy_case("cursor", "instruction", "mdc-activation-set");
    p.copy_case("cline", "instruction", "agents-md");
    p.copy_case("claude-code", "skill", "valid");
    p.copy_case("cursor", "skill", "valid");
    p.copy_case("cursor", "mcp", "valid-layers");
    p.copy_case("cline", "mcp", "valid-layers");
    let older = std::fs::read(
        p.home
            .join("AppData/Roaming/Code/User/globalStorage/saoudrizwan.claude-dev/settings/cline_mcp_settings.json"),
    )
    .unwrap();
    p.write("Documents/Cline/MCP/cline_mcp_settings.json", &older);
    install(&p, claude, cursor, cline);
    World::over_with(p, WriteHooks::default(), ams_app::build_registry().unwrap())
}

fn sandbox(tag: &str) -> World {
    sandbox_with(tag, CLAUDE_VERSION, CURSOR_VERSION, CLINE_VERSION)
}

fn client(v: &ClientsView, id: ClientId) -> &ClientView {
    v.clients.iter().find(|c| c.id == id).unwrap()
}

fn layer<'a>(c: &'a ClientView, name: &str) -> &'a ams_view::LayerView {
    c.layers
        .iter()
        .find(|l| l.name.as_str() == name)
        .unwrap_or_else(|| {
            panic!(
                "no layer {name} in {:?}",
                c.layers.iter().map(|l| l.name.as_str()).collect::<Vec<_>>()
            )
        })
}

fn tree(w: &World, kind: ArtifactKind) -> InventoryTree {
    w.svc.inventory(kind, &InventoryQuery::default()).unwrap()
}

fn coverage(w: &World, kind: ArtifactKind) -> CoverageView {
    w.svc.coverage(kind).unwrap()
}

// ------------------------------------------------------------------------------------ Clients

#[test]
fn clients_lists_eight_clients_and_claude_code_shows_four_kinds_of_layer() {
    let w = sandbox("p6-clients-claude");
    let v = w.svc.clients().unwrap();
    assert_eq!(v.clients.len(), 8, "one view per client of the matrix");
    assert_eq!(
        v.clients.iter().map(|c| c.id).collect::<Vec<_>>(),
        ClientId::ALL.to_vec()
    );
    let c = client(&v, ClientId::ClaudeCode);
    assert_eq!(
        c.client_line.as_str(),
        "Claude Code, VS Code extension 2.1.341"
    );
    assert_eq!(c.version_state.as_str(), "Verified for 2.1.341");
    assert!(
        c.not_readable
            .as_str()
            .starts_with("Not readable (kept by the client outside files)")
    );
    assert!(
        c.not_readable
            .as_str()
            .contains("per-project on and off choice of a server")
    );

    let managed = layer(c, "Managed policy");
    assert!(!managed.writable);
    assert_eq!(managed.note.as_str(), "Not present.");
    let local = layer(c, "Local layer");
    assert!(!local.writable, "the local layer is read-only");
    assert_eq!(local.note.as_str(), "Read only. Written by the client.");
    assert!(local.path.as_str().ends_with("projects.<path>.mcpServers"));
    let project = layer(c, "Project layer");
    assert!(!project.writable);
    assert_eq!(project.path.as_str(), "$HOME/.mcp.json");

    let user = layer(c, "User layer");
    assert!(user.writable, "the user scope is the one that is written");
    assert_eq!(user.badge.as_str(), "Verified 2.1.341");
    assert!(!user.badge_warn);
    assert_eq!(user.note.as_str(), "Only this text is edited.");
    assert_eq!(
        user.access.as_str(),
        "Yes, through plan review (file hash checked)"
    );
    assert_eq!(
        user.format.as_str(),
        "JSON, only the mcpServers text is edited"
    );
    assert!(user.path.as_str().ends_with("\u{203a} mcpServers"));
    assert!(
        user.plan_warning
            .as_str()
            .contains("also holds the client's own account and app state")
    );
    assert!(
        user.plan_warning
            .as_str()
            .contains("refused if the file changed since the plan")
    );
    assert_eq!(
        c.layers.iter().filter(|l| l.writable).count(),
        1,
        "only one layer of Claude Code is written"
    );
    // nearest first: the managed policy before the local layer, the user layer after the project file
    let pos = |n: &str| c.layers.iter().position(|l| l.name.as_str() == n).unwrap();
    assert!(pos("Managed policy") < pos("Local layer"));
    assert!(pos("Local layer") < pos("Project layer"));
    assert!(pos("Project layer") < pos("User layer"));
    assert_eq!(
        c.health,
        ams_view::Health::Ready,
        "the verified surface at a verified version is ready"
    );
}

#[test]
fn cursor_has_one_written_layer_and_no_deprecated_block() {
    let w = sandbox("p6-clients-cursor");
    let v = w.svc.clients().unwrap();
    let c = client(&v, ClientId::Cursor);
    assert_eq!(c.client_line.as_str(), "Cursor, application 3.34.23");
    assert_eq!(c.version_state.as_str(), "Verified for 3.34.23");
    let user = layer(c, "User layer");
    assert!(user.writable);
    assert_eq!(user.badge.as_str(), "Verified 3.34.23");
    assert_eq!(user.access.as_str(), "Yes, through plan review");
    assert!(c.deprecated_notice.as_str().is_empty());
    assert_eq!(
        c.layers
            .iter()
            .filter(|l| l.path.as_str() == "$HOME/.cursor/mcp.json")
            .count(),
        1,
        "the state declaration of the same file is folded into the user layer, not listed twice"
    );
    assert!(
        c.not_readable.as_str().contains("User Rules"),
        "{}",
        c.not_readable.as_str()
    );
}

#[test]
fn cline_shows_its_older_locations_as_deprecated_read_only_sources_with_a_warning() {
    let w = sandbox("p6-clients-cline");
    let v = w.svc.clients().unwrap();
    let c = client(&v, ClientId::Cline);
    assert_eq!(c.client_line.as_str(), "Cline, VS Code extension 4.1.30");
    let docs = layer(c, "Older location: Documents");
    let code = layer(c, "Older location: VS Code storage");
    for l in [docs, code] {
        assert!(l.deprecated);
        assert!(!l.writable);
        assert_eq!(l.note.as_str(), "Read only. Never written, never moved.");
        assert!(l.badge.as_str().is_empty());
        assert!(l.access.as_str().starts_with("No. Deprecated location"));
    }
    assert!(
        c.deprecated_notice
            .as_str()
            .starts_with("Cline still reads two older settings files")
    );
    assert!(c.deprecated_notice.as_str().contains("does not move them"));
    assert!(
        c.deprecated_notice
            .as_str()
            .contains("may overwrite this file")
    );
    let user = layer(c, "User layer");
    assert!(user.writable && !user.deprecated);
    assert_eq!(user.badge.as_str(), "Verified 4.1.30");
    // the older locations come before the user layer
    let pos = |n: &str| c.layers.iter().position(|l| l.name.as_str() == n).unwrap();
    assert!(pos("Older location: Documents") < pos("User layer"));
    assert!(pos("Older location: VS Code storage") < pos("User layer"));
    assert!(
        c.not_readable
            .as_str()
            .contains("on and off switch of each rule and skill")
    );
}

#[test]
fn an_unverified_version_shows_a_warning_chip_and_the_layer_turns_read_only() {
    let w = sandbox_with("p6-clients-version", "2.1.342", CURSOR_VERSION, "4.2.0");
    let v = w.svc.clients().unwrap();
    for (id, name) in [
        (ClientId::ClaudeCode, "User layer"),
        (ClientId::Cline, "User layer"),
    ] {
        let c = client(&v, id);
        let l = layer(c, name);
        assert!(!l.writable, "{id:?} is read-only at an unverified version");
        assert_eq!(l.badge.as_str(), "Version unverified. Writes blocked");
        assert!(l.badge_warn);
        assert!(
            l.access
                .as_str()
                .starts_with("No. The version is not verified")
        );
        assert!(l.plan_warning.as_str().is_empty(), "no plan can be made");
        assert!(
            c.version_state.as_str().contains("Writes blocked"),
            "{}",
            c.version_state.as_str()
        );
        assert_eq!(c.health, ams_view::Health::Unverified);
    }
    // Cursor stays verified
    assert_eq!(
        layer(client(&v, ClientId::Cursor), "User layer")
            .badge
            .as_str(),
        "Verified 3.34.23"
    );
}

#[test]
fn the_five_earlier_clients_get_none_of_the_new_lines() {
    let w = sandbox("p6-clients-five");
    let v = w.svc.clients().unwrap();
    for id in [
        ClientId::CopilotCli,
        ClientId::CopilotVsCode,
        ClientId::Codex,
        ClientId::Kiro,
    ] {
        let c = client(&v, id);
        assert!(c.client_line.as_str().is_empty(), "{id:?}");
        assert!(c.version_state.as_str().is_empty());
        assert!(c.deprecated_notice.as_str().is_empty());
        assert!(c.not_readable.as_str().is_empty());
        for l in &c.layers {
            assert!(l.badge.as_str().is_empty() && !l.deprecated && l.access.as_str().is_empty());
            assert!(l.note.as_str().is_empty() && l.plan_warning.as_str().is_empty());
        }
    }
}

// -------------------------------------------------------------------------------------- Kilo

fn kilo_sandbox(tag: &str, versions: &[&str]) -> World {
    sandbox_kilo(tag, CLAUDE_VERSION, CURSOR_VERSION, CLINE_VERSION, versions)
}

fn kilo_column(w: &World) -> String {
    coverage(w, ArtifactKind::Mcp)
        .columns
        .iter()
        .find(|c| c.client == ClientId::Kilo)
        .unwrap()
        .version_state
        .as_str()
        .to_owned()
}

fn assert_kilo_proved(w: &World) {
    let v = w.svc.clients().unwrap();
    let c = client(&v, ClientId::Kilo);
    assert_eq!(c.health, ams_view::Health::Ready);
    assert_eq!(c.version_state.as_str(), "Verified for 7.8.40");
    assert_eq!(c.client_line.as_str(), "Kilo, VS Code extension 7.8.40");
    assert!(
        c.note.as_str().ends_with("; instructions unverified"),
        "{}",
        c.note.as_str()
    );
    assert_eq!(kilo_column(w), "verified 7.8.40");
}

#[test]
fn kilo_shows_the_proved_mcp_row_at_7_8_40_and_says_instructions_apart() {
    assert_kilo_proved(&kilo_sandbox("p6-kilo-one", &["7.8.40"]));
}

#[test]
fn kilo_with_an_older_and_the_proved_folder_shows_the_newest() {
    assert_kilo_proved(&kilo_sandbox("p6-kilo-two", &["7.8.14", "7.8.40"]));
}

#[test]
fn kilo_outside_the_proved_range_stays_unverified_with_writes_blocked() {
    for versions in [&["7.8.14"][..], &["7.8.14", "7.9.0"][..]] {
        let w = kilo_sandbox("p6-kilo-out", versions);
        let v = w.svc.clients().unwrap();
        let c = client(&v, ClientId::Kilo);
        assert_eq!(c.health, ams_view::Health::Unverified, "{versions:?}");
        assert!(
            c.version_state.as_str().contains("Writes blocked"),
            "{}",
            c.version_state.as_str()
        );
        assert_eq!(kilo_column(&w), "unverified");
    }
}
// ----------------------------------------------------------------------------------- Inventory

#[test]
fn inventory_binding_rows_say_read_only_and_deprecated() {
    let w = sandbox("p6-inventory");
    let t = tree(&w, ArtifactKind::Mcp);
    let bindings: Vec<(&str, &str)> = t
        .nodes
        .iter()
        .filter(|n| n.kind == NodeKind::Binding)
        .map(|n| (n.label.as_str(), n.status.as_str()))
        .collect();
    let status_of = |label: &str| {
        bindings
            .iter()
            .find(|(l, _)| l.starts_with(label))
            .unwrap_or_else(|| panic!("no binding {label} in {bindings:?}"))
            .1
    };
    assert!(
        bindings
            .iter()
            .any(|(l, s)| l.starts_with("Claude Code, user layer") && !s.contains("read-only"))
    );
    assert!(
        bindings
            .iter()
            .any(|(l, _)| l.starts_with("Cursor, user layer"))
    );
    assert!(
        bindings
            .iter()
            .any(|(l, s)| l.starts_with("Cline, user layer") && !s.contains("read-only"))
    );
    assert!(
        bindings
            .iter()
            .any(|(l, s)| l.starts_with("Cline, older location") && *s == "Deprecated, read-only"),
        "{bindings:?}"
    );
    assert!(
        bindings
            .iter()
            .any(|(l, s)| l.starts_with("Claude Code, project layer") && s.contains("read-only")),
        "{bindings:?}"
    );
    // the five earlier clients keep their rows
    assert!(!status_of("Codex, user layer").contains("read-only"));
    // the group header counts every binding, the older location included
    let header = &t.nodes[0];
    let n: usize = header
        .status
        .as_str()
        .split(", ")
        .nth(1)
        .and_then(|s| s.split(' ').next())
        .and_then(|s| s.parse().ok())
        .unwrap();
    assert_eq!(n, bindings.len(), "{}", header.status.as_str());
}

fn group_key(t: &InventoryTree, name: &str) -> ItemKey {
    t.nodes
        .iter()
        .find(|n| n.kind == NodeKind::Logical && n.label.as_str() == name)
        .unwrap_or_else(|| panic!("no item {name}"))
        .key
}

#[test]
fn inventory_detail_has_the_binding_access_row_and_the_deprecated_warning() {
    let w = sandbox("p6-inventory-detail");
    let t = tree(&w, ArtifactKind::Mcp);
    let d = w.svc.detail(group_key(&t, "primary-alias")).unwrap();
    let field = |n: &str| {
        d.fields
            .iter()
            .find(|f| f.name.as_str() == n)
            .map(|f| f.value.as_str().to_owned())
    };
    let access = field("Binding access").expect("a Binding access row");
    assert!(access.starts_with("Writable in "), "{access}");
    assert!(access.contains("Read-only in "), "{access}");
    assert!(access.contains("Cline older location"), "{access}");
    assert!(
        field("Enabled")
            .unwrap()
            .contains("Claude Code per-project choice: not readable"),
        "{:?}",
        field("Enabled")
    );
    assert!(
        d.notices
            .iter()
            .any(|n| n.as_str() == "Cline, older location: this binding comes from a deprecated file. It is shown, never written or moved."),
        "{:?}",
        d.notices
    );
}

#[test]
fn a_group_of_the_five_earlier_clients_gets_no_binding_access_row_and_no_notice() {
    let w = sandbox("p6-inventory-five");
    let t = tree(&w, ArtifactKind::Mcp);
    // an item only the earlier clients hold
    let only_old = t
        .nodes
        .iter()
        .filter(|n| n.kind == NodeKind::Logical)
        .find(|n| {
            let d = w.svc.detail(n.key).unwrap();
            !d.fields.iter().any(|f| {
                f.name.as_str() == "Found in"
                    && ["Claude Code", "Cursor", "Cline"]
                        .iter()
                        .any(|c| f.value.as_str().contains(c))
            })
        });
    if let Some(n) = only_old {
        let d = w.svc.detail(n.key).unwrap();
        assert!(!d.fields.iter().any(|f| f.name.as_str() == "Binding access"));
        assert!(d.notices.is_empty());
    }
}

#[test]
fn a_cell_that_holds_only_read_only_bindings_is_never_offered_a_change() {
    let w = sandbox("p6-actions");
    let actions = w.write.coverage_actions(ArtifactKind::Mcp).unwrap();
    for row in &actions.rows {
        for client in [ClientId::ClaudeCode, ClientId::Cursor, ClientId::Cline] {
            let cell = &row.cells[client.index()];
            if let Some(reason) = &cell.read_only {
                assert!(
                    cell.binding.is_none(),
                    "{} has no binding to change",
                    row.label.as_str()
                );
                assert!(
                    reason.as_str().contains("never written"),
                    "{}",
                    reason.as_str()
                );
            }
            // a binding that can be changed is never one from a deprecated or read-only place
            if let Some(b) = cell.binding {
                assert!(w.svc.detail(b).is_ok());
            }
        }
    }
    assert!(
        actions
            .rows
            .iter()
            .any(|r| r.cells[ClientId::Cline.index()].read_only.is_some()
                || r.cells[ClientId::ClaudeCode.index()].read_only.is_some()),
        "the fixtures hold a binding only in a read-only place"
    );
}

// ------------------------------------------------------------------------------------ Coverage

#[test]
fn coverage_has_eight_columns_with_a_version_line_and_a_footnote() {
    let w = sandbox("p6-coverage");
    let c = coverage(&w, ArtifactKind::Mcp);
    assert_eq!(c.columns.len(), 8);
    let states: Vec<(&str, &str)> = c
        .columns
        .iter()
        .map(|x| (x.name.as_str(), x.version_state.as_str()))
        .collect();
    assert_eq!(states[5], ("Claude Code", "verified 2.1.341"));
    assert_eq!(states[6], ("Cursor", "verified 3.34.23"));
    assert_eq!(states[7], ("Cline", "verified 4.1.30"));
    assert_eq!(states[0].1, "unverified", "Copilot CLI");
    assert_eq!(states[4], ("Kilo", "verified 7.8.40"));
    assert_eq!(states[1].1, "unverified", "Copilot VS Code");
    for r in &c.rows {
        assert_eq!(r.cells.len(), 8);
    }
    let f = c.footnote.as_str();
    assert!(f.starts_with("Read-only and not readable."), "{f}");
    assert!(
        f.contains("Claude Code: the per-project on and off choice of a server"),
        "{f}"
    );
    assert!(f.contains("Cursor: the User Rules of the editor"), "{f}");
}

#[test]
fn coverage_cells_for_read_only_places_keep_the_state_and_add_a_note() {
    let w = sandbox("p6-coverage-notes");
    let c = coverage(&w, ArtifactKind::Mcp);
    let mut notes: Vec<(String, ClientId, CoverageState, String, bool)> = Vec::new();
    for r in &c.rows {
        for id in ClientId::ALL {
            let cell = &r.cells[id.index()];
            if !cell.note.as_str().is_empty() {
                notes.push((
                    r.label.as_str().to_owned(),
                    id,
                    cell.state,
                    cell.note.as_str().to_owned(),
                    cell.deprecated,
                ));
            }
        }
    }
    assert!(
        !notes.is_empty(),
        "the fixtures hold bindings in read-only places"
    );
    for (_, id, state, note, deprecated) in &notes {
        assert!(
            matches!(
                id,
                ClientId::ClaudeCode | ClientId::Cursor | ClientId::Cline
            ),
            "only the three newer clients carry a note"
        );
        assert!(
            matches!(state, CoverageState::Present | CoverageState::Conflict),
            "a read-only binding keeps its structural state, not a state of its own: {state:?}"
        );
        assert!(note.ends_with("read-only"), "{note}");
        assert_eq!(*deprecated, note.starts_with("older location"));
    }
    for r in &c.rows {
        for id in [
            ClientId::CopilotCli,
            ClientId::CopilotVsCode,
            ClientId::Codex,
            ClientId::Kiro,
            ClientId::Kilo,
        ] {
            assert!(r.cells[id.index()].note.as_str().is_empty());
            assert!(!r.cells[id.index()].deprecated);
        }
    }
}

#[test]
fn skills_and_instructions_tabs_have_the_three_clients_from_the_same_pattern() {
    let w = sandbox("p6-coverage-kinds");
    for kind in [ArtifactKind::Skill, ArtifactKind::Instruction] {
        let c = coverage(&w, kind);
        assert_eq!(c.columns.len(), 8, "{kind:?}");
        assert!(!c.footnote.as_str().is_empty());
        for r in &c.rows {
            assert_eq!(r.cells.len(), 8);
        }
    }
    let ins = coverage(&w, ArtifactKind::Instruction);
    assert!(
        ins.rows
            .iter()
            .any(|r| r.cells[ClientId::ClaudeCode.index()].state == CoverageState::Present),
        "Claude Code reads CLAUDE.md"
    );
    // instructions are compared, never written (INV-8): no operation is offered for them
    let acts = w.write.coverage_actions(ArtifactKind::Instruction).unwrap();
    for row in &acts.rows {
        for c in ClientId::ALL {
            assert!(acts.offered(row, c).is_empty());
        }
    }
}

// ------------------------------------------------------------------------------- the screens

fn open(w: &World, dark: bool, text_scale: f32) -> Headless {
    let ui = Headless::open(
        w.svc.clone(),
        Appearance {
            dark: Some(dark),
            high_contrast: false,
            reduce_motion: true,
            text_scale,
        },
    );
    ui.scan();
    ui
}

fn run_on_own_thread(f: impl FnOnce() + Send) {
    // the testing backend keeps the window in thread locals: one window per thread
    std::thread::scope(|s| {
        s.spawn(f).join().unwrap();
    });
}

fn has(ui: &Headless, needle: &str) -> bool {
    ui.strings().iter().any(|s| s.contains(needle))
}

#[test]
fn the_clients_screen_names_every_new_string_of_the_sketch() {
    let w = sandbox("p6-screen-clients");
    run_on_own_thread(|| {
        let ui = open(&w, true, 1.0);
        ui.resize(1280.0, 1400.0);
        ui.go(Page::Clients);
        // the tab strip names all eight clients
        for name in [
            "Copilot CLI",
            "Copilot VS Code",
            "Codex",
            "Kiro",
            "Kilo",
            "Claude Code",
            "Cursor",
            "Cline",
        ] {
            assert!(ui.strings().iter().any(|s| s == name), "tab {name}");
        }
        ui.select_client(5);
        ui.select_layer_named("User layer");
        for s in [
            "Verified 2.1.341",
            "Read-only",
            "Local layer",
            "Managed policy",
            "Project layer",
            "Only this text is edited.",
            "Read only. Written by the client.",
            "Claude Code, VS Code extension 2.1.341",
            "Verified for 2.1.341",
            "Plan warning",
            "also holds the client's own account and app state",
            "Not readable (kept by the client outside files)",
        ] {
            assert!(has(&ui, s), "Claude Code tab lacks {s}");
        }
        ui.select_client(7);
        for s in [
            "Deprecated",
            "Older location: Documents",
            "Older location: VS Code storage",
            "Read only. Never written, never moved.",
            "Deprecated location in use",
            "Verified 4.1.30",
        ] {
            assert!(has(&ui, s), "Cline tab lacks {s}");
        }
    });
}

#[test]
fn the_inventory_screen_shows_the_new_bindings_and_filters_by_the_new_clients() {
    let w = sandbox("p6-screen-inventory");
    run_on_own_thread(|| {
        let ui = open(&w, false, 1.0);
        ui.resize(1280.0, 1600.0);
        ui.go(Page::Inventory);
        for s in [
            "Claude Code, user layer",
            "Cursor, user layer",
            "Cline, older location",
            "Deprecated, read-only",
        ] {
            assert!(has(&ui, s), "Inventory lacks {s}");
        }
    });
}

#[test]
fn the_coverage_screen_shows_eight_columns_notes_footnote_and_the_legend_wording() {
    let w = sandbox("p6-screen-coverage");
    run_on_own_thread(|| {
        let ui = open(&w, true, 1.0);
        ui.resize(1600.0, 1400.0);
        ui.go(Page::Coverage);
        for s in [
            "Column 6, Claude Code, verified 2.1.341",
            "Column 7, Cursor, verified 3.34.23",
            "Column 8, Cline, verified 4.1.30",
            "Column 1, Copilot CLI, unverified",
            "Read-only and not readable.",
            "Name collision, deprecated location",
            "older location, read-only",
            "Column note: verified for the exact version, or unverified (writes blocked).",
        ] {
            assert!(has(&ui, s), "Coverage lacks {s}");
        }
        for kind in [ArtifactKind::Skill, ArtifactKind::Instruction] {
            ui.select_kind(kind);
            assert!(has(&ui, "Column 8, Cline, verified 4.1.30"), "{kind:?}");
        }
    });
}

// ------------------------------------------------------------------------------------ evidence

/// Renders the built Clients (Claude Code and Cline), Inventory and Coverage screens, light and
/// dark, from the sandbox profile, with the software renderer (no window on screen), to the folder
/// named by `AMS_P6_SHOTS` (default: a folder under the temporary directory). Run on demand:
/// `cargo test -p agentmindstudio --test p6_screens evidence -- --ignored --nocapture`.
/// The pictures are evidence, not repository content.
#[test]
#[ignore = "writes PNG files outside the repository"]
fn evidence() {
    let dir = std::env::var_os("AMS_P6_SHOTS")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::env::temp_dir().join("ams-p6-shots"));
    let w = sandbox("p6-evidence");
    run_on_own_thread(|| {
        for (dark, tag) in [(true, "dark"), (false, "light")] {
            let ui = open(&w, dark, 1.0);
            ui.resize(1280.0, 880.0);
            let shot = |name: &str| {
                let (png, x, y) = ui.snapshot_png();
                std::fs::create_dir_all(&dir).unwrap();
                std::fs::write(dir.join(format!("{name}-{tag}.png")), png).unwrap();
                println!("{name}-{tag}.png {x}x{y}");
            };
            ui.go(Page::Clients);
            ui.select_client(5);
            ui.select_layer_named("User layer");
            shot("clients");
            ui.select_client(7);
            ui.select_layer_named("User layer");
            shot("clients-cline");
            ui.go(Page::Inventory);
            // the key of the scan the window just ran
            ui.open_item(group_key(&tree(&w, ArtifactKind::Mcp), "primary-alias"));
            shot("inventory");
            ui.go(Page::Coverage);
            shot("coverage");
            if dark {
                ui.resize(980.0, 880.0);
                shot("coverage-narrow-scroll");
                ui.resize(1280.0, 880.0);
                ui.set_text_scale(2.25);
                ui.go(Page::Clients);
                ui.select_client(5);
                shot("clients-text-2-25");
                ui.set_text_scale(1.0);
            }
        }
    });
}
