//! Shared file helpers of the write-side ports (`FileDiscover`, `FileWrite`, `FileSnapshots`):
//! lexical validation of a target path, a link-aware probe that never follows a link, bounded reads
//! through a `cap-std` directory handle, and the mapping of Win32 errors onto the stable port codes
//! (AMS-D35, AMS-D37, AMS-D38).

use std::io::{self, Read};
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};

use ams_core::ops::TargetPath;
use ams_core::txports::PortFailure;
use cap_std::ambient_authority;
use cap_std::fs::Dir;
use sha2::{Digest, Sha256};

use crate::fsx::verbatim;

/// Ceiling per file read (AMS-D37).
pub const MAX_FILE_BYTES: usize = 16 * 1024 * 1024;
/// Hash and copy buffer (AMS-D37).
pub const BLOCK: usize = 1 << 20;

pub(crate) const ERROR_FILE_NOT_FOUND: i32 = 2;
pub(crate) const ERROR_PATH_NOT_FOUND: i32 = 3;
pub(crate) const ERROR_ACCESS_DENIED: i32 = 5;
pub(crate) const ERROR_SHARING_VIOLATION: i32 = 32;
pub(crate) const ERROR_LOCK_VIOLATION: i32 = 33;
pub(crate) const ERROR_ALREADY_EXISTS: i32 = 183;
pub(crate) const ERROR_INVALID_PARAMETER: i32 = 87;
pub(crate) const ERROR_DIRECTORY: i32 = 267;

const FILE_ATTRIBUTE_READONLY: u32 = 0x1;
const FILE_ATTRIBUTE_DIRECTORY: u32 = 0x10;
const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;

/// What a path is, without following a link.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Missing,
    File,
    Dir,
}

/// The facts the ports need about one path.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Probe {
    pub kind: Kind,
    /// The file or a folder above it is a link or reparse point (AMS-D38).
    pub linked: bool,
    pub read_only: bool,
}

pub(crate) fn os_code(e: &io::Error) -> i32 {
    e.raw_os_error().unwrap_or(ERROR_INVALID_PARAMETER)
}

pub(crate) fn is_missing(e: &io::Error) -> bool {
    matches!(
        e.raw_os_error(),
        Some(ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND | ERROR_DIRECTORY)
    ) || e.kind() == io::ErrorKind::NotFound
}

/// Maps an I/O error of a read onto the stable port failure.
pub(crate) fn failure(e: &io::Error) -> PortFailure {
    if is_missing(e) {
        return PortFailure::NotFound;
    }
    match e.raw_os_error() {
        Some(ERROR_ACCESS_DENIED) => PortFailure::Denied,
        Some(ERROR_SHARING_VIOLATION | ERROR_LOCK_VIOLATION) => PortFailure::Locked,
        _ => PortFailure::Io(os_code(e)),
    }
}

/// A path with \ separators only (a verbatim path accepts no /).
pub(crate) fn win(p: &Path) -> PathBuf {
    PathBuf::from(p.to_string_lossy().replace('/', "\\"))
}

fn invalid() -> io::Error {
    io::Error::from_raw_os_error(ERROR_INVALID_PARAMETER)
}

/// Validates the text of a target: absolute (drive or UNC), no `..`, no stream separator, no
/// reserved character, no trailing dot or space. Returns the path with `\` separators and without
/// the verbatim prefix.
pub(crate) fn clean(t: &TargetPath) -> io::Result<PathBuf> {
    let s = t.0.trim();
    let s = if let Some(r) = s.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{r}")
    } else if let Some(r) = s.strip_prefix(r"\\?\") {
        r.to_owned()
    } else {
        s.to_owned()
    };
    let s = s.replace('/', "\\");
    let (prefix, rest) = if let Some(unc) = s.strip_prefix(r"\\") {
        let mut it = unc.splitn(3, '\\');
        let (server, share) = (it.next().unwrap_or(""), it.next().unwrap_or(""));
        if server.is_empty() || share.is_empty() {
            return Err(invalid());
        }
        (
            format!(r"\\{server}\{share}"),
            it.next().unwrap_or("").to_owned(),
        )
    } else {
        let b = s.as_bytes();
        if b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && b[2] == b'\\' {
            (
                format!("{}:", (b[0] as char).to_ascii_uppercase()),
                s[3..].to_owned(),
            )
        } else {
            return Err(invalid());
        }
    };
    let mut out = prefix;
    let mut any = false;
    for seg in rest.split('\\') {
        if seg.is_empty() || seg == "." {
            continue;
        }
        let bad = seg == ".."
            || seg.ends_with('.')
            || seg.ends_with(' ')
            || seg
                .chars()
                .any(|c| (c as u32) < 32 || "<>\":|?*".contains(c));
        if bad {
            return Err(invalid());
        }
        out.push('\\');
        out.push_str(seg);
        any = true;
    }
    if !any {
        return Err(invalid());
    }
    Ok(PathBuf::from(out))
}

