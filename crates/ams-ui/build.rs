//! Compiles `ui/app.slint` with the fluent style. Debug info is emitted outside release builds so the
//! headless tests can query elements by type name (`i-slint-backend-testing`).
#[allow(clippy::disallowed_methods)] // a build script reads the build profile; the UI crate itself has no environment authority
fn main() -> Result<(), slint_build::CompileError> {
    let debug_info = std::env::var("PROFILE")
        .map(|p| p != "release")
        .unwrap_or(true);
    let config = slint_build::CompilerConfiguration::new()
        .with_style("fluent".into())
        .with_debug_info(debug_info);
    slint_build::compile_with_config("ui/app.slint", config)
}
