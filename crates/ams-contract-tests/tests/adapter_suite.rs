//! The adapter contract suite for all five adapters (the same procedures the Codex and Kilo
//! adapters passed in SPK-5, now over Kiro, Copilot CLI and Copilot in VS Code too), the
//! capability rows of the read matrix (AMS-D27), client detection (AMS-Q18) and custom paths.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod common;

use std::collections::BTreeSet;

use ams_adapter_api::AdapterEntry;
use ams_adapter_api::capability::Confidence;
use ams_adapter_api::model::{ArtifactKind, ObservationSet, ObservedSource};
use ams_adapter_api::tokens::EnvSnapshot;
use ams_registry::Registry;
use ams_registry::custom::{CustomPathError, CustomPaths};
use ams_registry::detect::{ClientStatus, FakeProbe, Presence, VersionEvidence, detect};
use common::fixtures::{HOME, registry};
use proptest::prelude::*;

fn all() -> Vec<AdapterEntry> {
    vec![
        ams_adapter_codex::register(),
        ams_adapter_kilo::register(),
        ams_adapter_kiro::register(),
        ams_adapter_copilot_cli::register(),
        ams_adapter_copilot_vscode::register(),
    ]
}

#[test]
fn five_adapters_register_through_one_registry_without_findings() {
    // TST-50 and INV-10: no per-client code in the registry, every V rule passes
    let reg = Registry::new(&[
        ams_adapter_codex::register,
        ams_adapter_kilo::register,
        ams_adapter_kiro::register,
        ams_adapter_copilot_cli::register,
        ams_adapter_copilot_vscode::register,
    ])
    .map_err(|f| format!("{f:?}"))
    .unwrap();
    assert_eq!(reg.entries().len(), 5);
}

#[test]
fn descriptors_are_complete_and_consistent() {
    for e in all() {
        let d = &e.descriptor;
        let id = &d.id.0;
        assert!(
            !d.surfaces.is_empty() && !d.sources.is_empty() && !d.rows.is_empty(),
            "{id}"
        );
        let surfaces: BTreeSet<_> = d.surfaces.iter().collect();
        for s in &d.sources {
            assert!(!s.consumers.is_empty(), "{id}: {} has no consumer", s.id.0);
            assert!(s.consumers.iter().all(|c| surfaces.contains(c)), "{id}");
            assert!(
                s.template.starts_with('$'),
                "{id}: tokens only, no literal path"
            );
            assert!(!s.template.contains(".."), "{id}");
        }
        let sources: BTreeSet<_> = d.sources.iter().map(|s| &s.id).collect();
        for r in &d.rows {
            assert!(sources.contains(&r.source), "{id}");
            // only the three proven MCP rows declare a write (tests/write_rows.rs, TST-41)
            let proven = r.artifact == ArtifactKind::McpServer
                && matches!(
                    (id.as_str(), r.surface.0.as_str()),
                    ("codex", "codex-cli") | ("kiro", "kiro-cli") | ("kilo", "kilo-vscode")
                );
            assert_eq!(r.write.is_some(), proven, "{id}/{}", r.surface.0);
            assert!(!r.evidence.is_empty(), "{id}: every row names its fixtures");
        }
        // every declared surface has the three read rows
        for s in &d.surfaces {
            for kind in [
                ArtifactKind::McpServer,
                ArtifactKind::Skill,
                ArtifactKind::Instruction,
            ] {
                assert!(
                    d.rows.iter().any(|r| &r.surface == s && r.artifact == kind),
                    "{id}/{} lacks a {kind:?} row",
                    s.0
                );
            }
        }
    }
}

#[test]
fn six_rows_are_unknown_confidence_and_nine_are_verified() {
    // AMS-D27: Copilot CLI (3), Copilot in VS Code skill and instruction, Kilo instruction
    let mut unknown = BTreeSet::new();
    let mut verified = BTreeSet::new();
    for e in all() {
        for r in &e.descriptor.rows {
            let family = (e.descriptor.id.0.clone(), r.artifact);
            match r.read_confidence {
                Confidence::Unknown => unknown.insert(family),
                Confidence::Verified => verified.insert(family),
                other => panic!("unexpected confidence {other:?}"),
            };
        }
    }
    let expect_unknown: BTreeSet<(String, ArtifactKind)> = [
        ("copilot-cli", ArtifactKind::McpServer),
        ("copilot-cli", ArtifactKind::Skill),
        ("copilot-cli", ArtifactKind::Instruction),
        ("copilot-vscode", ArtifactKind::Skill),
        ("copilot-vscode", ArtifactKind::Instruction),
        ("kilo", ArtifactKind::Instruction),
    ]
    .into_iter()
    .map(|(a, k)| (a.to_owned(), k))
    .collect();
    assert_eq!(unknown, expect_unknown);
    assert_eq!(verified.len(), 9);
    assert!(unknown.is_disjoint(&verified));
}

