//! The read service: discover, read, parse and normalize every source of every registered
//! adapter (sourcecode 1.4, read-only scan). Platform access goes through the generic port traits
//! (`FsPort`, `LinkPort`), so the same code runs against the fakes in tests and against the real
//! bounded filesystem. A malformed, unreadable or oversized source yields a diagnostic for that
//! source and never stops the scan (TST-9, TST-37); a missing source is a valid empty state
//! (TST-38). Nothing here writes, starts a process or touches the network (TST-48).
use std::collections::BTreeMap;

use ams_adapter_api::AdapterEntry;
use ams_adapter_api::capability::{Confidence, Lookup};
use ams_adapter_api::error::{ErrorCode, SafeWarning};
use ams_adapter_api::model::{
    ArtifactKind, ArtifactNote, FollowUp, McpArtifact, ObservationSet, ObservedSource, ParseState,
    ReadOutput, ReadState, ScopeKind, SourceDecl, SourceId, SourceShape, SurfaceId, Transport,
};
use ams_adapter_api::tokens::{EnvSnapshot, dedupe_key, normalize_abs, resolve, tokenize};
use ams_registry::Registry;
use ams_registry::custom::CustomPath;
use sha2::{Digest, Sha256};

use crate::analysis::analyze;
use crate::fingerprint::{fingerprint_local, fingerprint_remote};
use crate::inventory::{
    Consumer, DiagCode, Diagnostic, FingerprintView, InstructionView, Inventory, Item, ItemBody,
    ItemId, ItemKind, Layer, LayerKind, McpView, Ownership, SkillView, Source, TransportKind,
    confidence_rank,
};
use crate::link::{LinkPort, NodeKind};
use crate::ports::{FsPort, PortError};
use crate::process::CancelToken;
use crate::redact::Redactor;

/// Bounds of one scan (AMS-D37): every limit is positive.
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    /// Ceiling per file read.
    pub max_file_bytes: usize,
    /// Entries listed per folder source (a guard, not a performance need).
    pub max_entries: usize,
    /// Follow-up references resolved per adapter.
    pub max_followups: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            max_file_bytes: 16 * 1024 * 1024,
            max_entries: 50_000,
            max_followups: 256,
        }
    }
}

/// A declared root: an absolute base path and the bounded filesystem opened on it. Every source
/// path must lie lexically under one of these (INV-23); the platform layer opens them.
#[derive(Debug)]
pub struct FsRoot<F> {
    pub base: String,
    pub fs: F,
}

/// Runs read-only scans. Holds no state between scans (INV-1: nothing is cached as authority).
#[derive(Debug)]
pub struct ReadService<'r, F> {
    registry: &'r Registry,
    roots: Vec<FsRoot<F>>,
    limits: Limits,
    redactor: Redactor,
    long_paths: Option<LongPaths>,
}

/// Expands an 8.3 short name to the long name of the same path (rule T9). The platform layer
/// provides it (GetLongPathNameW); None means the path cannot be expanded.
pub type LongPathFn = dyn Fn(&str) -> Option<String> + Send + Sync;

/// Holder of the optional long-path resolver, so the service stays Debug.
struct LongPaths(Box<LongPathFn>);

impl std::fmt::Debug for LongPaths {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("LongPaths")
    }
}

/// A resolved source before observation.
struct Rec {
    src: Source,
    root: usize,
    rel: String,
    suffix: Option<String>,
    obs: Vec<ObservedSource>,
}

/// One adapter read against one root set (the default user root, or one custom path).
struct Inst<'a> {
    entry: &'a AdapterEntry,
    env: EnvSnapshot,
    /// The user's environment: custom roots are shown by their full path, not by a token that
    /// would stand for the custom folder.
    display_env: EnvSnapshot,
    layer: Layer,
    /// Record index per declared source, `None` when the path did not resolve.
    decls: Vec<Option<usize>>,
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn parent_of(path: &str) -> String {
    path.rsplit_once('\\')
        .map_or_else(|| path.to_owned(), |(p, _)| p.to_owned())
}

fn join_entry(base: &str, entry: &str) -> String {
    if entry.is_empty() {
        base.to_owned()
    } else {
        format!("{base}\\{}", entry.replace('/', "\\"))
    }
}

/// `*` and `?` wildcards, ASCII case-insensitive (NTFS names).
fn wildcard(pat: &str, text: &str) -> bool {
    fn go(p: &[u8], t: &[u8]) -> bool {
        match p.split_first() {
            None => t.is_empty(),
            Some((b'*', rest)) => (0..=t.len()).any(|i| go(rest, &t[i..])),
            Some((b'?', rest)) => !t.is_empty() && go(rest, &t[1..]),
            Some((c, rest)) => {
                t.first().is_some_and(|x| x.eq_ignore_ascii_case(c)) && go(rest, &t[1..])
            }
        }
    }
    go(pat.as_bytes(), text.as_bytes())
}

