//! Clipboard behaviour proof (TST-S5, clipboard half). No window, no dialog.
//! Run only inside an agreed clipboard window: it writes the shared clipboard.
use arboard::{Clipboard, SetExtWindows};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use windows_sys::Win32::Foundation::GetLastError;
use windows_sys::Win32::System::DataExchange::*;
use windows_sys::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};
use windows_sys::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};

const SENTINEL: &str = "AMSSENTINEL-9f3c71d2-sk-live-DoNotCopy";
const TOKEN: &str = "[REDACTED]";

fn stamp() -> String {
    let s = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
    let d = s.as_secs() % 86400;
    format!("{:02}:{:02}:{:02}.{:03}Z", d / 3600, d % 3600 / 60, d % 60, s.subsec_millis())
}
fn w(s: &str) -> Vec<u16> { s.encode_utf16().chain([0]).collect() }

/// Stand-in for the AMS redactor: replaces the value of a `key=value` env line.
fn redact(view_model: &str) -> String {
    view_model
        .lines()
        .map(|l| match l.split_once('=') {
            Some((k, _)) if k.contains("KEY") || k.contains("TOKEN") => format!("{k}={TOKEN}"),
            _ => l.to_string(),
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn hist_enabled() -> Option<u32> {
    unsafe {
        let mut v: u32 = 0;
        let mut sz = 4u32;
        let r = RegGetValueW(HKEY_CURRENT_USER, w("Software\\Microsoft\\Clipboard").as_ptr(),
            w("EnableClipboardHistory").as_ptr(), RRF_RT_REG_DWORD, std::ptr::null_mut(),
            &mut v as *mut u32 as *mut _, &mut sz);
        if r == 0 { Some(v) } else { None }
    }
}

/// Open with retry; returns (retries, elapsed_ms, first error code).
fn open_retry(max_ms: u64) -> Result<(u32, u128, u32), (u32, u32)> {
    let t = Instant::now();
    let mut n = 0;
    let mut first = 0;
    loop {
        if unsafe { OpenClipboard(std::ptr::null_mut()) } != 0 { return Ok((n, t.elapsed().as_millis(), first)); }
        let e = unsafe { GetLastError() };
        if n == 0 { first = e; }
        n += 1;
        if t.elapsed().as_millis() as u64 > max_ms { return Err((n, e)); }
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn format_name(f: u32) -> String {
    let mut b = [0u16; 128];
    let n = unsafe { GetClipboardFormatNameW(f, b.as_mut_ptr(), 128) };
    if n > 0 { String::from_utf16_lossy(&b[..n as usize]) } else { format!("std:{f}") }
}

/// Lists formats on the clipboard with the DWORD value of the three privacy formats.
fn list_formats() -> Vec<String> {
    let mut out = vec![];
    if open_retry(1000).is_err() { return vec!["open failed".into()]; }
    unsafe {
        let mut f = 0;
        loop {
            f = EnumClipboardFormats(f);
            if f == 0 { break; }
            let name = format_name(f);
            let mut s = name.clone();
            if name.contains("Exclude") || name.starts_with("CanInclude") || name.starts_with("CanUpload") {
                let h = GetClipboardData(f);
                if !h.is_null() {
                    let sz = GlobalSize(h);
                    let p = GlobalLock(h) as *const u32;
                    let v = if !p.is_null() && sz >= 4 { *p as i64 } else { -1 };
                    GlobalUnlock(h);
                    s = format!("{name} (size {sz}, dword {v})");
                }
            }
            out.push(s);
        }
        CloseClipboard();
    }
    out
}

fn seq() -> u32 { unsafe { GetClipboardSequenceNumber() } }

fn set_plain(text: &str) { Clipboard::new().unwrap().set_text(text.to_string()).unwrap(); }

/// Auto-clear policy AMS must use: clear only when the sequence number is still ours.
fn clear_if_ours(expected: u32) -> bool {
    if seq() == expected { Clipboard::new().unwrap().clear().unwrap(); true } else { false }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(|s| s.as_str()) == Some("hold") {
        // child process: hold the clipboard open for N ms
        let ms: u64 = args[2].parse().unwrap();
        // Another process holds the clipboard with its own (invisible, message-only) window;
        // OpenClipboard(NULL) from two processes does not conflict, so a real owner window is needed.
        unsafe {
            use windows_sys::Win32::UI::WindowsAndMessaging::{CreateWindowExW, HWND_MESSAGE};
            let hwnd = CreateWindowExW(0, w("STATIC").as_ptr(), w("holder").as_ptr(), 0, 0, 0, 0, 0, HWND_MESSAGE, std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null());
            assert!(!hwnd.is_null());
            assert!(OpenClipboard(hwnd) != 0);
        }
        println!("ready");
        std::thread::sleep(Duration::from_millis(ms));
        unsafe { CloseClipboard(); }
        return;
    }
    let only_p5 = args.get(1).map(|s| s.as_str()) == Some("p5");
    let hist = hist_enabled();
    println!("registry EnableClipboardHistory = {:?} (read only)", hist);
    println!("arboard 3.7.0, windows-sys 0.101.0, rustc 1.100.1");
    let t0 = Instant::now();
    println!("CLIPBOARD START {}", stamp());
    let mut cb = Clipboard::new().expect("open");
    let saved: Option<String> = cb.get_text().ok();
    let saved_formats = list_formats();
    println!("saved text: present={}, length={} chars, formats before: {}", saved.is_some(),
        saved.as_ref().map(|s| s.chars().count()).unwrap_or(0), saved_formats.len());
    drop(cb);

    let result = std::panic::catch_unwind(|| run(only_p5));
    // restore, even on failure
    let mut restore = String::from("n/a");
    let mut ok = false;
    for attempt in 1..=10 {
        let r = match &saved {
            Some(s) => Clipboard::new().and_then(|mut c| c.set_text(s.clone())),
            None => Clipboard::new().and_then(|mut c| c.clear()),
        };
        if r.is_ok() { ok = true; restore = format!("restored on attempt {attempt}"); break; }
        std::thread::sleep(Duration::from_millis(50));
    }
    let verify = match &saved {
        Some(s) => Clipboard::new().ok().and_then(|mut c| c.get_text().ok()).map(|g| &g == s).unwrap_or(false),
        None => Clipboard::new().ok().and_then(|mut c| c.get_text().ok()).is_none(),
    };
    println!("RESTORE: ok={ok} ({restore}); equals saved={verify}; formats after: {:?}", list_formats());
    println!("CLIPBOARD END {} (elapsed {:.1} s)", stamp(), t0.elapsed().as_secs_f32());
    if result.is_err() { println!("PROBE PANICKED"); std::process::exit(1); }
}

fn run(only_p5: bool) {
    if !only_p5 { run_p234(); }
    run_p5();
}

fn run_p234() {
    // Proof 2: redacted copy
    let vm = format!("name=server-a\nAPI_KEY={SENTINEL}\nurl=https://example.test");
    let red = redact(&vm);
    assert!(!red.contains(SENTINEL));
    set_plain(&red);
    let back = Clipboard::new().unwrap().get_text().unwrap();
    println!("P2 sentinel absent={} token present={} len={}", !back.contains(SENTINEL), back.contains(TOKEN), back.len());
    assert!(!back.contains(SENTINEL) && back.contains(TOKEN));

    // Proof 3: privacy formats
    Clipboard::new().unwrap().set().exclude_from_monitoring().exclude_from_cloud().exclude_from_history().text(red.clone()).unwrap();
    let f = list_formats();
    println!("P3 formats: {:?}", f);
    let back = Clipboard::new().unwrap().get_text().unwrap();
    println!("P3 text intact={} sentinel absent={}", back == red, !back.contains(SENTINEL));

    // Proof 4: auto clear after timeout (shortened to 3 s), only when still ours
    set_plain(&red);
    let ours = seq();
    let t = Instant::now();
    std::thread::sleep(Duration::from_secs(3));
    let cleared = clear_if_ours(ours);
    let empty = Clipboard::new().unwrap().get_text().is_err();
    println!("P4a untouched: seq matched, cleared={cleared}, empty after={empty}, after {} ms", t.elapsed().as_millis());
    set_plain(&red);
    let ours = seq();
    set_plain("USER-COPIED-LATER"); // simulates the user copying something else
    let other = seq();
    std::thread::sleep(Duration::from_secs(3));
    let cleared = clear_if_ours(ours);
    let still = Clipboard::new().unwrap().get_text().ok().as_deref() == Some("USER-COPIED-LATER");
    println!("P4b user copy later: seq ours={ours} now={other}, cleared={cleared}, user value kept={still}");

}

fn run_p5() {
    for (hold, label) in [(300u64, "hold 300 ms"), (2500, "hold 2500 ms")] {
        let mut h = std::process::Command::new(std::env::current_exe().unwrap()).arg("hold").arg(hold.to_string()).stdout(std::process::Stdio::piped()).spawn().unwrap();
        let mut line = String::new();
        std::io::BufRead::read_line(&mut std::io::BufReader::new(h.stdout.take().unwrap()), &mut line).unwrap();
        assert_eq!(line.trim(), "ready");
        let t = Instant::now();
        let direct = unsafe { OpenClipboard(std::ptr::null_mut()) };
        let err = unsafe { GetLastError() };
        if direct != 0 { unsafe { CloseClipboard() }; }
        let ar = Clipboard::new().and_then(|mut c| c.set_text("contention-test".to_string()));
        let ar_ms = t.elapsed().as_millis();
        let retry = open_retry(5000);
        println!("P5 {label}: raw OpenClipboard ok={} (err {err}); arboard set_text -> {:?} after {ar_ms} ms; retry loop (10 ms) -> {:?}",
            direct != 0, ar.as_ref().map_err(|e| e.to_string()), retry.as_ref().map(|r| (r.0, r.1)).map_err(|e| e.0));
        if retry.is_ok() { unsafe { CloseClipboard() }; }
        h.wait().unwrap();
    }
}



