//! Shared read rules for the two Markdown artefacts every adapter reads: skills (`SKILL.md` with
//! YAML front matter, TST-13 to TST-17) and instruction files (TST-18 to TST-27). The adapters
//! differ only in which files they declare and which activation flavour they apply; the parsing
//! is one function so the five adapters cannot drift apart. Pure: bytes in, data out.
use crate::frontmatter::{FrontMatter, Invalid, YamlValue, parse};
use crate::model::{
    Activation, ArtifactNote, InstructionArtifact, ObservationSet, ObservedSource, ParseState,
    ReadOutput, ReadState, SkillArtifact, SourceId,
};

/// Front-matter keys of the Agent Skills format. Any other key is client-only and is listed.
const SKILL_KNOWN: [&str; 6] = [
    "name",
    "description",
    "license",
    "metadata",
    "compatibility",
    "allowed-tools",
];

/// Longest skill name the Agent Skills format allows.
const SKILL_NAME_MAX: usize = 64;

fn state_of(s: ReadState) -> ParseState {
    match s {
        ReadState::Present => ParseState::Valid,
        ReadState::NotFound => ParseState::NotFound,
        ReadState::Unreadable | ReadState::TooLarge => ParseState::Unreadable,
    }
}

/// A valid skill name: 1 to 64 characters of lower-case ASCII letters, digits and single hyphens,
/// not starting or ending with a hyphen.
pub fn is_valid_skill_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= SKILL_NAME_MAX
        && !name.starts_with('-')
        && !name.ends_with('-')
        && !name.contains("--")
        && name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

fn text_of<'a>(entries: &'a [(String, YamlValue)], key: &str) -> Option<&'a str> {
    entries
        .iter()
        .find(|(k, _)| k == key)
        .and_then(|(_, v)| v.as_text())
}

/// Reads one `<dir>/SKILL.md` observation. `entry` is the path below the skill root.
pub fn parse_skill(source: &SourceId, o: &ObservedSource) -> SkillArtifact {
    let dir_name = o.entry.split('/').next().unwrap_or_default().to_owned();
    let mut art = SkillArtifact {
        source: source.clone(),
        entry: o.entry.clone(),
        dir_name,
        name: None,
        description: None,
        state: state_of(o.state),
        notes: Vec::new(),
        unknown_fields: Vec::new(),
        linked: o.linked,
    };
    if o.state != ReadState::Present {
        return art;
    }
    let fm = parse(&o.bytes);
    if fm.bom() {
        art.notes.push(ArtifactNote::Bom);
    }
    match fm {
        FrontMatter::Absent { .. } => {
            art.state = ParseState::Malformed;
            art.notes.push(ArtifactNote::NoFrontMatter);
        }
        FrontMatter::Invalid { kind, .. } => {
            art.state = ParseState::Malformed;
            art.notes.push(if kind == Invalid::Yaml {
                ArtifactNote::YamlInvalid
            } else {
                ArtifactNote::InvalidFrontMatter
            });
        }
        FrontMatter::Valid { entries, .. } => {
            art.name = text_of(&entries, "name").map(str::to_owned);
            art.description = text_of(&entries, "description")
                .map(str::trim)
                .filter(|d| !d.is_empty())
                .map(str::to_owned);
            art.unknown_fields = entries
                .iter()
                .map(|(k, _)| k.as_str())
                .filter(|k| !SKILL_KNOWN.contains(k))
                .map(str::to_owned)
                .collect();
            let name_ok = art.name.as_deref().is_some_and(is_valid_skill_name);
            if !name_ok {
                art.notes.push(ArtifactNote::InvalidName);
            }
            if art.description.is_none() {
                art.notes.push(ArtifactNote::MissingDescription);
            }
            if !name_ok || art.description.is_none() {
                art.state = ParseState::Malformed;
            } else if art.name.as_deref() != Some(art.dir_name.as_str()) {
                art.notes.push(ArtifactNote::NameDirMismatch);
            }
        }
    }
    art
}