fn state_priority(s: ParseState) -> u8 {
    match s {
        ParseState::Ambiguous => 7,
        ParseState::Malformed => 6,
        ParseState::UnsupportedSchema => 5,
        ParseState::Unreadable => 4,
        ParseState::Valid => 3,
        ParseState::Empty => 2,
        ParseState::NotFound => 1,
    }
}

fn artifact_kind(k: ItemKind) -> ArtifactKind {
    match k {
        ItemKind::Mcp => ArtifactKind::McpServer,
        ItemKind::Skill => ArtifactKind::Skill,
        ItemKind::Instruction => ArtifactKind::Instruction,
    }
}

impl<'r, F: FsPort + LinkPort> ReadService<'r, F> {
    pub fn new(registry: &'r Registry, roots: Vec<FsRoot<F>>, limits: Limits) -> Self {
        Self {
            registry,
            roots,
            limits,
            redactor: Redactor::new(),
            long_paths: None,
        }
    }

    /// Sets the resolver that expands an 8.3 short name before the dedupe key is built, so one
    /// file never appears under a short and a long spelling (rule T9). Without it a path with a
    /// short-name segment is used as written.
    #[must_use]
    pub fn with_long_paths(
        mut self,
        resolver: impl Fn(&str) -> Option<String> + Send + Sync + 'static,
    ) -> Self {
        self.long_paths = Some(LongPaths(Box::new(resolver)));
        self
    }

    /// The declared roots, in the order given to `new`.
    pub fn roots(&self) -> &[FsRoot<F>] {
        &self.roots
    }

    /// The declared root an absolute path lies under (longest base wins) and the path relative to it.
    fn locate(&self, abs: &str) -> Option<(usize, String)> {
        let norm = normalize_abs(abs).ok()?;
        let key = dedupe_key(&norm);
        let mut best: Option<(usize, usize)> = None;
        for (i, r) in self.roots.iter().enumerate() {
            let Ok(b) = normalize_abs(&r.base) else {
                continue;
            };
            let bk = dedupe_key(&b);
            let bk = bk.trim_end_matches('\\');
            let under = key == bk || key.strip_prefix(bk).is_some_and(|r| r.starts_with('\\'));
            let len = bk.chars().count();
            if under && best.is_none_or(|(_, l)| len > l) {
                best = Some((i, len));
            }
        }
        let (i, len) = best?;
        let rest: String = norm.chars().skip(len).collect();
        Some((i, rest.trim_matches('\\').replace('\\', "/")))
    }

    /// Reads one file below a declared root for the raw view: at most max bytes, a linked file
    /// through the explicit display read. None when the path lies outside the declared roots,
    /// is not a file or cannot be read; Some((_, true)) with no bytes when the file is over max.
    pub fn read_for_display(&self, abs: &str, max: usize) -> Option<(Vec<u8>, bool)> {
        let (root, rel) = self.locate(abs)?;
        let fs = &self.roots[root].fs;
        let res = match fs.node_kind(&rel).ok()? {
            NodeKind::File => fs.read(&rel, max),
            NodeKind::Link => fs.read_linked(&rel, max),
            NodeKind::Missing | NodeKind::Dir => return None,
        };
        match res {
            Ok(b) => Some((b, false)),
            Err(PortError::TooLarge) => Some((Vec::new(), true)),
            Err(_) => None,
        }
    }

    fn observe_file(&self, root: usize, rel: &str) -> ObservedSource {
        let fs = &self.roots[root].fs;
        let mut o = ObservedSource::absent(SourceId(String::new()), ReadState::NotFound);
        let max = self.limits.max_file_bytes;
        let res = match fs.node_kind(rel) {
            Ok(NodeKind::Missing) => return o,
            Ok(NodeKind::File) => fs.read(rel, max),
            Ok(NodeKind::Link) => {
                o.linked = true;
                fs.read_linked(rel, max)
            }
            Ok(NodeKind::Dir) | Err(_) => {
                o.state = ReadState::Unreadable;
                return o;
            }
        };
        match res {
            Ok(b) => {
                o.sha256 = Sha256::digest(&b).into();
                o.bytes = b;
                o.state = ReadState::Present;
            }
            Err(PortError::TooLarge) => o.state = ReadState::TooLarge,
            Err(PortError::NotFound) => o.state = ReadState::NotFound,
            Err(_) => o.state = ReadState::Unreadable,
        }
        o
    }

