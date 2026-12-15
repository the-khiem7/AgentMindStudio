use secrets_logging::redact::SensitiveText;
fn main() {
    let s = SensitiveText::new("x");
    let _ = serde_json::to_string(&s);
}
