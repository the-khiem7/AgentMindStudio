//! The skills command center of Phase 4, pure part (AMS-D51, AMS-D58 to AMS-D62, AMS-D68, AMS-D99 to
//! AMS-D102): the command allowlist, the failure taxonomy, the typed parsers of the runner output, the
//! redactor for every message that leaves the gateway, the package gate and the conversion of a staged
//! result into a reviewed folder plan. The runner itself, the staging folder and the disk reads are in
//! `ams-platform`; this module reaches them through the `SkillsRunnerPort`.

pub mod command;
pub mod failure;
pub mod gate;
pub mod parse;
pub mod port;
pub mod redact;
pub mod service;

/// The service contract and the view models of the skills command center, re-exported so the platform tests and the
/// application wiring reach them through the core without another layer edge.
pub use ams_service_api as service_api;
pub use ams_view as view;
