#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::print_stdout,
    clippy::panic
)] // helper program of the platform tests
#![allow(unsafe_code)] // Win32 and process environment calls of the test program
//! holder: opens a target with a chosen share mode and access, optionally locks a range,
//! then answers commands on stdin: `reread` prints the content, `quit` exits.
//!   holder <path> <share: rwd|rw|r|0> <access: r|rw> [lock]
use std::io::{BufRead, Write};
use windows::Win32::Foundation::{GENERIC_READ, GENERIC_WRITE};
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::IO::OVERLAPPED;
use windows::core::PCWSTR;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let path: Vec<u16> = a[1].encode_utf16().chain(std::iter::once(0)).collect();
    let share = match a[2].as_str() {
        "rwd" => FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
        "rw" => FILE_SHARE_READ | FILE_SHARE_WRITE,
        "r" => FILE_SHARE_READ,
        _ => FILE_SHARE_MODE(0),
    };
    let access = if a[3] == "rw" {
        GENERIC_READ.0 | GENERIC_WRITE.0
    } else {
        GENERIC_READ.0
    };
    unsafe {
        let h = CreateFileW(
            PCWSTR(path.as_ptr()),
            access,
            share,
            None,
            OPEN_EXISTING,
            FILE_ATTRIBUTE_NORMAL,
            None,
        );
        let h = match h {
            Ok(h) => h,
            Err(e) => {
                println!("OPEN-ERROR:{}", e.code().0 & 0xFFFF);
                return;
            }
        };
        if a.get(4).map(|s| s.as_str()) == Some("lock") {
            let mut ov = OVERLAPPED::default();
            match LockFileEx(
                h,
                LOCKFILE_EXCLUSIVE_LOCK | LOCKFILE_FAIL_IMMEDIATELY,
                None,
                4096,
                0,
                &mut ov,
            ) {
                Ok(()) => println!("LOCKED"),
                Err(e) => println!("LOCK-ERROR:{}", e.code().0 & 0xFFFF),
            }
        }
        println!("READY");
        std::io::stdout().flush().unwrap();
        for line in std::io::stdin().lock().lines() {
            let line = line.unwrap_or_default();
            match line.as_str() {
                "reread" => {
                    let _ = SetFilePointer(h, 0, None, FILE_BEGIN);
                    let mut buf = [0u8; 256];
                    let mut n = 0u32;
                    match ReadFile(h, Some(&mut buf), Some(&mut n), None) {
                        Ok(()) => println!(
                            "CONTENT:{}",
                            String::from_utf8_lossy(&buf[..n as usize]).trim()
                        ),
                        Err(e) => println!("READ-ERROR:{}", e.code().0 & 0xFFFF),
                    }
                    std::io::stdout().flush().unwrap();
                }
                "quit" => break,
                _ => {}
            }
        }
    }
}
