//! P6 atomic replace matrix, P7 directory flush, timing. Run:
//! cargo test --release --test p6_p7_replace -- --nocapture --test-threads=1
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::print_stdout,
    clippy::panic,
    clippy::collapsible_if,
    clippy::map_identity,
    clippy::needless_late_init
)] // test code
use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::Instant;

use ams_platform::replace::*;
use ams_platform::sandbox::Sandbox;

#[derive(Clone, Copy, Debug)]
enum Op {
    ReplaceFileW,
    MoveFileEx,
    StdRename,
    Persist,
}
const OPS: [Op; 4] = [Op::ReplaceFileW, Op::MoveFileEx, Op::StdRename, Op::Persist];

fn code(e: &std::io::Error) -> String {
    format!("win32={}", e.raw_os_error().unwrap_or(-1))
}

/// Creates the replacement with NEW content and runs the operation. For `Persist` the
/// `PersistError` (which owns the temp file) is returned so the caller can inspect leftovers first.
fn do_op(
    op: Op,
    dir: &Path,
    target: &Path,
) -> (Result<(), std::io::Error>, Option<tempfile::NamedTempFile>) {
    match op {
        Op::Persist => {
            let mut t = tempfile::NamedTempFile::new_in(dir).unwrap();
            t.write_all(b"NEW").unwrap();
            t.as_file().sync_all().unwrap();
            match t.persist(target) {
                Ok(_) => (Ok(()), None),
                Err(pe) => (Err(pe.error), Some(pe.file)),
            }
        }
        _ => {
            let tmp = dir.join("repl.tmp");
            std::fs::write(&tmp, b"NEW").unwrap();
            let r = match op {
                Op::ReplaceFileW => replace_file_w(target, &tmp),
                Op::MoveFileEx => move_file_ex_replace(&tmp, target),
                Op::StdRename => std::fs::rename(&tmp, target),
                Op::Persist => unreachable!(),
            };
            (r, None)
        }
    }
}

fn spawn_holder(
    target: &Path,
    share: &str,
    access: &str,
    lock: bool,
) -> (Child, BufReader<std::process::ChildStdout>, String) {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_holder"));
    cmd.arg(target).arg(share).arg(access);
    if lock {
        cmd.arg("lock");
    }
    let mut ch = cmd
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut out = BufReader::new(ch.stdout.take().unwrap());
    let mut status = String::new();
    loop {
        let mut l = String::new();
        if out.read_line(&mut l).unwrap() == 0 {
            break;
        }
        let l = l.trim().to_string();
        if l == "READY" {
            break;
        }
        status.push_str(&l);
        status.push(';');
        if l.starts_with("OPEN-ERROR") {
            break;
        }
    }
    (ch, out, status)
}

fn holder_cmd(ch: &mut Child, out: &mut BufReader<std::process::ChildStdout>, cmd: &str) -> String {
    writeln!(ch.stdin.as_mut().unwrap(), "{cmd}").unwrap();
    ch.stdin.as_mut().unwrap().flush().unwrap();
    let mut l = String::new();
    out.read_line(&mut l).unwrap();
    l.trim().to_string()
}

fn listing(dir: &Path) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|n| n != "target.txt")
        .collect();
    v.sort();
    v
}

