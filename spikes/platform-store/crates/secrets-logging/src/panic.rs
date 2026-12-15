//! S9 panic hook: logs code, location, thread and an incident id; never the payload.
use std::sync::Mutex;

static LAST_INCIDENT: Mutex<Option<String>> = Mutex::new(None);

pub fn last_incident() -> Option<String> {
    LAST_INCIDENT.lock().unwrap().clone()
}

pub fn install() {
    std::panic::set_hook(Box::new(|info| {
        let incident = uuid::Uuid::new_v4().simple().to_string()[..8].to_string();
        let (file, line) = info.location().map(|l| (l.file().to_string(), l.line())).unwrap_or_default();
        let thread = std::thread::current().name().unwrap_or("unnamed").to_string();
        // the payload (info.payload) is deliberately never read
        tracing::error!(code = "panic", file = %file, line, thread = %thread, incident_id = %incident);
        *LAST_INCIDENT.lock().unwrap() = Some(incident);
    }));
}
