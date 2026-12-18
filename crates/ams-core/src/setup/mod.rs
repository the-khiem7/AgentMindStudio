//! The portable setup file of MCP servers (Phase 7, AMS-D132 to AMS-D138), pure part: the strict
//! format 1 and its limits (`format`), the canonical bytes and the SHA-256 (`canon`), the secret,
//! reference and user-path scan of an export (`scan`), the stable errors `AMS-SET-001` to
//! `AMS-SET-012` with their four-part texts (`error`), and the port of the file with its in-memory
//! fake (`ports`, `fakes`). No filesystem access and no value of a client file in any error or
//! finding.

pub mod canon;
pub mod error;
pub mod fakes;
pub mod format;
pub mod ports;
pub mod scan;

pub use error::SetupError;
pub use format::{
    FORMAT, MAX_ARG_BYTES, MAX_ARGS, MAX_BYTES, MAX_NAME_CHARS, MAX_NESTING, MAX_SECRETS,
    MAX_SERVERS, MAX_URL_BYTES, ParsedSetup, SecretRef, SetupFile, SetupServer, TOOL_NAME,
    Transport, parse,
};
pub use ports::{SetupFilePort, SetupRead};
pub use scan::{
    ExportReady, ExportRefusal, Finding, Rule, SourceMap, SourceServer, SourceValue, Warning,
    export,
};
