//! Drift types, alias links, collisions and intentional differences (introduction 3.2, 3.3,
//! AMS-D8, AMS-Q44) over inventories scanned from files, and the conflict actions that follow.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod common;

use ams_adapter_api::model::SurfaceId;
use ams_core::drift::{
    AliasLinks, BindingKey, Disposition, DriftType, IntentionalDifferences, classify, missing_in,
    missing_key,
};
use ams_core::inventory::{Inventory, ItemKind};
use ams_core::ops::Operation;
use common::fixtures::scan_files;

fn f(rel: &str, text: &str) -> (String, Vec<u8>) {
    (rel.to_owned(), text.as_bytes().to_vec())
}

fn inv(files: &[(String, Vec<u8>)]) -> Inventory {
    scan_files(files, &[], None).inv
}

fn kinds(d: &[ams_core::drift::Drift]) -> Vec<DriftType> {
    d.iter().map(|x| x.kind).collect()
}

const CODEX: &str = "codex-home/config.toml";
const KILO: &str = "home/.config/kilo/kilo.jsonc";

#[test]
fn same_name_and_endpoint_with_other_fields_is_a_structural_difference() {
    let i = inv(&[
        f(
            CODEX,
            "[mcp_servers.docs]\ncommand = \"npx\"\nargs = [\"-y\", \"docs-mcp\"]\nenabled = true\n",
        ),
        f(
            KILO,
            r#"{"mcp":{"docs":{"type":"local","command":["npx","docs-mcp"],"enabled":false}}}"#,
        ),
    ]);
    let d = classify(
        &i,
        &AliasLinks::default(),
        &IntentionalDifferences::default(),
    );
    let k = kinds(&d);
    assert!(k.contains(&DriftType::StructuralDifference), "{k:?} {d:?}");
    assert!(!k.contains(&DriftType::NameCollision));
    let s = d
        .iter()
        .find(|x| x.kind == DriftType::StructuralDifference)
        .unwrap();
    assert!(s.fields.contains(&"enabled".to_owned()));
    assert_eq!(s.suggested_operation(), Some(Operation::UpdateBinding));
}

#[test]
fn a_version_pin_difference_is_version_drift_and_not_structural() {
    let i = inv(&[
        f(
            CODEX,
            "[mcp_servers.docs]\ncommand = \"npx\"\nargs = [\"-y\", \"docs-mcp@1.0.0\"]\n",
        ),
        f(
            KILO,
            r#"{"mcp":{"docs":{"type":"local","command":["npx","-y","docs-mcp@2.0.0"]}}}"#,
        ),
    ]);
    let k = kinds(&classify(
        &i,
        &AliasLinks::default(),
        &IntentionalDifferences::default(),
    ));
    assert_eq!(k, vec![DriftType::VersionDrift]);
}

#[test]
fn same_name_with_a_different_endpoint_is_a_name_collision_never_merged() {
    let i = inv(&[
        f(
            CODEX,
            "[mcp_servers.docs]\nurl = \"https://one.example.invalid/mcp\"\n",
        ),
        f(
            KILO,
            r#"{"mcp":{"docs":{"type":"remote","url":"https://two.example.invalid/mcp"}}}"#,
        ),
    ]);
    let d = classify(
        &i,
        &AliasLinks::default(),
        &IntentionalDifferences::default(),
    );
    assert_eq!(kinds(&d), vec![DriftType::NameCollision]);
    assert_eq!(
        d[0].suggested_operation(),
        None,
        "a collision needs an explicit conflict action"
    );
}

#[test]
fn different_names_with_the_same_endpoint_are_an_alias_difference_until_linked() {
    let i = inv(&[
        f(
            CODEX,
            "[mcp_servers.alpha]\nurl = \"https://one.example.invalid/mcp\"\n",
        ),
        f(
            KILO,
            r#"{"mcp":{"beta":{"type":"remote","url":"https://one.example.invalid/mcp"}}}"#,
        ),
    ]);
    let none = classify(
        &i,
        &AliasLinks::default(),
        &IntentionalDifferences::default(),
    );
    assert_eq!(kinds(&none), vec![DriftType::AliasDifference]);
    assert_eq!(none[0].disposition, Disposition::Pending);

    let a = i.find(ItemKind::Mcp, "alpha").unwrap();
    let b = i.find(ItemKind::Mcp, "beta").unwrap();
    let mut links = AliasLinks::default();
    links.link(BindingKey::of(b), BindingKey::of(a));
    let linked = classify(&i, &links, &IntentionalDifferences::default());
    assert_eq!(linked[0].disposition, Disposition::Linked);
    assert_eq!(linked[0].suggested_operation(), None);
}

