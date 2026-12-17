#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)] // test code
//! Runs and inspects the built `ams` binary: the command line, the exit codes, the 8,000,000-byte
//! stack reserve (AMS-D69) and the absence of the high-performance GPU exports (AMS-D47). Every
//! start sets `AMS_NO_WINDOW=1`, so no window opens; every child process has a 30 s limit and is killed when the guard drops.
//! Run: cargo test -p agentmindstudio --test binary
use std::io::Read;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

const EXE: &str = env!("CARGO_BIN_EXE_ams");

/// Kills the child when dropped.
struct Kill(Child);
impl Drop for Kill {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

struct Run {
    code: i32,
    stdout: String,
    stderr: String,
    /// The sandbox app data folder of the run (logs, database).
    data: tempfile::TempDir,
}

static SEQ: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// The one way the tests start `ams`: always with `AMS_NO_WINDOW=1` (no window, no event loop), a
/// sandbox `AMS_DATA_DIR` and an instance key of its own, so a test never shows a window or talks
/// to a running AMS. `the_binary_is_started_only_through_the_no_window_helper` enforces it.
fn run(args: &[&str]) -> Run {
    let data = tempfile::tempdir().unwrap();
    let key = format!(
        "bin{}-{}",
        std::process::id(),
        SEQ.fetch_add(1, std::sync::atomic::Ordering::SeqCst)
    );
    let mut cmd = Command::new(EXE);
    cmd.args(args)
        .env("AMS_NO_WINDOW", "1")
        .env("AMS_DATA_DIR", data.path())
        .env("AMS_INSTANCE_KEY", &key)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = Kill(cmd.spawn().expect("ams starts"));
    let deadline = Instant::now() + Duration::from_secs(30);
    let status = loop {
        if let Some(s) = child.0.try_wait().unwrap() {
            break s;
        }
        assert!(Instant::now() < deadline, "ams did not end within 30 s");
        std::thread::sleep(Duration::from_millis(20));
    };
    let mut stdout = String::new();
    let mut stderr = String::new();
    child
        .0
        .stdout
        .take()
        .unwrap()
        .read_to_string(&mut stdout)
        .unwrap();
    child
        .0
        .stderr
        .take()
        .unwrap()
        .read_to_string(&mut stderr)
        .unwrap();
    Run {
        code: status.code().unwrap(),
        stdout,
        stderr,
        data,
    }
}

/// Every `.rs` file below a folder.
fn rust_files(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
    for e in std::fs::read_dir(dir).unwrap().flatten() {
        let p = e.path();
        if p.is_dir() {
            if p.file_name().is_some_and(|n| n != "target") {
                rust_files(&p, out);
            }
        } else if p.extension().is_some_and(|x| x == "rs") {
            out.push(p);
        }
    }
}

#[test]
fn the_binary_is_started_only_through_the_no_window_helper() {
    let crates = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap();
    let mut files = Vec::new();
    rust_files(crates, &mut files);
    let me = std::path::Path::new(file!()).file_name().unwrap();
    let mut checked = 0;
    let mut windowed = 0;
    for f in files {
        let text = std::fs::read_to_string(&f).unwrap();
        let mentions_bin = text.contains(&["CARGO_BIN_EXE", "_ams"].concat())
            || text.contains(&["ams", ".exe\""].concat());
        if f.file_name() == Some(me) {
            // here: exactly one process start, inside the helper that sets the switch
            assert_eq!(
                text.matches(&["Command", "::new("].concat()).count(),
                1,
                "{}",
                f.display()
            );
            assert!(text.contains(&[".env(\"AMS_NO_WINDOW", "\", \"1\")"].concat()));
            checked += 1;
        } else if f.file_name().is_some_and(|n| n == "release_window.rs") {
            // the one windowed start, for TST-49: ignored by default and run only with the owner's yes
            assert!(text.contains("#[ignore = \"opens the release window"));
            assert!(text.contains("needs the owner's yes per run"));
            assert_eq!(text.matches(&["Command", "::new("].concat()).count(), 1);
            assert!(text.contains(".env_remove(\"AMS_NO_WINDOW\")"));
            windowed += 1;
        } else {
            assert!(
                !mentions_bin,
                "{} starts the ams binary outside the no-window helper",
                f.display()
            );
        }
    }
    assert_eq!(checked, 1);
    assert_eq!(
        windowed, 1,
        "the TST-49 release window test is the one windowed start"
    );
}
#[test]
fn version_flag_prints_the_package_version_and_exits_zero() {
    let r = run(&["--version"]);
    assert_eq!(r.code, 0);
    assert_eq!(
        r.stdout.trim_end(),
        format!("ams {}", env!("CARGO_PKG_VERSION"))
    );
    assert!(r.stderr.is_empty());
    let short = run(&["-V"]);
    assert_eq!(short.stdout, r.stdout);
}

#[test]
fn an_unknown_option_exits_with_the_usage_code() {
    let r = run(&["--no-such-option"]);
    assert_eq!(r.code, 2);
    assert!(r.stdout.is_empty());
    assert!(r.stderr.contains("AMS-BIN-005"), "{}", r.stderr);
}

#[test]
fn a_start_without_the_window_logs_and_exits_zero() {
    let r = run(&[]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(r.stdout.is_empty());
    let mut text = String::new();
    for e in std::fs::read_dir(r.data.path().join("logs"))
        .unwrap()
        .flatten()
    {
        text.push_str(&std::fs::read_to_string(e.path()).unwrap());
    }
    assert!(
        text.contains("start") && text.contains("shutdown"),
        "{text}"
    );
}

// ---------------------------------------------------------------- PE header

fn u16_at(b: &[u8], o: usize) -> usize {
    u16::from_le_bytes([b[o], b[o + 1]]) as usize
}
fn u32_at(b: &[u8], o: usize) -> usize {
    u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]) as usize
}
fn u64_at(b: &[u8], o: usize) -> u64 {
    u64::from_le_bytes(b[o..o + 8].try_into().unwrap())
}

