//! The skills gateway implementation of Phase 4 (AMS-D99 to AMS-D102): runner identity and install, staging
//! profiles, the staged runner run, the disk reads for the package gate, the folder list of the Installed tab
//! and the install records. The pure logic is in `ams_core::skills`.

pub mod folders;
pub mod gateway;
pub mod runner;
pub mod treeread;

pub use folders::{DiskFolders, JsonState};
pub use gateway::{GatewayConfig, SkillsGateway};
