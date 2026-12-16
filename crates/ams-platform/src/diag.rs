//! Diagnostics export (AMS-D44, Phase 1 deliverable): a zip that holds metadata only.
//!
//! The report is a typed allowlist: product version, OS build, which clients were detected (id
//! and version), counts and stable error codes with their number of occurrences. It has no file
//! content, no path, no log text and no free text. Every string in it must be a plain token
//! (letters, digits, `.`, `_`, `-`, `+`, at most 64 characters), and the serialized report and every
//! zip entry pass the central redactor's final check; when either fails nothing is written
//! (fail closed). The user previews the same text (`DiagnosticsReport::to_json`) before saving.
//!
//! The zip is written with stored (uncompressed) entries by a small writer in this module, so the
//! file is deterministic and the product needs no archive crate.

use std::collections::BTreeMap;
use std::io::Write;
use std::path::Path;

use ams_core::redact::Redactor;
use serde::Serialize;

use crate::replace::move_file_ex_replace;
use crate::winenv::os_build;

/// File name of the report inside the zip.
pub const REPORT_ENTRY: &str = "diagnostics.json";
/// File name of the explanation inside the zip.
pub const README_ENTRY: &str = "README.txt";

const README_TEXT: &str = "AgentMindStudio diagnostics\r\n\
\r\n\
This file holds metadata only: versions, the Windows build, which AI clients were detected,\r\n\
counts and error codes. It holds no file content, no paths, no logs and no secrets.\r\n";

/// Why an export failed.
#[derive(Debug, thiserror::Error)]
pub enum DiagError {
    /// AMS-PLT-030: the redaction check found a secret pattern; nothing was written.
    #[error("AMS-PLT-030: the diagnostics were not written because a secret pattern was found.")]
    Unredacted,
    /// AMS-PLT-031: a value is not a plain token; nothing was written.
    #[error(
        "AMS-PLT-031: the diagnostics were not written because a value is not allowed in a report ({0})."
    )]
    InvalidField(&'static str),
    /// AMS-PLT-032
    #[error("AMS-PLT-032: the diagnostics file could not be written ({0:?}).")]
    Io(std::io::ErrorKind),
}

impl DiagError {
    /// The stable code of the error.
    pub fn code(&self) -> &'static str {
        match self {
            DiagError::Unredacted => "AMS-PLT-030",
            DiagError::InvalidField(_) => "AMS-PLT-031",
            DiagError::Io(_) => "AMS-PLT-032",
        }
    }
}

/// One AI client the scan looked for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DetectedClient {
    /// Stable adapter id, for example `codex`.
    pub id: String,
    pub detected: bool,
    /// The client version when it is known.
    pub version: Option<String>,
}

/// How often an error code occurred.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ErrorCount {
    pub code: String,
    pub count: u64,
}

/// The metadata the export holds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DiagnosticsReport {
    pub schema: u32,
    pub product_version: String,
    pub os_build: String,
    pub detected_clients: Vec<DetectedClient>,
    pub counts: BTreeMap<String, u64>,
    pub error_codes: Vec<ErrorCount>,
}

fn token_ok(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 64
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | '+'))
}

impl DiagnosticsReport {
    /// A report for the running Windows session: the version given and the OS build read from the registry.
    pub fn new(product_version: &str) -> Self {
        DiagnosticsReport {
            schema: 1,
            product_version: product_version.to_string(),
            os_build: os_build(),
            detected_clients: Vec::new(),
            counts: BTreeMap::new(),
            error_codes: Vec::new(),
        }
    }

    /// Checks that every string is a plain token.
    pub fn validate(&self) -> Result<(), DiagError> {
        let bad = |what| Err(DiagError::InvalidField(what));
        if !token_ok(&self.product_version) {
            return bad("product_version");
        }
        if !token_ok(&self.os_build) {
            return bad("os_build");
        }
        for c in &self.detected_clients {
            if !token_ok(&c.id) {
                return bad("client id");
            }
            if c.version.as_deref().is_some_and(|v| !token_ok(v)) {
                return bad("client version");
            }
        }
        if self.counts.keys().any(|k| !token_ok(k)) {
            return bad("count name");
        }
        if self.error_codes.iter().any(|e| !token_ok(&e.code)) {
            return bad("error code");
        }
        Ok(())
    }

