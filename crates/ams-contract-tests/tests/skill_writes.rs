//! Declared skill writes (data for the folder writer): per surface, the target root, the folder
//! layout and the files a skill write may create. A declaration is `verified` only when TST-41
//! proves its layout on the fixtures of that surface: the fixture skill reads back with the
//! declared layout, a skill folder built from the declaration reads back as the same skill, and
//! every created path matches `may_create` (nothing outside it, no `..`, no absolute path).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use ams_adapter_api::AdapterEntry;
use ams_adapter_api::capability::{SkillLayout, SkillWriteDecl};
use ams_adapter_api::model::{
    ObservationSet, ObservedSource, ParseState, ReadState, SourceId, SourceShape, SurfaceId,
};
use ams_registry::validate;
use common::fixtures::{HOME, case_files};
use sha2::{Digest, Sha256};

fn entries() -> Vec<AdapterEntry> {
    vec![
        ams_adapter_codex::register(),
        ams_adapter_kiro::register(),
        ams_adapter_kilo::register(),
        ams_adapter_copilot_cli::register(),
        ams_adapter_copilot_vscode::register(),
    ]
}

fn decls(e: &AdapterEntry) -> &[SkillWriteDecl] {
    &e.descriptor.skill_writes
}

/// `<name>/SKILL.md` and `<name>/**` against a relative path below the root.
fn may_create(w: &SkillWriteDecl, rel: &str) -> bool {
    if rel.is_empty()
        || rel.starts_with('/')
        || rel.contains('\\')
        || rel
            .split('/')
            .any(|s| s == ".." || s.is_empty() || s == ".")
    {
        return false;
    }
    let (name, rest) = match rel.split_once('/') {
        Some(x) => x,
        None => return false,
    };
    w.may_create.iter().any(|p| {
        let Some(tail) = p.strip_prefix("<name>/") else {
            return false;
        };
        if tail == "**" {
            !name.is_empty()
        } else {
            tail == rest
        }
    })
}

/// An observation of one skill root holding the given `(relative path, bytes)` manifests.
fn root_obs(source: &str, files: &[(String, Vec<u8>)]) -> ObservationSet {
    let sha = |b: &[u8]| -> [u8; 32] { Sha256::digest(b).into() };
    let mut sources = vec![ObservedSource::present(
        SourceId(source.into()),
        Vec::new(),
        sha(&[]),
    )];
    for (rel, bytes) in files {
        let mut o = ObservedSource::present(SourceId(source.into()), bytes.clone(), sha(bytes));
        o.entry = rel.clone();
        sources.push(o);
    }
    ObservationSet {
        sources,
        env: common::env(),
    }
}

fn skill_md(name: &str) -> Vec<u8> {
    format!(
        "---\nname: {name}\ndescription: A generated skill for the layout proof.\n---\n\n# {name}\n"
    )
    .into_bytes()
}

#[test]
fn every_skill_row_has_one_declaration_and_every_declaration_names_a_skill_root() {
    for e in entries() {
        let d = &e.descriptor;
        assert!(validate(&e).is_empty(), "{}", d.id.0);
        for row in d
            .rows
            .iter()
            .filter(|r| r.artifact == ams_adapter_api::model::ArtifactKind::Skill)
        {
            let n = decls(&e)
                .iter()
                .filter(|w| w.surface == row.surface && w.source == row.source)
                .count();
            assert_eq!(n, 1, "{}/{}", d.id.0, row.surface.0);
        }
        for w in decls(&e) {
            let src = d.sources.iter().find(|s| s.id == w.source).unwrap();
            assert_eq!(src.shape, SourceShape::SkillRoot);
            assert!(src.consumers.contains(&w.surface));
            assert_eq!(w.layout, SkillLayout::FolderWithManifest);
            assert_eq!(w.manifest, "SKILL.md");
            assert!(
                w.may_create
                    .iter()
                    .all(|p| p.starts_with("<name>/") && !p.contains(".."))
            );
            assert!(w.may_create.contains(&"<name>/SKILL.md".to_owned()));
            // a root outside the user profile or the client home is not a target
            assert!(
                ["$HOME/", "$KIRO_HOME/", "$COPILOT_HOME/"]
                    .iter()
                    .any(|t| src.template.starts_with(t))
            );
        }
    }
}

#[test]
fn exactly_the_codex_cli_and_kiro_cli_skill_writes_are_verified() {
    let mut verified = Vec::new();
    for e in entries() {
        for w in decls(&e) {
            if w.verified {
                verified.push(w.surface.0.clone());
                // the same evidence as a write row: one observed version and a proof id
                let r = w.verified_client_range.as_ref().unwrap();
                assert_eq!(r.min, r.max);
                assert_eq!(w.proof_tests, ["TST-41"]);
                assert!(w.unverified_reason.is_none());
            } else {
                assert!(w.proof_tests.is_empty());
                assert!(
                    w.unverified_reason.as_deref().is_some_and(|t| t.len() > 20),
                    "{}",
                    w.surface.0
                );
            }
        }
    }
    verified.sort();
    assert_eq!(verified, ["codex-cli", "kiro-cli"]);
}

