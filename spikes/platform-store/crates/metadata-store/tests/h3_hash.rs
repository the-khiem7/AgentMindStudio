//! H3 hashing. Run: cargo test --release --test h3_hash -- --ignored --nocapture --test-threads=1
use std::io::{Read, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use metadata_store::metrics::*;
use sha2::{Digest, Sha256};

const SIZE: u64 = 1 << 30;

fn make_file(p: &std::path::Path) {
    let mut x: u64 = 0x2545F4914F6CDD1D;
    let mut f = std::io::BufWriter::with_capacity(1 << 20, std::fs::File::create(p).unwrap());
    let mut chunk = vec![0u8; 1 << 20];
    for _ in 0..(SIZE >> 20) {
        for b in chunk.chunks_mut(8) {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            b.copy_from_slice(&x.to_le_bytes());
        }
        f.write_all(&chunk).unwrap();
    }
    f.flush().unwrap();
    f.get_ref().sync_all().unwrap();
}

#[derive(Clone, Copy)]
enum Algo {
    Sha,
    Blake,
    BlakeRayon,
}

fn hash(p: &std::path::Path, algo: Algo, bs: usize, cancel: Option<&AtomicBool>) -> (Option<String>, u64) {
    let mut f = std::fs::File::open(p).unwrap();
    let mut buf = vec![0u8; bs];
    let mut total = 0u64;
    match algo {
        Algo::BlakeRayon => {
            let mut h = blake3::Hasher::new();
            // update_rayon needs the whole slice: map the file in 64 MiB chunks
            let mut big = vec![0u8; 64 << 20];
            loop {
                let mut n = 0;
                while n < big.len() {
                    let r = f.read(&mut big[n..]).unwrap();
                    if r == 0 {
                        break;
                    }
                    n += r;
                }
                if n == 0 {
                    break;
                }
                h.update_rayon(&big[..n]);
                total += n as u64;
            }
            (Some(h.finalize().to_hex().to_string()), total)
        }
        Algo::Sha => {
            let mut h = Sha256::new();
            loop {
                if cancel.map(|c| c.load(Ordering::Relaxed)).unwrap_or(false) {
                    return (None, total);
                }
                let n = f.read(&mut buf).unwrap();
                if n == 0 {
                    break;
                }
                h.update(&buf[..n]);
                total += n as u64;
            }
            (Some(h.finalize().iter().map(|b| format!("{b:02x}")).collect()), total)
        }
        Algo::Blake => {
            let mut h = blake3::Hasher::new();
            loop {
                if cancel.map(|c| c.load(Ordering::Relaxed)).unwrap_or(false) {
                    return (None, total);
                }
                let n = f.read(&mut buf).unwrap();
                if n == 0 {
                    break;
                }
                h.update(&buf[..n]);
                total += n as u64;
            }
            (Some(h.finalize().to_hex().to_string()), total)
        }
    }
}

#[test]
#[ignore]
fn h3_hash_bench() {
    let dir = std::env::temp_dir().join(format!("ams-spk4-h3-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join("big.bin");
    let t0 = Instant::now();
    make_file(&p);
    println!("RESULT H3.0 1 GiB pseudo-random file written in {:?}", t0.elapsed());
    let mut sha_ref = String::new();
    for (name, algo) in [("SHA-256 (sha2 0.11.3)", Algo::Sha), ("BLAKE3 1 thread (blake3 1.8.9)", Algo::Blake)] {
        for bs in [64 << 10, 1 << 20, 8 << 20] {
            let (c0, t0) = (cpu_seconds(), Instant::now());
            let (d, n) = hash(&p, algo, bs, None);
            let (wall, cpu) = (t0.elapsed().as_secs_f64(), cpu_seconds() - c0);
            if matches!(algo, Algo::Sha) {
                sha_ref = d.clone().unwrap();
            }
            println!("RESULT H3.1 {name} buffer {:>5} KiB: {:.0} MiB/s wall {wall:.2} s, cpu {cpu:.2} s, peak_ws {:.0} MiB", bs >> 10, n as f64 / 1048576.0 / wall, peak_ws_mib());
        }
    }
    let (c0, t0) = (cpu_seconds(), Instant::now());
    let (_, n) = hash(&p, Algo::BlakeRayon, 0, None);
    let (wall, cpu) = (t0.elapsed().as_secs_f64(), cpu_seconds() - c0);
    println!("RESULT H3.1 BLAKE3 update_rayon (64 MiB chunks, 16 logical cores): {:.0} MiB/s wall {wall:.2} s, cpu {cpu:.2} s, peak_ws {:.0} MiB", n as f64 / 1048576.0 / wall, peak_ws_mib());
    // verify against Get-FileHash
    let o = std::process::Command::new("certutil").args(["-hashfile"]).arg(&p).arg("SHA256").output().unwrap();
    let ps = String::from_utf8_lossy(&o.stdout).lines().nth(1).unwrap_or("").trim().replace(" ", "").to_lowercase();
    println!("RESULT H3.2 certutil -hashfile SHA256 equals (Get-FileHash was not available in the test process environment) Rust sha2 digest: {} (ps={ps:?} rust={sha_ref:?} stderr={:?})", ps == sha_ref, String::from_utf8_lossy(&o.stderr));
    assert_eq!(ps, sha_ref);
    // cancel
    for bs in [64 << 10, 1 << 20, 8 << 20] {
        let cancel = std::sync::Arc::new(AtomicBool::new(false));
        let c2 = cancel.clone();
        let p2 = p.clone();
        let flagged = std::sync::Arc::new(std::sync::Mutex::new(None::<Instant>));
        let f2 = flagged.clone();
        let th = std::thread::spawn(move || {
            let r = hash(&p2, Algo::Sha, bs, Some(&c2));
            (r, Instant::now())
        });
        std::thread::sleep(std::time::Duration::from_millis(100));
        *f2.lock().unwrap() = Some(Instant::now());
        cancel.store(true, Ordering::SeqCst);
        let ((d, n), stopped) = th.join().unwrap();
        let lat = stopped.duration_since(flagged.lock().unwrap().unwrap());
        println!("RESULT H3.3 cancel after 100 ms, buffer {} KiB: stopped={} after {} MiB hashed, stop latency {lat:?}", bs >> 10, d.is_none(), n >> 20);
    }
    let _ = std::fs::remove_dir_all(&dir);
}


