//! The compatibility matrix of every adapter pair in scope (TST-42), built from the descriptors
//! only: this crate names no client (INV-10). The text is data of `ams_adapter_api::compat`.
use crate::Registry;
use ams_adapter_api::capability::Operation;
use ams_adapter_api::compat::{EntryShape, convert};
use ams_adapter_api::model::{AdapterId, ArtifactKind, Compat, SourceId, SurfaceId};

/// One cell of the matrix: one entry shape from one client to another.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MatrixCell {
    pub from: AdapterId,
    pub to: AdapterId,
    pub shape: EntryShape,
    pub class: Compat,
    pub text: String,
}

/// Every ordered pair of adapters that declare `mcp_facts`, every entry shape the source can hold.
/// A target is writable when one of its MCP rows declares a write table with a mutation.
pub fn matrix(registry: &Registry) -> Vec<MatrixCell> {
    let mut out = Vec::new();
    let with_facts: Vec<_> = registry
        .entries()
        .iter()
        .filter_map(|e| e.descriptor.mcp_facts.as_ref().map(|f| (&e.descriptor, f)))
        .collect();
    for (sd, sf) in &with_facts {
        for (dd, df) in &with_facts {
            let writable = dd.rows.iter().any(|r| {
                r.artifact == ArtifactKind::McpServer
                    && r.write.as_ref().is_some_and(|w| {
                        w.operations
                            .iter()
                            .any(|o| *o != Operation::RestoreSnapshot)
                    })
            });
            for shape in EntryShape::ALL {
                if let Some(c) = convert(
                    shape,
                    sf,
                    &sd.harness,
                    df,
                    &dd.harness,
                    sd.id == dd.id,
                    writable,
                ) {
                    out.push(MatrixCell {
                        from: sd.id.clone(),
                        to: dd.id.clone(),
                        shape,
                        class: c.class,
                        text: c.text,
                    });
                }
            }
        }
    }
    out
}

/// The sentence a plan for a shared source must carry: the file is read by more surfaces than
/// the one the user picked, so the change reaches them too. `None` when the file has one consumer.
pub fn shared_source_note(
    registry: &Registry,
    adapter: &AdapterId,
    source: &SourceId,
    picked: &SurfaceId,
) -> Option<String> {
    let d = &registry.adapter(adapter)?.descriptor;
    let decl = d.sources.iter().find(|s| &s.id == source)?;
    let others: Vec<&str> = decl
        .consumers
        .iter()
        .filter(|c| *c != picked)
        .map(|c| c.0.as_str())
        .collect();
    if others.is_empty() {
        return None;
    }
    Some(format!(
        "This file is also read by {}. The change reaches them too.",
        others.join(", ")
    ))
}
