//! Registry and capability validator (SPK-5).
//! No client is named here (INV-10). Machine-checks INV-7, INV-8 and "missing row means unknown".
#![forbid(unsafe_code)]

pub mod compat;
pub mod custom;
pub mod detect;
pub mod range;

use ams_adapter_api::capability::{
    CapabilityRow, Confidence, Lookup, Maturity, Operation, Support,
};
use ams_adapter_api::model::{
    AdapterDescriptor, AdapterId, ArtifactKind, Format, ScopeKind, SourceShape, SurfaceId,
};
use ams_adapter_api::{AdapterEntry, CONTRACT_VERSION, RegisterFn};
use std::collections::BTreeSet;

/// Validation findings are rule ids, not prose, so tests assert on them and errors stay secret-free.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Rule {
    V01WriteNeedsOperation,
    V02WriteNeedsVerifiedRange,
    V03WriteNeedsVerifiedSchema,
    V04WriteNeedsUnknownFieldPreservation,
    V05WriteNeedsCredentialPreservation,
    V06WriteNeedsCommentPreservation,
    V07SupportedNeedsProofTests,
    V08InstructionCannotWrite,
    V09SurfaceNotDeclared,
    V10SourceNotDeclared,
    V11ConsumerNotDeclared,
    V12DuplicateRowKey,
    V13WriteNeedsPlannerAndApplier,
    V14ReadNeedsReader,
    V15ReadOnlyRowHasWrite,
    V16MaturityBelowVerifiedHasWrite,
    V17ContractUnsupported,
    V18MarkdownDirNeedsSuffix,
    V19DetectSurfaceNotDeclared,
    V20DuplicateSourceId,
    V21SkillWriteSurfaceOrSourceNotDeclared,
    V22VerifiedSkillWriteNeedsRangeAndProof,
    V23VerifiedSkillWriteNeedsVerifiedRead,
    V24DuplicateSkillWrite,
    V25SkillWriteNeedsSkillRootSource,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Finding {
    pub adapter: String,
    pub rule: Rule,
    pub row: Option<usize>,
}

#[derive(Debug)]
pub struct Registry {
    entries: Vec<AdapterEntry>,
}

impl Registry {
    /// Builds the registry or returns every finding. Nothing is partially registered.
    pub fn new(fns: &[RegisterFn]) -> Result<Self, Vec<Finding>> {
        let entries: Vec<AdapterEntry> = fns.iter().map(|f| f()).collect();
        let findings: Vec<Finding> = entries.iter().flat_map(validate).collect();
        if findings.is_empty() {
            Ok(Self { entries })
        } else {
            Err(findings)
        }
    }

    /// A missing row is `Unknown`, never `Unsupported` and never a default `false`.
    pub fn lookup(
        &self,
        surface: &SurfaceId,
        artifact: ArtifactKind,
        scope: ScopeKind,
    ) -> Lookup<'_> {
        for e in &self.entries {
            if let Some(r) = e
                .descriptor
                .rows
                .iter()
                .find(|r| &r.surface == surface && r.artifact == artifact && r.scope == scope)
            {
                return Lookup::Known(r);
            }
        }
        Lookup::Unknown
    }

    pub fn entries(&self) -> &[AdapterEntry] {
        &self.entries
    }

    /// The adapter registered under id.
    pub fn adapter(&self, id: &AdapterId) -> Option<&AdapterEntry> {
        self.entries.iter().find(|e| &e.descriptor.id == id)
    }
}

pub fn validate(e: &AdapterEntry) -> Vec<Finding> {
    let d: &AdapterDescriptor = &e.descriptor;
    let mut out = Vec::new();
    let mut push = |rule: Rule, row: Option<usize>| {
        out.push(Finding {
            adapter: d.id.0.clone(),
            rule,
            row,
        })
    };

    if !CONTRACT_VERSION.accepts(d.contract) {
        push(Rule::V17ContractUnsupported, None);
    }

    let surfaces: BTreeSet<&SurfaceId> = d.surfaces.iter().collect();
    let sources: BTreeSet<_> = d.sources.iter().map(|s| &s.id).collect();
    for s in &d.sources {
        if s.consumers.iter().any(|c| !surfaces.contains(c)) {
            push(Rule::V11ConsumerNotDeclared, None);
        }
    }

    let mut source_ids = BTreeSet::new();
    for s in &d.sources {
        if !source_ids.insert(&s.id) {
            push(Rule::V20DuplicateSourceId, None);
        }
        if s.shape == SourceShape::MarkdownDir && s.suffix.as_deref().is_none_or(str::is_empty) {
            push(Rule::V18MarkdownDirNeedsSuffix, None);
        }
    }
    for det in &d.detect {
        if !surfaces.contains(&det.surface) {
            push(Rule::V19DetectSurfaceNotDeclared, None);
        }
    }

    check_skill_writes(d, &mut push);

    let mut seen: BTreeSet<(&SurfaceId, ArtifactKind, ScopeKind)> = BTreeSet::new();
    for (i, r) in d.rows.iter().enumerate() {
        let i = Some(i);
        if !seen.insert((&r.surface, r.artifact, r.scope)) {
            push(Rule::V12DuplicateRowKey, i);
        }
        if !surfaces.contains(&r.surface) {
            push(Rule::V09SurfaceNotDeclared, i);
        }
        if !sources.contains(&r.source) {
            push(Rule::V10SourceNotDeclared, i);
        }
        if r.read != Support::Unknown && r.read != Support::Unsupported && e.reader.is_none() {
            push(Rule::V14ReadNeedsReader, i);
        }
        check_write(e, r, i, &mut push, d);
    }
    out
}