/// How an adapter classifies the activation of a Markdown instruction file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InstructionFlavor {
    /// Loaded in every session whatever the front matter says (Codex, Copilot CLI).
    AlwaysOn,
    /// Listed without a claim about activation: the client's behaviour is not verified.
    Listed,
    /// Kiro steering: `inclusion` and `fileMatchPattern` (AGENTS.md is always on).
    Kiro,
    /// Copilot in VS Code: `applyTo` glob or a semantic `description`.
    CopilotVsCode,
}

/// True when the content, after an optional byte-order mark, is only whitespace.
pub fn is_blank(bytes: &[u8]) -> bool {
    let body = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    body.iter().all(u8::is_ascii_whitespace)
}

fn pattern_of(v: &YamlValue) -> Option<String> {
    match v {
        YamlValue::Text(t) if !t.trim().is_empty() => Some(t.trim().to_owned()),
        YamlValue::List(l) if !l.is_empty() => Some(l.join(", ")),
        _ => None,
    }
}

fn kiro_activation(entries: &[(String, YamlValue)], notes: &mut Vec<ArtifactNote>) -> Activation {
    let Some(mode) = text_of(entries, "inclusion") else {
        return Activation::NotStated;
    };
    match mode {
        "always" => Activation::Always,
        "manual" => Activation::Manual,
        "fileMatch" => {
            let pattern = entries
                .iter()
                .find(|(k, _)| k == "fileMatchPattern")
                .and_then(|(_, v)| pattern_of(v));
            if pattern.is_none() {
                notes.push(ArtifactNote::MissingActivationField);
            }
            Activation::FileMatch { pattern }
        }
        "auto" => {
            let has = |k| text_of(entries, k).is_some_and(|t| !t.trim().is_empty());
            let complete = has("name") && has("description");
            if !complete {
                notes.push(ArtifactNote::MissingActivationField);
            }
            Activation::Auto { complete }
        }
        _ => {
            notes.push(ArtifactNote::UnknownActivationValue);
            Activation::Unknown
        }
    }
}

fn vscode_activation(entries: &[(String, YamlValue)]) -> Activation {
    if let Some(p) = entries
        .iter()
        .find(|(k, _)| k == "applyTo")
        .and_then(|(_, v)| pattern_of(v))
    {
        return if p == "**" {
            Activation::AllFiles
        } else {
            Activation::FileMatch { pattern: Some(p) }
        };
    }
    if text_of(entries, "description").is_some_and(|d| !d.trim().is_empty()) {
        Activation::Semantic
    } else {
        Activation::NotStated
    }
}

/// Reads one instruction Markdown file. `title` is the file name shown to the user.
pub fn parse_instruction(
    source: &SourceId,
    title: &str,
    o: &ObservedSource,
    flavor: InstructionFlavor,
) -> InstructionArtifact {
    let mut art = InstructionArtifact {
        source: source.clone(),
        entry: o.entry.clone(),
        title: title.to_owned(),
        activation: if flavor == InstructionFlavor::AlwaysOn {
            Activation::Always
        } else {
            Activation::NotStated
        },
        precedence: None,
        selected: None,
        state: state_of(o.state),
        notes: Vec::new(),
        linked: o.linked,
    };
    if o.state != ReadState::Present {
        return art;
    }
    if o.bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
        art.notes.push(ArtifactNote::Bom);
    }
    if is_blank(&o.bytes) {
        art.state = ParseState::Empty;
        art.notes.push(ArtifactNote::EmptyInstruction);
        return art;
    }
    match flavor {
        InstructionFlavor::AlwaysOn | InstructionFlavor::Listed => {}
        InstructionFlavor::Kiro | InstructionFlavor::CopilotVsCode => {
            match parse(&o.bytes) {
                FrontMatter::Absent { .. } => {
                    if flavor == InstructionFlavor::Kiro && title == "AGENTS.md" {
                        art.activation = Activation::Always;
                    }
                }
                FrontMatter::Invalid { .. } => art.notes.push(ArtifactNote::InvalidFrontMatter),
                FrontMatter::Valid { entries, .. } => {
                    art.activation = if flavor == InstructionFlavor::Kiro {
                        if title == "AGENTS.md" {
                            Activation::Always
                        } else {
                            kiro_activation(&entries, &mut art.notes)
                        }
                    } else {
                        vscode_activation(&entries)
                    };
                }
            }
            if flavor == InstructionFlavor::Kiro
                && title == "AGENTS.md"
                && art.activation == Activation::NotStated
            {
                art.activation = Activation::Always;
            }
        }
    }
    art
}

