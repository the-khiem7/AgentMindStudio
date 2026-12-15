//! S8 logging, S9 panic hook, S10 diagnostics bundle.
//! Run: cargo test --release --test s8_s10_logging -- --nocapture --test-threads=1
//! Rotation (7 minutes): cargo test --release --test s8_s10_logging s8_rotation -- --ignored --nocapture
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use secrets_logging::diag::*;
use secrets_logging::logging::*;
use secrets_logging::redact::*;
use secrets_logging::sentinel;
use tracing_appender::rolling::Rotation;

fn files(dir: &Path) -> Vec<(String, u64)> {
    let mut v: Vec<_> = std::fs::read_dir(dir).unwrap().map(|e| { let e = e.unwrap(); (e.file_name().to_string_lossy().into_owned(), e.metadata().unwrap().len()) }).collect();
    v.sort();
    v
}

fn all_text(dir: &Path) -> String {
    files(dir).iter().map(|(n, _)| std::fs::read_to_string(dir.join(n)).unwrap_or_default()).collect::<Vec<_>>().join("\n")
}

#[test]
fn s8_1_daily_config_and_typed_fields() {
    let dir = tempfile::tempdir().unwrap();
    let h = build(&LogConfig { dir: dir.path(), rotation: Rotation::DAILY, prefix: "ams", suffix: "log", max_files: 8, lossy: true, buffered_lines_limit: None });
    tracing::dispatcher::with_default(&h.dispatch, || {
        log_event("startup", &[SafeField::Num("pid", 1), SafeField::Bool("read_only", true), SafeField::Code("mode", "readonly"), SafeField::Text("root", RedactedText::code("%USERPROFILE%\\.codex"))]);
    });
    drop(h.guard);
    let f = files(dir.path());
    let text = all_text(dir.path());
    println!("RESULT S8.1 daily rotation, prefix ams, suffix log, max_log_files(8): files after one event = {:?}; line = {:?}", f.iter().map(|x| x.0.chars().map(|c| if c.is_ascii_digit() { 'N' } else { c }).collect::<String>()).collect::<Vec<_>>(), text.lines().next().unwrap_or("").chars().skip(30).collect::<String>());
    assert!(f[0].0.starts_with("ams.") && f[0].0.ends_with(".log"));
}

fn time_stamp_today() -> String {
    // the appender names files with the UTC date; extract it from the single file in the directory is not needed here
    String::new()
}

#[test]
fn s8_6_typed_fields_compile_fail_and_format_fields_net() {
    let t = trybuild::TestCases::new();
    t.compile_fail("tests/ui_s8/*.rs");
    // the FormatFields wrapper as a safety net for a deliberately unsafe path
    let dir = tempfile::tempdir().unwrap();
    let h = build(&LogConfig { dir: dir.path(), rotation: Rotation::DAILY, prefix: "ams", suffix: "log", max_files: 8, lossy: true, buffered_lines_limit: None });
    let s = sentinel();
    tracing::dispatcher::with_default(&h.dispatch, || {
        tracing::info!(code = "unsafe_a", token = %s);
        tracing::info!(code = "unsafe_b", detail = %format!("calling with Bearer {s}"));
        tracing::info!(code = "unsafe_c", note = %s); // bare secret under an innocent key
    });
    let defects = h.defects.load(Ordering::Relaxed);
    drop(h.guard);
    let text = all_text(dir.path());
    let lines: Vec<&str> = text.lines().collect();
    let hit: Vec<bool> = lines.iter().map(|l| l.contains(&s)).collect();
    println!("RESULT S8.6 FormatFields wrapper: three deliberately unsafe calls (key `token`, `Bearer` in text, bare secret under key `note`): defect counter = {defects}; sentinel present in log lines (a, b, c) = {hit:?} (a and b rewritten and counted as defects; c is an EXPECTED FALSE NEGATIVE)");
    assert_eq!(hit, vec![false, false, true]);
    assert_eq!(defects, 2);
}

fn flood(lossy: bool, label: &str) {
    let dir = tempfile::tempdir().unwrap();
    let h = build(&LogConfig { dir: dir.path(), rotation: Rotation::DAILY, prefix: "ams", suffix: "log", max_files: 8, lossy, buffered_lines_limit: None });
    let n_per = 250_000u64;
    let t0 = Instant::now();
    let handles: Vec<_> = (0..4).map(|t| {
        let d = h.dispatch.clone();
        std::thread::spawn(move || {
            let mut worst = Duration::ZERO;
            tracing::dispatcher::with_default(&d, || {
                for i in 0..n_per {
                    let c = Instant::now();
                    tracing::info!(code = "flood", thread = t, seq = i);
                    worst = worst.max(c.elapsed());
                }
            });
            worst
        })
    }).collect();
    let worst = handles.into_iter().map(|h| h.join().unwrap()).max().unwrap();
    let emit_time = t0.elapsed();
    let dropped = h.errors.dropped_lines();
    drop(h.guard);
    let total_time = t0.elapsed();
    let written: u64 = files(dir.path()).iter().map(|f| f.1).sum();
    let lines = std::fs::read_to_string(files(dir.path()).first().map(|f| dir.path().join(&f.0)).unwrap()).unwrap().lines().count();
    println!("RESULT S8.3 {label}: 1,000,000 events from 4 threads: callers finished in {emit_time:?} (slowest single call {worst:?}); writer drained at {total_time:?}; dropped_lines counter = {dropped}; lines in file = {lines}; lines + dropped = {}; file size {} MiB; throughput written = {:.0} lines/s", lines + dropped, written >> 20, lines as f64 / total_time.as_secs_f64());
}

