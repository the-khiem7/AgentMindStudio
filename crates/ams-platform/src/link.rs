//! `LinkPort` for the real filesystem (AMS-D38, TST-40): the kind of a node without following a
//! link, and explicit display-only reads of a file or folder reached through a link. The bounded
//! `FsPort` of the same type refuses links (cap-std); these methods are the one dedicated way to
//! show a linked source, and nothing here writes.

use std::io::Read;
use std::os::windows::fs::MetadataExt;
use std::path::PathBuf;

use ams_core::link::{LinkPort, NodeKind};
use ams_core::ports::{PortError, PortResult, split_rel};

use crate::ports::RealFs;

const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;

fn io_err(e: &std::io::Error) -> PortError {
    match e.kind() {
        std::io::ErrorKind::NotFound => PortError::NotFound,
        _ => PortError::Io(e.raw_os_error().unwrap_or(-1)),
    }
}

impl RealFs {
    fn link_target(&self, rel: &str) -> PortResult<PathBuf> {
        let comps = split_rel(rel)?;
        Ok(comps
            .iter()
            .fold(self.root().to_path_buf(), |p, c| p.join(c)))
    }
}

impl LinkPort for RealFs {
    /// Walks the path one component at a time with `symlink_metadata`, so a link on the way is
    /// reported as `Link` and never followed.
    fn node_kind(&self, rel: &str) -> PortResult<NodeKind> {
        if rel.is_empty() {
            return Ok(NodeKind::Dir);
        }
        let comps = split_rel(rel)?;
        let mut p = self.root().to_path_buf();
        let last = comps.len() - 1;
        for (i, c) in comps.iter().enumerate() {
            p.push(c);
            let md = match std::fs::symlink_metadata(&p) {
                Ok(m) => m,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(NodeKind::Missing),
                // a file component used as a folder (`NotADirectory`) is a missing path
                Err(e) if e.raw_os_error() == Some(267) || e.raw_os_error() == Some(3) => {
                    return Ok(NodeKind::Missing);
                }
                Err(e) => return Err(io_err(&e)),
            };
            if md.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
                return Ok(NodeKind::Link);
            }
            if i == last {
                return Ok(if md.is_dir() {
                    NodeKind::Dir
                } else {
                    NodeKind::File
                });
            }
            if !md.is_dir() {
                return Ok(NodeKind::Missing);
            }
        }
        Ok(NodeKind::Missing)
    }

    fn read_linked(&self, rel: &str, max: usize) -> PortResult<Vec<u8>> {
        let p = self.link_target(rel)?;
        if std::fs::metadata(&p).map_err(|e| io_err(&e))?.is_dir() {
            return Err(PortError::IsDirectory);
        }
        let f = std::fs::File::open(&p).map_err(|e| io_err(&e))?;
        let md = f.metadata().map_err(|e| io_err(&e))?;
        if md.len() > max as u64 {
            return Err(PortError::TooLarge);
        }
        let mut v = Vec::with_capacity(md.len() as usize);
        f.take(max as u64 + 1)
            .read_to_end(&mut v)
            .map_err(|e| io_err(&e))?;
        Ok(v)
    }

    fn list_linked(&self, rel: &str) -> PortResult<Vec<String>> {
        let p = if rel.is_empty() {
            self.root().to_path_buf()
        } else {
            self.link_target(rel)?
        };
        let mut v: Vec<String> = std::fs::read_dir(&p)
            .map_err(|e| io_err(&e))?
            .filter_map(Result::ok)
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        v.sort();
        Ok(v)
    }
}
