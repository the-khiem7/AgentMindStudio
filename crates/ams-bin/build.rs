//! Link settings of the `ams` binary.
//!
//! The debug window needs more than the 1 MiB default stack on Windows (AMS-D69). The workspace
//! `.cargo/config.toml` already passes `/STACK:8000000`; repeating it here keeps the binary
//! correct when `RUSTFLAGS` replaces the configured flags. The value only reserves address space.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows")
        && std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc")
    {
        println!("cargo:rustc-link-arg-bins=/STACK:8000000");
        // The binary asks for the rights of the user who starts it and nothing more: the release
        // package must need no elevation (GT-10). The manifest holds that one setting.
        use embed_manifest::{embed_manifest, empty_manifest, manifest::ExecutionLevel};
        if let Err(e) =
            embed_manifest(empty_manifest().requested_execution_level(ExecutionLevel::AsInvoker))
        {
            println!("cargo:warning=the execution level manifest was not embedded: {e}");
        }
    }
}
