//! GT-08 third pass: package size survey (AMS-Q69). Run: `cargo run --release --bin gt08b -- survey`.
use ams_skills_gateway::gate::*;
use ams_skills_gateway::parsers::parse_search_json;
use ams_skills_gateway::runner::*;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::process::Command;

fn runner_dir() -> PathBuf {
    std::env::var_os("GT08_RUNNER").map(PathBuf::from).unwrap_or_else(|| std::env::temp_dir().join("ams-gt08-runner"))
}

fn curl(url: &str) -> String {
    let o = Command::new("curl.exe").args(["-s", "--max-time", "30", url]).output().expect("curl");
    String::from_utf8_lossy(&o.stdout).into_owned()
}

fn pct(v: &mut Vec<u64>, p: f64) -> u64 {
    v.sort();
    if v.is_empty() {
        return 0;
    }
    let i = ((v.len() as f64 - 1.0) * p).ceil() as usize;
    v[i.min(v.len() - 1)]
}

fn survey() {
    let queries = ["react", "testing", "python", "design", "docs", "git", "pdf", "review", "frontend", "sql", "agent", "web"];
    // (source, skill) -> installs; owner/repo sources only
    let mut all: BTreeMap<(String, String), u64> = BTreeMap::new();
    for q in queries {
        let body = curl(&format!("https://skills.sh/api/search?q={q}"));
        match parse_search_json(&body) {
            Ok(h) => {
                for x in h {
                    if x.source.matches('/').count() == 1 && !x.source.contains('.') {
                        let e = all.entry((x.source, x.skill_id)).or_insert(0);
                        *e = (*e).max(x.installs);
                    }
                }
            }
            Err(e) => println!("query {q}: parse error {e:?}"),
        }
    }
    let mut ranked: Vec<_> = all.into_iter().collect();
    ranked.sort_by(|a, b| b.1.cmp(&a.1));
    println!("search endpoint: {} distinct (source, skill) pairs from {} queries; top installs {}", ranked.len(), queries.len(), ranked.first().map(|r| r.1).unwrap_or(0));
    // take the most installed skills, at most 3 per source, until 24 skills (some sources may fail or time out)
    let mut per_source: BTreeMap<String, Vec<(String, u64)>> = BTreeMap::new();
    let mut taken = 0;
    for ((src, skill), n) in &ranked {
        let v = per_source.entry(src.clone()).or_default();
        if v.len() < 3 && taken < 24 {
            v.push((skill.clone(), *n));
            taken += 1;
        }
    }
    per_source.retain(|_, v| !v.is_empty());
    println!("selected {} skills from {} sources", taken, per_source.len());

    let rd = runner_dir();
    let mut rows: Vec<(String, String, u64, usize, u64, u64, usize, String)> = Vec::new();
    for (src, skills) in &per_source {
        let st = Staging::new("survey", &rd).unwrap();
        let gw = Gateway::new(&st);
        let mut args: Vec<String> = vec!["add".into(), src.clone(), "-g".into(), "-y".into(), "--copy".into(), "--agent".into(), "codex".into()];
        for (s, _) in skills {
            args.push("--skill".into());
            args.push(s.clone());
        }
        let a: Vec<&str> = args.iter().map(String::as_str).collect();
        let r = gw.skills(&a, 150);
        let root = st.home().join(".agents/skills");
        println!("{src}: exit={:?} {} ms, {} requested", r.exit(), r.ms, skills.len());
        for (skill, installs) in skills {
            let dir = root.join(sanitize_name(skill));
            match scan_tree(&dir) {
                Ok(es) => {
                    let files: Vec<_> = es.iter().filter(|e| e.kind == Kind::File).collect();
                    let bytes: u64 = files.iter().map(|e| e.size).sum();
                    let maxf = files.iter().map(|e| e.size).max().unwrap_or(0);
                    let depth = es.iter().map(|e| e.rel.split('/').count()).max().unwrap_or(0);
                    let pre = pre_check(&dir, &InstalledSet::default(), &Caps { max_total_bytes: u64::MAX, max_file_bytes: u64::MAX, max_files: usize::MAX, max_depth: usize::MAX, review_total_bytes: u64::MAX, review_files: usize::MAX });
                    let codes: Vec<String> = pre.report.codes().iter().map(|c| format!("{c:?}")).collect();
                    rows.push((src.clone(), skill.clone(), *installs, files.len(), bytes, maxf, depth, codes.join("+")));
                }
                Err(_) => println!("  {skill}: not installed ({})", r.err.lines().chain(r.out.lines()).filter(|l| !l.trim().is_empty()).take(1).collect::<String>().chars().take(100).collect::<String>()),
            }
        }
        st.remove();
    }
    println!("\nsource\tskill\tinstalls\tfiles\tbytes\tmax_file\tdepth\tgate_codes_at_infinite_caps");
    for r in &rows {
        println!("{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}", r.0, r.1, r.2, r.3, r.4, r.5, r.6, if r.7.is_empty() { "-" } else { &r.7 });
    }
    let mut bytes: Vec<u64> = rows.iter().map(|r| r.4).collect();
    let mut files: Vec<u64> = rows.iter().map(|r| r.3 as u64).collect();
    let mut maxf: Vec<u64> = rows.iter().map(|r| r.5).collect();
    let mut depth: Vec<u64> = rows.iter().map(|r| r.6 as u64).collect();
    println!("\nmeasured {} skills", rows.len());
    for (n, v) in [("total bytes", &mut bytes), ("file count", &mut files), ("largest file bytes", &mut maxf), ("depth", &mut depth)] {
        println!("{n}: min {} p50 {} p90 {} p99 {} max {}", pct(v, 0.0), pct(v, 0.5), pct(v, 0.9), pct(v, 0.99), pct(v, 1.0));
    }
}

