fn main() {
    if let Err(e) = slint_build::compile("ui/main.slint") {
        eprintln!("slint build failed: {e}");
        std::process::exit(1);
    }
}
