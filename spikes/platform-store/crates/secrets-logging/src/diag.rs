//! S10 diagnostics report: typed allowlist, path tokens, codes only, fail-closed final check.
use std::collections::BTreeMap;
use std::path::Path;

use serde::Serialize;

use crate::redact::Redactor;

#[derive(Serialize)]
pub struct DiagnosticsReport {
    pub product_version: String,
    pub os_build: String,
    pub schema_step: u32,
    pub counts: BTreeMap<String, u64>,
    pub recent_error_codes: Vec<(String, u64)>,
    pub path_tokens: Vec<String>,
    pub warning_codes: Vec<String>,
}

/// In-memory model with planted secrets in three places.
pub struct Model {
    pub config_path: String,
    pub warning_text: String,
    pub nested_value: serde_json::Value,
    pub profile_dir: String,
}

/// Replaces the user-profile prefix with a token; the result is the only path form in the report.
pub fn path_token(path: &str, profile_dir: &str) -> String {
    match path.strip_prefix(profile_dir) {
        Some(rest) => format!("%USERPROFILE%{rest}"),
        None => "%PATH_OUTSIDE_PROFILE%".to_string(),
    }
}

pub fn build_report(m: &Model) -> DiagnosticsReport {
    DiagnosticsReport {
        product_version: "0.0.0-spike".into(),
        os_build: "10.0.22631".into(),
        schema_step: 2,
        counts: BTreeMap::from([("installations".to_string(), 3), ("sources".to_string(), 7)]),
        recent_error_codes: vec![("io_denied".into(), 2)],
        path_tokens: vec![path_token(&m.config_path, &m.profile_dir)],
        // free text never enters the report: only a code derived from its presence
        warning_codes: if m.warning_text.is_empty() { vec![] } else { vec!["warning_present".into()] },
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum ExportError {
    Unredacted(&'static str),
    Io(String),
}

/// Serializes, runs the final check, and writes through an atomic create/replace only when clean.
pub fn export(report: &serde_json::Value, redactor: &Redactor, target: &Path) -> Result<String, ExportError> {
    let text = serde_json::to_string_pretty(report).unwrap();
    redactor.final_check(&text).map_err(ExportError::Unredacted)?;
    let tmp = target.with_extension("json.tmp");
    std::fs::write(&tmp, &text).map_err(|e| ExportError::Io(e.to_string()))?;
    let r = if target.exists() {
        platform_primitives::replace::replace_file_w(target, &tmp)
    } else {
        platform_primitives::replace::move_file_ex_noclobber(&tmp, target)
    };
    r.map_err(|e| ExportError::Io(e.to_string()))?;
    Ok(text)
}
