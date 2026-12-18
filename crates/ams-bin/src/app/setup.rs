//! The setup file side of the application service (Phase 7, AMS-D133 to AMS-D138): the export of selected
//! MCP servers to one file and the read of such a file for an import. An import is an Add plan through the
//! engine of the write side: version gate, fingerprint precondition, semantic diff, confirm token, snapshot,
//! recheck, atomic write, reparse and audit. This module adds no write path.
//!
//! One plan holds one server (the engine plans one artifact per target file): an import of several
//! servers is a queue of plans, each with its own review, confirm, snapshot and Restore point. The caller
//! plans the first pick of a request, applies it, and sends the remaining picks again; it stops at the
//! first refusal. No secret value is read into a view, a log or an error: a finding names a server and a
//! field only.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use ams_adapter_api::compat::EntryShape;
use ams_adapter_api::mcpjson::{Dialect, Json, parse as parse_json};
use ams_adapter_api::model::{
    AdapterId, ArtifactKind as AdapterKind, CredentialForm, CredentialRef, McpArtifactSpec,
    Transport as AdapterTransport,
};
use ams_core::conflict::{CarryNote, ConflictAction};
use ams_core::error::{EngineError, Recovery};
use ams_core::inventory::ItemKind;
use ams_core::plan::Request;
use ams_core::present;
use ams_core::redact::Redactor;
use ams_core::service::ItemResolver;
use ams_core::setup::canon::sha256_hex;
use ams_core::setup::{
    ExportRefusal, Rule, SetupError, SetupFile, SetupFilePort, SetupServer, SourceMap,
    SourceServer, SourceValue, Transport, export, parse,
};
use ams_registry::Registry;
use ams_registry::compat::{MatrixCell, matrix};
use ams_registry::detect::ClientStatus;
use ams_service_api::{ServiceError, SetupService};
use ams_view::{
    ClientId, CompatView, ConflictChoice, PlanReview, RowWrite, SafeText, SetupClientCell,
    SetupExportError, SetupExportPreview, SetupExportRequest, SetupExportResult, SetupExportRow,
    SetupFindingView, SetupImportView, SetupPick, SetupReadId, SetupServerView, SetupTargetView,
};

use super::model::{Key, Text, adapter_of_client, encode_key};
use super::phase3::{capability, compat_view, severity};
use super::writeside::{RawServer, WriteSide};
use super::{Inner, lock};

/// The default file name of an export.
pub const DEFAULT_NAME: &str = "ams-setup.amssetup.json";

/// What the setup side needs to know about the machine.
#[derive(Clone, Debug)]
pub struct SetupOptions {
    /// The user profile folder: a path under it blocks an export (`AMS-SET-006`).
    pub home: String,
    /// Folders an output file must stay out of: the client folders and the AMS data folder.
    pub forbidden: Vec<PathBuf>,
    /// The AMS version written into a file.
    pub tool_version: String,
}

impl SetupOptions {
    /// The standard forbidden folders of a profile: the client folders under it and the data folder.
    pub fn for_profile(home: &str, appdata: &str, data_dir: &str, tool_version: &str) -> Self {
        let h = |rel: &str| PathBuf::from(format!("{home}\\{rel}"));
        let a = |rel: &str| PathBuf::from(format!("{appdata}\\{rel}"));
        SetupOptions {
            home: home.to_owned(),
            forbidden: vec![
                h(".codex"),
                h(".kiro"),
                h(".claude"),
                h(".cursor"),
                h(".copilot"),
                h(".agents"),
                h(".config\\kilo"),
                a("Code"),
                a("Cursor"),
                a("Kiro"),
                PathBuf::from(data_dir),
            ],
            tool_version: tool_version.to_owned(),
        }
    }
}

struct ReadEntry {
    path: String,
    source_hash: String,
    file: SetupFile,
}

#[derive(Default)]
struct Reads {
    next: u64,
    map: BTreeMap<u64, ReadEntry>,
}

pub struct SetupSide {
    write: Arc<WriteSide>,
    port: Arc<dyn SetupFilePort>,
    opts: SetupOptions,
    reads: Mutex<Reads>,
    text: Text,
}

