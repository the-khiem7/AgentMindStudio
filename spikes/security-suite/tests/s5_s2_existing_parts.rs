//! TST-S5 (redaction) and TST-S2 (snapshot) parts that already exist in the spikes, run in the same suite.
//! TST-S5: SPK-9 S7 (nested secrets, arguments, URLs, clipboard, accessible-name strings, log fields),
//! S10 (diagnostics, fail closed), SPK-8 item 2 (runner path redaction).
//! TST-S2: SPK-4 H7 (integrity, wrong target, orphan detection, restore verification) on a small tree.
use std::path::Path;

use ams_skills_gateway::redact::Redactor as PathRedactor;
use cap_std::{ambient_authority, fs::Dir};
use metadata_store::snapshot::*;
use metadata_store::{open_and_prepare, STEPS};
use platform_primitives::fsx::create_junction;
use platform_primitives::sandbox::Sandbox;
use secrets_logging::diag::*;
use secrets_logging::redact::*;
use secrets_logging::sentinel;
use security_suite::{hex, part};
use serde_json::json;

fn leaks(s: &str, sinks: &[(&str, String)]) -> Vec<String> {
    sinks.iter().filter(|(_, t)| t.contains(s)).map(|(n, _)| n.to_string()).collect()
}

// ---------------------------------------------------------------------------------------------------
// TST-S5
// ---------------------------------------------------------------------------------------------------

#[test]
fn s5_01_nested_secrets_arguments_urls_clipboard_accessible_name_log_fields() {
    let r = Redactor::new();
    let s = sentinel();
    let mut checked = 0;
    let mut found: Vec<String> = vec![];

    // nested JSON (env, headers) through view-model rows, raw view, log field and diagnostics JSON
    let doc = json!({"servers":{"a":{"env":{"API_KEY": s},"headers":{"Authorization": format!("Bearer {s}")},"command":"node","args":["x"]}}});
    let red = r.redact_json(&doc);
    let rows: Vec<String> = red.pointer("/servers/a").unwrap().as_object().unwrap().iter().map(|(k, v)| ViewModelRow::new(&r.redact_text(&format!("{k}: {v}"))).label).collect();
    let raw_view = r.redact_json_text(&doc);
    let sinks = vec![
        ("view model rows", rows.join("\n")),
        ("raw view text", raw_view.to_string()),
        ("log field", render_fields(&[SafeField::Text("doc", raw_view.clone())])),
        ("diagnostics JSON", serde_json::to_string(&json!({"report": red})).unwrap()),
    ];
    checked += sinks.len();
    found.extend(leaks(&s, &sinks));
    assert!(raw_view.as_str().contains("node"), "non-secret fields are kept");

    // arguments: `--token=<s>`, `--token <s>`, `--api-key <s>`
    let args: Vec<String> = vec!["run".into(), format!("--token={s}"), "--token".into(), s.clone(), "--api-key".into(), s.clone(), "--name".into(), "demo".into()];
    let rendered = r.redact_args(&args).iter().map(|a| a.as_str()).collect::<Vec<_>>().join(" ");
    let sinks = vec![("argument list renderer", rendered.clone()), ("error text built from redacted args", format!("failed to run node {rendered}"))];
    checked += sinks.len();
    found.extend(leaks(&s, &sinks));

    // URLs: user-info and query token
    let (a, b) = (r.redact_url(&format!("https://user:{s}@host/path?x=1")), r.redact_url(&format!("https://host/path?x=1&access_token={s}")));
    let sinks = vec![("URL user-info", a.to_string()), ("URL query token", b.to_string())];
    checked += sinks.len();
    found.extend(leaks(&s, &sinks));

    // clipboard payload and accessible-name builders
    let clip = ClipboardPayload::build(&r.redact_json_text(&doc));
    let acc = accessible_name(&r.redact_text(&format!("token: {s}")), "row");
    let sinks = vec![("clipboard payload", clip.0), ("accessible name string", acc)];
    checked += sinks.len();
    found.extend(leaks(&s, &sinks));

    // error text dropped by the code mapping
    let e = std::io::Error::other(format!("read failed for C:\\Users\\{s}\\cfg with token={s}"));
    let code = map_io_error(&e).as_code();
    checked += 1;
    found.extend(leaks(&s, &[("error-to-code mapping", code.to_string())]));

    // the secret type never prints its value
    let st = SensitiveText::new(s.clone());
    assert!(!format!("{st:?} {st}").contains(&s));
    assert!(found.is_empty(), "sentinel found in {found:?}");
    part("S5-01", "TST-S5 nested secrets, argument/header/token values, clipboard, accessible-name strings", "SPK-9 S7 position-classified cases", &format!("{checked} sink outputs checked, sentinel found in 0; SensitiveText Debug/Display hide the value"));
}

