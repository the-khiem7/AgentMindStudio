//! Linked sources (AMS-D38, TST-40). A config file or skill folder that is a symbolic link, a
//! junction or another reparse point is shown read-only through a dedicated, explicit
//! non-following read; the ordinary `FsPort` refuses links. `LinkPort` is that dedicated
//! surface: the node kind without following, and reads that are used for display only and never
//! for a write. The Windows implementation lives in `ams-platform`; `LinkFs` is the fake.

use std::collections::BTreeSet;

use crate::ports::{FsPort, LockGuard, PortError, PortResult};

/// What a path is, decided without following a link.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NodeKind {
    Missing,
    File,
    Dir,
    /// A symbolic link, junction or other reparse point (to a file or a folder).
    Link,
}

/// Read access to linked sources. Every method takes a path relative to the declared root and
/// applies the same lexical checks as `FsPort`.
pub trait LinkPort {
    /// The kind of the node at `rel` itself, or of the first link on the way to it.
    fn node_kind(&self, rel: &str) -> PortResult<NodeKind>;
    /// Reads a file reached through a link, for display only. At most `max` bytes.
    fn read_linked(&self, rel: &str, max: usize) -> PortResult<Vec<u8>>;
    /// Lists a folder reached through a link, for display only.
    fn list_linked(&self, rel: &str) -> PortResult<Vec<String>>;
}

impl<P: LinkPort + ?Sized> LinkPort for &P {
    fn node_kind(&self, rel: &str) -> PortResult<NodeKind> {
        (**self).node_kind(rel)
    }
    fn read_linked(&self, rel: &str, max: usize) -> PortResult<Vec<u8>> {
        (**self).read_linked(rel, max)
    }
    fn list_linked(&self, rel: &str) -> PortResult<Vec<String>> {
        (**self).list_linked(rel)
    }
}

/// Test fake: an `FsPort` plus a set of paths that are links. The plain `FsPort` operations
/// refuse a path on or below a link (as the real bounded filesystem does); `LinkPort` reaches
/// the same bytes explicitly.
#[derive(Debug)]
pub struct LinkFs<P> {
    inner: P,
    links: BTreeSet<String>,
}

fn norm(rel: &str) -> String {
    rel.split(['/', '\\'])
        .filter(|s| !s.is_empty() && *s != ".")
        .collect::<Vec<_>>()
        .join("/")
}

impl<P: FsPort> LinkFs<P> {
    /// `links` are paths relative to the root; each stands for a link at that path.
    pub fn new(inner: P, links: &[&str]) -> Self {
        Self {
            inner,
            links: links.iter().map(|l| norm(l)).collect(),
        }
    }

    pub fn inner(&self) -> &P {
        &self.inner
    }

    /// True when `rel` is a link or lies below one.
    fn under_link(&self, rel: &str) -> bool {
        let n = norm(rel);
        self.links
            .iter()
            .any(|l| n == *l || n.starts_with(&format!("{l}/")))
    }
}

impl<P: FsPort> FsPort for LinkFs<P> {
    fn read(&self, rel: &str, max: usize) -> PortResult<Vec<u8>> {
        if self.under_link(rel) {
            return Err(PortError::Escape);
        }
        self.inner.read(rel, max)
    }
    fn write_new(&self, rel: &str, bytes: &[u8]) -> PortResult<()> {
        self.inner.write_new(rel, bytes)
    }
    fn replace(&self, rel: &str, bytes: &[u8]) -> PortResult<()> {
        if self.under_link(rel) {
            return Err(PortError::Escape);
        }
        self.inner.replace(rel, bytes)
    }
    fn list(&self, rel: &str) -> PortResult<Vec<String>> {
        if self.under_link(rel) {
            return Err(PortError::Escape);
        }
        self.inner.list(rel)
    }
    fn lock_exclusive(&self, rel: &str) -> PortResult<Box<dyn LockGuard>> {
        self.inner.lock_exclusive(rel)
    }
    fn digest(&self) -> PortResult<String> {
        self.inner.digest()
    }
}