impl std::fmt::Debug for SetupSide {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("SetupSide")
    }
}

fn stale() -> ServiceError {
    present::user_facing(&EngineError::TargetNotFound, Recovery::NotNeeded)
}

fn bad_request() -> ServiceError {
    present::user_facing(&EngineError::BadRequest, Recovery::NotNeeded)
}

fn conflict(c: &ConflictChoice) -> ConflictAction {
    match c {
        ConflictChoice::KeepTarget => ConflictAction::KeepTarget,
        ConflictChoice::OverwriteTarget => ConflictAction::OverwriteTarget,
        ConflictChoice::CreateRenamedCopy { new_name } => ConflictAction::CreateRenamedCopy {
            new_name: new_name.clone(),
        },
        ConflictChoice::MergeSupportedFields => ConflictAction::MergeSupportedFields,
        ConflictChoice::Skip => ConflictAction::Skip,
    }
}

fn spelled_map(key: &str) -> bool {
    matches!(
        key.to_ascii_lowercase().as_str(),
        "env" | "environment" | "headers" | "http_headers" | "env_http_headers" | "secrets"
    )
}

/// The value maps of one server as the file holds them (`env`, `headers` and the other spellings),
/// read from the bytes of the client file at the adapter's pointer `<servers key>.<name>`.
fn value_maps(raw: &RawServer) -> Option<Vec<SourceMap>> {
    let (servers_key, name) = raw.artifact.pointer.0.split_once('.')?;
    if raw.toml {
        let text = std::str::from_utf8(&raw.bytes).ok()?;
        let doc = text.parse::<toml_edit::DocumentMut>().ok()?;
        let server = doc.get(servers_key)?.get(name)?.as_table_like()?;
        let mut out = Vec::new();
        for (k, v) in server.iter() {
            if !spelled_map(k) {
                continue;
            }
            let Some(t) = v.as_table_like() else { continue };
            out.push(SourceMap {
                map: k.to_owned(),
                entries: t
                    .iter()
                    .map(|(ek, ev)| {
                        (
                            ek.to_owned(),
                            SourceValue::new(ev.as_str().unwrap_or_default()),
                        )
                    })
                    .collect(),
            });
        }
        Some(out)
    } else {
        let root = parse_json(&raw.bytes, Dialect::Jsonc).ok()??;
        let server = root.get(servers_key)?.get(name)?;
        let members = server.as_obj()?;
        let mut out = Vec::new();
        for (k, v) in members {
            if !spelled_map(k) {
                continue;
            }
            let Some(entries) = v.as_obj() else { continue };
            out.push(SourceMap {
                map: k.clone(),
                entries: entries
                    .iter()
                    .map(|(ek, ev)| {
                        let s: &str = match ev {
                            Json::Str(s) => s,
                            _ => "",
                        };
                        (ek.clone(), SourceValue::new(s))
                    })
                    .collect(),
            });
        }
        Some(out)
    }
}

fn source_server(raw: &RawServer) -> Option<SourceServer> {
    let a = &raw.artifact;
    let (transport, command, args, url) = match &a.transport {
        AdapterTransport::Remote { url } => (
            Transport::Remote,
            None,
            Vec::new(),
            Some(SourceValue::new(url.as_str())),
        ),
        AdapterTransport::Local { command, args } => (
            Transport::Local,
            Some(SourceValue::new(command.as_str())),
            args.iter().map(|x| SourceValue::new(x.as_str())).collect(),
            None,
        ),
    };
    Some(SourceServer {
        name: a.name.clone(),
        transport,
        enabled: a.enabled.unwrap_or(true),
        command,
        args,
        url,
        maps: value_maps(raw)?,
    })
}

fn transport_label(t: Transport) -> &'static str {
    match t {
        Transport::Local => "Local",
        Transport::Remote => "Remote",
    }
}

