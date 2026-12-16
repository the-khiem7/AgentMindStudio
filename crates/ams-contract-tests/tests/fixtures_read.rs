//! Fixture-driven read tests: every case of every manifest under `fixtures/clients` is read
//! through the real read service with the real adapters, over fake filesystems. Two checks per
//! case: the parse state of every target the manifest names, and a snapshot of the whole
//! normalized output for the client (checked in under `tests/snapshots`).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod common;

use ams_adapter_api::model::ParseState;
use ams_core::inventory::{Inventory, Item, ItemBody};
use common::fixtures::*;

/// (client folder, adapter id, closer-layer file naming is handled by the harness)
const CLIENTS: [(&str, &str); 5] = [
    ("codex", "codex"),
    ("kiro", "kiro"),
    ("kilo", "kilo"),
    ("copilot-cli", "copilot-cli"),
    ("copilot-vscode", "copilot-vscode"),
];

/// The MCP source declaration of each adapter.
fn mcp_decl(adapter: &str) -> &'static str {
    match adapter {
        "codex" => "codex.config",
        "kiro" => "kiro.mcp",
        "kilo" => "kilo.config",
        "copilot-cli" => "copilot-cli.mcp",
        _ => "copilot-vscode.mcp",
    }
}

/// The folder that stands for the closer layer in a case, when it has one.
fn closer_dir(files: &[(String, Vec<u8>)]) -> Option<&'static str> {
    ["project-layer", "layer-workspace"]
        .into_iter()
        .find(|d| files.iter().any(|(p, _)| p.split('/').next() == Some(*d)))
}

fn word(s: ParseState) -> &'static str {
    match s {
        ParseState::Valid | ParseState::Ambiguous => "valid",
        ParseState::Empty => "empty",
        ParseState::NotFound => "absent",
        ParseState::Malformed => "malformed",
        ParseState::Unreadable => "unreadable",
        ParseState::UnsupportedSchema => "unsupported",
    }
}

fn mine<'a>(inv: &'a Inventory, adapter: &str) -> Vec<&'a Item> {
    inv.items
        .iter()
        .filter(|i| i.adapters.iter().any(|a| a.0 == adapter))
        .collect()
}

/// The state this implementation reports for one manifest target, in the manifest's words.
fn actual(artefact: &str, adapter: &str, inv: &Inventory, target: &str) -> String {
    let items = mine(inv, adapter);
    match artefact {
        "mcp" | "profile-resolution" => {
            let (layer, decl) = match target {
                "closer layer" => ("project-layer", mcp_decl(adapter)),
                "profile metadata" | "active profile" => ("user", "copilot-vscode.profiles"),
                _ => ("user", mcp_decl(adapter)),
            };
            let layer_name = inv
                .sources
                .iter()
                .find(|s| s.layer.kind == ams_core::inventory::LayerKind::Custom)
                .map_or(layer.to_owned(), |s| s.layer.name.clone());
            let layer = if target == "closer layer" {
                layer_name.as_str()
            } else {
                "user"
            };
            let mut state = source_state(inv, decl, layer).unwrap_or(ParseState::NotFound);
            if adapter == "kilo" && state == ParseState::NotFound {
                // the `.json` form of the same config
                state = source_state(inv, "kilo.config.json", layer).unwrap_or(state);
            }
            // an active profile that was derived from files is `valid`; the metadata is read
            // even when no profile file exists
            word(state).to_owned()
        }
        "skill" => {
            if target == "skills root" {
                let any_valid = inv
                    .sources
                    .iter()
                    .filter(|s| s.consumers.iter().any(|c| c.adapter.0 == adapter))
                    .filter(|s| s.shape == ams_adapter_api::model::SourceShape::SkillRoot)
                    .map(|s| s.state)
                    .max_by_key(|s| match s {
                        ParseState::Valid => 3,
                        ParseState::Empty => 2,
                        _ => 1,
                    });
                return word(any_valid.unwrap_or(ParseState::NotFound)).to_owned();
            }
            let found = items.iter().find(|i| match &i.body {
                ItemBody::Skill(s) => {
                    s.dir_name.as_str() == target
                        || s.name.as_ref().is_some_and(|n| n.as_str() == target)
                }
                _ => false,
            });
            found.map_or("absent", |i| word(i.state)).to_owned()
        }
        _ => {
            if target == "config" {
                let decl = mcp_decl(adapter);
                let mut state = source_state(inv, decl, "user").unwrap_or(ParseState::NotFound);
                if adapter == "kilo" && state == ParseState::NotFound {
                    state = source_state(inv, "kilo.config.json", "user").unwrap_or(state);
                }
                return word(state).to_owned();
            }
            let last = target.rsplit('/').next().unwrap_or(target);
            let dir = target.rsplit_once('/').map_or("", |(d, _)| d);
            let hit = items.iter().filter(|i| {
                i.kind == ams_core::inventory::ItemKind::Instruction
                    && if last.contains('*') {
                        i.entry.starts_with(dir) && i.state != ParseState::NotFound
                    } else {
                        i.entry.ends_with(last) || i.name == last
                    }
            });
            hit.map(|i| word(i.state))
                .next()
                .unwrap_or("absent")
                .to_owned()
        }
    }
}

