//! `cargo run -p xtask -- ui-deps` (P5-15): the UI crate may depend directly on `slint`,
//! `ams-viewmodel` and `ams-service-api` (and `slint-build` at build time), and on no other
//! AMS crate or OS-facing crate. The transitive closure is not checked: Slint itself links OS crates.
use anyhow::{Result, bail};
use cargo_metadata::{DependencyKind, MetadataCommand};

const UI_CRATE: &str = "ams-ui";
const ALLOWED_NORMAL: &[&str] = &["slint", "ams-viewmodel", "ams-service-api"];
const ALLOWED_BUILD: &[&str] = &["slint-build"];

pub fn run() -> Result<()> {
    let md = MetadataCommand::new().no_deps().exec()?;
    let Some(p) = md.workspace_packages().into_iter().find(|p| p.name == UI_CRATE) else {
        bail!("crate `{UI_CRATE}` not found in the workspace");
    };
    let mut failures = Vec::new();
    for d in &p.dependencies {
        let ok = match d.kind {
            DependencyKind::Normal => ALLOWED_NORMAL.contains(&d.name.as_str()),
            DependencyKind::Build => ALLOWED_BUILD.contains(&d.name.as_str()),
            _ => true,
        };
        if !ok {
            failures.push(format!("{UI_CRATE}: direct dependency `{}` ({:?}) is not on the UI allowlist", d.name, d.kind));
        }
    }
    // the clippy configuration must exist and ban filesystem access
    let dir = p.manifest_path.parent().map(|d| d.to_owned());
    let cfg = dir.map(|d| d.join("clippy.toml")).and_then(|f| std::fs::read_to_string(f).ok()).unwrap_or_default();
    if !cfg.contains("std::fs::read") {
        failures.push(format!("{UI_CRATE}: clippy.toml is missing or does not ban std::fs::read"));
    }
    if failures.is_empty() {
        println!("ui-deps: ok");
        Ok(())
    } else {
        bail!("ui-deps failed:\n{}", failures.join("\n"))
    }
}
