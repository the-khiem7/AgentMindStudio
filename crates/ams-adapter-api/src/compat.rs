//! Compatibility of one portable MCP entry between two clients (TST-42, AMS-D11). Each adapter
//! declares how its client spells an entry (`McpFacts`); `convert` classifies one entry shape
//! from a source client to a target client and returns plain-language text. The classes are the
//! `Compat` words: exact, convertible, partial, unsupported and blocked. A partial conversion is
//! never writable by default (AMS-D11). Credential values are never converted: a binding stays
//! with the client that holds it (AMS-D6), so every shape that carries one is partial at best.
use crate::model::Compat;
use serde::{Deserialize, Serialize};

/// How a client spells the enabled state of a server.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EnabledSpelling {
    /// The client has no switch to turn a server off.
    None,
    /// `enabled: bool`.
    Enabled,
    /// `disabled: bool`, inverted.
    Disabled,
}

/// How a client spells the launch line of a local server.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CommandSpelling {
    /// `command` string plus `args` array.
    StringAndArgs,
    /// One `command` array whose first element is the program.
    Array,
}

/// What a client can hold in one MCP entry. Declared in the descriptor of the adapter.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct McpFacts {
    pub local: bool,
    pub remote: bool,
    pub enabled: EnabledSpelling,
    pub command: CommandSpelling,
    /// The entry names its transport in a `type` member.
    pub type_member: bool,
    /// A map of environment values for a local server.
    pub env: bool,
    /// Headers or token references for a remote server.
    pub headers: bool,
    /// Prompted input placeholders (`${input:id}`).
    pub inputs: bool,
}

/// One kind of entry the matrix classifies.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EntryShape {
    LocalPlain,
    RemotePlain,
    DisabledEntry,
    LocalWithEnv,
    RemoteWithHeaders,
    InputPlaceholder,
    ClientOnlyField,
}

impl EntryShape {
    pub const ALL: [EntryShape; 7] = [
        Self::LocalPlain,
        Self::RemotePlain,
        Self::DisabledEntry,
        Self::LocalWithEnv,
        Self::RemoteWithHeaders,
        Self::InputPlaceholder,
        Self::ClientOnlyField,
    ];
}

/// The result of one classification.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Conversion {
    pub shape: EntryShape,
    pub class: Compat,
    /// Plain-language text for the plan review; names both clients, never a value.
    pub text: String,
}

/// Why a class was chosen; the key of the text table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Reason {
    SameClient,
    TargetNotWritable,
    Same,
    Respelled,
    NoOffSwitch,
    BindingsStay,
    NoPlace,
    NoPrompt,
    FieldsStay,
}

/// The conversion text as data. `{src}` and `{dst}` stand for the harness names.
const TEXT: [(Reason, &str); 9] = [
    (
        Reason::SameClient,
        "Both targets are {src}: the entry is copied as it is.",
    ),
    (
        Reason::TargetNotWritable,
        "{dst} has no verified write support yet, so this entry can be compared but not written to it.",
    ),
    (
        Reason::Same,
        "{src} and {dst} spell this entry the same way: it is copied as it is.",
    ),
    (
        Reason::Respelled,
        "{dst} spells this entry differently from {src}. The meaning is kept and AMS changes the field names for you.",
    ),
    (
        Reason::NoOffSwitch,
        "{dst} has no switch to turn a server off. The entry would be written switched on, so AMS does not write it by default.",
    ),
    (
        Reason::BindingsStay,
        "The structure is copied. Values for environment, headers and tokens stay with the client that holds them, so set them in {dst} yourself.",
    ),
    (
        Reason::NoPlace,
        "{dst} has no place for this part of the entry, so it cannot be converted.",
    ),
    (
        Reason::NoPrompt,
        "{src} asks for the value when the server starts. {dst} cannot ask, so this entry cannot be converted.",
    ),
    (
        Reason::FieldsStay,
        "Fields that only {src} knows are not carried to {dst}. The rest of the entry is copied.",
    ),
];