fn manifest(client: &str, artefact: &str) -> serde_json::Value {
    let p = fixtures_root()
        .join(client)
        .join(artefact)
        .join("manifest.json");
    serde_json::from_slice(&std::fs::read(p).unwrap()).unwrap()
}

/// Cases where the product decision differs from the manifest wording, with the reason.
/// A file that holds only a byte-order mark and an empty server object declares nothing: the
/// manifest says `valid` for the BOM and TST-1 says `empty` for the content.
fn decided(case: &str, expected: &str, got: &str) -> bool {
    case == "bom-prefixed" && expected == "valid" && got == "empty"
}

#[test]
fn every_manifest_target_reports_the_expected_parse_state() {
    let mut checked = 0;
    for (client, adapter) in CLIENTS {
        for artefact in ["mcp", "skill", "instruction", "profile-resolution"] {
            let p = fixtures_root()
                .join(client)
                .join(artefact)
                .join("manifest.json");
            if !p.exists() {
                continue;
            }
            let m = manifest(client, artefact);
            for c in m["cases"].as_array().unwrap() {
                let id = c["id"].as_str().unwrap();
                if c.get("generated_at_run_time").is_some() {
                    continue; // a link: covered by the link tests
                }
                let files = case_files(client, artefact, id);
                assert!(!files.is_empty(), "{client}/{artefact}/{id} has no files");
                let closer = closer_dir(&files).map(|d| (adapter, d));
                let scan = scan_files(&files, &[], closer);
                for e in c["expected"].as_array().unwrap() {
                    let target = e["target"].as_str().unwrap();
                    let want = e["parse_state"].as_str().unwrap();
                    let got = actual(artefact, adapter, &scan.inv, target);
                    assert!(
                        got == want || decided(id, want, &got),
                        "{client}/{artefact}/{id} target `{target}`: manifest {want}, got {got}\n{}",
                        summary(&scan.inv, adapter)
                    );
                    checked += 1;
                }
            }
        }
    }
    assert!(checked >= 120, "only {checked} targets were checked");
}

#[test]
fn every_case_normalizes_to_its_snapshot() {
    for (client, adapter) in CLIENTS {
        for artefact in ["mcp", "skill", "instruction", "profile-resolution"] {
            let p = fixtures_root()
                .join(client)
                .join(artefact)
                .join("manifest.json");
            if !p.exists() {
                continue;
            }
            let m = manifest(client, artefact);
            for c in m["cases"].as_array().unwrap() {
                let id = c["id"].as_str().unwrap();
                if c.get("generated_at_run_time").is_some() {
                    continue;
                }
                let files = case_files(client, artefact, id);
                let closer = closer_dir(&files).map(|d| (adapter, d));
                let scan = scan_files(&files, &[], closer);
                assert_eq!(
                    scan.fs_digest_before, scan.fs_digest_after,
                    "{client}/{artefact}/{id}: the scan changed the file system"
                );
                insta::with_settings!({snapshot_path => "snapshots", prepend_module_to_snapshot => false}, {
                    insta::assert_snapshot!(
                        format!("{client}__{artefact}__{id}"),
                        summary(&scan.inv, adapter)
                    );
                });
            }
        }
    }
}
