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
