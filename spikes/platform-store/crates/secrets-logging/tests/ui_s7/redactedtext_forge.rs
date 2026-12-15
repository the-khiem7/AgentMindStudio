use secrets_logging::redact::RedactedText;
fn main() {
    let _r = RedactedText("forged".to_string());
}
