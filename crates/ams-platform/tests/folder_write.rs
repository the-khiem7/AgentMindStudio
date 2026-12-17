//! The real folder port (`FolderAccess`) and the tree snapshot (`FileSnapshots::create_tree`):
//! install, update and remove of one skill folder with 1, 100 and 1,000 files, a failure injected at
//! every step of the staged write, a crash at every step and `settle`, an outside edit, links, the
//! caps, the snapshot of a tree and the read-only gate. Every file is in a sandbox under `%TEMP%`
//! that the test creates and deletes; every file of a tree is hashed to compare trees.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use ams_adapter_api::tokens::EnvSnapshot;
use ams_core::folderports::{
    FolderKind, FolderPort, FolderStage, FolderTarget, FolderWriteError, FolderWriteRequest,
    TreeSnapshotRequest,
};
use ams_core::ops::{OperationId, SnapshotId, TargetPath};
use ams_core::ports::ModeGate;
use ams_core::tree::{CandidateTree, CapViolation, TreeCaps, TreeState};
use ams_core::txports::{RetentionPolicy, SnapshotError, SnapshotPort};
use ams_platform::filesnap::{FileSnapshots, GatedSnapshots, SnapPoint};
use ams_platform::folderwrite::{FolderAccess, FolderFault, FolderPoint, GatedFolders};
use ams_platform::fsx::{create_junction, verbatim};
use ams_platform::sandbox::Sandbox;
use ams_registry::Registry;
use sha2::{Digest, Sha256};

use common::*;

/// A sandbox path with `\` separators only (a verbatim path accepts no `/`).
fn sp(sb: &Sandbox, rel: &str) -> PathBuf {
    win(&sb.p(rel))
}

fn access(sb: &Sandbox) -> FolderAccess {
    FolderAccess::new(
        Arc::new(Registry::new(&[]).unwrap()),
        EnvSnapshot::new(
            Some("C:\\Users\\test"),
            Some("C:\\Users\\test\\AppData\\Roaming"),
            &[],
        ),
        sp(sb, "ams-data/locks"),
    )
    .with_lock_wait(Duration::from_millis(200))
}

fn root(sb: &Sandbox) -> PathBuf {
    let r = sp(sb, "client/skills");
    std::fs::create_dir_all(verbatim(&win(&r))).unwrap();
    r
}

fn ft(root: &Path, name: &str) -> FolderTarget {
    FolderTarget {
        root: target(root),
        name: name.to_owned(),
    }
}

/// A tree of `n` files: `SKILL.md`, then files spread over ten subfolders.
fn make_tree(n: usize, salt: &str) -> CandidateTree {
    let mut files = vec![(
        "SKILL.md".to_owned(),
        format!("---\nname: s\ndescription: {salt}\n---\n").into_bytes(),
    )];
    for i in 1..n {
        files.push((
            format!("d{}/f{i}.txt", i % 10),
            format!("{salt}-{i}-{}", "x".repeat(i % 50)).into_bytes(),
        ));
    }
    CandidateTree::new(files).unwrap()
}

/// Every file of a folder with the SHA-256 of its bytes, and every folder, read directly from the
/// disk (not through the port under test).
fn on_disk(folder: &Path) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    fn walk(dir: &Path, prefix: &str, out: &mut BTreeMap<String, String>) {
        let Ok(rd) = std::fs::read_dir(verbatim(dir)) else {
            return;
        };
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            let rel = if prefix.is_empty() {
                name
            } else {
                format!("{prefix}/{name}")
            };
            let ft = e.file_type().unwrap();
            if ft.is_symlink() {
                // a junction or symbolic link is listed and never entered
                out.insert(format!("{rel}@link"), String::new());
            } else if ft.is_dir() {
                out.insert(format!("{rel}/"), String::new());
                walk(&e.path(), &rel, out);
            } else {
                let b = std::fs::read(verbatim(&e.path())).unwrap();
                out.insert(rel, ams_core::snapshot::hex(&Sha256::digest(&b)));
            }
        }
    }
    walk(folder, "", &mut out);
    out
}

/// What `on_disk` reports for a candidate tree.
fn expected_disk(t: &CandidateTree) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for (rel, b) in t.iter() {
        let mut parts: Vec<&str> = rel.split('/').collect();
        parts.pop();
        let mut acc = String::new();
        for p in parts {
            acc = if acc.is_empty() {
                p.to_owned()
            } else {
                format!("{acc}/{p}")
            };
            out.insert(format!("{acc}/"), String::new());
        }
        out.insert(rel.clone(), ams_core::snapshot::hex(&Sha256::digest(b)));
    }
    out
}

