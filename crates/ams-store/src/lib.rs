//! Persistence: the local metadata store (SQLite, ordered and checksummed schema steps), the
//! snapshot index and the typed settings. Never a competing live configuration and never a
//! secret vault (INV-11, INV-20, INV-31).

use ams_core as _;
use ams_domain as _;
