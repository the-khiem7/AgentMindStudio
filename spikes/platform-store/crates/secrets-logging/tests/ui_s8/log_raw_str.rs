use secrets_logging::logging::log_event;
use secrets_logging::redact::SafeField;
fn main() {
    log_event("demo", &[SafeField::Text("raw", "a raw &str")]);
}