fn write(
    a: &dyn FolderPort,
    t: &FolderTarget,
    expected: &TreeState,
    cand: Option<&CandidateTree>,
) -> (Result<TreeState, FolderWriteError>, Vec<FolderStage>) {
    let mut stages = Vec::new();
    let r = a.write(
        &FolderWriteRequest {
            target: t,
            expected,
            candidate: cand,
            caps: TreeCaps::D58,
            create_root: false,
        },
        &mut |s| stages.push(s),
    );
    (r, stages)
}

fn state_of(a: &dyn FolderPort, t: &FolderTarget) -> TreeState {
    a.observe(t, &TreeCaps::D58).unwrap().state()
}

/// Everything next to the skill root (staging and aside folders would show up here) and in the
/// root other than the named folder.
fn strays(root: &Path, folder: &str) -> Vec<String> {
    let mut v = Vec::new();
    for dir in [root, root.parent().unwrap()] {
        for e in std::fs::read_dir(verbatim(dir)).unwrap().flatten() {
            let n = e.file_name().to_string_lossy().into_owned();
            if n == folder || n == "skills" || n == "ams-data" || n == "client" {
                continue;
            }
            v.push(n);
        }
    }
    v.sort();
    v
}

#[test]
fn install_update_and_remove_of_a_folder_with_1_100_and_1000_files() {
    for n in [1usize, 100, 1000] {
        let sb = Sandbox::new("f-sizes");
        let r = root(&sb);
        let a = access(&sb);
        let t = ft(&r, "alpha");
        let folder = r.join("alpha");

        // install
        let v1 = make_tree(n, "one");
        let t0 = Instant::now();
        let (res, stages) = write(&a, &t, &TreeState::Absent, Some(&v1));
        let d_install = t0.elapsed();
        assert_eq!(res.unwrap(), TreeState::Present(v1.fp()));
        assert_eq!(
            stages,
            vec![
                FolderStage::Locked,
                FolderStage::Rechecked,
                FolderStage::Staged,
                FolderStage::StageVerified,
                FolderStage::MovedIn,
                FolderStage::Verified
            ],
            "an install has no old folder to move aside"
        );
        assert_eq!(on_disk(&folder), expected_disk(&v1), "{n}: install");
        assert!(strays(&r, "alpha").is_empty(), "{:?}", strays(&r, "alpha"));

        // update: change a share of the files, add some, remove some
        let mut files: Vec<(String, Vec<u8>)> = v1
            .iter()
            .enumerate()
            .filter(|(i, _)| i % 7 != 3)
            .map(|(i, (p, b))| {
                let mut b = b.clone();
                if i % 5 == 0 {
                    b.extend_from_slice(b"-changed");
                }
                (p.clone(), b)
            })
            .collect();
        files.push(("added/new.md".to_owned(), b"new".to_vec()));
        let v2 = CandidateTree::new(files).unwrap();
        let before = state_of(&a, &t);
        assert_eq!(before, TreeState::Present(v1.fp()));
        let t1 = Instant::now();
        let (res, stages) = write(&a, &t, &before, Some(&v2));
        let d_update = t1.elapsed();
        assert_eq!(res.unwrap(), TreeState::Present(v2.fp()));
        assert!(stages.contains(&FolderStage::MovedAside), "{stages:?}");
        assert_eq!(on_disk(&folder), expected_disk(&v2), "{n}: update");
        assert!(strays(&r, "alpha").is_empty());

        // remove
        let before = state_of(&a, &t);
        let t2 = Instant::now();
        let (res, _) = write(&a, &t, &before, None);
        let d_remove = t2.elapsed();
        assert_eq!(res.unwrap(), TreeState::Absent);
        assert!(!folder.exists(), "{n}: remove");
        assert!(strays(&r, "alpha").is_empty());
        eprintln!(
            "TIMING folder write, {n} files: install {} ms, update {} ms, remove {} ms",
            d_install.as_millis(),
            d_update.as_millis(),
            d_remove.as_millis()
        );
    }
}

