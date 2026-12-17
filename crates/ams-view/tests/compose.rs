//! `SafeText::compose` builds a sentence only out of redacted texts, fixed words and numbers.

use ams_view::{SafePart, SafeText};

#[test]
fn compose_joins_texts_words_and_numbers_in_order() {
    let name = SafeText::from_catalogue("demo");
    let t = SafeText::compose(&[
        SafePart::Words("Install skill "),
        SafePart::Text(&name),
        SafePart::Words(" ("),
        SafePart::Number(1234),
        SafePart::Words(" bytes)"),
    ]);
    assert_eq!(t.as_str(), "Install skill demo (1234 bytes)");
    assert_eq!(SafeText::compose(&[]).as_str(), "");
}
