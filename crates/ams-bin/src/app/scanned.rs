//! One finished scan as the service keeps it: the inventory, the detections and the logical
//! groups the Inventory and Coverage screens are built on. Nothing here is read from disk again.

use std::collections::BTreeMap;

use ams_adapter_api::error::ErrorCode;
use ams_core::inventory::{
    DiagCode, Diagnostic, Inventory, Item, ItemId, ItemKind, LayerKind, RelationKind, Source,
};
use ams_registry::custom::CustomPath;
use ams_registry::detect::Detection;
use ams_view::{ClientId, ClientsView, Severity, SourceDiagnostic};

use super::model::{Text, adapter_of_client, clients_of};

/// A logical item: the items of one kind that are the same thing (same name, same endpoint or
/// content, or linked aliases). Layers and clients are not merged; the group only lists them.
#[derive(Clone, Debug)]
pub(crate) struct Group {
    pub kind: ItemKind,
    pub label: String,
    pub items: Vec<ItemId>,
}

#[derive(Debug)]
pub(crate) struct Scanned {
    pub generation: u64,
    pub inv: Inventory,
    pub detections: Vec<Detection>,
    pub custom: Vec<CustomPath>,
    /// Absolute base of every declared root, for the display reads of the raw view.
    pub bases: Vec<String>,
    pub groups: [Vec<Group>; 3],
    pub clients: ClientsView,
}

struct Dsu(Vec<usize>);

impl Dsu {
    fn new(n: usize) -> Self {
        Dsu((0..n).collect())
    }
    fn find(&mut self, x: usize) -> usize {
        let mut r = x;
        while self.0[r] != r {
            r = self.0[r];
        }
        let mut c = x;
        while self.0[c] != r {
            let next = self.0[c];
            self.0[c] = r;
            c = next;
        }
        r
    }
    fn union(&mut self, a: usize, b: usize) {
        let (ra, rb) = (self.find(a), self.find(b));
        if ra != rb {
            self.0[rb.max(ra)] = rb.min(ra);
        }
    }
}

/// Groups the items of one kind: same name (case-insensitive) first, then every relation of the
/// analysis joins groups. The label is the most common name of the group, ties by name order.
pub(crate) fn build_groups(inv: &Inventory, kind: ItemKind) -> Vec<Group> {
    let items: Vec<&Item> = inv.items_of(kind).collect();
    let pos: BTreeMap<ItemId, usize> = items.iter().enumerate().map(|(i, it)| (it.id, i)).collect();
    let mut dsu = Dsu::new(items.len());
    let mut by_name: BTreeMap<String, usize> = BTreeMap::new();
    for (i, it) in items.iter().enumerate() {
        match by_name.get(&it.name.to_lowercase()) {
            Some(&first) => dsu.union(first, i),
            None => {
                by_name.insert(it.name.to_lowercase(), i);
            }
        }
    }
    for r in &inv.relations {
        if let (Some(&a), Some(&b)) = (pos.get(&r.a), pos.get(&r.b)) {
            dsu.union(a, b);
        }
    }
    let mut comps: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for i in 0..items.len() {
        let root = dsu.find(i);
        comps.entry(root).or_default().push(i);
    }
    let mut groups: Vec<Group> = comps
        .into_values()
        .map(|members| {
            let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
            for &m in &members {
                *counts.entry(items[m].name.as_str()).or_default() += 1;
            }
            let label = counts
                .iter()
                .max_by(|a, b| a.1.cmp(b.1).then_with(|| b.0.cmp(a.0)))
                .map_or(String::new(), |(n, _)| (*n).to_owned());
            Group {
                kind,
                label,
                items: members.iter().map(|&m| items[m].id).collect(),
            }
        })
        .collect();
    groups.sort_by(|a, b| {
        a.label
            .to_lowercase()
            .cmp(&b.label.to_lowercase())
            .then_with(|| a.label.cmp(&b.label))
    });
    groups
}

impl Scanned {
    pub(crate) fn groups_of(&self, kind: ItemKind) -> &[Group] {
        &self.groups[usize::from(super::model::kind_index(kind))]
    }

    pub(crate) fn item(&self, id: ItemId) -> Option<&Item> {
        self.inv.item(id)
    }

    /// True when a relation of this kind joins two items of the group, optionally touching `touching`.
    pub(crate) fn has_relation(
        &self,
        g: &Group,
        kind: RelationKind,
        touching: Option<&[ItemId]>,
    ) -> bool {
        self.inv.relations_of(kind).any(|r| {
            g.items.contains(&r.a)
                && g.items.contains(&r.b)
                && touching.is_none_or(|t| t.contains(&r.a) || t.contains(&r.b))
        })
    }

    /// The items of a group that the client reads.
    pub(crate) fn client_items(&self, g: &Group, c: ClientId) -> Vec<ItemId> {
        g.items
            .iter()
            .copied()
            .filter(|id| {
                self.item(*id)
                    .is_some_and(|i| i.adapters.iter().any(|a| a.0 == adapter_of_client(c)))
            })
            .collect()
    }

