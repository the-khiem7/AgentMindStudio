//! H7 snapshot format proof: per-operation directory of byte-exact copies and a manifest written last.
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use cap_std::fs::Dir;
use platform_primitives::fsx::verbatim;
use platform_primitives::replace::{move_file_ex_noclobber, replace_file_w};
use rusqlite::Connection;
use serde_json::json;
use sha2::{Digest, Sha256};

#[derive(Debug, Clone)]
pub struct Entry {
    pub key: String,
    pub token: String,
    pub kind: &'static str,
    pub len: u64,
    pub digest: [u8; 32],
}

#[derive(Debug, PartialEq, Eq)]
pub enum SnapErr {
    Incomplete,
    Corrupt(String),
    WrongTarget,
    IndexMismatch,
    Io(String),
}

impl From<io::Error> for SnapErr {
    fn from(e: io::Error) -> Self {
        SnapErr::Io(e.to_string())
    }
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

pub fn hash_file(p: &Path) -> io::Result<(u64, [u8; 32])> {
    let mut f = std::fs::File::open(p)?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    let mut total = 0u64;
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
        total += n as u64;
    }
    Ok((total, h.finalize().into()))
}

fn walk(dir: &Dir, rel: &str, snap: &Path, out: &mut Vec<Entry>, counter: &mut u32) -> io::Result<()> {
    let mut names: Vec<_> = dir.entries()?.collect::<Result<Vec<_>, _>>()?;
    names.sort_by_key(|e| e.file_name());
    for e in names {
        let name = e.file_name().to_string_lossy().into_owned();
        let token = if rel.is_empty() { name.clone() } else { format!("{rel}/{name}") };
        let ft = e.file_type()?;
        *counter += 1;
        let key = format!("e{:04}", *counter);
        if ft.is_symlink() {
            out.push(Entry { key, token, kind: "link", len: 0, digest: Sha256::digest(b"").into() });
        } else if ft.is_dir() {
            match e.open_dir() {
                Ok(sub) => {
                    *counter -= 1;
                    walk(&sub, &token, snap, out, counter)?
                }
                Err(_) => out.push(Entry { key, token, kind: "link", len: 0, digest: Sha256::digest(b"").into() }),
            }
        } else {
            let mut src = e.open()?;
            let dst_path = snap.join(format!("{key}.bin"));
            let mut dst = std::fs::File::create(&dst_path)?;
            let mut h = Sha256::new();
            let mut buf = vec![0u8; 1 << 20];
            let mut total = 0u64;
            loop {
                let n = src.read(&mut buf)?;
                if n == 0 {
                    break;
                }
                h.update(&buf[..n]);
                dst.write_all(&buf[..n])?;
                total += n as u64;
            }
            dst.sync_all()?;
            drop(dst);
            let (len2, d2) = hash_file(&dst_path)?;
            let d1: [u8; 32] = h.finalize().into();
            if d1 != d2 || len2 != total {
                return Err(io::Error::other("copy verification failed"));
            }
            let mut perm = std::fs::metadata(&dst_path)?.permissions();
            perm.set_readonly(true);
            std::fs::set_permissions(&dst_path, perm)?;
            out.push(Entry { key, token, kind: "file", len: total, digest: d1 });
        }
    }
    Ok(())
}

/// Copies every file below `src` into `snap` (created here), writes `manifest.json` last unless `stop_before_manifest`.
pub fn create(src: &Dir, target_token: &str, snap: &Path, op_hex: &str, stop_before_manifest: bool) -> io::Result<Vec<Entry>> {
    std::fs::create_dir_all(snap)?;
    let mut out = Vec::new();
    let mut counter = 0;
    walk(src, "", snap, &mut out, &mut counter)?;
    if stop_before_manifest {
        return Ok(out);
    }
    let entries: Vec<_> = out
        .iter()
        .map(|e| json!({"key": e.key, "token": e.token, "kind": e.kind, "len": e.len, "algo": "sha256", "digest": hex(&e.digest)}))
        .collect();
    let manifest = json!({"version": 1, "operation": op_hex, "target": target_token, "entries": entries});
    let tmp = snap.join("manifest.json.tmp");
    let mut f = std::fs::File::create(&tmp)?;
    f.write_all(serde_json::to_string_pretty(&manifest).unwrap().as_bytes())?;
    f.sync_all()?;
    drop(f);
    move_file_ex_noclobber(&tmp, &snap.join("manifest.json"))?;
    Ok(out)
}