struct Pe {
    bytes: Vec<u8>,
    opt: usize,
    sections: Vec<(usize, usize, usize, usize)>, // (virtual address, virtual size, raw pointer, raw size)
}

impl Pe {
    fn load() -> Pe {
        let bytes = std::fs::read(EXE).unwrap();
        let pe = u32_at(&bytes, 0x3C);
        assert_eq!(&bytes[pe..pe + 4], b"PE\0\0");
        let sections_n = u16_at(&bytes, pe + 6);
        let opt_size = u16_at(&bytes, pe + 20);
        let opt = pe + 24;
        assert_eq!(u16_at(&bytes, opt), 0x20B, "not a PE32+ file");
        let table = opt + opt_size;
        let sections = (0..sections_n)
            .map(|i| {
                let s = table + i * 40;
                (
                    u32_at(&bytes, s + 12),
                    u32_at(&bytes, s + 8),
                    u32_at(&bytes, s + 20),
                    u32_at(&bytes, s + 16),
                )
            })
            .collect();
        Pe {
            bytes,
            opt,
            sections,
        }
    }

    fn stack_reserve(&self) -> u64 {
        u64_at(&self.bytes, self.opt + 72)
    }

    fn offset(&self, rva: usize) -> usize {
        let (va, _, raw, _) = *self
            .sections
            .iter()
            .find(|(va, vs, _, rs)| rva >= *va && rva < va + (*vs).max(*rs))
            .expect("rva in a section");
        raw + (rva - va)
    }

    /// Names in the export directory (empty when there is none).
    fn export_names(&self) -> Vec<String> {
        let dir_rva = u32_at(&self.bytes, self.opt + 112);
        let dir_size = u32_at(&self.bytes, self.opt + 116);
        if dir_rva == 0 || dir_size == 0 {
            return Vec::new();
        }
        let dir = self.offset(dir_rva);
        let count = u32_at(&self.bytes, dir + 24);
        let names = self.offset(u32_at(&self.bytes, dir + 32));
        (0..count)
            .map(|i| {
                let at = self.offset(u32_at(&self.bytes, names + i * 4));
                let end = self.bytes[at..].iter().position(|b| *b == 0).unwrap();
                String::from_utf8_lossy(&self.bytes[at..at + end]).into_owned()
            })
            .collect()
    }
}

#[test]
fn the_binary_reserves_the_8_000_000_byte_stack_of_the_decision() {
    assert_eq!(Pe::load().stack_reserve(), 8_000_000);
}

#[test]
fn the_binary_does_not_export_a_high_performance_gpu_request() {
    let pe = Pe::load();
    let forbidden = [
        "NvOptimusEnablement",
        "AmdPowerXpressRequestHighPerformance",
    ];
    let exports = pe.export_names();
    for name in forbidden {
        assert!(
            !exports.iter().any(|e| e == name),
            "exports {name}: {exports:?}"
        );
        // Not even as text anywhere in the file.
        assert!(
            !pe.bytes.windows(name.len()).any(|w| w == name.as_bytes()),
            "{name} appears in the binary"
        );
    }
}

#[test]
fn the_pe_reader_finds_exports_in_a_dll_that_has_them() {
    // Negative control: the reader must be able to see an export, or the test above proves nothing.
    // `kernel32.dll` exports `GetLastError`.
    let path =
        std::path::Path::new(&std::env::var("SystemRoot").unwrap()).join("System32\\kernel32.dll");
    let bytes = std::fs::read(path).unwrap();
    let pe = u32_at(&bytes, 0x3C);
    let opt = pe + 24;
    let table = opt + u16_at(&bytes, pe + 20);
    let sections = (0..u16_at(&bytes, pe + 6))
        .map(|i| {
            let s = table + i * 40;
            (
                u32_at(&bytes, s + 12),
                u32_at(&bytes, s + 8),
                u32_at(&bytes, s + 20),
                u32_at(&bytes, s + 16),
            )
        })
        .collect();
    let dll = Pe {
        bytes,
        opt,
        sections,
    };
    assert!(dll.export_names().iter().any(|n| n == "GetLastError"));
}

/// The manifest asks for the rights of the user who starts the program and nothing more, so the
/// release package needs no elevation (GT-10).
#[test]
fn the_binary_asks_for_no_elevation() {
    let bytes = std::fs::read(EXE).unwrap();
    let has = |needle: &[u8]| bytes.windows(needle.len()).any(|w| w == needle);
    assert!(has(b"asInvoker"));
    assert!(!has(b"requireAdministrator"));
    assert!(!has(b"highestAvailable"));
}
