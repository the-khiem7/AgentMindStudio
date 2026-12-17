//! Property tests over random edit sequences on generated Codex TOML and Kilo JSONC documents
//! (INV-6, AMS-D40): every edit stays inside its envelope, every other entry keeps its model, every
//! comment-only line survives, credential bindings are untouched, the byte-order mark, line ending
//! and final-newline state are kept, and repeating an edit changes nothing.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use ams_adapter_api::model::Intent;
use common::wprops::*;
use proptest::prelude::*;
proptest! {
    #![proptest_config(ProptestConfig { cases: 96, .. ProptestConfig::default() })]

    #[test]
    fn codex_toml_edits_preserve_everything_else(d in doc(), script in ops()) {
        check(&Driver::codex(), render_toml(&d), &script)?;
    }

    #[test]
    fn kilo_jsonc_edits_preserve_everything_else(d in doc(), script in ops()) {
        check(&Driver::kilo(), render_jsonc(&d), &script)?;
    }
}

// ------------------------------------------------------------------------- the shipped fixtures

fn fixture_cases(adapter: &Driver, files: &[&str]) {
    for f in files {
        let bytes = common::fixture_bytes(f);
        assert!(!bytes.is_empty(), "fixture {f} is missing");
        let arts = adapter.artifacts(&bytes);
        for a in &arts {
            for intent in [
                Intent::DisableBinding {
                    pointer: a.pointer.clone(),
                },
                Intent::RemoveBinding {
                    pointer: a.pointer.clone(),
                },
            ] {
                if let Some(next) = adapter.step(&bytes, intent).expect("a step on a fixture") {
                    let after = adapter.artifacts(&next);
                    for other in arts.iter().filter(|o| o.name != a.name) {
                        assert!(
                            after.iter().any(|x| same_model(x, other)),
                            "{f}: {} changed while editing {}",
                            other.name,
                            a.name
                        );
                    }
                    for c in comment_lines(&bytes) {
                        assert!(comment_lines(&next).contains(&c), "{f}: comment lost: {c}");
                    }
                }
            }
        }
    }
}

#[test]
fn the_codex_fixtures_survive_every_single_edit() {
    fixture_cases(
        &Driver::codex(),
        &[
            "codex/mcp/cases/comments/codex-home/config.toml",
            "codex/mcp/cases/valid-layers/codex-home/config.toml",
            "codex/mcp/cases/unknown-field/codex-home/config.toml",
            "codex/mcp/cases/binding-diff/codex-home/config.toml",
            "codex/mcp/cases/bom-prefixed/codex-home/config.toml",
        ],
    );
}

#[test]
fn the_kilo_fixtures_survive_every_single_edit() {
    fixture_cases(
        &Driver::kilo(),
        &[
            "kilo/mcp/cases/comments/home/.config/kilo/kilo.jsonc",
            "kilo/mcp/cases/trailing-commas/home/.config/kilo/kilo.jsonc",
            "kilo/mcp/cases/valid-layers/home/.config/kilo/kilo.jsonc",
            "kilo/mcp/cases/unknown-field/home/.config/kilo/kilo.jsonc",
            "kilo/mcp/cases/bom-prefixed/home/.config/kilo/kilo.jsonc",
        ],
    );
}