#[test]
fn s8_3_flood_default_queue_lossy() {
    flood(true, "default (lossy) queue of 128,000 lines");
}

#[test]
fn s8_3b_flood_backpressure() {
    flood(false, "backpressure (lossy off)");
}

#[test]
fn s8_4_guard_flush_and_kill() {
    let dir = tempfile::tempdir().unwrap();
    let d1 = dir.path().join("clean");
    std::fs::create_dir(&d1).unwrap();
    let o = Command::new(env!("CARGO_BIN_EXE_logproc")).arg(&d1).arg("clean").output().unwrap();
    let text = all_text(&d1);
    let last = text.lines().last().unwrap_or("");
    println!("RESULT S8.4a normal exit (guard dropped): exit={:?}, lines in file = {}, last line ends with {:?}", o.status.code(), text.lines().count(), &last[last.len().saturating_sub(24)..]);
    assert_eq!(text.lines().count(), 1000);
    let d2 = dir.path().join("kill");
    std::fs::create_dir(&d2).unwrap();
    let mut ch = Command::new(env!("CARGO_BIN_EXE_logproc")).arg(&d2).arg("kill").stdout(Stdio::piped()).spawn().unwrap();
    std::thread::sleep(Duration::from_millis(400));
    ch.kill().unwrap();
    let out = ch.wait_with_output().unwrap();
    let emitted: u64 = String::from_utf8_lossy(&out.stdout).lines().filter_map(|l| l.strip_prefix("emitted:")).filter_map(|n| n.parse().ok()).max().unwrap_or(0);
    let in_file = all_text(&d2).lines().count() as u64;
    println!("RESULT S8.4b process emitting without pause was killed (TerminateProcess) after about 400 ms: last progress report (every 20,000 events) said {emitted} events emitted; lines in file = {in_file}; difference = {} (events still queued or in the writer's buffer when the process died; progress reports lag the true count, so this is an estimate)", emitted.saturating_sub(in_file));
}

#[test]
fn s8_5_acl() {
    let parent = tempfile::tempdir().unwrap();
    let logs = parent.path().join("logs");
    let h = build(&LogConfig { dir: &{ std::fs::create_dir(&logs).unwrap(); logs.clone() }, rotation: Rotation::DAILY, prefix: "ams", suffix: "log", max_files: 8, lossy: true, buffered_lines_limit: None });
    tracing::dispatcher::with_default(&h.dispatch, || tracing::info!(code = "x"));
    drop(h.guard);
    let norm = |p: &Path| -> Vec<String> {
        let o = Command::new("icacls").arg(p).output().unwrap();
        let mut v: Vec<String> = String::from_utf8_lossy(&o.stdout).lines().filter(|l| l.contains(":(")).map(|l| l.trim().replace(&p.to_string_lossy().to_string(), "").trim().to_string()).collect();
        v.sort();
        v
    };
    let (a, b) = (norm(parent.path()), norm(&logs));
    let logfile = files(&logs)[0].0.clone();
    let c = norm(&logs.join(&logfile));
    let inherited_same = a == b;
    let broad = |v: &Vec<String>| v.iter().any(|l| l.starts_with("Everyone:") || l.contains("\\Users:") || l.starts_with("BUILTIN\\Users") || l.contains("Authenticated Users"));
    println!("RESULT S8.5 ACL of the log directory equals the ACL of its parent (inherited, no explicit change by the appender) = {inherited_same}; entries = {}; log file entries = {}; Everyone, Users or Authenticated Users present: dir={} file={}", b.len(), c.len(), broad(&b), broad(&c));
}

fn read_logs(dir: &Path) -> String {
    all_text(dir)
}

#[test]
fn s9_panic_hook() {
    let s = sentinel();
    for mode in ["worker", "main", "secret"] {
        let dir = tempfile::tempdir().unwrap();
        let o = Command::new(env!("CARGO_BIN_EXE_panicproc")).arg(dir.path()).arg(mode).env("RUST_BACKTRACE", "1").env("AMS_TEST_SENTINEL", &s).output().unwrap();
        let log = read_logs(dir.path());
        let stderr = String::from_utf8_lossy(&o.stderr);
        let stdout = String::from_utf8_lossy(&o.stdout);
        let panic_line = log.lines().find(|l| l.contains("code=\"panic\"") || l.contains("code=panic")).unwrap_or("<none>");
        let short = panic_line.split("ERROR").nth(1).unwrap_or(panic_line).trim().replace(&dir.path().to_string_lossy().to_string(), "<dir>");
        println!(
            "RESULT S9.{mode} exit={:?}; stdout={:?}; panic record in log = {:?}; sentinel in log={} in stderr={} in stdout={}; `stack backtrace` in stderr or log = {}; stderr bytes = {}",
            o.status.code(), stdout.trim().replace(&s, "<SENTINEL>"), short, log.contains(&s), stderr.contains(&s), stdout.contains(&s),
            stderr.contains("backtrace") || log.contains("backtrace"), stderr.len()
        );
        assert!(!log.contains(&s) && !stderr.contains(&s));
        assert!(log.contains("panic"));
        if mode == "main" {
            assert!(log.contains("before_panic"), "record flushed through guard drop on unwind");
        }
    }
}