/// Skill write declarations are data for the folder writer. A verified one needs the same
/// evidence as a write row: a client range, proof tests, and a read row verified for the surface.
fn check_skill_writes(d: &AdapterDescriptor, push: &mut impl FnMut(Rule, Option<usize>)) {
    let mut seen = BTreeSet::new();
    for (i, w) in d.skill_writes.iter().enumerate() {
        let i = Some(i);
        let source = d.sources.iter().find(|s| s.id == w.source);
        if !d.surfaces.contains(&w.surface) || source.is_none() {
            push(Rule::V21SkillWriteSurfaceOrSourceNotDeclared, i);
        }
        if source.is_some_and(|s| s.shape != SourceShape::SkillRoot) {
            push(Rule::V25SkillWriteNeedsSkillRootSource, i);
        }
        if !seen.insert((&w.surface, &w.source)) {
            push(Rule::V24DuplicateSkillWrite, i);
        }
        if w.verified && (w.verified_client_range.is_none() || w.proof_tests.is_empty()) {
            push(Rule::V22VerifiedSkillWriteNeedsRangeAndProof, i);
        }
        let read_verified = d.rows.iter().any(|r| {
            r.surface == w.surface
                && r.artifact == ArtifactKind::Skill
                && r.source == w.source
                && r.read_confidence == Confidence::Verified
        });
        if w.verified && !read_verified {
            push(Rule::V23VerifiedSkillWriteNeedsVerifiedRead, i);
        }
    }
}

fn check_write(
    e: &AdapterEntry,
    r: &CapabilityRow,
    i: Option<usize>,
    push: &mut impl FnMut(Rule, Option<usize>),
    d: &AdapterDescriptor,
) {
    let Some(w) = &r.write else { return };

    // INV-8: instruction rows can never declare a mutation, whatever else they say.
    if r.artifact == ArtifactKind::Instruction {
        push(Rule::V08InstructionCannotWrite, i);
    }
    if r.read == Support::ReadOnly {
        push(Rule::V15ReadOnlyRowHasWrite, i);
    }

    // INV-7: a write capability exists only when its row is verified.
    if w.operations.is_empty()
        || w.operations
            .iter()
            .all(|o| *o == Operation::RestoreSnapshot)
    {
        push(Rule::V01WriteNeedsOperation, i);
    }
    if w.verified_client_range.is_none() {
        push(Rule::V02WriteNeedsVerifiedRange, i);
    }
    if w.schema_confidence != Confidence::Verified {
        push(Rule::V03WriteNeedsVerifiedSchema, i);
    }
    if !w.preservation.unknown_fields {
        push(Rule::V04WriteNeedsUnknownFieldPreservation, i);
    }
    if !w.preservation.credential_bindings {
        push(Rule::V05WriteNeedsCredentialPreservation, i);
    }

    // TST-7: formats that carry comments must prove comment preservation before a write.
    let comment_format = d
        .sources
        .iter()
        .find(|s| s.id == r.source)
        .map(|s| matches!(s.format, Format::Jsonc | Format::Toml))
        .unwrap_or(false);
    if comment_format && !w.preservation.comments {
        push(Rule::V06WriteNeedsCommentPreservation, i);
    }

    if r.maturity == Maturity::Supported && w.proof_tests.is_empty() {
        push(Rule::V07SupportedNeedsProofTests, i);
    }
    if r.maturity < Maturity::Verified {
        push(Rule::V16MaturityBelowVerifiedHasWrite, i);
    }
    if e.planner.is_none() || e.applier.is_none() {
        push(Rule::V13WriteNeedsPlannerAndApplier, i);
    }
}

// The tests of this crate live in crates/ams-proofs/tests/p5_contract.rs, so that the registry source
// names no client (INV-10): the tests build registries from real adapter crates.
