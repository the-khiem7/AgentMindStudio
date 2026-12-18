//! Application services and ports: scan, inventory, compare, plan, apply, restore and diagnostics
//! orchestration over the domain, the adapters and the platform ports. The traits of the ports and their
//! in-memory fakes live here (`ports`, `process`, `mode`); the Windows implementations live in
//! `ams-platform`. Pure: no filesystem, process, environment or network access.
#![forbid(unsafe_code)]

pub mod analysis;
pub mod conflict;
pub mod diff;
pub mod drift;
pub mod engine;
pub mod envelope;
pub mod error;
pub mod fingerprint;
pub mod folder;
pub mod folderfakes;
pub mod folderports;
pub mod inventory;
pub mod link;
pub mod mode;
pub mod ops;
pub mod plan;
pub mod ports;
pub mod present;
pub mod process;
pub mod rawedit;
pub mod redact;
pub mod reload;
pub mod retention;
pub mod scan;
pub mod service;
pub mod setup;
pub mod skills;
pub mod snapshot;
pub mod tree;
pub mod txfakes;
pub mod txports;
pub mod versions;
