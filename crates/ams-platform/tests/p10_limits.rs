#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::print_stdout,
    clippy::panic
)] // test code
#![allow(unsafe_code)] // Win32 memory counters
//! P10 limits measurement. Run explicitly (slow):
//! cargo test --release --test p10_limits -- --ignored --nocapture --test-threads=1
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use ams_platform::caps::ReadRoot;
use ams_platform::fsx::create_junction;
use ams_platform::sandbox::Sandbox;
use ams_platform::scan::*;
use sha2::{Digest, Sha256};

fn peak_ws_mib() -> f64 {
    use windows::Win32::System::ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
    use windows::Win32::System::Threading::GetCurrentProcess;
    let mut c = PROCESS_MEMORY_COUNTERS::default();
    unsafe {
        let _ = K32GetProcessMemoryInfo(
            GetCurrentProcess(),
            &mut c,
            std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
        );
    }
    c.PeakWorkingSetSize as f64 / (1024.0 * 1024.0)
}

fn make_tree(root: &Path, n: u64) -> (u64, Duration) {
    let t0 = Instant::now();
    let mut x: u64 = 0x9E3779B97F4A7C15;
    let mut total = 0u64;
    let mut buf = vec![0u8; 20 * 1024];
    let mut made = std::collections::HashSet::new();
    for i in 0..n {
        // depth 6, base-4 digits of i%4096 choose the leaf directory
        let mut d = root.to_path_buf();
        let mut k = i % 4096;
        for _ in 0..6 {
            d.push(format!("d{}", k % 4));
            k /= 4;
        }
        if made.insert(d.clone()) {
            std::fs::create_dir_all(&d).unwrap();
        }
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        let len = 1024 + (x % (19 * 1024)) as usize;
        for b in buf[..len].chunks_mut(8) {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            let bytes = x.to_le_bytes();
            let l = b.len();
            b.copy_from_slice(&bytes[..l]);
        }
        std::fs::write(d.join(format!("f{i}.dat")), &buf[..len]).unwrap();
        total += len as u64;
    }
    (total, t0.elapsed())
}

fn hash_all(files: &[PathBuf], blake: bool, buf_size: usize) -> (u64, Duration) {
    let t0 = Instant::now();
    let mut total = 0u64;
    let mut buf = vec![0u8; buf_size];
    for p in files {
        let mut f = std::fs::File::open(p).unwrap();
        if blake {
            let mut h = blake3::Hasher::new();
            loop {
                let n = f.read(&mut buf).unwrap();
                if n == 0 {
                    break;
                }
                h.update(&buf[..n]);
                total += n as u64;
            }
            std::hint::black_box(h.finalize());
        } else {
            let mut h = Sha256::new();
            loop {
                let n = f.read(&mut buf).unwrap();
                if n == 0 {
                    break;
                }
                h.update(&buf[..n]);
                total += n as u64;
            }
            std::hint::black_box(h.finalize());
        }
    }
    (total, t0.elapsed())
}

fn run_for(n: u64) {
    let sb = Sandbox::new(&format!("p10-{n}"));
    let root = sb.root.join("tree");
    std::fs::create_dir(&root).unwrap();
    let (bytes, created) = make_tree(&root, n);
    println!(
        "RESULT P10.{n}.gen {n} files, {:.1} MiB, depth 6, created in {created:?}",
        bytes as f64 / 1048576.0
    );
    // junction loop that the scanner must refuse
    create_junction(&root.join("d0/loop"), &root).unwrap();
    let never = AtomicBool::new(false);
    for pass in ["warm cache run 1", "warm cache run 2"] {
        let mut files = Vec::new();
        let t0 = Instant::now();
        let st = scan_std(&root, 32, 1_000_000, &never, &mut |p, _| {
            files.push(p.to_path_buf())
        })
        .unwrap();
        println!(
            "RESULT P10.{n}.scan_std {pass}: {:?} files={} dirs={} bytes={} links_refused={} peak_ws={:.0} MiB",
            t0.elapsed(),
            st.files,
            st.dirs,
            st.bytes,
            st.links_refused,
            peak_ws_mib()
        );
    }
    let rr = ReadRoot::open(&root).unwrap();
    let t0 = Instant::now();
    let st = scan_cap(&rr, &never).unwrap();
    println!(
        "RESULT P10.{n}.scan_cap (cap-std, handle-relative opens) : {:?} files={} dirs={} links_refused={} peak_ws={:.0} MiB",
        t0.elapsed(),
        st.files,
        st.dirs,
        st.links_refused,
        peak_ws_mib()
    );
    // entry limit
    let r = scan_std(&root, 32, 1000, &never, &mut |_, _| {});
    println!(
        "RESULT P10.{n}.entry_limit scan with max_entries=1000 -> {:?}",
        r.as_ref().map(|_| "ok").map_err(|e| e.to_string())
    );
    // depth limit
    let st = scan_std(&root, 3, 1_000_000, &never, &mut |_, _| {}).unwrap();
    println!(
        "RESULT P10.{n}.depth_limit max_depth=3 sees {} files, {} dirs",
        st.files, st.dirs
    );

    // hashing
    let mut files = Vec::new();
    scan_std(&root, 32, 1_000_000, &never, &mut |p, _| {
        files.push(p.to_path_buf())
    })
    .unwrap();
    for (name, blake) in [("SHA-256", false), ("BLAKE3 (single thread)", true)] {
        for bs in [64 * 1024, 1 << 20] {
            let (b, d) = hash_all(&files, blake, bs);
            println!(
                "RESULT P10.{n}.hash {name} buffer {} KiB: read+hash {} files {:.1} MiB in {d:?} = {:.0} MiB/s; peak_ws={:.0} MiB",
                bs / 1024,
                files.len(),
                b as f64 / 1048576.0,
                b as f64 / 1048576.0 / d.as_secs_f64(),
                peak_ws_mib()
            );
        }
    }
    // cancel latency while scanning + hashing
    let cancel = Arc::new(AtomicBool::new(false));
    let c2 = cancel.clone();
    let stopped_at = Arc::new(std::sync::Mutex::new(None::<Instant>));
    let requested = Arc::new(std::sync::Mutex::new(None::<Instant>));
    let (r2, s2) = (requested.clone(), stopped_at.clone());
    let root2 = root.clone();
    let t = std::thread::spawn(move || {
        let mut h = Sha256::new();
        let st = scan_std(&root2, 32, 1_000_000, &c2, &mut |p, _| {
            if let Ok(b) = std::fs::read(p) {
                h.update(&b);
            }
        })
        .unwrap();
        *s2.lock().unwrap() = Some(Instant::now());
        st
    });
    std::thread::sleep(Duration::from_millis(100));
    *r2.lock().unwrap() = Some(Instant::now());
    cancel.store(true, Ordering::SeqCst);
    let st = t.join().unwrap();
    let lat = stopped_at
        .lock()
        .unwrap()
        .unwrap()
        .saturating_duration_since(requested.lock().unwrap().unwrap());
    println!(
        "RESULT P10.{n}.cancel cancel requested 100 ms into scan+hash: cancelled={} files_seen={} stop latency {lat:?}",
        st.cancelled, st.files
    );
}

#[test]
#[ignore]
fn p10_limits() {
    println!(
        "RESULT P10.host logical cores={}",
        std::thread::available_parallelism().unwrap()
    );
    run_for(10_000);
    run_for(100_000);
}
