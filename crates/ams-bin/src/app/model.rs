//! Shared pieces of the application service: client identity, opaque keys, text safety and the
//! error catalogue. Everything the service shows passes through `Text`, which applies the central
//! redactor (INV-18); the catalogue texts are fixed sentences that name no path and no value.

use ams_adapter_api::capability::{Confidence as AdapterConfidence, Support};
use ams_adapter_api::model::{AdapterId, ArtifactKind as AdapterKind};
use ams_core::inventory::{Item, ItemKind};
use ams_core::redact::Redactor;
use ams_registry::Registry;
use ams_view::{ClientId, Confidence, ItemKey, SafeText, UserFacingError};

pub(crate) fn adapter_of_client(c: ClientId) -> &'static str {
    match c {
        ClientId::CopilotCli => "copilot-cli",
        ClientId::CopilotVsCode => "copilot-vscode",
        ClientId::Codex => "codex",
        ClientId::Kiro => "kiro",
        ClientId::Kilo => "kilo",
    }
}

/// The clients that read an item, in matrix column order.
pub(crate) fn clients_of(item: &Item) -> Vec<ClientId> {
    ClientId::ALL
        .into_iter()
        .filter(|c| item.adapters.iter().any(|a| a.0 == adapter_of_client(*c)))
        .collect()
}

pub(crate) fn kind_of_view(k: ams_view::ArtifactKind) -> ItemKind {
    match k {
        ams_view::ArtifactKind::Mcp => ItemKind::Mcp,
        ams_view::ArtifactKind::Skill => ItemKind::Skill,
        ams_view::ArtifactKind::Instruction => ItemKind::Instruction,
    }
}

pub(crate) fn view_kind(k: ItemKind) -> ams_view::ArtifactKind {
    match k {
        ItemKind::Mcp => ams_view::ArtifactKind::Mcp,
        ItemKind::Skill => ams_view::ArtifactKind::Skill,
        ItemKind::Instruction => ams_view::ArtifactKind::Instruction,
    }
}

pub(crate) fn adapter_kind(k: ItemKind) -> AdapterKind {
    match k {
        ItemKind::Mcp => AdapterKind::McpServer,
        ItemKind::Skill => AdapterKind::Skill,
        ItemKind::Instruction => AdapterKind::Instruction,
    }
}

pub(crate) const fn kind_index(k: ItemKind) -> u8 {
    match k {
        ItemKind::Mcp => 0,
        ItemKind::Skill => 1,
        ItemKind::Instruction => 2,
    }
}

pub(crate) fn kind_from_index(i: u8) -> Option<ItemKind> {
    Some(match i {
        0 => ItemKind::Mcp,
        1 => ItemKind::Skill,
        2 => ItemKind::Instruction,
        _ => return None,
    })
}

/// Confidence of the view: the adapter's `Compatible` is shown as `unverified`, because the read
/// is not verified against the client itself (decision: the item confidence rule).
pub(crate) fn view_confidence(c: AdapterConfidence) -> Confidence {
    match c {
        AdapterConfidence::Verified => Confidence::Verified,
        AdapterConfidence::Compatible | AdapterConfidence::Unverified => Confidence::Unverified,
        AdapterConfidence::Unknown => Confidence::Unknown,
    }
}

/// The lowest read confidence over every capability row of an adapter that reads `kind`
/// (or any kind when `None`). `Unknown` when the adapter declares no readable row.
pub(crate) fn adapter_confidence(
    registry: &Registry,
    adapter: &str,
    kind: Option<AdapterKind>,
) -> AdapterConfidence {
    let id = AdapterId(adapter.to_owned());
    let Some(entry) = registry.adapter(&id) else {
        return AdapterConfidence::Unknown;
    };
    entry
        .descriptor
        .rows
        .iter()
        .filter(|r| kind.is_none_or(|k| r.artifact == k))
        .filter(|r| matches!(r.read, Support::Supported | Support::ReadOnly))
        .map(|r| r.read_confidence)
        .min_by_key(|c| ams_core::inventory::confidence_rank(*c))
        .unwrap_or(AdapterConfidence::Unknown)
}

/// True when the adapter has a readable row for the artifact kind.
pub(crate) fn adapter_reads(registry: &Registry, adapter: &str, kind: AdapterKind) -> bool {
    registry
        .adapter(&AdapterId(adapter.to_owned()))
        .is_some_and(|e| {
            e.descriptor.rows.iter().any(|r| {
                r.artifact == kind && matches!(r.read, Support::Supported | Support::ReadOnly)
            })
        })
}

// ---------------------------------------------------------------- keys

/// What an opaque `ItemKey` stands for. The generation of the scan is part of the key, so a key
/// of an earlier scan is recognized as stale instead of pointing at another row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Key {
    Layer(u32),
    Item(u32, Option<ClientId>),
    Group(ItemKind, u32),
    Header(ItemKind),
    Folder(u32),
}

pub(crate) fn encode_key(generation: u64, key: Key) -> ItemKey {
    let (tag, sub, n): (u64, u64, u64) = match key {
        Key::Layer(n) => (1, 0, u64::from(n)),
        Key::Item(n, c) => (2, c.map_or(0, |c| c.index() as u64 + 1), u64::from(n)),
        Key::Group(k, n) => (3, u64::from(kind_index(k)), u64::from(n)),
        Key::Header(k) => (4, u64::from(kind_index(k)), 0),
        Key::Folder(n) => (5, 0, u64::from(n)),
    };
    ItemKey(((generation & 0xFFFF) << 48) | (tag << 40) | (sub << 32) | n)
}

