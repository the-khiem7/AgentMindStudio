//! Platform layer, Windows implementation: the only crate that calls the operating system. Holds
//! the real implementations of the ports declared in `ams-core` (bounded filesystem, atomic
//! replace, locks, argument-array process execution, network), the capability roots for read-only
//! scans, the rename fallback with an ACL copy, case-sensitive directory detection and the
//! single-instance module. The `windows` crate is used here and nowhere else.

#[allow(unsafe_code)] // Win32 calls and process environment access
pub mod aclswap;
pub mod caps;
#[allow(unsafe_code)] // Win32 calls and process environment access
pub mod casefs;
#[allow(unsafe_code)] // Win32 calls and process environment access
pub mod fsx;
#[allow(unsafe_code)] // Win32 calls and process environment access
pub mod metrics;
#[allow(unsafe_code)] // Win32 calls and process environment access
#[allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    clippy::print_stdout
)] // test bodies panic when the contract breaks
pub mod port_bodies;
pub mod ports;
#[allow(unsafe_code)] // Win32 calls and process environment access
pub mod proc;
#[allow(unsafe_code)] // Win32 calls and process environment access
pub mod replace;
#[allow(clippy::expect_used, clippy::unwrap_used)]
// scratch folder helper for tests
pub mod sandbox;
pub mod scan;
#[allow(unsafe_code)] // Win32 calls and process environment access
pub mod single_instance;
pub mod snapshot;
