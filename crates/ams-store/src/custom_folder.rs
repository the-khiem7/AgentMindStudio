//! Custom scan folders the user added (a tokenized path, never an absolute one).

use rusqlite::Connection;

use crate::observation::{Id, ObservationError, path_token};

/// One custom folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CustomFolder {
    /// Identifier (UUID v7).
    pub id: Id,
    /// The tokenized path.
    pub path_token: String,
    /// Whether scans include it.
    pub enabled: bool,
    /// UTC milliseconds.
    pub added_at: i64,
}

/// Adds a folder. A path that is already listed is a conflict.
pub fn add_custom_folder(c: &Connection, f: &CustomFolder) -> Result<(), ObservationError> {
    path_token("custom_folder.path_token", &f.path_token)?;
    c.execute(
        "INSERT INTO custom_folder (id, path_token, enabled, added_at) VALUES (?1,?2,?3,?4)",
        (&f.id[..], &f.path_token, i64::from(f.enabled), f.added_at),
    )?;
    Ok(())
}

/// Enables or disables a folder; returns whether it exists.
pub fn set_custom_folder_enabled(
    c: &Connection,
    id: Id,
    enabled: bool,
) -> Result<bool, ObservationError> {
    let n = c.execute(
        "UPDATE custom_folder SET enabled = ?2 WHERE id = ?1",
        (&id[..], i64::from(enabled)),
    )?;
    Ok(n == 1)
}

/// Removes a folder; returns whether it existed.
pub fn remove_custom_folder(c: &Connection, id: Id) -> Result<bool, ObservationError> {
    Ok(c.execute("DELETE FROM custom_folder WHERE id = ?1", [&id[..]])? == 1)
}

/// All folders in the order they were added.
pub fn list_custom_folders(c: &Connection) -> Result<Vec<CustomFolder>, ObservationError> {
    let mut st = c.prepare_cached(
        "SELECT id, path_token, enabled, added_at FROM custom_folder ORDER BY seq",
    )?;
    let rows = st.query_map([], |r| {
        Ok((
            r.get::<_, Vec<u8>>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, i64>(2)?,
            r.get::<_, i64>(3)?,
        ))
    })?;
    let mut out = Vec::new();
    for row in rows {
        let (id, path_token, enabled, added_at) = row?;
        out.push(CustomFolder {
            id: id.try_into().map_err(|_| ObservationError::Corrupt)?,
            path_token,
            enabled: enabled == 1,
            added_at,
        });
    }
    Ok(out)
}
