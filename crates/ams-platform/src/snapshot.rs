//! Filesystem half of the snapshot store (INV-5, INV-32): a per-operation folder of byte-exact
//! copies and a manifest written last. The database half (the index rows) lives in `ams-store`;
//! restore receives the index rows from the caller and checks the manifest against them.

use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use ams_core::snapshot::{Entry, EntryKind, SnapErr, hex};
use cap_std::ambient_authority;
use cap_std::fs::Dir;
use serde_json::json;
use sha2::{Digest, Sha256};

use crate::fsx::verbatim;
use crate::replace::{move_file_ex_noclobber, replace_file_w};

/// A directory the snapshot is taken from. Opened once; every read is relative to it and never
/// follows a link out of it.
#[derive(Debug)]
pub struct SourceRoot {
    dir: Dir,
}

impl SourceRoot {
    /// Opens the directory at `path`.
    pub fn open(path: &Path) -> io::Result<Self> {
        Ok(SourceRoot {
            dir: Dir::open_ambient_dir(path, ambient_authority())?,
        })
    }
}

/// Size and SHA-256 of a file, read in 1 MiB blocks.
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

fn link_entry(key: String, ordinal: u64, token: String) -> Entry {
    Entry {
        key,
        ordinal,
        token,
        kind: EntryKind::Link,
        len: 0,
        digest: Sha256::digest(b"").into(),
    }
}

fn walk(
    dir: &Dir,
    rel: &str,
    snap: &Path,
    out: &mut Vec<Entry>,
    counter: &mut u64,
) -> io::Result<()> {
    let mut names: Vec<_> = dir.entries()?.collect::<Result<Vec<_>, _>>()?;
    names.sort_by_key(|e| e.file_name());
    for e in names {
        let name = e.file_name().to_string_lossy().into_owned();
        let token = if rel.is_empty() {
            name.clone()
        } else {
            format!("{rel}/{name}")
        };
        let ft = e.file_type()?;
        *counter += 1;
        let key = format!("e{:04}", *counter);
        if ft.is_symlink() {
            out.push(link_entry(key, *counter, token));
        } else if ft.is_dir() {
            match e.open_dir() {
                Ok(sub) => {
                    *counter -= 1;
                    walk(&sub, &token, snap, out, counter)?
                }
                Err(_) => out.push(link_entry(key, *counter, token)),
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
            out.push(Entry {
                key,
                ordinal: *counter,
                token,
                kind: EntryKind::File,
                len: total,
                digest: d1,
            });
        }
    }
    Ok(())
}

/// Copies every file below `src` into `snap` (created here) and writes `manifest.json` last,
/// unless `stop_before_manifest` (a test hook that leaves an orphan folder).
pub fn create(
    src: &SourceRoot,
    target_token: &str,
    snap: &Path,
    op_hex: &str,
    stop_before_manifest: bool,
) -> io::Result<Vec<Entry>> {
    std::fs::create_dir_all(snap)?;
    let mut out = Vec::new();
    let mut counter = 0;
    walk(&src.dir, "", snap, &mut out, &mut counter)?;
    if stop_before_manifest {
        return Ok(out);
    }
    let entries: Vec<_> = out
        .iter()
        .map(|e| {
            json!({
                "key": e.key, "ordinal": e.ordinal, "token": e.token, "kind": e.kind.as_str(),
                "len": e.len, "algo": "sha256", "digest": hex(&e.digest)
            })
        })
        .collect();
    let manifest =
        json!({"version": 1, "operation": op_hex, "target": target_token, "entries": entries});
    let tmp = snap.join("manifest.json.tmp");
    let mut f = std::fs::File::create(&tmp)?;
    let text = serde_json::to_string_pretty(&manifest).map_err(io::Error::other)?;
    f.write_all(text.as_bytes())?;
    f.sync_all()?;
    drop(f);
    move_file_ex_noclobber(&tmp, &snap.join("manifest.json"))?;
    Ok(out)
}

/// Orphan scan: snapshot folders that have no manifest.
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

/// Verifies the manifest against the index `rows` (ordered by ordinal, read from the database)
/// and every entry hash, then restores the file entries through atomic replace in that order.
/// Returns the number of files restored. Nothing is written before every check has passed.
pub fn restore(
    snap: &Path,
    rows: &[Entry],
    expected_token: &str,
    dest: &Path,
) -> Result<usize, SnapErr> {
    let mpath = snap.join("manifest.json");
    let text = std::fs::read_to_string(&mpath).map_err(|_| SnapErr::Incomplete)?;
    let m: serde_json::Value =
        serde_json::from_str(&text).map_err(|_| SnapErr::Corrupt("manifest".into()))?;
    if m["target"].as_str() != Some(expected_token) {
        return Err(SnapErr::WrongTarget);
    }
    let me = m["entries"]
        .as_array()
        .ok_or(SnapErr::Corrupt("entries".into()))?;
    if me.len() != rows.len() {
        return Err(SnapErr::IndexMismatch);
    }
    for (row, e) in rows.iter().zip(me.iter()) {
        if e["key"].as_str() != Some(&row.key)
            || e["ordinal"].as_u64() != Some(row.ordinal)
            || e["token"].as_str() != Some(&row.token)
            || e["len"].as_u64() != Some(row.len)
            || e["digest"].as_str() != Some(&hex(&row.digest))
        {
            return Err(SnapErr::IndexMismatch);
        }
    }
    // verify every file entry before touching the target
    for r in rows.iter().filter(|r| r.kind == EntryKind::File) {
        let (len, d) = hash_file(&snap.join(format!("{}.bin", r.key)))
            .map_err(|_| SnapErr::Corrupt(r.key.clone()))?;
        if len != r.len || d != r.digest {
            return Err(SnapErr::Corrupt(r.key.clone()));
        }
    }
    let mut n = 0;
    for r in rows.iter().filter(|r| r.kind == EntryKind::File) {
        let target = dest.join(r.token.replace('/', "\\"));
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let tmp = target.with_extension("ams-restore.tmp");
        std::fs::copy(snap.join(format!("{}.bin", r.key)), &tmp)?;
        let mut perm = std::fs::metadata(&tmp)?.permissions();
        #[allow(clippy::permissions_set_readonly_false)]
        perm.set_readonly(false);
        std::fs::set_permissions(&tmp, perm)?;
        std::fs::File::options()
            .write(true)
            .open(&tmp)?
            .sync_all()?;
        if target.exists() {
            replace_file_w(&verbatim(&target), &verbatim(&tmp))?;
        } else {
            move_file_ex_noclobber(&verbatim(&tmp), &verbatim(&target))?;
        }
        let (len, d) = hash_file(&target)?;
        if len != r.len || d != r.digest {
            return Err(SnapErr::Corrupt(format!("{} after restore", r.key)));
        }
        n += 1;
    }
    Ok(n)
}
