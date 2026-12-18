//! The real `SetupFilePort` (AMS-D134, AMS-D135): the file of one setup of MCP servers at a path the
//! user picked. The read is bounded to `MAX_BYTES + 1` bytes and follows no reparse point, on the file
//! or on any folder above it. The write validates the output path, refuses an existing file unless the
//! overwrite was confirmed, and goes through a same-folder temporary file, a flush and a replace, so a
//! failure leaves no partial file and the old file intact. Nothing is read or written beside the file.
//! No error carries a path.

use std::io::{Read, Write};
use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use ams_core::ops::TargetPath;
use ams_core::ports::TEMP_PREFIX;
use ams_core::setup::{MAX_BYTES, SetupError, SetupFilePort, SetupRead};

use crate::fsx::{PathRejection, validate_component, verbatim};
use crate::replace::{move_file_ex_noclobber, replace_file_w};
use crate::txfs::{Kind, clean, probe};

const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
const ERROR_FILE_EXISTS: i32 = 80;
const ERROR_ALREADY_EXISTS: i32 = 183;

/// The extension of every setup file.
pub const EXTENSION: &str = ".amssetup.json";

/// A point of the write where a test can inject a failure or an outside edit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SetupWritePoint {
    TempCreated,
    TempWritten,
    BeforeReplace,
}

/// Test seam: `Some(os error)` fails the write at that point.
pub type SetupWriteHook = dyn Fn(SetupWritePoint) -> Option<i32> + Send + Sync;

/// The real port. `forbidden` lists the folders an output must stay out of: the client folders and the
/// AMS data folder.
pub struct RealSetupFile {
    forbidden: Vec<PathBuf>,
    seq: AtomicU64,
    hook: Option<Arc<SetupWriteHook>>,
}

impl std::fmt::Debug for RealSetupFile {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RealSetupFile")
            .field("forbidden", &self.forbidden.len())
            .field("hook", &self.hook.is_some())
            .finish_non_exhaustive()
    }
}

struct TempGuard {
    path: PathBuf,
    armed: bool,
}

impl Drop for TempGuard {
    fn drop(&mut self) {
        if self.armed {
            let _ = std::fs::remove_file(verbatim(&self.path));
        }
    }
}

fn lower(p: &Path) -> String {
    p.to_string_lossy().to_lowercase()
}

/// True when `path` is `root` or lies under it (case-insensitive, whole components).
fn under(path: &Path, root: &Path) -> bool {
    let (p, r) = (lower(path), lower(root));
    let r = r.trim_end_matches('\\');
    !r.is_empty() && (p == r || p.starts_with(&format!("{r}\\")))
}

/// Validates an output path and returns it in its plain form: absolute, `\` separators, no `..`, no
/// stream separator, no reserved character, no reserved name in any component, ending in
/// `.amssetup.json` with a non-empty name before it, and outside every forbidden folder.
pub fn validate_output(path: &str, forbidden: &[PathBuf]) -> Result<PathBuf, SetupError> {
    if path.trim().is_empty() {
        return Err(SetupError::OutputPathRefused);
    }
    let clean_path =
        clean(&TargetPath(path.to_owned())).map_err(|_| SetupError::OutputPathRefused)?;
    let name = clean_path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .ok_or(SetupError::OutputPathRefused)?;
    let lname = name.to_lowercase();
    if lname.len() <= EXTENSION.len() || !lname.ends_with(EXTENSION) {
        return Err(SetupError::OutputPathRefused);
    }
    // the file name gets the full component rule; a folder on the way gets it without the 8.3 shape,
    // because a user folder such as `SAMPLE~1` is a normal path
    let comps: Vec<&std::ffi::OsStr> = clean_path
        .components()
        .filter_map(|c| match c {
            std::path::Component::Normal(n) => Some(n),
            _ => None,
        })
        .collect();
    let last = comps.len().saturating_sub(1);
    for (i, c) in comps.iter().enumerate() {
        match validate_component(c) {
            Ok(()) => {}
            Err(PathRejection::ShortNameAlias) if i != last => {}
            Err(_) => return Err(SetupError::OutputPathRefused),
        }
    }
    for root in forbidden {
        let r = clean(&TargetPath(root.to_string_lossy().into_owned()))
            .unwrap_or_else(|_| root.clone());
        if under(&clean_path, &r) {
            return Err(SetupError::OutputPathRefused);
        }
    }
    Ok(clean_path)
}