pub(crate) fn decode_key(k: ItemKey) -> Option<(u64, Key)> {
    let v = k.0;
    let generation = v >> 48;
    let tag = (v >> 40) & 0xFF;
    let sub = (v >> 32) & 0xFF;
    let n = u32::try_from(v & 0xFFFF_FFFF).ok()?;
    let key = match tag {
        1 => Key::Layer(n),
        2 => Key::Item(
            n,
            match sub {
                0 => None,
                s => Some(*ClientId::ALL.get(usize::try_from(s).ok()?.checked_sub(1)?)?),
            },
        ),
        3 => Key::Group(kind_from_index(u8::try_from(sub).ok()?)?, n),
        4 => Key::Header(kind_from_index(u8::try_from(sub).ok()?)?),
        5 => Key::Folder(n),
        _ => return None,
    };
    Some((generation, key))
}

// ---------------------------------------------------------------- text

/// Applies the central redactor to every string that becomes view text.
#[derive(Debug, Default)]
pub(crate) struct Text {
    pub redactor: Redactor,
}

impl Text {
    pub(crate) fn s(&self, text: &str) -> SafeText {
        SafeText::__from_redactor(self.redactor.redact_text(text).as_str().to_owned())
    }

    /// Fixed catalogue text.
    pub(crate) fn fixed(&self, text: &'static str) -> SafeText {
        SafeText::from_catalogue(text)
    }
}

// ---------------------------------------------------------------- errors

/// The four-part error of the application service. Every text is a fixed sentence: no path, no
/// value and no parser text can enter an error (INV-15, INV-33).
pub(crate) fn user_error(
    code: &'static str,
    what: &'static str,
    cause: Option<&'static str>,
    next: &'static str,
) -> UserFacingError {
    UserFacingError {
        code,
        what_failed: SafeText::from_catalogue(what),
        what_was_protected: SafeText::from_catalogue(
            "Read-only mode. No client file was created or changed.",
        ),
        cause: cause.map(SafeText::from_catalogue),
        next_action: SafeText::from_catalogue(next),
    }
}

pub(crate) fn err_store() -> UserFacingError {
    user_error(
        "AMS-APP-001",
        "AMS could not use its own database.",
        Some("The database file could not be opened or written."),
        "Check that the AMS data folder is writable, then restart AMS.",
    )
}

pub(crate) fn err_scan() -> UserFacingError {
    user_error(
        "AMS-APP-002",
        "AMS could not run the scan.",
        Some("The scan stopped before it could read the known locations."),
        "Rescan. If the problem stays, export the diagnostics and report it.",
    )
}

pub(crate) fn err_stale() -> UserFacingError {
    user_error(
        "AMS-APP-003",
        "This item is no longer in the current scan.",
        Some("The data changed after a new scan."),
        "Go back to the list and open the item again.",
    )
}

pub(crate) fn err_standard_mode() -> UserFacingError {
    user_error(
        "AMS-APP-005",
        "Standard mode is not available in this release.",
        Some("This release reads client settings and never writes them."),
        "Keep read-only mode.",
    )
}

pub(crate) fn err_folder_outside_profile() -> UserFacingError {
    user_error(
        "AMS-APP-006",
        "The folder was not added.",
        Some("In this release a custom folder must be inside your user folder."),
        "Choose a folder below your user folder.",
    )
}

pub(crate) fn err_release_page() -> UserFacingError {
    user_error(
        "AMS-APP-007",
        "The release page could not be opened.",
        Some("There is no release page from a successful check, or the browser did not start."),
        "Check for updates again, then open the page.",
    )
}

pub(crate) fn err_cancelled() -> UserFacingError {
    user_error(
        "AMS-APP-008",
        "The request was cancelled.",
        None,
        "Start it again when you are ready.",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_round_trip_and_carry_their_generation() {
        let cases = [
            Key::Layer(7),
            Key::Item(3, None),
            Key::Item(4_000_000, Some(ClientId::Kilo)),
            Key::Group(ItemKind::Skill, 12),
            Key::Header(ItemKind::Instruction),
            Key::Folder(2),
        ];
        for k in cases {
            let enc = encode_key(5, k);
            assert_eq!(decode_key(enc), Some((5, k)));
            assert_ne!(encode_key(6, k), enc, "a later scan gives another key");
        }
        assert_eq!(decode_key(ItemKey(0)), None);
    }

    #[test]
    fn every_client_names_a_registered_adapter() {
        let registry = crate::build_registry().unwrap();
        for c in ClientId::ALL {
            let id = AdapterId(adapter_of_client(c).to_owned());
            assert!(registry.adapter(&id).is_some(), "{c:?}");
        }
    }

    #[test]
    fn compatible_is_shown_as_unverified() {
        assert_eq!(
            view_confidence(AdapterConfidence::Verified),
            Confidence::Verified
        );
        assert_eq!(
            view_confidence(AdapterConfidence::Compatible),
            Confidence::Unverified
        );
        assert_eq!(
            view_confidence(AdapterConfidence::Unknown),
            Confidence::Unknown
        );
    }
}
