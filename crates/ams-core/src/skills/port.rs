//! The ports of the skills command center: the staged runner (implemented by `ams-platform` with the real
//! `node` process and by [`FakeRunner`] here), the listing of skill folders, and the store of install
//! records and the telemetry choice. All of them are small; the logic is in the gate, the parsers and the
//! [`super::service::SkillsEngine`].

use std::collections::{BTreeMap, VecDeque};
use std::sync::Mutex;

use super::command::{RunnerAgent, SkillCommand, SourceKind};
use super::failure::SkillsFailure;
use super::gate::{PackageTree, StagedProfile};
use crate::ops::TargetPath;
use crate::process::CancelToken;

/// A staging profile for one operation. Opaque to the caller.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct StageId(pub u64);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Telemetry {
    Off,
    On,
}

/// The exact identity the runner check found (FR-MKT-1).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RunnerIdentity {
    pub node: (u32, u32, u32),
    pub runner_version: String,
}

/// How a runner run ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RunEnd {
    Exit(i32),
    Timeout,
    Cancelled,
    OutputLimit,
    SpawnFailed,
}

/// The output of one run: every string already redacted (the gateway never hands out raw text).
#[derive(Clone, Debug)]
pub struct RunOutput {
    pub end: RunEnd,
    pub out: String,
    pub err: String,
}

impl RunOutput {
    pub fn exit(&self) -> Option<i32> {
        match self.end {
            RunEnd::Exit(c) => Some(c),
            _ => None,
        }
    }
}

/// The staged runner. Every method works inside a staging profile under a sandbox folder; a real skill
/// root is never given to the runner.
pub trait SkillsRunnerPort: Send + Sync {
    /// Node 22.20 or later and the exact pinned runner (`--version`).
    fn check_runner(&self) -> Result<RunnerIdentity, SkillsFailure>;

    /// The redactor of the gateway: known roots become tokens, any other path becomes `<path>`, a URL's
    /// user info becomes `<credentials>`.
    fn redact(&self, text: &str) -> String;

    /// Creates a staging profile. The child environment of every run in it is cleared and allowlisted;
    /// with `Telemetry::Off` it holds the opt-out variables.
    fn begin(&self, label: &str, telemetry: Telemetry) -> Result<StageId, SkillsFailure>;

    /// Runs one command in the staging profile with a timeout and the cancel token. A run that is
    /// cancelled or times out has its whole process tree stopped.
    fn run(&self, stage: StageId, cmd: &SkillCommand, cancel: &CancelToken) -> RunOutput;

    /// Reads the staged profile for the gate: the requested skill roots below it, the lock, the other
    /// top-level entries and the watched folders outside it.
    fn inspect(
        &self,
        stage: StageId,
        agents: &[RunnerAgent],
        lock_required: bool,
    ) -> Result<StagedProfile, SkillsFailure>;

    /// The tree of a local source folder, for the gate before the runner is called. `None` when the source
    /// is not a readable folder here (the runner then reports it).
    fn read_source(&self, source: &str) -> Result<Option<PackageTree>, SkillsFailure>;

    /// The tree of the staging work folder (the result of `init`).
    fn work_tree(&self, stage: StageId) -> Result<PackageTree, SkillsFailure>;

    /// Removes the staging profile and everything in it.
    fn end(&self, stage: StageId);
}

/// Lists the skill folders of a root (the Installed tab).
pub trait SkillFolders: Send + Sync {
    /// Folder names directly below the root and whether each one is a link.
    fn list(&self, root: &TargetPath) -> Result<Vec<(String, bool)>, SkillsFailure>;
}

/// What AMS recorded when it installed a skill: the source it came from and the hash of every file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InstallRecord {
    pub kind: SourceKind,
    /// The source as typed, without user info.
    pub source: String,
    /// Relative path to sha256 (lower-case hex).
    pub files: BTreeMap<String, String>,
}

