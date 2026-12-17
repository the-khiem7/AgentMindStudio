//! TST-42 for Claude Code: the compatibility matrix with Claude Code against every existing
//! adapter pair, built from the shipped descriptors only. Each cell carries plain-language
//! conversion text; a conversion that leaves part of an entry behind is partial and never writable
//! by default (AMS-D11). The five-adapter matrix of `compat_matrix.rs` stays as it is.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::BTreeSet;

use ams_adapter_api::compat::EntryShape;
use ams_adapter_api::model::{AdapterId, Compat, SourceId, SurfaceId};
use ams_registry::Registry;
use ams_registry::compat::{MatrixCell, matrix, shared_source_note};

const OTHERS: [&str; 5] = ["codex", "kiro", "kilo", "copilot-cli", "copilot-vscode"];
const CLAUDE: &str = "claude-code";

fn registry() -> Registry {
    Registry::new(&[
        ams_adapter_codex::register,
        ams_adapter_kilo::register,
        ams_adapter_kiro::register,
        ams_adapter_copilot_cli::register,
        ams_adapter_copilot_vscode::register,
        ams_adapter_claude_code::register,
    ])
    .map_err(|f| format!("{f:?}"))
    .unwrap()
}

fn cells() -> Vec<MatrixCell> {
    matrix(&registry())
}

fn cell(from: &str, to: &str, shape: EntryShape) -> MatrixCell {
    cells()
        .into_iter()
        .find(|c| c.from.0 == from && c.to.0 == to && c.shape == shape)
        .unwrap_or_else(|| panic!("no cell {from} -> {to} {shape:?}"))
}

#[test]
fn claude_code_is_in_the_matrix_with_every_existing_adapter_in_both_directions() {
    let c = cells();
    for other in OTHERS.into_iter().chain([CLAUDE]) {
        for (from, to) in [(CLAUDE, other), (other, CLAUDE)] {
            for shape in [
                EntryShape::LocalPlain,
                EntryShape::RemotePlain,
                EntryShape::ClientOnlyField,
                EntryShape::LocalWithEnv,
                EntryShape::RemoteWithHeaders,
            ] {
                assert!(
                    c.iter()
                        .any(|x| x.from.0 == from && x.to.0 == to && x.shape == shape),
                    "{from} -> {to} {shape:?} missing"
                );
            }
        }
    }
    // the six adapters give 36 ordered pairs
    let pairs: BTreeSet<(String, String)> = c
        .iter()
        .map(|x| (x.from.0.clone(), x.to.0.clone()))
        .collect();
    assert_eq!(pairs.len(), 36);
}

#[test]
fn every_claude_code_cell_has_plain_language_text_naming_a_client() {
    for x in cells()
        .iter()
        .filter(|c| c.from.0 == CLAUDE || c.to.0 == CLAUDE)
    {
        assert!(x.text.len() > 20, "{x:?}");
        assert!(!x.text.contains('{') && !x.text.contains('}'), "{}", x.text);
        assert!(
            !x.text.contains("http") && !x.text.contains("://"),
            "{}",
            x.text
        );
        if x.from != x.to {
            // each text names the client it is about: the source, the target or both
            let names_a_side = x.text.contains("Claude Code")
                || ["Codex", "Kiro", "Kilo", "Copilot"]
                    .iter()
                    .any(|n| x.text.contains(n));
            assert!(names_a_side, "{x:?}");
        }
    }
    let c = cell(CLAUDE, "codex", EntryShape::LocalPlain);
    assert!(
        c.text.contains("Claude Code") && c.text.contains("Codex"),
        "{}",
        c.text
    );
}

#[test]
fn exact_a_copy_within_claude_code_and_the_same_spelling() {
    for shape in EntryShape::ALL {
        if let Some(c) = cells()
            .into_iter()
            .find(|c| c.from.0 == CLAUDE && c.to.0 == CLAUDE && c.shape == shape)
        {
            assert_eq!(c.class, Compat::Exact, "{shape:?}");
        }
    }
    // a local server is spelled as a command string plus arguments in Claude Code, Codex and Kiro
    for to in ["codex", "kiro"] {
        assert_eq!(
            cell(CLAUDE, to, EntryShape::LocalPlain).class,
            Compat::Exact,
            "{to}"
        );
        assert_eq!(
            cell(to, CLAUDE, EntryShape::LocalPlain).class,
            Compat::Exact,
            "{to}"
        );
    }
}

