use secrecy::SecretString;
use ams_core::redact::ViewModelRow;
fn main() {
    let s = SecretString::from("x".to_string());
    let _ = ViewModelRow::new(&s);
}
