use secrecy::SecretString;
use secrets_logging::redact::ViewModelRow;
fn main() {
    let s = SecretString::from("x".to_string());
    let _ = ViewModelRow::new(&s);
}
