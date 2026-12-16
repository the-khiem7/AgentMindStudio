//! P12 read-only mode. Run: cargo test --release --test p12_readonly -- --nocapture
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::print_stdout,
    clippy::panic
)] // test code
use std::cell::Cell;
use std::io;
use std::sync::atomic::AtomicBool;

use ams_platform::caps::*;
use ams_platform::sandbox::Sandbox;
use ams_platform::scan::{scan_cap, tree_hash};

#[derive(Default)]
struct FakeProc(Cell<u32>);
impl ProcessPort for FakeProc {
    fn run(&self, _exe: &str) -> io::Result<()> {
        self.0.set(self.0.get() + 1);
        Ok(())
    }
}
#[derive(Default)]
struct FakeNet(Cell<u32>);
impl NetworkPort for FakeNet {
    fn get(&self, _url: &str) -> io::Result<Vec<u8>> {
        self.0.set(self.0.get() + 1);
        Ok(vec![])
    }
}

/// A read-only service: it receives a `ReadRoot` and ports that exist only for the write-capable composition.
fn read_only_scan(root: &ReadRoot, _p: &dyn ProcessPort, _n: &dyn NetworkPort) -> io::Result<u64> {
    let st = scan_cap(root, &AtomicBool::new(false))?;
    let _ = root.read("one.toml")?;
    Ok(st.files)
}

#[test]
fn p12_compile_fail() {
    let t = trybuild::TestCases::new();
    t.compile_fail("tests/ui/readonly_cannot_replace.rs");
    t.compile_fail("tests/ui/readonly_cannot_forge_authority.rs");
    t.compile_fail("tests/ui/readonly_cannot_open_write_root.rs");
}

#[test]
fn p12_tree_hash_unchanged() {
    let sb = Sandbox::new("p12");
    for d in 0..5 {
        std::fs::create_dir_all(sb.root.join(format!("a/d{d}"))).unwrap();
        for f in 0..20 {
            std::fs::write(
                sb.root.join(format!("a/d{d}/f{f}.toml")),
                format!("v = {d}{f}"),
            )
            .unwrap();
        }
    }
    std::fs::write(sb.root.join("a/one.toml"), "one = 1").unwrap();
    let before = tree_hash(&sb.root).unwrap();
    let (p, n) = (FakeProc::default(), FakeNet::default());
    let root = ReadRoot::open(&sb.root.join("a")).unwrap();
    let files = read_only_scan(&root, &p, &n).unwrap();
    let after = tree_hash(&sb.root).unwrap();
    println!(
        "RESULT P12.2 read-only scan of {files} files: tree hash unchanged={}, process calls={}, network calls={}",
        before == after,
        p.0.get(),
        n.0.get()
    );
    assert_eq!(before, after);
    assert_eq!((p.0.get(), n.0.get()), (0, 0));
    // control: the same tree hash detects a write through the write-capable type
    let auth = ModeSwitch::grant_write_after_confirmation();
    let w = WriteRoot::open(&sb.root.join("a"), &auth).unwrap();
    w.replace("one.toml", b"one = 2").unwrap();
    let changed = tree_hash(&sb.root).unwrap();
    println!(
        "RESULT P12.2b control: after a WriteRoot::replace the tree hash differs={}",
        changed != before
    );
    assert_ne!(changed, before);
}
