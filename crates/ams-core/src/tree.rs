//! Folder targets (AMS-D82, AMS-D58, AMS-D38): a skill folder is a tree of plain files with a
//! fingerprint per file and one fingerprint for the tree. This module is pure data and rules: the
//! caps of a skills package, the validation of folder and file names, the tree fingerprint, the
//! candidate tree a write is built from and the list of files a plan adds, changes or removes.
//!
//! A tree holds files only. A folder with no files below it is not part of the tree, and the
//! platform creates the folders a file needs when it builds the staged copy. Links are never part
//! of a tree: an observation lists them apart and a write refuses a tree that holds one.

use std::collections::{BTreeMap, BTreeSet};

use sha2::{Digest, Sha256};
use thiserror::Error;

use crate::ops::FileFp;

const MIB: u64 = 1024 * 1024;

/// The caps of a skills package (AMS-D58) and the thresholds above which the apply review asks for
/// an explicit confirmation of the package.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TreeCaps {
    /// Total bytes of all files.
    pub max_total_bytes: u64,
    /// Bytes of the largest file.
    pub max_file_bytes: u64,
    pub max_files: u64,
    /// Folder levels below the skill folder: a file directly inside it is at depth 0.
    pub max_depth: u32,
    /// A package above this many bytes needs the confirmation.
    pub confirm_bytes: u64,
    /// A package above this many files needs the confirmation.
    pub confirm_files: u64,
}

impl TreeCaps {
    /// 160 MiB total, 8 MiB per file, 7,000 files, depth 12; confirmation above 2 MiB or 300 files.
    pub const D58: TreeCaps = TreeCaps {
        max_total_bytes: 160 * MIB,
        max_file_bytes: 8 * MIB,
        max_files: 7_000,
        max_depth: 12,
        confirm_bytes: 2 * MIB,
        confirm_files: 300,
    };

    /// `Err` with the first cap the tree passes.
    pub fn check(&self, s: &TreeStats) -> Result<(), CapViolation> {
        if s.files > self.max_files {
            return Err(CapViolation::Files);
        }
        if s.largest > self.max_file_bytes {
            return Err(CapViolation::FileBytes);
        }
        if s.bytes > self.max_total_bytes {
            return Err(CapViolation::TotalBytes);
        }
        if s.max_depth > self.max_depth {
            return Err(CapViolation::Depth);
        }
        Ok(())
    }

    /// The package passes a confirmation threshold of AMS-D58.
    pub fn needs_confirmation(&self, s: &TreeStats) -> bool {
        s.bytes > self.confirm_bytes || s.files > self.confirm_files
    }
}

impl Default for TreeCaps {
    fn default() -> Self {
        TreeCaps::D58
    }
}

/// Which cap a tree passes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
pub enum CapViolation {
    #[error("AMS-TRE-001 the package has more files than the cap allows")]
    Files,
    #[error("AMS-TRE-002 a file of the package is larger than the cap allows")]
    FileBytes,
    #[error("AMS-TRE-003 the package is larger than the cap allows")]
    TotalBytes,
    #[error("AMS-TRE-004 the package has more folder levels than the cap allows")]
    Depth,
}

impl CapViolation {
    /// The reason word the engine reports (`caps-files`, `caps-file-size`, `caps-bytes`, `caps-depth`).
    pub const fn reason(self) -> &'static str {
        match self {
            CapViolation::Files => "caps-files",
            CapViolation::FileBytes => "caps-file-size",
            CapViolation::TotalBytes => "caps-bytes",
            CapViolation::Depth => "caps-depth",
        }
    }
}

/// What the caps look at.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TreeStats {
    pub files: u64,
    pub bytes: u64,
    pub largest: u64,
    pub max_depth: u32,
}

/// Why a name or a tree is not acceptable. No path text: only the rule.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
pub enum TreeError {
    #[error("AMS-TRE-010 the folder name is not valid")]
    BadName,
    #[error("AMS-TRE-011 a file path of the package is not valid")]
    BadPath,
    #[error("AMS-TRE-012 two files of the package differ only by letter case")]
    CaseCollision,
    #[error("AMS-TRE-013 the package has no SKILL.md at its top")]
    NoSkillFile,
    #[error("AMS-TRE-014 the package is empty")]
    Empty,
}

