//! Scratch sandbox under `%TEMP%` with link-safe cleanup.
use std::path::{Path, PathBuf};

#[derive(Debug)]
pub struct Sandbox {
    pub root: PathBuf,
}

impl Sandbox {
    pub fn new(tag: &str) -> Self {
        let mut n = [0u8; 8];
        let t = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        n.copy_from_slice(&(t as u64 ^ (std::process::id() as u64) << 32).to_le_bytes());
        let name = format!("ams-platform-{tag}-{:016x}", u64::from_le_bytes(n));
        let root = std::env::temp_dir().join(name);
        std::fs::create_dir_all(&root).unwrap();
        // canonical long form so that later prefix comparisons are stable
        let root = dunce::canonicalize(&root).unwrap();
        Sandbox { root }
    }
    pub fn p(&self, rel: &str) -> PathBuf {
        self.root.join(rel)
    }
}

/// Removes a tree without ever following a link: links are removed as objects.
pub fn remove_tree(p: &Path) {
    let verb = crate::fsx::verbatim(p);
    let Ok(md) = std::fs::symlink_metadata(&verb) else {
        return;
    };
    if md.file_type().is_symlink() {
        // junction or directory symlink: rmdir removes the link itself
        if std::fs::remove_dir(&verb).is_err() {
            let _ = std::fs::remove_file(&verb);
        }
    } else if md.is_dir() {
        if let Ok(rd) = std::fs::read_dir(&verb) {
            for e in rd.flatten() {
                remove_tree(&e.path());
            }
        }
        let _ = std::fs::remove_dir(&verb);
    } else {
        let mut perm = md.permissions();
        if perm.readonly() {
            #[allow(clippy::permissions_set_readonly_false)]
            perm.set_readonly(false);
            let _ = std::fs::set_permissions(&verb, perm);
        }
        let _ = std::fs::remove_file(&verb);
    }
}

impl Drop for Sandbox {
    fn drop(&mut self) {
        remove_tree(&self.root);
    }
}
