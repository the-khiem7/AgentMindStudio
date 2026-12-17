//! Lists the skill folders of a root for the Installed tab, and keeps the install records and the
//! telemetry choice in a small JSON file the application owns.

use std::collections::BTreeMap;
use std::os::windows::fs::MetadataExt;
use std::path::PathBuf;
use std::sync::Mutex;

use ams_core::ops::TargetPath;
use ams_core::skills::command::SourceKind;
use ams_core::skills::failure::SkillsFailure;
use ams_core::skills::port::{InstallRecord, SkillFolders, SkillsState, Telemetry};

use crate::fsx::verbatim;

const REPARSE: u32 = 0x400;

/// `SkillFolders` over the real file system: folder names directly below the root, each with its link flag.
#[derive(Debug, Default)]
pub struct DiskFolders;

impl SkillFolders for DiskFolders {
    fn list(&self, root: &TargetPath) -> Result<Vec<(String, bool)>, SkillsFailure> {
        let p = PathBuf::from(&root.0);
        let rd = match std::fs::read_dir(verbatim(&p)) {
            Ok(r) => r,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(_) => return Err(SkillsFailure::StagingFailed),
        };
        let mut v: Vec<(String, bool)> = rd
            .flatten()
            .filter_map(|e| {
                let m = std::fs::symlink_metadata(e.path()).ok()?;
                let link = m.file_attributes() & REPARSE != 0;
                (m.is_dir() || link).then(|| (e.file_name().to_string_lossy().into_owned(), link))
            })
            .filter(|(n, _)| !n.starts_with('.'))
            .collect();
        v.sort();
        Ok(v)
    }
}

#[derive(Default, serde::Serialize, serde::Deserialize)]
struct Doc {
    telemetry: Option<String>,
    records: BTreeMap<String, Rec>,
}

#[derive(serde::Serialize, serde::Deserialize)]
struct Rec {
    kind: String,
    source: String,
    files: BTreeMap<String, String>,
}

/// `SkillsState` in a JSON file. A missing or unreadable file is an empty state; a write goes to a temporary
/// file in the same folder and is renamed over the old one.
#[derive(Debug)]
pub struct JsonState {
    path: PathBuf,
    lock: Mutex<()>,
}

impl JsonState {
    pub fn new(path: PathBuf) -> Self {
        Self {
            path,
            lock: Mutex::new(()),
        }
    }

    fn load(&self) -> Doc {
        std::fs::read_to_string(&self.path)
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default()
    }

    fn save(&self, d: &Doc) {
        let Ok(text) = serde_json::to_string_pretty(d) else {
            return;
        };
        if let Some(parent) = self.path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let tmp = self.path.with_extension("json.tmp");
        if std::fs::write(&tmp, text).is_ok() {
            let _ = std::fs::rename(&tmp, &self.path);
        }
    }

    fn guard(&self) -> std::sync::MutexGuard<'_, ()> {
        self.lock
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

impl SkillsState for JsonState {
    fn record(&self, key: &str) -> Option<InstallRecord> {
        let _g = self.guard();
        let d = self.load();
        let r = d.records.get(key)?;
        Some(InstallRecord {
            kind: SourceKind::from_label(&r.kind)?,
            source: r.source.clone(),
            files: r.files.clone(),
        })
    }
    fn put_record(&self, key: &str, record: InstallRecord) {
        let _g = self.guard();
        let mut d = self.load();
        d.records.insert(
            key.to_owned(),
            Rec {
                kind: record.kind.label().to_owned(),
                source: record.source,
                files: record.files,
            },
        );
        self.save(&d);
    }
    fn drop_record(&self, key: &str) {
        let _g = self.guard();
        let mut d = self.load();
        if d.records.remove(key).is_some() {
            self.save(&d);
        }
    }
    fn telemetry(&self) -> Option<Telemetry> {
        let _g = self.guard();
        match self.load().telemetry.as_deref() {
            Some("on") => Some(Telemetry::On),
            Some("off") => Some(Telemetry::Off),
            _ => None,
        }
    }
    fn set_telemetry(&self, t: Telemetry) {
        let _g = self.guard();
        let mut d = self.load();
        d.telemetry = Some(
            match t {
                Telemetry::On => "on",
                Telemetry::Off => "off",
            }
            .to_owned(),
        );
        self.save(&d);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sandbox::Sandbox;

    #[test]
    fn the_state_file_keeps_records_and_the_telemetry_choice() {
        let sb = Sandbox::new("skillstate");
        let s = JsonState::new(sb.p("data/skills.json"));
        assert!(s.telemetry().is_none() && s.record("1/a").is_none());
        s.set_telemetry(Telemetry::Off);
        s.put_record(
            "1/a",
            InstallRecord {
                kind: SourceKind::Git,
                source: "http://127.0.0.1:1/r.git".into(),
                files: [("SKILL.md".to_owned(), "ab".to_owned())].into(),
            },
        );
        let again = JsonState::new(sb.p("data/skills.json"));
        assert_eq!(again.telemetry(), Some(Telemetry::Off));
        assert_eq!(again.record("1/a").unwrap().kind, SourceKind::Git);
        again.drop_record("1/a");
        assert!(again.record("1/a").is_none());
        assert!(
            !std::fs::read_to_string(sb.p("data/skills.json"))
                .unwrap()
                .contains("1/a")
        );
    }

    #[test]
    fn the_folder_list_names_folders_and_marks_links() {
        let sb = Sandbox::new("skilllist");
        std::fs::create_dir_all(sb.p("root/alpha")).unwrap();
        std::fs::create_dir_all(sb.p("root/.hidden")).unwrap();
        std::fs::create_dir_all(sb.p("elsewhere")).unwrap();
        std::fs::write(sb.p("root/file.txt"), b"x").unwrap();
        crate::fsx::create_junction(&sb.p("root/linked"), &sb.p("elsewhere")).unwrap();
        let l = DiskFolders
            .list(&TargetPath(sb.p("root").display().to_string()))
            .unwrap();
        assert_eq!(
            l,
            vec![("alpha".to_owned(), false), ("linked".to_owned(), true)]
        );
        assert!(
            DiskFolders
                .list(&TargetPath(sb.p("nope").display().to_string()))
                .unwrap()
                .is_empty()
        );
    }
}
