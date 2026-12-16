//! Shared post-write check: do the semantic changes of a plan show in what the adapter read back?
//! Pure; used by every adapter that implements `Applier::verify`.
use crate::model::{FieldChange, FieldValue, ReadOutput, Transport};

/// Field name that stands for the whole entry (a server) in a `FieldChange`.
pub const ENTRY_FIELD: &str = "<entry>";

/// True when every change is visible in `read`: an added entry exists, a removed entry is gone and
/// every portable field has its planned value. Fields the plan does not name are not compared.
pub fn changes_hold(changes: &[FieldChange], read: &ReadOutput) -> bool {
    changes.iter().all(|c| {
        let found = read.mcp.iter().find(|m| m.pointer == c.pointer);
        if c.field == ENTRY_FIELD {
            return match (&c.before, &c.after) {
                (_, Some(_)) => found.is_some(),
                (Some(_), None) => found.is_none(),
                (None, None) => true,
            };
        }
        let Some(m) = found else {
            // the entry was removed: its fields are gone with it
            return c.after.is_none();
        };
        match (c.field.as_str(), &c.after) {
            ("enabled", Some(FieldValue::Bool(b))) => m.enabled == Some(*b),
            ("url", Some(FieldValue::Text(u))) => {
                matches!(&m.transport, Transport::Remote { url } if url == u)
            }
            ("command", Some(FieldValue::Text(cmd))) => {
                matches!(&m.transport, Transport::Local { command, .. } if command == cmd)
            }
            ("args", Some(FieldValue::List(a))) => {
                matches!(&m.transport, Transport::Local { args, .. } if args == a)
            }
            _ => true,
        }
    })
}