fn shapes_of(s: &SetupServer) -> Vec<EntryShape> {
    let remote = s.transport == Transport::Remote;
    let mut v = vec![if remote {
        EntryShape::RemotePlain
    } else {
        EntryShape::LocalPlain
    }];
    if !s.enabled {
        v.push(EntryShape::DisabledEntry);
    }
    if remote && s.secrets.iter().any(|x| x.field.starts_with("header.")) {
        v.push(EntryShape::RemoteWithHeaders);
    }
    if !remote && s.secrets.iter().any(|x| x.field.starts_with("env.")) {
        v.push(EntryShape::LocalWithEnv);
    }
    v
}

fn artifact_of(s: &SetupServer) -> McpArtifactSpec {
    McpArtifactSpec {
        name: s.name.clone(),
        transport: match s.transport {
            Transport::Remote => AdapterTransport::Remote {
                url: s.url.clone().unwrap_or_default(),
            },
            Transport::Local => AdapterTransport::Local {
                command: s.command.clone().unwrap_or_default(),
                args: s.args.clone(),
            },
        },
        enabled: Some(s.enabled),
    }
}

fn carry_of(s: &SetupServer) -> CarryNote {
    CarryNote {
        dropped_fields: Vec::new(),
        credentials_not_copied: s
            .secrets
            .iter()
            .map(|x| CredentialRef {
                form: if x.field.starts_with("header.") {
                    CredentialForm::HeaderTokenRef
                } else {
                    CredentialForm::EnvName
                },
                name: x.ref_name.clone(),
            })
            .collect(),
    }
}

fn file_name_of(path: &str) -> &str {
    path.rsplit(['\\', '/']).next().unwrap_or(path)
}

impl SetupSide {
    /// Builds the setup side over the write side and registers it there, so an import plan request
    /// reaches it.
    pub fn new(
        write: Arc<WriteSide>,
        port: Arc<dyn SetupFilePort>,
        opts: SetupOptions,
    ) -> Arc<Self> {
        let side = Arc::new(Self {
            write: Arc::clone(&write),
            port,
            opts,
            reads: Mutex::new(Reads::default()),
            text: Text::default(),
        });
        write.attach_setup(&side);
        side
    }

    fn inner(&self) -> &Arc<Mutex<Inner>> {
        &self.write.parts().inner
    }

    fn registry(&self) -> &Arc<Registry> {
        &self.write.parts().registry
    }

    fn export_error(
        &self,
        e: SetupError,
        findings: Vec<SetupFindingView>,
    ) -> Box<SetupExportError> {
        Box::new(SetupExportError {
            error: e.user_facing(),
            findings,
        })
    }

    fn finding_view(&self, f: &ams_core::setup::Finding) -> SetupFindingView {
        SetupFindingView {
            server: self.text.s(&f.server),
            field: self.text.s(&f.field),
            rule: f.rule.code(),
            sentence: SafeText::from_catalogue(match f.rule {
                Rule::Secret => "A secret in plain text. Replace it with a variable reference.",
                Rule::UserPath => {
                    "A path under your user profile. Use a path that does not name it."
                }
            }),
        }
    }

    /// The compatibility cell of one server for each client, from the shape matrix of the registry.
    fn cells(&self, s: &SetupServer, cells: &[MatrixCell]) -> Vec<SetupClientCell> {
        let shapes = shapes_of(s);
        ClientId::ALL
            .into_iter()
            .map(|target| {
                let to = AdapterId(adapter_of_client(target).to_owned());
                let mut found: Vec<&MatrixCell> = cells
                    .iter()
                    .filter(|c| c.to == to && shapes.contains(&c.shape))
                    .collect();
                found.sort_by_key(|c| std::cmp::Reverse(severity(c.class)));
                match found.first() {
                    Some(worst) => SetupClientCell {
                        client: target,
                        class: compat_view(worst.class),
                        sentence: self.text.s(&worst.text),
                        fields_not_carried: found
                            .iter()
                            .filter(|c| {
                                matches!(
                                    c.class,
                                    ams_adapter_api::model::Compat::Partial
                                        | ams_adapter_api::model::Compat::Unsupported
                                )
                            })
                            .map(|c| self.text.s(&c.text))
                            .collect(),
                    },
                    None => SetupClientCell {
                        client: target,
                        class: CompatView::Blocked,
                        sentence: self.text.s(&format!(
                            "{} has no description of how it spells this entry, so AMS cannot write it.",
                            target.label()
                        )),
                        fields_not_carried: Vec::new(),
                    },
                }
            })
            .collect()
    }

