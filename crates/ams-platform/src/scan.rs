//! Tree scanners used by P10, P11 and P12.
use std::io;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use sha2::{Digest, Sha256};

use crate::caps::ReadRoot;

#[derive(Default, Debug, Clone)]
pub struct ScanStats {
    pub files: u64,
    pub dirs: u64,
    pub bytes: u64,
    pub links_refused: u64,
    pub cancelled: bool,
}

/// std-based walk; refuses every symlink or junction (never follows), bounded by depth and entries.
pub fn scan_std(
    root: &Path,
    max_depth: u32,
    max_entries: u64,
    cancel: &AtomicBool,
    on_file: &mut dyn FnMut(&Path, u64),
) -> io::Result<ScanStats> {
    let mut st = ScanStats::default();
    let mut stack = vec![(root.to_path_buf(), 0u32)];
    while let Some((dir, depth)) = stack.pop() {
        if cancel.load(Ordering::Relaxed) {
            st.cancelled = true;
            return Ok(st);
        }
        st.dirs += 1;
        for e in std::fs::read_dir(&dir)? {
            let e = e?;
            let ft = e.file_type()?;
            if ft.is_symlink() {
                st.links_refused += 1;
                continue;
            }
            if ft.is_dir() {
                if depth < max_depth {
                    stack.push((e.path(), depth + 1));
                }
            } else if ft.is_file() {
                st.files += 1;
                if st.files + st.dirs > max_entries {
                    return Err(io::Error::other("entry limit"));
                }
                let len = e.metadata().map(|m| m.len()).unwrap_or(0);
                st.bytes += len;
                on_file(&e.path(), len);
                if cancel.load(Ordering::Relaxed) {
                    st.cancelled = true;
                    return Ok(st);
                }
            }
        }
    }
    Ok(st)
}

/// cap-std based walk through a `ReadRoot` (every open is handle-relative).
pub fn scan_cap(root: &ReadRoot, cancel: &AtomicBool) -> io::Result<ScanStats> {
    fn walk(d: &cap_std::fs::Dir, st: &mut ScanStats, cancel: &AtomicBool) -> io::Result<()> {
        st.dirs += 1;
        for e in d.entries()? {
            if cancel.load(Ordering::Relaxed) {
                st.cancelled = true;
                return Ok(());
            }
            let e = e?;
            let ft = e.file_type()?;
            if ft.is_symlink() {
                st.links_refused += 1;
            } else if ft.is_dir() {
                match e.open_dir() {
                    Ok(sub) => walk(&sub, st, cancel)?,
                    Err(_) => st.links_refused += 1,
                }
            } else {
                st.files += 1;
                st.bytes += e.metadata().map(|m| m.len()).unwrap_or(0);
            }
        }
        Ok(())
    }
    let mut st = ScanStats::default();
    walk(root.dir(), &mut st, cancel)?;
    Ok(st)
}

/// Hash of a whole tree: path, size, content hash for every file (sorted), via std (test oracle).
pub fn tree_hash(root: &Path) -> io::Result<String> {
    fn collect(d: &Path, rel: &str, out: &mut Vec<String>) -> io::Result<()> {
        let mut names: Vec<_> = std::fs::read_dir(d)?.collect::<Result<_, _>>()?;
        names.sort_by_key(|e| e.file_name());
        for e in names {
            let name = format!("{rel}/{}", e.file_name().to_string_lossy());
            let md = std::fs::symlink_metadata(e.path())?;
            if md.file_type().is_symlink() {
                out.push(format!("L {name}"));
            } else if md.is_dir() {
                out.push(format!("D {name}"));
                collect(&e.path(), &name, out)?;
            } else {
                let mtime = md
                    .modified()?
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_nanos())
                    .unwrap_or(0);
                let h = Sha256::digest(std::fs::read(e.path())?);
                out.push(format!("F {name} {} {mtime} {}", md.len(), hex(&h)));
            }
        }
        Ok(())
    }
    let mut lines = Vec::new();
    collect(root, "", &mut lines)?;
    Ok(hex(&Sha256::digest(lines.join("\n").as_bytes())))
}

pub fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

use std::time::{Duration, Instant};

/// Generates n files of 1 to 20 KiB at depth 6 (used by P10 and P11).
#[allow(clippy::unwrap_used)] // fixture generator for tests
pub fn make_tree(root: &Path, n: u64) -> (u64, Duration) {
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