fn text_of(reason: Reason, src: &str, dst: &str) -> String {
    TEXT.iter()
        .find(|(r, _)| *r == reason)
        .map(|(_, t)| t.replace("{src}", src).replace("{dst}", dst))
        .unwrap_or_default()
}

/// Classifies one entry shape from `src` to `dst`. `None` when the source client cannot hold this
/// shape at all. `same_client` is true when both sides are the same adapter; `dst_writable` is
/// true when the target has a verified MCP write row.
pub fn convert(
    shape: EntryShape,
    src: &McpFacts,
    src_name: &str,
    dst: &McpFacts,
    dst_name: &str,
    same_client: bool,
    dst_writable: bool,
) -> Option<Conversion> {
    let applies = match shape {
        EntryShape::LocalPlain => src.local,
        EntryShape::RemotePlain => src.remote,
        EntryShape::DisabledEntry => src.enabled != EnabledSpelling::None,
        EntryShape::LocalWithEnv => src.local && src.env,
        EntryShape::RemoteWithHeaders => src.remote && src.headers,
        EntryShape::InputPlaceholder => src.inputs,
        EntryShape::ClientOnlyField => true,
    };
    if !applies {
        return None;
    }
    let (class, reason) = if !dst_writable {
        (Compat::Blocked, Reason::TargetNotWritable)
    } else if same_client {
        (Compat::Exact, Reason::SameClient)
    } else {
        match shape {
            EntryShape::LocalPlain if !dst.local => (Compat::Unsupported, Reason::NoPlace),
            EntryShape::LocalPlain if src.command != dst.command => {
                (Compat::Convertible, Reason::Respelled)
            }
            EntryShape::RemotePlain if !dst.remote => (Compat::Unsupported, Reason::NoPlace),
            EntryShape::RemotePlain if src.type_member != dst.type_member => {
                (Compat::Convertible, Reason::Respelled)
            }
            EntryShape::DisabledEntry if dst.enabled == EnabledSpelling::None => {
                (Compat::Partial, Reason::NoOffSwitch)
            }
            EntryShape::DisabledEntry if src.enabled != dst.enabled => {
                (Compat::Convertible, Reason::Respelled)
            }
            EntryShape::LocalWithEnv if !dst.local || !dst.env => {
                (Compat::Unsupported, Reason::NoPlace)
            }
            EntryShape::LocalWithEnv => (Compat::Partial, Reason::BindingsStay),
            EntryShape::RemoteWithHeaders if !dst.remote || !dst.headers => {
                (Compat::Unsupported, Reason::NoPlace)
            }
            EntryShape::RemoteWithHeaders => (Compat::Partial, Reason::BindingsStay),
            EntryShape::InputPlaceholder if !dst.inputs => (Compat::Unsupported, Reason::NoPrompt),
            EntryShape::ClientOnlyField => (Compat::Partial, Reason::FieldsStay),
            _ => (Compat::Exact, Reason::Same),
        }
    };
    Some(Conversion {
        shape,
        class,
        text: text_of(reason, src_name, dst_name),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const F: McpFacts = McpFacts {
        local: true,
        remote: true,
        enabled: EnabledSpelling::Enabled,
        command: CommandSpelling::StringAndArgs,
        type_member: false,
        env: true,
        headers: true,
        inputs: false,
    };

    #[test]
    fn every_reason_has_text_and_no_placeholder_is_left() {
        for (_, t) in TEXT {
            assert!(!t.is_empty());
        }
        for shape in EntryShape::ALL {
            let c = convert(shape, &F, "A", &F, "B", false, true);
            if let Some(c) = c {
                assert!(!c.text.contains('{'), "{:?}", c.text);
            }
        }
    }

    #[test]
    fn a_target_without_a_transport_is_unsupported() {
        let dst = McpFacts { remote: false, ..F };
        let c = convert(EntryShape::RemotePlain, &F, "A", &dst, "B", false, true).unwrap();
        assert_eq!(c.class, Compat::Unsupported);
    }
}
