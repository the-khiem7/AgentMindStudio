//! Reading a folder as a tree (AMS-D82 extended, AMS-D58, AMS-D38): every file with its length and
//! SHA-256, every link or reparse point recorded and never followed, and the caps of a skills
//! package applied while walking, so an oversized folder stops the walk before it is hashed whole.
//!
//! Shared by the folder port (`FolderAccess`) and the tree snapshot (`FileSnapshots::create_tree`).

use std::io;
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};

use ams_core::ops::FileFp;
use ams_core::tree::{CapViolation, TreeCaps, TreeFp, TreeStats, rel_depth};

use crate::fsx::verbatim;
use crate::txfs::hash_reader;

const FILE_ATTRIBUTE_DIRECTORY: u32 = 0x10;
const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;

/// What a walk found.
#[derive(Debug, Default)]
pub(crate) struct TreeScan {
    pub tree: TreeFp,
    /// Relative paths of links and reparse points, in walk order.
    pub links: Vec<String>,
    /// The first cap the folder passed; the walk stopped there and `tree` is partial.
    pub cap: Option<CapViolation>,
    pub stats: TreeStats,
}

/// Walks `dir` under the caps. Never follows a link: a reparse point, to a file or a folder, is
/// recorded by its relative path and skipped. A folder that is itself a link is the caller's
/// business (it is checked with `probe` before the walk).
pub(crate) fn scan_tree(dir: &Path, caps: &TreeCaps) -> io::Result<TreeScan> {
    let mut out = TreeScan::default();
    let mut stack: Vec<(PathBuf, String)> = vec![(dir.to_path_buf(), String::new())];
    while let Some((path, prefix)) = stack.pop() {
        for e in std::fs::read_dir(verbatim(&path))? {
            let e = e?;
            let name = e.file_name().to_string_lossy().into_owned();
            let rel = if prefix.is_empty() {
                name
            } else {
                format!("{prefix}/{name}")
            };
            let md = e.metadata()?;
            let attrs = md.file_attributes();
            if attrs & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
                out.links.push(rel);
                continue;
            }
            if attrs & FILE_ATTRIBUTE_DIRECTORY != 0 {
                stack.push((e.path(), rel));
                continue;
            }
            let len = md.len();
            out.stats.files += 1;
            out.stats.bytes += len;
            out.stats.largest = out.stats.largest.max(len);
            out.stats.max_depth = out.stats.max_depth.max(rel_depth(&rel));
            if let Err(c) = caps.check(&out.stats) {
                out.cap = Some(c);
                return Ok(out);
            }
            let f = std::fs::File::open(verbatim(&e.path()))?;
            let (n, sha256) = hash_reader(f)?;
            out.tree.insert(rel, FileFp::Present { len: n, sha256 });
        }
    }
    Ok(out)
}
