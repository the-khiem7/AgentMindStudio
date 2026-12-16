//! Effective-layer and shadowing analysis, and MCP identity (AMS-D8, AMS-D39). Pure functions
//! over the normalized inventory; no client is named (INV-10).
//!
//! * MCP: per surface and name, the closest layer is effective and a farther layer stays visible
//!   as `Shadowed`. Two candidates in the same closest layer (two profile files, `kilo.json` and
//!   `kilo.jsonc`) are `Contested`: no winner is invented.
//! * Skills: same-name skills are never merged and no winner is invented, whatever the layer
//!   (introduction 5.1, TST-16); every candidate is `Contested`.
//! * Instructions are listed as found; selection among alternatives is the adapter's data.
//! * Identity: the endpoint fingerprint plus aliases, never the name alone. Same name with a
//!   different endpoint is a collision; a different name with the same endpoint is a linked-alias
//!   candidate; nothing is linked or merged here, and credential values are never compared.
use std::collections::{BTreeMap, BTreeSet};

use ams_adapter_api::model::{CredentialForm, ParseState, SurfaceId};

use crate::inventory::{
    Inventory, Item, ItemBody, ItemId, ItemKind, Relation, RelationKind, SurfaceVisibility,
    Visibility,
};

/// Hard cap on pairs per relation kind, so a hostile folder of identical names cannot make the
/// analysis quadratic without bound.
pub const MAX_RELATIONS: usize = 100_000;

/// Runs both analyses and stores the result in the inventory.
pub fn analyze(inv: &mut Inventory) {
    let vis = visibility(&inv.items);
    for (item, v) in inv.items.iter_mut().zip(vis) {
        item.visibility = v;
    }
    inv.relations = relations(&inv.items);
}

fn skill_key(item: &Item) -> String {
    match &item.body {
        ItemBody::Skill(s) => s
            .name
            .as_ref()
            .map_or_else(|| s.dir_name.as_str().to_owned(), |n| n.as_str().to_owned()),
        _ => item.name.clone(),
    }
}

/// Visibility of every item on each of its surfaces, in item order.
fn visibility(items: &[Item]) -> Vec<Vec<SurfaceVisibility>> {
    // (surface, kind, name) -> candidate item indexes
    let mut groups: BTreeMap<(&SurfaceId, ItemKind, String), Vec<usize>> = BTreeMap::new();
    let keys: Vec<String> = items
        .iter()
        .map(|i| {
            if i.kind == ItemKind::Skill {
                skill_key(i)
            } else {
                i.name.clone()
            }
        })
        .collect();
    for (idx, item) in items.iter().enumerate() {
        if item.kind == ItemKind::Instruction {
            continue;
        }
        for s in &item.surfaces {
            groups
                .entry((s, item.kind, keys[idx].clone()))
                .or_default()
                .push(idx);
        }
    }
    let mut out: Vec<Vec<SurfaceVisibility>> = vec![Vec::new(); items.len()];
    for ((surface, kind, _), members) in &groups {
        for &idx in members {
            let v = match kind {
                ItemKind::Skill => {
                    if members.len() > 1 {
                        Visibility::Contested
                    } else {
                        Visibility::Effective
                    }
                }
                _ => mcp_visibility(items, members, idx),
            };
            out[idx].push(SurfaceVisibility {
                surface: (*surface).clone(),
                visibility: v,
            });
        }
    }
    for (idx, item) in items.iter().enumerate() {
        if item.kind == ItemKind::Instruction {
            out[idx] = item
                .surfaces
                .iter()
                .map(|s| SurfaceVisibility {
                    surface: s.clone(),
                    visibility: Visibility::Effective,
                })
                .collect();
        }
    }
    out
}

