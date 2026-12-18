//! Platform layer, Windows implementation: the only crate that calls the operating system. Holds
//! the real implementations of the ports declared in `ams-core` (bounded filesystem, atomic
//! replace, locks, argument-array process execution, network), the capability roots for read-only
//! scans, the rename fallback with an ACL copy, case-sensitive directory detection and the
//! single-instance module, the proxy choice and update check, the clipboard helper, logging with the
//! panic hook and the diagnostics export. The `windows` crate is used here and nowhere else.

#[allow(unsafe_code)] // Win32 calls and process environment access
pub mod aclswap;
pub mod caps;
#[allow(unsafe_code)] // Win32 calls and process environment access
pub mod casefs;
#[allow(unsafe_code)] // the clipboard sequence number is one Win32 call
pub mod clipboard;
pub mod clockids;
pub mod diag;
#[allow(unsafe_code)] // Win32 calls and process environment access
pub mod filediscover;
pub mod filesnap;
pub mod filewrite;
pub mod folderwrite;
#[allow(unsafe_code)] // Win32 calls and process environment access
pub mod fsx;
pub mod hostenv;
pub mod link;
pub mod logging;
#[allow(unsafe_code)] // Win32 calls and process environment access
pub mod metrics;
pub mod netproxy;
#[allow(unsafe_code)] // Win32 calls and process environment access
#[allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    clippy::print_stdout
)] // test bodies panic when the contract breaks
pub mod port_bodies;
pub mod ports;
#[allow(unsafe_code)] // the version resource and long path calls are Win32
pub mod probe;
#[allow(unsafe_code)] // Win32 calls and process environment access
pub mod proc;
#[allow(unsafe_code)] // Win32 calls and process environment access
pub mod replace;
#[allow(clippy::expect_used, clippy::unwrap_used)]
// scratch folder helper for tests
pub mod sandbox;
pub mod scan;
pub mod setupfile;
#[allow(unsafe_code)] // Win32 calls and process environment access
pub mod single_instance;
pub mod skills;
pub mod snapshot;
pub mod treefs;
pub mod txfs;
pub mod update;
#[allow(unsafe_code)] // Win32 window and shell calls
pub mod window;
#[allow(unsafe_code)] // Win32 token and registry calls
pub mod winenv;
