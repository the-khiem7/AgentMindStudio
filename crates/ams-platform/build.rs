//! Embeds a long-path-aware manifest into this crate's test programs when `AMS_LONGPATH_MANIFEST`
//! is set, so the long-path tests can run with and without the manifest.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-env-changed=AMS_LONGPATH_MANIFEST");
    let windows = std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows");
    if windows && std::env::var_os("AMS_LONGPATH_MANIFEST").is_some() {
        use embed_manifest::{embed_manifest, manifest::Setting, new_manifest};
        if let Err(e) =
            embed_manifest(new_manifest("AmsPlatform").long_path_aware(Setting::Enabled))
        {
            println!("cargo:warning=the long-path manifest was not embedded: {e}");
        }
    }
}
