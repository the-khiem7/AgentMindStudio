fn main() {
    // The edition is needed for the `styled-text` type and the @markdown macro (Slint 1.19).
    let config = slint_build::CompilerConfiguration::new().with_edition((1, 19));
    slint_build::compile_with_config("ui/main.slint", config).unwrap();
}
