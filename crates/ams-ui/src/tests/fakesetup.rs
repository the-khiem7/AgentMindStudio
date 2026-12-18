//! A fake `SetupService`, a write service that can refuse the n-th plan, and a fake file chooser for the
//! headless tests of the setup file sheets. The fake keeps a canary secret in its own domain data and
//! never puts it into a view, so a test of the screens proves what the UI shows. Servers and numbers are
//! synthetic.

use super::fake::t;
use super::fakewrite::FakeWrite;
use crate::FilePicker;
use ams_service_api::{CancelToken, ServiceError, SetupService, WriteService};
use ams_view::*;
use std::sync::{Arc, Mutex};

/// A secret value that no screen and no accessible name may show (TST-70, TST-S5).
pub(crate) const CANARY: &str = "AMS-SENTINEL-p7-canary-5e2b9d";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ExMode {
    Ok,
    /// Two findings: a secret and a user path.
    Blocked,
    /// The file exists until the request confirms the replacement.
    Exists,
    PathRefused,
    WriteFailed,
    NoServers,
    PreviewError,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ImMode {
    Ok,
    /// A refusal with this code at the read.
    Refused(&'static str),
}

pub(crate) struct FakeSetup {
    pub ex: Mutex<ExMode>,
    pub im: Mutex<ImMode>,
    pub calls: Mutex<Vec<String>>,
    pub last_export: Mutex<Option<SetupExportRequest>>,
    /// Never leaves this struct.
    #[allow(dead_code)]
    canary: String,
}

pub(crate) fn setup_err(code: &'static str) -> UserFacingError {
    let (what, why, next) = match code {
        "AMS-SET-001" => (
            "The setup file has an unknown format number",
            "The file was made by a newer or different tool.",
            "Export the setup again with this version.",
        ),
        "AMS-SET-002" => (
            "The setup file failed its checksum",
            "The file was changed after it was written, or it is damaged.",
            "Export the setup again.",
        ),
        "AMS-SET-003" => (
            "The setup file is too large",
            "The file is over 262,144 bytes or holds more than 64 servers.",
            "Split the setup into smaller files.",
        ),
        "AMS-SET-004" => (
            "The setup file is malformed",
            "The file is not complete JSON of the setup format.",
            "Export the setup again.",
        ),
        "AMS-SET-007" => (
            "A file already exists at that path",
            "Nothing was replaced.",
            "Confirm the replacement, or choose another file name.",
        ),
        "AMS-SET-008" => (
            "That output path is not allowed",
            "The path is inside a client folder, the AMS data folder or uses a reserved name.",
            "Choose an absolute path that ends in .amssetup.json outside those folders.",
        ),
        "AMS-SET-009" => (
            "The setup file could not be written",
            "The old file, if any, is intact and no partial file was left.",
            "Check that the folder exists and that you can write to it.",
        ),
        "AMS-SET-010" => (
            "The setup file could not be opened",
            "Nothing was read beyond the size limit and nothing was written.",
            "Check the path and that the file is not a link.",
        ),
        "AMS-SET-011" => (
            "No server is selected",
            "Nothing was written.",
            "Pick at least one server.",
        ),
        "AMS-SET-012" => (
            "The setup file changed after it was read",
            "Nothing was written.",
            "Read the file again.",
        ),
        _ => (
            "The setup file step failed",
            "Nothing was written.",
            "Try again.",
        ),
    };
    UserFacingError {
        code,
        what_failed: t(what),
        what_was_protected: t("No client file was changed."),
        cause: Some(t(why)),
        next_action: t(next),
    }
}

impl FakeSetup {
    pub(crate) fn with(ex: ExMode, im: ImMode) -> Self {
        FakeSetup {
            ex: Mutex::new(ex),
            im: Mutex::new(im),
            calls: Mutex::new(vec![]),
            last_export: Mutex::new(None),
            canary: CANARY.to_owned(),
        }
    }

    pub(crate) fn called(&self, what: &str) -> usize {
        self.calls
            .lock()
            .map(|c| c.iter().filter(|x| x.as_str() == what).count())
            .unwrap_or(0)
    }

    fn note(&self, what: &str) {
        if let Ok(mut c) = self.calls.lock() {
            c.push(what.to_owned());
        }
    }

    fn ex_mode(&self) -> ExMode {
        self.ex.lock().map(|m| *m).unwrap_or(ExMode::Ok)
    }
}

const NAMES: [(&str, &str, u32); 4] = [
    ("docs-search", "Remote", 1),
    ("issue-tracker", "Local", 2),
    ("build-runner", "Local", 0),
    ("notes-local", "Local", 0),
];

impl SetupService for FakeSetup {
    fn export_preview(&self) -> Result<SetupExportPreview, ServiceError> {
        self.note("export_preview");
        match self.ex_mode() {
            ExMode::PreviewError => Err(setup_err("AMS-SET-009")),
            ExMode::NoServers => Ok(SetupExportPreview {
                servers: vec![],
                default_name: t("ams-setup.amssetup.json"),
            }),
            _ => Ok(SetupExportPreview {
                servers: NAMES
                    .iter()
                    .enumerate()
                    .map(|(i, (n, tr, s))| SetupExportRow {
                        item: ItemKey(500 + i as u64),
                        name: t(n),
                        transport: t(tr),
                        source: t("Kiro CLI, user layer"),
                        secrets_needed: *s,
                    })
                    .collect(),
                default_name: t("ams-setup.amssetup.json"),
            }),
        }
    }

    fn export(
        &self,
        request: &SetupExportRequest,
    ) -> Result<SetupExportResult, Box<SetupExportError>> {
        self.note("export");
        if let Ok(mut l) = self.last_export.lock() {
            *l = Some(request.clone());
        }
        let fail = |code: &'static str| {
            Box::new(SetupExportError {
                error: setup_err(code),
                findings: vec![],
            })
        };
        if request.items.is_empty() {
            return Err(fail("AMS-SET-011"));
        }
        match self.ex_mode() {
            ExMode::Blocked => Err(Box::new(SetupExportError {
                error: UserFacingError {
                    code: "AMS-SET-005",
                    what_failed: t("The export found a secret in plain text"),
                    what_was_protected: t("Nothing was written."),
                    cause: Some(t("A server holds a value instead of a variable reference.")),
                    next_action: t(
                        "Replace each value with a variable reference in the client, then export again.",
                    ),
                },
                findings: vec![
                    SetupFindingView {
                        server: t("issue-tracker"),
                        field: t("header.Authorization"),
                        rule: "AMS-SET-005",
                        sentence: t(
                            "A secret in plain text. Replace it with a variable reference.",
                        ),
                    },
                    SetupFindingView {
                        server: t("notes-local"),
                        field: t("args[2]"),
                        rule: "AMS-SET-006",
                        sentence: t(
                            "A path under your user profile. Use a path that does not name it.",
                        ),
                    },
                ],
            })),
            ExMode::Exists if !request.overwrite => Err(fail("AMS-SET-007")),
            ExMode::PathRefused => Err(fail("AMS-SET-008")),
            ExMode::WriteFailed => Err(fail("AMS-SET-009")),
            _ => Ok(SetupExportResult {
                file_name: t("team-setup.amssetup.json"),
                bytes: 1482,
                sha256: t("9f2c4e6a1b3d5f708192a3b4c5d6e7f8091a2b3c4d5e6f708192a3b4c5d6e7f8"),
                servers: request.items.len() as u32,
                secret_names: 3,
                warnings: vec![t(
                    "build-runner, command: absolute path on the source machine, may not exist on the target",
                )],
                note: t("No secret values written."),
            }),
        }
    }

    fn import_read(&self, path: &str) -> Result<SetupImportView, ServiceError> {
        self.note("import_read");
        let _ = path;
        if let Ok(ImMode::Refused(code)) = self.im.lock().map(|m| *m) {
            return Err(setup_err(code));
        }
        let cells = |cls: CompatView| -> Vec<SetupClientCell> {
            ClientId::ALL
                .into_iter()
                .map(|c| SetupClientCell {
                    client: c,
                    class: if c == ClientId::Cursor {
                        CompatView::Partial
                    } else {
                        cls
                    },
                    sentence: t("Same fields, written in the client's own spelling."),
                    fields_not_carried: if c == ClientId::Cursor {
                        vec![t("The enabled flag is not carried.")]
                    } else {
                        vec![]
                    },
                })
                .collect()
        };
        let server = |i: u32, n: &str, tr: &str, secrets: &[&str], warn: bool| SetupServerView {
            index: i,
            name: t(n),
            transport: t(tr),
            enabled: true,
            secret_names: secrets.iter().map(|s| t(s)).collect(),
            warnings: if warn {
                vec![t(
                    "Absolute path on the source machine, may not exist on the target",
                )]
            } else {
                vec![]
            },
            per_client: cells(CompatView::Exact),
        };
        let target = |c: ClientId| {
            let (pickable, reason) = match c {
                ClientId::CopilotCli | ClientId::CopilotVsCode => {
                    (false, Some("Read only: no verified write row"))
                }
                ClientId::Kilo => (false, Some("Unverified version: writes blocked")),
                ClientId::Cline => (false, Some("Not detected")),
                _ => (true, None),
            };
            SetupTargetView {
                client: c,
                name: t(c.label()),
                pickable,
                reason: reason.map(t),
            }
        };
        Ok(SetupImportView {
            read: SetupReadId(1),
            format: 1,
            tool_version: t("0.7.0"),
            sha256: t("1a2b3c4d5e6f708192a3b4c5d6e7f8091a2b3c4d5e6f708192a3b4c5d6e7f809"),
            servers: vec![
                server(0, "docs-search", "Remote", &["DOCS_TOKEN"], false),
                server(
                    1,
                    "issue-tracker",
                    "Local",
                    &["TRACKER_KEY", "TRACKER_ORG"],
                    false,
                ),
                server(2, "build-runner", "Local", &[], true),
            ],
            targets: ClientId::ALL.into_iter().map(target).collect(),
        })
    }
}

/// The fake write service with a count of plans: the n-th plan (1 based) can be refused, so a test can
/// prove that a refusal stops the queue.
pub(crate) struct QueueWrite {
    pub inner: Arc<FakeWrite>,
    pub refuse_plan: Mutex<Option<usize>>,
    pub plans: Mutex<usize>,
}

impl QueueWrite {
    pub(crate) fn new(inner: Arc<FakeWrite>) -> Self {
        QueueWrite {
            inner,
            refuse_plan: Mutex::new(None),
            plans: Mutex::new(0),
        }
    }

    pub(crate) fn plan_count(&self) -> usize {
        self.plans.lock().map(|p| *p).unwrap_or(0)
    }
}

impl WriteService for QueueWrite {
    fn create_plan(&self, request: WritePlanRequest) -> Result<PlanReview, ServiceError> {
        let n = {
            let mut p = self.plans.lock().unwrap_or_else(|e| e.into_inner());
            *p += 1;
            *p
        };
        if self.refuse_plan.lock().ok().and_then(|r| *r) == Some(n) {
            return Err(setup_err("AMS-SET-012"));
        }
        self.inner.create_plan(request)
    }
    fn confirm(
        &self,
        plan: PlanId,
        token: ConfirmToken,
        acknowledged: &[WarningKind],
    ) -> Result<(), ServiceError> {
        self.inner.confirm(plan, token, acknowledged)
    }
    fn apply(
        &self,
        plan: PlanId,
        cancel: &CancelToken,
        progress: &mut dyn FnMut(ApplyEvent),
    ) -> Result<ApplyOutcome, ServiceError> {
        self.inner.apply(plan, cancel, progress)
    }
    fn cancel_plan(&self, plan: PlanId) -> Result<(), ServiceError> {
        self.inner.cancel_plan(plan)
    }
    fn history(&self) -> Result<HistoryView, ServiceError> {
        self.inner.history()
    }
    fn restore_preview(&self, operation: OpId) -> Result<PlanReview, ServiceError> {
        self.inner.restore_preview(operation)
    }
    fn restore(
        &self,
        plan: PlanId,
        cancel: &CancelToken,
        progress: &mut dyn FnMut(ApplyEvent),
    ) -> Result<ApplyOutcome, ServiceError> {
        self.inner.restore(plan, cancel, progress)
    }
    fn recover(&self, operation: OpId) -> Result<ApplyOutcome, ServiceError> {
        self.inner.recover(operation)
    }
    fn coverage_actions(&self, kind: ArtifactKind) -> Result<CoverageActionsView, ServiceError> {
        self.inner.coverage_actions(kind)
    }
    fn compare_view(&self, item: ItemKey) -> Result<CompareView, ServiceError> {
        self.inner.compare_view(item)
    }
    fn reload_guidance(&self, operation: OpId) -> Result<ReloadGuidanceView, ServiceError> {
        self.inner.reload_guidance(operation)
    }
}

/// A file chooser that never opens a dialog: it answers with what the test set.
#[derive(Default)]
pub(crate) struct FakePicker {
    pub open: Mutex<Option<String>>,
    pub save: Mutex<Option<String>>,
    pub calls: Mutex<usize>,
}

impl FilePicker for FakePicker {
    fn pick_open(&self) -> Option<String> {
        *self.calls.lock().unwrap_or_else(|e| e.into_inner()) += 1;
        self.open.lock().ok().and_then(|o| o.clone())
    }
    fn pick_save(&self, _default_name: &str) -> Option<String> {
        *self.calls.lock().unwrap_or_else(|e| e.into_inner()) += 1;
        self.save.lock().ok().and_then(|o| o.clone())
    }
}