impl TreeError {
    pub const fn reason(self) -> &'static str {
        match self {
            TreeError::BadName => "bad-name",
            TreeError::BadPath => "bad-path",
            TreeError::CaseCollision => "case-collision",
            TreeError::NoSkillFile => "no-skill-file",
            TreeError::Empty => "empty-package",
        }
    }
}

/// The Windows device names, which are reserved with or without an extension.
fn reserved(stem: &str) -> bool {
    let s = stem.to_ascii_lowercase();
    if matches!(
        s.as_str(),
        "con" | "prn" | "aux" | "nul" | "conin$" | "conout$"
    ) {
        return true;
    }
    for p in ["com", "lpt"] {
        if let Some(n) = s.strip_prefix(p)
            && n.len() == 1
            && n.as_bytes()[0].is_ascii_digit()
            && n != "0"
        {
            return true;
        }
    }
    false
}

/// One path segment: not empty, not `.` or `..`, no separator, stream mark or reserved character,
/// no control character, no trailing dot or space, not a device name.
pub fn segment_ok(seg: &str) -> bool {
    if seg.is_empty() || seg == "." || seg == ".." || seg.len() > 255 {
        return false;
    }
    if seg.ends_with('.') || seg.ends_with(' ') {
        return false;
    }
    if seg
        .chars()
        .any(|c| (c as u32) < 32 || "<>:\"/\\|?*".contains(c))
    {
        return false;
    }
    let stem = seg.split('.').next().unwrap_or(seg);
    !reserved(stem.trim_end())
}

/// The prefix of the staging and aside folders of the platform: no skill folder may start with it.
pub const SCRATCH_PREFIX: &str = ".ams-";

/// A skill folder name: one valid segment, not hidden by a leading dot, at most 100 characters.
pub fn folder_name_ok(name: &str) -> bool {
    segment_ok(name)
        && !name.starts_with('.')
        && !name.to_ascii_lowercase().starts_with(SCRATCH_PREFIX)
        && name.chars().count() <= 100
}

/// A path inside a skill folder: `/` separators, valid segments, relative.
pub fn rel_ok(rel: &str) -> bool {
    !rel.is_empty() && rel.split('/').all(segment_ok)
}

/// Folder levels of a relative file path: `SKILL.md` is 0, `a/b.md` is 1.
pub fn rel_depth(rel: &str) -> u32 {
    u32::try_from(rel.matches('/').count()).unwrap_or(u32::MAX)
}

/// The files of a tree: relative path to fingerprint. Present files only.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct TreeFp {
    files: BTreeMap<String, FileFp>,
}

impl std::fmt::Debug for TreeFp {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "TreeFp({} files, {})",
            self.files.len(),
            crate::snapshot::hex(&self.digest()[..6])
        )
    }
}

impl TreeFp {
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds one file. An `Absent` fingerprint is not a file and is ignored.
    pub fn insert(&mut self, rel: impl Into<String>, fp: FileFp) {
        if fp != FileFp::Absent {
            self.files.insert(rel.into(), fp);
        }
    }

    pub fn get(&self, rel: &str) -> Option<&FileFp> {
        self.files.get(rel)
    }

    pub fn iter(&self) -> impl Iterator<Item = (&String, &FileFp)> {
        self.files.iter()
    }

    pub fn len(&self) -> usize {
        self.files.len()
    }

    pub fn is_empty(&self) -> bool {
        self.files.is_empty()
    }

    /// The tree fingerprint: SHA-256 over `"ams.tree.v1\n"` and, for each file in path order,
    /// `path NUL length NUL sha256-hex LF`. Equal digests mean the same files with the same bytes.
    pub fn digest(&self) -> [u8; 32] {
        let mut h = Sha256::new();
        h.update(b"ams.tree.v1\n");
        for (rel, fp) in &self.files {
            if let FileFp::Present { len, sha256 } = fp {
                h.update(rel.as_bytes());
                h.update([0]);
                h.update(len.to_string().as_bytes());
                h.update([0]);
                h.update(crate::snapshot::hex(sha256).as_bytes());
                h.update(b"\n");
            }
        }
        h.finalize().into()
    }

