//! Single-instance test program (AMS-D69). It never shows a window.
//!
//!   single-instance-probe --key <k> [--expect <n>] [--no-serve] [--max-ms <ms>] [-- <args to forward>]
//!
//! Primary: prints `PRIMARY ready pid=<pid>`, then one `PRIMARY got #<i> <args>` per forwarded
//! start, and exits 0 after `--expect` messages (default 1; 0 waits for `--max-ms`).
//! Secondary: forwards its arguments, prints `SECONDARY forwarded in <ms> ms` and exits 0;
//! exit 3 when no pipe appears, 4 when no `OK` comes back, 5 for any other error.
//! `--no-serve` makes a primary that holds the mutex but never creates the pipe (a hung primary).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::print_stdout,
    clippy::panic
)] // helper program of the platform tests
use std::io::Write;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use ams_platform::single_instance::{ForwardError, InstanceNames, Role, acquire, forward, serve};

fn say(line: &str) {
    println!("{line}");
    let _ = std::io::stdout().flush();
}

fn main() {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    let mut key = "proof".to_string();
    let mut expect = 1u32;
    let mut no_serve = false;
    let mut max_ms = 20_000u64;
    let mut forward_args: Vec<String> = Vec::new();
    let mut i = 0;
    while i < argv.len() {
        match argv[i].as_str() {
            "--key" => {
                key = argv[i + 1].clone();
                i += 2;
            }
            "--expect" => {
                expect = argv[i + 1].parse().unwrap();
                i += 2;
            }
            "--max-ms" => {
                max_ms = argv[i + 1].parse().unwrap();
                i += 2;
            }
            "--no-serve" => {
                no_serve = true;
                i += 1;
            }
            "--" => {
                forward_args = argv[i + 1..].to_vec();
                break;
            }
            other => {
                eprintln!("unknown argument {other}");
                std::process::exit(2);
            }
        }
    }
    let names = InstanceNames::for_current_user(&key).expect("names");
    match acquire(&names).expect("acquire") {
        Role::Secondary => {
            let mut a = vec![
                std::env::current_dir()
                    .map(|p| p.display().to_string())
                    .unwrap_or_default(),
            ];
            a.extend(forward_args);
            match forward(&names, &a, Duration::from_secs(3)) {
                Ok(d) => {
                    say(&format!("SECONDARY forwarded in {} ms", d.as_millis()));
                    std::process::exit(0);
                }
                Err(ForwardError::NoPipe(d)) => {
                    say(&format!("SECONDARY no pipe after {} ms", d.as_millis()));
                    std::process::exit(3);
                }
                Err(ForwardError::NoAck) => {
                    say("SECONDARY no ack");
                    std::process::exit(4);
                }
                Err(e) => {
                    say(&format!("SECONDARY error {e:?}"));
                    std::process::exit(5);
                }
            }
        }
        Role::Primary(_primary) => {
            let (tx, rx) = mpsc::channel::<String>();
            let _server = if no_serve {
                None
            } else {
                Some(
                    serve(&names, move |args| {
                        let _ = tx.send(args.join("\0"));
                    })
                    .expect("serve"),
                )
            };
            say(&format!("PRIMARY ready pid={}", std::process::id()));
            let deadline = Instant::now() + Duration::from_millis(max_ms);
            let mut count = 0u32;
            loop {
                let left = deadline.saturating_duration_since(Instant::now());
                match rx.recv_timeout(left) {
                    Ok(joined) => {
                        count += 1;
                        say(&format!(
                            "PRIMARY got #{count} {}",
                            joined.replace('\0', " | ")
                        ));
                        if expect > 0 && count >= expect {
                            break;
                        }
                    }
                    Err(_) => {
                        say("PRIMARY max time reached");
                        break;
                    }
                }
            }
            say(&format!("PRIMARY done count={count}"));
            // End the process here: dropping the pipe server would wait for its thread, which can be
            // blocked in a pipe wait, and an unattended test program must never hang.
            std::process::exit(0);
        }
    }
}
