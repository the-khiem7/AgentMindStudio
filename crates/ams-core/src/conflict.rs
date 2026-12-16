//! Conflict actions and lossy-conversion notes (introduction 3.6, AMS-D11).
//!
//! Sync conflict actions: keep target, overwrite target, create renamed copy, merge supported
//! fields, skip. Diff-screen actions: keep both, rename one binding, use the left endpoint in the
//! right, use the right endpoint in the left, link as one logical MCP, keep separate, rename target
//! alias. A name collision is never resolved without an explicit action (business rule 12).

use ams_adapter_api::model::{BindingChange, CredentialRef, McpArtifact, McpArtifactSpec};

use crate::error::EngineError;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ConflictAction {
    KeepTarget,
    OverwriteTarget,
    CreateRenamedCopy { new_name: String },
    MergeSupportedFields,
    Skip,
}

/// What the plan builder does with an add request once the target is known.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AddResolution {
    Add(McpArtifactSpec),
    Update(BindingChange),
    /// Nothing to write: the entry is already as wanted, or the user kept the target or skipped.
    Nothing,
}

fn same_portable(existing: &McpArtifact, spec: &McpArtifactSpec) -> bool {
    existing.transport == spec.transport
        && (spec.enabled.is_none() || existing.enabled == spec.enabled)
}

/// Decides an add request against what the target already holds under that name.
///
/// * No entry of that name: add it (`Skip` still skips).
/// * An entry with the same portable fields: nothing to do, whatever the action (idempotence).
/// * A different entry: the action decides; with no action the answer is `Conflict`.
pub fn resolve_add(
    existing: Option<&McpArtifact>,
    spec: &McpArtifactSpec,
    action: Option<&ConflictAction>,
    name_taken: &dyn Fn(&str) -> bool,
) -> Result<AddResolution, EngineError> {
    if matches!(action, Some(ConflictAction::Skip)) {
        return Ok(AddResolution::Nothing);
    }
    let Some(existing) = existing else {
        if let Some(ConflictAction::CreateRenamedCopy { new_name }) = action {
            return rename(spec, new_name, name_taken);
        }
        return Ok(AddResolution::Add(spec.clone()));
    };
    if same_portable(existing, spec) {
        return Ok(AddResolution::Nothing);
    }
    match action {
        None => Err(EngineError::Conflict),
        Some(ConflictAction::KeepTarget | ConflictAction::Skip) => Ok(AddResolution::Nothing),
        Some(ConflictAction::OverwriteTarget) => Ok(AddResolution::Update(BindingChange {
            set_enabled: spec.enabled,
            set_transport: Some(spec.transport.clone()),
        })),
        Some(ConflictAction::CreateRenamedCopy { new_name }) => rename(spec, new_name, name_taken),
        Some(ConflictAction::MergeSupportedFields) => Ok(AddResolution::Update(BindingChange {
            set_transport: (existing.transport != spec.transport).then(|| spec.transport.clone()),
            set_enabled: spec.enabled.filter(|e| existing.enabled != Some(*e)),
        })),
    }
}

fn rename(
    spec: &McpArtifactSpec,
    new_name: &str,
    taken: &dyn Fn(&str) -> bool,
) -> Result<AddResolution, EngineError> {
    if new_name.trim().is_empty() || taken(new_name) {
        return Err(EngineError::Conflict);
    }
    Ok(AddResolution::Add(McpArtifactSpec {
        name: new_name.to_owned(),
        ..spec.clone()
    }))
}

/// What the new entry does not carry from its source. Names only (INV-17).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CarryNote {
    /// Field names of the source the target cannot represent (unknown or client-only fields).
    pub dropped_fields: Vec<String>,
    /// Credential bindings of the source that are not copied (AMS-D6): the user binds their own.
    pub credentials_not_copied: Vec<CredentialRef>,
}

impl CarryNote {
    pub fn from_artifact(a: &McpArtifact) -> Self {
        Self {
            dropped_fields: a.unknown_fields.clone(),
            credentials_not_copied: a.credential_refs.clone(),
        }
    }
}

/// Actions of the diff screens (FLOW-3, FLOW-4, FLOW-5).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DiffAction {
    KeepBoth,
    KeepSeparate,
    /// Add a renamed copy; the old entry stays and can be removed by its own reviewed plan.
    RenameOne {
        new_name: String,
    },
    RenameTargetAlias {
        new_name: String,
    },
    UseLeftEndpointInRight,
    UseRightEndpointInLeft,
    /// Metadata only: no native file is rewritten (AMS-D8).
    LinkAsOne,
}

/// The effect of a diff action.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DiffOutcome {
    Nothing,
    /// A change of the right-hand entry, as an update plan.
    UpdateRight(BindingChange),
    UpdateLeft(BindingChange),
    AddRenamedToRight {
        new_name: String,
    },
    AddRenamedToLeft {
        new_name: String,
    },
    /// Records an alias link in the metadata store; no plan, no file.
    LinkAliases,
}

