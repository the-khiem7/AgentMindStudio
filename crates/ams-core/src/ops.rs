//! The operation vocabulary as a closed type, ids, file fingerprints and the operation state
//! machine of introduction 3.7. Pure data and rules; no effect.

use ams_adapter_api::capability::Operation as CapOperation;
use sha2::{Digest, Sha256};

/// The seven domain operations of introduction 3.6 and nothing else (AMS-Q49). Create and
/// duplicate are `AddBinding`; edit and enable are `UpdateBinding`; export is not an operation.
/// Raw Config is not an operation: it is `PlanKind::RawEdit`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Operation {
    AddBinding,
    UpdateBinding,
    DisableBinding,
    RemoveBinding,
    /// Typed, refused with a stable code until the content-reference store of Phase 4.
    UninstallContent,
    /// An explicit multi-target fan-out of `RemoveBinding`; every target is listed in the plan.
    RemoveEverywhere,
    RestoreSnapshot,
}

impl Operation {
    pub const ALL: [Operation; 7] = [
        Operation::AddBinding,
        Operation::UpdateBinding,
        Operation::DisableBinding,
        Operation::RemoveBinding,
        Operation::UninstallContent,
        Operation::RemoveEverywhere,
        Operation::RestoreSnapshot,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Operation::AddBinding => "Add binding",
            Operation::UpdateBinding => "Update binding",
            Operation::DisableBinding => "Disable binding",
            Operation::RemoveBinding => "Remove binding",
            Operation::UninstallContent => "Uninstall content",
            Operation::RemoveEverywhere => "Remove everywhere",
            Operation::RestoreSnapshot => "Restore snapshot",
        }
    }

    /// The capability-row operation that must be declared for this operation to be writable.
    /// `None` for an operation that no adapter row can declare yet.
    pub const fn capability(self) -> Option<CapOperation> {
        match self {
            Operation::AddBinding => Some(CapOperation::AddBinding),
            Operation::UpdateBinding => Some(CapOperation::UpdateBinding),
            Operation::DisableBinding => Some(CapOperation::DisableBinding),
            Operation::RemoveBinding | Operation::RemoveEverywhere => {
                Some(CapOperation::RemoveBinding)
            }
            Operation::RestoreSnapshot => Some(CapOperation::RestoreSnapshot),
            Operation::UninstallContent => None,
        }
    }
}

/// What a plan is for. Raw Config runs the same pipeline as a domain operation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PlanKind {
    Domain(Operation),
    RawEdit,
}

impl PlanKind {
    pub const fn label(self) -> &'static str {
        match self {
            PlanKind::Domain(o) => o.label(),
            PlanKind::RawEdit => "Raw Config edit",
        }
    }
}

macro_rules! id {
    ($n:ident) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub struct $n(pub u64);
    };
}
id!(PlanId);
id!(OperationId);
id!(SnapshotId);

/// Single-use confirmation minted when the review is shown (INV-2, INV-3).
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct ConfirmToken(pub u128);

impl std::fmt::Debug for ConfirmToken {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ConfirmToken(..)")
    }
}

/// The resolved path of one writable file, as the platform layer names it. Opaque to the engine.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TargetPath(pub String);

/// Fingerprint of a file: its length and SHA-256. A plan is valid only for the fingerprints it was
/// made from (INV-26).
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum FileFp {
    Absent,
    Present { len: u64, sha256: [u8; 32] },
}

impl FileFp {
    pub fn of(bytes: &[u8]) -> Self {
        FileFp::Present {
            len: bytes.len() as u64,
            sha256: Sha256::digest(bytes).into(),
        }
    }

    /// Twelve lower-case hex digits for the review; `absent` when the file does not exist.
    pub fn short(&self) -> String {
        match self {
            FileFp::Absent => "absent".to_owned(),
            FileFp::Present { sha256, .. } => crate::snapshot::hex(&sha256[..6]),
        }
    }
}

impl std::fmt::Debug for FileFp {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "FileFp({})", self.short())
    }
}

/// States of one operation (introduction 3.7).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum OpState {
    Planned,
    Confirmed,
    Snapshotting,
    Applying,
    Verifying,
    Succeeded,
    Failed,
    RecoveryRequired,
    Recovering,
    Recovered,
    PartialRecovery,
}