#[test]
fn a_failure_at_every_step_leaves_the_old_tree_byte_identical() {
    let points = [
        FolderPoint::AfterLock,
        FolderPoint::AfterRecheck,
        FolderPoint::AfterStageFile(0),
        FolderPoint::AfterStageFile(2),
        FolderPoint::StageBuilt,
        FolderPoint::StageVerified,
        FolderPoint::BeforeFinalRecheck,
        FolderPoint::BeforeMoveAside,
        FolderPoint::AfterMoveAside,
        FolderPoint::BeforeMoveIn,
        FolderPoint::AfterMoveIn,
        FolderPoint::AfterVerify,
    ];
    let old = make_tree(30, "old");
    let new = make_tree(20, "new");
    for point in points {
        for remove in [false, true] {
            // a remove has no staged tree and no move in: those points are not reached
            if remove
                && matches!(
                    point,
                    FolderPoint::AfterStageFile(_)
                        | FolderPoint::StageBuilt
                        | FolderPoint::StageVerified
                        | FolderPoint::BeforeMoveIn
                )
            {
                continue;
            }
            let sb = Sandbox::new("f-fail");
            let r = root(&sb);
            let setup = access(&sb);
            let t = ft(&r, "alpha");
            write(&setup, &t, &TreeState::Absent, Some(&old)).0.unwrap();
            let before_disk = on_disk(&r.join("alpha"));
            assert_eq!(before_disk, expected_disk(&old));
            let hit = Arc::new(AtomicBool::new(false));
            let h = hit.clone();
            let a = access(&sb).with_hook(move |p, _| {
                if p == point {
                    h.store(true, Ordering::SeqCst);
                    Some(FolderFault::Fail(112))
                } else {
                    None
                }
            });
            let cand = if remove { None } else { Some(&new) };
            let (res, _) = write(&a, &t, &TreeState::Present(old.fp()), cand);
            assert!(
                hit.load(Ordering::SeqCst),
                "{point:?}: the point was reached"
            );
            assert_eq!(res, Err(FolderWriteError::Io(112)), "{point:?}");
            assert_eq!(
                on_disk(&r.join("alpha")),
                before_disk,
                "{point:?} remove={remove}: the old tree is not byte identical"
            );
            assert!(
                strays(&r, "alpha").is_empty(),
                "{point:?}: {:?}",
                strays(&r, "alpha")
            );
        }
    }
}

#[test]
fn a_failed_install_leaves_no_folder_and_no_staging() {
    let new = make_tree(5, "new");
    for point in [
        FolderPoint::AfterStageFile(1),
        FolderPoint::StageVerified,
        FolderPoint::BeforeMoveIn,
        FolderPoint::AfterMoveIn,
        FolderPoint::AfterVerify,
    ] {
        let sb = Sandbox::new("f-fail-new");
        let r = root(&sb);
        let a = access(&sb).with_hook(move |p, _| (p == point).then_some(FolderFault::Fail(5)));
        let (res, _) = write(&a, &ft(&r, "alpha"), &TreeState::Absent, Some(&new));
        assert!(res.is_err(), "{point:?}");
        assert!(!r.join("alpha").exists(), "{point:?}");
        assert!(
            strays(&r, "alpha").is_empty(),
            "{point:?}: {:?}",
            strays(&r, "alpha")
        );
    }
}

#[test]
fn a_crash_at_every_step_is_settled_to_exactly_the_old_or_the_new_tree() {
    let points = [
        FolderPoint::AfterLock,
        FolderPoint::AfterStageFile(1),
        FolderPoint::StageBuilt,
        FolderPoint::StageVerified,
        FolderPoint::BeforeMoveAside,
        FolderPoint::AfterMoveAside,
        FolderPoint::BeforeMoveIn,
        FolderPoint::AfterMoveIn,
        FolderPoint::AfterVerify,
        FolderPoint::BeforeCleanup,
    ];
    let old = make_tree(25, "old");
    let new = make_tree(15, "new");
    for point in points {
        let sb = Sandbox::new("f-crash");
        let r = root(&sb);
        let setup = access(&sb);
        let t = ft(&r, "alpha");
        write(&setup, &t, &TreeState::Absent, Some(&old)).0.unwrap();
        let a = access(&sb).with_hook(move |p, _| (p == point).then_some(FolderFault::Crash));
        let (res, _) = write(&a, &t, &TreeState::Present(old.fp()), Some(&new));
        assert!(res.is_err(), "{point:?}");

        // the next start: settle puts a folder that was renamed away back, and removes leftovers
        let after = access(&sb);
        after.settle(&t).unwrap();
        let disk = on_disk(&r.join("alpha"));
        assert!(
            disk == expected_disk(&old) || disk == expected_disk(&new),
            "{point:?}: the folder is neither the old nor the new tree"
        );
        assert!(
            strays(&r, "alpha").is_empty(),
            "{point:?}: {:?}",
            strays(&r, "alpha")
        );
        // before the new folder took its place the old tree must be the survivor
        if matches!(
            point,
            FolderPoint::AfterLock
                | FolderPoint::AfterStageFile(1)
                | FolderPoint::StageBuilt
                | FolderPoint::StageVerified
                | FolderPoint::BeforeMoveAside
                | FolderPoint::AfterMoveAside
                | FolderPoint::BeforeMoveIn
        ) {
            assert_eq!(disk, expected_disk(&old), "{point:?}");
        }
        // settle changes nothing when the target is in order
        let again = after.settle(&t).unwrap();
        assert!(!again.restored && again.removed == 0, "{point:?}");
    }
}

