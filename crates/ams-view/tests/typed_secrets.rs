//! TST-56 at the type level: view data carries text only as `SafeText`, and a credential value has no
//! text form, so a secret cannot reach a Slint `string` property through these types.

use ams_view::{CredentialBinding, RedactedValue};

const READ_RS: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/read.rs"));

#[test]
fn the_only_plain_string_in_the_read_view_models_is_the_filter_text() {
    let mut strings: Vec<&str> = READ_RS
        .lines()
        .map(str::trim)
        .filter(|l| l.starts_with("pub ") && l.contains(": String"))
        .collect();
    strings.sort_unstable();
    assert_eq!(
        strings,
        vec!["pub text: String,"],
        "only the user's own filter text may be a plain String"
    );
}

#[test]
fn a_credential_binding_has_a_name_and_a_hidden_value_only() {
    let at = READ_RS
        .find("pub struct CredentialBinding")
        .expect("the credential binding type");
    let body = &READ_RS[at..at + READ_RS[at..].find('}').expect("end of the struct")];
    assert!(body.contains("pub value: RedactedValue"), "{body}");
    assert!(!body.contains(": String"), "{body}");
}

#[test]
fn a_redacted_value_says_only_that_it_is_hidden() {
    let b = CredentialBinding {
        name: ams_view::SafeText::from_catalogue("bearer_token_env_var"),
        client: None,
        value: RedactedValue::hidden(),
        differs: true,
    };
    assert_eq!(b.value.label(), "Redacted value");
    assert_eq!(
        format!("{:?}", b.value),
        "RedactedValue(())",
        "the debug form has no content either"
    );
}

const WRITE_RS: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/write.rs"));

#[test]
fn the_write_view_models_hold_no_plain_string_field() {
    let strings: Vec<&str> = WRITE_RS
        .lines()
        .map(str::trim)
        .filter(|l| l.starts_with("pub ") && l.contains("String"))
        .collect();
    assert!(
        strings.is_empty(),
        "a plan review or a history row must carry SafeText only: {strings:?}"
    );
}

#[test]
fn a_preserved_binding_carries_a_name_and_a_hidden_value() {
    let at = WRITE_RS
        .find("pub struct PreservedBinding")
        .expect("the preserved binding type");
    let body = &WRITE_RS[at..at + WRITE_RS[at..].find('}').expect("end of the struct")];
    assert!(body.contains("pub binding: CredentialBinding"), "{body}");
}

#[test]
fn the_review_lists_what_inv_3_requires() {
    let at = WRITE_RS
        .find("pub struct PlanReview")
        .expect("the review type");
    let body = &WRITE_RS[at..at + WRITE_RS[at..].find("\n}").expect("end of the struct")];
    for field in [
        "changes",
        "targets",
        "preserved",
        "warnings",
        "snapshot",
        "rollback",
        "confirm_token",
    ] {
        assert!(body.contains(&format!("pub {field}:")), "{field}");
    }
}
