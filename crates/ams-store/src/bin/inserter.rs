//! inserter <db>: inserts 3 rows per transaction in a loop until killed (H4.3).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::print_stdout,
    clippy::panic
)] // test code
use ams_store::*;
fn main() {
    let p = std::env::args().nth(1).unwrap();
    let mut c = open_and_prepare(std::path::Path::new(&p), STEPS, 0).unwrap();
    let start: i64 = c
        .query_row("SELECT coalesce(max(n),0) FROM note_count", [], |r| {
            r.get(0)
        })
        .unwrap();
    println!("READY");
    let mut n = start;
    loop {
        let tx = c
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .unwrap();
        for _ in 0..3 {
            n += 1;
            tx.execute("INSERT INTO note_count (n) VALUES (?1)", [n])
                .unwrap();
        }
        tx.commit().unwrap();
    }
}