impl<P: FsPort> LinkPort for LinkFs<P> {
    fn node_kind(&self, rel: &str) -> PortResult<NodeKind> {
        if !rel.is_empty() {
            crate::ports::split_rel(rel)?;
            if self.under_link(rel) {
                return Ok(NodeKind::Link);
            }
        }
        kind_by_read(&self.inner, rel)
    }
    fn read_linked(&self, rel: &str, max: usize) -> PortResult<Vec<u8>> {
        self.inner.read(rel, max)
    }
    fn list_linked(&self, rel: &str) -> PortResult<Vec<String>> {
        self.inner.list(rel)
    }
}

/// A plain `FakeFs`-style port with no links: every node is what it is.
#[derive(Debug)]
pub struct NoLinks<P>(pub P);

impl<P: FsPort> FsPort for NoLinks<P> {
    fn read(&self, rel: &str, max: usize) -> PortResult<Vec<u8>> {
        self.0.read(rel, max)
    }
    fn write_new(&self, rel: &str, bytes: &[u8]) -> PortResult<()> {
        self.0.write_new(rel, bytes)
    }
    fn replace(&self, rel: &str, bytes: &[u8]) -> PortResult<()> {
        self.0.replace(rel, bytes)
    }
    fn list(&self, rel: &str) -> PortResult<Vec<String>> {
        self.0.list(rel)
    }
    fn lock_exclusive(&self, rel: &str) -> PortResult<Box<dyn LockGuard>> {
        self.0.lock_exclusive(rel)
    }
    fn digest(&self) -> PortResult<String> {
        self.0.digest()
    }
}

impl<P: FsPort> LinkPort for NoLinks<P> {
    fn node_kind(&self, rel: &str) -> PortResult<NodeKind> {
        kind_by_read(&self.0, rel)
    }
    fn read_linked(&self, _rel: &str, _max: usize) -> PortResult<Vec<u8>> {
        Err(PortError::NotFound)
    }
    fn list_linked(&self, _rel: &str) -> PortResult<Vec<String>> {
        Err(PortError::NotFound)
    }
}

/// Node kind of a path that no link crosses: a zero-byte read tells a folder, a file and a
/// missing path apart without a stat call.
pub fn kind_by_read<P: FsPort + ?Sized>(p: &P, rel: &str) -> PortResult<NodeKind> {
    if rel.is_empty() {
        return Ok(NodeKind::Dir);
    }
    crate::ports::split_rel(rel)?;
    match p.read(rel, 0) {
        Ok(_) | Err(PortError::TooLarge) => Ok(NodeKind::File),
        Err(PortError::IsDirectory) => Ok(NodeKind::Dir),
        Err(PortError::NotFound) => Ok(NodeKind::Missing),
        Err(e) => Err(e),
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::ports::FakeFs;

    #[test]
    fn kinds_without_following() {
        let fs = FakeFs::new();
        fs.write_new("a/real.md", b"x").unwrap();
        fs.write_new("linked/SKILL.md", b"y").unwrap();
        let l = LinkFs::new(fs, &["linked"]);
        assert_eq!(l.node_kind("a/real.md").unwrap(), NodeKind::File);
        assert_eq!(l.node_kind("a").unwrap(), NodeKind::Dir);
        assert_eq!(l.node_kind("nope").unwrap(), NodeKind::Missing);
        assert_eq!(l.node_kind("linked").unwrap(), NodeKind::Link);
        assert_eq!(l.node_kind("linked/SKILL.md").unwrap(), NodeKind::Link);
        assert!(l.node_kind(&format!("{}/x", "..")).is_err());
    }

    #[test]
    fn plain_reads_refuse_a_link_and_the_dedicated_read_reaches_it() {
        let fs = FakeFs::new();
        fs.write_new("linked/SKILL.md", b"y").unwrap();
        let l = LinkFs::new(fs, &["linked"]);
        assert_eq!(l.read("linked/SKILL.md", 10), Err(PortError::Escape));
        assert_eq!(l.read_linked("linked/SKILL.md", 10).unwrap(), b"y");
        assert_eq!(l.list_linked("linked").unwrap(), ["SKILL.md"]);
    }
}
