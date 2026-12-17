//! Compiles `ui/app.slint` with the fluent style. Debug info is emitted outside release builds so the
//! headless tests can query elements by type name (`i-slint-backend-testing`). `AMS_UI_DEBUG_INFO=1`
//! adds it to a release build too: `cargo xtask release-tests` sets it to run the headless tests in
//! the release profile; `cargo xtask package` never sets it, so the shipped exe carries none.
#[allow(clippy::disallowed_methods)] // a build script reads the build profile; the UI crate itself has no environment authority
fn main() -> Result<(), slint_build::CompileError> {
    println!("cargo:rerun-if-env-changed=AMS_UI_DEBUG_INFO");
    let debug_info = std::env::var("PROFILE")
        .map(|p| p != "release")
        .unwrap_or(true)
        || std::env::var("AMS_UI_DEBUG_INFO").is_ok_and(|v| v == "1");
    let config = slint_build::CompilerConfiguration::new()
        .with_style("fluent".into())
        .with_debug_info(debug_info);
    slint_build::compile_with_config("ui/app.slint", config)
}
