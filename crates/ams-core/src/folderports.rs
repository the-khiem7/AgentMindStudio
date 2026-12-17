//! Port of the folder writes (AMS-D82 extended): resolving a declared skill root, observing one
//! skill folder as a tree, and the staged write that installs, updates or removes it. The trait and
//! its in-memory fake (`folderfakes`) live here; the Windows implementation is in `ams-platform`.
//!
//! A port never carries a secret as such: the bytes are skill files, and no error, record or log
//! line holds them. Every error is a closed enum with a stable `AMS-PRT-NNN` code (INV-13).

use ams_adapter_api::model::{AdapterId, ScopeKind, SourceId, SurfaceId};
use thiserror::Error;

use crate::ops::{OperationId, TargetPath};
use crate::tree::{CandidateTree, CapViolation, TreeCaps, TreeFp, TreeState};
use crate::txports::PortFailure;

/// One skill folder: the declared skill root and the folder name below it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FolderTarget {
    pub root: TargetPath,
    pub name: String,
}

impl FolderTarget {
    /// The path of the folder itself.
    pub fn folder(&self) -> TargetPath {
        TargetPath(format!(
            "{}\\{}",
            self.root.0.trim_end_matches('\\'),
            self.name
        ))
    }

    /// The path of one file of the folder, from its `/` relative path.
    pub fn file(&self, rel: &str) -> TargetPath {
        TargetPath(format!("{}\\{}", self.folder().0, rel.replace('/', "\\")))
    }

    /// The relative path of a file target of this folder, or `None` for any other path.
    pub fn rel_of(&self, file: &TargetPath) -> Option<String> {
        let prefix = format!("{}\\", self.folder().0);
        let head = file.0.get(..prefix.len())?;
        head.eq_ignore_ascii_case(&prefix)
            .then(|| file.0[prefix.len()..].replace('\\', "/"))
    }
}

/// A skill root the adapter declares, resolved against the session environment.
#[derive(Clone, Debug)]
pub struct ResolvedRoot {
    pub source: SourceId,
    pub root: TargetPath,
    /// Tokenized path for display, such as `$KIRO_HOME/skills`.
    pub display: String,
    pub scope: ScopeKind,
    /// The root or a folder above it is a link or reparse point: never written (AMS-D38).
    pub linked: bool,
    /// The root exists as a folder. AMS creates no skill root.
    pub exists: bool,
    /// Every surface that reads the root (INV-12, INV-36).
    pub surfaces: Vec<SurfaceId>,
}

/// What exists at the place of one skill folder.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FolderKind {
    Absent,
    Folder,
    /// A file, or something else that is not a folder, has the name.
    NotAFolder,
}

/// One skill folder observed as a tree of files with a fingerprint per file.
#[derive(Clone, Debug)]
pub struct FolderObservation {
    pub kind: FolderKind,
    /// The files, with length and SHA-256 each. Empty unless `kind` is `Folder`.
    pub tree: TreeFp,
    /// Relative paths of links found inside the folder (junctions, symbolic links and any other
    /// reparse point), recorded and never followed (AMS-D38).
    pub links: Vec<String>,
    /// The folder itself, or a folder above it, is a link or reparse point.
    pub linked: bool,
    /// The folder passes a cap of the package rules: the observation stopped there and `tree` is
    /// partial.
    pub cap: Option<CapViolation>,
}

impl FolderObservation {
    pub fn absent() -> Self {
        Self {
            kind: FolderKind::Absent,
            tree: TreeFp::new(),
            links: Vec::new(),
            linked: false,
            cap: None,
        }
    }

    /// The state the engine fingerprints: only meaningful for an `Absent` or `Folder` kind.
    pub fn state(&self) -> TreeState {
        match self.kind {
            FolderKind::Folder => TreeState::Present(self.tree.clone()),
            FolderKind::Absent | FolderKind::NotAFolder => TreeState::Absent,
        }
    }
}

/// One guarded folder write.
#[derive(Debug)]
pub struct FolderWriteRequest<'a> {
    pub target: &'a FolderTarget,
    /// The state the folder must still have. The port rechecks it under the lock, again right
    /// before the folder moves, and once more on the old folder after it moved aside (INV-26).
    pub expected: &'a TreeState,
    /// The tree to put in place; `None` removes the folder.
    pub candidate: Option<&'a CandidateTree>,
    pub caps: TreeCaps,
    /// The skill root does not exist and this write creates it: one folder, only when its parent
    /// exists. The port removes it again when the write fails.
    pub create_root: bool,
}

/// Progress inside one folder write, in order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum FolderStage {
    Locked,
    Rechecked,
    /// The new tree is built in the staging folder.
    Staged,
    /// Every staged file was read back and matches the plan.
    StageVerified,
    /// The old folder was renamed away (the old tree kept until the end).
    MovedAside,
    /// The staged folder was renamed into place.
    MovedIn,
    /// The folder in place was read back and matches the plan; the old folder is removed.
    Verified,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