fn cell(
    sb: &Sandbox,
    n: &mut u32,
    label: &str,
    share: Option<(&str, &str, bool)>,
    readonly: bool,
    op: Op,
) {
    *n += 1;
    let dir = sb.root.join(format!("c{n}"));
    std::fs::create_dir(&dir).unwrap();
    let target = dir.join("target.txt");
    std::fs::write(&target, b"OLD").unwrap();
    if readonly {
        let mut p = std::fs::metadata(&target).unwrap().permissions();
        p.set_readonly(true);
        std::fs::set_permissions(&target, p).unwrap();
    }
    let mut h = share.map(|(s, a, l)| spawn_holder(&target, s, a, l));
    if let Some((_, _, st)) = &h {
        if !st.is_empty() {
            println!("RESULT P6.holder-status {label}: {st}");
        }
    }
    let (res, keep) = do_op(op, &dir, &target);
    let leftovers = listing(&dir);
    let holder_sees = h
        .as_mut()
        .map(|(ch, out, _)| holder_cmd(ch, out, "reread"))
        .unwrap_or_default();
    if let Some((mut ch, _, _)) = h {
        let _ = writeln!(ch.stdin.as_mut().unwrap(), "quit");
        let _ = ch.wait();
    }
    drop(keep);
    let content = std::fs::read_to_string(&target)
        .map(|s| s)
        .unwrap_or_else(|e| format!("unreadable({})", code(&e)));
    if readonly {
        let mut p = std::fs::metadata(&target).unwrap().permissions();
        #[allow(clippy::permissions_set_readonly_false)]
        p.set_readonly(false);
        let _ = std::fs::set_permissions(&target, p);
    }
    let outcome = match &res {
        Ok(()) => "OK".to_string(),
        Err(e) => format!("FAIL {}", code(e)),
    };
    if res.is_err() {
        assert_eq!(
            content, "OLD",
            "failing cell must leave the original bytes: {label} {op:?}"
        );
    }
    println!(
        "RESULT P6.cell | {label} | {op:?} | {outcome} | target={content} | leftovers={leftovers:?} | holder_sees={holder_sees}"
    );
}

#[test]
fn p6_matrix() {
    let sb = Sandbox::new("p6");
    let mut n = 0;
    println!(
        "RESULT P6.header | holder (share/access) | operation | outcome | target after (read after the holder exited) | files left in the directory | what the holder's open handle reads after the call"
    );
    for share in ["rwd", "rw", "0"] {
        for access in ["r", "rw"] {
            for op in OPS {
                cell(
                    &sb,
                    &mut n,
                    &format!("share={share} access={access}"),
                    Some((share, access, false)),
                    false,
                    op,
                );
            }
        }
    }
    for op in OPS {
        cell(
            &sb,
            &mut n,
            "share=rwd access=rw + LockFileEx exclusive 4096 bytes",
            Some(("rwd", "rw", true)),
            false,
            op,
        );
    }
    for op in OPS {
        cell(
            &sb,
            &mut n,
            "no holder, target has read-only attribute",
            None,
            true,
            op,
        );
    }
    for op in OPS {
        cell(&sb, &mut n, "no holder (control)", None, false, op);
    }
}

fn ps(cmd: &str) -> String {
    let o = Command::new("powershell")
        .args(["-NoProfile", "-Command", cmd])
        .output()
        .unwrap();
    String::from_utf8_lossy(&o.stdout).trim().to_string()
}

fn acl_lines(p: &Path) -> Vec<String> {
    let o = Command::new("icacls").arg(p).output().unwrap();
    String::from_utf8_lossy(&o.stdout)
        .lines()
        .map(|l| {
            l.replace(&p.to_string_lossy().to_string(), "<T>")
                .trim()
                .to_string()
        })
        .filter(|l| !l.is_empty() && !l.starts_with("Successfully"))
        .collect()
}

