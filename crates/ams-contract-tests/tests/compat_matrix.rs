//! TST-42: the compatibility matrix of every adapter pair in scope. Each class (exact,
//! convertible, partial, unsupported, blocked) has examples with plain-language text, the matrix is
//! built from the shipped descriptors only, and a plan for a shared source says who else reads the
//! file (AMS-D11: partial conversion is never writable by default).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::collections::BTreeSet;

use ams_adapter_api::compat::{CommandSpelling, EnabledSpelling, EntryShape, McpFacts, convert};
use ams_adapter_api::model::{AdapterId, Compat, SourceId, SurfaceId};
use ams_registry::compat::{MatrixCell, matrix, shared_source_note};
use common::fixtures::registry;

fn cells() -> Vec<MatrixCell> {
    matrix(&registry())
}

fn cell(from: &str, to: &str, shape: EntryShape) -> MatrixCell {
    cells()
        .into_iter()
        .find(|c| c.from.0 == from && c.to.0 == to && c.shape == shape)
        .unwrap_or_else(|| panic!("no cell {from} -> {to} {shape:?}"))
}

const ALL: [&str; 5] = ["codex", "kiro", "kilo", "copilot-cli", "copilot-vscode"];

#[test]
fn every_ordered_pair_of_the_five_adapters_is_in_the_matrix() {
    let c = cells();
    for a in ALL {
        for b in ALL {
            assert!(
                c.iter().any(|x| x.from.0 == a && x.to.0 == b),
                "{a} -> {b} missing"
            );
            // every client can hold a plain local and a plain remote server and has fields of its own
            for shape in [
                EntryShape::LocalPlain,
                EntryShape::RemotePlain,
                EntryShape::ClientOnlyField,
            ] {
                assert!(
                    c.iter()
                        .any(|x| x.from.0 == a && x.to.0 == b && x.shape == shape)
                );
            }
        }
    }
}

#[test]
fn every_class_has_examples_and_every_cell_has_plain_text() {
    let c = cells();
    let classes: BTreeSet<String> = c.iter().map(|x| format!("{:?}", x.class)).collect();
    for want in ["Exact", "Convertible", "Partial", "Unsupported", "Blocked"] {
        assert!(classes.contains(want), "no example of {want}");
    }
    for x in &c {
        assert!(x.text.len() > 20, "{x:?}");
        assert!(!x.text.contains('{') && !x.text.contains('}'), "{}", x.text);
        assert!(
            !x.text.contains("http") && !x.text.contains("://"),
            "{}",
            x.text
        );
    }
}

#[test]
fn exact_the_same_client_and_the_same_spelling_copy_as_they_are() {
    for a in ALL {
        for shape in EntryShape::ALL {
            let any = cells()
                .into_iter()
                .find(|c| c.from.0 == a && c.to.0 == a && c.shape == shape);
            // a copy within one client is exact whenever the client can hold the shape and can be written;
            // the Copilot clients are not writable, so their cells are blocked
            if let Some(c) = any {
                let want = if a.starts_with("copilot") {
                    Compat::Blocked
                } else {
                    Compat::Exact
                };
                assert_eq!(c.class, want, "{a} {shape:?}");
            }
        }
    }
    let c = cell("codex", "kiro", EntryShape::LocalPlain);
    assert_eq!(c.class, Compat::Exact);
    assert!(
        c.text.contains("Codex") && c.text.contains("Kiro"),
        "{}",
        c.text
    );
}

#[test]
fn convertible_the_meaning_is_kept_and_the_fields_are_rewritten() {
    // Kilo writes the program and its arguments as one array
    assert_eq!(
        cell("codex", "kilo", EntryShape::LocalPlain).class,
        Compat::Convertible
    );
    assert_eq!(
        cell("kilo", "kiro", EntryShape::LocalPlain).class,
        Compat::Convertible
    );
    // Kilo names the transport in a `type` member, Codex does not
    assert_eq!(
        cell("codex", "kilo", EntryShape::RemotePlain).class,
        Compat::Convertible
    );
    // `enabled` against inverted `disabled`
    let c = cell("kiro", "codex", EntryShape::DisabledEntry);
    assert_eq!(c.class, Compat::Convertible);
    assert!(c.text.contains("Kiro") && c.text.contains("Codex"));
    assert_eq!(
        cell("codex", "kilo", EntryShape::DisabledEntry).class,
        Compat::Exact
    );
}

