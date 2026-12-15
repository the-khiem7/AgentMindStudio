pub mod redact;
pub mod logging;
pub mod panic;
pub mod diag;
pub mod mem;
pub mod dpapi;

pub fn sentinel() -> String {
    format!("AMS-SENTINEL-{}", uuid::Uuid::new_v4().simple())
}
