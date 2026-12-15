use secrets_logging::logging::log_event;
use secrets_logging::redact::SafeField;
fn main() {
    let s = String::from("a raw String");
    log_event("demo", &[SafeField::Text("raw", s)]);
}
