//! H5 state machine. Run: cargo test --release --test h5_state -- --nocapture
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::print_stdout,
    clippy::panic
)] // test code
use ams_store::*;

const STATES: [&str; 11] = [
    "planned",
    "confirmed",
    "snapshotting",
    "applying",
    "verifying",
    "succeeded",
    "failed",
    "recovery_required",
    "recovering",
    "recovered",
    "partial_recovery",
];
const ALLOWED: [(&str, &str); 23] = [
    ("planned", "confirmed"),
    ("confirmed", "snapshotting"),
    ("snapshotting", "applying"),
    ("applying", "verifying"),
    ("verifying", "succeeded"),
    ("planned", "failed"),
    ("confirmed", "failed"),
    ("snapshotting", "failed"),
    ("applying", "failed"),
    ("verifying", "failed"),
    ("snapshotting", "recovery_required"),
    ("applying", "recovery_required"),
    ("verifying", "recovery_required"),
    ("recovering", "recovery_required"),
    ("recovery_required", "recovering"),
    ("recovering", "recovered"),
    ("recovering", "partial_recovery"),
    ("recovering", "failed"),
    ("confirmed", "succeeded"),
    ("snapshotting", "recovering"),
    ("applying", "recovering"),
    ("verifying", "recovering"),
    ("recovery_required", "failed"),
];

fn id(n: u8) -> [u8; 16] {
    let mut b = [0u8; 16];
    b[15] = n;
    b
}

#[test]
fn h5_transition_grid() {
    let dir = tempfile::tempdir().unwrap();
    let c = open_and_prepare(&dir.path().join("ams.db"), STEPS, 0).unwrap();
    let (mut ok, mut noop, mut rejected, mut wrong) = (0, 0, 0, 0);
    let mut terminal_out = 0;
    let mut n = 0u8;
    let mut msg = String::new();
    for from in STATES {
        for to in STATES {
            n = n.wrapping_add(1);
            let oid = [&id(n)[..], &[0u8; 0]].concat();
            c.execute("INSERT INTO operation (id, plan_id, state, created_at, updated_at) VALUES (?1, ?1, ?2, 1, 1)", rusqlite::params![oid, from]).unwrap();
            let r = c.execute(
                "UPDATE operation SET state=?1 WHERE id=?2",
                rusqlite::params![to, oid],
            );
            let allowed = ALLOWED.contains(&(from, to));
            match (&r, from == to, allowed) {
                (Ok(_), true, _) => noop += 1,
                (Ok(_), false, true) => ok += 1,
                (Err(e), false, false)
                    if e.to_string().contains("invalid_operation_transition") =>
                {
                    rejected += 1;
                    if matches!(
                        from,
                        "succeeded" | "failed" | "recovered" | "partial_recovery"
                    ) {
                        terminal_out += 1;
                    }
                }
                _ => {
                    wrong += 1;
                    msg.push_str(&format!("{from}->{to}: {r:?}; "));
                }
            }
        }
    }
    println!(
        "RESULT H5.1 11x11 grid (121 ordered pairs): allowed transitions succeeded={ok}/23, same-state updates (no change, accepted)={noop}, invalid pairs raising invalid_operation_transition={rejected}, unexpected={wrong} {msg}; outgoing attempts from the 4 terminal states rejected={terminal_out} of 40 (4 states x 10 other targets)"
    );
    assert_eq!(
        (ok, noop, rejected, wrong, terminal_out),
        (23, 11, 87, 0, 40)
    );
}

#[test]
fn h5_classification_and_deletion_guard() {
    let dir = tempfile::tempdir().unwrap();
    let mut c = open_and_prepare(&dir.path().join("ams.db"), STEPS, 0).unwrap();
    for (i, s) in STATES.iter().enumerate() {
        c.execute("INSERT INTO operation (id, plan_id, state, created_at, updated_at) VALUES (?1, ?1, ?2, 1, 1)", rusqlite::params![id(i as u8 + 1).to_vec(), s]).unwrap();
    }
    let changed = classify_startup(&c).unwrap();
    let rc: Vec<String> = c
        .prepare("SELECT state FROM operation WHERE reason_code='process_interrupted' ORDER BY seq")
        .unwrap()
        .query_map([], |r| r.get::<_, String>(0))
        .unwrap()
        .map(|x| x.unwrap())
        .collect();
    let now_states: Vec<(String, String)> = c
        .prepare("SELECT state, coalesce(reason_code,'') FROM operation ORDER BY seq")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap()
        .map(|x| x.unwrap())
        .collect();
    let all_rr = now_states
        .iter()
        .filter(|(s, _)| s == "recovery_required")
        .count();
    println!(
        "RESULT H5.2 startup classification over one operation per state: rows changed={changed}; rows carrying reason_code process_interrupted={}; operations now in recovery_required={all_rr} (1 pre-existing + 4 classified); the other 6 states untouched",
        rc.len()
    );
    assert_eq!(changed, 4);
    assert_eq!(all_rr, 5);
    // deletion guard
    let op = id(1).to_vec();
    let snap = id(100).to_vec();
    let tx = c.transaction().unwrap();
    tx.execute(
        "INSERT INTO snapshot (id, operation_id, created_at, verified) VALUES (?1,?2,1,1)",
        rusqlite::params![snap, op],
    )
    .unwrap();
    tx.execute(
        "INSERT INTO snapshot_entry VALUES (?1,'e0001','t','file',3,'sha256',zeroblob(32),1)",
        rusqlite::params![snap],
    )
    .unwrap();
    tx.commit().unwrap();
    let e1 = c
        .execute("DELETE FROM snapshot WHERE id=?1", [&snap])
        .unwrap_err()
        .to_string();
    let e2 = c
        .execute("DELETE FROM operation WHERE id=?1", [&op])
        .unwrap_err()
        .to_string();
    println!(
        "RESULT H5.3 deleting a snapshot that has entries -> {e1}; deleting an operation that has a snapshot -> {e2}"
    );
    c.execute("DELETE FROM snapshot_entry WHERE snapshot_id=?1", [&snap])
        .unwrap();
    c.execute("DELETE FROM snapshot WHERE id=?1", [&snap])
        .unwrap();
    println!("RESULT H5.3b after deleting children first, the parent deletes cleanly: true");
}