#[test]
fn a_credential_difference_is_separate_never_repaired_and_can_be_intentional() {
    let i = inv(&[
        f(
            CODEX,
            "[mcp_servers.docs]\ncommand = \"npx\"\nargs = [\"-y\", \"docs-mcp\"]\n[mcp_servers.docs.env]\nA_TOKEN = \"sentinel-secret-1\"\n",
        ),
        f(
            KILO,
            r#"{"mcp":{"docs":{"type":"local","command":["npx","-y","docs-mcp"],"environment":{"B_TOKEN":"sentinel-secret-2"}}}}"#,
        ),
    ]);
    let d = classify(
        &i,
        &AliasLinks::default(),
        &IntentionalDifferences::default(),
    );
    assert_eq!(kinds(&d), vec![DriftType::CredentialBindingDifference]);
    assert_eq!(
        d[0].suggested_operation(),
        None,
        "never repaired by default"
    );
    assert!(!format!("{d:?}").contains("sentinel-secret"));

    let a = i.items.iter().find(|x| x.id == d[0].a).unwrap();
    let b = i.items.iter().find(|x| Some(x.id) == d[0].b).unwrap();
    let mut intentional = IntentionalDifferences::default();
    intentional.mark(
        DriftType::CredentialBindingDifference,
        BindingKey::of(b),
        BindingKey::of(a),
    );
    let d = classify(&i, &AliasLinks::default(), &intentional);
    assert_eq!(d[0].disposition, Disposition::Intentional);
}

#[test]
fn a_field_only_one_side_carries_is_an_unsupported_field_by_name() {
    let i = inv(&[
        f(
            CODEX,
            "[mcp_servers.docs]\nurl = \"https://one.example.invalid/mcp\"\nvendor_extra = 9\n",
        ),
        f(
            KILO,
            r#"{"mcp":{"docs":{"type":"remote","url":"https://one.example.invalid/mcp"}}}"#,
        ),
    ]);
    let d = classify(
        &i,
        &AliasLinks::default(),
        &IntentionalDifferences::default(),
    );
    let u = d
        .iter()
        .find(|x| x.kind == DriftType::UnsupportedField)
        .unwrap();
    assert_eq!(u.fields, vec!["vendor_extra".to_owned()]);
}

#[test]
fn a_logical_mcp_absent_on_a_target_surface_is_a_missing_binding_with_an_add_suggestion() {
    let i = inv(&[f(
        CODEX,
        "[mcp_servers.docs]\nurl = \"https://one.example.invalid/mcp\"\n",
    )]);
    let kilo = SurfaceId("kilo-cli".into());
    let m = missing_in(&i, &kilo, &IntentionalDifferences::default());
    assert_eq!(m.len(), 1);
    assert_eq!(m[0].kind, DriftType::MissingBinding);
    assert_eq!(m[0].surface.as_ref(), Some(&kilo));
    assert_eq!(m[0].suggested_operation(), Some(Operation::AddBinding));

    // an entry with another name but the same endpoint on the target is not "missing"
    let i = inv(&[
        f(
            CODEX,
            "[mcp_servers.docs]\nurl = \"https://one.example.invalid/mcp\"\n",
        ),
        f(
            KILO,
            r#"{"mcp":{"other":{"type":"remote","url":"https://one.example.invalid/mcp"}}}"#,
        ),
    ]);
    assert!(missing_in(&i, &kilo, &IntentionalDifferences::default()).is_empty());

    // a deliberate absence is recorded and stops suggesting an add
    let i = inv(&[f(
        CODEX,
        "[mcp_servers.docs]\nurl = \"https://one.example.invalid/mcp\"\n",
    )]);
    let item = i.find(ItemKind::Mcp, "docs").unwrap();
    let mut intentional = IntentionalDifferences::default();
    intentional.mark(
        DriftType::MissingBinding,
        BindingKey::of(item),
        missing_key(&kilo, "docs"),
    );
    let m = missing_in(&i, &kilo, &intentional);
    assert_eq!(m[0].disposition, Disposition::Intentional);
    assert_eq!(m[0].suggested_operation(), None);
}

#[test]
fn identical_bindings_have_no_drift() {
    let i = inv(&[
        f(
            CODEX,
            "[mcp_servers.docs]\ncommand = \"npx\"\nargs = [\"-y\", \"docs-mcp\"]\n",
        ),
        f(
            KILO,
            r#"{"mcp":{"docs":{"type":"local","command":["npx","-y","docs-mcp"]}}}"#,
        ),
    ]);
    assert!(
        classify(
            &i,
            &AliasLinks::default(),
            &IntentionalDifferences::default()
        )
        .is_empty()
    );
}
