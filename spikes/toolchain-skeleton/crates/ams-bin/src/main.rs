//! Wiring crate placeholder: prints the crate names it links.
#![allow(clippy::print_stdout)]

fn main() {
    println!(
        "ams {} [{}]",
        env!("CARGO_PKG_VERSION"),
        [
            ams_domain::NAME,
            ams_view::NAME,
            ams_core::NAME,
            ams_adapters::NAME,
            ams_platform::NAME,
            ams_store::NAME,
            ams_ui::NAME
        ]
        .join(",")
    );
}
