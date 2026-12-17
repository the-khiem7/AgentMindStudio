//! TST-42 for Cursor: the compatibility matrix with Cursor against every existing
//! adapter pair, built from the shipped descriptors only. Each cell carries plain-language
//! conversion text; a conversion that leaves part of an entry behind is partial and never writable
//! by default (AMS-D11). The five-adapter matrix of `compat_matrix.rs` and the six-adapter matrix of `claude_code_compat.rs` stay as they are.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::BTreeSet;

use ams_adapter_api::compat::EntryShape;
use ams_adapter_api::model::{AdapterId, Compat, SourceId, SurfaceId};
use ams_registry::Registry;
use ams_registry::compat::{MatrixCell, matrix, shared_source_note};

const OTHERS: [&str; 6] = [
    "codex",
    "kiro",
    "kilo",
    "copilot-cli",
    "copilot-vscode",
    "claude-code",
];
const CURSOR: &str = "cursor";

fn registry() -> Registry {
    Registry::new(&[
        ams_adapter_codex::register,
        ams_adapter_kilo::register,
        ams_adapter_kiro::register,
        ams_adapter_copilot_cli::register,
        ams_adapter_copilot_vscode::register,
        ams_adapter_claude_code::register,
        ams_adapter_cursor::register,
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
fn cursor_is_in_the_matrix_with_every_existing_adapter_in_both_directions() {
    let c = cells();
    for other in OTHERS.into_iter().chain([CURSOR]) {
        for (from, to) in [(CURSOR, other), (other, CURSOR)] {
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
    // the seven adapters give 49 ordered pairs
    let pairs: BTreeSet<(String, String)> = c
        .iter()
        .map(|x| (x.from.0.clone(), x.to.0.clone()))
        .collect();
    assert_eq!(pairs.len(), 49);
}

#[test]
fn every_cursor_cell_has_plain_language_text_naming_a_client() {
    for x in cells()
        .iter()
        .filter(|c| c.from.0 == CURSOR || c.to.0 == CURSOR)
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
            let names_a_side = x.text.contains("Cursor")
                || ["Codex", "Kiro", "Kilo", "Copilot", "Claude Code"]
                    .iter()
                    .any(|n| x.text.contains(n));
            assert!(names_a_side, "{x:?}");
        }
    }
    let c = cell(CURSOR, "codex", EntryShape::LocalPlain);
    assert!(
        c.text.contains("Cursor") && c.text.contains("Codex"),
        "{}",
        c.text
    );
}

#[test]
fn exact_a_copy_within_cursor_and_the_same_spelling() {
    for shape in EntryShape::ALL {
        if let Some(c) = cells()
            .into_iter()
            .find(|c| c.from.0 == CURSOR && c.to.0 == CURSOR && c.shape == shape)
        {
            assert_eq!(c.class, Compat::Exact, "{shape:?}");
        }
    }
    // a local server is spelled as a command string plus arguments in Cursor, Codex and Kiro
    for to in ["codex", "kiro"] {
        assert_eq!(
            cell(CURSOR, to, EntryShape::LocalPlain).class,
            Compat::Exact,
            "{to}"
        );
        assert_eq!(
            cell(to, CURSOR, EntryShape::LocalPlain).class,
            Compat::Exact,
            "{to}"
        );
    }
}

#[test]
fn convertible_the_program_array_and_the_type_member_are_rewritten() {
    // Kilo writes the program and its arguments as one array
    for (a, b) in [(CURSOR, "kilo"), ("kilo", CURSOR)] {
        let c = cell(a, b, EntryShape::LocalPlain);
        assert_eq!(c.class, Compat::Convertible, "{a} -> {b}");
        assert!(
            c.text.contains("spells this entry differently"),
            "{}",
            c.text
        );
    }
    // Cursor names no transport in a remote entry; Claude Code and Kilo do
    for other in ["claude-code", "kilo"] {
        for (a, b) in [(CURSOR, other), (other, CURSOR)] {
            assert_eq!(
                cell(a, b, EntryShape::RemotePlain).class,
                Compat::Convertible,
                "{a} -> {b}"
            );
        }
    }
    // Codex and Kiro name none either, so a remote entry is copied as it is
    for other in ["codex", "kiro"] {
        for (a, b) in [(CURSOR, other), (other, CURSOR)] {
            assert_eq!(
                cell(a, b, EntryShape::RemotePlain).class,
                Compat::Exact,
                "{a} -> {b}"
            );
        }
    }
}
#[test]
fn partial_bindings_stay_behind_and_a_target_without_an_off_switch_is_not_written_off() {
    for other in ["codex", "kiro", "kilo"] {
        for (a, b) in [(CURSOR, other), (other, CURSOR)] {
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
        // a disabled entry from another client has no place in Cursor: partial, not written
        let c = cell(other, CURSOR, EntryShape::DisabledEntry);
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
    // Cursor has no switch, so it can hold no disabled entry to send anywhere
    assert!(
        !cells()
            .iter()
            .any(|c| c.from.0 == CURSOR && c.shape == EntryShape::DisabledEntry)
    );
}

#[test]
fn blocked_the_copilot_clients_have_no_verified_write_row() {
    for to in ["copilot-cli", "copilot-vscode"] {
        for c in cells()
            .iter()
            .filter(|c| c.from.0 == CURSOR && c.to.0 == to)
        {
            assert_eq!(c.class, Compat::Blocked, "{to} {:?}", c.shape);
            assert!(c.text.contains("no verified write support"), "{}", c.text);
        }
    }
    // and no cell toward Cursor is blocked: its user-scope MCP row is a verified write row
    for c in cells().iter().filter(|c| c.to.0 == CURSOR) {
        assert_ne!(c.class, Compat::Blocked, "{} {:?}", c.from.0, c.shape);
    }
}

#[test]
fn unsupported_the_prompted_input_of_copilot_in_vscode_has_no_counterpart_in_cursor() {
    let c = cell("copilot-vscode", CURSOR, EntryShape::InputPlaceholder);
    assert_eq!(c.class, Compat::Unsupported);
    assert!(c.text.contains("cannot"), "{}", c.text);
}

#[test]
fn a_change_to_the_cursor_file_says_which_other_surfaces_read_it() {
    let reg = registry();
    let n = shared_source_note(
        &reg,
        &AdapterId(CURSOR.into()),
        &SourceId("cursor.mcp".into()),
        &SurfaceId("cursor-editor".into()),
    )
    .unwrap();
    assert!(n.contains("cursor-agent-cli"), "{n}");
    assert!(!n.contains("cursor-editor"), "{n}");
}

#[test]
fn the_existing_six_adapter_cells_are_unchanged_by_the_seventh() {
    // Cursor adds cells; it never changes the class or the text of a pair that existed before
    let six = Registry::new(&[
        ams_adapter_codex::register,
        ams_adapter_kilo::register,
        ams_adapter_kiro::register,
        ams_adapter_copilot_cli::register,
        ams_adapter_copilot_vscode::register,
        ams_adapter_claude_code::register,
    ])
    .map_err(|f| format!("{f:?}"))
    .unwrap();
    let before = matrix(&six);
    let after = cells();
    for b in &before {
        let a = after
            .iter()
            .find(|x| x.from == b.from && x.to == b.to && x.shape == b.shape)
            .unwrap();
        assert_eq!((a.class, &a.text), (b.class, &b.text));
    }
    assert!(after.len() > before.len());
    // the cells of the first five adapters are unchanged as well (compared with the five-adapter matrix)
    let five = Registry::new(&[
        ams_adapter_codex::register,
        ams_adapter_kilo::register,
        ams_adapter_kiro::register,
        ams_adapter_copilot_cli::register,
        ams_adapter_copilot_vscode::register,
    ])
    .map_err(|f| format!("{f:?}"))
    .unwrap();
    for b in &matrix(&five) {
        let a = after
            .iter()
            .find(|x| x.from == b.from && x.to == b.to && x.shape == b.shape)
            .unwrap();
        assert_eq!((a.class, &a.text), (b.class, &b.text));
    }
}
