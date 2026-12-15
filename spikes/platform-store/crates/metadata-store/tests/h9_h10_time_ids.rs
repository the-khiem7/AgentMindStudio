//! H9 time and H10 identifiers. Run: cargo test --release --test h9_h10_time_ids -- --nocapture --test-threads=1
use rusqlite::Connection;
use time::{Date, Month, OffsetDateTime, PrimitiveDateTime, Time, UtcOffset};
use uuid::{ContextV7, Timestamp, Uuid};

#[test]
fn h9_time() {
    let c = Connection::open_in_memory().unwrap();
    c.execute_batch("CREATE TABLE t (ms INTEGER NOT NULL) STRICT;").unwrap();
    let mut x: u64 = 0x1234_5678_9ABC_DEF1;
    let mut ok = 0;
    for _ in 0..1000 {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        // random instants between 1970 and 2200
        let ms = (x % 7_258_118_400_000) as i64;
        let dt = OffsetDateTime::from_unix_timestamp_nanos(ms as i128 * 1_000_000).unwrap();
        c.execute("INSERT INTO t VALUES (?1)", [dt.unix_timestamp() * 1000 + dt.millisecond() as i64]).unwrap();
        let back: i64 = c.query_row("SELECT ms FROM t ORDER BY rowid DESC LIMIT 1", [], |r| r.get(0)).unwrap();
        let dt2 = OffsetDateTime::from_unix_timestamp_nanos(back as i128 * 1_000_000).unwrap();
        if dt == dt2 && back == ms {
            ok += 1;
        }
    }
    println!("RESULT H9.1 1,000 random epoch-millisecond values (1970 to 2200) round-tripped through OffsetDateTime and an INTEGER column: {ok} identical");
    assert_eq!(ok, 1000);
    // local offset: main thread is not available in the test harness, so the call below runs on a test thread
    let tid = std::thread::current().name().map(|s| s.to_string());
    let r1 = UtcOffset::current_local_offset();
    let r2 = OffsetDateTime::now_local();
    println!("RESULT H9.2 on harness thread {tid:?}: UtcOffset::current_local_offset() = {:?}; OffsetDateTime::now_local() ok={}", r1, r2.is_ok());
    let spawned = std::thread::spawn(|| (UtcOffset::current_local_offset(), OffsetDateTime::now_local().is_ok())).join().unwrap();
    println!("RESULT H9.2 on a freshly spawned thread: current_local_offset = {:?}, now_local ok={}", spawned.0, spawned.1);
    // two fixed historic instants, one in January and one in July: offset in force then
    let jan = PrimitiveDateTime::new(Date::from_calendar_date(2023, Month::January, 15).unwrap(), Time::from_hms(12, 0, 0).unwrap()).assume_utc();
    let jul = PrimitiveDateTime::new(Date::from_calendar_date(2023, Month::July, 15).unwrap(), Time::from_hms(12, 0, 0).unwrap()).assume_utc();
    let (oj, ou) = (UtcOffset::local_offset_at(jan), UtcOffset::local_offset_at(jul));
    println!("RESULT H9.3 local offset at 2023-01-15T12:00Z = {oj:?}; at 2023-07-15T12:00Z = {ou:?} (a zone with daylight saving would differ between the two)");
    // threads at the same time: 8 threads call it concurrently
    let hs: Vec<_> = (0..8).map(|_| std::thread::spawn(|| (0..1000).filter(|_| OffsetDateTime::now_local().is_ok()).count())).collect();
    let total: usize = hs.into_iter().map(|h| h.join().unwrap()).sum();
    println!("RESULT H9.4 8 threads x 1,000 now_local() calls: {total} of 8000 returned a value");
    let fmt = time::format_description::well_known::Rfc3339;
    println!("RESULT H9.5 display example: UTC ms 1_800_000_000_000 -> {} (UTC with explicit offset label)", OffsetDateTime::from_unix_timestamp_nanos(1_800_000_000_000i128 * 1_000_000).unwrap().format(&fmt).unwrap());
}

