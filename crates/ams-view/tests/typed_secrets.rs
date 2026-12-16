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