    /// Marker (entry `""`) followed by the entries of a folder source, in name order.
    fn observe_dir(
        &self,
        root: usize,
        rel: &str,
        shape: SourceShape,
        suffix: Option<&str>,
        capped: &mut bool,
    ) -> Vec<ObservedSource> {
        let fs = &self.roots[root].fs;
        let mut marker = ObservedSource::absent(SourceId(String::new()), ReadState::NotFound);
        let names = match fs.node_kind(rel) {
            Ok(NodeKind::Missing) => return vec![marker],
            Ok(NodeKind::Dir) => fs.list(rel),
            Ok(NodeKind::Link) => {
                marker.linked = true;
                fs.list_linked(rel)
            }
            Ok(NodeKind::File) | Err(_) => {
                marker.state = ReadState::Unreadable;
                return vec![marker];
            }
        };
        let mut names = match names {
            Ok(n) => n,
            Err(_) => {
                marker.state = ReadState::Unreadable;
                return vec![marker];
            }
        };
        marker.state = ReadState::Present;
        names.sort();
        if names.len() > self.limits.max_entries {
            names.truncate(self.limits.max_entries);
            *capped = true;
        }
        let mut out = vec![marker];
        for name in names {
            let child = if rel.is_empty() {
                name.clone()
            } else {
                format!("{rel}/{name}")
            };
            match shape {
                SourceShape::SkillRoot => {
                    let Ok(kind) = fs.node_kind(&child) else {
                        continue;
                    };
                    if !matches!(kind, NodeKind::Dir | NodeKind::Link) {
                        continue;
                    }
                    let mut o = self.observe_file(root, &format!("{child}/SKILL.md"));
                    if o.state == ReadState::NotFound {
                        continue;
                    }
                    o.linked |= kind == NodeKind::Link;
                    o.entry = format!("{name}/SKILL.md");
                    out.push(o);
                }
                SourceShape::MarkdownDir => {
                    let sfx = suffix.unwrap_or(".md").to_ascii_lowercase();
                    if !name.to_ascii_lowercase().ends_with(&sfx) {
                        continue;
                    }
                    let mut o = self.observe_file(root, &child);
                    if o.state == ReadState::NotFound {
                        continue;
                    }
                    o.entry = name;
                    out.push(o);
                }
                SourceShape::File => {}
            }
        }
        out
    }

    /// Resolves the follow-up references of one adapter output with the same bounded discovery.
    fn resolve_followups(
        &self,
        inst: &Inst<'_>,
        recs: &[Rec],
        out: &ReadOutput,
        diags: &mut Vec<Diagnostic>,
    ) -> Vec<ObservedSource> {
        let adapter = &inst.entry.descriptor.id;
        let mut more = Vec::new();
        for (i, f) in out
            .followups
            .iter()
            .enumerate()
            .take(self.limits.max_followups)
        {
            let reject = |diags: &mut Vec<Diagnostic>, code| {
                diags.push(Diagnostic {
                    code,
                    adapter: Some(adapter.clone()),
                    decl: Some(f.source.clone()),
                    path: None,
                    entry: String::new(),
                    position: None,
                });
            };
            let Some(base) = self.followup_base(inst, recs, f) else {
                reject(diags, DiagCode::FollowupRejected);
                continue;
            };
            let segs: Vec<&str> = f.glob.split('/').filter(|s| !s.is_empty()).collect();
            let bad = |s: &str| s == ".." || s == "." || s.contains([':', '\\']);
            if segs.is_empty() || segs.iter().any(|s| bad(s)) {
                reject(diags, DiagCode::FollowupRejected);
                continue;
            }
            let wild = |s: &str| s.contains(['*', '?']);
            let any_wild = segs.iter().any(|s| wild(s));
            // expand segment by segment: a wildcard segment lists the folder reached so far
            let mut cands: Vec<(String, String)> = vec![(base.clone(), String::new())];
            for seg in &segs {
                let mut next: Vec<(String, String)> = Vec::new();
                for (abs, entry) in &cands {
                    let join = |n: &str| {
                        (
                            format!("{abs}\\{n}"),
                            if entry.is_empty() {
                                n.to_owned()
                            } else {
                                format!("{entry}/{n}")
                            },
                        )
                    };
                    if wild(seg) {
                        let Some((root, rel)) = self.locate(abs) else {
                            continue;
                        };
                        let fs = &self.roots[root].fs;
                        let names = match fs.node_kind(&rel) {
                            Ok(NodeKind::Dir) => fs.list(&rel).unwrap_or_default(),
                            Ok(NodeKind::Link) => fs.list_linked(&rel).unwrap_or_default(),
                            _ => Vec::new(),
                        };
                        let mut names: Vec<String> =
                            names.into_iter().filter(|n| wildcard(seg, n)).collect();
                        names.sort();
                        next.extend(names.iter().map(|n| join(n)));
                    } else {
                        next.push(join(seg));
                    }
                }
                next.truncate(self.limits.max_entries);
                cands = next;
            }
            for (abs, entry) in cands {
                let Some((root, rel)) = self.locate(&abs) else {
                    reject(diags, DiagCode::OutsideDeclaredRoots);
                    continue;
                };
                let mut o = self.observe_file(root, &rel);
                // a literal reference that is missing stays visible (TST-26); a wildcard that
                // matched a folder or nothing is not a reference
                let is_dir = matches!(self.roots[root].fs.node_kind(&rel), Ok(NodeKind::Dir));
                if any_wild && (o.state == ReadState::NotFound || is_dir) {
                    continue;
                }
                o.source = f.source.clone();
                o.entry = entry;
                o.followup = Some(i);
                more.push(o);
            }
        }
        more
    }
    /// The base folder of a follow-up: the folder of a file source, or the folder source itself.
    fn followup_base(&self, inst: &Inst<'_>, recs: &[Rec], f: &FollowUp) -> Option<String> {
        let di = inst
            .entry
            .descriptor
            .sources
            .iter()
            .position(|d| d.id == f.source)?;
        let rec = &recs[inst.decls[di]?];
        Some(if rec.src.shape == SourceShape::File {
            parent_of(&rec.src.path)
        } else {
            rec.src.path.clone()
        })
    }

