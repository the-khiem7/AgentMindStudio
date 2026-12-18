//! View layer: what may cross from the service thread to the UI thread.
//! Rules: owned data, `Send + 'static`, already redacted and formatted, opaque ids instead of paths
//! or domain entities. Nothing here derives `Serialize` for client-derived text; see `SafeText`.
#![forbid(unsafe_code)]

mod phase3;
mod read;
mod setup;
mod skills;
mod write;
pub use phase3::*;
pub use read::*;
pub use setup::*;
pub use skills::*;
pub use write::*;

/// Opaque handles. The UI echoes them back; it cannot build or interpret them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ItemKey(pub u64);
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PlanId(pub u64);
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct OpId(pub u64);

/// Text that passed the central redactor (AMS-Q30, INV-18). Constructible only inside the
/// redaction component through `pub(crate)`-style sealing; kept as a public newtype until the redaction component seals the constructor.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SafeText(String);
impl SafeText {
    pub fn as_str(&self) -> &str {
        &self.0
    }
    /// Fixed catalogue text written in the product source (labels, sentences). Never client data.
    pub fn from_catalogue(s: &'static str) -> Self {
        Self(s.to_owned())
    }
    #[doc(hidden)]
    pub fn __from_redactor(s: String) -> Self {
        Self(s)
    }
    /// Composes text out of redacted texts, fixed catalogue words and numbers. The result holds nothing
    /// that was not already safe, so a screen can build a sentence without a way around the redactor.
    pub fn compose(parts: &[SafePart<'_>]) -> Self {
        let mut s = String::new();
        for p in parts {
            match p {
                SafePart::Text(t) => s.push_str(t.as_str()),
                SafePart::Words(w) => s.push_str(w),
                SafePart::Number(n) => s.push_str(&n.to_string()),
            }
        }
        Self(s)
    }
}

/// One piece of [`SafeText::compose`].
#[derive(Clone, Copy, Debug)]
pub enum SafePart<'a> {
    /// A text that already passed the redactor.
    Text(&'a SafeText),
    /// Fixed catalogue words written in the product source.
    Words(&'static str),
    Number(u64),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Badge {
    Present,
    Missing,
    LinkedAlias,
    Conflict,
    Incompatible,
    IntentionalOverride,
} // TST-55: six states

#[derive(Clone, Debug)]
pub struct InventoryRow {
    pub key: ItemKey,
    pub name: SafeText,
    pub client_label: SafeText,
    pub source_display: SafeText, // tokenized path such as `$HOME/...`, never a resolved user path
    pub badge: Badge,
    pub badge_text: SafeText, // icon plus text plus accessible name come from this (TST-55)
    pub credential_note: Option<SafeText>, // "bindings differ, values redacted"
}

#[derive(Clone, Debug)]
pub struct InventoryView {
    pub generation: u64,
    pub rows: std::sync::Arc<[InventoryRow]>,
}

/// Four-part actionable error (INV-15). The code comes from the catalogue, the rest is catalogue text.
#[derive(Clone, Debug)]
pub struct UserFacingError {
    pub code: &'static str, // "AMS-ADP-012"
    pub what_failed: SafeText,
    pub what_was_protected: SafeText,
    pub cause: Option<SafeText>,
    pub next_action: SafeText,
}

#[derive(Clone, Debug)]
pub struct PlanView {
    pub plan: PlanId,
    pub paths: Vec<SafeText>,
    pub diff_lines: Vec<DiffLine>, // redacted before building (AMS-Q24)
    pub snapshot_note: SafeText,
    pub rollback_note: SafeText,
    pub warnings: Vec<SafeText>,
    /// Minted by the service when the review is shown. Apply without it is rejected, so a UI bug
    /// cannot skip dry-run and confirmation (INV-2, INV-3).
    pub confirm_token: ConfirmToken,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ConfirmToken(pub u128);
#[derive(Clone, Debug)]
pub struct DiffLine {
    pub mark: DiffMark,
    pub text: SafeText,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DiffMark {
    Context,
    Added,
    Removed,
    Redacted,
}
