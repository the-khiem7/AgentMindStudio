//! Rename fallback with an ACL copy (AMS-D35 atomic replace).
//!
//! `std::fs::rename` over an existing file succeeds in the open-handle situations where the
//! other primitives fail, but the new file carries the inherited ACL and a new creation time.
//! `rename_replace_with_acl` reads the target's DACL first, renames, writes the DACL back and
//! restores the creation time.

use std::io;
use std::os::windows::fs::FileTimesExt;
use std::path::Path;

use windows::Win32::Foundation::{HLOCAL, LocalFree};
use windows::Win32::Security::Authorization::{
    ConvertSecurityDescriptorToStringSecurityDescriptorW, GetNamedSecurityInfoW, SDDL_REVISION_1,
    SE_FILE_OBJECT, SetNamedSecurityInfoW,
};
use windows::Win32::Security::{
    ACL, DACL_SECURITY_INFORMATION, GetSecurityDescriptorControl,
    PROTECTED_DACL_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR,
    UNPROTECTED_DACL_SECURITY_INFORMATION,
};
use windows::core::{PCWSTR, PWSTR};

use crate::fsx::wide;

fn win32(code: u32) -> io::Error {
    io::Error::from_raw_os_error(code as i32)
}

/// The DACL of a file as an SDDL string (`D:...`), for comparison.
pub fn dacl_sddl(path: &Path) -> io::Result<String> {
    let w = wide(path);
    let mut sd = PSECURITY_DESCRIPTOR::default();
    let rc = unsafe {
        GetNamedSecurityInfoW(
            PCWSTR(w.as_ptr()),
            SE_FILE_OBJECT,
            DACL_SECURITY_INFORMATION,
            None,
            None,
            None,
            None,
            &mut sd,
        )
    };
    if rc.0 != 0 {
        return Err(win32(rc.0));
    }
    let mut s = PWSTR::null();
    let r = unsafe {
        ConvertSecurityDescriptorToStringSecurityDescriptorW(
            sd,
            SDDL_REVISION_1,
            DACL_SECURITY_INFORMATION,
            &mut s,
            None,
        )
    };
    let out = match r {
        Ok(()) => Ok(unsafe { s.to_string() }.unwrap_or_default()),
        Err(e) => Err(win32((e.code().0 & 0xFFFF) as u32)),
    };
    unsafe {
        if !s.is_null() {
            let _ = LocalFree(Some(HLOCAL(s.0.cast())));
        }
        let _ = LocalFree(Some(HLOCAL(sd.0)));
    }
    out
}

#[derive(Debug, PartialEq, Eq)]
pub struct RenameOutcome {
    /// The new bytes are in place under the target name (rename succeeded).
    pub replaced: bool,
    /// The DACL was written back.
    pub acl_restored: bool,
    pub creation_time_restored: bool,
}

/// Replaces `target` with `replacement` by rename, then copies back the DACL and creation time
/// that the target had before. If the rename fails nothing changed. If a restore step fails the
/// bytes are already replaced: the outcome says which step failed so the caller can recover from
/// its snapshot.
pub fn rename_replace_with_acl(target: &Path, replacement: &Path) -> io::Result<RenameOutcome> {
    // 1. capture
    let w = wide(target);
    let mut sd = PSECURITY_DESCRIPTOR::default();
    let mut dacl: *mut ACL = std::ptr::null_mut();
    let rc = unsafe {
        GetNamedSecurityInfoW(
            PCWSTR(w.as_ptr()),
            SE_FILE_OBJECT,
            DACL_SECURITY_INFORMATION,
            None,
            None,
            Some(&mut dacl),
            None,
            &mut sd,
        )
    };
    if rc.0 != 0 {
        return Err(win32(rc.0));
    }
    let mut control = 0u16;
    let mut rev = 0u32;
    let protected = unsafe { GetSecurityDescriptorControl(sd, &mut control, &mut rev) }.is_ok()
        && control & 0x1000 != 0; // SE_DACL_PROTECTED
    let created = std::fs::metadata(target).and_then(|m| m.created()).ok();

    // 2. swap
    let swap = std::fs::rename(replacement, target);

    // 3. restore (only after a successful swap)
    let mut out = RenameOutcome {
        replaced: swap.is_ok(),
        acl_restored: false,
        creation_time_restored: false,
    };
    if swap.is_ok() {
        let flags = DACL_SECURITY_INFORMATION
            | if protected {
                PROTECTED_DACL_SECURITY_INFORMATION
            } else {
                UNPROTECTED_DACL_SECURITY_INFORMATION
            };
        let rc = unsafe {
            SetNamedSecurityInfoW(
                PCWSTR(w.as_ptr()),
                SE_FILE_OBJECT,
                flags,
                None,
                None,
                Some(dacl),
                None,
            )
        };
        out.acl_restored = rc.0 == 0;
        if let Some(t) = created {
            out.creation_time_restored = std::fs::File::options()
                .write(true)
                .open(target)
                .and_then(|f| f.set_times(std::fs::FileTimes::new().set_created(t)))
                .is_ok();
        }
    }
    unsafe {
        let _ = LocalFree(Some(HLOCAL(sd.0)));
    }
    swap?;
    Ok(out)
}