impl RealSetupFile {
    pub fn new(forbidden: Vec<PathBuf>) -> Self {
        Self {
            forbidden,
            seq: AtomicU64::new(0),
            hook: None,
        }
    }

    /// Installs the test seam.
    #[must_use]
    pub fn with_hook(
        mut self,
        hook: impl Fn(SetupWritePoint) -> Option<i32> + Send + Sync + 'static,
    ) -> Self {
        self.hook = Some(Arc::new(hook));
        self
    }

    fn at(&self, point: SetupWritePoint) -> Result<(), SetupError> {
        match self.hook.as_ref().and_then(|h| h(point)) {
            Some(_) => Err(SetupError::WriteFailed),
            None => Ok(()),
        }
    }
}

impl SetupFilePort for RealSetupFile {
    fn read_bounded(&self, path: &str) -> Result<SetupRead, SetupError> {
        let p = clean(&TargetPath(path.to_owned())).map_err(|_| SetupError::ReadFailed)?;
        let probed = probe(&p).map_err(|_| SetupError::ReadFailed)?;
        if probed.kind != Kind::File || probed.linked {
            return Err(SetupError::ReadFailed);
        }
        // open the object itself, so a link swapped in after the probe is seen on the handle
        let f = std::fs::OpenOptions::new()
            .read(true)
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
            .open(verbatim(&p))
            .map_err(|_| SetupError::ReadFailed)?;
        let md = f.metadata().map_err(|_| SetupError::ReadFailed)?;
        if !md.is_file() || md.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return Err(SetupError::ReadFailed);
        }
        let mut bytes = Vec::new();
        f.take(MAX_BYTES as u64 + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| SetupError::ReadFailed)?;
        Ok(SetupRead { bytes })
    }

    fn write_atomic(&self, path: &str, bytes: &[u8], overwrite: bool) -> Result<(), SetupError> {
        let target = validate_output(path, &self.forbidden)?;
        let probed = probe(&target).map_err(|_| SetupError::WriteFailed)?;
        match probed.kind {
            Kind::Dir => return Err(SetupError::OutputPathRefused),
            Kind::File => {
                // a link is never written through or replaced
                if probed.linked {
                    return Err(SetupError::OutputPathRefused);
                }
                if !overwrite {
                    return Err(SetupError::OutputExists);
                }
            }
            Kind::Missing => {
                if probed.linked {
                    return Err(SetupError::OutputPathRefused);
                }
            }
        }
        let exists = probed.kind == Kind::File;
        let parent = target.parent().ok_or(SetupError::OutputPathRefused)?;
        match std::fs::metadata(verbatim(parent)) {
            Ok(m) if m.is_dir() => {}
            _ => return Err(SetupError::WriteFailed),
        }
        let name = format!(
            "{TEMP_PREFIX}setup-{}-{}",
            std::process::id(),
            self.seq.fetch_add(1, Ordering::SeqCst)
        );
        let tmp = target.with_file_name(name);
        let mut guard = TempGuard {
            path: tmp.clone(),
            armed: false,
        };
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(verbatim(&tmp))
            .map_err(|_| SetupError::WriteFailed)?;
        guard.armed = true;
        self.at(SetupWritePoint::TempCreated)?;
        f.write_all(bytes).map_err(|_| SetupError::WriteFailed)?;
        self.at(SetupWritePoint::TempWritten)?;
        f.sync_all().map_err(|_| SetupError::WriteFailed)?;
        drop(f);
        self.at(SetupWritePoint::BeforeReplace)?;
        if exists {
            replace_file_w(&verbatim(&target), &verbatim(&tmp))
                .map_err(|_| SetupError::WriteFailed)?;
        } else {
            move_file_ex_noclobber(&verbatim(&tmp), &verbatim(&target)).map_err(|e| {
                match e.raw_os_error() {
                    Some(ERROR_FILE_EXISTS | ERROR_ALREADY_EXISTS) => SetupError::OutputExists,
                    _ => SetupError::WriteFailed,
                }
            })?;
        }
        guard.armed = false;
        Ok(())
    }
}