pub fn record(c: &mut Connection, op_id: [u8; 16], snap_id: [u8; 16], entries: &[Entry], now_ms: i64) -> rusqlite::Result<()> {
    let tx = c.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    tx.execute("INSERT INTO snapshot (id, operation_id, created_at, verified) VALUES (?1,?2,?3,1)", (&snap_id[..], &op_id[..], now_ms))?;
    for e in entries {
        tx.execute(
            "INSERT INTO snapshot_entry VALUES (?1,?2,?3,?4,?5,'sha256',?6)",
            (&snap_id[..], &e.key, &e.token, e.kind, e.len as i64, &e.digest[..]),
        )?;
    }
    tx.commit()
}

/// Orphan scan: snapshot directories that have no manifest.
pub fn orphans(snapshots: &Path) -> io::Result<Vec<PathBuf>> {
    let mut v = Vec::new();
    for e in std::fs::read_dir(snapshots)? {
        let p = e?.path();
        if p.is_dir() && !p.join("manifest.json").exists() {
            v.push(p);
        }
    }
    Ok(v)
}

/// Verifies manifest, database index and every entry hash, then restores through atomic replace.
pub fn restore(snap: &Path, c: &Connection, snap_id: [u8; 16], expected_token: &str, dest: &Path) -> Result<usize, SnapErr> {
    let mpath = snap.join("manifest.json");
    let text = std::fs::read_to_string(&mpath).map_err(|_| SnapErr::Incomplete)?;
    let m: serde_json::Value = serde_json::from_str(&text).map_err(|_| SnapErr::Corrupt("manifest".into()))?;
    if m["target"].as_str() != Some(expected_token) {
        return Err(SnapErr::WrongTarget);
    }
    let rows: Vec<(String, String, String, i64, Vec<u8>)> = {
        let mut st = c.prepare("SELECT entry_key, target_token, kind, byte_length, digest FROM snapshot_entry WHERE snapshot_id=?1 ORDER BY CAST(substr(entry_key, 2) AS INTEGER)").map_err(|e| SnapErr::Io(e.to_string()))?;
        st.query_map([&snap_id[..]], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))
            .map_err(|e| SnapErr::Io(e.to_string()))?
            .collect::<Result<_, _>>()
            .map_err(|e: rusqlite::Error| SnapErr::Io(e.to_string()))?
    };
    let me = m["entries"].as_array().ok_or(SnapErr::Corrupt("entries".into()))?;
    if me.len() != rows.len() {
        return Err(SnapErr::IndexMismatch);
    }
    for (row, e) in rows.iter().zip(me.iter()) {
        if e["key"].as_str() != Some(&row.0) || e["token"].as_str() != Some(&row.1) || e["len"].as_i64() != Some(row.3) || e["digest"].as_str() != Some(&hex(&row.4)) {
            return Err(SnapErr::IndexMismatch);
        }
    }
    // verify every file entry before touching the target
    for r in rows.iter().filter(|r| r.2 == "file") {
        let (len, d) = hash_file(&snap.join(format!("{}.bin", r.0))).map_err(|_| SnapErr::Corrupt(r.0.clone()))?;
        if len as i64 != r.3 || d.as_slice() != r.4.as_slice() {
            return Err(SnapErr::Corrupt(r.0.clone()));
        }
    }
    let mut n = 0;
    for r in rows.iter().filter(|r| r.2 == "file") {
        let target = dest.join(r.1.replace('/', "\\"));
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let tmp = target.with_extension("ams-restore.tmp");
        std::fs::copy(snap.join(format!("{}.bin", r.0)), &tmp)?;
        let mut perm = std::fs::metadata(&tmp)?.permissions();
        #[allow(clippy::permissions_set_readonly_false)]
        perm.set_readonly(false);
        std::fs::set_permissions(&tmp, perm)?;
        std::fs::File::options().write(true).open(&tmp)?.sync_all()?;
        if target.exists() {
            replace_file_w(&verbatim(&target), &verbatim(&tmp))?;
        } else {
            move_file_ex_noclobber(&verbatim(&tmp), &verbatim(&target))?;
        }
        let (len, d) = hash_file(&target)?;
        if len as i64 != r.3 || d.as_slice() != r.4.as_slice() {
            return Err(SnapErr::Corrupt(format!("{} after restore", r.0)));
        }
        n += 1;
    }
    Ok(n)
}

