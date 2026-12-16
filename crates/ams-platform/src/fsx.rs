//! Windows file helpers: verbatim paths, reparse-point inspection, junction creation and the component validator (AMS-D35).
#![allow(clippy::missing_safety_doc)]

use std::ffi::{OsStr, OsString};
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};

use windows::Win32::Foundation::{CloseHandle, GENERIC_READ, GENERIC_WRITE, HANDLE};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_BACKUP_SEMANTICS,
    FILE_FLAG_OPEN_REPARSE_POINT, FILE_NAME_NORMALIZED, FILE_SHARE_DELETE, FILE_SHARE_READ,
    FILE_SHARE_WRITE, GetFileAttributesW, GetFinalPathNameByHandleW, GetVolumeInformationW,
    OPEN_EXISTING,
};
use windows::Win32::System::IO::DeviceIoControl;
use windows::Win32::System::Ioctl::{FSCTL_GET_REPARSE_POINT, FSCTL_SET_REPARSE_POINT};
use windows::core::PCWSTR;

pub const TAG_SYMLINK: u32 = 0xA000_000C;
pub const TAG_MOUNT_POINT: u32 = 0xA000_0003;
pub const NAME_SURROGATE_BIT: u32 = 0x2000_0000;

pub fn wide(p: &Path) -> Vec<u16> {
    p.as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

/// Adds the `\\?\` prefix to an absolute path (verbatim form).
pub fn verbatim(p: &Path) -> PathBuf {
    let s = p.as_os_str().to_string_lossy();
    if s.starts_with(r"\\?\") {
        p.to_path_buf()
    } else if let Some(rest) = s.strip_prefix(r"\\") {
        PathBuf::from(format!(r"\\?\UNC\{rest}"))
    } else {
        PathBuf::from(format!(r"\\?\{s}"))
    }
}

/// Opens a handle to the object itself (no reparse processing).
pub fn open_raw(p: &Path, write: bool) -> windows::core::Result<HANDLE> {
    let w = wide(p);
    unsafe {
        CreateFileW(
            PCWSTR(w.as_ptr()),
            if write {
                GENERIC_READ.0 | GENERIC_WRITE.0
            } else {
                GENERIC_READ.0
            },
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            None,
            OPEN_EXISTING,
            FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_BACKUP_SEMANTICS,
            None,
        )
    }
}

/// Returns (attributes, reparse tag if the reparse bit is set).
pub fn reparse_info(p: &Path) -> std::io::Result<(u32, Option<u32>)> {
    let w = wide(p);
    let attrs = unsafe { GetFileAttributesW(PCWSTR(w.as_ptr())) };
    if attrs == u32::MAX {
        return Err(std::io::Error::last_os_error());
    }
    if attrs & FILE_ATTRIBUTE_REPARSE_POINT.0 == 0 {
        return Ok((attrs, None));
    }
    let h =
        open_raw(p, false).map_err(|e| std::io::Error::from_raw_os_error(e.code().0 & 0xFFFF))?;
    let mut buf = vec![0u8; 16 * 1024];
    let mut ret = 0u32;
    let r = unsafe {
        DeviceIoControl(
            h,
            FSCTL_GET_REPARSE_POINT,
            None,
            0,
            Some(buf.as_mut_ptr().cast()),
            buf.len() as u32,
            Some(&mut ret),
            None,
        )
    };
    unsafe {
        let _ = CloseHandle(h);
    }
    r.map_err(|e| std::io::Error::from_raw_os_error(e.code().0 & 0xFFFF))?;
    let tag = u32::from_le_bytes([buf[0], buf[1], buf[2], buf[3]]);
    Ok((attrs, Some(tag)))
}

/// AMS rule under test: reparse bit set and tag not in {symlink, mount point} is "unknown".
pub fn is_unknown_reparse(tag: Option<u32>) -> bool {
    matches!(tag, Some(t) if t != TAG_SYMLINK && t != TAG_MOUNT_POINT)
}

/// Creates a junction `link` -> `target` without elevation (directory + FSCTL_SET_REPARSE_POINT).
pub fn create_junction(link: &Path, target: &Path) -> std::io::Result<()> {
    std::fs::create_dir(link)?;
    let r = (|| -> std::io::Result<()> {
        let nt = format!(r"\??\{}", target.display());
        let sub: Vec<u16> = OsStr::new(&nt).encode_wide().collect();
        let print: Vec<u16> = target.as_os_str().encode_wide().collect();
        let path_bytes = (sub.len() + 1 + print.len() + 1) * 2;
        let data_len = 8 + path_bytes; // 4 u16 offsets/lengths + path buffer
        let mut buf: Vec<u8> = Vec::new();
        buf.extend_from_slice(&TAG_MOUNT_POINT.to_le_bytes());
        buf.extend_from_slice(&(data_len as u16).to_le_bytes());
        buf.extend_from_slice(&0u16.to_le_bytes());
        buf.extend_from_slice(&0u16.to_le_bytes()); // subst offset
        buf.extend_from_slice(&((sub.len() * 2) as u16).to_le_bytes());
        buf.extend_from_slice(&(((sub.len() + 1) * 2) as u16).to_le_bytes()); // print offset
        buf.extend_from_slice(&((print.len() * 2) as u16).to_le_bytes());
        for c in sub
            .iter()
            .chain(std::iter::once(&0u16))
            .chain(print.iter())
            .chain(std::iter::once(&0u16))
        {
            buf.extend_from_slice(&c.to_le_bytes());
        }
        let h = open_raw(link, true)
            .map_err(|e| std::io::Error::from_raw_os_error(e.code().0 & 0xFFFF))?;
        let mut ret = 0u32;
        let res = unsafe {
            DeviceIoControl(
                h,
                FSCTL_SET_REPARSE_POINT,
                Some(buf.as_ptr().cast()),
                buf.len() as u32,
                None,
                0,
                Some(&mut ret),
                None,
            )
        };
        unsafe {
            let _ = CloseHandle(h);
        }
        res.map_err(|e| std::io::Error::from_raw_os_error(e.code().0 & 0xFFFF))
    })();
    if r.is_err() {
        let _ = std::fs::remove_dir(link);
    }
    r
}

/// Sets a raw GUID-style reparse point with an arbitrary tag on an existing empty file.
pub fn set_raw_reparse(p: &Path, tag: u32, guid: [u8; 16], data: &[u8]) -> std::io::Result<()> {
    let mut buf = Vec::new();
    buf.extend_from_slice(&tag.to_le_bytes());
    buf.extend_from_slice(&((16 + data.len()) as u16).to_le_bytes());
    buf.extend_from_slice(&0u16.to_le_bytes());
    buf.extend_from_slice(&guid);
    buf.extend_from_slice(data);
    let h =
        open_raw(p, true).map_err(|e| std::io::Error::from_raw_os_error(e.code().0 & 0xFFFF))?;
    let mut ret = 0u32;
    let res = unsafe {
        DeviceIoControl(
            h,
            FSCTL_SET_REPARSE_POINT,
            Some(buf.as_ptr().cast()),
            buf.len() as u32,
            None,
            0,
            Some(&mut ret),
            None,
        )
    };
    unsafe {
        let _ = CloseHandle(h);
    }
    res.map_err(|e| std::io::Error::from_raw_os_error(e.code().0 & 0xFFFF))
}

/// Final path of an open file handle (normalized), as an OsString.
pub fn final_path_of(file: &std::fs::File) -> std::io::Result<PathBuf> {
    use std::os::windows::io::AsRawHandle;
    let h = HANDLE(file.as_raw_handle());
    let mut buf = vec![0u16; 1024];
    let n = unsafe { GetFinalPathNameByHandleW(h, &mut buf, FILE_NAME_NORMALIZED) } as usize;
    if n == 0 || n > buf.len() {
        return Err(std::io::Error::last_os_error());
    }
    Ok(PathBuf::from(OsString::from_wide(&buf[..n])))
}

/// `lpMaximumComponentLength` of the volume holding `root` (root must end with a backslash).
pub fn max_component_length(root: &Path) -> std::io::Result<u32> {
    let w = wide(root);
    let mut maxc = 0u32;
    unsafe {
        GetVolumeInformationW(PCWSTR(w.as_ptr()), None, None, Some(&mut maxc), None, None)
            .map_err(|e| std::io::Error::from_raw_os_error(e.code().0 & 0xFFFF))?;
    }
    Ok(maxc)
}

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum PathRejection {
    Empty,
    CurrentDir,
    ParentDir,
    ReservedName,
    StreamSeparator,
    InvalidChar,
    TrailingDotOrSpace,
    TooLong,
    ShortNameAlias,
}

/// AMS component validation layer (proposal under test).
pub fn validate_component(c: &OsStr) -> Result<(), PathRejection> {
    let units: Vec<u16> = c.encode_wide().collect();
    if units.is_empty() {
        return Err(PathRejection::Empty);
    }
    let s = String::from_utf16_lossy(&units);
    if s == "." {
        return Err(PathRejection::CurrentDir);
    }
    if s == ".." {
        return Err(PathRejection::ParentDir);
    }
    if units.len() > 255 {
        return Err(PathRejection::TooLong);
    }
    if s.contains(':') {
        return Err(PathRejection::StreamSeparator);
    }
    if s.chars()
        .any(|ch| (ch as u32) < 32 || "<>\"/\\|?*".contains(ch))
    {
        return Err(PathRejection::InvalidChar);
    }
    if s.ends_with('.') || s.ends_with(' ') {
        return Err(PathRejection::TrailingDotOrSpace);
    }
    let stem = s
        .split('.')
        .next()
        .unwrap_or_default()
        .trim_end_matches(' ')
        .to_ascii_uppercase();
    let reserved = matches!(
        stem.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) || ((stem.starts_with("COM") || stem.starts_with("LPT"))
        && stem.len() == 4
        && matches!(stem.as_bytes()[3], b'1'..=b'9'));
    if reserved {
        return Err(PathRejection::ReservedName);
    }
    // 8.3 alias shape: `~` followed by a digit
    let b = s.as_bytes();
    if b.windows(2).any(|w| w[0] == b'~' && w[1].is_ascii_digit()) {
        return Err(PathRejection::ShortNameAlias);
    }
    Ok(())
}

/// Sets a Microsoft-tag (non-GUID layout) reparse point with raw data on an existing empty file.
pub fn set_raw_reparse_ms(p: &Path, tag: u32, data: &[u8]) -> std::io::Result<()> {
    let mut buf = Vec::new();
    buf.extend_from_slice(&tag.to_le_bytes());
    buf.extend_from_slice(&(data.len() as u16).to_le_bytes());
    buf.extend_from_slice(&0u16.to_le_bytes());
    buf.extend_from_slice(data);
    let h =
        open_raw(p, true).map_err(|e| std::io::Error::from_raw_os_error(e.code().0 & 0xFFFF))?;
    let mut ret = 0u32;
    let res = unsafe {
        DeviceIoControl(
            h,
            FSCTL_SET_REPARSE_POINT,
            Some(buf.as_ptr().cast()),
            buf.len() as u32,
            None,
            0,
            Some(&mut ret),
            None,
        )
    };
    unsafe {
        let _ = CloseHandle(h);
    }
    res.map_err(|e| std::io::Error::from_raw_os_error(e.code().0 & 0xFFFF))
}
