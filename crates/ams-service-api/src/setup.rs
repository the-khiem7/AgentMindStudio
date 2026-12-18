//! The setup file side of the application service (Phase 7, AMS-D133 to AMS-D138): the export of
//! selected MCP servers to one file and the read of a file for import. It is a separate trait, like
//! [`crate::WriteService`] and [`crate::SkillsService`], so a screen that does not use it cannot call
//! it. Every method is blocking and returns redacted view data only; a secret value never appears in
//! a request or a reply. The import itself is a plan: the UI sends
//! `WritePlanRequest::AddFromSetup` to the `WriteService` with the handle this trait returned, and the
//! normal confirm, apply and restore follow.
//!
//! Each method has a default body that answers `AMS-SVC-010`, so a service that does not offer the
//! setup file keeps compiling and the sheets show their empty state.

use std::sync::Arc;

use crate::{ServiceError, not_available};
use ams_view::{
    SetupExportError, SetupExportPreview, SetupExportRequest, SetupExportResult, SetupImportView,
};

pub trait SetupService: Send + Sync + 'static {
    /// The MCP servers an export can include, with their secret-name counts. Read only.
    fn export_preview(&self) -> Result<SetupExportPreview, ServiceError> {
        Err(not_available())
    }

    /// Scans every selected server, then writes the file. A blocked export lists every finding at
    /// once and writes nothing. Allowed in both modes: no client file is read for writing or changed.
    fn export(
        &self,
        request: &SetupExportRequest,
    ) -> Result<SetupExportResult, Box<SetupExportError>> {
        let _ = request;
        Err(Box::new(SetupExportError {
            error: not_available(),
            findings: Vec::new(),
        }))
    }

    /// Reads and checks the file at the path the user typed, in order: size, syntax, format number,
    /// checksum, limits. Reading and showing is allowed in both modes. Nothing is written.
    fn import_read(&self, path: &str) -> Result<SetupImportView, ServiceError> {
        let _ = path;
        Err(not_available())
    }
}

impl<S: SetupService + ?Sized> SetupService for Arc<S> {
    fn export_preview(&self) -> Result<SetupExportPreview, ServiceError> {
        (**self).export_preview()
    }
    fn export(
        &self,
        request: &SetupExportRequest,
    ) -> Result<SetupExportResult, Box<SetupExportError>> {
        (**self).export(request)
    }
    fn import_read(&self, path: &str) -> Result<SetupImportView, ServiceError> {
        (**self).import_read(path)
    }
}

const _: fn(&dyn SetupService) = |_| {};

#[cfg(test)]
mod tests {
    use super::*;

    struct Bare;
    impl SetupService for Bare {}

    #[test]
    fn every_method_answers_not_available_by_default_and_through_an_arc() {
        let s = Arc::new(Bare);
        assert_eq!(
            s.export_preview().err().map(|e| e.code),
            Some("AMS-SVC-010")
        );
        assert_eq!(
            s.import_read("x").err().map(|e| e.code),
            Some("AMS-SVC-010")
        );
        let r = SetupExportRequest {
            items: Vec::new(),
            path: String::new(),
            overwrite: false,
        };
        let e = s.export(&r).err().unwrap();
        assert_eq!(e.error.code, "AMS-SVC-010");
        assert!(e.findings.is_empty());
    }
}
