//! TST-42 for Cline: the compatibility matrix with Cline against every existing adapter pair,
//! built from the shipped descriptors only. Each cell carries plain-language conversion text; a
//! conversion that leaves part of an entry behind is partial and never writable by default
//! (AMS-D11). The matrices of `compat_matrix.rs`, `claude_code_compat.rs` and `cursor_compat.rs`
//! stay as they are: the existing cells are unchanged by the eighth adapter.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::BTreeSet;

use ams_adapter_api::compat::EntryShape;
use ams_adapter_api::model::{AdapterId, Compat, SourceId, SurfaceId};
use ams_registry::Registry;
use ams_registry::compat::{MatrixCell, matrix, shared_source_note};

const OTHERS: [&str; 7] = [
    "codex",
    "kiro",
    "kilo",
    "copilot-cli",
    "copilot-vscode",
    "claude-code",
    "cursor",
];
const CLINE: &str = "cline";

fn registry() -> Registry {
    Registry::new(&[
        ams_adapter_codex::register,
        ams_adapter_kilo::register,
        ams_adapter_kiro::register,
        ams_adapter_copilot_cli::register,
        ams_adapter_copilot_vscode::register,
        ams_adapter_claude_code::register,
        ams_adapter_cursor::register,
        ams_adapter_cline::register,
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
fn cline_is_in_the_matrix_with_every_existing_adapter_in_both_directions() {
    let c = cells();
    for other in OTHERS.into_iter().chain([CLINE]) {
        for (from, to) in [(CLINE, other), (other, CLINE)] {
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
    // the eight adapters give 64 ordered pairs
    let pairs: BTreeSet<(String, String)> = c
        .iter()
        .map(|x| (x.from.0.clone(), x.to.0.clone()))
        .collect();
    assert_eq!(pairs.len(), 64);
}

#[test]
fn every_cline_cell_has_plain_language_text_naming_a_client() {
    for x in cells()
        .iter()
        .filter(|c| c.from.0 == CLINE || c.to.0 == CLINE)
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
            let names_a_side = x.text.contains("Cline")
                || ["Codex", "Kiro", "Kilo", "Copilot", "Claude Code", "Cursor"]
                    .iter()
                    .any(|n| x.text.contains(n));
            assert!(names_a_side, "{x:?}");
        }
    }
    let c = cell(CLINE, "codex", EntryShape::LocalPlain);
    assert!(
        c.text.contains("Cline") && c.text.contains("Codex"),
        "{}",
        c.text
    );
}

#[test]
fn exact_a_copy_within_cline_and_the_same_spelling() {
    for shape in EntryShape::ALL {
        if let Some(c) = cells()
            .into_iter()
            .find(|c| c.from.0 == CLINE && c.to.0 == CLINE && c.shape == shape)
        {
            assert_eq!(c.class, Compat::Exact, "{shape:?}");
        }
    }
    // a local server is spelled as a command string plus arguments in Cline, Codex, Kiro, Claude
    // Code and Cursor
    for to in ["codex", "kiro", "claude-code", "cursor"] {
        for (a, b) in [(CLINE, to), (to, CLINE)] {
            assert_eq!(
                cell(a, b, EntryShape::LocalPlain).class,
                Compat::Exact,
                "{a} -> {b}"
            );
        }
    }
    // Cline and Kiro spell the off switch the same way
    for (a, b) in [(CLINE, "kiro"), ("kiro", CLINE)] {
        assert_eq!(
            cell(a, b, EntryShape::DisabledEntry).class,
            Compat::Exact,
            "{a} -> {b}"
        );
    }
    // Cline and Claude Code both name the transport of a remote server
    for (a, b) in [(CLINE, "claude-code"), ("claude-code", CLINE)] {
        assert_eq!(
            cell(a, b, EntryShape::RemotePlain).class,
            Compat::Exact,
            "{a} -> {b}"
        );
    }
}

#[test]
fn convertible_the_program_array_the_type_member_and_the_off_switch_are_respelled() {
    // Kilo writes the program and its arguments as one array
    for (a, b) in [(CLINE, "kilo"), ("kilo", CLINE)] {
        let c = cell(a, b, EntryShape::LocalPlain);
        assert_eq!(c.class, Compat::Convertible, "{a} -> {b}");
        assert!(
            c.text.contains("spells this entry differently"),
            "{}",
            c.text
        );
    }
    // Cline names the transport of every remote server; Codex, Kiro and Cursor name none
    for other in ["codex", "kiro", "cursor"] {
        for (a, b) in [(CLINE, other), (other, CLINE)] {
            assert_eq!(
                cell(a, b, EntryShape::RemotePlain).class,
                Compat::Convertible,
                "{a} -> {b}"
            );
        }
    }
    // Cline writes `disabled`; Codex and Kilo write `enabled`
    for other in ["codex", "kilo"] {
        for (a, b) in [(CLINE, other), (other, CLINE)] {
            assert_eq!(
                cell(a, b, EntryShape::DisabledEntry).class,
                Compat::Convertible,
                "{a} -> {b}"
            );
        }
    }
    // Kilo names the transport as well
    for (a, b) in [(CLINE, "kilo"), ("kilo", CLINE)] {
        assert_eq!(cell(a, b, EntryShape::RemotePlain).class, Compat::Exact);
    }
}

#[test]
fn partial_bindings_stay_behind_and_a_target_without_an_off_switch_is_not_written_off() {
    for other in ["codex", "kiro", "kilo", "claude-code", "cursor"] {
        for (a, b) in [(CLINE, other), (other, CLINE)] {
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
    }
    // a disabled Cline entry has no place in a client without an off switch: partial, not written
    for other in ["claude-code", "cursor"] {
        let c = cell(CLINE, other, EntryShape::DisabledEntry);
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
        // and those clients hold no disabled entry to send to Cline
        assert!(
            !cells().iter().any(|x| x.from.0 == other
                && x.to.0 == CLINE
                && x.shape == EntryShape::DisabledEntry)
        );
    }
}

#[test]
fn blocked_the_copilot_clients_have_no_verified_write_row() {
    for to in ["copilot-cli", "copilot-vscode"] {
        for c in cells().iter().filter(|c| c.from.0 == CLINE && c.to.0 == to) {
            assert_eq!(c.class, Compat::Blocked, "{to} {:?}", c.shape);
            assert!(c.text.contains("no verified write support"), "{}", c.text);
        }
    }
    // and no cell toward Cline is blocked: its current-location MCP row is a verified write row
    for c in cells().iter().filter(|c| c.to.0 == CLINE) {
        assert_ne!(c.class, Compat::Blocked, "{} {:?}", c.from.0, c.shape);
    }
}

#[test]
fn unsupported_the_prompted_input_of_copilot_in_vscode_has_no_counterpart_in_cline() {
    let c = cell("copilot-vscode", CLINE, EntryShape::InputPlaceholder);
    assert_eq!(c.class, Compat::Unsupported);
    assert!(c.text.contains("cannot"), "{}", c.text);
}

#[test]
fn a_change_to_the_cline_file_says_which_other_surfaces_read_it() {
    let reg = registry();
    let n = shared_source_note(
        &reg,
        &AdapterId(CLINE.into()),
        &SourceId("cline.mcp".into()),
        &SurfaceId("cline-vscode".into()),
    )
    .unwrap();
    assert!(n.contains("cline-cli"), "{n}");
    assert!(!n.contains("cline-vscode"), "{n}");
}

#[test]
fn the_existing_seven_adapter_cells_are_unchanged_by_the_eighth() {
    // Cline adds cells; it never changes the class or the text of a pair that existed before
    let seven = Registry::new(&[
        ams_adapter_codex::register,
        ams_adapter_kilo::register,
        ams_adapter_kiro::register,
        ams_adapter_copilot_cli::register,
        ams_adapter_copilot_vscode::register,
        ams_adapter_claude_code::register,
        ams_adapter_cursor::register,
    ])
    .map_err(|f| format!("{f:?}"))
    .unwrap();
    let before = matrix(&seven);
    let after = cells();
    for b in &before {
        let a = after
            .iter()
            .find(|x| x.from == b.from && x.to == b.to && x.shape == b.shape)
            .unwrap();
        assert_eq!((a.class, &a.text), (b.class, &b.text));
    }
    assert!(after.len() > before.len());
    // the cells of the first five and the first six adapters are unchanged as well
    let five = [
        ams_adapter_codex::register,
        ams_adapter_kilo::register,
        ams_adapter_kiro::register,
        ams_adapter_copilot_cli::register,
        ams_adapter_copilot_vscode::register,
    ];
    let mut six = five.to_vec();
    six.push(ams_adapter_claude_code::register);
    for fns in [&five[..], &six[..]] {
        let older = Registry::new(fns).map_err(|f| format!("{f:?}")).unwrap();
        for b in &matrix(&older) {
            let a = after
                .iter()
                .find(|x| x.from == b.from && x.to == b.to && x.shape == b.shape)
                .unwrap();
            assert_eq!((a.class, &a.text), (b.class, &b.text));
        }
    }
}