    /// The report text, after the allowlist and the redaction check. This is what the user
    /// previews and what goes into the zip.
    pub fn to_json(&self, redactor: &Redactor) -> Result<String, DiagError> {
        self.validate()?;
        let json =
            serde_json::to_string_pretty(self).map_err(|_| DiagError::InvalidField("report"))?;
        redactor
            .final_check(&json)
            .map_err(|_| DiagError::Unredacted)?;
        Ok(json)
    }
}

/// What an export wrote.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExportSummary {
    pub entries: Vec<&'static str>,
    pub bytes: u64,
}

/// Writes the diagnostics zip to `target` (replacing an existing file). Nothing is written when
/// a check fails.
pub fn export_zip(
    report: &DiagnosticsReport,
    redactor: &Redactor,
    target: &Path,
) -> Result<ExportSummary, DiagError> {
    let json = report.to_json(redactor)?;
    redactor
        .final_check(README_TEXT)
        .map_err(|_| DiagError::Unredacted)?;
    let entries: [(&'static str, &[u8]); 2] = [
        (REPORT_ENTRY, json.as_bytes()),
        (README_ENTRY, README_TEXT.as_bytes()),
    ];
    let zip = build_zip(&entries);
    // The final check also runs over the finished archive bytes, so a bug in an entry cannot
    // slip a pattern past it.
    redactor
        .final_check(&String::from_utf8_lossy(&zip))
        .map_err(|_| DiagError::Unredacted)?;
    let dir = target
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let tmp = dir.join(format!(".ams-tmp-diag-{}", uuid::Uuid::new_v4().simple()));
    let written = std::fs::File::create_new(&tmp)
        .and_then(|mut f| f.write_all(&zip).and_then(|()| f.sync_all()))
        .and_then(|()| move_file_ex_replace(&tmp, target));
    if let Err(e) = written {
        let _ = std::fs::remove_file(&tmp);
        return Err(DiagError::Io(e.kind()));
    }
    Ok(ExportSummary {
        entries: vec![REPORT_ENTRY, README_ENTRY],
        bytes: zip.len() as u64,
    })
}

// ---------------------------------------------------------------- zip writer

fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &b in data {
        crc ^= u32::from(b);
        for _ in 0..8 {
            crc = if crc & 1 != 0 {
                (crc >> 1) ^ 0xEDB8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

/// A zip archive with stored entries and the fixed time 1980-01-01 00:00.
fn build_zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
    const DOS_DATE: u16 = (1 << 5) | 1; // 1980-01-01
    const UTF8_NAMES: u16 = 0x0800;
    let mut out = Vec::new();
    let mut central = Vec::new();
    for (name, data) in entries {
        let offset = out.len() as u32;
        let crc = crc32(data);
        let size = data.len() as u32;
        let name = name.as_bytes();
        out.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
        out.extend_from_slice(&20u16.to_le_bytes()); // version needed
        out.extend_from_slice(&UTF8_NAMES.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes()); // method: stored
        out.extend_from_slice(&0u16.to_le_bytes()); // time
        out.extend_from_slice(&DOS_DATE.to_le_bytes());
        out.extend_from_slice(&crc.to_le_bytes());
        out.extend_from_slice(&size.to_le_bytes()); // compressed
        out.extend_from_slice(&size.to_le_bytes()); // uncompressed
        out.extend_from_slice(&(name.len() as u16).to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes()); // extra
        out.extend_from_slice(name);
        out.extend_from_slice(data);

        central.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
        central.extend_from_slice(&20u16.to_le_bytes()); // made by
        central.extend_from_slice(&20u16.to_le_bytes()); // needed
        central.extend_from_slice(&UTF8_NAMES.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&DOS_DATE.to_le_bytes());
        central.extend_from_slice(&crc.to_le_bytes());
        central.extend_from_slice(&size.to_le_bytes());
        central.extend_from_slice(&size.to_le_bytes());
        central.extend_from_slice(&(name.len() as u16).to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes()); // extra
        central.extend_from_slice(&0u16.to_le_bytes()); // comment
        central.extend_from_slice(&0u16.to_le_bytes()); // disk
        central.extend_from_slice(&0u16.to_le_bytes()); // internal attributes
        central.extend_from_slice(&0u32.to_le_bytes()); // external attributes
        central.extend_from_slice(&offset.to_le_bytes());
        central.extend_from_slice(name);
    }
    let central_offset = out.len() as u32;
    let central_len = central.len() as u32;
    out.extend_from_slice(&central);
    out.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes()); // disk
    out.extend_from_slice(&0u16.to_le_bytes()); // disk with the directory
    out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
    out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
    out.extend_from_slice(&central_len.to_le_bytes());
    out.extend_from_slice(&central_offset.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes()); // comment length
    out
}

/// Reads the stored entries of a zip written by `build_zip` (tests and the preview of the export).
/// Returns `(name, bytes)` per entry, or `None` when the archive is malformed or a CRC differs.
pub fn read_stored_zip(zip: &[u8]) -> Option<Vec<(String, Vec<u8>)>> {
    let u16_at = |o: usize| zip.get(o..o + 2).map(|b| u16::from_le_bytes([b[0], b[1]]));
    let u32_at = |o: usize| {
        zip.get(o..o + 4)
            .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    };
    let eocd = zip.len().checked_sub(22)?;
    if u32_at(eocd)? != 0x0605_4b50 {
        return None;
    }
    let count = u16_at(eocd + 10)? as usize;
    let mut pos = u32_at(eocd + 16)? as usize;
    let mut out = Vec::new();
    for _ in 0..count {
        if u32_at(pos)? != 0x0201_4b50 || u16_at(pos + 10)? != 0 {
            return None;
        }
        let crc = u32_at(pos + 16)?;
        let size = u32_at(pos + 24)? as usize;
        let name_len = u16_at(pos + 28)? as usize;
        let extra = u16_at(pos + 30)? as usize;
        let comment = u16_at(pos + 32)? as usize;
        let local = u32_at(pos + 42)? as usize;
        let name = String::from_utf8(zip.get(pos + 46..pos + 46 + name_len)?.to_vec()).ok()?;
        let local_name = u16_at(local + 26)? as usize;
        let local_extra = u16_at(local + 28)? as usize;
        let start = local + 30 + local_name + local_extra;
        let data = zip.get(start..start + size)?.to_vec();
        if crc32(&data) != crc {
            return None;
        }
        out.push((name, data));
        pos += 46 + name_len + extra + comment;
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn report() -> DiagnosticsReport {
        let mut r = DiagnosticsReport::new("0.1.0");
        r.detected_clients = vec![
            DetectedClient {
                id: "codex".into(),
                detected: true,
                version: Some("0.50.1".into()),
            },
            DetectedClient {
                id: "kiro".into(),
                detected: false,
                version: None,
            },
        ];
        r.counts = BTreeMap::from([("installations".to_string(), 3), ("sources".to_string(), 7)]);
        r.error_codes = vec![ErrorCount {
            code: "AMS-ADP-005".into(),
            count: 2,
        }];
        r
    }

    #[test]
    fn crc32_matches_the_known_check_value() {
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
        assert_eq!(crc32(b""), 0);
    }

    #[test]
    fn the_export_is_a_zip_with_the_report_and_the_readme_only() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("diag.zip");
        let s = export_zip(&report(), &Redactor::new(), &target).unwrap();
        assert_eq!(s.entries, vec!["diagnostics.json", "README.txt"]);
        let bytes = std::fs::read(&target).unwrap();
        assert_eq!(bytes.len() as u64, s.bytes);
        let entries = read_stored_zip(&bytes).expect("a valid zip");
        let names: Vec<_> = entries.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(names, ["diagnostics.json", "README.txt"]);
        let json: serde_json::Value = serde_json::from_slice(&entries[0].1).unwrap();
        assert_eq!(json["product_version"], "0.1.0");
        assert_eq!(json["detected_clients"][0]["id"], "codex");
        assert_eq!(json["counts"]["sources"], 7);
        assert_eq!(json["error_codes"][0]["code"], "AMS-ADP-005");
        assert!(json["os_build"].as_str().unwrap().starts_with("10.0."));
        // Only the temporary-file cleanup left nothing behind.
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn the_report_has_no_path_and_no_user_name() {
        let json = report().to_json(&Redactor::new()).unwrap();
        for needle in [":\\", "/", "Users", "%USERPROFILE%"] {
            assert!(!json.contains(needle), "{needle} in {json}");
        }
    }

    #[test]
    fn a_planted_secret_in_a_value_stops_the_export_and_writes_nothing() {
        let secret = "sk-live-AMSSENTINEL1234567890abcdef";
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("diag.zip");
        // A plain-token value that is also a secret pattern passes the allowlist and must be
        // stopped by the redaction check.
        let mut r = report();
        r.detected_clients[0].id = secret.to_string();
        let err = export_zip(&r, &Redactor::new(), &target).unwrap_err();
        assert!(matches!(err, DiagError::Unredacted), "{err}");
        assert_eq!(err.code(), "AMS-PLT-030");
        assert!(!err.to_string().contains(secret));
        assert!(!target.exists());
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
    }

    #[test]
    fn secrets_in_other_fields_are_stopped_too() {
        const SECRET: &str = "sk-live-AMSSENTINEL1234567890abcdef";
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("diag.zip");
        let planted: [fn(&mut DiagnosticsReport); 4] = [
            |r| r.product_version = SECRET.to_string(),
            |r| {
                r.counts.insert(SECRET.to_string(), 1);
            },
            |r| r.error_codes[0].code = SECRET.to_string(),
            |r| r.detected_clients[0].version = Some(SECRET.to_string()),
        ];
        for plant in planted {
            let mut r = report();
            plant(&mut r);
            let err = export_zip(&r, &Redactor::new(), &target).unwrap_err();
            assert!(matches!(err, DiagError::Unredacted), "{err}");
            assert!(!target.exists());
        }
    }
    #[test]
    fn free_text_and_paths_are_refused_by_the_allowlist() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("diag.zip");
        for plant in [
            |r: &mut DiagnosticsReport| r.detected_clients[0].id = "C:\\Users\\a\\.codex".into(),
            |r: &mut DiagnosticsReport| r.os_build = "build with spaces".into(),
            |r: &mut DiagnosticsReport| r.error_codes[0].code = "line1\nline2".into(),
            |r: &mut DiagnosticsReport| r.product_version = "x".repeat(65),
        ] {
            let mut r = report();
            plant(&mut r);
            let err = export_zip(&r, &Redactor::new(), &target).unwrap_err();
            assert!(matches!(err, DiagError::InvalidField(_)), "{err}");
            assert!(!target.exists());
        }
    }

    #[test]
    fn an_existing_file_is_replaced_and_a_failed_export_keeps_it() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("diag.zip");
        std::fs::write(&target, b"old").unwrap();
        let mut bad = report();
        bad.product_version = "sk-live-AMSSENTINEL1234567890abcdef".into();
        assert!(export_zip(&bad, &Redactor::new(), &target).is_err());
        assert_eq!(std::fs::read(&target).unwrap(), b"old");
        export_zip(&report(), &Redactor::new(), &target).unwrap();
        assert!(read_stored_zip(&std::fs::read(&target).unwrap()).is_some());
    }

    #[test]
    fn a_missing_folder_is_an_io_error() {
        let dir = tempfile::tempdir().unwrap();
        let err = export_zip(
            &report(),
            &Redactor::new(),
            &dir.path().join("no").join("d.zip"),
        )
        .unwrap_err();
        assert!(matches!(err, DiagError::Io(_)), "{err}");
    }

    #[test]
    fn a_damaged_archive_is_not_read() {
        let zip = build_zip(&[("a.txt", b"hello")]);
        assert!(read_stored_zip(&zip).is_some());
        let mut bad = zip.clone();
        bad[36] ^= 0xFF; // inside the entry data
        assert!(read_stored_zip(&bad).is_none());
        assert!(read_stored_zip(&zip[..10]).is_none());
    }
}
