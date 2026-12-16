//! Client detection (AMS-Q18): is a surface installed, is its user data present, which version.
//! The facts come from the adapter descriptors (`SurfaceDetect`) and are checked through an
//! injected, metadata-only `MetadataProbe`. The probe trait has no method that starts a process,
//! so read-only mode cannot launch a client through this module; a version command stays a
//! separate, visible user action outside this crate. Pure: the platform implements the probe.
use crate::Registry;
use ams_adapter_api::model::{AdapterId, InstallProbe, SurfaceId};
use ams_adapter_api::tokens::{EnvSnapshot, resolve};

/// Metadata-only questions about the host. Every method is a read; none starts a process.
pub trait MetadataProbe {
    /// A file or folder exists at the absolute path.
    fn exists(&self, abs: &str) -> bool;
    /// A small text file, or `None` when missing, unreadable or longer than `max` bytes.
    fn read_text(&self, abs: &str, max: usize) -> Option<String>;
    /// Names directly below a folder (empty when missing).
    fn list_dir(&self, abs: &str) -> Vec<String>;
    /// Absolute path of an executable found on `PATH` (lookup only, never run).
    fn find_executable(&self, name: &str) -> Option<String>;
    /// File-version resource of an executable file.
    fn file_version(&self, abs: &str) -> Option<String>;
}

/// Three-valued presence: a surface without install probes is `Unknown`, never `Absent`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Presence {
    Present,
    Absent,
    Unknown,
}

/// Where a version string came from, shown next to it so conflicts are visible.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VersionEvidence {
    FileResource,
    PackageManifest,
    ExtensionFolderName,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Version {
    pub text: String,
    pub evidence: VersionEvidence,
}

/// Status shown to the user (the final list is AMS-Q45).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClientStatus {
    /// Installed and user data present.
    Ready,
    /// Installed, no user data yet.
    DetectedNotConfigured,
    /// User data present, the install was not located (for example the Kiro IDE binary).
    UserDataOnly,
    /// Nothing found: not an error (TST-38).
    NotDetected,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Detection {
    pub adapter: AdapterId,
    pub surface: SurfaceId,
    pub installed: Presence,
    pub install_path: Option<String>,
    pub version: Option<Version>,
    pub user_data: Presence,
    /// Resolved user-data paths that exist.
    pub user_data_paths: Vec<String>,
    pub status: ClientStatus,
}

/// Limit of a `package.json` read.
const MANIFEST_MAX: usize = 64 * 1024;

/// Leading dotted-number part of an extension folder suffix (`7.8.40-win32-x64` gives `7.8.40`).
fn version_prefix(s: &str) -> &str {
    let end = s
        .find(|c: char| !(c.is_ascii_digit() || c == '.'))
        .unwrap_or(s.len());
    s[..end].trim_end_matches('.')
}

fn version_key(v: &str) -> Vec<u64> {
    v.split('.').map(|p| p.parse().unwrap_or(0)).collect()
}

/// Detects every surface of every registered adapter. Order follows the registry.
pub fn detect<P: MetadataProbe + ?Sized>(
    registry: &Registry,
    env: &EnvSnapshot,
    probe: &P,
) -> Vec<Detection> {
    let mut out = Vec::new();
    for e in registry.entries() {
        for d in &e.descriptor.detect {
            let path = |t: &str| resolve(t, env, &e.tokens).ok().map(|r| r.path);
            let user_data_paths: Vec<String> = d
                .user_data
                .iter()
                .filter_map(|t| path(t))
                .filter(|p| probe.exists(p))
                .collect();
            let user_data = if d.user_data.is_empty() {
                Presence::Unknown
            } else if user_data_paths.is_empty() {
                Presence::Absent
            } else {
                Presence::Present
            };
            let (installed, install_path, version) = install_of(&d.install, &path, probe);
            let status = match (installed, user_data) {
                (Presence::Present, Presence::Present) => ClientStatus::Ready,
                (Presence::Present, _) => ClientStatus::DetectedNotConfigured,
                (_, Presence::Present) => ClientStatus::UserDataOnly,
                _ => ClientStatus::NotDetected,
            };
            out.push(Detection {
                adapter: e.descriptor.id.clone(),
                surface: d.surface.clone(),
                installed,
                install_path,
                version,
                user_data,
                user_data_paths,
                status,
            });
        }
    }
    out
}

