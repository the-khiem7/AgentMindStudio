//! Adapter contract (SPK-5).
//!
//! Design points (see docs/spikes/spk-05-adapter-contract):
//! * Read, plan and apply are three separate traits. An adapter implements the ones its rows allow.
//! * All traits are dyn-compatible: `&self`, no generics, no `async fn`, no associated types.
//! * Inputs are owned or borrowed immutable bytes plus an injected `EnvSnapshot`. No `Path`, no handle.
//! * Output is data. The core service alone performs snapshot, recheck, atomic replace and audit.
#![forbid(unsafe_code)]

pub mod capability;
pub mod compat;
pub mod error;
pub mod frontmatter;
pub mod markdown;
pub mod mcpjson;
pub mod model;
pub mod text;
pub mod tokens;
pub mod verify;

use error::AdapterError;
use model::{
    AdapterDescriptor, Candidate, ObservationSet, PlanOutput, PlanRequest, ReadOutput, Verification,
};

/// Contract version. Minor is additive, major is breaking (AMS-D11).
/// The registry accepts an adapter when `adapter.major == HOST.major && adapter.minor <= HOST.minor`.
pub const CONTRACT_VERSION: ContractVersion = ContractVersion { major: 1, minor: 0 };

#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize,
)]
pub struct ContractVersion {
    pub major: u16,
    pub minor: u16,
}

impl ContractVersion {
    /// True when a host speaking `self` can load an adapter built for `adapter`.
    pub const fn accepts(self, adapter: ContractVersion) -> bool {
        self.major == adapter.major && adapter.minor <= self.minor
    }
}

/// Capability 1: parse and normalize. Pure, deterministic, total (never panics on any bytes).
pub trait Reader: Send + Sync {
    /// `obs` holds every source the descriptor declared for this adapter, already read by core
    /// under the bounded-read rules (INV-23 to INV-25). A malformed source yields a parse state
    /// and a safe warning in `ReadOutput`, not an `Err` (TST-9, TST-37). `Err` is for contract faults.
    fn read(&self, obs: &ObservationSet) -> Result<ReadOutput, AdapterError>;

    /// Optional second phase for sources the adapter can only name after reading (for example a
    /// Kilo `instructions` glob). Core resolves the follow-ups with its own bounded discovery and
    /// calls `read_followup`. Depth is capped by core (proposal: 2).
    fn read_followup(
        &self,
        _first: &ReadOutput,
        _more: &ObservationSet,
    ) -> Result<ReadOutput, AdapterError> {
        Ok(ReadOutput::default())
    }
}

/// Capability 2: turn a user intent into a declarative plan. Pure.
pub trait Planner: Send + Sync {
    fn plan(&self, req: &PlanRequest<'_>) -> Result<PlanOutput, AdapterError>;
}

/// Capability 3: render candidate bytes for a plan, and re-check them after the write.
/// "Apply" here never touches a disk. Core writes `Candidate` through the transaction service.
pub trait Applier: Send + Sync {
    fn apply(&self, plan: &PlanOutput, base: &ObservationSet) -> Result<Candidate, AdapterError>;

    /// Post-write check (pipeline step "reparse"). Receives the bytes core read back.
    fn verify(
        &self,
        plan: &PlanOutput,
        reread: &ObservationSet,
    ) -> Result<Verification, AdapterError>;
}

/// What an adapter crate exports. The three optional parts mirror the capability rows:
/// a row that declares `write` is only valid when `planner` and `applier` are present
/// (checked by `ams_registry::validate`).
pub struct AdapterEntry {
    pub descriptor: AdapterDescriptor,
    /// Override-variable tokens this adapter declares (`$CODEX_HOME`, `$KIRO_HOME`, ...).
    pub tokens: Vec<tokens::TokenDef>,
    pub reader: Option<Box<dyn Reader>>,
    pub planner: Option<Box<dyn Planner>>,
    pub applier: Option<Box<dyn Applier>>,
}

impl std::fmt::Debug for AdapterEntry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AdapterEntry")
            .field("descriptor", &self.descriptor)
            .field("tokens", &self.tokens.len())
            .field("reader", &self.reader.is_some())
            .field("planner", &self.planner.is_some())
            .field("applier", &self.applier.is_some())
            .finish()
    }
}

/// Every adapter crate exposes exactly one function with this signature. The aggregation crate
/// (the only place that names clients) collects them into a registry.
pub type RegisterFn = fn() -> AdapterEntry;

// Compile-time proof that the traits stay dyn-compatible. If someone adds a generic method or an
// `async fn`, this stops compiling.
const _: fn(&dyn Reader, &dyn Planner, &dyn Applier) = |_, _, _| {};
