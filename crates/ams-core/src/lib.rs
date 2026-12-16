//! Application services and ports: scan, inventory, compare, plan, apply, restore and diagnostics
//! orchestration over the domain, the adapters and the platform ports. The traits of the ports and their
//! in-memory fakes live here (`ports`, `process`, `mode`); the Windows implementations live in
//! `ams-platform`. Pure: no filesystem, process, environment or network access.
#![forbid(unsafe_code)]

pub mod analysis;
pub mod fingerprint;
pub mod inventory;
pub mod link;
pub mod mode;
pub mod ops;
pub mod ports;
pub mod process;
pub mod redact;
pub mod retention;
pub mod scan;
pub mod snapshot;
pub mod txfakes;
pub mod txports;