    /// Runs one scan. `custom` are the user's extra roots; each makes one more layer per adapter.
    pub fn scan(
        &self,
        env: &EnvSnapshot,
        custom: &[CustomPath],
        cancel: &CancelToken,
    ) -> Inventory {
        let mut diags: Vec<Diagnostic> = Vec::new();
        let mut recs: Vec<Rec> = Vec::new();
        let mut by_key: BTreeMap<(String, SourceShape), usize> = BTreeMap::new();

        // 1. instances: the user root of every adapter, plus one per custom path
        let mut insts: Vec<Inst<'_>> = Vec::new();
        for e in self.registry.entries() {
            insts.push(Inst {
                entry: e,
                env: env.clone(),
                display_env: env.clone(),
                layer: Layer::user(),
                decls: Vec::new(),
            });
            for (k, c) in custom.iter().enumerate() {
                if c.adapter != e.descriptor.id {
                    continue;
                }
                let vars: Vec<(&str, &str)> = e
                    .tokens
                    .iter()
                    .map(|t| (t.env_var, c.root.as_str()))
                    .collect();
                insts.push(Inst {
                    entry: e,
                    env: EnvSnapshot::new(Some(&c.root), Some(&c.root), &vars),
                    display_env: env.clone(),
                    layer: Layer {
                        name: c.label.clone(),
                        kind: LayerKind::Custom,
                        rank: u8::try_from(k + 1).unwrap_or(u8::MAX),
                    },
                    decls: Vec::new(),
                });
            }
        }

        // 2. resolve every declared source; one record per resolved path, every consumer attached
        for inst in &mut insts {
            let e = inst.entry;
            for decl in &e.descriptor.sources {
                let rec = self.resolve_decl(e, decl, inst, &mut recs, &mut by_key, &mut diags);
                inst.decls.push(rec);
            }
        }

        // 3. observe each record once
        for rec in &mut recs {
            if cancel.is_cancelled() {
                diags.push(cancelled());
                return self.finish(Vec::new(), recs, diags);
            }
            let mut capped = false;
            rec.obs = match rec.src.shape {
                SourceShape::File => vec![self.observe_file(rec.root, &rec.rel)],
                shape => self.observe_dir(
                    rec.root,
                    &rec.rel,
                    shape,
                    rec.suffix.as_deref(),
                    &mut capped,
                ),
            };
            if capped {
                diags.push(Diagnostic {
                    code: DiagCode::EntryLimit,
                    adapter: None,
                    decl: None,
                    path: Some(rec.src.path.clone()),
                    entry: String::new(),
                    position: None,
                });
            }
            if let Some(first) = rec.obs.first() {
                rec.src.linked = first.linked;
                rec.src.read_state = first.state;
                if first.state == ReadState::Present {
                    if rec.src.shape == SourceShape::File {
                        rec.src.sha256 = Some(hex(&first.sha256));
                        rec.src.byte_length = Some(first.bytes.len() as u64);
                    } else {
                        // a folder source: one digest over the entry names and entry digests
                        let mut h = Sha256::new();
                        let mut total = 0u64;
                        for o in rec.obs.iter().skip(1) {
                            h.update(o.entry.as_bytes());
                            h.update([0]);
                            h.update(o.sha256);
                            total += o.bytes.len() as u64;
                        }
                        rec.src.sha256 = Some(hex(&h.finalize()));
                        rec.src.byte_length = Some(total);
                    }
                }
                let code = match first.state {
                    ReadState::Unreadable => Some(DiagCode::Adapter(ErrorCode::SourceUnreadable)),
                    ReadState::TooLarge => Some(DiagCode::SourceTooLarge),
                    _ => None,
                };
                if let Some(code) = code {
                    diags.push(Diagnostic {
                        code,
                        adapter: None,
                        decl: None,
                        path: Some(rec.src.path.clone()),
                        entry: String::new(),
                        position: None,
                    });
                }
            }
        }

        // 4. read, parse, normalize
        let mut b = Builder::default();
        for inst in &insts {
            if cancel.is_cancelled() {
                diags.push(cancelled());
                break;
            }
            self.read_instance(inst, &mut recs, &mut b, &mut diags);
        }
        self.finish_with(b, recs, diags)
    }