#[test]
fn s5_02_diagnostics_fail_closed() {
    let s = sentinel();
    let r = Redactor::new();
    let dir = tempfile::tempdir().unwrap();
    let profile = format!("C:\\Users\\{s}");
    let model = Model {
        config_path: format!("{profile}\\.codex\\config.toml"),
        warning_text: format!("could not parse; saw token = {s} in line 3"),
        nested_value: json!({"env": {"API_KEY": s}}),
        profile_dir: profile.clone(),
    };
    let value = serde_json::to_value(build_report(&model)).unwrap();
    let target = dir.path().join("diagnostics.json");
    let res = export(&value, &r, &target);
    let on_disk = std::fs::read(&target).unwrap();
    assert!(res.is_ok());
    assert!(!on_disk.windows(s.len()).any(|w| w == s.as_bytes()), "sentinel bytes in the written file");
    // a field that slipped past the allowlist is caught by the final check and nothing is written
    let mut bad = value.clone();
    bad["extra_debug"] = serde_json::Value::String(format!("Authorization: Bearer {s}"));
    let target2 = dir.path().join("diagnostics2.json");
    assert_eq!(export(&bad, &r, &target2), Err(ExportError::Unredacted("diagnostics_unredacted")));
    assert!(!target2.exists());
    part("S5-02", "TST-S5 diagnostics, export", "SPK-9 S10: typed allowlist report from a model with planted secrets; export with an extra field carrying a bearer sentinel", "clean report written with 0 sentinel bytes; extra field refused (diagnostics_unredacted), no file written");
}

#[test]
fn s5_03_runner_message_path_redaction() {
    let sb = Sandbox::new("s5-03");
    let home = sb.root.join("Users").join("SENTINEL_USER_7f3a");
    std::fs::create_dir_all(home.join(".agents/skills/demo")).unwrap();
    let mut red = PathRedactor::new();
    red.add(&home, "$HOME");
    red.add(&sb.root, "%TEMP%");
    let hp = home.display().to_string();
    let texts = [
        format!("{{\"path\": \"{}\"}}", hp.replace('\\', "\\\\")),
        format!("could not read {hp}\\nope.toml: entity not found"),
        format!("copied to {}", hp.replace('\\', "/")),
        format!("error at {}\\x", sb.root.display()),
        r"fallback C:\Users\SENTINEL_USER_7f3a\.agents\skills\bad-skill\SKILL.md failed".to_string(),
    ];
    let mut n = 0;
    for t in &texts {
        let out = red.text(t);
        assert!(!out.contains("SENTINEL_USER_7f3a"), "user segment survived in {out:?}");
        assert!(!out.contains(&sb.root.display().to_string()));
        n += 1;
    }
    part("S5-03", "TST-S5 runner message redaction (SPK-8 item 2)", "5 strings (printed, JSON-escaped, forward-slash, temp root, generic drive path) with a sentinel user segment", &format!("{n} of {n} strings clean"));
}

// ---------------------------------------------------------------------------------------------------
// TST-S2
// ---------------------------------------------------------------------------------------------------

fn pseudo(len: usize, seed: u64) -> Vec<u8> {
    let mut x = seed | 1;
    (0..len)
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            x as u8
        })
        .collect()
}

fn same_tree(a: &Path, b: &Path, rel: &str, n: &mut usize) -> bool {
    let mut ok = true;
    for e in std::fs::read_dir(a.join(rel)).unwrap() {
        let e = e.unwrap();
        let name = e.file_name().to_string_lossy().into_owned();
        let r2 = if rel.is_empty() { name } else { format!("{rel}\\{name}") };
        let ft = e.file_type().unwrap();
        if ft.is_symlink() {
            ok &= !b.join(&r2).exists(); // links are not restored
        } else if ft.is_dir() {
            ok &= same_tree(a, b, &r2, n);
        } else {
            ok &= hash_file(&a.join(&r2)).unwrap() == hash_file(&b.join(&r2)).unwrap_or((0, [0; 32]));
            *n += 1;
        }
    }
    ok
}