    pub fn stats(&self) -> TreeStats {
        let mut s = TreeStats::default();
        for (rel, fp) in &self.files {
            if let FileFp::Present { len, .. } = fp {
                s.files += 1;
                s.bytes += len;
                s.largest = s.largest.max(*len);
                s.max_depth = s.max_depth.max(rel_depth(rel));
            }
        }
        s
    }
}

/// A folder as the engine sees it: not there, or a tree.
#[derive(Clone, PartialEq, Eq)]
pub enum TreeState {
    Absent,
    Present(TreeFp),
}

impl std::fmt::Debug for TreeState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            TreeState::Absent => f.write_str("TreeState::Absent"),
            TreeState::Present(t) => write!(f, "TreeState::Present({t:?})"),
        }
    }
}

impl TreeState {
    /// The tree fingerprint, `None` for an absent folder.
    pub fn digest(&self) -> Option<[u8; 32]> {
        match self {
            TreeState::Absent => None,
            TreeState::Present(t) => Some(t.digest()),
        }
    }

    pub fn tree(&self) -> Option<&TreeFp> {
        match self {
            TreeState::Absent => None,
            TreeState::Present(t) => Some(t),
        }
    }

    pub fn file_count(&self) -> u64 {
        self.tree().map_or(0, |t| t.len() as u64)
    }
}

/// The bytes a write builds a folder from: relative path to content. Held in memory only; its
/// `Debug` form prints counts and digests.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct CandidateTree {
    files: BTreeMap<String, Vec<u8>>,
}

impl std::fmt::Debug for CandidateTree {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "CandidateTree({:?})", self.fp())
    }
}

impl CandidateTree {
    /// Validates every path (relative, `/` separators, valid segments), refuses two paths that
    /// differ only by letter case and an empty tree. Whether the tree holds the manifest of the
    /// client is a separate check (`has_manifest`), because the manifest name is the adapter's.
    pub fn new(files: impl IntoIterator<Item = (String, Vec<u8>)>) -> Result<Self, TreeError> {
        let mut map = BTreeMap::new();
        let mut seen = BTreeSet::new();
        for (rel, bytes) in files {
            if !rel_ok(&rel) {
                return Err(TreeError::BadPath);
            }
            if !seen.insert(rel.to_lowercase()) {
                return Err(TreeError::CaseCollision);
            }
            map.insert(rel, bytes);
        }
        if map.is_empty() {
            return Err(TreeError::Empty);
        }
        Ok(Self { files: map })
    }

    /// The tree a snapshot holds, to put it back: the same path rules, and an empty tree is
    /// allowed (the folder existed with no file in it).
    pub fn restoring(
        files: impl IntoIterator<Item = (String, Vec<u8>)>,
    ) -> Result<Self, TreeError> {
        match Self::new(files) {
            Err(TreeError::Empty) => Ok(Self::default()),
            other => other,
        }
    }

    /// The tree holds the manifest file (exact name, at its top).
    pub fn has_manifest(&self, manifest: &str) -> bool {
        self.files.contains_key(manifest)
    }

    pub fn get(&self, rel: &str) -> Option<&[u8]> {
        self.files.get(rel).map(Vec::as_slice)
    }

    pub fn iter(&self) -> impl Iterator<Item = (&String, &Vec<u8>)> {
        self.files.iter()
    }

    pub fn len(&self) -> usize {
        self.files.len()
    }

    pub fn is_empty(&self) -> bool {
        self.files.is_empty()
    }

    pub fn fp(&self) -> TreeFp {
        let mut t = TreeFp::new();
        for (rel, b) in &self.files {
            t.insert(rel.clone(), FileFp::of(b));
        }
        t
    }

    pub fn stats(&self) -> TreeStats {
        self.fp().stats()
    }
}