#[test]
fn p6_metadata_preservation() {
    let sb = Sandbox::new("p6meta");
    let mut n = 0;
    for op in OPS {
        n += 1;
        let dir = sb.root.join(format!("m{n}"));
        std::fs::create_dir(&dir).unwrap();
        let target = dir.join("target.txt");
        std::fs::write(&target, b"OLD").unwrap();
        // explicit, harmless ACE: deny write to the Guests group
        let g = Command::new("icacls")
            .arg(&target)
            .args(["/deny", "*S-1-5-32-546:(W)"])
            .output()
            .unwrap();
        assert!(
            g.status.success(),
            "icacls: {}",
            String::from_utf8_lossy(&g.stdout)
        );
        ps(&format!(
            "(Get-Item -LiteralPath '{}').CreationTime = [datetime]'2020-01-02T03:04:05'",
            target.display()
        ));
        std::fs::write(dir.join("target.txt:ams"), "stream-data").unwrap();
        let acl_before = acl_lines(&target);
        let ctime_before = std::fs::metadata(&target).unwrap().created().unwrap();
        let (res, keep) = do_op(op, &dir, &target);
        drop(keep);
        let acl_after = acl_lines(&target);
        let ctime_after = std::fs::metadata(&target).unwrap().created().unwrap();
        let stream = std::fs::read_to_string(dir.join("target.txt:ams"));
        let content = std::fs::read_to_string(&target).unwrap();
        println!(
            "RESULT P6.meta | {op:?} | result={:?} | content={content} | DACL identical={} (explicit deny ACE kept={}) | creation time kept={} | named stream kept={}",
            res.as_ref().map_err(code),
            acl_before == acl_after,
            acl_after
                .iter()
                .any(|l| l.contains("S-1-5-32-546") || l.contains("Guests")),
            ctime_before == ctime_after,
            stream.map(|s| s == "stream-data").unwrap_or(false),
        );
        if acl_before != acl_after {
            println!("RESULT P6.meta-acl-before {op:?}: {acl_before:?}");
            println!("RESULT P6.meta-acl-after  {op:?}: {acl_after:?}");
        }
    }
}

#[test]
fn p6_partial_state_injection() {
    let sb = Sandbox::new("p6inj");
    let user = std::env::var("USERNAME").unwrap();
    // each variant: (label, icacls arguments applied to target dir / target / replacement)
    let variants: &[(&str, &str, &str)] = &[
        (
            "deny add-file and add-subdirectory on the directory",
            "dir",
            "(WD,AD)",
        ),
        ("deny delete-child on the directory", "dir", "(DC)"),
        ("deny DELETE on the target file", "target", "(D)"),
        ("deny DELETE on the replacement file", "repl", "(D)"),
        (
            "deny DELETE on the replacement and delete-child on the directory",
            "repl+dir",
            "(D)/(DC)",
        ),
        ("deny write-data on the target file", "target", "(WD)"),
    ];
    for (i, (label, what, perm)) in variants.iter().enumerate() {
        let dir = sb.root.join(format!("i{i}"));
        std::fs::create_dir(&dir).unwrap();
        let target = dir.join("target.txt");
        let repl = dir.join("repl.tmp");
        std::fs::write(&target, b"OLD").unwrap();
        std::fs::write(&repl, b"NEW").unwrap();
        let snapshot = std::fs::read(&target).unwrap();
        let apply = |p: &Path, perm: &str| {
            let o = Command::new("icacls")
                .arg(p)
                .args(["/deny", &format!("{user}:{perm}")])
                .output()
                .unwrap();
            assert!(
                o.status.success(),
                "icacls deny failed: {}",
                String::from_utf8_lossy(&o.stdout)
            );
        };
        match *what {
            "dir" => apply(&dir, perm),
            "target" => apply(&target, perm),
            "repl" => apply(&repl, perm),
            _ => {
                apply(&repl, "(D)");
                apply(&dir, "(DC)");
            }
        }
        let r = replace_file_w(&target, &repl);
        let names = listing(&dir);
        let t_exists = target.exists();
        let t_content = std::fs::read_to_string(&target).map_err(|e| code(&e));
        // reset ACLs so that cleanup and recovery work
        let _ = Command::new("icacls")
            .arg(&dir)
            .args(["/reset", "/t"])
            .output();
        let after_reset = std::fs::read_to_string(&target).map_err(|e| code(&e));
        // recovery from the snapshot copy: write snapshot bytes through a fresh temp + MoveFileEx
        let recovered = {
            let rec = dir.join("recover.tmp");
            std::fs::write(&rec, &snapshot).unwrap();
            let rr = if target.exists() {
                replace_file_w(&target, &rec)
            } else {
                move_file_ex_noclobber(&rec, &target)
            };
            rr.map(|_| std::fs::read(&target).unwrap() == snapshot)
        };
        println!(
            "RESULT P6.inject | {label} | ReplaceFileW -> {:?} | target exists={t_exists} content while denied={t_content:?}, after ACL reset={after_reset:?} | other files={names:?} | restored exact bytes from snapshot={:?}",
            r.as_ref().map_err(code),
            recovered.as_ref().map_err(code)
        );
    }
}