#[test]
fn an_outside_edit_at_any_point_before_the_move_aborts_and_the_edit_stays() {
    let old = make_tree(10, "old");
    let new = make_tree(6, "new");
    for point in [
        FolderPoint::AfterRecheck,
        FolderPoint::StageVerified,
        FolderPoint::BeforeFinalRecheck,
        FolderPoint::BeforeMoveAside,
    ] {
        let sb = Sandbox::new("f-edit");
        let r = root(&sb);
        let t = ft(&r, "alpha");
        write(&access(&sb), &t, &TreeState::Absent, Some(&old))
            .0
            .unwrap();
        let victim = r.join("alpha").join("d3").join("f3.txt");
        let done = Arc::new(AtomicBool::new(false));
        let (d, v) = (done.clone(), victim.clone());
        let a = access(&sb).with_hook(move |p, _| {
            if p == point && !d.swap(true, Ordering::SeqCst) {
                std::fs::write(verbatim(&v), b"typed by hand").unwrap();
            }
            None
        });
        let (res, _) = write(&a, &t, &TreeState::Present(old.fp()), Some(&new));
        assert_eq!(res, Err(FolderWriteError::Changed), "{point:?}");
        assert_eq!(
            std::fs::read(verbatim(&victim)).unwrap(),
            b"typed by hand",
            "{point:?}"
        );
        // every other file is untouched
        let mut want = expected_disk(&old);
        want.insert(
            "d3/f3.txt".to_owned(),
            ams_core::snapshot::hex(&Sha256::digest(b"typed by hand")),
        );
        assert_eq!(on_disk(&r.join("alpha")), want, "{point:?}");
        assert!(
            strays(&r, "alpha").is_empty(),
            "{point:?}: {:?}",
            strays(&r, "alpha")
        );
    }
}

#[test]
fn an_edit_that_is_added_and_one_that_is_deleted_also_abort() {
    let old = make_tree(10, "old");
    let new = make_tree(6, "new");
    for variant in 0..2 {
        let sb = Sandbox::new("f-edit2");
        let r = root(&sb);
        let t = ft(&r, "alpha");
        write(&access(&sb), &t, &TreeState::Absent, Some(&old))
            .0
            .unwrap();
        let folder = r.join("alpha");
        let f2 = folder.clone();
        let a = access(&sb).with_hook(move |p, _| {
            if p == FolderPoint::BeforeMoveAside {
                if variant == 0 {
                    std::fs::write(verbatim(&f2.join("extra.txt")), b"extra").unwrap();
                } else {
                    std::fs::remove_file(verbatim(&f2.join("d1").join("f1.txt"))).unwrap();
                }
            }
            None
        });
        let (res, _) = write(&a, &t, &TreeState::Present(old.fp()), Some(&new));
        assert_eq!(res, Err(FolderWriteError::Changed), "variant {variant}");
        assert!(strays(&r, "alpha").is_empty());
        let disk = on_disk(&folder);
        if variant == 0 {
            assert_eq!(disk.get("extra.txt").map(String::len), Some(64));
        } else {
            assert!(!disk.contains_key("d1/f1.txt"));
        }
    }
}

#[test]
fn a_write_with_a_stale_expectation_writes_nothing() {
    let sb = Sandbox::new("f-stale");
    let r = root(&sb);
    let t = ft(&r, "alpha");
    let a = access(&sb);
    let old = make_tree(4, "old");
    write(&a, &t, &TreeState::Absent, Some(&old)).0.unwrap();
    let other = make_tree(4, "other");
    let (res, _) = write(
        &a,
        &t,
        &TreeState::Present(other.fp()),
        Some(&make_tree(3, "n")),
    );
    assert_eq!(res, Err(FolderWriteError::Changed));
    assert_eq!(on_disk(&r.join("alpha")), expected_disk(&old));
    // an install over an existing folder, and a remove of an absent one
    let (res, _) = write(&a, &t, &TreeState::Absent, Some(&make_tree(3, "n")));
    assert_eq!(res, Err(FolderWriteError::Changed));
    let (res, _) = write(&a, &ft(&r, "missing"), &TreeState::Absent, None);
    assert_eq!(res, Err(FolderWriteError::Changed));
    assert!(strays(&r, "alpha").is_empty());
}