// ---------------------------------------------------------------------------------------------
// Helpers for the local servers

use std::path::Path;
use std::process::{Child, Stdio};

fn tools_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tools")
}

struct Server {
    child: Child,
    lport: u16,
    log: PathBuf,
}

impl Server {
    fn start(script: &str, args: &[String], base: &Path) -> Server {
        let port_file = base.join(format!("{script}.lport"));
        let log = base.join(format!("{script}.log"));
        let mut a = vec![tools_dir().join(format!("{script}.mjs")).display().to_string()];
        a.extend_from_slice(args);
        a.push(port_file.display().to_string());
        a.push(log.display().to_string());
        let child = Command::new(node_exe()).args(&a).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().expect("spawn node server");
        for _ in 0..100 {
            if let Ok(t) = std::fs::read_to_string(&port_file) {
                if let Ok(lport) = t.trim().parse() {
                    return Server { child, lport, log };
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        panic!("server did not start");
    }
    fn log_text(&self) -> String {
        std::fs::read_to_string(&self.log).unwrap_or_default()
    }
    fn mark(&self) -> usize {
        self.log_text().lines().count()
    }
    fn lines_since(&self, mark: usize) -> Vec<String> {
        self.log_text().lines().skip(mark).map(String::from).collect()
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn sandbox(label: &str) -> PathBuf {
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    let p = std::env::temp_dir().join(format!("ams-gt08-{label}-{stamp}"));
    std::fs::create_dir_all(&p).unwrap();
    p
}

fn git_in(dir: &Path, home: &Path, args: &[&str]) -> bool {
    Command::new("git")
        .args(["-c", "user.name=ams-test", "-c", "user.email=ams-test@example.invalid", "-c", "commit.gpgsign=false"])
        .args(args)
        .current_dir(dir)
        .env("HOME", home)
        .env("USERPROFILE", home)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

fn first_lines(s: &str, n: usize) -> String {
    s.lines().map(|l| l.trim()).filter(|l| !l.is_empty() && !l.starts_with("T ") && *l != "|" && !l.starts_with("|  Tip")).take(n).map(|l| l.chars().take(150).collect::<String>()).collect::<Vec<_>>().join(" // ")
}

fn remove_sandbox(p: &Path) {
    if p.starts_with(std::env::temp_dir()) && p.file_name().map(|n| n.to_string_lossy().starts_with("ams-gt08-")).unwrap_or(false) {
        remove_tree(p);
    }
}

// ---------------------------------------------------------------------------------------------
// Item 4: private repository

fn private_repo() {
    let rd = runner_dir();
    let base = sandbox("private");
    let home = base.join("home");
    std::fs::create_dir_all(&home).unwrap();
    let work = base.join("work");
    let root = base.join("srv");
    std::fs::create_dir_all(work.join("skills/demo")).unwrap();
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(work.join("skills/demo/SKILL.md"), "---\nname: demo\ndescription: Private synthetic skill.\n---\nPrivate body.\n").unwrap();
    std::fs::write(work.join("skills/demo/notes.txt"), "private notes\n").unwrap();
    let ok = git_in(&work, &home, &["init", "-q", "-b", "main"]) && git_in(&work, &home, &["add", "."]) && git_in(&work, &home, &["commit", "-q", "-m", "init"]) && git_in(&base, &home, &["clone", "-q", "--bare", work.to_str().unwrap(), root.join("private.git").to_str().unwrap()]);
    println!("fixture repository created: {ok}");

    let user = "ams-test";
    let pass = format!("Zq{}-tok", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis());
    let srv = Server::start("authgit", &[root.display().to_string(), user.to_string(), pass.clone(), ], &base);
    // the script reads <root> <user> <pass> <addr-file> <log-file>: the helper appends the last two
    let lport = srv.lport;
    println!("auth server on 127.0.0.1:<n>; system git credential.helper (read only): {:?}", Command::new("git").args(["config", "--system", "--get-all", "credential.helper"]).output().map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default());
    // direct check of the server with curl
    for (label, auth) in [("none", None), ("wrong", Some(format!("{user}:wrong"))), ("right", Some(format!("{user}:{pass}")))] {
        let mut c = Command::new("curl.exe");
        c.args(["-s", "-o", "NUL", "-w", "%{http_code}", &format!("http://127.0.0.1:{lport}/private.git/info/refs?service=git-upload-pack")]);
        if let Some(a) = auth {
            c.args(["-u", &a]);
        }
        println!("server check {label}: HTTP {}", String::from_utf8_lossy(&c.output().unwrap().stdout));
    }

    let url_plain = format!("http://127.0.0.1:{lport}/private.git");
    let url_wrong = format!("http://{user}:wrong-pass-123@127.0.0.1:{lport}/private.git");
    let url_right = format!("http://{user}:{pass}@127.0.0.1:{lport}/private.git");

    // (label, source, credential helper file content for the staged home, extra env)
    let helper_right = format!("http://{user}:{pass}@127.0.0.1:{lport}\n");
    let helper_wrong = format!("http://{user}:wrong-pass-123@127.0.0.1:{lport}\n");
    let cases: Vec<(&str, String, Option<String>)> = vec![
        ("A no credentials", url_plain.clone(), None),
        ("B wrong credentials in the URL", url_wrong, None),
        ("C right credentials in the URL", url_right, None),
        ("D credential helper (store), right", url_plain.clone(), Some(helper_right)),
        ("E credential helper (store), wrong", url_plain.clone(), Some(helper_wrong)),
    ];
    for (label, source, helper) in cases {
        let mut st = Staging::new("private", &rd).unwrap();
        st.extra_env.insert("GIT_CONFIG_NOSYSTEM".into(), "1".into());
        st.extra_env.insert("GCM_INTERACTIVE".into(), "never".into());
        if let Some(h) = &helper {
            let cred = st.p("creds-store");
            std::fs::write(&cred, h).unwrap();
            std::fs::write(st.home().join(".gitconfig"), format!("[credential]\n\thelper = store --file={}\n", cred.display().to_string().replace('\\', "/"))).unwrap();
        }
        let mark = srv.mark();
        let gw = Gateway::new(&st);
        let cli = st.cli().display().to_string();
        let args = [cli.as_str(), "add", source.as_str(), "-g", "-y", "--json", "--copy", "--agent", "codex"];
        let raw = run_raw(&st, &args, std::time::Duration::from_secs(90), &st.p("work"), None);
        let leak_raw = [pass.as_str(), "wrong-pass-123"].iter().any(|s| raw.out.contains(s) || raw.err.contains(s));
        let raw_hits: Vec<String> = raw.out.lines().chain(raw.err.lines()).filter(|l| l.contains(pass.as_str()) || l.contains("wrong-pass-123")).map(|l| l.trim().replace(pass.as_str(), "<PASS>").replace("wrong-pass-123", "<WRONG>")).take(3).collect();
        let run = gw.redact_raw(raw);
        let leak_out = [pass.as_str(), "wrong-pass-123", user].iter().any(|s| run.out.contains(s) || run.err.contains(s));
        let lock = std::fs::read_to_string(st.home().join(".agents/.skill-lock.json")).unwrap_or_default();
        let lock_leak = lock.contains(&pass) || lock.contains("wrong-pass-123");
        let installed = st.home().join(".agents/skills/demo/SKILL.md").is_file();
        let tree: Vec<String> = list_rel(&st.home()).into_iter().map(|p| p.replace('\\', "/")).filter(|p| !p.contains("skills/demo/")).collect();
        let log = srv.lines_since(mark);
        let count = |s: &str| log.iter().filter(|l| l.contains(s)).count();
        println!(
            "{label}: exit={:?} {} ms installed={installed} code={:?}\n    server requests: none={} bad={} ok={}; raw output holds a password={leak_raw}; redacted output holds a password or the user={leak_out}; lock file holds a password={lock_leak}; lock source field={}\n    stdout: {}\n    stderr: {}",
            run.exit(),
            run.ms,
            code_of(&run.err).or_else(|| code_of(&run.out)),
            count("auth=none"),
            count("auth=bad"),
            count("auth=ok"),
            if lock.is_empty() { "no lock".to_string() } else { serde_json::from_str::<serde_json::Value>(&lock).ok().and_then(|v| v["skills"]["demo"]["source"].as_str().map(|s| gw.red.text(s))).unwrap_or_else(|| "none".into()) },
            first_lines(&run.out, 3),
            first_lines(&run.err, 3)
        );
        if !raw_hits.is_empty() { println!("    raw lines holding a password: {raw_hits:?}"); }
        println!("    staged home entries: {tree:?}");
        st.remove();
    }
    drop(srv);
    remove_sandbox(&base);
    println!("auth server stopped; sandbox removed: {}", !base.exists());
}

// ---------------------------------------------------------------------------------------------
// Item 5: archive and well-known sources

fn find_escapes(root: &Path, prefix: &str) -> Vec<String> {
    scan_tree(root).map(|v| v.into_iter().filter(|e| e.rel.rsplit('/').next().map(|n| n.starts_with(prefix)).unwrap_or(false)).map(|e| e.rel).collect()).unwrap_or_default()
}

fn archive() {
    let rd = runner_dir();
    let base = sandbox("archive");
    let srv = Server::start("archsrv", &[], &base);
    let lport = srv.lport;
    println!("archive server on 127.0.0.1:<n>");
    let sys_before = std::fs::read_dir(std::env::temp_dir()).map(|r| r.flatten().filter(|e| e.file_name().to_string_lossy().starts_with("evil-")).count()).unwrap_or(0);
    for scn in ["zip-ok", "zip-trav", "zip-bs", "zip-abs", "zip-count", "zip-hook", "zip-digest", "zip-con", "tgz-ok", "tgz-trav", "tgz-link", "tgz-big", "v1-ok", "v1-trav"] {
        let st = Staging::new("archive", &rd).unwrap();
        let gw = Gateway::new(&st);
        let src = format!("http://127.0.0.1:{lport}/{scn}");
        let mark = srv.mark();
        let r = gw.skills(&["add", &src, "-g", "-y", "--copy", "--agent", "codex", "--skill", "demo"], 90);
        let files: Vec<String> = list_rel(&st.home()).into_iter().filter(|p| p.contains("skills")).map(|p| p.replace('\\', "/")).filter(|p| !p.ends_with("skills")).collect();
        let esc = find_escapes(&st.root, "evil-");
        let lock_present = st.home().join(".agents/.skill-lock.json").is_file();
        let (grep, _) = check_staged_candidates(&st.home().join(".agents/skills"), &InstalledSet::default(), &Caps::default());
        let gate_text = if grep.clean() { "clean".to_string() } else { format!("{:?}", grep.codes()) };
        let hit_paths: Vec<String> = srv.lines_since(mark).into_iter().map(|l| l.split_whitespace().nth(1).unwrap_or("").replace(&format!("/{scn}"), "")).collect();
        println!(
            "{scn}: exit={:?} {} ms code={:?} requests={:?}\n    installed: [{}]; lock file written={}; staged-candidate gate: {}\n    escaped files inside the staging root: {:?}\n    text: {}",
            r.exit(),
            r.ms,
            code_of(&r.err).or_else(|| code_of(&r.out)),
            hit_paths,
            files.join(", "),
            lock_present,
            gate_text,
            esc,
            first_lines(&format!("{}\n{}", r.out, r.err).lines().filter(|l| l.contains("[SKILLS_") || l.contains("Installed") || l.contains("Selected") || l.contains("Failed") || l.contains("rejected") || l.contains("Error")).collect::<Vec<_>>().join("\n"), 3)
        );
        st.remove();
    }
    let sys_after = std::fs::read_dir(std::env::temp_dir()).map(|r| r.flatten().filter(|e| e.file_name().to_string_lossy().starts_with("evil-")).count()).unwrap_or(0);
    println!("evil-* entries in the system temp folder before/after: {sys_before}/{sys_after}");

    // direct downloads through the runner's own downloadSource (not reachable by CLI for a local URL)
    for f in ["raw-skill.md", "raw-zip-ok.zip", "raw-zip-trav.zip", "raw-zip-count.zip", "raw-tar-ok.tar.gz", "raw-tar-trav.tar.gz", "raw-tar-link.tar.gz"] {
        let tmp = base.join("dl-tmp");
        std::fs::create_dir_all(&tmp).unwrap();
        let o = Command::new(node_exe())
            .arg(tools_dir().join("dlprobe.mjs"))
            .arg(&rd)
            .arg(format!("http://127.0.0.1:{lport}/{f}"))
            .env("TEMP", &tmp)
            .env("TMP", &tmp)
            .output()
            .unwrap();
        let esc = find_escapes(&base, "evil-");
        println!("downloadSource {f}: {} | evil files under the sandbox: {:?}", String::from_utf8_lossy(&o.stdout).trim(), esc);
        remove_tree(&tmp);
    }
    drop(srv);
    remove_sandbox(&base);
}

/// A real hosted archive URL (type "download" in the runner's source parser).
fn real_archive() {
    let rd = runner_dir();
    for json in [false, true] {
        let st = Staging::new("realzip", &rd).unwrap();
        let gw = Gateway::new(&st);
        let mut args = vec!["add", "https://github.com/vercel-labs/skills/archive/refs/heads/main.zip", "-g", "-y", "--copy", "--agent", "codex"];
        if json {
            args.push("--json");
        }
        let r = gw.skills(&args, 120);
        let dirs: Vec<String> = std::fs::read_dir(st.home().join(".agents/skills")).map(|rd| rd.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect()).unwrap_or_default();
        let lock = lock_json(&st);
        let (rep, _) = check_staged_candidates(&st.home().join(".agents/skills"), &InstalledSet::default(), &Caps::default());
        println!(
            "github archive url json={json}: exit={:?} {} ms code={:?} installed folders={dirs:?} lock written={} sourceType/source in lock={} gate codes={:?}\n    {}",
            r.exit(),
            r.ms,
            code_of(&r.err).or_else(|| code_of(&r.out)),
            lock.is_some(),
            lock.as_ref().map(|v| v["skills"].as_object().map(|o| o.values().map(|e| format!("{}|{}", e["sourceType"], e["source"])).collect::<Vec<_>>().join(";")).unwrap_or_default()).unwrap_or_default(),
            rep.codes(),
            first_lines(&format!("{}\n{}", r.out, r.err).lines().filter(|l| l.contains("[SKILLS_") || l.contains("Installed") || l.contains("\"status\"") || l.contains("\"source\"") || l.contains("\"error\"")).collect::<Vec<_>>().join("\n"), 4)
        );
        st.remove();
    }
}

fn lock_json(st: &Staging) -> Option<serde_json::Value> {
    std::fs::read_to_string(st.home().join(".agents/.skill-lock.json")).ok().and_then(|t| serde_json::from_str(&t).ok())
}

fn main() {
    match std::env::args().nth(1).as_deref() {
        Some("survey") => survey(),
        Some("private") => private_repo(),
        Some("archive") => archive(),
        Some("real-archive") => real_archive(),
        _ => eprintln!("usage: gt08b survey|private|archive"),
    }
}