    /// Which clients can receive an import and why the others cannot (AMS-D136), read from the
    /// registry rows and the last scan.
    fn targets(&self) -> Vec<SetupTargetView> {
        let detections = lock(self.inner())
            .last
            .as_ref()
            .map(|s| s.detections.clone())
            .unwrap_or_default();
        ClientId::ALL
            .into_iter()
            .map(|client| {
                let adapter = AdapterId(adapter_of_client(client).to_owned());
                let has_row = self.registry().adapter(&adapter).is_some_and(|e| {
                    e.descriptor
                        .rows
                        .iter()
                        .any(|r| r.artifact == AdapterKind::McpServer && r.write.is_some())
                });
                let present = detections
                    .iter()
                    .any(|d| d.adapter == adapter && d.status != ClientStatus::NotDetected);
                let cap = capability(&self.text, self.registry(), &detections, client);
                let (pickable, reason) = if !has_row {
                    (false, Some("Read only: no verified write row"))
                } else if !present {
                    (false, Some("Not detected"))
                } else if cap.write != RowWrite::Writable {
                    (false, Some("Unverified version: writes blocked"))
                } else {
                    (true, None)
                };
                SetupTargetView {
                    client,
                    name: SafeText::from_catalogue(client.label()),
                    pickable,
                    reason: reason.map(SafeText::from_catalogue),
                }
            })
            .collect()
    }

    /// Plans the first server of `servers` into `to` as an Add plan and returns its review. Nothing is
    /// written. The file is read again first: a file that changed since it was read is refused with
    /// `AMS-SET-012`. A server whose name exists on the target follows its conflict choice: with
    /// `OverwriteTarget` the plan shows the diff, with `KeepTarget` there is nothing to write.
    pub(crate) fn create_import_plan(
        &self,
        read: SetupReadId,
        servers: &[SetupPick],
        to: ClientId,
    ) -> Result<PlanReview, ServiceError> {
        let app = self.write.write_app()?;
        let pick = servers.first().ok_or_else(bad_request)?;
        let (path, source_hash, server) = {
            let r = lock(&self.reads);
            let e = r.map.get(&read.0).ok_or_else(stale)?;
            let s = e
                .file
                .servers
                .get(usize::try_from(pick.index).map_err(|_| bad_request())?)
                .cloned()
                .ok_or_else(bad_request)?;
            (e.path.clone(), e.source_hash.clone(), s)
        };
        let now = self.port.read_bounded(&path).map_err(|e| e.user_facing())?;
        if sha256_hex(&now.bytes) != source_hash {
            return Err(SetupError::SourceChanged.user_facing());
        }
        let target = self.write.resolver().target_for(to).ok_or_else(stale)?;
        let request = Request::AddBinding {
            target,
            artifact: artifact_of(&server),
            on_conflict: Some(conflict(&pick.on_conflict)),
            carried: carry_of(&server),
        };
        let engine = app.engine();
        let r = engine
            .create_plan(request)
            .map_err(|e| present::user_facing(&e, Recovery::NotNeeded))?;
        Ok(present::review(
            &r.plan,
            r.token,
            &engine.snapshot_location(),
            engine.snapshot_cap_bytes(),
            &Redactor::new(),
        ))
    }
}

impl SetupService for SetupSide {
    fn export_preview(&self) -> Result<SetupExportPreview, ServiceError> {
        let sc = lock(self.inner()).last.clone().ok_or_else(stale)?;
        let resolver = self.write.resolver();
        let mut servers = Vec::new();
        for (n, g) in sc.groups_of(ItemKind::Mcp).iter().enumerate() {
            let key = encode_key(
                sc.generation,
                Key::Group(ItemKind::Mcp, u32::try_from(n).map_err(|_| stale())?),
            );
            let Some(raw) = resolver.raw_server(key) else {
                continue;
            };
            let remote = matches!(raw.artifact.transport, AdapterTransport::Remote { .. });
            let clients: Vec<&str> = raw.clients.iter().map(|c| c.label()).collect();
            servers.push(SetupExportRow {
                item: key,
                name: self.text.s(&g.label),
                transport: SafeText::from_catalogue(if remote { "Remote" } else { "Local" }),
                source: self.text.s(&clients.join(", ")),
                secrets_needed: u32::try_from(raw.artifact.credential_refs.len())
                    .unwrap_or(u32::MAX),
            });
        }
        Ok(SetupExportPreview {
            servers,
            default_name: SafeText::from_catalogue(DEFAULT_NAME),
        })
    }