fn mcp_visibility(items: &[Item], members: &[usize], idx: usize) -> Visibility {
    let top = members
        .iter()
        .map(|&m| items[m].layer.rank)
        .max()
        .unwrap_or(0);
    let at_top: Vec<usize> = members
        .iter()
        .copied()
        .filter(|&m| items[m].layer.rank == top)
        .collect();
    if items[idx].layer.rank < top {
        // the closest candidate names the shadowing item; with a tie there is no single winner
        return match at_top.as_slice() {
            [one] => Visibility::Shadowed { by: items[*one].id },
            _ => Visibility::Contested,
        };
    }
    if at_top.len() > 1 {
        Visibility::Contested
    } else {
        Visibility::Effective
    }
}

fn cred_set(item: &Item) -> BTreeSet<(CredentialForm, &str)> {
    match &item.body {
        ItemBody::Mcp(m) => m
            .credential_refs
            .iter()
            .map(|c| (c.form, c.name.as_str()))
            .collect(),
        _ => BTreeSet::new(),
    }
}

fn push(out: &mut Vec<Relation>, kind: RelationKind, a: ItemId, b: ItemId) {
    if out.len() < MAX_RELATIONS && a != b {
        let (a, b) = if a < b { (a, b) } else { (b, a) };
        out.push(Relation { kind, a, b });
    }
}

/// MCP identity relations and skill collisions. Sorted and de-duplicated.
fn relations(items: &[Item]) -> Vec<Relation> {
    let mut out = Vec::new();
    let mcp: Vec<&Item> = items
        .iter()
        .filter(|i| {
            i.kind == ItemKind::Mcp && matches!(i.state, ParseState::Valid | ParseState::Ambiguous)
        })
        .collect();

    let mut by_fp: BTreeMap<(u8, u8, &str), Vec<&Item>> = BTreeMap::new();
    let mut by_name: BTreeMap<&str, Vec<&Item>> = BTreeMap::new();
    for i in &mcp {
        by_name.entry(i.name.as_str()).or_default().push(i);
        if let ItemBody::Mcp(m) = &i.body
            && let Some((v, q, h)) = m.fingerprint.identity()
        {
            by_fp.entry((v, q as u8, h)).or_default().push(i);
        }
    }
    for group in by_fp.values() {
        for (n, a) in group.iter().enumerate() {
            for b in &group[n + 1..] {
                let kind = if a.name == b.name {
                    RelationKind::SameLogical
                } else {
                    RelationKind::LinkedAliasCandidate
                };
                push(&mut out, kind, a.id, b.id);
                if cred_set(a) != cred_set(b) {
                    push(&mut out, RelationKind::CredentialBindingsDiffer, a.id, b.id);
                }
            }
        }
    }
    for group in by_name.values() {
        for (n, a) in group.iter().enumerate() {
            for b in &group[n + 1..] {
                let fa = mcp_identity(a);
                let fb = mcp_identity(b);
                // an item that cannot be fingerprinted is never called a collision
                if let (Some(fa), Some(fb)) = (fa, fb)
                    && fa != fb
                {
                    push(&mut out, RelationKind::NameCollision, a.id, b.id);
                }
            }
        }
    }

    // skills: same name in two places is a collision or a possible duplicate, never a merge
    let mut skills: BTreeMap<String, Vec<&Item>> = BTreeMap::new();
    for i in items.iter().filter(|i| i.kind == ItemKind::Skill) {
        skills.entry(skill_key(i)).or_default().push(i);
    }
    for group in skills.values() {
        for (n, a) in group.iter().enumerate() {
            for b in &group[n + 1..] {
                let same = a.content_hash.is_some() && a.content_hash == b.content_hash;
                let kind = if same {
                    RelationKind::PossibleDuplicate
                } else {
                    RelationKind::NameCollision
                };
                push(&mut out, kind, a.id, b.id);
            }
        }
    }
    out.sort();
    out.dedup();
    out
}

fn mcp_identity(i: &Item) -> Option<(u8, u8, &str)> {
    match &i.body {
        ItemBody::Mcp(m) => m.fingerprint.identity().map(|(v, q, h)| (v, q as u8, h)),
        _ => None,
    }
}
