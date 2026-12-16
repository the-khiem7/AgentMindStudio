#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::print_stdout,
    clippy::panic
)] // helper program of the platform tests
#![allow(unsafe_code)] // Win32 and process environment calls of the test program
//! lp_probe <root>: raw Win32 calls with a >260-character non-prefixed path.
use windows::Win32::Foundation::{CloseHandle, GENERIC_WRITE};
use windows::Win32::Storage::FileSystem::*;
use windows::core::PCWSTR;

fn w(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn main() {
    let root = std::env::args().nth(1).unwrap();
    let mut p = root.clone();
    let mut i = 0;
    while p.len() < 285 {
        p.push_str(&format!("\\seg_{i:02}_{}", "y".repeat(20)));
        i += 1;
    }
    println!("path length {}", p.len());
    // create directory chain one level at a time with CreateDirectoryW (no prefix)
    let mut cur = root.clone();
    let rest = &p[root.len()..];
    let mut first_err = None;
    for seg in rest.split('\\').filter(|s| !s.is_empty()) {
        cur.push('\\');
        cur.push_str(seg);
        let r = unsafe { CreateDirectoryW(PCWSTR(w(&cur).as_ptr()), None) };
        if let Err(e) = r {
            first_err = Some((cur.len(), e.code().0 & 0xFFFF));
            break;
        }
    }
    println!(
        "plain CreateDirectoryW chain: {}",
        match first_err {
            None => "ok".to_string(),
            Some((l, c)) => format!("failed at length {l} with Win32 error {c}"),
        }
    );
    if first_err.is_none() {
        let f = format!("{p}\\f.txt");
        let h = unsafe {
            CreateFileW(
                PCWSTR(w(&f).as_ptr()),
                GENERIC_WRITE.0,
                FILE_SHARE_MODE(0),
                None,
                CREATE_ALWAYS,
                FILE_ATTRIBUTE_NORMAL,
                None,
            )
        };
        match h {
            Ok(h) => {
                println!("plain CreateFileW at length {}: ok", f.len());
                unsafe {
                    let _ = CloseHandle(h);
                }
            }
            Err(e) => println!(
                "plain CreateFileW at length {}: Win32 error {}",
                f.len(),
                e.code().0 & 0xFFFF
            ),
        }
    }
    // std with the same non-prefixed path
    match std::fs::write(format!("{p}\\g.txt"), "x") {
        Ok(()) => println!("std::fs::write non-prefixed: ok"),
        Err(e) => println!("std::fs::write non-prefixed: error {:?}", e.raw_os_error()),
    }
}