    fn export(
        &self,
        request: &SetupExportRequest,
    ) -> Result<SetupExportResult, Box<SetupExportError>> {
        if request.items.is_empty() {
            return Err(self.export_error(SetupError::NoServerSelected, Vec::new()));
        }
        let resolver = self.write.resolver();
        let mut sources = Vec::new();
        for key in &request.items {
            let raw = resolver
                .raw_server(*key)
                .ok_or_else(|| self.export_error(SetupError::ReadFailed, Vec::new()))?;
            let s = source_server(&raw)
                .ok_or_else(|| self.export_error(SetupError::ReadFailed, Vec::new()))?;
            sources.push(s);
        }
        let ready = match export(&sources, &self.opts.home, &self.opts.tool_version) {
            Ok(r) => r,
            Err(ExportRefusal { error, findings }) => {
                let views = findings.iter().map(|f| self.finding_view(f)).collect();
                return Err(self.export_error(error, views));
            }
        };
        self.port
            .write_atomic(&request.path, &ready.bytes, request.overwrite)
            .map_err(|e| self.export_error(e, Vec::new()))?;
        Ok(SetupExportResult {
            file_name: self.text.s(file_name_of(&request.path)),
            bytes: ready.bytes.len() as u64,
            sha256: SafeText::__from_redactor(ready.file_sha256.clone()),
            servers: u32::try_from(ready.servers).unwrap_or(u32::MAX),
            secret_names: u32::try_from(ready.secret_names).unwrap_or(u32::MAX),
            warnings: ready
                .warnings
                .iter()
                .map(|w| {
                    self.text.s(&format!(
                        "{}, {}: absolute path on the source machine, may not exist on the target",
                        w.server, w.field
                    ))
                })
                .collect(),
            note: SafeText::from_catalogue("No secret values written."),
        })
    }

    fn import_read(&self, path: &str) -> Result<SetupImportView, ServiceError> {
        let read = self.port.read_bounded(path).map_err(|e| e.user_facing())?;
        let parsed = parse(&read.bytes).map_err(|e| e.user_facing())?;
        let cells = matrix(self.registry());
        let servers = parsed
            .file
            .servers
            .iter()
            .enumerate()
            .map(|(i, s)| SetupServerView {
                index: u32::try_from(i).unwrap_or(u32::MAX),
                name: self.text.s(&s.name),
                transport: SafeText::from_catalogue(transport_label(s.transport)),
                enabled: s.enabled,
                secret_names: s.secrets.iter().map(|x| self.text.s(&x.ref_name)).collect(),
                warnings: std::iter::once(s.command.as_deref())
                    .flatten()
                    .chain(s.args.iter().map(String::as_str))
                    .filter(|t| t.contains(":\\") || t.contains(":/") || t.starts_with("\\\\"))
                    .map(|_| {
                        SafeText::from_catalogue(
                            "Absolute path on the source machine, may not exist on the target",
                        )
                    })
                    .take(1)
                    .collect(),
                per_client: self.cells(s, &cells),
            })
            .collect();
        let id = {
            let mut r = lock(&self.reads);
            r.next += 1;
            let id = r.next;
            r.map.insert(
                id,
                ReadEntry {
                    path: path.to_owned(),
                    source_hash: parsed.source_hash.clone(),
                    file: parsed.file.clone(),
                },
            );
            id
        };
        Ok(SetupImportView {
            read: SetupReadId(id),
            format: 1,
            tool_version: self.text.s(&parsed.file.tool_version),
            sha256: SafeText::__from_redactor(parsed.source_hash),
            servers,
            targets: self.targets(),
        })
    }
}
