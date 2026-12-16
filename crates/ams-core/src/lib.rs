//! Application services and ports: scan, inventory, compare, plan, apply, restore and diagnostics
//! orchestration over the domain, the adapters and the platform ports. The port traits and their
//! in-memory fakes live here; the Windows implementations live in `ams-platform`.

use ams_domain as _;
use ams_view as _;