#[test]
fn convertible_the_program_array_and_the_type_member_are_rewritten() {
    // Kilo writes the program and its arguments as one array
    for (a, b) in [(CLAUDE, "kilo"), ("kilo", CLAUDE)] {
        let c = cell(a, b, EntryShape::LocalPlain);
        assert_eq!(c.class, Compat::Convertible, "{a} -> {b}");
        assert!(
            c.text.contains("spells this entry differently"),
            "{}",
            c.text
        );
    }
    // Claude Code names the transport in a `type` member, Codex and Kiro do not
    for other in ["codex", "kiro"] {
        assert_eq!(
            cell(CLAUDE, other, EntryShape::RemotePlain).class,
            Compat::Convertible,
            "{other}"
        );
        assert_eq!(
            cell(other, CLAUDE, EntryShape::RemotePlain).class,
            Compat::Convertible,
            "{other}"
        );
    }
    // Kilo names it too
    assert_eq!(
        cell(CLAUDE, "kilo", EntryShape::RemotePlain).class,
        Compat::Exact
    );
}

#[test]
fn partial_bindings_stay_behind_and_a_target_without_an_off_switch_is_not_written_off() {
    for other in ["codex", "kiro", "kilo"] {
        for (a, b) in [(CLAUDE, other), (other, CLAUDE)] {
            for shape in [
                EntryShape::LocalWithEnv,
                EntryShape::RemoteWithHeaders,
                EntryShape::ClientOnlyField,
            ] {
                assert_eq!(
                    cell(a, b, shape).class,
                    Compat::Partial,
                    "{a} -> {b} {shape:?}"
                );
            }
            let env = cell(a, b, EntryShape::LocalWithEnv);
            assert!(env.text.contains("stay with the client"), "{}", env.text);
        }
        // a disabled entry from another client has no place in Claude Code: partial, not written
        let c = cell(other, CLAUDE, EntryShape::DisabledEntry);
        assert_eq!(c.class, Compat::Partial, "{other}");
        assert!(
            c.text.contains("no switch to turn a server off"),
            "{}",
            c.text
        );
        assert!(
            c.text.contains("does not write it by default"),
            "{}",
            c.text
        );
    }
    // Claude Code has no switch, so it can hold no disabled entry to send anywhere
    assert!(
        !cells()
            .iter()
            .any(|c| c.from.0 == CLAUDE && c.shape == EntryShape::DisabledEntry)
    );
}

#[test]
fn blocked_the_copilot_clients_have_no_verified_write_row() {
    for to in ["copilot-cli", "copilot-vscode"] {
        for c in cells()
            .iter()
            .filter(|c| c.from.0 == CLAUDE && c.to.0 == to)
        {
            assert_eq!(c.class, Compat::Blocked, "{to} {:?}", c.shape);
            assert!(c.text.contains("no verified write support"), "{}", c.text);
        }
    }
    // and no cell toward Claude Code is blocked: its user-scope MCP row is a verified write row
    for c in cells().iter().filter(|c| c.to.0 == CLAUDE) {
        assert_ne!(c.class, Compat::Blocked, "{} {:?}", c.from.0, c.shape);
    }
}

#[test]
fn unsupported_the_prompted_input_of_copilot_in_vscode_has_no_counterpart_in_claude_code() {
    let c = cell("copilot-vscode", CLAUDE, EntryShape::InputPlaceholder);
    assert_eq!(c.class, Compat::Unsupported);
    assert!(c.text.contains("cannot"), "{}", c.text);
}

#[test]
fn a_change_to_the_claude_code_file_says_which_other_surfaces_read_it() {
    let reg = registry();
    let n = shared_source_note(
        &reg,
        &AdapterId(CLAUDE.into()),
        &SourceId("claude.mcp".into()),
        &SurfaceId("claude-code-vscode".into()),
    )
    .unwrap();
    for s in [
        "claude-code-cli",
        "claude-code-jetbrains",
        "claude-code-desktop",
    ] {
        assert!(n.contains(s), "{n}");
    }
    assert!(!n.contains("claude-code-vscode"), "{n}");
}

#[test]
fn the_existing_five_adapter_cells_are_unchanged_by_the_sixth() {
    // Claude Code adds cells; it never changes the class of a pair that existed before
    let five = Registry::new(&[
        ams_adapter_codex::register,
        ams_adapter_kilo::register,
        ams_adapter_kiro::register,
        ams_adapter_copilot_cli::register,
        ams_adapter_copilot_vscode::register,
    ])
    .map_err(|f| format!("{f:?}"))
    .unwrap();
    let before = matrix(&five);
    let after = cells();
    for b in &before {
        let a = after
            .iter()
            .find(|x| x.from == b.from && x.to == b.to && x.shape == b.shape)
            .unwrap();
        assert_eq!((a.class, &a.text), (b.class, &b.text));
    }
    assert!(after.len() > before.len());
}
