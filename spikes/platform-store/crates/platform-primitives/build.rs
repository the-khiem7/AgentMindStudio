fn main() {
    use embed_manifest::{embed_manifest, manifest::Setting, new_manifest};
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-env-changed=AMS_SPIKE_LONGPATH_MANIFEST");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") && std::env::var_os("AMS_SPIKE_LONGPATH_MANIFEST").is_some() {
        embed_manifest(new_manifest("PlatformPrimitives").long_path_aware(Setting::Enabled)).expect("manifest");
    }
}