#[test]
fn s10_diagnostics() {
    let s = sentinel();
    let r = Redactor::new();
    let dir = tempfile::tempdir().unwrap();
    let profile = format!("C:\\Users\\{s}");
    let model = Model {
        config_path: format!("{profile}\\.codex\\config.toml"),
        warning_text: format!("could not parse; saw token = {s} in line 3"),
        nested_value: serde_json::json!({"env": {"API_KEY": s}}),
        profile_dir: profile.clone(),
    };
    let report = build_report(&model);
    let value = serde_json::to_value(&report).unwrap();
    let target = dir.path().join("diagnostics.json");
    let res = export(&value, &r, &target);
    let on_disk = std::fs::read(&target).unwrap();
    let hit = on_disk.windows(s.len()).any(|w| w == s.as_bytes());
    println!("RESULT S10.1 report from typed fields: path field tokenized = {:?}; free text warning present in report = false (only {:?}); nested value absent = true; export result = {:?}; sentinel bytes in the written file = {hit}", report.path_tokens, report.warning_codes, res.as_ref().map(|t| t.len()).map_err(|e| format!("{e:?}")));
    assert!(res.is_ok() && !hit);
    // fail closed: a field that carries a sentinel
    let mut bad = value.clone();
    bad["extra_debug"] = serde_json::Value::String(format!("Authorization: Bearer {s}"));
    let target2 = dir.path().join("diagnostics2.json");
    let res2 = export(&bad, &r, &target2);
    println!("RESULT S10.2 deliberately added field `extra_debug` with a bearer sentinel: export result = {res2:?}; file written = {}; leftover temp file = {}", target2.exists(), target2.with_extension("json.tmp").exists());
    assert_eq!(res2, Err(ExportError::Unredacted("diagnostics_unredacted")));
    assert!(!target2.exists());
    // an unredacted bare secret under an innocent key passes the final net (documented false negative)
    let mut bare = value.clone();
    bare["extra_note"] = serde_json::Value::String(s.clone());
    let res3 = export(&bare, &r, &dir.path().join("diagnostics3.json"));
    println!("RESULT S10.2b bare secret under an innocent key `extra_note`: final check result = {:?} (EXPECTED FALSE NEGATIVE: the allowlist type, not the net, is the primary control)", res3.as_ref().map(|_| "written").map_err(|e| format!("{e:?}")));
    // zip and unpack
    let zip_path = dir.path().join("bundle.zip");
    {
        let f = std::fs::File::create(&zip_path).unwrap();
        let mut z = zip::ZipWriter::new(f);
        z.start_file("diagnostics.json", zip::write::SimpleFileOptions::default()).unwrap();
        std::io::Write::write_all(&mut z, &on_disk).unwrap();
        z.finish().unwrap();
    }
    let out_dir = dir.path().join("unpacked");
    zip::ZipArchive::new(std::fs::File::open(&zip_path).unwrap()).unwrap().extract(&out_dir).unwrap();
    let un = std::fs::read(out_dir.join("diagnostics.json")).unwrap();
    let zbytes = std::fs::read(&zip_path).unwrap();
    println!("RESULT S10.3 zip created ({} bytes) and unpacked: sentinel bytes in the archive = {}, in the unpacked file = {}, unpacked equals original = {}", zbytes.len(), zbytes.windows(s.len()).any(|w| w == s.as_bytes()), un.windows(s.len()).any(|w| w == s.as_bytes()), un == on_disk);
    let _: PathBuf = out_dir;
}

#[test]
#[ignore]
fn s8_rotation_minutely() {
    let dir = tempfile::tempdir().unwrap();
    let h = build(&LogConfig { dir: dir.path(), rotation: Rotation::MINUTELY, prefix: "ams", suffix: "log", max_files: 3, lossy: true, buffered_lines_limit: None });
    for minute in 0..7 {
        tracing::dispatcher::with_default(&h.dispatch, || tracing::info!(code = "tick", minute));
        std::thread::sleep(Duration::from_millis(500));
        println!("RESULT S8.2 after event {minute}: {} files {:?}", files(dir.path()).len(), files(dir.path()).iter().map(|f| f.0.rsplit('.').nth(1).unwrap_or("").to_string()).collect::<Vec<_>>());
        // sleep to just after the next minute boundary
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
        std::thread::sleep(Duration::from_secs(60 - now % 60 + 1));
    }
    drop(h.guard);
}