pub fn diff_outcome(left: &McpArtifact, right: &McpArtifact, action: &DiffAction) -> DiffOutcome {
    match action {
        DiffAction::KeepBoth | DiffAction::KeepSeparate => DiffOutcome::Nothing,
        DiffAction::RenameOne { new_name } => DiffOutcome::AddRenamedToLeft {
            new_name: new_name.clone(),
        },
        DiffAction::RenameTargetAlias { new_name } => DiffOutcome::AddRenamedToRight {
            new_name: new_name.clone(),
        },
        DiffAction::UseLeftEndpointInRight => DiffOutcome::UpdateRight(BindingChange {
            set_transport: Some(left.transport.clone()),
            set_enabled: None,
        }),
        DiffAction::UseRightEndpointInLeft => DiffOutcome::UpdateLeft(BindingChange {
            set_transport: Some(right.transport.clone()),
            set_enabled: None,
        }),
        DiffAction::LinkAsOne => DiffOutcome::LinkAliases,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ams_adapter_api::model::{NativePointer, SourceId, Transport};

    fn art(name: &str, url: &str, enabled: Option<bool>) -> McpArtifact {
        McpArtifact {
            name: name.into(),
            source: SourceId("s".into()),
            pointer: NativePointer(format!("mcp.{name}")),
            entry: String::new(),
            transport: Transport::Remote { url: url.into() },
            enabled,
            credential_refs: vec![],
            unknown_fields: vec![],
        }
    }
    fn spec(name: &str, url: &str) -> McpArtifactSpec {
        McpArtifactSpec {
            name: name.into(),
            transport: Transport::Remote { url: url.into() },
            enabled: None,
        }
    }
    const FREE: &dyn Fn(&str) -> bool = &|_| false;

    #[test]
    fn a_new_name_is_added_and_the_same_entry_is_nothing() {
        let s = spec("docs", "https://a.example/");
        assert_eq!(
            resolve_add(None, &s, None, FREE).unwrap(),
            AddResolution::Add(s.clone())
        );
        let e = art("docs", "https://a.example/", Some(true));
        assert_eq!(
            resolve_add(Some(&e), &s, None, FREE).unwrap(),
            AddResolution::Nothing
        );
    }

    #[test]
    fn a_different_entry_under_the_same_name_needs_an_explicit_action() {
        let s = spec("docs", "https://b.example/");
        let e = art("docs", "https://a.example/", None);
        assert!(matches!(
            resolve_add(Some(&e), &s, None, FREE),
            Err(EngineError::Conflict)
        ));
        assert_eq!(
            resolve_add(Some(&e), &s, Some(&ConflictAction::KeepTarget), FREE).unwrap(),
            AddResolution::Nothing
        );
        assert_eq!(
            resolve_add(Some(&e), &s, Some(&ConflictAction::Skip), FREE).unwrap(),
            AddResolution::Nothing
        );
        match resolve_add(Some(&e), &s, Some(&ConflictAction::OverwriteTarget), FREE).unwrap() {
            AddResolution::Update(c) => assert_eq!(c.set_transport, Some(s.transport.clone())),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn a_renamed_copy_needs_a_free_name() {
        let s = spec("docs", "https://b.example/");
        let e = art("docs", "https://a.example/", None);
        let act = ConflictAction::CreateRenamedCopy {
            new_name: "docs-2".into(),
        };
        match resolve_add(Some(&e), &s, Some(&act), FREE).unwrap() {
            AddResolution::Add(n) => assert_eq!(n.name, "docs-2"),
            other => panic!("{other:?}"),
        }
        let taken: &dyn Fn(&str) -> bool = &|n| n == "docs-2";
        assert!(resolve_add(Some(&e), &s, Some(&act), taken).is_err());
    }

    #[test]
    fn merge_changes_only_the_fields_that_differ() {
        let mut s = spec("docs", "https://a.example/");
        s.enabled = Some(true);
        let e = art("docs", "https://a.example/", Some(false));
        match resolve_add(
            Some(&e),
            &s,
            Some(&ConflictAction::MergeSupportedFields),
            FREE,
        )
        .unwrap()
        {
            AddResolution::Update(c) => {
                assert_eq!(c.set_transport, None);
                assert_eq!(c.set_enabled, Some(true));
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn link_as_one_writes_no_file() {
        let l = art("a", "https://x/", None);
        let r = art("b", "https://x/", None);
        assert_eq!(
            diff_outcome(&l, &r, &DiffAction::LinkAsOne),
            DiffOutcome::LinkAliases
        );
        assert_eq!(
            diff_outcome(&l, &r, &DiffAction::KeepBoth),
            DiffOutcome::Nothing
        );
    }

    #[test]
    fn using_one_endpoint_in_the_other_is_an_update_of_the_transport_only() {
        let l = art("a", "https://left/", None);
        let r = art("a", "https://right/", None);
        match diff_outcome(&l, &r, &DiffAction::UseLeftEndpointInRight) {
            DiffOutcome::UpdateRight(c) => {
                assert_eq!(c.set_transport, Some(l.transport.clone()));
                assert_eq!(c.set_enabled, None);
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn the_carry_note_lists_names_and_never_values() {
        let mut a = art("a", "https://x/", None);
        a.unknown_fields = vec!["startup_timeout_sec".into()];
        let n = CarryNote::from_artifact(&a);
        assert_eq!(n.dropped_fields, vec!["startup_timeout_sec".to_owned()]);
    }
}