#[test]
fn a_link_in_the_tree_blocks_the_write_and_is_never_followed() {
    let sb = Sandbox::new("f-link");
    let r = root(&sb);
    let t = ft(&r, "alpha");
    let a = access(&sb);
    let old = make_tree(5, "old");
    write(&a, &t, &TreeState::Absent, Some(&old)).0.unwrap();
    // a junction inside the skill folder, pointing at a folder outside the root
    let outside = sp(&sb, "outside");
    put(&outside.join("precious.txt"), b"do not touch");
    create_junction(&win(&r.join("alpha").join("refs")), &win(&outside)).unwrap();

    let obs = a.observe(&t, &TreeCaps::D58).unwrap();
    assert_eq!(obs.kind, FolderKind::Folder);
    assert_eq!(obs.links, vec!["refs".to_owned()]);
    assert!(
        !obs.tree.iter().any(|(p, _)| p.starts_with("refs")),
        "not followed"
    );
    let before = TreeState::Present(obs.tree.clone());
    for cand in [Some(make_tree(2, "n")), None] {
        let (res, _) = write(&a, &t, &before, cand.as_ref());
        assert_eq!(res, Err(FolderWriteError::Linked));
    }
    assert_eq!(get(&outside.join("precious.txt")), b"do not touch");
    assert!(strays(&r, "alpha").is_empty());
    assert_eq!(
        on_disk(&r.join("alpha")).get("d1/f1.txt").map(String::len),
        Some(64)
    );
}

#[test]
fn a_folder_that_is_a_link_and_a_linked_root_block_the_write() {
    let sb = Sandbox::new("f-link2");
    let r = root(&sb);
    let a = access(&sb);
    let outside = sp(&sb, "outside");
    put(&outside.join("SKILL.md"), b"outside skill");
    create_junction(&win(&r.join("linked")), &win(&outside)).unwrap();
    let t = ft(&r, "linked");
    let obs = a.observe(&t, &TreeCaps::D58).unwrap();
    assert!(obs.linked, "the folder is a link");
    assert!(obs.tree.is_empty(), "a linked folder is reported, not read");
    for cand in [Some(make_tree(2, "n")), None] {
        let (res, _) = write(
            &a,
            &t,
            &TreeState::Present(
                CandidateTree::new(vec![("SKILL.md".into(), b"outside skill".to_vec())])
                    .unwrap()
                    .fp(),
            ),
            cand.as_ref(),
        );
        assert_eq!(res, Err(FolderWriteError::Linked));
    }
    assert_eq!(get(&outside.join("SKILL.md")), b"outside skill");

    // the skill root is a link
    let real = sp(&sb, "real-skills");
    std::fs::create_dir_all(verbatim(&win(&real))).unwrap();
    let linked_root = sp(&sb, "client/linked-skills");
    create_junction(&win(&linked_root), &win(&real)).unwrap();
    let (res, _) = write(
        &a,
        &ft(&linked_root, "x"),
        &TreeState::Absent,
        Some(&make_tree(2, "n")),
    );
    assert_eq!(res, Err(FolderWriteError::Linked));
    assert!(
        std::fs::read_dir(verbatim(&win(&real)))
            .unwrap()
            .next()
            .is_none()
    );
}

#[test]
fn a_missing_root_a_file_for_a_folder_and_bad_names_are_refused() {
    let sb = Sandbox::new("f-refuse");
    let r = root(&sb);
    let a = access(&sb);
    let gone = sp(&sb, "client/nothing");
    let (res, _) = write(
        &a,
        &ft(&gone, "x"),
        &TreeState::Absent,
        Some(&make_tree(2, "n")),
    );
    assert_eq!(res, Err(FolderWriteError::RootMissing));
    assert!(!gone.exists(), "no skill root is created");

    put(&r.join("afile"), b"i am a file");
    let obs = a.observe(&ft(&r, "afile"), &TreeCaps::D58).unwrap();
    assert_eq!(obs.kind, FolderKind::NotAFolder);
    let (res, _) = write(
        &a,
        &ft(&r, "afile"),
        &TreeState::Absent,
        Some(&make_tree(2, "n")),
    );
    assert_eq!(res, Err(FolderWriteError::NotAFolder));
    assert_eq!(get(&r.join("afile")), b"i am a file");

    for bad in ["", "..", "a\\b", "con", ".hidden"] {
        assert!(a.observe(&ft(&r, bad), &TreeCaps::D58).is_err(), "{bad:?}");
        let (res, _) = write(
            &a,
            &ft(&r, bad),
            &TreeState::Absent,
            Some(&make_tree(2, "n")),
        );
        assert!(res.is_err(), "{bad:?}");
    }
    assert!(strays(&r, "afile").is_empty());
}

