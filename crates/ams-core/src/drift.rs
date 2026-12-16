//! Drift between bindings (introduction 3.3, AMS-Q44): the seven types, the alias links and the
//! intentional differences that classify them. Descriptive, never corrective: a drift record becomes
//! a write only after the user picks an operation and confirms its plan; `suggested_operation` says
//! which operation of the vocabulary could address it, and for several types it says none.
//!
//! Identity follows AMS-D8: the endpoint fingerprint plus aliases, never the name alone. Nothing is
//! linked or merged here; linking is metadata the caller stores.

use std::collections::{BTreeMap, BTreeSet};

use ams_adapter_api::model::{ParseState, SurfaceId};

use crate::inventory::{Inventory, Item, ItemBody, ItemId, ItemKind, McpView};
use crate::ops::Operation;

/// The seven drift types.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum DriftType {
    /// A logical MCP is present on one surface and absent on a chosen target.
    MissingBinding,
    /// Same name and endpoint, other portable fields (enabled state, arguments, transport form).
    StructuralDifference,
    /// Same name and endpoint, the arguments differ only by a version pin.
    VersionDrift,
    /// Same name, different endpoint. Never auto-merged.
    NameCollision,
    /// Different names, same endpoint: a linked-alias candidate, or a linked alias pair.
    AliasDifference,
    /// The credential reference names differ. Values are never compared or shown.
    CredentialBindingDifference,
    /// A field one side carries and the other cannot represent.
    UnsupportedField,
}

impl DriftType {
    pub const ALL: [DriftType; 7] = [
        DriftType::MissingBinding,
        DriftType::StructuralDifference,
        DriftType::VersionDrift,
        DriftType::NameCollision,
        DriftType::AliasDifference,
        DriftType::CredentialBindingDifference,
        DriftType::UnsupportedField,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            DriftType::MissingBinding => "Missing binding",
            DriftType::StructuralDifference => "Structural difference",
            DriftType::VersionDrift => "Version drift",
            DriftType::NameCollision => "Name collision",
            DriftType::AliasDifference => "Alias difference",
            DriftType::CredentialBindingDifference => "Credential binding difference",
            DriftType::UnsupportedField => "Unsupported field",
        }
    }
}

/// A binding as the store identifies it across scans: where it lives and what it is called. No
/// item id, because ids are per scan, and no credential value (INV-17).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct BindingKey {
    pub path: String,
    pub entry: String,
    pub name: String,
}

impl BindingKey {
    pub fn of(item: &Item) -> Self {
        Self {
            path: item.path.clone(),
            entry: item.entry.clone(),
            name: item.name.clone(),
        }
    }
}

fn ordered(a: BindingKey, b: BindingKey) -> (BindingKey, BindingKey) {
    if a <= b { (a, b) } else { (b, a) }
}

/// Alias links the user confirmed: pairs of bindings that are one logical MCP. Metadata only; no
/// native file is rewritten (AMS-D8).
#[derive(Clone, Debug, Default)]
pub struct AliasLinks {
    pairs: BTreeSet<(BindingKey, BindingKey)>,
}

impl AliasLinks {
    pub fn link(&mut self, a: BindingKey, b: BindingKey) {
        self.pairs.insert(ordered(a, b));
    }
    pub fn unlink(&mut self, a: &BindingKey, b: &BindingKey) {
        self.pairs.remove(&ordered(a.clone(), b.clone()));
    }
    pub fn linked(&self, a: &BindingKey, b: &BindingKey) -> bool {
        self.pairs.contains(&ordered(a.clone(), b.clone()))
    }
    pub fn len(&self) -> usize {
        self.pairs.len()
    }
    pub fn is_empty(&self) -> bool {
        self.pairs.is_empty()
    }
}

/// Differences the user marked deliberate (for example a different credential profile).
#[derive(Clone, Debug, Default)]
pub struct IntentionalDifferences {
    set: BTreeSet<(DriftType, BindingKey, BindingKey)>,
}

impl IntentionalDifferences {
    pub fn mark(&mut self, kind: DriftType, a: BindingKey, b: BindingKey) {
        let (a, b) = ordered(a, b);
        self.set.insert((kind, a, b));
    }
    pub fn unmark(&mut self, kind: DriftType, a: &BindingKey, b: &BindingKey) {
        let (a, b) = ordered(a.clone(), b.clone());
        self.set.remove(&(kind, a, b));
    }
    pub fn contains(&self, kind: DriftType, a: &BindingKey, b: &BindingKey) -> bool {
        let (a, b) = ordered(a.clone(), b.clone());
        self.set.contains(&(kind, a, b))
    }
}

/// What the user has said about a drift record.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Disposition {
    /// New: no judgement recorded (the "pending review" difference intent).
    Pending,
    /// The user marked it deliberate.
    Intentional,
    /// The two bindings are a confirmed alias pair.
    Linked,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Drift {
    pub kind: DriftType,
    pub a: ItemId,
    /// The other binding; `None` for a missing binding and an unsupported field of one item.
    pub b: Option<ItemId>,
    /// The target surface of a missing binding.
    pub surface: Option<SurfaceId>,
    pub disposition: Disposition,
    /// Names of the fields involved (names only, never values).
    pub fields: Vec<String>,
}