#[test]
fn only_codex_kiro_and_kilo_expose_write_traits() {
    for e in all() {
        let writes = e.planner.is_some() || e.applier.is_some();
        let may = matches!(e.descriptor.id.0.as_str(), "codex" | "kiro" | "kilo");
        assert_eq!(writes, may, "{}", e.descriptor.id.0);
        assert!(e.reader.is_some());
    }
}

fn observe_all(e: &AdapterEntry, bytes: &[u8]) -> ObservationSet {
    let mut sources = Vec::new();
    for s in &e.descriptor.sources {
        let mut o = ObservedSource::present(s.id.clone(), bytes.to_vec(), [0; 32]);
        if s.shape != ams_adapter_api::model::SourceShape::File {
            let marker = ObservedSource::present(s.id.clone(), Vec::new(), [0; 32]);
            sources.push(marker);
            o.entry = if s.shape == ams_adapter_api::model::SourceShape::SkillRoot {
                "x/SKILL.md".into()
            } else {
                format!("x{}", s.suffix.as_deref().unwrap_or(".md"))
            };
        }
        sources.push(o);
    }
    ObservationSet {
        sources,
        env: EnvSnapshot::new(Some(HOME), Some(common::fixtures::APPDATA), &[]),
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    /// Total: any bytes in any source never panic and never return a contract error.
    #[test]
    fn every_adapter_is_total_over_arbitrary_bytes(
        bytes in proptest::collection::vec(any::<u8>(), 0..400),
        prefix in 0usize..4
    ) {
        let mut b = match prefix {
            1 => vec![0xEF, 0xBB, 0xBF],
            2 => b"---\n".to_vec(),
            3 => b"{\"mcpServers\":{\"a\":".to_vec(),
            _ => Vec::new(),
        };
        b.extend_from_slice(&bytes);
        for e in all() {
            let set = observe_all(&e, &b);
            let r = e.reader.as_ref().unwrap();
            let out = r.read(&set);
            prop_assert!(out.is_ok());
            let out = out.unwrap();
            let _ = r.read_followup(&out, &set);
        }
    }
}

#[test]
fn reads_are_deterministic() {
    // P5-5 over the three new adapters as well: a thousand reads of one input are identical
    let cases = [
        ("kiro", "kiro", "mcp", "valid-layers"),
        ("copilot-cli", "copilot-cli", "mcp", "valid-layers"),
        ("copilot-vscode", "copilot-vscode", "mcp", "valid-layers"),
        ("kiro", "kiro", "instruction", "activation-set"),
        (
            "copilot-vscode",
            "copilot-vscode",
            "instruction",
            "activation-set",
        ),
    ];
    for (client, id, artefact, case) in cases {
        let e = all().into_iter().find(|e| e.descriptor.id.0 == id).unwrap();
        let files = common::fixtures::case_files(client, artefact, case);
        let (_, bytes) = files
            .iter()
            .find(|(p, _)| !p.starts_with("project-layer") && !p.starts_with("layer-workspace"))
            .unwrap();
        let set = observe_all(&e, bytes);
        let first = format!("{:?}", e.reader.as_ref().unwrap().read(&set).unwrap());
        for _ in 0..1000 {
            assert_eq!(
                first,
                format!("{:?}", e.reader.as_ref().unwrap().read(&set).unwrap())
            );
        }
    }
}

#[test]
fn values_never_reach_warnings_notes_or_credential_names() {
    // P5-9: a sentinel in every value position of every JSON-shaped format
    const S: &str = "AMS_SENTINEL_SECRET_7f3a";
    let json = format!(
        r#"{{"mcpServers":{{"a":{{"url":"https://example.invalid/mcp","headers":{{"X-Key":"{S}"}},
        "env":{{"AMS_KEY":"{S}"}}}}}},"servers":{{"b":{{"command":"x","env":{{"K":"{S}"}}}}}},
        "mcp":{{"c":{{"type":"local","command":["x"],"environment":{{"K":"{S}"}}}}}},"bad":{S}"#
    );
    for e in all() {
        let set = observe_all(&e, json.as_bytes());
        let out = e.reader.as_ref().unwrap().read(&set).unwrap();
        let shown = format!(
            "{:?} {:?} {:?}",
            out.warnings,
            out.notes,
            out.mcp
                .iter()
                .flat_map(|m| m.credential_refs.clone())
                .collect::<Vec<_>>()
        );
        assert!(!shown.contains(S), "{}: {shown}", e.descriptor.id.0);
    }
    // and the same for a well-formed document
    let ok = format!(
        r#"{{"mcpServers":{{"a":{{"url":"https://example.invalid/mcp","headers":{{"X-Key":"{S}"}},"env":{{"AMS_KEY":"{S}"}}}}}}}}"#
    );
    let e = ams_adapter_kiro::register();
    let out = e
        .reader
        .as_ref()
        .unwrap()
        .read(&observe_all(&e, ok.as_bytes()))
        .unwrap();
    let names: Vec<_> = out.mcp[0]
        .credential_refs
        .iter()
        .map(|c| c.name.as_str())
        .collect();
    assert_eq!(names, ["X-Key", "AMS_KEY"], "sorted by form, then name");
}