/// What a plan does to one file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum FileChangeKind {
    Add,
    Change,
    Remove,
}

impl FileChangeKind {
    pub const fn label(self) -> &'static str {
        match self {
            FileChangeKind::Add => "Add",
            FileChangeKind::Change => "Change",
            FileChangeKind::Remove => "Remove",
        }
    }
}

/// One file a plan adds, changes or removes, with its fingerprint before and after.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileChange {
    pub rel: String,
    pub kind: FileChangeKind,
    pub before: FileFp,
    pub after: FileFp,
}

/// Every file that differs between two states, in path order. An unchanged file is not listed.
pub fn diff_trees(before: &TreeState, after: &TreeState) -> Vec<FileChange> {
    let empty = TreeFp::new();
    let b = before.tree().unwrap_or(&empty);
    let a = after.tree().unwrap_or(&empty);
    let mut keys: BTreeSet<&String> = b.files.keys().collect();
    keys.extend(a.files.keys());
    let mut out = Vec::new();
    for rel in keys {
        let fb = b.files.get(rel).copied().unwrap_or(FileFp::Absent);
        let fa = a.files.get(rel).copied().unwrap_or(FileFp::Absent);
        if fb == fa {
            continue;
        }
        let kind = match (fb, fa) {
            (FileFp::Absent, _) => FileChangeKind::Add,
            (_, FileFp::Absent) => FileChangeKind::Remove,
            _ => FileChangeKind::Change,
        };
        out.push(FileChange {
            rel: rel.clone(),
            kind,
            before: fb,
            after: fa,
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree(files: &[(&str, &str)]) -> CandidateTree {
        CandidateTree::new(
            files
                .iter()
                .map(|(p, b)| ((*p).to_owned(), b.as_bytes().to_vec())),
        )
        .expect("valid test tree")
    }

    #[test]
    fn the_caps_are_the_numbers_of_amsd58() {
        let c = TreeCaps::D58;
        assert_eq!(c.max_total_bytes, 160 * 1024 * 1024);
        assert_eq!(c.max_file_bytes, 8 * 1024 * 1024);
        assert_eq!((c.max_files, c.max_depth), (7_000, 12));
        assert_eq!((c.confirm_bytes, c.confirm_files), (2 * 1024 * 1024, 300));
    }

    #[test]
    fn each_cap_has_its_own_violation_and_the_limit_itself_passes() {
        let c = TreeCaps::D58;
        let ok = TreeStats {
            files: 7_000,
            bytes: c.max_total_bytes,
            largest: c.max_file_bytes,
            max_depth: 12,
        };
        assert_eq!(c.check(&ok), Ok(()));
        let over = |f: fn(&mut TreeStats)| {
            let mut s = ok;
            f(&mut s);
            c.check(&s)
        };
        assert_eq!(over(|s| s.files += 1), Err(CapViolation::Files));
        assert_eq!(over(|s| s.largest += 1), Err(CapViolation::FileBytes));
        assert_eq!(over(|s| s.bytes += 1), Err(CapViolation::TotalBytes));
        assert_eq!(over(|s| s.max_depth += 1), Err(CapViolation::Depth));
    }

    #[test]
    fn confirmation_starts_above_two_mib_or_three_hundred_files() {
        let c = TreeCaps::D58;
        let s = |files, bytes| TreeStats {
            files,
            bytes,
            largest: 0,
            max_depth: 0,
        };
        assert!(!c.needs_confirmation(&s(300, 2 * 1024 * 1024)));
        assert!(c.needs_confirmation(&s(301, 0)));
        assert!(c.needs_confirmation(&s(1, 2 * 1024 * 1024 + 1)));
    }

    #[test]
    fn names_follow_the_windows_rules() {
        for ok in ["skill-a", "my_skill", "a.b", "Ünï"] {
            assert!(folder_name_ok(ok), "{ok}");
        }
        for bad in [
            "",
            ".",
            "..",
            ".hidden",
            ".ams-stage",
            "a/b",
            "a\\b",
            "c:x",
            "con",
            "NUL",
            "com1",
            "LPT9",
            "aux.txt",
            "a.",
            "a ",
            "a*b",
            "a?b",
            "a<b",
            "x\u{1}",
        ] {
            assert!(!folder_name_ok(bad), "{bad:?}");
        }
        assert!(segment_ok("com0"), "com0 is not a device name");
        assert!(!folder_name_ok(&"x".repeat(101)));
    }

    #[test]
    fn relative_paths_refuse_traversal_absolute_and_drive_forms() {
        assert!(rel_ok("SKILL.md"));
        assert!(rel_ok("a/b/c.txt"));
        for bad in [
            "", "/a", "a//b", "../a", "a/../b", "a/./b", "C:/a", "a\\b", "a/", "nul/x",
        ] {
            assert!(!rel_ok(bad), "{bad:?}");
        }
        assert_eq!(rel_depth("SKILL.md"), 0);
        assert_eq!(rel_depth("a/b/c.md"), 2);
    }

    #[test]
    fn a_candidate_needs_valid_distinct_paths_and_reports_its_manifest() {
        assert!(
            !CandidateTree::new(vec![("a.md".to_owned(), vec![])])
                .unwrap()
                .has_manifest("SKILL.md")
        );
        assert!(tree(&[("SKILL.md", "x")]).has_manifest("SKILL.md"));
        assert!(CandidateTree::restoring(Vec::new()).unwrap().is_empty());
        assert_eq!(
            CandidateTree::new(Vec::new()).unwrap_err(),
            TreeError::Empty
        );
        assert_eq!(
            CandidateTree::new(vec![
                ("SKILL.md".to_owned(), vec![]),
                ("../x".to_owned(), vec![])
            ])
            .unwrap_err(),
            TreeError::BadPath
        );
        assert_eq!(
            CandidateTree::new(vec![
                ("SKILL.md".to_owned(), vec![]),
                ("a.md".to_owned(), vec![]),
                ("A.md".to_owned(), vec![])
            ])
            .unwrap_err(),
            TreeError::CaseCollision
        );
    }

    #[test]
    fn the_tree_digest_changes_with_any_byte_name_or_file() {
        let base = tree(&[("SKILL.md", "x"), ("a/b.txt", "y")]);
        let d = base.fp().digest();
        assert_eq!(
            d,
            tree(&[("a/b.txt", "y"), ("SKILL.md", "x")]).fp().digest()
        );
        for other in [
            tree(&[("SKILL.md", "x"), ("a/b.txt", "z")]),
            tree(&[("SKILL.md", "x"), ("a/c.txt", "y")]),
            tree(&[("SKILL.md", "x")]),
        ] {
            assert_ne!(d, other.fp().digest());
        }
    }

    #[test]
    fn the_diff_lists_every_add_change_and_remove_and_nothing_else() {
        let before =
            TreeState::Present(tree(&[("SKILL.md", "1"), ("keep.md", "k"), ("old.md", "o")]).fp());
        let after = TreeState::Present(
            tree(&[("SKILL.md", "2"), ("keep.md", "k"), ("new/n.md", "n")]).fp(),
        );
        let d = diff_trees(&before, &after);
        let kinds: Vec<_> = d.iter().map(|c| (c.rel.as_str(), c.kind)).collect();
        assert_eq!(
            kinds,
            vec![
                ("SKILL.md", FileChangeKind::Change),
                ("new/n.md", FileChangeKind::Add),
                ("old.md", FileChangeKind::Remove)
            ]
        );
        assert_eq!(diff_trees(&before, &before), Vec::new());
        assert_eq!(diff_trees(&TreeState::Absent, &after).len(), 3);
        assert_eq!(diff_trees(&before, &TreeState::Absent).len(), 3);
    }

    #[test]
    fn debug_forms_print_counts_and_digests_and_no_content() {
        let t = tree(&[("SKILL.md", "very secret words")]);
        assert!(!format!("{t:?}").contains("secret"));
        assert!(!format!("{:?}", TreeState::Present(t.fp())).contains("secret"));
    }
}
