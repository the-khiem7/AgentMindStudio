use secrets_logging::redact::SafeField;
fn main() {
    let _f = SafeField::Text("note", "raw text");
}
