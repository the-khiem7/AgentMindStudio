use secrets_logging::redact::ViewModelRow;
fn main() {
    let raw = String::from("plain");
    let _ = ViewModelRow::new(&raw);
}