#[test]
fn partial_credential_bindings_and_client_only_fields_stay_behind() {
    for (from, to) in [("codex", "kiro"), ("kiro", "kilo"), ("kilo", "codex")] {
        let env = cell(from, to, EntryShape::LocalWithEnv);
        assert_eq!(env.class, Compat::Partial, "{from} -> {to}");
        assert!(env.text.contains("stay with the client"), "{}", env.text);
        assert_eq!(
            cell(from, to, EntryShape::RemoteWithHeaders).class,
            Compat::Partial
        );
        assert_eq!(
            cell(from, to, EntryShape::ClientOnlyField).class,
            Compat::Partial
        );
    }
}

#[test]
fn unsupported_the_target_has_no_place_for_the_part() {
    // a prompted input of Copilot in VS Code has no counterpart in a writable client
    for to in ["codex", "kiro", "kilo"] {
        let c = cell("copilot-vscode", to, EntryShape::InputPlaceholder);
        assert_eq!(c.class, Compat::Unsupported, "{to}");
        assert!(c.text.contains("cannot"), "{}", c.text);
    }
    // a target without a transport
    let f = McpFacts {
        local: true,
        remote: false,
        enabled: EnabledSpelling::Enabled,
        command: CommandSpelling::StringAndArgs,
        type_member: false,
        env: false,
        headers: false,
        inputs: false,
    };
    let g = McpFacts {
        remote: true,
        headers: true,
        env: true,
        ..f
    };
    assert_eq!(
        convert(EntryShape::RemotePlain, &g, "A", &f, "B", false, true)
            .unwrap()
            .class,
        Compat::Unsupported
    );
    assert_eq!(
        convert(EntryShape::LocalWithEnv, &g, "A", &f, "B", false, true)
            .unwrap()
            .class,
        Compat::Unsupported
    );
    assert_eq!(
        convert(EntryShape::RemoteWithHeaders, &g, "A", &f, "B", false, true)
            .unwrap()
            .class,
        Compat::Unsupported
    );
}

#[test]
fn partial_a_target_without_an_off_switch_is_not_written_switched_on_by_default() {
    let on = McpFacts {
        local: true,
        remote: true,
        enabled: EnabledSpelling::Enabled,
        command: CommandSpelling::StringAndArgs,
        type_member: false,
        env: true,
        headers: true,
        inputs: false,
    };
    let none = McpFacts {
        enabled: EnabledSpelling::None,
        ..on
    };
    let c = convert(EntryShape::DisabledEntry, &on, "A", &none, "B", false, true).unwrap();
    assert_eq!(c.class, Compat::Partial);
    assert!(c.text.contains("not write it by default"));
    // a source that has no switch cannot hold a disabled entry at all
    assert!(convert(EntryShape::DisabledEntry, &none, "A", &on, "B", false, true).is_none());
}

#[test]
fn blocked_a_target_with_no_verified_write_row_cannot_be_written() {
    // AMS-D27: the Copilot rows stay unverified and read-only
    for from in ALL {
        for to in ["copilot-cli", "copilot-vscode"] {
            if from == to {
                continue;
            }
            for c in cells().iter().filter(|c| c.from.0 == from && c.to.0 == to) {
                assert_eq!(c.class, Compat::Blocked, "{from} -> {to} {:?}", c.shape);
                assert!(c.text.contains("no verified write support"), "{}", c.text);
            }
        }
    }
    // and no cell toward a writable client is blocked
    for c in cells()
        .iter()
        .filter(|c| ["codex", "kiro", "kilo"].contains(&c.to.0.as_str()))
    {
        assert_ne!(c.class, Compat::Blocked);
    }
}

#[test]
fn a_change_to_a_shared_source_says_which_other_surfaces_read_it() {
    let reg = registry();
    let n = shared_source_note(
        &reg,
        &AdapterId("codex".into()),
        &SourceId("codex.config".into()),
        &SurfaceId("codex-cli".into()),
    )
    .unwrap();
    assert!(
        n.contains("codex-desktop") && n.contains("codex-ide") && !n.contains("codex-cli"),
        "{n}"
    );
    let n = shared_source_note(
        &reg,
        &AdapterId("kiro".into()),
        &SourceId("kiro.mcp".into()),
        &SurfaceId("kiro-cli".into()),
    )
    .unwrap();
    assert!(n.contains("kiro-ide"), "{n}");
    let n = shared_source_note(
        &reg,
        &AdapterId("kilo".into()),
        &SourceId("kilo.config".into()),
        &SurfaceId("kilo-vscode".into()),
    )
    .unwrap();
    assert!(
        n.contains("kilo-cli") && n.contains("kilo-jetbrains"),
        "{n}"
    );
    // one consumer: nothing to add
    assert!(
        shared_source_note(
            &reg,
            &AdapterId("copilot-cli".into()),
            &SourceId("copilot-cli.mcp".into()),
            &SurfaceId("copilot-cli".into()),
        )
        .is_none()
    );
}