    /// The group an item belongs to.
    pub(crate) fn group_of(&self, id: ItemId) -> Option<(usize, &Group)> {
        let kind = self.item(id)?.kind;
        self.groups_of(kind)
            .iter()
            .enumerate()
            .find(|(_, g)| g.items.contains(&id))
    }

    pub(crate) fn clients_in(&self, g: &Group) -> Vec<ClientId> {
        let mut v: Vec<ClientId> = g
            .items
            .iter()
            .filter_map(|id| self.item(*id))
            .flat_map(clients_of)
            .collect();
        v.sort();
        v.dedup();
        v
    }
}

/// The path of a source as shown: a token form (`$HOME/...`), the label and the relative path of a
/// custom folder, or the file name alone. Never a resolved path with a user name.
pub(crate) fn display_path(src: &Source, custom: &[CustomPath]) -> String {
    if let Some(t) = &src.token_path {
        return t.replace('\\', "/");
    }
    if src.layer.kind == LayerKind::Custom
        && let Some(c) = custom.iter().find(|c| c.label == src.layer.name)
    {
        let root = c.root.trim_end_matches('\\');
        if let Some(rel) = src
            .path
            .strip_prefix(root)
            .map(|r| r.trim_start_matches('\\'))
        {
            return if rel.is_empty() {
                src.layer.name.clone()
            } else {
                format!("{}/{}", src.layer.name, rel.replace('\\', "/"))
            };
        }
    }
    let name = src.path.rsplit('\\').next().unwrap_or("");
    format!("(outside the known folders)/{name}")
}

/// Display path of the file that holds an item: the source path plus the entry of a folder source.
pub(crate) fn item_display_path(inv: &Inventory, custom: &[CustomPath], item: &Item) -> String {
    let base = inv.sources.get(item.source).map_or_else(
        || String::from("(unknown source)"),
        |s| display_path(s, custom),
    );
    if item.entry.is_empty() {
        base
    } else {
        format!("{}/{}", base.trim_end_matches('/'), item.entry)
    }
}

pub(crate) fn diag_severity(code: DiagCode) -> Severity {
    match code {
        DiagCode::AdapterFailed => Severity::Blocked,
        DiagCode::SourceTooLarge | DiagCode::EntryLimit => Severity::Warning,
        DiagCode::Adapter(
            ErrorCode::SourceMalformed
            | ErrorCode::SourceUnreadable
            | ErrorCode::SourceAmbiguous
            | ErrorCode::SchemaUnsupported,
        ) => Severity::Warning,
        _ => Severity::Info,
    }
}

fn diag_text(d: &Diagnostic) -> String {
    let at = d
        .position
        .map(|(l, c)| format!(" at line {l}, column {c}"))
        .unwrap_or_default();
    match d.code {
        DiagCode::Adapter(ErrorCode::SourceMalformed) => {
            format!("The source could not be parsed{at}. It was skipped and nothing was changed.")
        }
        DiagCode::Adapter(ErrorCode::SourceUnreadable) => {
            "The source could not be read (access denied or in use). It was skipped.".into()
        }
        DiagCode::Adapter(ErrorCode::SourceNotFound) => "The source was not found.".into(),
        DiagCode::Adapter(ErrorCode::SchemaUnsupported) => {
            "The source uses a format version that AMS does not read yet.".into()
        }
        DiagCode::Adapter(ErrorCode::SourceAmbiguous) => {
            "Two config files exist for one target. AMS shows both and does not choose.".into()
        }
        DiagCode::Adapter(ErrorCode::VersionUnverified) => {
            "The client version is outside the verified range.".into()
        }
        DiagCode::Adapter(_) => "The adapter reported a problem with this source.".into(),
        DiagCode::PathUnresolved => "A location could not be worked out on this PC.".into(),
        DiagCode::OutsideDeclaredRoots => {
            "A location lies outside the folders AMS may read and was not read.".into()
        }
        DiagCode::EntryLimit => {
            "The folder has more entries than AMS reads; the list is cut.".into()
        }
        DiagCode::FollowupRejected => {
            "A referenced file was refused (outside the allowed folders or an unsafe name).".into()
        }
        DiagCode::AdapterFailed => {
            "The adapter failed on this source. The other sources were still read.".into()
        }
        DiagCode::Cancelled => "The scan was cancelled; the data is partial.".into(),
        DiagCode::SourceTooLarge => {
            "The source is larger than the read limit and was not read.".into()
        }
    }
}

/// The view form of a diagnostic: the code, a fixed sentence and the display path of the source.
pub(crate) fn source_diagnostic(
    t: &Text,
    inv: &Inventory,
    custom: &[CustomPath],
    d: &Diagnostic,
) -> SourceDiagnostic {
    let source = d
        .path
        .as_deref()
        .and_then(|p| inv.sources.iter().find(|s| s.path == p))
        .map_or_else(
            || String::from("(scan)"),
            |s| {
                let base = display_path(s, custom);
                if d.entry.is_empty() {
                    base
                } else {
                    format!("{}/{}", base.trim_end_matches('/'), d.entry)
                }
            },
        );
    SourceDiagnostic {
        source: t.s(&source),
        severity: diag_severity(d.code),
        code: d.code.as_str(),
        message: t.s(&diag_text(d)),
    }
}
