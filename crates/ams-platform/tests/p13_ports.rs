//! P13 (AMS-Q9): the same test bodies against a fake and the real implementation of the ports.
//! Run: cargo test --release --test p13_ports -- --nocapture --test-threads=1
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::print_stdout,
    clippy::panic
)] // test code
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;

use ams_core::ports::*;
use ams_platform::port_bodies::*;
use ams_platform::ports::*;
use ams_platform::sandbox::Sandbox;

fn echo() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_echo-args"))
}

/// A root whose path has spaces and non-ASCII characters (TST-44), with a file outside it.
fn real_root(sb: &Sandbox) -> RealFs {
    let root = sb.root.join("ro ot").join("\u{fc}ber \u{65e5}\u{672c}");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(root.parent().unwrap().join("outside.txt"), "OUTSIDE").unwrap();
    RealFs::open(&root).unwrap()
}

#[test]
fn tst44_fake() {
    tst44_bounded_read_write(&FakeFs::new());
    println!("RESULT P13.1 TST-44 body against FakeFs: pass");
}

#[test]
fn tst44_real() {
    let sb = Sandbox::new("p13-44");
    tst44_bounded_read_write(&real_root(&sb));
    println!("RESULT P13.1 TST-44 body against RealFs (root with spaces and non-ASCII): pass");
}

#[test]
fn tst45_fake() {
    tst45_replace_and_locks(&FakeFs::new());
    println!("RESULT P13.2 TST-45 body against FakeFs: pass");
}

#[test]
fn tst45_real() {
    let sb = Sandbox::new("p13-45");
    tst45_replace_and_locks(&real_root(&sb));
    println!("RESULT P13.2 TST-45 body against RealFs (ReplaceFileW, File::try_lock): pass");
}

#[test]
fn tst46_fake() {
    tst46_process(&FakeRun::new(), &echo());
    println!("RESULT P13.3 TST-46 body against FakeRun: pass");
}

#[test]
fn tst46_real() {
    tst46_process(&RealRun, &echo());
    println!("RESULT P13.3 TST-46 body against RealRun (job object runner): pass");
}

#[test]
fn tst48_fake() {
    tst48_read_only_purity(
        &FakeFs::new(),
        &Counting::new(FakeRun::new()),
        &Counting::new(FakeNet),
    );
    println!("RESULT P13.4 TST-48 body against FakeFs and FakeRun: pass");
}

#[test]
fn tst48_real() {
    let sb = Sandbox::new("p13-48");
    tst48_read_only_purity(
        &real_root(&sb),
        &Counting::new(RealRun),
        &Counting::new(FakeNet),
    );
    println!(
        "RESULT P13.4 TST-48 body against RealFs and RealRun (`NetPort` is a fake in both runs): pass"
    );
}

/// Negative controls: a deliberately wrong implementation must fail the shared body.
#[test]
fn negative_controls_fail_the_shared_bodies() {
    let broken_fake = catch_unwind(AssertUnwindSafe(|| {
        tst44_bounded_read_write(&FakeFs::without_lexical_check())
    }));
    println!(
        "RESULT P13.5a FakeFs without its escape check: TST-44 body fails={}",
        broken_fake.is_err()
    );
    assert!(broken_fake.is_err());
    let sb = Sandbox::new("p13-neg");
    let root = sb.root.join("ro ot").join("\u{fc}ber \u{65e5}\u{672c}");
    std::fs::create_dir_all(&root).unwrap();
    let broken_real = catch_unwind(AssertUnwindSafe(|| {
        tst44_bounded_read_write(&RealFs::without_lexical_check(&root).unwrap())
    }));
    println!(
        "RESULT P13.5b RealFs without its lexical check (cap-std alone, error code differs): TST-44 body fails={}",
        broken_real.is_err()
    );
    assert!(broken_real.is_err());
}