/// Records the parse state of a folder source: `NotFound` when the folder is missing, `Empty`
/// when it exists and holds no entry, otherwise `Valid`.
fn folder_state(id: &SourceId, obs: &ObservationSet, out: &mut ReadOutput) -> bool {
    let marker = obs.entries(id).find(|o| o.entry.is_empty());
    let state = match marker.map(|o| o.state) {
        None | Some(ReadState::NotFound) => ParseState::NotFound,
        Some(ReadState::Unreadable | ReadState::TooLarge) => ParseState::Unreadable,
        Some(ReadState::Present) if obs.entries(id).all(|o| o.entry.is_empty()) => {
            ParseState::Empty
        }
        Some(ReadState::Present) => ParseState::Valid,
    };
    out.parse_states.insert(id.clone(), state);
    state == ParseState::Valid
}

/// Reads every `<name>/SKILL.md` observed below a `SkillRoot` source. A missing root is a valid
/// empty state (TST-38), not an error.
pub fn read_skill_root(id: &SourceId, obs: &ObservationSet) -> ReadOutput {
    let mut out = ReadOutput::default();
    if folder_state(id, obs, &mut out) {
        for o in obs.entries(id).filter(|o| !o.entry.is_empty()) {
            out.skills.push(parse_skill(id, o));
        }
    }
    out
}

/// Reads every file observed below a `MarkdownDir` source as an instruction.
pub fn read_markdown_dir(
    id: &SourceId,
    obs: &ObservationSet,
    flavor: InstructionFlavor,
) -> ReadOutput {
    let mut out = ReadOutput::default();
    if folder_state(id, obs, &mut out) {
        for o in obs.entries(id).filter(|o| !o.entry.is_empty()) {
            let title = o.entry.rsplit('/').next().unwrap_or(&o.entry);
            out.instructions
                .push(parse_instruction(id, title, o, flavor));
        }
    }
    out
}

/// Reads one Markdown file source as an instruction. An absent file yields only its parse state.
pub fn read_markdown_file(
    id: &SourceId,
    title: &str,
    obs: &ObservationSet,
    flavor: InstructionFlavor,
) -> ReadOutput {
    let mut out = ReadOutput::default();
    let Some(o) = obs.get(id) else {
        return out;
    };
    let art = parse_instruction(id, title, o, flavor);
    out.parse_states.insert(id.clone(), art.state);
    if o.state == ReadState::Present {
        out.instructions.push(art);
    }
    out
}
#[cfg(test)]
mod tests {
    use super::*;

    fn obs(entry: &str, bytes: &[u8]) -> ObservedSource {
        let mut o = ObservedSource::present(SourceId("s".into()), bytes.to_vec(), [0; 32]);
        o.entry = entry.to_owned();
        o
    }
    fn skill(entry: &str, text: &str) -> SkillArtifact {
        parse_skill(&SourceId("s".into()), &obs(entry, text.as_bytes()))
    }

    #[test]
    fn skill_name_rule() {
        for ok in ["a", "ams-valid-skill", "a1-b2"] {
            assert!(is_valid_skill_name(ok), "{ok}");
        }
        for bad in ["", "Bad Name", "-a", "a-", "a--b", "A", "a_b"] {
            assert!(!is_valid_skill_name(bad), "{bad}");
        }
        assert!(!is_valid_skill_name(&"a".repeat(65)));
    }

    #[test]
    fn valid_skill_lists_the_client_field() {
        let s = skill(
            "ams-a/SKILL.md",
            "---\nname: ams-a\ndescription: d\nlicense: MIT\nmetadata:\n  a: b\nx-ams-unknown-field: kept\n---\nbody\n",
        );
        assert_eq!(s.state, ParseState::Valid);
        assert_eq!(s.unknown_fields, ["x-ams-unknown-field"]);
        assert!(s.notes.is_empty());
    }

