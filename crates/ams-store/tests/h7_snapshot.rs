//! H7 snapshot format proof and H8 snapshot size. Run: cargo test --release --test h7_snapshot -- --nocapture --test-threads=1
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::print_stdout,
    clippy::panic
)] // test code
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;

mod common;

use ams_core::snapshot::EntryKind;
use ams_platform::fsx::{create_junction, verbatim};
use ams_platform::sandbox::Sandbox;
use ams_platform::snapshot::{SourceRoot, create, hash_file, orphans};
use ams_store::snapshot::*;
use ams_store::*;
use common::restore;

fn hex16(b: &[u8; 16]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn pseudo(len: usize, seed: u64) -> Vec<u8> {
    let mut x = seed | 1;
    (0..len)
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            x as u8
        })
        .collect()
}

fn build_source(sb: &Sandbox) -> (PathBuf, usize) {
    let src = sb.root.join("src");
    std::fs::create_dir_all(&src).unwrap();
    std::fs::create_dir_all(sb.root.join("outside")).unwrap();
    std::fs::write(sb.root.join("outside/secret.txt"), "OUTSIDE-SENTINEL").unwrap();
    // config-like: BOM, CRLF, no trailing newline
    let mut cfg = vec![0xEF, 0xBB, 0xBF];
    cfg.extend_from_slice(b"[server]\r\nname = \"a\"\r\nport = 1\r\n[other]\r\nx = 2");
    std::fs::write(src.join("config.toml"), &cfg).unwrap();
    std::fs::write(src.join("empty.bin"), b"").unwrap();
    std::fs::write(src.join("big.bin"), pseudo(50 << 20, 7)).unwrap();
    // long path
    let mut lp = src.join("long");
    for i in 0..9 {
        lp.push(format!("segment_{i}_{}", "z".repeat(24)));
    }
    std::fs::create_dir_all(verbatim(&lp)).unwrap();
    std::fs::write(verbatim(&lp).join("deep.txt"), "deep file").unwrap();
    // skill-like folder: 50 files, 3 levels
    let mut files = 0;
    for a in 0..2 {
        for b in 0..5 {
            let d = src.join(format!("skill/a{a}/b{b}"));
            std::fs::create_dir_all(&d).unwrap();
            for f in 0..5 {
                std::fs::write(
                    d.join(format!("f{f}.md")),
                    pseudo(1000 + f * 37, (a * 100 + b * 10 + f) as u64 + 3),
                )
                .unwrap();
                files += 1;
            }
        }
    }
    assert_eq!(files, 50);
    create_junction(&src.join("skill/junction_out"), &sb.root.join("outside")).unwrap();
    let sym =
        std::os::windows::fs::symlink_dir(sb.root.join("outside"), src.join("skill/symlink_out"))
            .is_ok();
    println!(
        "RESULT H7.1 source built: config.toml (BOM, CRLF, no trailing newline), empty.bin, big.bin 50 MiB, long path ({} chars), skill folder with 50 files in 3 levels, junction to outside, directory symlink created={sym}",
        lp.as_os_str().len()
    );
    (src, 50 + 4)
}