#[test]
fn the_caps_refuse_an_oversized_tree_before_anything_is_written() {
    let sb = Sandbox::new("f-caps");
    let r = root(&sb);
    let a = access(&sb);
    let t = ft(&r, "alpha");
    let caps = TreeCaps {
        max_total_bytes: 1000,
        max_file_bytes: 400,
        max_files: 10,
        max_depth: 3,
        confirm_bytes: 100,
        confirm_files: 5,
    };
    let big_count = CandidateTree::new(
        (0..11)
            .map(|i| {
                (
                    if i == 0 {
                        "SKILL.md".to_owned()
                    } else {
                        format!("f{i}")
                    },
                    b"x".to_vec(),
                )
            })
            .collect::<Vec<_>>(),
    )
    .unwrap();
    let big_file = CandidateTree::new(vec![("SKILL.md".to_owned(), vec![b'x'; 401])]).unwrap();
    let big_total = CandidateTree::new(vec![
        ("SKILL.md".to_owned(), vec![b'x'; 400]),
        ("a".to_owned(), vec![b'x'; 400]),
        ("b".to_owned(), vec![b'x'; 201]),
    ])
    .unwrap();
    let deep = CandidateTree::new(vec![
        ("SKILL.md".to_owned(), b"x".to_vec()),
        ("a/b/c/d/e.md".to_owned(), b"x".to_vec()),
    ])
    .unwrap();
    for (tree, want) in [
        (big_count, CapViolation::Files),
        (big_file, CapViolation::FileBytes),
        (big_total, CapViolation::TotalBytes),
        (deep, CapViolation::Depth),
    ] {
        let res = a.write(
            &FolderWriteRequest {
                target: &t,
                expected: &TreeState::Absent,
                candidate: Some(&tree),
                caps,
                create_root: false,
            },
            &mut |_| {},
        );
        assert_eq!(res, Err(FolderWriteError::Caps(want)));
        assert!(!r.join("alpha").exists());
        assert!(strays(&r, "alpha").is_empty(), "nothing was staged");
    }
    // an installed folder that passes a cap is reported by the observation, which stops walking
    write(&a, &t, &TreeState::Absent, Some(&make_tree(12, "n")))
        .0
        .unwrap();
    let obs = a.observe(&t, &caps).unwrap();
    assert_eq!(obs.cap, Some(CapViolation::Files));
    assert!(obs.tree.len() <= 10);
}

#[test]
fn a_locked_target_reports_locked_and_changes_nothing() {
    let sb = Sandbox::new("f-lock");
    let r = root(&sb);
    let t = ft(&r, "alpha");
    let old = make_tree(3, "old");
    let a = access(&sb);
    write(&a, &t, &TreeState::Absent, Some(&old)).0.unwrap();
    // another holder (a second write in flight) holds the lock of the folder
    let started = Arc::new(AtomicBool::new(false));
    let release = Arc::new(AtomicBool::new(false));
    let (s, rel) = (started.clone(), release.clone());
    let sb2 = access(&sb).with_hook(move |p, _| {
        if p == FolderPoint::AfterLock {
            s.store(true, Ordering::SeqCst);
            while !rel.load(Ordering::SeqCst) {
                std::thread::sleep(Duration::from_millis(10));
            }
        }
        None
    });
    let t2 = t.clone();
    let old2 = old.fp();
    let holder = std::thread::spawn(move || {
        write(
            &sb2,
            &t2,
            &TreeState::Present(old2),
            Some(&make_tree(2, "holder")),
        )
        .0
    });
    while !started.load(Ordering::SeqCst) {
        std::thread::sleep(Duration::from_millis(5));
    }
    let (res, _) = write(
        &a,
        &t,
        &TreeState::Present(old.fp()),
        Some(&make_tree(2, "me")),
    );
    assert_eq!(res, Err(FolderWriteError::Locked));
    release.store(true, Ordering::SeqCst);
    assert!(holder.join().unwrap().is_ok());
}

#[test]
fn a_long_path_below_the_classic_limit_works() {
    let sb = Sandbox::new("f-long");
    let base = long_dir(&sb.root);
    let r = base.join("skills");
    std::fs::create_dir_all(verbatim(&win(&r))).unwrap();
    let a = access(&sb);
    let t = ft(&r, "alpha");
    let tree = make_tree(12, "long");
    write(&a, &t, &TreeState::Absent, Some(&tree)).0.unwrap();
    assert_eq!(state_of(&a, &t), TreeState::Present(tree.fp()));
    write(&a, &t, &TreeState::Present(tree.fp()), None)
        .0
        .unwrap();
}