#[test]
fn a_verified_skill_write_is_proven_on_the_fixture_layout_and_on_a_generated_skill() {
    let cases: [(&str, &str, &str, &str); 2] = [
        ("codex", "codex-cli", "codex.skills", ".agents/skills/"),
        ("kiro", "kiro-cli", "kiro.skills", "kiro-home/skills/"),
    ];
    for (client, surface, source, root) in cases {
        let e = entries()
            .into_iter()
            .find(|e| e.descriptor.id.0 == client)
            .unwrap();
        let w = decls(&e)
            .iter()
            .find(|w| w.surface == SurfaceId(surface.into()))
            .unwrap();
        assert!(w.verified, "{surface}");
        let reader = e.reader.as_ref().unwrap();

        // 1. the fixture skill sits where the declaration says, and reads back
        let files = case_files(client, "skill", "valid");
        let manifests: Vec<(String, Vec<u8>)> = files
            .iter()
            .filter_map(|(p, b)| {
                p.split_once(root)
                    .map(|(_, rel)| (rel.to_owned(), b.clone()))
                    .filter(|(rel, _)| rel.ends_with("/SKILL.md"))
            })
            .collect();
        assert_eq!(
            manifests.len(),
            1,
            "{surface}: one fixture manifest under {root}"
        );
        let out = reader.read(&root_obs(source, &manifests)).unwrap();
        assert_eq!(out.skills.len(), 1);
        let s = &out.skills[0];
        assert_eq!(s.state, ParseState::Valid);
        assert_eq!(
            Some(&s.dir_name),
            s.name.as_ref(),
            "folder name equals manifest name"
        );
        // every file of the fixture skill folder is one the declaration lets a write create
        for (p, _) in &files {
            if let Some((_, rel)) = p.split_once(root) {
                assert!(
                    may_create(w, rel),
                    "{surface}: fixture file {rel} is outside may_create"
                );
            }
        }

        // 2. a skill folder built from the declaration reads back as the same skill
        let name = "ams-generated";
        let rel_manifest = format!("{name}/{}", w.manifest);
        let created = [
            rel_manifest.as_str(),
            "ams-generated/references/a.md",
            "ams-generated/scripts/run.sh",
        ];
        for c in created {
            assert!(may_create(w, c), "{c}");
        }
        let out = reader
            .read(&root_obs(source, &[(rel_manifest, skill_md(name))]))
            .unwrap();
        assert_eq!(out.skills.len(), 1);
        assert_eq!(out.skills[0].name.as_deref(), Some(name));
        assert_eq!(out.skills[0].dir_name, name);
        assert_eq!(out.skills[0].state, ParseState::Valid);

        // 3. a mismatch between folder and manifest name is a read finding, so the writer must refuse it
        let bad = reader
            .read(&root_obs(
                source,
                &[("other-dir/SKILL.md".into(), skill_md(name))],
            ))
            .unwrap();
        assert!(!bad.skills[0].notes.is_empty());

        // 4. nothing outside the declaration is creatable
        for c in [
            "SKILL.md",
            "../x/SKILL.md",
            "/abs/SKILL.md",
            "a\\b/SKILL.md",
            "a//SKILL.md",
            "./a/SKILL.md",
            "a/../../b",
        ] {
            assert!(!may_create(w, c), "{c}");
        }
        let _ = (HOME, ReadState::Present);
    }
}

#[test]
fn the_kilo_skill_declaration_is_unverified_because_its_root_was_not_observed() {
    let e = entries()
        .into_iter()
        .find(|e| e.descriptor.id.0 == "kilo")
        .unwrap();
    for w in decls(&e) {
        assert!(!w.verified, "{}", w.surface.0);
    }
    let w = decls(&e)
        .iter()
        .find(|w| w.surface.0 == "kilo-vscode")
        .unwrap();
    assert!(
        w.unverified_reason
            .as_deref()
            .unwrap()
            .contains(".kilocode/skills")
    );
}

#[test]
fn each_skill_write_rule_fires_alone() {
    use ams_registry::Rule;
    let fire = |f: &dyn Fn(&mut AdapterEntry)| -> Vec<Rule> {
        let mut e = ams_adapter_codex::register();
        f(&mut e);
        validate(&e).into_iter().map(|x| x.rule).collect()
    };
    assert!(fire(&|_| {}).is_empty());
    // a declaration that points at nothing also has no verified read row behind it
    let got = fire(&|e| e.descriptor.skill_writes[0].surface = SurfaceId("nope".into()));
    assert!(got.contains(&Rule::V21SkillWriteSurfaceOrSourceNotDeclared));
    let got = fire(&|e| e.descriptor.skill_writes[0].source = SourceId("codex.config".into()));
    assert!(got.contains(&Rule::V25SkillWriteNeedsSkillRootSource));
    assert_eq!(
        fire(&|e| {
            let w = e.descriptor.skill_writes[0].clone();
            e.descriptor.skill_writes.push(w);
        }),
        [Rule::V24DuplicateSkillWrite]
    );
    assert_eq!(
        fire(&|e| e.descriptor.skill_writes[0].verified_client_range = None),
        [Rule::V22VerifiedSkillWriteNeedsRangeAndProof]
    );
    assert_eq!(
        fire(&|e| e.descriptor.skill_writes[0].proof_tests.clear()),
        [Rule::V22VerifiedSkillWriteNeedsRangeAndProof]
    );
    assert_eq!(
        fire(&|e| {
            for r in &mut e.descriptor.rows {
                r.read_confidence = ams_adapter_api::capability::Confidence::Unknown;
            }
        })
        .iter()
        .filter(|r| **r == Rule::V23VerifiedSkillWriteNeedsVerifiedRead)
        .count(),
        1
    );
}
