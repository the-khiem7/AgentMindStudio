//! scan_writer <db>: records small scan runs in a loop until killed (B4 reopen test). Every run has
//! 3 sources, 15 items, 15 aliases and 3 diagnostics, so a partial run is visible by its counts.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::print_stdout,
    clippy::panic
)] // test code
use ams_store::observation::{
    ArtefactKind, ClientRecord, Confidence, DetectionState, DiagnosticRecord, Format, ItemRecord,
    ParseState, ReadState, RunState, ScanRecord, Scope, SourceRecord,
};
use ams_store::scan::record_scan_run;
use ams_store::*;

fn main() {
    let p = std::env::args().nth(1).unwrap();
    let mut c = open_and_prepare(std::path::Path::new(&p), STEPS, 0).unwrap();
    let start: i64 = c
        .query_row("SELECT coalesce(max(seq),0) FROM scan_run", [], |r| {
            r.get(0)
        })
        .unwrap();
    println!("READY");
    let mut n = u32::try_from(start).unwrap();
    loop {
        n += 1;
        let mut id = [0u8; 16];
        id[12..].copy_from_slice(&n.to_be_bytes());
        let sources = (0..3)
            .map(|s| SourceRecord {
                key: format!("src{s}"),
                surface_id: "codex".into(),
                path_token: format!("$HOME/f{s}.toml"),
                scope: Scope::User,
                ownership: "user".into(),
                format: Format::Toml,
                confidence: Confidence::Verified,
                read_state: ReadState::Present,
                parse_state: ParseState::Valid,
                byte_length: Some(10),
                fingerprint: Some([s as u8; 32]),
                adapter_version: Some("1.0.0".into()),
                items: (0..5)
                    .map(|i| ItemRecord {
                        kind: ArtefactKind::McpServer,
                        identity: format!("item{i}"),
                        fingerprint: [i as u8; 32],
                        aliases: vec![format!("alias{i}")],
                    })
                    .collect(),
                diagnostics: vec![DiagnosticRecord {
                    code: "AMS-ADP-005".into(),
                    line: Some(1),
                    column: None,
                }],
            })
            .collect();
        let rec = ScanRecord {
            id,
            state: RunState::Completed,
            reason_code: None,
            started_at: i64::from(n),
            finished_at: i64::from(n),
            clients: vec![ClientRecord {
                surface_id: "codex".into(),
                version: Some("0.1.0".into()),
                state: DetectionState::Detected,
            }],
            sources,
        };
        record_scan_run(&mut c, &rec).unwrap();
    }
}
