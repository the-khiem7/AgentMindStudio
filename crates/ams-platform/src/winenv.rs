//! Facts about the Windows session that the application shell, the proxy setting and the
//! diagnostics need: whether the process is elevated, the OS build and read-only registry reads.
//! Windows only.

use std::io;

use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::Security::{GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation};
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RRF_RT_REG_DWORD, RRF_RT_REG_SZ, RegGetValueW,
};
use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
use windows::core::PCWSTR;

/// A registry hive the helpers read from. Only the two hives AMS needs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hive {
    CurrentUser,
    LocalMachine,
}

impl Hive {
    fn key(self) -> HKEY {
        match self {
            Hive::CurrentUser => HKEY_CURRENT_USER,
            Hive::LocalMachine => HKEY_LOCAL_MACHINE,
        }
    }
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// True when the current process runs with an elevated (administrator) token.
pub fn is_elevated() -> io::Result<bool> {
    // SAFETY: the token handle is opened and closed here; the output buffer is a `TOKEN_ELEVATION`
    // of exactly the size passed to the call.
    unsafe {
        let mut token = HANDLE::default();
        OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).map_err(io::Error::other)?;
        let mut elevation = TOKEN_ELEVATION::default();
        let mut len = 0u32;
        let r = GetTokenInformation(
            token,
            TokenElevation,
            Some(std::ptr::from_mut(&mut elevation).cast()),
            std::mem::size_of::<TOKEN_ELEVATION>() as u32,
            &mut len,
        );
        let _ = CloseHandle(token);
        r.map_err(io::Error::other)?;
        Ok(elevation.TokenIsElevated != 0)
    }
}

/// Reads a `REG_DWORD` value. `Ok(None)` when the key or the value does not exist.
pub fn read_dword(hive: Hive, subkey: &str, name: &str) -> io::Result<Option<u32>> {
    let (sub, val) = (wide(subkey), wide(name));
    let mut data = 0u32;
    let mut size = std::mem::size_of::<u32>() as u32;
    // SAFETY: `data` and `size` describe a 4-byte writable buffer; the strings are NUL-terminated.
    let err = unsafe {
        RegGetValueW(
            hive.key(),
            PCWSTR(sub.as_ptr()),
            PCWSTR(val.as_ptr()),
            RRF_RT_REG_DWORD,
            None,
            Some(std::ptr::from_mut(&mut data).cast()),
            Some(&mut size),
        )
    };
    match err.0 {
        0 => Ok(Some(data)),
        2 | 1168 => Ok(None), // ERROR_FILE_NOT_FOUND, ERROR_NOT_FOUND
        code => Err(io::Error::from_raw_os_error(code as i32)),
    }
}

/// Reads a `REG_SZ` value. `Ok(None)` when the key or the value does not exist.
pub fn read_string(hive: Hive, subkey: &str, name: &str) -> io::Result<Option<String>> {
    let (sub, val) = (wide(subkey), wide(name));
    let mut size = 0u32;
    // SAFETY: the first call only asks for the size; the second passes a buffer of that size.
    let first = unsafe {
        RegGetValueW(
            hive.key(),
            PCWSTR(sub.as_ptr()),
            PCWSTR(val.as_ptr()),
            RRF_RT_REG_SZ,
            None,
            None,
            Some(&mut size),
        )
    };
    match first.0 {
        0 => {}
        2 | 1168 => return Ok(None),
        code => return Err(io::Error::from_raw_os_error(code as i32)),
    }
    let mut buf = vec![0u16; (size as usize).div_ceil(2) + 1];
    let mut size = (buf.len() * 2) as u32;
    // SAFETY: `buf` holds `size` writable bytes.
    let second = unsafe {
        RegGetValueW(
            hive.key(),
            PCWSTR(sub.as_ptr()),
            PCWSTR(val.as_ptr()),
            RRF_RT_REG_SZ,
            None,
            Some(buf.as_mut_ptr().cast()),
            Some(&mut size),
        )
    };
    if second.0 != 0 {
        return Err(io::Error::from_raw_os_error(second.0 as i32));
    }
    let chars = (size as usize / 2).min(buf.len());
    let text = String::from_utf16_lossy(&buf[..chars]);
    Ok(Some(text.trim_end_matches('\0').to_string()))
}

/// The Windows build as `<major>.<minor>.<build>.<revision>` read from the registry, for example
/// `10.0.22631.4890`. `unknown` when a value is missing.
pub fn os_build() -> String {
    const KEY: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion";
    let get = |name: &str| read_string(Hive::LocalMachine, KEY, name).ok().flatten();
    let major = read_dword(Hive::LocalMachine, KEY, "CurrentMajorVersionNumber")
        .ok()
        .flatten();
    let minor = read_dword(Hive::LocalMachine, KEY, "CurrentMinorVersionNumber")
        .ok()
        .flatten();
    let revision = read_dword(Hive::LocalMachine, KEY, "UBR").ok().flatten();
    match (major, minor, get("CurrentBuildNumber"), revision) {
        (Some(ma), Some(mi), Some(b), Some(r)) => format!("{ma}.{mi}.{b}.{r}"),
        (Some(ma), Some(mi), Some(b), None) => format!("{ma}.{mi}.{b}"),
        _ => "unknown".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_test_process_is_not_elevated_or_the_call_succeeds() {
        // The suite runs unelevated; an elevated developer shell still gets an answer.
        assert!(is_elevated().is_ok());
    }

    #[test]
    fn os_build_has_a_windows_shape() {
        let b = os_build();
        assert!(b.starts_with("10.0.") || b == "unknown", "{b}");
    }

    #[test]
    fn a_missing_value_is_none() {
        assert_eq!(
            read_dword(Hive::CurrentUser, r"Software\AgentMindStudioNoSuchKey", "x").unwrap(),
            None
        );
        assert_eq!(
            read_string(Hive::CurrentUser, r"Software\AgentMindStudioNoSuchKey", "x").unwrap(),
            None
        );
    }
}