fn fc_equal(a: &Path, b: &Path) -> bool {
    Command::new("fc")
        .arg("/b")
        .arg(verbatim(a))
        .arg(verbatim(b))
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

fn compare_trees(src: &Path, dest: &Path, rel: &str, count: &mut usize, fc_ok: &mut usize) -> bool {
    let mut all = true;
    for e in std::fs::read_dir(verbatim(&src.join(rel))).unwrap() {
        let e = e.unwrap();
        let name = e.file_name().to_string_lossy().into_owned();
        let r2 = if rel.is_empty() {
            name.clone()
        } else {
            format!("{rel}\\{name}")
        };
        let ft = e.file_type().unwrap();
        if ft.is_symlink() {
            // links are not restored; nothing may appear at the destination
            all &= !dest.join(&r2).exists();
        } else if ft.is_dir() {
            all &= compare_trees(src, dest, &r2, count, fc_ok);
        } else {
            let a = src.join(&r2);
            let b = dest.join(&r2);
            let (la, da) = hash_file(&verbatim(&a)).unwrap();
            match hash_file(&verbatim(&b)) {
                Ok((lb, db)) => {
                    all &= la == lb && da == db;
                    *count += 1;
                    if la < (60 << 20) && fc_equal(&a, &b) {
                        *fc_ok += 1;
                    } else {
                        let o = Command::new("fc")
                            .arg("/b")
                            .arg(&a)
                            .arg(&b)
                            .output()
                            .map(|o| {
                                (
                                    o.status.code(),
                                    String::from_utf8_lossy(&o.stdout)
                                        .lines()
                                        .take(2)
                                        .collect::<Vec<_>>()
                                        .join(" / ")
                                        .replace(src.to_string_lossy().as_ref(), "<src>")
                                        .replace(dest.to_string_lossy().as_ref(), "<dst>"),
                                )
                            });
                        println!(
                            "RESULT H7.3x fc /b not confirmed for {} bytes file {}: plain-path fc says {:?}",
                            la,
                            r2.chars().take(40).collect::<String>(),
                            o
                        );
                    }
                }
                Err(_) => all = false,
            }
        }
    }
    all
}

#[test]
fn h7_snapshot_proof() {
    let sb = Sandbox::new("h7");
    let (src, _) = build_source(&sb);
    let dir = SourceRoot::open(&src).unwrap();
    let data = sb.root.join("data");
    let snaps = data.join("snapshots");
    std::fs::create_dir_all(&snaps).unwrap();
    let mut c = open_and_prepare(&data.join("ams.db"), STEPS, 1).unwrap();
    let op = *uuid_like(1).as_bytes_ref();
    c.execute("INSERT INTO operation (id, plan_id, state, created_at, updated_at) VALUES (?1,?1,'snapshotting',1,1)", [&op[..]]).unwrap();
    let snap_id = op;
    let snap_dir = snaps.join(hex16(&op));
    let t0 = Instant::now();
    let entries = create(&dir, "token:src-root", &snap_dir, &hex16(&op), false).unwrap();
    record(&mut c, op, snap_id, &entries, 2).unwrap();
    let t_snap = t0.elapsed();
    let links = entries.iter().filter(|e| e.kind == EntryKind::Link).count();
    let files = entries.iter().filter(|e| e.kind == EntryKind::File).count();
    let leaked = entries
        .iter()
        .any(|e| e.token.contains("secret.txt") || e.token.contains("outside"));
    let bytes: u64 = entries.iter().map(|e| e.len).sum();
    println!(
        "RESULT H7.2 snapshot of the source: {files} file entries ({} MiB), {links} link entries (not followed), time {t_snap:?}; anything from outside/ in the snapshot={leaked}; manifest.json present={}",
        bytes >> 20,
        snap_dir.join("manifest.json").exists()
    );
    assert!(!leaked);
    assert!(links >= 1);
    let readonly = std::fs::metadata(snap_dir.join("e0001.bin"))
        .unwrap()
        .permissions()
        .readonly();
    println!("RESULT H7.2b entry files are read-only after the manifest is written: {readonly}");
    // restore into a fresh location
    let fresh = sb.root.join("fresh");
    let t0 = Instant::now();
    let n = restore(&snap_dir, &c, snap_id, "token:src-root", &fresh).unwrap();
    let t_restore = t0.elapsed();
    let (mut cnt, mut fc_ok) = (0, 0);
    let same = compare_trees(&src, &fresh, "", &mut cnt, &mut fc_ok);
    println!(
        "RESULT H7.3a restore into a fresh location: {n} files restored in {t_restore:?}; every file equal by SHA-256 ({cnt} compared)={same}; equal by `fc /b` ({fc_ok} of {cnt} compared); links restored=0"
    );
    assert!(same && n == files);
    // modify originals, restore onto them via atomic replace
    std::fs::write(src.join("config.toml"), b"MODIFIED").unwrap();
    std::fs::write(src.join("skill/a0/b0/f0.md"), b"MODIFIED").unwrap();
    std::fs::remove_file(src.join("empty.bin")).unwrap();
    let t0 = Instant::now();
    let n2 = restore(&snap_dir, &c, snap_id, "token:src-root", &src).unwrap();
    let (mut cnt2, mut fc2) = (0, 0);
    // compare restored source with the fresh copy (which equals the snapshot)
    let same2 = compare_trees(&fresh, &src, "", &mut cnt2, &mut fc2);
    println!(
        "RESULT H7.3b restore onto the modified originals via ReplaceFileW / MoveFileExW: {n2} files in {:?}; equal to the snapshot by SHA-256 ({cnt2} compared)={same2}; by `fc /b` ({fc2} of {cnt2})",
        t0.elapsed()
    );
    assert!(same2);
    // fault injection
    // (a) stop after copying, before the manifest
    let orphan = snaps.join("orphan0001");
    let _ = create(&dir, "token:src-root", &orphan, "orphan", true).unwrap();
    let orph = orphans(&snaps).unwrap();
    let rr = restore(
        &orphan,
        &c,
        [9u8; 16],
        "token:src-root",
        &sb.root.join("never"),
    );
    println!(
        "RESULT H7.4a copy finished but no manifest: orphan scan finds {} directory; restore -> {:?}; destination created={}",
        orph.len(),
        rr,
        sb.root.join("never").exists()
    );
    assert_eq!(orph.len(), 1);
    assert_eq!(rr, Err(SnapErr::Incomplete));
    // (b) corrupt one byte in an entry file
    let victim = snap_dir.join("e0001.bin");
    let mut perm = std::fs::metadata(&victim).unwrap().permissions();
    #[allow(clippy::permissions_set_readonly_false)]
    perm.set_readonly(false);
    std::fs::set_permissions(&victim, perm).unwrap();
    let mut b = std::fs::read(&victim).unwrap();
    let orig_byte = b[0];
    b[0] ^= 0xFF;
    std::fs::write(&victim, &b).unwrap();
    let before = std::fs::read(src.join("config.toml")).unwrap();
    let rr = restore(&snap_dir, &c, snap_id, "token:src-root", &src);
    let after = std::fs::read(src.join("config.toml")).unwrap();
    println!(
        "RESULT H7.4b one byte flipped in entry e0001.bin: restore -> {:?}; target bytes untouched={}",
        rr,
        before == after
    );
    assert!(matches!(rr, Err(SnapErr::Corrupt(_))));
    b[0] = orig_byte;
    std::fs::write(&victim, &b).unwrap();
    // (c) wrong target token
    let rr = restore(&snap_dir, &c, snap_id, "token:other-root", &src);
    println!("RESULT H7.4c restore asked for a different target token -> {rr:?}");
    assert_eq!(rr, Err(SnapErr::WrongTarget));
    // manifest edited: target token swapped inside the manifest
    let m = std::fs::read_to_string(snap_dir.join("manifest.json"))
        .unwrap()
        .replace("token:src-root", "token:other-root");
    std::fs::write(snap_dir.join("manifest.json"), m).unwrap();
    let rr = restore(&snap_dir, &c, snap_id, "token:src-root", &src);
    println!("RESULT H7.4d manifest target token swapped in the file: restore -> {rr:?}");
    assert_eq!(rr, Err(SnapErr::WrongTarget));
    // ACL of the snapshots directory
    let user = std::env::var("USERNAME").unwrap();
    let summarize = |p: &Path| -> Vec<String> {
        let o = Command::new("icacls").arg(p).output().unwrap();
        String::from_utf8_lossy(&o.stdout)
            .lines()
            .filter(|l| l.contains(":(") || l.contains(": ("))
            .map(|l| {
                let l = l
                    .split_once(' ')
                    .map(|x| if l.starts_with(' ') { l } else { x.1 })
                    .unwrap_or(l)
                    .trim()
                    .to_string();
                let who = l.split(':').next().unwrap_or("").trim().to_string();
                let role = if who.eq_ignore_ascii_case(&user) || who.ends_with(&format!("\\{user}"))
                {
                    "current user".to_string()
                } else if who.ends_with("SYSTEM") {
                    "SYSTEM".into()
                } else if who.ends_with("Administrators") {
                    "Administrators".into()
                } else if who.ends_with("Everyone") {
                    "Everyone".into()
                } else if who.ends_with("\\Users") {
                    "Users".into()
                } else if who.contains("Authenticated Users") {
                    "Authenticated Users".into()
                } else {
                    "other principal".to_string()
                };
                format!("{role}:{}", l.split_once(':').map(|x| x.1).unwrap_or(""))
            })
            .collect()
    };
    let scratch = summarize(&snaps);
    let local = std::env::var("LOCALAPPDATA").unwrap();
    let real = summarize(Path::new(&local));
    let broad = |v: &Vec<String>| {
        v.iter().any(|l| {
            l.starts_with("Everyone")
                || l.starts_with("Users")
                || l.starts_with("Authenticated Users")
        })
    };
    println!(
        "RESULT H7.5 ACL entries of the scratch snapshots folder (principal role: rights): {scratch:?}"
    );
    println!(
        "RESULT H7.5 ACL entries of the per-user local data folder, read-only listing: {real:?}"
    );
    println!(
        "RESULT H7.5 Everyone, Users or Authenticated Users present: scratch={} local-data-folder={}",
        broad(&scratch),
        broad(&real)
    );
}

// a minimal fixed 16-byte id helper (the proof does not need UUIDs here)
struct Id([u8; 16]);
impl Id {
    fn as_bytes_ref(&self) -> &[u8; 16] {
        &self.0
    }
}
fn uuid_like(n: u8) -> Id {
    let mut b = [0u8; 16];
    b[0] = 0x01;
    b[15] = n;
    Id(b)
}

#[test]
fn h8_snapshot_size() {
    let sb = Sandbox::new("h8");
    let tree = sb.root.join("tree");
    std::fs::create_dir(&tree).unwrap();
    let (bytes, gen_t) = ams_platform::scan::make_tree(&tree, 10_000);
    println!(
        "RESULT H8.0 fixture: 10,000 files, {:.1} MiB, depth 6 (generated in {gen_t:?})",
        bytes as f64 / 1048576.0
    );
    let dir = SourceRoot::open(&tree).unwrap();
    let snap = sb.root.join("snap");
    let t0 = Instant::now();
    let e = create(&dir, "token:tree", &snap, "h8", false).unwrap();
    let el = t0.elapsed();
    let total: u64 = e.iter().map(|x| x.len).sum();
    println!(
        "RESULT H8.1 plain-copy snapshot of 10,000 files (copy + sync_all + re-read hash + manifest): {el:?}, {:.1} MiB copied, {:.1} MiB/s, {:.2} ms per file",
        total as f64 / 1048576.0,
        total as f64 / 1048576.0 / el.as_secs_f64(),
        el.as_secs_f64() * 1000.0 / 10_000.0
    );
    let per_file = el.as_secs_f64() / 10_000.0;
    println!(
        "RESULT H8.2 arithmetic (linear extrapolation from the 10,000-file run, not measured): 100,000 files ~ {:.0} s and ~{:.1} GiB per snapshot; retention 'newest 50 operations' x 100,000-file skill folder ~ {:.0} GiB; x 10,000-file folder = {:.1} GiB; config files (a few KiB each): 50 operations x 10 files x 64 KiB = {:.1} MiB",
        per_file * 100_000.0,
        total as f64 * 10.0 / (1u64 << 30) as f64,
        total as f64 * 10.0 * 50.0 / (1u64 << 30) as f64,
        total as f64 * 50.0 / (1u64 << 30) as f64,
        50.0 * 10.0 * 64.0 / 1024.0
    );
}