impl Drift {
    /// The operation of the vocabulary that could address this drift once the user chooses it.
    /// `None` where no single operation does: a collision needs an explicit conflict action, an
    /// alias needs link or rename, a credential difference is preserved by default (AMS-D6), and an
    /// unsupported field cannot be carried.
    pub fn suggested_operation(&self) -> Option<Operation> {
        if self.disposition == Disposition::Intentional {
            return None;
        }
        match self.kind {
            DriftType::MissingBinding => Some(Operation::AddBinding),
            DriftType::StructuralDifference | DriftType::VersionDrift => {
                Some(Operation::UpdateBinding)
            }
            DriftType::NameCollision
            | DriftType::AliasDifference
            | DriftType::CredentialBindingDifference
            | DriftType::UnsupportedField => None,
        }
    }
}

/// The drift types a domain plan fixes, from what it changes: an entry that did not exist is a
/// missing binding; a changed field of an entry that exists is a structural difference, or a name
/// collision when the plan came from an add whose name was taken. Remove, restore and Raw Config
/// fix none (they are not a comparison between two bindings).
pub fn fixed_by_plan(
    kind: crate::ops::PlanKind,
    targets: &[crate::plan::PlanTarget],
) -> Vec<DriftType> {
    use crate::ops::PlanKind;
    let PlanKind::Domain(op) = kind else {
        return Vec::new();
    };
    let mut out = BTreeSet::new();
    for t in targets {
        if t.changes.is_empty() {
            continue;
        }
        let created = t.changes.iter().all(|c| c.before.is_none());
        match op {
            Operation::AddBinding if created => {
                out.insert(DriftType::MissingBinding);
            }
            Operation::AddBinding => {
                out.insert(DriftType::NameCollision);
            }
            Operation::UpdateBinding | Operation::DisableBinding => {
                out.insert(DriftType::StructuralDifference);
            }
            _ => {}
        }
    }
    out.into_iter().collect()
}

fn mcp(item: &Item) -> Option<&McpView> {
    match &item.body {
        ItemBody::Mcp(m) => Some(m),
        _ => None,
    }
}

/// Strips a trailing version pin from an argument: `@1.2`, `==1.2`, `>=1.2`.
fn unpinned(arg: &str) -> &str {
    let cut = [
        arg.rfind('@').filter(|i| *i > 0),
        arg.find("=="),
        arg.find(">="),
    ]
    .into_iter()
    .flatten()
    .min();
    cut.map_or(arg, |i| &arg[..i])
}

fn arg_texts(m: &McpView) -> Vec<&str> {
    m.args.iter().map(|a| a.as_str()).collect()
}

fn usable(item: &Item) -> bool {
    item.kind == ItemKind::Mcp && matches!(item.state, ParseState::Valid | ParseState::Ambiguous)
}

fn creds(m: &McpView) -> BTreeSet<(String, String)> {
    m.credential_refs
        .iter()
        .map(|c| (format!("{:?}", c.form), c.name.clone()))
        .collect()
}

fn disposition(
    kind: DriftType,
    a: &Item,
    b: &Item,
    links: &AliasLinks,
    intentional: &IntentionalDifferences,
) -> Disposition {
    let (ka, kb) = (BindingKey::of(a), BindingKey::of(b));
    if intentional.contains(kind, &ka, &kb) {
        Disposition::Intentional
    } else if kind == DriftType::AliasDifference && links.linked(&ka, &kb) {
        Disposition::Linked
    } else {
        Disposition::Pending
    }
}