pub enum FolderWriteError {
    #[error("AMS-PRT-020 the folder is locked by another holder")]
    Locked,
    /// The tree differs from the one the plan holds. Nothing changed.
    #[error("AMS-PRT-021 the folder changed after the plan was made")]
    Changed,
    #[error("AMS-PRT-022 the folder, or a file in it, is a link or reparse point")]
    Linked,
    #[error("AMS-PRT-023 a file of the folder is read-only")]
    ReadOnly,
    #[error("AMS-PRT-024 the package passes a cap")]
    Caps(CapViolation),
    #[error("AMS-PRT-025 the skill root does not exist")]
    RootMissing,
    #[error("AMS-PRT-026 a file, not a folder, has the name")]
    NotAFolder,
    #[error("AMS-PRT-027 the folder write failed (os error {0})")]
    Io(i32),
    /// The write failed and the old folder could not be put back. The aside folder is kept.
    #[error("AMS-PRT-028 the old folder could not be put back")]
    NotRestored,
}

/// What `settle` found and did.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Settled {
    /// The folder had been renamed away and was put back.
    pub restored: bool,
    /// Staging and aside folders of earlier runs that were removed.
    pub removed: u32,
}

/// The folder port. The engine calls it again at apply time, so it holds no state between calls.
pub trait FolderPort: Send + Sync {
    /// Resolves one declared skill root and probes it without reading its content.
    fn resolve_root(
        &self,
        adapter: &AdapterId,
        source: &SourceId,
    ) -> Result<ResolvedRoot, PortFailure>;

    /// Observes one skill folder as a tree, under the caps. Links are recorded, never followed.
    fn observe(
        &self,
        target: &FolderTarget,
        caps: &TreeCaps,
    ) -> Result<FolderObservation, PortFailure>;

    /// The staged write: lock, recheck, build the new tree in a staging folder next to the root,
    /// verify it, move the old folder aside, rename the staged folder into place, verify it, then
    /// remove the old folder. A failure at any step leaves the old folder in place or puts it
    /// back. Returns the state of the folder as read back.
    fn write(
        &self,
        req: &FolderWriteRequest<'_>,
        stage: &mut dyn FnMut(FolderStage),
    ) -> Result<TreeState, FolderWriteError>;

    /// After an interruption: puts back a folder that was renamed away and never replaced, and
    /// removes the staging and aside folders of earlier runs of this target. Changes nothing when
    /// the target is in order.
    fn settle(&self, target: &FolderTarget) -> Result<Settled, PortFailure>;

    /// The folder above the skill root exists as a folder, is not a link, and is not itself missing:
    /// the one condition under which an install may create a missing skill root. A port that does
    /// not create roots answers false.
    fn root_parent_exists(&self, _root: &TargetPath) -> bool {
        false
    }

    /// Removes the skill root again when it is an empty folder (a root an install created and a
    /// rollback or recovery gives back). Returns whether a folder was removed; a root that holds
    /// anything stays, and so does a root that is a link.
    fn remove_empty_root(&self, _root: &TargetPath) -> Result<bool, PortFailure> {
        Ok(false)
    }
}

/// The request for a snapshot of one folder: every file as one entry, links recorded.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TreeSnapshotRequest {
    pub operation: OperationId,
    pub target: FolderTarget,
    pub caps: TreeCaps,
}

/// What the snapshot index keeps about a tree snapshot, next to the per-file rows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TreeSnapshotInfo {
    /// The folder path the snapshot was taken from.
    pub folder: TargetPath,
    /// Tree fingerprint of the copied files.
    pub digest: [u8; 32],
    pub files: u64,
    pub bytes: u64,
    /// Relative paths of the links that were recorded and not copied.
    pub links: Vec<String>,
    /// Relative paths of the copied files, in path order.
    pub rels: Vec<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_target_names_its_files_and_maps_them_back() {
        let t = FolderTarget {
            root: TargetPath(r"C:\Users\test\.kiro\skills\".to_owned()),
            name: "s1".to_owned(),
        };
        assert_eq!(t.folder().0, r"C:\Users\test\.kiro\skills\s1");
        let f = t.file("a/b.md");
        assert_eq!(f.0, r"C:\Users\test\.kiro\skills\s1\a\b.md");
        assert_eq!(t.rel_of(&f).as_deref(), Some("a/b.md"));
        assert_eq!(
            t.rel_of(&TargetPath(
                r"c:\users\test\.kiro\skills\S1\x.md".to_owned()
            ))
            .as_deref(),
            Some("x.md")
        );
        assert_eq!(t.rel_of(&TargetPath(r"C:\other\a.md".to_owned())), None);
    }

    #[test]
    fn an_absent_observation_has_the_absent_state() {
        assert_eq!(FolderObservation::absent().state(), TreeState::Absent);
    }
}
