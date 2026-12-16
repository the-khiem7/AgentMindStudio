//! Custom paths added by the user (AMS-D3: explicit custom global roots, never a drive scan).
//! A custom path is one more root of one adapter: the adapter's sources are resolved under it as
//! if it were that client's user root, and its artifacts form a separate, closer layer. The
//! registry checks the text only; the platform layer decides whether the folder can be read.
use crate::Registry;
use ams_adapter_api::model::AdapterId;
use ams_adapter_api::tokens::{TokenError, dedupe_key, normalize_abs};
use thiserror::Error;

/// Longest label shown for a custom path.
pub const LABEL_MAX: usize = 64;

/// Why a custom path was refused. No variant carries the path text.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
pub enum CustomPathError {
    #[error("AMS-REG-001 no adapter is registered under that id")]
    UnknownAdapter,
    #[error("AMS-REG-002 the path is not an absolute Windows path")]
    NotAbsolute,
    #[error("AMS-REG-003 the path contains `..`")]
    EscapesRoot,
    #[error("AMS-REG-004 the path contains a reserved name")]
    ReservedName,
    #[error("AMS-REG-005 the path is already added for this adapter")]
    Duplicate,
    #[error("AMS-REG-006 the label is empty or longer than 64 characters")]
    BadLabel,
}

impl CustomPathError {
    /// The stable code, `AMS-REG-NNN`.
    pub const fn code(self) -> &'static str {
        match self {
            Self::UnknownAdapter => "AMS-REG-001",
            Self::NotAbsolute => "AMS-REG-002",
            Self::EscapesRoot => "AMS-REG-003",
            Self::ReservedName => "AMS-REG-004",
            Self::Duplicate => "AMS-REG-005",
            Self::BadLabel => "AMS-REG-006",
        }
    }
}

/// One user-added root of one adapter.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CustomPath {
    pub adapter: AdapterId,
    /// Normalized absolute path (lexical normalization only).
    pub root: String,
    pub label: String,
}

/// The user's custom paths, in the order they were added (later ones are closer layers).
#[derive(Clone, Debug, Default)]
pub struct CustomPaths {
    items: Vec<CustomPath>,
}

impl CustomPaths {
    pub fn new() -> Self {
        Self::default()
    }

    /// Validates and adds a path. Nothing is read from disk.
    pub fn add(
        &mut self,
        registry: &Registry,
        adapter: &str,
        path: &str,
        label: &str,
    ) -> Result<&CustomPath, CustomPathError> {
        let adapter = AdapterId(adapter.to_owned());
        if registry.adapter(&adapter).is_none() {
            return Err(CustomPathError::UnknownAdapter);
        }
        let label = label.trim();
        if label.is_empty() || label.chars().count() > LABEL_MAX {
            return Err(CustomPathError::BadLabel);
        }
        let root = normalize_abs(path).map_err(|e| match e {
            TokenError::EscapesRoot => CustomPathError::EscapesRoot,
            TokenError::ReservedName => CustomPathError::ReservedName,
            _ => CustomPathError::NotAbsolute,
        })?;
        let key = dedupe_key(&root);
        if self
            .items
            .iter()
            .any(|c| c.adapter == adapter && dedupe_key(&c.root) == key)
        {
            return Err(CustomPathError::Duplicate);
        }
        self.items.push(CustomPath {
            adapter,
            root,
            label: label.to_owned(),
        });
        Ok(&self.items[self.items.len() - 1])
    }

    /// Removes a path (same normalization and case rule as `add`); true when one was removed.
    pub fn remove(&mut self, adapter: &str, path: &str) -> bool {
        let Ok(root) = normalize_abs(path) else {
            return false;
        };
        let key = dedupe_key(&root);
        let before = self.items.len();
        self.items
            .retain(|c| !(c.adapter.0 == adapter && dedupe_key(&c.root) == key));
        self.items.len() != before
    }

    pub fn iter(&self) -> impl Iterator<Item = &CustomPath> {
        self.items.iter()
    }

    pub fn as_slice(&self) -> &[CustomPath] {
        &self.items
    }
}