fn stats(mut v: Vec<f64>) -> String {
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let p = |q: f64| v[((v.len() as f64 * q) as usize).min(v.len() - 1)];
    format!(
        "n={} median={:.3} ms p95={:.3} ms max={:.3} ms",
        v.len(),
        p(0.5),
        p(0.95),
        v[v.len() - 1]
    )
}

#[test]
fn p6_timing_and_p7_flush() {
    let sb = Sandbox::new("p6time");
    let dir = sb.root.join("t");
    std::fs::create_dir(&dir).unwrap();
    let target = dir.join("target.txt");
    let payload = vec![b'a'; 4096];
    std::fs::write(&target, &payload).unwrap();
    for op in OPS {
        for with_sync in [false, true] {
            let mut lat = Vec::new();
            for i in 0..300 {
                let t0;
                let r;
                match op {
                    Op::Persist => {
                        let mut t = tempfile::NamedTempFile::new_in(&dir).unwrap();
                        t.write_all(&payload).unwrap();
                        t0 = Instant::now();
                        if with_sync {
                            t.as_file().sync_all().unwrap();
                        }
                        r = t.persist(&target).map(|_| ()).map_err(|e| e.error);
                    }
                    _ => {
                        let tmp = dir.join(format!("r{i}.tmp"));
                        std::fs::write(&tmp, &payload).unwrap();
                        t0 = Instant::now();
                        if with_sync {
                            std::fs::File::open(&tmp).unwrap().sync_all().ok();
                            let f = std::fs::OpenOptions::new().write(true).open(&tmp).unwrap();
                            f.sync_all().unwrap();
                        }
                        r = match op {
                            Op::ReplaceFileW => replace_file_w(&target, &tmp),
                            Op::MoveFileEx => move_file_ex_replace(&tmp, &target),
                            Op::StdRename => std::fs::rename(&tmp, &target),
                            Op::Persist => unreachable!(),
                        };
                    }
                }
                lat.push(t0.elapsed().as_secs_f64() * 1000.0);
                r.unwrap();
            }
            println!(
                "RESULT P6.timing 4 KiB target, {op:?}, temp sync_all before replace={with_sync}: {}",
                stats(lat)
            );
        }
    }
    // P7: directory flush after a replace
    let mut lat = Vec::new();
    let mut last = Ok(());
    for i in 0..300 {
        let tmp = dir.join(format!("f{i}.tmp"));
        std::fs::write(&tmp, &payload).unwrap();
        replace_file_w(&target, &tmp).unwrap();
        let t0 = Instant::now();
        last = flush_dir(&dir);
        lat.push(t0.elapsed().as_secs_f64() * 1000.0);
    }
    println!(
        "RESULT P7.flush CreateFileW(dir, FILE_FLAG_BACKUP_SEMANTICS, GENERIC_READ|GENERIC_WRITE) + FlushFileBuffers after ReplaceFileW: last={:?}; {}",
        last.as_ref().map_err(code),
        stats(lat)
    );
    // Directory handle with GENERIC_READ only
    println!(
        "RESULT P7.note FlushFileBuffers on a directory handle only shows the call is permitted; power-loss durability cannot be proven on this host"
    );
    let _ = Path::new("");
}