// ---- detection ---------------------------------------------------------------------------

fn probe_with(files: &[(&str, &str)], dirs: &[(&str, &[&str])]) -> FakeProbe {
    let mut p = FakeProbe::default();
    for (k, v) in files {
        p.files.insert((*k).to_owned(), (*v).to_owned());
    }
    for (k, v) in dirs {
        p.dirs
            .insert((*k).to_owned(), v.iter().map(|s| (*s).to_owned()).collect());
    }
    p
}

fn find<'a>(
    d: &'a [ams_registry::detect::Detection],
    surface: &str,
) -> &'a ams_registry::detect::Detection {
    d.iter().find(|x| x.surface.0 == surface).unwrap()
}

#[test]
fn detection_reports_installed_user_data_and_version_from_metadata_only() {
    let reg = registry();
    let env = EnvSnapshot::new(Some(HOME), Some(common::fixtures::APPDATA), &[]);
    let mut p = probe_with(
        &[(
            r"C:\Users\test\AppData\Roaming\npm\node_modules\@openai\codex\package.json",
            r#"{"name":"@openai/codex","version":"0.125.0"}"#,
        )],
        &[
            (r"C:\Users\test\.codex", &[]),
            (r"C:\Users\test\.kiro", &[]),
            (r"C:\Users\test\AppData\Roaming\Kiro\User", &[]),
            (r"C:\Users\test\AppData\Roaming\Code\User", &[]),
            (r"C:\Users\test\.config\kilo", &[]),
            (
                r"C:\Users\test\.vscode\extensions",
                &[
                    "kilocode.kilo-code-7.8.14-win32-x64",
                    "kilocode.kilo-code-7.8.40-win32-x64",
                    "anthropic.claude-code-2.1.341",
                ],
            ),
        ],
    );
    p.executables
        .insert("kiro-cli".into(), r"C:\Tools\kiro-cli.exe".into());
    p.file_versions
        .insert(r"C:\Tools\kiro-cli.exe".into(), "3.10.3".into());
    let d = detect(&reg, &env, &p);

    let codex = find(&d, "codex-cli");
    assert_eq!(codex.installed, Presence::Present);
    assert_eq!(codex.status, ClientStatus::Ready);
    let v = codex.version.as_ref().unwrap();
    assert_eq!(
        (v.text.as_str(), v.evidence),
        ("0.125.0", VersionEvidence::PackageManifest)
    );

    let cli = find(&d, "kiro-cli");
    assert_eq!(cli.status, ClientStatus::Ready);
    assert_eq!(cli.version.as_ref().unwrap().text, "3.10.3");
    assert_eq!(
        cli.version.as_ref().unwrap().evidence,
        VersionEvidence::FileResource
    );
    // the IDE binary was not located, user data exists: shown as such, not as an error
    let ide = find(&d, "kiro-ide");
    assert_eq!(ide.installed, Presence::Absent);
    assert_eq!(ide.status, ClientStatus::UserDataOnly);

    let kilo = find(&d, "kilo-vscode");
    assert_eq!(
        kilo.version.as_ref().unwrap().text,
        "7.8.40",
        "the newest extension folder wins"
    );
    assert_eq!(
        kilo.version.as_ref().unwrap().evidence,
        VersionEvidence::ExtensionFolderName
    );
    assert_eq!(kilo.status, ClientStatus::Ready);
    // a surface with no install probe never claims "absent"
    assert_eq!(find(&d, "kilo-jetbrains").installed, Presence::Unknown);
    assert_eq!(find(&d, "codex-desktop").installed, Presence::Unknown);

    // Copilot in VS Code: the host exists, the extension does not
    let vs = find(&d, "copilot-vscode");
    assert_eq!(vs.installed, Presence::Absent);
    assert_eq!(vs.status, ClientStatus::UserDataOnly);
    // Copilot CLI: nothing found is "Not detected" (TST-38)
    let cc = find(&d, "copilot-cli");
    assert_eq!(cc.status, ClientStatus::NotDetected);
    assert!(cc.version.is_none());
}