/// The records of installed skills and the telemetry choice of the user.
pub trait SkillsState: Send + Sync {
    fn record(&self, key: &str) -> Option<InstallRecord>;
    fn put_record(&self, key: &str, record: InstallRecord);
    fn drop_record(&self, key: &str);
    /// `None` until the user has seen the choice and made it (INV-16).
    fn telemetry(&self) -> Option<Telemetry>;
    fn set_telemetry(&self, t: Telemetry);
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// An in-memory [`SkillsState`].
#[derive(Debug, Default)]
pub struct MemoryState {
    records: Mutex<BTreeMap<String, InstallRecord>>,
    telemetry: Mutex<Option<Telemetry>>,
}

impl SkillsState for MemoryState {
    fn record(&self, key: &str) -> Option<InstallRecord> {
        lock(&self.records).get(key).cloned()
    }
    fn put_record(&self, key: &str, record: InstallRecord) {
        lock(&self.records).insert(key.to_owned(), record);
    }
    fn drop_record(&self, key: &str) {
        lock(&self.records).remove(key);
    }
    fn telemetry(&self) -> Option<Telemetry> {
        *lock(&self.telemetry)
    }
    fn set_telemetry(&self, t: Telemetry) {
        *lock(&self.telemetry) = Some(t);
    }
}

/// A scripted runner for tests: answers canned outputs and a canned staged profile, and records what it was
/// asked. No process, no file.
#[derive(Debug, Default)]
pub struct FakeRunner {
    pub identity: Mutex<Option<Result<RunnerIdentity, SkillsFailure>>>,
    pub outputs: Mutex<VecDeque<RunOutput>>,
    pub profile: Mutex<Option<StagedProfile>>,
    pub work: Mutex<PackageTree>,
    pub source: Mutex<Option<PackageTree>>,
    pub commands: Mutex<Vec<Vec<String>>>,
    pub begun: Mutex<Vec<(String, Telemetry)>>,
    pub ended: Mutex<Vec<StageId>>,
    next: Mutex<u64>,
}

impl FakeRunner {
    pub fn ready() -> Self {
        let f = Self::default();
        *lock(&f.identity) = Some(Ok(RunnerIdentity {
            node: (22, 20, 0),
            runner_version: super::command::PIN.to_owned(),
        }));
        f
    }
    pub fn push_output(&self, o: RunOutput) {
        lock(&self.outputs).push_back(o);
    }
    pub fn ok(out: &str) -> RunOutput {
        RunOutput {
            end: RunEnd::Exit(0),
            out: out.to_owned(),
            err: String::new(),
        }
    }
    pub fn set_profile(&self, p: StagedProfile) {
        *lock(&self.profile) = Some(p);
    }
    pub fn commands(&self) -> Vec<Vec<String>> {
        lock(&self.commands).clone()
    }
    pub fn live_stages(&self) -> usize {
        lock(&self.begun)
            .len()
            .saturating_sub(lock(&self.ended).len())
    }
}

impl SkillsRunnerPort for FakeRunner {
    fn check_runner(&self) -> Result<RunnerIdentity, SkillsFailure> {
        lock(&self.identity)
            .clone()
            .unwrap_or(Err(SkillsFailure::RunnerMissing))
    }
    fn redact(&self, text: &str) -> String {
        super::redact::Redactor::new().text(text)
    }
    fn begin(&self, label: &str, telemetry: Telemetry) -> Result<StageId, SkillsFailure> {
        lock(&self.begun).push((label.to_owned(), telemetry));
        let mut n = lock(&self.next);
        *n += 1;
        Ok(StageId(*n))
    }
    fn run(&self, _stage: StageId, cmd: &SkillCommand, cancel: &CancelToken) -> RunOutput {
        if let Ok(a) = cmd.args() {
            lock(&self.commands).push(a);
        }
        if cancel.is_cancelled() {
            return RunOutput {
                end: RunEnd::Cancelled,
                out: String::new(),
                err: String::new(),
            };
        }
        lock(&self.outputs).pop_front().unwrap_or(RunOutput {
            end: RunEnd::SpawnFailed,
            out: String::new(),
            err: String::new(),
        })
    }
    fn inspect(
        &self,
        _stage: StageId,
        _agents: &[RunnerAgent],
        _lock_required: bool,
    ) -> Result<StagedProfile, SkillsFailure> {
        lock(&self.profile)
            .clone()
            .ok_or(SkillsFailure::StagingFailed)
    }
    fn read_source(&self, _source: &str) -> Result<Option<PackageTree>, SkillsFailure> {
        Ok(lock(&self.source).clone())
    }
    fn work_tree(&self, _stage: StageId) -> Result<PackageTree, SkillsFailure> {
        Ok(lock(&self.work).clone())
    }
    fn end(&self, stage: StageId) {
        lock(&self.ended).push(stage);
    }
}

/// A [`SkillFolders`] over fixed data.
#[derive(Debug, Default)]
pub struct FakeFolderList(pub Mutex<BTreeMap<String, Vec<(String, bool)>>>);

impl SkillFolders for FakeFolderList {
    fn list(&self, root: &TargetPath) -> Result<Vec<(String, bool)>, SkillsFailure> {
        Ok(lock(&self.0).get(&root.0).cloned().unwrap_or_default())
    }
}