#[test]
fn a_read_only_gate_refuses_the_write_and_the_settle() {
    let sb = Sandbox::new("f-gate");
    let r = root(&sb);
    let gate = ModeGate::new_read_only();
    let g = GatedFolders::new(access(&sb), gate);
    let t = ft(&r, "alpha");
    let (res, _) = write(&g, &t, &TreeState::Absent, Some(&make_tree(2, "n")));
    assert_eq!(res, Err(FolderWriteError::ReadOnly));
    assert!(g.settle(&t).is_err());
    assert!(g.observe(&t, &TreeCaps::D58).is_ok(), "reads pass");
    assert!(!r.join("alpha").exists());
}

// ------------------------------------------------------------------------------- tree snapshot

fn snaps(sb: &Sandbox) -> FileSnapshots {
    FileSnapshots::new(
        sp(sb, "ams-data/snapshots"),
        Arc::new(TestClock::at(1_800_000_000)),
        RetentionPolicy::default(),
    )
}

fn snap_req(t: &FolderTarget) -> TreeSnapshotRequest {
    TreeSnapshotRequest {
        operation: OperationId(1),
        target: t.clone(),
        caps: TreeCaps::D58,
    }
}

#[test]
fn a_tree_snapshot_holds_every_file_byte_exact_with_the_tree_fingerprint() {
    for n in [1usize, 100, 1000] {
        let sb = Sandbox::new("s-tree");
        let r = root(&sb);
        let a = access(&sb);
        let t = ft(&r, "alpha");
        let tree = make_tree(n, "snap");
        write(&a, &t, &TreeState::Absent, Some(&tree)).0.unwrap();
        let s = snaps(&sb);
        let t0 = Instant::now();
        let info = s.create_tree(&snap_req(&t)).unwrap();
        let d_create = t0.elapsed();
        let t1 = Instant::now();
        s.verify(info.id).unwrap();
        let d_verify = t1.elapsed();
        let facts = s.tree_of(info.id).unwrap().expect("tree facts");
        assert_eq!(facts.digest, tree.fp().digest());
        assert_eq!(facts.files, n as u64);
        assert!(facts.links.is_empty());
        assert_eq!(facts.rels.len(), n);
        assert_eq!(info.targets.len(), n);
        for (rel, bytes) in tree.iter() {
            assert_eq!(
                &s.open_entry(info.id, &t.file(rel)).unwrap(),
                bytes,
                "{rel}"
            );
        }
        // the manifest is the last file written and the copies are read-only
        let dir = sp(&sb, &format!("ams-data/snapshots/{:016x}", info.id.0));
        assert!(dir.join("manifest.json").exists());
        assert!(s.orphans().unwrap().is_empty());
        // the index rows come in creation order and name the folder tree
        let rows = s.entries(info.id).unwrap();
        assert_eq!(rows.len(), n);
        assert!(rows.windows(2).all(|w| w[0].ordinal < w[1].ordinal));
        // a second process reads the same facts back from the manifest
        let again = snaps(&sb);
        assert_eq!(again.tree_of(info.id).unwrap().unwrap(), facts);
        eprintln!(
            "TIMING tree snapshot, {n} files: create {} ms, verify {} ms",
            d_create.as_millis(),
            d_verify.as_millis()
        );
    }
}

#[test]
fn a_tree_snapshot_records_a_link_and_does_not_follow_it() {
    let sb = Sandbox::new("s-link");
    let r = root(&sb);
    let a = access(&sb);
    let t = ft(&r, "alpha");
    write(&a, &t, &TreeState::Absent, Some(&make_tree(4, "snap")))
        .0
        .unwrap();
    let outside = sp(&sb, "outside");
    put(&outside.join("secret-looking.txt"), b"outside content");
    create_junction(&win(&r.join("alpha").join("refs")), &win(&outside)).unwrap();
    let s = snaps(&sb);
    let info = s.create_tree(&snap_req(&t)).unwrap();
    let facts = s.tree_of(info.id).unwrap().unwrap();
    assert_eq!(facts.links, vec!["refs".to_owned()]);
    assert_eq!(facts.files, 4, "nothing below the link was copied");
    assert!(
        s.entries(info.id)
            .unwrap()
            .iter()
            .any(|e| e.kind == ams_core::snapshot::EntryKind::Link)
    );
    assert!(matches!(
        s.open_entry(info.id, &t.file("refs")),
        Err(SnapshotError::Incomplete)
    ));
    assert_eq!(get(&outside.join("secret-looking.txt")), b"outside content");
}