    fn finish(&self, items: Vec<Item>, recs: Vec<Rec>, diags: Vec<Diagnostic>) -> Inventory {
        let mut inv = Inventory {
            sources: recs.into_iter().map(|r| r.src).collect(),
            items,
            relations: Vec::new(),
            diagnostics: diags,
        };
        analyze(&mut inv);
        inv
    }

    fn finish_with(&self, b: Builder, recs: Vec<Rec>, diags: Vec<Diagnostic>) -> Inventory {
        let mut items = b.items;
        items.sort_by(|a, b| (a.kind, &a.path, &a.name).cmp(&(b.kind, &b.path, &b.name)));
        for (i, it) in items.iter_mut().enumerate() {
            it.id = ItemId(u32::try_from(i).unwrap_or(u32::MAX));
        }
        let mut diags = diags;
        diags.extend(b.diags);
        self.finish(items, recs, diags)
    }

    fn resolve_decl(
        &self,
        e: &AdapterEntry,
        decl: &SourceDecl,
        inst: &Inst<'_>,
        recs: &mut Vec<Rec>,
        by_key: &mut BTreeMap<(String, SourceShape), usize>,
        diags: &mut Vec<Diagnostic>,
    ) -> Option<usize> {
        let adapter = &e.descriptor.id;
        let mut diag = |code, path: Option<String>| {
            diags.push(Diagnostic {
                code,
                adapter: Some(adapter.clone()),
                decl: Some(decl.id.clone()),
                path,
                entry: String::new(),
                position: None,
            });
        };
        let mut r = match resolve(&decl.template, &inst.env, &e.tokens) {
            Ok(r) => r,
            Err(_) => {
                diag(DiagCode::PathUnresolved, None);
                return None;
            }
        };
        if r.short_name
            && let Some(lp) = &self.long_paths
            && let Some(long) = (lp.0)(&r.path)
            && let Ok(n) = normalize_abs(&long)
        {
            r.path = n;
        }
        let Some((root, rel)) = self.locate(&r.path) else {
            diag(DiagCode::OutsideDeclaredRoots, Some(r.path));
            return None;
        };
        let consumers = decl.consumers.iter().map(|s| Consumer {
            adapter: adapter.clone(),
            surface: s.clone(),
            decl: decl.id.clone(),
        });
        let key = (dedupe_key(&r.path), decl.shape);
        if let Some(&i) = by_key.get(&key) {
            for c in consumers {
                if !recs[i].src.consumers.contains(&c) {
                    recs[i].src.consumers.push(c);
                }
            }
            return Some(i);
        }
        let src = Source {
            key: key.0.clone(),
            token_path: tokenize(&r.path, &inst.display_env, &e.tokens),
            path: r.path,
            origin: r.origin,
            shape: decl.shape,
            format: decl.format,
            scope: decl.scope,
            layer: inst.layer.clone(),
            consumers: consumers.collect(),
            state: ParseState::NotFound,
            linked: false,
            read_state: ReadState::NotFound,
            byte_length: None,
            sha256: None,
            notes: Vec::new(),
            ambiguous_with: Vec::new(),
        };
        recs.push(Rec {
            src,
            root,
            rel,
            suffix: decl.suffix.clone(),
            obs: Vec::new(),
        });
        let i = recs.len() - 1;
        by_key.insert(key, i);
        Some(i)
    }

