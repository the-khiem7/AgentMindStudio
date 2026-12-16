use ams_core::redact::ViewModelRow;
fn main() {
    let raw = String::from("plain");
    let _ = ViewModelRow::new(&raw);
}