#[test]
fn detection_follows_the_home_override_and_never_guesses() {
    let reg = registry();
    let env = EnvSnapshot::new(
        Some(HOME),
        Some(common::fixtures::APPDATA),
        &[("CODEX_HOME", r"D:\tools\codex")],
    );
    let p = probe_with(&[], &[(r"D:\tools\codex", &[])]);
    let d = detect(&reg, &env, &p);
    let c = find(&d, "codex-cli");
    assert_eq!(c.user_data, Presence::Present);
    assert_eq!(c.user_data_paths, [r"D:\tools\codex"]);
    // no APPDATA known: the VS Code facts cannot resolve and stay absent instead of guessed
    let env = EnvSnapshot::new(Some(HOME), None, &[]);
    let d = detect(
        &reg,
        &env,
        &probe_with(&[], &[(r"C:\Users\test\Code\User", &[])]),
    );
    assert_eq!(find(&d, "copilot-vscode").status, ClientStatus::NotDetected);
}

// ---- custom paths ------------------------------------------------------------------------

#[test]
fn custom_paths_are_validated_text_only() {
    let reg = registry();
    let mut c = CustomPaths::new();
    let added = c
        .add(&reg, "codex", r"D:/work/codex-extra/", "Extra")
        .unwrap();
    assert_eq!(added.root, r"D:\work\codex-extra");
    assert_eq!(
        c.add(&reg, "codex", r"d:\WORK\codex-extra", "again")
            .unwrap_err(),
        CustomPathError::Duplicate,
        "same path in another case"
    );
    assert!(
        c.add(&reg, "kilo", r"D:\work\codex-extra", "other adapter")
            .is_ok()
    );
    assert_eq!(
        c.add(&reg, "nobody", r"D:\x", "x").unwrap_err(),
        CustomPathError::UnknownAdapter
    );
    assert_eq!(
        c.add(&reg, "codex", r"relative\dir", "x").unwrap_err(),
        CustomPathError::NotAbsolute
    );
    assert_eq!(
        c.add(&reg, "codex", &format!(r"D:\a\{}\b", ".."), "x")
            .unwrap_err(),
        CustomPathError::EscapesRoot
    );
    assert_eq!(
        c.add(&reg, "codex", r"D:\a\CON", "x").unwrap_err(),
        CustomPathError::ReservedName
    );
    assert_eq!(
        c.add(&reg, "codex", r"D:\ok", "  ").unwrap_err(),
        CustomPathError::BadLabel
    );
    assert_eq!(c.as_slice().len(), 2);
    assert!(c.remove("codex", r"D:\WORK\CODEX-EXTRA"));
    assert_eq!(c.as_slice().len(), 1);
    // every refusal has a stable code and no path text
    assert_eq!(CustomPathError::Duplicate.code(), "AMS-REG-005");
    assert!(!CustomPathError::EscapesRoot.to_string().contains(r"D:\"));
}

#[test]
fn a_custom_root_reads_as_a_closer_layer() {
    // the read service resolves the adapter's sources under the custom root (TST-12)
    let files = common::fixtures::case_files("codex", "mcp", "valid-layers");
    let s = common::fixtures::scan_files(&files, &[], Some(("codex", "project-layer")));
    let layers: BTreeSet<&str> = s.inv.items.iter().map(|i| i.layer.name.as_str()).collect();
    assert_eq!(layers, BTreeSet::from(["project-layer", "user"]));
}