/// Classifies every pair of MCP bindings in different sources, in item order. A pair gives one
/// record per drift type that applies, so a credential difference sits beside a structural one and
/// neither hides the other.
pub fn classify(
    inv: &Inventory,
    links: &AliasLinks,
    intentional: &IntentionalDifferences,
) -> Vec<Drift> {
    let items: Vec<&Item> = inv.items.iter().filter(|i| usable(i)).collect();
    let mut out = Vec::new();
    for (n, a) in items.iter().enumerate() {
        for b in &items[n + 1..] {
            if a.source == b.source {
                continue;
            }
            let (Some(ma), Some(mb)) = (mcp(a), mcp(b)) else {
                continue;
            };
            let (fa, fb) = (ma.fingerprint.identity(), mb.fingerprint.identity());
            let same_name = a.name == b.name;
            let same_endpoint = matches!((fa, fb), (Some(x), Some(y)) if x == y);
            let rec = |kind: DriftType, fields: Vec<String>| Drift {
                kind,
                a: a.id,
                b: Some(b.id),
                surface: None,
                disposition: disposition(kind, a, b, links, intentional),
                fields,
            };
            if same_name && same_endpoint {
                let (xa, xb) = (arg_texts(ma), arg_texts(mb));
                let mut fields = Vec::new();
                if ma.enabled != mb.enabled {
                    fields.push("enabled".to_owned());
                }
                if ma.transport != mb.transport {
                    fields.push("transport".to_owned());
                }
                if xa != xb {
                    let pins_only = xa.len() == xb.len()
                        && xa.iter().zip(&xb).all(|(p, q)| unpinned(p) == unpinned(q));
                    if pins_only {
                        out.push(rec(DriftType::VersionDrift, vec!["args".to_owned()]));
                    } else {
                        fields.push("args".to_owned());
                    }
                }
                if !fields.is_empty() {
                    out.push(rec(DriftType::StructuralDifference, fields));
                }
                if creds(ma) != creds(mb) {
                    out.push(rec(DriftType::CredentialBindingDifference, Vec::new()));
                }
                let only_a: Vec<&String> = ma
                    .unknown_fields
                    .iter()
                    .filter(|f| !mb.unknown_fields.contains(f))
                    .collect();
                let only_b: Vec<&String> = mb
                    .unknown_fields
                    .iter()
                    .filter(|f| !ma.unknown_fields.contains(f))
                    .collect();
                if !only_a.is_empty() || !only_b.is_empty() {
                    let mut f: Vec<String> = only_a.into_iter().chain(only_b).cloned().collect();
                    f.sort();
                    out.push(rec(DriftType::UnsupportedField, f));
                }
            } else if same_name && fa.is_some() && fb.is_some() {
                out.push(rec(DriftType::NameCollision, Vec::new()));
            } else if !same_name && same_endpoint {
                out.push(rec(DriftType::AliasDifference, Vec::new()));
                if creds(ma) != creds(mb) {
                    out.push(rec(DriftType::CredentialBindingDifference, Vec::new()));
                }
            }
        }
    }
    out
}

/// The logical MCPs that exist on some surface and not on `target`: one record per missing
/// logical MCP, naming a binding that has it. A binding with another name but the same endpoint on
/// the target counts as present (that is an alias difference, not a missing binding).
pub fn missing_in(
    inv: &Inventory,
    target: &SurfaceId,
    intentional: &IntentionalDifferences,
) -> Vec<Drift> {
    let items: Vec<&Item> = inv.items.iter().filter(|i| usable(i)).collect();
    let on_target: Vec<&&Item> = items
        .iter()
        .filter(|i| i.surfaces.contains(target))
        .collect();
    let mut seen: BTreeMap<String, ()> = BTreeMap::new();
    let mut out = Vec::new();
    for it in &items {
        if it.surfaces.contains(target) {
            continue;
        }
        let Some(m) = mcp(it) else { continue };
        let fp = m.fingerprint.identity();
        let present = on_target.iter().any(|t| {
            let Some(tm) = mcp(t) else { return false };
            match (fp, tm.fingerprint.identity()) {
                (Some(x), Some(y)) => x == y,
                _ => t.name == it.name,
            }
        });
        if present {
            continue;
        }
        let key = match fp {
            Some((v, q, h)) => format!("{v}/{}/{h}", q as u8),
            None => format!("name/{}", it.name),
        };
        if seen.insert(key, ()).is_some() {
            continue;
        }
        let disp = if intentional.contains(
            DriftType::MissingBinding,
            &BindingKey::of(it),
            &BindingKey {
                path: target.0.clone(),
                entry: String::new(),
                name: it.name.clone(),
            },
        ) {
            Disposition::Intentional
        } else {
            Disposition::Pending
        };
        out.push(Drift {
            kind: DriftType::MissingBinding,
            a: it.id,
            b: None,
            surface: Some(target.clone()),
            disposition: disp,
            fields: Vec::new(),
        });
    }
    out
}

/// The key to mark a missing binding as intentionally absent on `target`.
pub fn missing_key(target: &SurfaceId, name: &str) -> BindingKey {
    BindingKey {
        path: target.0.clone(),
        entry: String::new(),
        name: name.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_version_pin_is_stripped_from_an_argument() {
        assert_eq!(unpinned("pkg@1.2.3"), "pkg");
        assert_eq!(unpinned("@scope/pkg@2"), "@scope/pkg");
        assert_eq!(unpinned("tool==1.0"), "tool");
        assert_eq!(unpinned("tool>=1.0"), "tool");
        assert_eq!(unpinned("--flag"), "--flag");
    }

    #[test]
    fn the_seven_types_are_closed_and_labelled() {
        assert_eq!(DriftType::ALL.len(), 7);
        let labels: BTreeSet<_> = DriftType::ALL.iter().map(|d| d.label()).collect();
        assert_eq!(labels.len(), 7);
    }

    #[test]
    fn alias_links_and_intentional_marks_are_order_independent() {
        let k = |n: &str| BindingKey {
            path: format!("p/{n}"),
            entry: String::new(),
            name: n.into(),
        };
        let mut l = AliasLinks::default();
        l.link(k("b"), k("a"));
        assert!(l.linked(&k("a"), &k("b")));
        l.unlink(&k("a"), &k("b"));
        assert!(l.is_empty());
        let mut i = IntentionalDifferences::default();
        i.mark(DriftType::CredentialBindingDifference, k("x"), k("y"));
        assert!(i.contains(DriftType::CredentialBindingDifference, &k("y"), &k("x")));
        assert!(!i.contains(DriftType::NameCollision, &k("y"), &k("x")));
    }
}
