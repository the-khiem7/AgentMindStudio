//! lockproc <path> <std|fdlock> <hold|try>
//! hold: take the lock, print LOCKED, also probe second handle and clone, wait for stdin to close.
//! try:  try once, print LOCKED or WOULDBLOCK, exit.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::print_stdout,
    clippy::panic
)] // helper program of the platform tests
use std::io::{Read, Write};

fn open(p: &str) -> std::fs::File {
    std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(p)
        .unwrap()
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (path, kind, mode) = (a[1].as_str(), a[2].as_str(), a[3].as_str());
    let f = open(path);
    if kind == "std" {
        match f.try_lock() {
            Ok(()) => println!("LOCKED"),
            Err(std::fs::TryLockError::WouldBlock) => {
                println!("WOULDBLOCK");
                return;
            }
            Err(std::fs::TryLockError::Error(e)) => {
                println!("ERROR:{:?}", e.raw_os_error());
                return;
            }
        }
        if mode == "hold" {
            let second = open(path);
            println!(
                "SECOND-HANDLE:{}",
                match second.try_lock() {
                    Ok(()) => "locked".to_string(),
                    Err(std::fs::TryLockError::WouldBlock) => "WouldBlock".into(),
                    Err(e) => format!("{e:?}"),
                }
            );
            let clone = f.try_clone().unwrap();
            println!(
                "CLONE:{}",
                match clone.try_lock() {
                    Ok(()) => "locked".to_string(),
                    Err(std::fs::TryLockError::WouldBlock) => "WouldBlock".into(),
                    Err(e) => format!("{e:?}"),
                }
            );
            println!("SELF-READ-VIA-SECOND-HANDLE:{:?}", {
                let mut b = [0u8; 4];
                (&second).read(&mut b).map_err(|e| e.raw_os_error())
            });
            std::io::stdout().flush().unwrap();
            let mut s = String::new();
            let _ = std::io::stdin().read_line(&mut s);
            if s.trim() == "unlock" {
                f.unlock().unwrap();
                println!("UNLOCKED");
                std::io::stdout().flush().unwrap();
                let _ = std::io::stdin().read_line(&mut s);
            }
        }
        if mode == "probe" {
            // another process reads and writes the lock file while the first holds the lock
        }
    } else {
        let mut lock = fd_lock::RwLock::new(f);
        let r = lock.try_write();
        match r {
            Ok(_g) => {
                println!("LOCKED");
                if mode == "hold" {
                    std::io::stdout().flush().unwrap();
                    let mut s = String::new();
                    let _ = std::io::stdin().read_line(&mut s);
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => println!("WOULDBLOCK"),
            Err(e) => println!("ERROR:{:?}", e.raw_os_error()),
        }
    }
    std::io::stdout().flush().unwrap();
}