type InstallResult = (Presence, Option<String>, Option<Version>);

fn install_of<P: MetadataProbe + ?Sized>(
    probes: &[InstallProbe],
    path: &dyn Fn(&str) -> Option<String>,
    probe: &P,
) -> InstallResult {
    if probes.is_empty() {
        return (Presence::Unknown, None, None);
    }
    for p in probes {
        match p {
            InstallProbe::ExecutableOnPath { name } => {
                if let Some(exe) = probe.find_executable(name) {
                    let version = probe.file_version(&exe).map(|text| Version {
                        text,
                        evidence: VersionEvidence::FileResource,
                    });
                    return (Presence::Present, Some(exe), version);
                }
            }
            InstallProbe::PackageManifest { template } => {
                let Some(p) = path(template) else { continue };
                if probe.exists(&p) {
                    let version = probe
                        .read_text(&p, MANIFEST_MAX)
                        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
                        .and_then(|v| v.get("version")?.as_str().map(str::to_owned))
                        .map(|text| Version {
                            text,
                            evidence: VersionEvidence::PackageManifest,
                        });
                    return (Presence::Present, Some(p), version);
                }
            }
            InstallProbe::ExtensionFolder { parent, prefix } => {
                let Some(dir) = path(parent) else { continue };
                let prefix = prefix.to_ascii_lowercase();
                let best = probe
                    .list_dir(&dir)
                    .into_iter()
                    .filter_map(|n| {
                        let rest = n.to_ascii_lowercase().strip_prefix(&prefix)?.to_owned();
                        let v = version_prefix(&rest).to_owned();
                        (!v.is_empty()).then_some((n, v))
                    })
                    .max_by_key(|(_, v)| version_key(v));
                if let Some((name, v)) = best {
                    return (
                        Presence::Present,
                        Some(format!("{dir}\\{name}")),
                        Some(Version {
                            text: v,
                            evidence: VersionEvidence::ExtensionFolderName,
                        }),
                    );
                }
            }
            InstallProbe::Folder { template } => {
                if let Some(p) = path(template)
                    && probe.exists(&p)
                {
                    return (Presence::Present, Some(p), None);
                }
            }
        }
    }
    (Presence::Absent, None, None)
}

/// In-memory probe for tests and for callers that already hold a snapshot of the host.
#[derive(Clone, Debug, Default)]
pub struct FakeProbe {
    pub files: std::collections::BTreeMap<String, String>,
    pub dirs: std::collections::BTreeMap<String, Vec<String>>,
    pub executables: std::collections::BTreeMap<String, String>,
    pub file_versions: std::collections::BTreeMap<String, String>,
}

impl MetadataProbe for FakeProbe {
    fn exists(&self, abs: &str) -> bool {
        self.files.contains_key(abs)
            || self.dirs.contains_key(abs)
            || self.executables.values().any(|v| v == abs)
    }
    fn read_text(&self, abs: &str, max: usize) -> Option<String> {
        self.files.get(abs).filter(|t| t.len() <= max).cloned()
    }
    fn list_dir(&self, abs: &str) -> Vec<String> {
        self.dirs.get(abs).cloned().unwrap_or_default()
    }
    fn find_executable(&self, name: &str) -> Option<String> {
        self.executables.get(name).cloned()
    }
    fn file_version(&self, abs: &str) -> Option<String> {
        self.file_versions.get(abs).cloned()
    }
}