    fn read_instance(
        &self,
        inst: &Inst<'_>,
        recs: &mut [Rec],
        b: &mut Builder,
        diags: &mut Vec<Diagnostic>,
    ) {
        let e = inst.entry;
        let adapter = e.descriptor.id.clone();
        let Some(reader) = &e.reader else { return };
        let mut set = ObservationSet {
            sources: Vec::new(),
            env: inst.env.clone(),
        };
        for (di, decl) in e.descriptor.sources.iter().enumerate() {
            let Some(ri) = inst.decls[di] else { continue };
            for o in &recs[ri].obs {
                let mut o = o.clone();
                o.source = decl.id.clone();
                set.sources.push(o);
            }
        }
        let mut out = match reader.read(&set) {
            Ok(o) => o,
            Err(_) => {
                diags.push(Diagnostic {
                    code: DiagCode::AdapterFailed,
                    adapter: Some(adapter),
                    decl: None,
                    path: None,
                    entry: String::new(),
                    position: None,
                });
                return;
            }
        };
        let mut more = ObservationSet {
            sources: Vec::new(),
            env: inst.env.clone(),
        };
        if !out.followups.is_empty() {
            more.sources = self.resolve_followups(inst, recs, &out, diags);
            match reader.read_followup(&out, &more) {
                Ok(extra) => {
                    let followups = std::mem::take(&mut out.followups);
                    out.merge(extra);
                    out.followups = followups;
                }
                Err(_) => diags.push(Diagnostic {
                    code: DiagCode::AdapterFailed,
                    adapter: Some(adapter.clone()),
                    decl: None,
                    path: None,
                    entry: String::new(),
                    position: None,
                }),
            }
        }
        self.ingest(inst, recs, &out, &set, &more, b, diags);
    }

