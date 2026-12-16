//! Atomic replace primitives compared by proof P6 and P7.
use std::io;
use std::path::Path;

use windows::Win32::Foundation::{CloseHandle, GENERIC_READ, GENERIC_WRITE};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_FLAG_BACKUP_SEMANTICS, FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE,
    FlushFileBuffers, MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH, MoveFileExW,
    OPEN_EXISTING, REPLACE_FILE_FLAGS, ReplaceFileW,
};
use windows::core::PCWSTR;

use crate::fsx::wide;

fn werr(e: windows::core::Error) -> io::Error {
    // HRESULT_FROM_WIN32 keeps the Win32 code in the low 16 bits
    io::Error::from_raw_os_error(e.code().0 & 0xFFFF)
}

/// `ReplaceFileW` with no flags and no backup name (the recommended primary).
pub fn replace_file_w(replaced: &Path, replacement: &Path) -> io::Result<()> {
    let a = wide(replaced);
    let b = wide(replacement);
    unsafe {
        ReplaceFileW(
            PCWSTR(a.as_ptr()),
            PCWSTR(b.as_ptr()),
            PCWSTR::null(),
            REPLACE_FILE_FLAGS(0),
            None,
            None,
        )
        .map_err(werr)
    }
}

/// `MoveFileExW(REPLACE_EXISTING | WRITE_THROUGH)`.
pub fn move_file_ex_replace(src: &Path, dst: &Path) -> io::Result<()> {
    let a = wide(src);
    let b = wide(dst);
    unsafe {
        MoveFileExW(
            PCWSTR(a.as_ptr()),
            PCWSTR(b.as_ptr()),
            MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
        )
        .map_err(werr)
    }
}

/// `MoveFileExW(WRITE_THROUGH)` without REPLACE_EXISTING (create path, never overwrites).
pub fn move_file_ex_noclobber(src: &Path, dst: &Path) -> io::Result<()> {
    let a = wide(src);
    let b = wide(dst);
    unsafe {
        MoveFileExW(
            PCWSTR(a.as_ptr()),
            PCWSTR(b.as_ptr()),
            MOVEFILE_WRITE_THROUGH,
        )
        .map_err(werr)
    }
}

/// P7: open a directory handle and call FlushFileBuffers on it.
pub fn flush_dir(dir: &Path) -> io::Result<()> {
    let w = wide(dir);
    unsafe {
        let h = CreateFileW(
            PCWSTR(w.as_ptr()),
            GENERIC_READ.0 | GENERIC_WRITE.0,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            None,
            OPEN_EXISTING,
            FILE_FLAG_BACKUP_SEMANTICS,
            None,
        )
        .map_err(werr)?;
        let r = FlushFileBuffers(h).map_err(werr);
        let _ = CloseHandle(h);
        r
    }
}