/// Inspects `p` one component at a time with `symlink_metadata`, so a link on the way is reported
/// and never followed.
pub(crate) fn probe(p: &Path) -> io::Result<Probe> {
    let mut chain: Vec<&Path> = p.ancestors().filter(|a| a.file_name().is_some()).collect();
    chain.reverse();
    let mut linked = false;
    let last = chain.len().saturating_sub(1);
    for (i, a) in chain.iter().enumerate() {
        let md = match std::fs::symlink_metadata(verbatim(a)) {
            Ok(m) => m,
            Err(e) if is_missing(&e) => {
                return Ok(Probe {
                    kind: Kind::Missing,
                    linked,
                    read_only: false,
                });
            }
            Err(e) => return Err(e),
        };
        let attrs = md.file_attributes();
        if attrs & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            linked = true;
        }
        if i == last {
            let kind = if linked && attrs & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
                // a link to a folder or file: classify by what it points at, display only
                match std::fs::metadata(verbatim(a)) {
                    Ok(m) if m.is_dir() => Kind::Dir,
                    Ok(_) => Kind::File,
                    Err(_) => Kind::Missing,
                }
            } else if attrs & FILE_ATTRIBUTE_DIRECTORY != 0 {
                Kind::Dir
            } else {
                Kind::File
            };
            return Ok(Probe {
                kind,
                linked,
                read_only: attrs & FILE_ATTRIBUTE_READONLY != 0,
            });
        }
        if attrs & FILE_ATTRIBUTE_DIRECTORY == 0 && attrs & FILE_ATTRIBUTE_REPARSE_POINT == 0 {
            // a file used as a folder
            return Ok(Probe {
                kind: Kind::Missing,
                linked,
                read_only: false,
            });
        }
    }
    Ok(Probe {
        kind: Kind::Dir,
        linked,
        read_only: false,
    })
}

/// The parent directory of `p` as a capability handle, and the file name inside it.
pub(crate) fn open_parent(p: &Path) -> io::Result<(Dir, std::ffi::OsString)> {
    let parent = p.parent().ok_or_else(invalid)?;
    let name = p.file_name().ok_or_else(invalid)?.to_owned();
    let dir = Dir::open_ambient_dir(verbatim(parent), ambient_authority())?;
    Ok((dir, name))
}

/// Opens a file for reading. A plain file goes through the capability handle of its folder (no
/// link followed); a linked file is opened by an explicit read-only follow, for display (AMS-D38).
pub(crate) fn open_read(p: &Path, linked: bool) -> io::Result<std::fs::File> {
    if linked {
        std::fs::File::open(verbatim(p))
    } else {
        let (dir, name) = open_parent(p)?;
        Ok(dir.open(name)?.into_std())
    }
}

/// Reads at most `max` bytes; `Err(TooLarge)` through the `Ok(None)` of the caller's check is not
/// used: the size is checked before the read and again while reading.
pub(crate) enum Bounded {
    Bytes(Vec<u8>),
    TooLarge,
}

pub(crate) fn read_bounded(f: std::fs::File, max: usize) -> io::Result<Bounded> {
    let len = f.metadata()?.len();
    if len > max as u64 {
        return Ok(Bounded::TooLarge);
    }
    let mut v = Vec::with_capacity(usize::try_from(len).unwrap_or(0));
    f.take(max as u64 + 1).read_to_end(&mut v)?;
    if v.len() > max {
        return Ok(Bounded::TooLarge);
    }
    Ok(Bounded::Bytes(v))
}

/// Size and SHA-256 of an open file, read in 1 MiB blocks.
pub(crate) fn hash_reader(mut f: impl Read) -> io::Result<(u64, [u8; 32])> {
    let mut h = Sha256::new();
    let mut buf = vec![0u8; BLOCK];
    let mut total = 0u64;
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
        total += n as u64;
    }
    Ok((total, h.finalize().into()))
}