    #[allow(clippy::too_many_arguments)]
    fn ingest(
        &self,
        inst: &Inst<'_>,
        recs: &mut [Rec],
        out: &ReadOutput,
        set: &ObservationSet,
        more: &ObservationSet,
        b: &mut Builder,
        diags: &mut Vec<Diagnostic>,
    ) {
        let e = inst.entry;
        let adapter = &e.descriptor.id;
        let decl_rec = |id: &SourceId| -> Option<usize> {
            let di = e.descriptor.sources.iter().position(|d| &d.id == id)?;
            inst.decls[di]
        };
        // observation facts by (decl id, entry)
        let mut facts: BTreeMap<(&str, &str), (String, bool)> = BTreeMap::new();
        for o in set.sources.iter().chain(more.sources.iter()) {
            facts.insert(
                (o.source.0.as_str(), o.entry.as_str()),
                (hex(&o.sha256), o.linked),
            );
        }

        // parse states and source notes
        let mut ambiguous: Vec<usize> = Vec::new();
        for (id, st) in &out.parse_states {
            if let Some(ri) = decl_rec(id) {
                let cur = recs[ri].src.state;
                if state_priority(*st) > state_priority(cur) || cur == ParseState::NotFound {
                    recs[ri].src.state = *st;
                }
                if *st == ParseState::Ambiguous {
                    ambiguous.push(ri);
                }
            }
        }
        for n in &out.notes {
            if let Some(ri) = decl_rec(&n.source)
                && !recs[ri].src.notes.contains(&n.note)
            {
                recs[ri].src.notes.push(n.note);
            }
        }
        let paths: Vec<String> = ambiguous
            .iter()
            .map(|&i| recs[i].src.path.clone())
            .collect();
        for &ri in &ambiguous {
            recs[ri].src.ambiguous_with = paths
                .iter()
                .filter(|p| **p != recs[ri].src.path)
                .cloned()
                .collect();
        }

        // diagnostics for malformed sources: warnings carry the parser position
        let mut warnings: Vec<&SafeWarning> = out.warnings.iter().collect();
        let mut malformed: Vec<(SourceId, String)> = out
            .parse_states
            .iter()
            .filter(|(_, s)| **s == ParseState::Malformed)
            .map(|(id, _)| (id.clone(), String::new()))
            .collect();
        malformed.extend(
            out.entry_states
                .iter()
                .filter(|s| s.state == ParseState::Malformed)
                .map(|s| (s.source.clone(), s.entry.clone())),
        );
        for (id, entry) in malformed {
            let w = warnings
                .iter()
                .position(|w| w.code == ErrorCode::SourceMalformed)
                .map(|i| warnings.remove(i));
            diags.push(Diagnostic {
                code: DiagCode::Adapter(ErrorCode::SourceMalformed),
                adapter: Some(adapter.clone()),
                path: decl_rec(&id).map(|ri| join_entry(&base_of(&recs[ri].src), &entry)),
                decl: Some(id),
                entry,
                position: w.and_then(|w| w.diag).map(|d| (d.line, d.column)),
            });
        }
        for w in warnings {
            diags.push(Diagnostic {
                code: DiagCode::Adapter(w.code),
                adapter: Some(adapter.clone()),
                decl: None,
                path: None,
                entry: String::new(),
                position: w.diag.map(|d| (d.line, d.column)),
            });
        }

        // items
        for m in &out.mcp {
            let Some(ri) = decl_rec(&m.source) else {
                continue;
            };
            let linked = facts
                .get(&(m.source.0.as_str(), m.entry.as_str()))
                .is_some_and(|f| f.1);
            let body = ItemBody::Mcp(self.mcp_view(m, e, &inst.env));
            let state = match recs[ri].src.state {
                ParseState::Empty | ParseState::NotFound => ParseState::Valid,
                s => s,
            };
            b.add(
                self,
                e,
                recs,
                NewItem {
                    kind: ItemKind::Mcp,
                    name: m.name.clone(),
                    ri,
                    entry: m.entry.clone(),
                    discriminator: m.pointer.0.clone(),
                    state,
                    notes: Vec::new(),
                    linked: linked || recs[ri].src.linked,
                    content_hash: None,
                    body,
                    layer: inst.layer.clone(),
                    decl: m.source.clone(),
                },
            );
        }
        for s in &out.skills {
            let Some(ri) = decl_rec(&s.source) else {
                continue;
            };
            let hash = facts
                .get(&(s.source.0.as_str(), s.entry.as_str()))
                .map(|f| f.0.clone());
            let body = ItemBody::Skill(SkillView {
                name: s.name.as_deref().map(|n| self.redactor.redact_text(n)),
                dir_name: self.redactor.redact_text(&s.dir_name),
                description: s
                    .description
                    .as_deref()
                    .map(|d| self.redactor.redact_text(d)),
                unknown_fields: s.unknown_fields.clone(),
            });
            b.add(
                self,
                e,
                recs,
                NewItem {
                    kind: ItemKind::Skill,
                    name: s.name.clone().unwrap_or_else(|| s.dir_name.clone()),
                    ri,
                    entry: s.entry.clone(),
                    discriminator: String::new(),
                    state: s.state,
                    notes: s.notes.clone(),
                    linked: s.linked || recs[ri].src.linked,
                    content_hash: hash,
                    body,
                    layer: inst.layer.clone(),
                    decl: s.source.clone(),
                },
            );
        }
        for i in &out.instructions {
            let Some(ri) = decl_rec(&i.source) else {
                continue;
            };
            let hash = facts
                .get(&(i.source.0.as_str(), i.entry.as_str()))
                .map(|f| f.0.clone());
            let mut activation = i.activation.clone();
            if let ams_adapter_api::model::Activation::FileMatch { pattern: Some(p) } =
                &mut activation
            {
                *p = self.redactor.redact_text(p).as_str().to_owned();
            }
            let body = ItemBody::Instruction(InstructionView {
                title: self.redactor.redact_text(&i.title),
                activation,
                precedence: i.precedence,
                selected: i.selected,
            });
            b.add(
                self,
                e,
                recs,
                NewItem {
                    kind: ItemKind::Instruction,
                    name: i.title.clone(),
                    ri,
                    entry: i.entry.clone(),
                    discriminator: i.title.clone(),
                    state: i.state,
                    notes: i.notes.clone(),
                    linked: i.linked || recs[ri].src.linked,
                    content_hash: hash,
                    body,
                    layer: inst.layer.clone(),
                    decl: i.source.clone(),
                },
            );
        }
    }

