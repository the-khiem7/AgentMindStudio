//! Case-sensitive directory detection (AMS-D35 case rule).

use std::io;
use std::path::Path;

use windows::Win32::Foundation::{CloseHandle, GENERIC_READ, GENERIC_WRITE};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_CASE_SENSITIVE_INFO, FILE_FLAG_BACKUP_SEMANTICS, FILE_SHARE_DELETE,
    FILE_SHARE_READ, FILE_SHARE_WRITE, FileCaseSensitiveInfo, GetFileInformationByHandleEx,
    OPEN_EXISTING, SetFileInformationByHandle,
};
use windows::core::PCWSTR;

use crate::fsx::wide;

fn open_dir(dir: &Path, write: bool) -> io::Result<windows::Win32::Foundation::HANDLE> {
    let w = wide(dir);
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
            FILE_FLAG_BACKUP_SEMANTICS,
            None,
        )
    }
    .map_err(|e| io::Error::from_raw_os_error(e.code().0 & 0xFFFF))
}

/// Is `dir` a case-sensitive directory? Needs no elevation. Errors on a file system without the
/// information class (for example a FAT volume).
pub fn is_case_sensitive(dir: &Path) -> io::Result<bool> {
    let h = open_dir(dir, false)?;
    let mut info = FILE_CASE_SENSITIVE_INFO::default();
    let r = unsafe {
        GetFileInformationByHandleEx(
            h,
            FileCaseSensitiveInfo,
            (&mut info as *mut FILE_CASE_SENSITIVE_INFO).cast(),
            std::mem::size_of::<FILE_CASE_SENSITIVE_INFO>() as u32,
        )
    };
    unsafe {
        let _ = CloseHandle(h);
    }
    r.map_err(|e| io::Error::from_raw_os_error(e.code().0 & 0xFFFF))?;
    Ok(info.Flags & 1 != 0)
}

/// Sets or clears the flag on an empty directory (test helper; the product only detects).
pub fn set_case_sensitive(dir: &Path, on: bool) -> io::Result<()> {
    let h = open_dir(dir, true)?;
    let info = FILE_CASE_SENSITIVE_INFO {
        Flags: if on { 1 } else { 0 },
    };
    let r = unsafe {
        SetFileInformationByHandle(
            h,
            FileCaseSensitiveInfo,
            (&info as *const FILE_CASE_SENSITIVE_INFO).cast(),
            std::mem::size_of::<FILE_CASE_SENSITIVE_INFO>() as u32,
        )
    };
    unsafe {
        let _ = CloseHandle(h);
    }
    r.map_err(|e| io::Error::from_raw_os_error(e.code().0 & 0xFFFF))
}

/// Comparison key for a name inside a directory: folded in a case-insensitive directory, exact in
/// a case-sensitive one. Two names are the same entry exactly when their keys are equal.
pub fn name_key(name: &str, dir_case_sensitive: bool) -> String {
    if dir_case_sensitive {
        name.to_string()
    } else {
        name.chars().flat_map(char::to_uppercase).collect()
    }
}