#[test]
fn s2_01_snapshot_integrity_wrong_target_orphan_restore_verification() {
    let sb = Sandbox::new("s2-01");
    let src = sb.root.join("src");
    std::fs::create_dir_all(src.join("skill/a/b")).unwrap();
    std::fs::create_dir_all(sb.root.join("outside")).unwrap();
    std::fs::write(sb.root.join("outside/secret.txt"), "OUTSIDE-SENTINEL").unwrap();
    let mut cfg = vec![0xEF, 0xBB, 0xBF];
    cfg.extend_from_slice(b"[server]\r\nname = \"a\"\r\nport = 1\r\n[other]\r\nx = 2");
    std::fs::write(src.join("config.toml"), &cfg).unwrap();
    std::fs::write(src.join("empty.bin"), b"").unwrap();
    std::fs::write(src.join("big.bin"), pseudo(3 << 20, 7)).unwrap();
    for i in 0..12 {
        std::fs::write(src.join(format!("skill/a/b/f{i}.md")), pseudo(1000 + i * 37, i as u64 + 3)).unwrap();
    }
    create_junction(&src.join("skill/junction_out"), &sb.root.join("outside")).unwrap();
    let dir = Dir::open_ambient_dir(&src, ambient_authority()).unwrap();
    let data = sb.root.join("data");
    let snaps = data.join("snapshots");
    std::fs::create_dir_all(&snaps).unwrap();
    let mut c = open_and_prepare(&data.join("ams.db"), STEPS, 1).unwrap();
    let mut op = [0u8; 16];
    op[0] = 1;
    op[15] = 1;
    c.execute("INSERT INTO operation (id, plan_id, state, created_at, updated_at) VALUES (?1,?1,'snapshotting',1,1)", [&op[..]]).unwrap();
    let snap = snaps.join(hex(&op));
    let entries = create(&dir, "token:src-root", &snap, &hex(&op), false).unwrap();
    record(&mut c, op, op, &entries, 2).unwrap();
    let files = entries.iter().filter(|e| e.kind == "file").count();
    let links = entries.iter().filter(|e| e.kind == "link").count();
    assert_eq!(files, 15);
    assert!(links >= 1, "the junction is recorded as a link and not followed");
    assert!(!entries.iter().any(|e| e.token.contains("secret.txt")), "nothing from outside is in the snapshot");

    // restore into a fresh place: every file equal by SHA-256, links not restored
    let fresh = sb.root.join("fresh");
    assert_eq!(restore(&snap, &c, op, "token:src-root", &fresh).unwrap(), files);
    let mut n = 0;
    assert!(same_tree(&src, &fresh, "", &mut n));
    // restore onto modified originals (atomic replace and no-clobber create)
    std::fs::write(src.join("config.toml"), b"MODIFIED").unwrap();
    std::fs::remove_file(src.join("empty.bin")).unwrap();
    assert_eq!(restore(&snap, &c, op, "token:src-root", &src).unwrap(), files);
    let mut n2 = 0;
    assert!(same_tree(&fresh, &src, "", &mut n2));

    // orphan: copy finished, no manifest
    let orphan = snaps.join("orphan0001");
    create(&dir, "token:src-root", &orphan, "orphan", true).unwrap();
    assert_eq!(orphans(&snaps).unwrap().len(), 1);
    assert_eq!(restore(&orphan, &c, [9u8; 16], "token:src-root", &sb.root.join("never")), Err(SnapErr::Incomplete));
    assert!(!sb.root.join("never").exists());

    // integrity: one flipped byte is refused before the target is touched
    let victim = snap.join("e0001.bin");
    let mut perm = std::fs::metadata(&victim).unwrap().permissions();
    #[allow(clippy::permissions_set_readonly_false)]
    perm.set_readonly(false);
    std::fs::set_permissions(&victim, perm).unwrap();
    let mut b = std::fs::read(&victim).unwrap();
    let orig = b[0];
    b[0] ^= 0xFF;
    std::fs::write(&victim, &b).unwrap();
    let before = std::fs::read(src.join("config.toml")).unwrap();
    assert!(matches!(restore(&snap, &c, op, "token:src-root", &src), Err(SnapErr::Corrupt(_))));
    assert_eq!(before, std::fs::read(src.join("config.toml")).unwrap(), "target untouched by the refused restore");
    b[0] = orig;
    std::fs::write(&victim, &b).unwrap();

    // wrong target: asked token differs; manifest token swapped
    assert_eq!(restore(&snap, &c, op, "token:other-root", &src), Err(SnapErr::WrongTarget));
    let m = std::fs::read_to_string(snap.join("manifest.json")).unwrap().replace("token:src-root", "token:other-root");
    std::fs::write(snap.join("manifest.json"), m).unwrap();
    assert_eq!(restore(&snap, &c, op, "token:src-root", &src), Err(SnapErr::WrongTarget));

    part("S2-01", "TST-S2 integrity, path mapping, wrong target, restore verification (part)", "SPK-4 H7 on a 15-file tree with a junction: snapshot, restore fresh, restore over modified originals, orphan, flipped byte, wrong target (two ways)", &format!("{files} files + {links} link recorded, {n}+{n2} files equal by SHA-256 after restore, orphan detected, Corrupt refused with target untouched, WrongTarget x2. Not covered: permissions/ACL listing, retention, 100,000-file size (kept in SPK-4 H7/H8)"));
}
