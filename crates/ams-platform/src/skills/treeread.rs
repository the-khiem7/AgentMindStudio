//! Reads a folder into the `PackageTree` the package gate works on, without following a link. A reparse point
//! (a symlink, a junction or any other) is recorded as a link entry and never entered. The bytes of the
//! regular files are read only when the entry list alone stays inside the caps, so a blocked package (a
//! 512 MiB file, 20,000 files) is never read into memory.

use std::os::windows::fs::MetadataExt;
use std::path::Path;

use ams_core::skills::gate::{Kind, PackageTree, TreeEntry};
use ams_core::tree::TreeCaps;

use crate::fsx::verbatim;

const REPARSE: u32 = 0x400;
/// The walk stops after this many levels; deeper entries are still listed down to this level, which is
/// more than any cap allows, so the depth finding fires.
const WALK_DEPTH: usize = 64;

/// Walks `root` and lists every entry. A folder that cannot be listed is an error; a link is an entry.
fn scan(root: &Path, caps: &TreeCaps) -> std::io::Result<Vec<TreeEntry>> {
    fn walk(
        base: &Path,
        dir: &Path,
        depth: usize,
        out: &mut Vec<TreeEntry>,
        files: &mut u64,
        stop_at: u64,
    ) -> std::io::Result<()> {
        let mut names: Vec<_> = std::fs::read_dir(verbatim(dir))?.flatten().collect();
        names.sort_by_key(|e| e.file_name());
        for e in names {
            if *files > stop_at {
                return Ok(());
            }
            let p = e.path();
            let m = std::fs::symlink_metadata(&p)?;
            let rel = p
                .strip_prefix(verbatim(base))
                .unwrap_or(&p)
                .to_string_lossy()
                .replace('\\', "/");
            if m.file_attributes() & REPARSE != 0 {
                out.push(TreeEntry {
                    rel,
                    kind: Kind::Link,
                    size: 0,
                });
            } else if m.is_dir() {
                out.push(TreeEntry {
                    rel,
                    kind: Kind::Dir,
                    size: 0,
                });
                if depth < WALK_DEPTH {
                    walk(base, &p, depth + 1, out, files, stop_at)?;
                }
            } else {
                *files += 1;
                out.push(TreeEntry {
                    rel,
                    kind: Kind::File,
                    size: m.len(),
                });
            }
        }
        Ok(())
    }
    let mut v = Vec::new();
    let mut files = 0u64;
    // enough entries to prove the file count cap is broken, then stop
    walk(
        root,
        root,
        0,
        &mut v,
        &mut files,
        caps.max_files.saturating_add(1),
    )?;
    Ok(v)
}

/// Reads `root` for the gate. A missing folder is an empty tree.
pub fn read_package(root: &Path, caps: &TreeCaps) -> std::io::Result<PackageTree> {
    if !verbatim(root).exists() {
        return Ok(PackageTree::default());
    }
    let entries = scan(root, caps)?;
    let mut total = 0u64;
    let mut files = 0u64;
    let mut ok = true;
    for e in entries.iter().filter(|e| e.kind == Kind::File) {
        files += 1;
        total += e.size;
        if e.size > caps.max_file_bytes {
            ok = false;
        }
    }
    if files > caps.max_files || total > caps.max_total_bytes {
        ok = false;
    }
    let mut tree = PackageTree {
        entries,
        files: Default::default(),
    };
    if ok {
        for e in tree.entries.iter().filter(|e| e.kind == Kind::File) {
            let bytes = std::fs::read(verbatim(&root.join(e.rel.replace('/', "\\"))))?;
            tree.files.insert(e.rel.clone(), bytes);
        }
    }
    Ok(tree)
}

/// The fingerprint of a folder outside staging: path, kind, size and modified time of every entry. Equal
/// fingerprints mean nothing was added, removed or changed.
pub fn fingerprint(root: &Path) -> String {
    use sha2::{Digest, Sha256};
    let mut h = Sha256::new();
    let caps = TreeCaps {
        max_files: u64::MAX / 4,
        ..TreeCaps::D58
    };
    match scan(root, &caps) {
        Ok(entries) => {
            for e in entries {
                let p = root.join(e.rel.replace('/', "\\"));
                let mtime = std::fs::symlink_metadata(verbatim(&p))
                    .map(|m| m.last_write_time())
                    .unwrap_or(0);
                h.update(format!("{}|{:?}|{}|{}\n", e.rel, e.kind, e.size, mtime));
            }
        }
        Err(_) => h.update(b"missing"),
    }
    ams_core::snapshot::hex(&h.finalize())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sandbox::Sandbox;

    #[test]
    fn a_tree_lists_files_and_reads_bytes_inside_the_caps() {
        let sb = Sandbox::new("treeread");
        std::fs::create_dir_all(sb.p("a/b")).unwrap();
        std::fs::write(sb.p("a/SKILL.md"), b"x").unwrap();
        std::fs::write(sb.p("a/b/c.txt"), b"yz").unwrap();
        let t = read_package(&sb.p("a"), &TreeCaps::D58).unwrap();
        assert_eq!(t.files.len(), 2);
        assert!(
            t.entries
                .iter()
                .any(|e| e.rel == "b" && e.kind == Kind::Dir)
        );
        assert_eq!(t.files.get("b/c.txt").map(Vec::as_slice), Some(&b"yz"[..]));
        assert!(
            read_package(&sb.p("missing"), &TreeCaps::D58)
                .unwrap()
                .entries
                .is_empty()
        );
    }

    #[test]
    fn a_package_over_a_cap_is_listed_and_not_read() {
        let sb = Sandbox::new("treeread-cap");
        std::fs::create_dir_all(sb.p("a")).unwrap();
        std::fs::write(sb.p("a/SKILL.md"), b"x").unwrap();
        let tight = TreeCaps {
            max_files: 0,
            ..TreeCaps::D58
        };
        let t = read_package(&sb.p("a"), &tight).unwrap();
        assert_eq!(t.entries.len(), 1);
        assert!(t.files.is_empty());
    }

    #[test]
    fn a_junction_is_a_link_entry_and_is_not_entered() {
        let sb = Sandbox::new("treeread-link");
        std::fs::create_dir_all(sb.p("a")).unwrap();
        std::fs::create_dir_all(sb.p("decoy")).unwrap();
        std::fs::write(sb.p("decoy/canary.txt"), b"canary").unwrap();
        std::fs::write(sb.p("a/SKILL.md"), b"x").unwrap();
        crate::fsx::create_junction(&sb.p("a/lnk"), &sb.p("decoy")).unwrap();
        let t = read_package(&sb.p("a"), &TreeCaps::D58).unwrap();
        assert!(
            t.entries
                .iter()
                .any(|e| e.rel == "lnk" && e.kind == Kind::Link)
        );
        assert!(!t.entries.iter().any(|e| e.rel.starts_with("lnk/")));
        assert!(!t.files.keys().any(|k| k.contains("canary")));
    }

    #[test]
    fn the_fingerprint_changes_when_a_file_is_added() {
        let sb = Sandbox::new("treeread-fp");
        std::fs::create_dir_all(sb.p("d")).unwrap();
        std::fs::write(sb.p("d/a.txt"), b"1").unwrap();
        let before = fingerprint(&sb.p("d"));
        assert_eq!(before, fingerprint(&sb.p("d")));
        std::fs::write(sb.p("d/new.txt"), b"2").unwrap();
        assert_ne!(before, fingerprint(&sb.p("d")));
    }
}