    #[test]
    fn skill_failures() {
        let bad = skill(
            "Bad Name/SKILL.md",
            "---\nname: Bad Name With Spaces\n---\nx",
        );
        assert_eq!(bad.state, ParseState::Malformed);
        assert_eq!(
            bad.notes,
            [ArtifactNote::InvalidName, ArtifactNote::MissingDescription]
        );
        let colon = skill("a/SKILL.md", "---\nname: a\ndescription: Use: this\n---\n");
        assert_eq!(colon.notes, [ArtifactNote::YamlInvalid]);
        let plain = skill("a/SKILL.md", "# Plain\n");
        assert_eq!(plain.notes, [ArtifactNote::NoFrontMatter]);
        let mism = skill(
            "ams-dir/SKILL.md",
            "---\nname: ams-other\ndescription: d\n---\n",
        );
        assert_eq!(mism.state, ParseState::Valid);
        assert_eq!(mism.notes, [ArtifactNote::NameDirMismatch]);
    }

    #[test]
    fn skill_bom_is_flagged_not_fatal() {
        let mut b = vec![0xEF, 0xBB, 0xBF];
        b.extend_from_slice(b"---\nname: a\ndescription: d\n---\n");
        let s = parse_skill(&SourceId("s".into()), &obs("a/SKILL.md", &b));
        assert_eq!(s.state, ParseState::Valid);
        assert_eq!(s.notes, [ArtifactNote::Bom]);
    }

    fn instr(title: &str, text: &str, f: InstructionFlavor) -> InstructionArtifact {
        parse_instruction(
            &SourceId("s".into()),
            title,
            &obs(title, text.as_bytes()),
            f,
        )
    }

    #[test]
    fn kiro_modes() {
        let k = InstructionFlavor::Kiro;
        assert_eq!(
            instr("a.md", "---\ninclusion: always\n---\nx", k).activation,
            Activation::Always
        );
        assert_eq!(
            instr(
                "a.md",
                "---\ninclusion: fileMatch\nfileMatchPattern: \"**/*.rs\"\n---\nx",
                k
            )
            .activation,
            Activation::FileMatch {
                pattern: Some("**/*.rs".into())
            }
        );
        let missing = instr("a.md", "---\ninclusion: fileMatch\n---\nx", k);
        assert_eq!(missing.notes, [ArtifactNote::MissingActivationField]);
        let auto = instr("a.md", "---\ninclusion: auto\nname: n\n---\nx", k);
        assert_eq!(auto.activation, Activation::Auto { complete: false });
        let unk = instr("a.md", "---\ninclusion: sometimes\n---\nx", k);
        assert_eq!(unk.notes, [ArtifactNote::UnknownActivationValue]);
        assert_eq!(
            instr("AGENTS.md", "# x\n", k).activation,
            Activation::Always
        );
        assert_eq!(instr("a.md", "# x\n", k).activation, Activation::NotStated);
    }

    #[test]
    fn vscode_modes_and_invalid_front_matter() {
        let v = InstructionFlavor::CopilotVsCode;
        assert_eq!(
            instr("a", "---\napplyTo: \"**\"\n---\nx", v).activation,
            Activation::AllFiles
        );
        assert_eq!(
            instr("a", "---\ndescription: d\n---\nx", v).activation,
            Activation::Semantic
        );
        let bad = instr("a", "---\napplyTo: [unclosed\n---\nx", v);
        assert_eq!(bad.state, ParseState::Valid);
        assert_eq!(bad.notes, [ArtifactNote::InvalidFrontMatter]);
    }

    #[test]
    fn empty_and_whitespace_only_are_empty_warnings() {
        for t in ["", "  \n\t\n"] {
            let a = instr("a.md", t, InstructionFlavor::AlwaysOn);
            assert_eq!(a.state, ParseState::Empty);
            assert_eq!(a.notes, [ArtifactNote::EmptyInstruction]);
        }
    }
}
