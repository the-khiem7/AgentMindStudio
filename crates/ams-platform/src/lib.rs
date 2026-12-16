//! Platform layer, Windows implementation: the only crate that calls the operating system. Holds
//! the real implementations of the ports declared in `ams-core` (bounded filesystem, atomic
//! replace, locks, argument-array process execution, network), single instance and packaging.

use ams_core as _;
use ams_domain as _;