#[test]
fn h10_identifiers() {
    let ctx = ContextV7::new();
    let n = 1_000_000;
    let mut prev: Option<Uuid> = None;
    let mut strictly = true;
    let mut set = std::collections::HashSet::with_capacity(n);
    let mut bits_ok = true;
    let t0 = std::time::Instant::now();
    for _ in 0..n {
        let u = Uuid::new_v7(Timestamp::now(&ctx));
        if let Some(p) = prev {
            strictly &= u > p;
        }
        bits_ok &= u.get_version_num() == 7 && (u.as_bytes()[8] & 0xC0) == 0x80;
        set.insert(u);
        prev = Some(u);
    }
    println!("RESULT H10.1 {n} UUID v7 through one ContextV7 in {:?}: strictly increasing={strictly}, unique={}, version 7 and RFC 4122 variant bits ok={bits_ok}", t0.elapsed(), set.len() == n);
    assert!(strictly && set.len() == n && bits_ok);
    // clock step back using the explicit constructor
    let ctx2 = ContextV7::new();
    let a = Uuid::new_v7(Timestamp::from_unix(&ctx2, 1_800_000_000, 0));
    let b = Uuid::new_v7(Timestamp::from_unix(&ctx2, 1_799_999_000, 0)); // 1,000 s earlier
    let ta = a.get_timestamp().unwrap().to_unix();
    let tb = b.get_timestamp().unwrap().to_unix();
    println!("RESULT H10.2 clock stepped back 1,000 s with ContextV7: first id embeds {ta:?}, second embeds {tb:?}; second > first (byte order)={}", b > a);
    let ctx3 = ContextV7::new();
    let a = Uuid::new_v7(Timestamp::from_unix(&ctx3, 1_800_000_000, 0));
    let b = Uuid::new_v7(Timestamp::from_unix(&ctx3, 1_799_999_000, 0));
    let _ = (a, b);
    // plain (context-free) v7: ordering follows the timestamp, so a step back sorts earlier
    let a = Uuid::new_v7(Timestamp::from_unix_time(1_800_000_000, 0, 0, 0));
    let b = Uuid::new_v7(Timestamp::from_unix_time(1_799_999_000, 0, 0, 0));
    println!("RESULT H10.2b without a shared context (explicit counter 0), the later-created id with the earlier timestamp sorts before: {} ; hence `seq`, not the id, is the order authority", b < a);
    // BLOB round trip
    let c = Connection::open_in_memory().unwrap();
    c.execute_batch("CREATE TABLE u (id BLOB NOT NULL CHECK (length(id)=16)) STRICT;").unwrap();
    let id = Uuid::new_v7(Timestamp::now(&ctx));
    c.execute("INSERT INTO u VALUES (?1)", [id]).unwrap();
    c.execute("INSERT INTO u VALUES (?1)", [id.as_bytes().to_vec()]).unwrap();
    let with_feature: Uuid = c.query_row("SELECT id FROM u LIMIT 1", [], |r| r.get(0)).unwrap();
    let raw: Vec<u8> = c.query_row("SELECT id FROM u LIMIT 1 OFFSET 1", [], |r| r.get(0)).unwrap();
    let len: i64 = c.query_row("SELECT length(id) FROM u LIMIT 1", [], |r| r.get(0)).unwrap();
    println!("RESULT H10.3 UUID as 16-byte BLOB: with the rusqlite `uuid` feature (ToSql/FromSql on Uuid) equal={}, stored length={len}; without the feature (as_bytes().to_vec() / Uuid::from_slice) equal={}", with_feature == id, Uuid::from_slice(&raw).unwrap() == id);
    assert!(with_feature == id && Uuid::from_slice(&raw).unwrap() == id && len == 16);
    // v5 stability
    let ns = Uuid::from_bytes([0xA1, 0xB2, 0xC3, 0xD4, 0, 0, 0x40, 0, 0x80, 0, 0, 0, 0, 0, 0, 1]);
    let v5 = Uuid::new_v5(&ns, b"token:src-root/skill/a0");
    println!("RESULT H10.4 UUID v5 from a fixed namespace and the token `token:src-root/skill/a0` = {v5} (stable across runs: expected constant in the test)");
    assert_eq!(v5.to_string(), Uuid::new_v5(&ns, b"token:src-root/skill/a0").to_string());
    assert_eq!(v5.to_string(), "5f75f4d2-2f8c-5ace-b1a3-9e6e787c3744", "UUID v5 must be stable across runs and builds");
}