impl OpState {
    /// Terminal states cannot transition.
    pub const fn is_terminal(self) -> bool {
        matches!(
            self,
            OpState::Succeeded | OpState::Failed | OpState::Recovered | OpState::PartialRecovery
        )
    }

    /// Filesystem side effects may have begun: a start-up that finds the operation here marks it
    /// `RecoveryRequired`. `Planned` and `Confirmed` are not flagged.
    pub const fn is_interrupted_when_found(self) -> bool {
        matches!(
            self,
            OpState::Snapshotting | OpState::Applying | OpState::Verifying | OpState::Recovering
        )
    }

    /// The transition table. Normal path: planned, confirmed, snapshotting, applying, verifying,
    /// succeeded. Any non-terminal state may go to failed. A run that fails after side effects
    /// began goes to `Recovering` in the same process; a start-up that finds one interrupted goes
    /// to `RecoveryRequired` first. Recovery ends in recovered, partial recovery or failed.
    pub fn can_go(self, to: OpState) -> bool {
        use OpState::*;
        if self.is_terminal() {
            return false;
        }
        if to == Failed {
            return true;
        }
        matches!(
            (self, to),
            (Planned, Confirmed)
                | (Confirmed, Snapshotting)
                | (Confirmed, Succeeded) // idempotent reapply: nothing to do
                | (Snapshotting, Applying)
                | (Applying, Verifying)
                | (Verifying, Succeeded)
                | (Snapshotting | Applying | Verifying, Recovering)
                | (Snapshotting | Applying | Verifying | Recovering, RecoveryRequired)
                | (RecoveryRequired, Recovering)
                | (Recovering, Recovered)
                | (Recovering, PartialRecovery)
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_vocabulary_is_closed_at_seven_and_only_the_known_ones_have_a_capability() {
        assert_eq!(Operation::ALL.len(), 7);
        let without: Vec<_> = Operation::ALL
            .iter()
            .filter(|o| o.capability().is_none())
            .collect();
        assert_eq!(without, vec![&Operation::UninstallContent]);
    }

    #[test]
    fn terminal_states_never_transition() {
        for s in [
            OpState::Succeeded,
            OpState::Failed,
            OpState::Recovered,
            OpState::PartialRecovery,
        ] {
            for t in [
                OpState::Planned,
                OpState::Confirmed,
                OpState::Failed,
                OpState::Recovering,
            ] {
                assert!(!s.can_go(t), "{s:?} -> {t:?}");
            }
        }
    }

    #[test]
    fn the_normal_path_and_the_recovery_path_are_legal_and_shortcuts_are_not() {
        use OpState::*;
        for w in [
            [Planned, Confirmed],
            [Confirmed, Snapshotting],
            [Snapshotting, Applying],
            [Applying, Verifying],
            [Verifying, Succeeded],
            [Applying, RecoveryRequired],
            [RecoveryRequired, Recovering],
            [Recovering, Recovered],
            [Recovering, PartialRecovery],
        ] {
            assert!(w[0].can_go(w[1]), "{w:?}");
        }
        for w in [
            [Planned, Applying],
            [Confirmed, Applying],
            [Planned, Succeeded],
            [Snapshotting, Succeeded],
            [Applying, Succeeded],
            [RecoveryRequired, Recovered],
        ] {
            assert!(!w[0].can_go(w[1]), "{w:?}");
        }
        for s in [
            Planned,
            Confirmed,
            Snapshotting,
            Applying,
            Verifying,
            RecoveryRequired,
            Recovering,
        ] {
            assert!(s.can_go(Failed));
        }
    }

    #[test]
    fn only_states_with_side_effects_are_flagged_at_start_up() {
        use OpState::*;
        assert!(!Planned.is_interrupted_when_found());
        assert!(!Confirmed.is_interrupted_when_found());
        for s in [Snapshotting, Applying, Verifying, Recovering] {
            assert!(s.is_interrupted_when_found());
        }
    }

    #[test]
    fn a_fingerprint_debug_form_is_short_and_has_no_content() {
        let f = FileFp::of(b"secret-looking text");
        let s = format!("{f:?}");
        assert!(!s.contains("secret"));
        assert_eq!(FileFp::Absent.short(), "absent");
    }
}
