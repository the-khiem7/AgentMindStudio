//! Window helpers of the application shell: bring the first window to the front when a second
//! start hands over, the size of the virtual screen for geometry restore, and opening a release
//! page in the browser after the user confirmed. They are plain Win32 calls with no state.
//! Raising a window takes the foreground, so the tests of this module that do it are ignored and
//! need a person at the machine.

use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;

use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::Threading::GetCurrentProcessId;
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{
    ASFW_ANY, AllowSetForegroundWindow, EnumWindows, GWL_EXSTYLE, GetSystemMetrics, GetWindowLongW,
    GetWindowTextW, GetWindowThreadProcessId, IsIconic, IsWindowVisible, SM_CXVIRTUALSCREEN,
    SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, SW_RESTORE, SW_SHOWNORMAL,
    PostMessageW, SetForegroundWindow, ShowWindow, WM_CLOSE, WS_EX_TOOLWINDOW,
};
use windows::core::{BOOL, PCWSTR};

/// The virtual screen (all monitors) as `(x, y, width, height)` in physical pixels.
pub fn virtual_screen() -> (i32, i32, i32, i32) {
    // SAFETY: `GetSystemMetrics` reads a system value and has no preconditions.
    unsafe {
        (
            GetSystemMetrics(SM_XVIRTUALSCREEN),
            GetSystemMetrics(SM_YVIRTUALSCREEN),
            GetSystemMetrics(SM_CXVIRTUALSCREEN),
            GetSystemMetrics(SM_CYVIRTUALSCREEN),
        )
    }
}

/// Lets any process bring a window to the front for a short time. A second start calls it before
/// it hands over, because Windows only lets the process that owns the foreground change it
/// (the second start owns it: the user just launched it).
pub fn allow_foreground_for_any() {
    // SAFETY: no pointer is passed; a failure only means the first window flashes in the taskbar.
    unsafe {
        let _ = AllowSetForegroundWindow(ASFW_ANY);
    }
}

struct Search {
    pid: u32,
    title: Vec<u16>,
    found: Option<HWND>,
}

unsafe extern "system" fn visit(hwnd: HWND, lparam: LPARAM) -> BOOL {
    // SAFETY: `lparam` is the address of the `Search` that `raise_own_window` keeps alive for the
    // whole `EnumWindows` call.
    let search = unsafe { &mut *(lparam.0 as *mut Search) };
    let mut pid = 0u32;
    // SAFETY: plain queries on a window handle that `EnumWindows` just produced.
    unsafe {
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid != search.pid || !IsWindowVisible(hwnd).as_bool() {
            return BOOL(1);
        }
        if GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW.0 != 0 {
            return BOOL(1);
        }
        let mut buf = [0u16; 256];
        let n = GetWindowTextW(hwnd, &mut buf) as usize;
        if buf[..n.min(buf.len())].starts_with(&search.title) {
            search.found = Some(hwnd);
            return BOOL(0);
        }
    }
    BOOL(1)
}

/// Restores and raises the visible top-level window of this process whose title starts with
/// `title`. Returns false when there is none or Windows refused the foreground change (the
/// taskbar button then flashes).
pub fn raise_own_window(title: &str) -> bool {
    let mut search = Search {
        // SAFETY: no preconditions.
        pid: unsafe { GetCurrentProcessId() },
        title: title.encode_utf16().collect(),
        found: None,
    };
    // SAFETY: `visit` only dereferences `lparam` as the `Search` above, which outlives the call.
    unsafe {
        let _ = EnumWindows(
            Some(visit),
            LPARAM(std::ptr::from_mut(&mut search) as isize),
        );
    }
    let Some(hwnd) = search.found else {
        return false;
    };
    // SAFETY: `hwnd` is a window of this process found a moment ago.
    unsafe {
        if IsIconic(hwnd).as_bool() {
            let _ = ShowWindow(hwnd, SW_RESTORE);
        }
        SetForegroundWindow(hwnd).as_bool()
    }
}

struct OtherProcess {
    pid: u32,
    close: bool,
    count: usize,
}

unsafe extern "system" fn visit_other(hwnd: HWND, lparam: LPARAM) -> BOOL {
    // SAFETY: `lparam` is the address of the `OtherProcess` that `windows_of` keeps alive for the
    // whole `EnumWindows` call.
    let search = unsafe { &mut *(lparam.0 as *mut OtherProcess) };
    let mut pid = 0u32;
    // SAFETY: plain queries on a window handle that `EnumWindows` just produced; the close request
    // is the message the close button of the window sends.
    unsafe {
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid != search.pid || !IsWindowVisible(hwnd).as_bool() {
            return BOOL(1);
        }
        if GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW.0 != 0 {
            return BOOL(1);
        }
        search.count += 1;
        if search.close {
            let _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
        }
    }
    BOOL(1)
}

fn other_process_windows(pid: u32, close: bool) -> usize {
    let mut search = OtherProcess {
        pid,
        close,
        count: 0,
    };
    // SAFETY: `visit_other` only dereferences `lparam` as the `OtherProcess` above, which outlives
    // the call.
    unsafe {
        let _ = EnumWindows(
            Some(visit_other),
            LPARAM(std::ptr::from_mut(&mut search) as isize),
        );
    }
    search.count
}

/// How many visible top-level windows (tool windows left out) the process `pid` has.
pub fn windows_of(pid: u32) -> usize {
    other_process_windows(pid, false)
}

/// Asks every visible top-level window of the process `pid` to close, as its close button does, and
/// returns how many it asked. Used by the owner-run release window check; it takes no foreground.
pub fn close_windows_of(pid: u32) -> usize {
    other_process_windows(pid, true)
}

/// Opens an `https` page in the default browser. Only called after the user confirmed.
pub fn open_in_browser(url: &str) -> std::io::Result<()> {
    if !url.starts_with("https://") || url.chars().any(char::is_control) {
        return Err(std::io::Error::other("only https addresses are opened"));
    }
    let wide = |s: &str| -> Vec<u16> {
        OsStr::new(s)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect()
    };
    let (verb, target) = (wide("open"), wide(url));
    // SAFETY: both strings are NUL-terminated and live through the call.
    let result = unsafe {
        ShellExecuteW(
            None,
            PCWSTR(verb.as_ptr()),
            PCWSTR(target.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };
    // ShellExecuteW returns a value above 32 on success.
    if result.0 as isize > 32 {
        Ok(())
    } else {
        Err(std::io::Error::other("the browser could not be started"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_virtual_screen_has_an_area() {
        let (_, _, w, h) = virtual_screen();
        assert!(w > 0 && h > 0);
    }

    #[test]
    fn a_process_without_a_window_has_nothing_to_raise() {
        // The test process owns no visible top-level window with this title: nothing is touched.
        assert!(!raise_own_window(
            "AMS no such window title for the test process"
        ));
    }

    #[test]
    fn only_https_addresses_are_opened() {
        assert!(open_in_browser("http://example.invalid/").is_err());
        assert!(open_in_browser("file:///C:/Windows/System32/calc.exe").is_err());
        assert!(open_in_browser("https://example.invalid/\nx").is_err());
    }

    /// Needs a person: starts the default browser. Run by hand with `--ignored`.
    #[test]
    #[ignore = "opens the default browser; needs a person at the machine"]
    fn a_release_page_opens_in_the_browser() {
        assert!(open_in_browser("https://example.invalid/").is_ok());
    }
}
