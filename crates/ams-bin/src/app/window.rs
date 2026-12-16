//! Window geometry in AMS's own settings (the application shell restores it at the next start).
//! A saved size of zero means "nothing saved yet".

use ams_store::settings::{self, Value};
use ams_ui::Geometry;

use super::{AppService, lock};

fn int(db: &ams_store::Connection, key: &str) -> Option<i64> {
    match settings::get(db, key) {
        Ok(Value::Int(n)) => Some(n),
        _ => None,
    }
}

impl AppService {
    /// The geometry the last run saved, or `None` when nothing usable was saved.
    pub fn saved_geometry(&self) -> Option<Geometry> {
        let db = lock(&self.db);
        let (w, h) = (int(&db, "ui.window_width")?, int(&db, "ui.window_height")?);
        if w <= 0 || h <= 0 {
            return None;
        }
        Some(Geometry {
            x: i32::try_from(int(&db, "ui.window_x")?).ok()?,
            y: i32::try_from(int(&db, "ui.window_y")?).ok()?,
            width: u32::try_from(w).ok()?,
            height: u32::try_from(h).ok()?,
            maximized: matches!(
                settings::get(&db, "ui.window_maximized"),
                Ok(Value::Bool(true))
            ),
        })
    }

    /// Remembers the geometry for the next start. A failure is logged and otherwise ignored: the
    /// window must close whatever the database says.
    pub fn save_geometry(&self, g: Geometry) {
        let db = lock(&self.db);
        let ok = settings::set(&db, "ui.window_x", &Value::Int(i64::from(g.x))).is_ok()
            && settings::set(&db, "ui.window_y", &Value::Int(i64::from(g.y))).is_ok()
            && settings::set(&db, "ui.window_width", &Value::Int(i64::from(g.width))).is_ok()
            && settings::set(&db, "ui.window_height", &Value::Int(i64::from(g.height))).is_ok()
            && settings::set(&db, "ui.window_maximized", &Value::Bool(g.maximized)).is_ok();
        if !ok {
            tracing::warn!(code = "geometry_not_saved");
        }
    }
}