    /// Normalized, redacted MCP view. The raw URL, command and arguments are used for the
    /// fingerprint and the redactor and then dropped.
    fn mcp_view(&self, m: &McpArtifact, e: &AdapterEntry, env: &EnvSnapshot) -> McpView {
        let (transport, endpoint, command, args, fp) = match &m.transport {
            Transport::Remote { url } => (
                TransportKind::Remote,
                Some(self.redactor.redact_url(url)),
                None,
                Vec::new(),
                fingerprint_remote(url),
            ),
            Transport::Local { command, args } => {
                let refs: Vec<&str> = args.iter().map(String::as_str).collect();
                (
                    TransportKind::Local,
                    None,
                    Some(self.redactor.redact_text(command)),
                    self.redactor.redact_args(args),
                    fingerprint_local(command, &refs, env, &e.tokens),
                )
            }
        };
        let (fingerprint, credential_in_url) = match fp {
            Ok(f) => (
                FingerprintView::Computed {
                    version: f.version,
                    quality: f.quality,
                    hash: f.hash_hex(),
                },
                f.credential_in_url,
            ),
            Err(u) => (FingerprintView::Unfingerprintable(u), false),
        };
        McpView {
            transport,
            endpoint,
            command,
            args,
            enabled: m.enabled,
            credential_refs: m.credential_refs.clone(),
            unknown_fields: m.unknown_fields.clone(),
            fingerprint,
            credential_in_url,
        }
    }

    fn confidence_of(
        &self,
        surfaces: &[SurfaceId],
        kind: ItemKind,
        scope: ScopeKind,
    ) -> Confidence {
        surfaces
            .iter()
            .map(
                |s| match self.registry.lookup(s, artifact_kind(kind), scope) {
                    Lookup::Known(r) => r.read_confidence,
                    Lookup::Unknown => Confidence::Unknown,
                },
            )
            .min_by_key(|c| confidence_rank(*c))
            .unwrap_or(Confidence::Unknown)
    }
}

fn cancelled() -> Diagnostic {
    Diagnostic {
        code: DiagCode::Cancelled,
        adapter: None,
        decl: None,
        path: None,
        entry: String::new(),
        position: None,
    }
}

/// The folder an artifact entry is relative to.
fn base_of(src: &Source) -> String {
    if src.shape == SourceShape::File {
        parent_of(&src.path)
    } else {
        src.path.clone()
    }
}

struct NewItem {
    kind: ItemKind,
    name: String,
    ri: usize,
    entry: String,
    discriminator: String,
    state: ParseState,
    notes: Vec<ArtifactNote>,
    linked: bool,
    content_hash: Option<String>,
    body: ItemBody,
    layer: Layer,
    decl: SourceId,
}

#[derive(Default)]
struct Builder {
    items: Vec<Item>,
    index: BTreeMap<(ItemKind, String, String), usize>,
    diags: Vec<Diagnostic>,
}

impl Builder {
    fn add<F: FsPort + LinkPort>(
        &mut self,
        svc: &ReadService<'_, F>,
        e: &AdapterEntry,
        recs: &[Rec],
        n: NewItem,
    ) {
        let src = &recs[n.ri].src;
        // a file source holds the item itself; entries of folders and follow-ups hang off a base
        let path = if src.shape == SourceShape::File && n.entry.is_empty() {
            src.path.clone()
        } else {
            join_entry(&base_of(src), &n.entry)
        };
        let consumers = e
            .descriptor
            .sources
            .iter()
            .find(|d| d.id == n.decl)
            .map(|d| d.consumers.clone())
            .unwrap_or_default();
        let key = (n.kind, dedupe_key(&path), n.discriminator.clone());
        if let Some(&i) = self.index.get(&key) {
            let it = &mut self.items[i];
            if !it.adapters.contains(&e.descriptor.id) {
                it.adapters.push(e.descriptor.id.clone());
                it.adapters.sort();
            }
            for s in consumers {
                if !it.surfaces.contains(&s) {
                    it.surfaces.push(s);
                }
            }
            it.surfaces.sort();
            it.confidence = svc.confidence_of(&it.surfaces, it.kind, it.scope);
            return;
        }
        let mut surfaces = consumers;
        surfaces.sort();
        let scope = src.scope;
        if n.state == ParseState::Malformed {
            self.diags.push(Diagnostic {
                code: DiagCode::Adapter(ErrorCode::SourceMalformed),
                adapter: Some(e.descriptor.id.clone()),
                decl: Some(n.decl.clone()),
                path: Some(path.clone()),
                entry: n.entry.clone(),
                position: None,
            });
        }
        let item = Item {
            id: ItemId(0),
            kind: n.kind,
            name: n.name,
            source: n.ri,
            path,
            entry: n.entry,
            adapters: vec![e.descriptor.id.clone()],
            confidence: svc.confidence_of(&surfaces, n.kind, scope),
            surfaces,
            layer: n.layer,
            scope,
            ownership: Ownership::from(scope),
            state: n.state,
            notes: n.notes,
            linked: n.linked,
            read_only: n.linked || n.kind == ItemKind::Instruction,
            content_hash: n.content_hash,
            body: n.body,
            visibility: Vec::new(),
        };
        self.index.insert(key, self.items.len());
        self.items.push(item);
    }
}
