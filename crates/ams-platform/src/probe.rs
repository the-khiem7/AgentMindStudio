//! Metadata-only host probe for client detection (AMS-Q18) and the long-path resolver of rule T9.
//! Every method reads metadata or a small file; none starts a process. `find_executable` only
//! looks names up on `PATH` and never runs what it finds; `file_version` reads the version
//! resource of an executable file.

use std::ffi::{OsStr, OsString, c_void};
use std::io::Read;
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};

use ams_registry::detect::MetadataProbe;
use windows::Win32::Storage::FileSystem::{
    GetFileVersionInfoSizeW, GetFileVersionInfoW, GetLongPathNameW, VS_FIXEDFILEINFO,
    VerQueryValueW,
};
use windows::core::PCWSTR;

/// Names tried in order for an executable when `PATHEXT` is not set.
const DEFAULT_PATHEXT: &str = ".COM;.EXE;.BAT;.CMD";

/// The real probe. `path` is the value of `PATH` the lookup uses; the process value by default.
#[derive(Debug, Clone)]
pub struct RealProbe {
    path: OsString,
    pathext: String,
}

impl RealProbe {
    /// Uses `PATH` and `PATHEXT` of this process.
    pub fn from_process_env() -> Self {
        Self {
            path: std::env::var_os("PATH").unwrap_or_default(),
            pathext: std::env::var("PATHEXT").unwrap_or_else(|_| DEFAULT_PATHEXT.to_owned()),
        }
    }

    /// Uses the given `PATH` value (tests build a sandbox folder and put only it on the path).
    pub fn with_path(path: impl Into<OsString>) -> Self {
        Self {
            path: path.into(),
            pathext: DEFAULT_PATHEXT.to_owned(),
        }
    }
}

fn wide(p: &OsStr) -> Vec<u16> {
    p.encode_wide().chain(std::iter::once(0)).collect()
}

impl MetadataProbe for RealProbe {
    fn exists(&self, abs: &str) -> bool {
        std::fs::symlink_metadata(abs).is_ok()
    }

    fn read_text(&self, abs: &str, max: usize) -> Option<String> {
        let f = std::fs::File::open(abs).ok()?;
        let md = f.metadata().ok()?;
        if !md.is_file() || md.len() > max as u64 {
            return None;
        }
        let mut bytes = Vec::with_capacity(md.len() as usize);
        f.take(max as u64 + 1).read_to_end(&mut bytes).ok()?;
        if bytes.len() > max {
            return None;
        }
        String::from_utf8(bytes).ok()
    }

    fn list_dir(&self, abs: &str) -> Vec<String> {
        let mut v: Vec<String> = std::fs::read_dir(abs)
            .map(|rd| {
                rd.filter_map(Result::ok)
                    .map(|e| e.file_name().to_string_lossy().into_owned())
                    .collect()
            })
            .unwrap_or_default();
        v.sort();
        v
    }

    fn find_executable(&self, name: &str) -> Option<String> {
        let has_ext = Path::new(name).extension().is_some();
        let exts: Vec<&str> = if has_ext {
            vec![""]
        } else {
            self.pathext.split(';').filter(|e| !e.is_empty()).collect()
        };
        for dir in std::env::split_paths(&self.path) {
            if dir.as_os_str().is_empty() {
                continue;
            }
            for ext in &exts {
                let cand: PathBuf = dir.join(format!("{name}{ext}"));
                if std::fs::metadata(&cand).is_ok_and(|m| m.is_file()) {
                    return Some(cand.to_string_lossy().into_owned());
                }
            }
        }
        None
    }

    fn file_version(&self, abs: &str) -> Option<String> {
        file_version_of(Path::new(abs))
    }
}

/// The file-version resource (`major.minor.build`, plus `.revision` when it is not zero) of an
/// executable, or `None` when the file has none (a script, for example).
pub fn file_version_of(path: &Path) -> Option<String> {
    let w = wide(path.as_os_str());
    // SAFETY: `w` is NUL-terminated; the size call takes no output buffer.
    let size = unsafe { GetFileVersionInfoSizeW(PCWSTR(w.as_ptr()), None) };
    if size == 0 || size > 4 * 1024 * 1024 {
        return None;
    }
    let mut data = vec![0u8; size as usize];
    // SAFETY: `data` is writable for `size` bytes.
    unsafe { GetFileVersionInfoW(PCWSTR(w.as_ptr()), None, size, data.as_mut_ptr().cast()) }
        .ok()?;
    let root = wide(OsStr::new("\\"));
    let mut block: *mut c_void = std::ptr::null_mut();
    let mut len = 0u32;
    // SAFETY: `data` holds a version block; on success `block` points into it for `len` bytes.
    let found = unsafe {
        VerQueryValueW(
            data.as_ptr().cast(),
            PCWSTR(root.as_ptr()),
            &mut block,
            &mut len,
        )
    };
    if !found.as_bool()
        || block.is_null()
        || (len as usize) < std::mem::size_of::<VS_FIXEDFILEINFO>()
    {
        return None;
    }
    // SAFETY: the block holds a `VS_FIXEDFILEINFO` of at least that size; the read is unaligned-safe.
    let info = unsafe { std::ptr::read_unaligned(block.cast::<VS_FIXEDFILEINFO>()) };
    if info.dwSignature != 0xFEEF_04BD {
        return None;
    }
    let (a, b) = (info.dwFileVersionMS >> 16, info.dwFileVersionMS & 0xFFFF);
    let (c, d) = (info.dwFileVersionLS >> 16, info.dwFileVersionLS & 0xFFFF);
    if a == 0 && b == 0 && c == 0 && d == 0 {
        return None;
    }
    Some(if d == 0 {
        format!("{a}.{b}.{c}")
    } else {
        format!("{a}.{b}.{c}.{d}")
    })
}

/// Expands every 8.3 short-name segment of an existing path (`GetLongPathNameW`). A link is not
/// resolved. `None` when the path does not exist or the answer is not valid text.
pub fn long_path(path: &str) -> Option<String> {
    let w = wide(OsStr::new(path));
    // SAFETY: `w` is NUL-terminated; the first call only asks for the needed length.
    let need = unsafe { GetLongPathNameW(PCWSTR(w.as_ptr()), None) };
    if need == 0 {
        return None;
    }
    let mut buf = vec![0u16; need as usize + 1];
    // SAFETY: `buf` is writable for its whole length.
    let got = unsafe { GetLongPathNameW(PCWSTR(w.as_ptr()), Some(&mut buf)) };
    if got == 0 || got as usize >= buf.len() {
        return None;
    }
    String::from_utf16(&buf[..got as usize]).ok()
}

/// The long form of a path whose later segments may not exist yet: the longest existing prefix is
/// expanded and the rest is appended as written.
pub fn long_path_prefix(path: &str) -> Option<String> {
    let mut rest: Vec<&str> = Vec::new();
    let mut head = path;
    loop {
        if let Some(l) = long_path(head) {
            let mut out = l;
            for seg in rest.iter().rev() {
                out.push('\\');
                out.push_str(seg);
            }
            return Some(out);
        }
        let (h, t) = head.rsplit_once('\\')?;
        rest.push(t);
        head = h;
    }
}
