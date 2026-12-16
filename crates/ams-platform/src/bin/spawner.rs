#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::print_stdout,
    clippy::panic
)] // helper program of the platform tests
#![allow(unsafe_code)] // Win32 and process environment calls of the test program
//! spawner: starts echo-args as a grandchild.
//!   spawner grandchild <echo-args.exe> <mode>        normal grandchild
//!   spawner breakaway  <echo-args.exe> <mode>        grandchild with CREATE_BREAKAWAY_FROM_JOB
//!   spawner injob      <echo-args.exe> <mode>        put self in a job first, then use the runner
use std::io::Write;
use std::os::windows::process::CommandExt;
use std::process::{Command, Stdio};

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (kind, exe, mode) = (a[1].as_str(), a[2].as_str(), a[3].as_str());
    match kind {
        "grandchild" | "breakaway" => {
            let mut c = Command::new(exe);
            c.arg(mode)
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::null());
            if kind == "breakaway" {
                c.creation_flags(0x0100_0000); // CREATE_BREAKAWAY_FROM_JOB
            }
            match c.spawn() {
                Ok(mut ch) => {
                    println!("GRANDCHILD:{}", ch.id());
                    std::io::stdout().flush().unwrap();
                    let _ = ch.wait();
                }
                Err(e) => {
                    println!("SPAWN-ERROR:{:?}:{}", e.raw_os_error(), e);
                }
            }
        }
        "injob" => {
            use windows::Win32::System::JobObjects::{AssignProcessToJobObject, CreateJobObjectW};
            use windows::Win32::System::Threading::GetCurrentProcess;
            unsafe {
                let job = CreateJobObjectW(None, windows::core::PCWSTR::null()).unwrap();
                match AssignProcessToJobObject(job, GetCurrentProcess()) {
                    Ok(()) => println!("SELF-IN-JOB:ok"),
                    Err(e) => println!("SELF-IN-JOB:err {e}"),
                }
            }
            let spec = ams_platform::proc::RunSpec {
                exe: exe.into(),
                args: vec![mode.into()],
                cwd: None,
                env: vec![],
                timeout: std::time::Duration::from_secs(5),
                stdout_cap: 65536,
                stderr_cap: 65536,
            };
            match ams_platform::proc::run(&spec, &Default::default()) {
                Ok(o) => println!("RUNNER-OK:code={:?}:stop={:?}", o.code, o.stop),
                Err(e) => println!("RUNNER-ERR:{:?}:{e}", e.raw_os_error()),
            }
        }
        _ => unreachable!(),
    }
}