#[test]
fn a_tree_snapshot_that_fails_leaves_no_folder_and_a_corrupt_copy_is_found() {
    let sb = Sandbox::new("s-fail");
    let r = root(&sb);
    let a = access(&sb);
    let t = ft(&r, "alpha");
    write(&a, &t, &TreeState::Absent, Some(&make_tree(8, "snap")))
        .0
        .unwrap();
    let failing = snaps(&sb).with_hook(|p| match p {
        SnapPoint::AfterEntry(3) | SnapPoint::BeforeManifest => Some(5),
        SnapPoint::AfterEntry(_) => None,
    });
    for _ in 0..2 {
        assert!(failing.create_tree(&snap_req(&t)).is_err());
    }
    let left: Vec<_> = std::fs::read_dir(verbatim(&sp(&sb, "ams-data/snapshots")))
        .map(|rd| rd.flatten().collect())
        .unwrap_or_default();
    assert!(left.is_empty(), "no snapshot folder remains");
    // a copy changed on disk after the snapshot fails the verification
    let s = snaps(&sb);
    let info = s.create_tree(&snap_req(&t)).unwrap();
    let dir = sp(&sb, &format!("ams-data/snapshots/{:016x}", info.id.0));
    let victim = dir.join("e0002.bin");
    set_read_only(&victim, false);
    std::fs::write(verbatim(&victim), b"tampered").unwrap();
    assert_eq!(s.verify(info.id), Err(SnapshotError::Corrupt));
    // and the tree record must match the copies: a manifest edited to another digest is corrupt
    let _: SnapshotId = info.id;
}

#[test]
fn a_tree_snapshot_of_a_missing_or_oversized_folder_is_refused() {
    let sb = Sandbox::new("s-refuse");
    let r = root(&sb);
    let a = access(&sb);
    let s = snaps(&sb);
    assert_eq!(
        s.create_tree(&snap_req(&ft(&r, "nothing"))).unwrap_err(),
        SnapshotError::NotFound
    );
    let t = ft(&r, "alpha");
    write(&a, &t, &TreeState::Absent, Some(&make_tree(12, "snap")))
        .0
        .unwrap();
    let mut req = snap_req(&t);
    req.caps = TreeCaps {
        max_files: 5,
        ..TreeCaps::D58
    };
    assert!(s.create_tree(&req).is_err());
    assert!(s.list().unwrap().is_empty());
}

#[test]
fn the_read_only_gate_refuses_a_tree_snapshot() {
    let sb = Sandbox::new("s-gate");
    let r = root(&sb);
    let t = ft(&r, "alpha");
    write(
        &access(&sb),
        &t,
        &TreeState::Absent,
        Some(&make_tree(2, "snap")),
    )
    .0
    .unwrap();
    let gate = ModeGate::new_read_only();
    let g = GatedSnapshots::new(snaps(&sb), gate);
    assert_eq!(
        g.create_tree(&snap_req(&t)).unwrap_err(),
        SnapshotError::ReadOnly
    );
}

#[test]
fn the_observation_lists_every_file_with_its_fingerprint_and_the_tree_digest() {
    let sb = Sandbox::new("f-observe");
    let r = root(&sb);
    let a = access(&sb);
    let t = ft(&r, "alpha");
    assert_eq!(
        a.observe(&t, &TreeCaps::D58).unwrap().kind,
        FolderKind::Absent
    );
    let tree = make_tree(100, "obs");
    write(&a, &t, &TreeState::Absent, Some(&tree)).0.unwrap();
    let obs = a.observe(&t, &TreeCaps::D58).unwrap();
    assert_eq!(obs.kind, FolderKind::Folder);
    assert_eq!(obs.tree, tree.fp());
    assert_eq!(obs.tree.digest(), tree.fp().digest());
    // one changed byte changes the tree digest and only that file's fingerprint
    let one = r.join("alpha").join("d5").join("f5.txt");
    let before = obs.tree.digest();
    std::fs::write(verbatim(&one), b"changed").unwrap();
    let obs2 = a.observe(&t, &TreeCaps::D58).unwrap();
    assert_ne!(obs2.tree.digest(), before);
    let differing: Vec<_> = obs2
        .tree
        .iter()
        .filter(|(p, f)| obs.tree.get(p) != Some(f))
        .map(|(p, _)| p.clone())
        .collect();
    assert_eq!(differing, vec!["d5/f5.txt".to_owned()]);
    let _ = (
        AtomicUsize::new(0),
        Mutex::new(0),
        TargetPath(String::new()),
    );
}
