#![allow(dead_code, clippy::unwrap_used, clippy::expect_used, clippy::panic)]
//! Helpers of the setup file journeys: the setup side over a sandbox world, servers with the secret
//! shapes the export scan looks at, and the places the files live. Every path is under `%TEMP%`; every
//! secret is a synthetic sentinel built here.

use std::path::PathBuf;
use std::sync::Arc;

use ams_app::app::{SetupOptions, SetupSide};
use ams_platform::setupfile::RealSetupFile;
use ams_service_api::SetupService;
use ams_view::{ItemKey, SetupExportRequest, SetupExportResult};

use super::write::World;

/// A synthetic secret that no view, log, journal, file or error may show.
pub const SENTINEL: &str = "AMS-SENTINEL-setup-0f3a9c51d27e";

/// The setup side over the sandbox world, with the real file port.
pub fn side(w: &World) -> Arc<SetupSide> {
    let cfg = w.p.config();
    let opts = SetupOptions::for_profile(
        &cfg.home,
        &cfg.appdata,
        &w.p.data.to_string_lossy(),
        &cfg.version,
    );
    let port = Arc::new(RealSetupFile::new(opts.forbidden.clone()));
    SetupSide::new(Arc::clone(&w.write), port, opts)
}

/// The folder for setup files of a world: beside the profile, outside every forbidden folder.
pub fn out_dir(w: &World) -> PathBuf {
    let d = w.p.sandbox.p("out");
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// Adds servers to the Kiro user config of the sandbox: two that export (references only), one with
/// a literal value in `env`, one with a literal header, then scans again.
pub fn plant_servers(w: &World) {
    let kiro = w.p.home.join(".kiro/settings/mcp.json");
    let mut doc: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&kiro).unwrap()).unwrap();
    doc["mcpServers"]["setup-local"] = serde_json::json!({
        "command": "npx",
        "args": ["-y", "setup-demo-pkg", "--port", "8123"],
        "env": { "SETUP_API_KEY": "${SETUP_API_KEY_VAR}" }
    });
    doc["mcpServers"]["setup-remote"] = serde_json::json!({
        "url": "https://setup.example.invalid/mcp",
        "headers": { "Authorization": "Bearer ${SETUP_REMOTE_TOKEN}" }
    });
    doc["mcpServers"]["setup-bad-env"] = serde_json::json!({
        "command": "setup-bad-tool",
        "args": ["--flag"],
        "env": { "PLAIN_NAME": SENTINEL }
    });
    doc["mcpServers"]["setup-bad-header"] = serde_json::json!({
        "url": "https://bad.example.invalid/mcp",
        "headers": { "X-Planted": SENTINEL }
    });
    std::fs::write(&kiro, serde_json::to_vec_pretty(&doc).unwrap()).unwrap();
    w.rescan();
}

/// The item key of a server by name in the Export preview.
pub fn key_of(side: &SetupSide, name: &str) -> ItemKey {
    side.export_preview()
        .unwrap()
        .servers
        .iter()
        .find(|r| r.name.as_str() == name)
        .unwrap_or_else(|| panic!("no server {name} in the export preview"))
        .item
}

/// Exports the named servers to `file` in the out folder of `w`.
pub fn export_named(
    w: &World,
    side: &SetupSide,
    names: &[&str],
    file: &str,
) -> (
    PathBuf,
    Result<SetupExportResult, Box<ams_view::SetupExportError>>,
) {
    let path = out_dir(w).join(file);
    let req = SetupExportRequest {
        items: names.iter().map(|n| key_of(side, n)).collect(),
        path: path.to_string_lossy().into_owned(),
        overwrite: false,
    };
    (path.clone(), side.export(&req))
}
