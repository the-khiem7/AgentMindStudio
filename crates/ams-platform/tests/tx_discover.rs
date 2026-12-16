//! The real `DiscoverPort` (`FileDiscover`): sources resolved against a sandbox environment, read
//! under the bounded-read rules, fingerprinted, linked files reported and a plan's fingerprint
//! re-read through the write port. Every file is in a sandbox under `%TEMP%`.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::sync::Arc;

use ams_adapter_api::model::{AdapterId, ReadState, ScopeKind, SourceId};
use ams_adapter_api::tokens::{EnvSnapshot, TokenDef};
use ams_adapter_api::{AdapterEntry, RegisterFn};
use ams_core::ops::{FileFp, TargetPath};
use ams_core::txports::{DiscoverPort, PortFailure, WritePort, WriteRequest};
use ams_platform::filediscover::FileDiscover;
use ams_platform::filewrite::FileWrite;
use ams_platform::fsx::create_junction;
use ams_platform::sandbox::Sandbox;
use ams_registry::Registry;

use common::*;

fn demo() -> AdapterEntry {
    let descriptor = serde_json::json!({
        "id": "demo",
        "harness": "Demo",
        "contract": {"major": 1, "minor": 0},
        "surfaces": ["demo.cli"],
        "sources": [
            {"id": "demo.config", "template": "$DEMO_HOME/config.toml", "format": "toml",
             "consumers": ["demo.cli"], "scope": "user"},
            {"id": "demo.extra", "template": "$DEMO_HOME/sub dir/\u{e9}xtra.json", "format": "json",
             "consumers": ["demo.cli"], "scope": "user"},
            {"id": "demo.skills", "template": "$DEMO_HOME/skills", "format": "markdown",
             "consumers": ["demo.cli"], "scope": "user", "shape": "skill_root"}
        ],
        "rows": []
    });
    AdapterEntry {
        descriptor: serde_json::from_value(descriptor).unwrap(),
        tokens: vec![TokenDef {
            token: "DEMO_HOME",
            env_var: "DEMO_HOME",
            default_under: "HOME",
            default_dir: ".demo",
        }],
        reader: None,
        planner: None,
        applier: None,
    }
}

fn discover(sb: &Sandbox) -> FileDiscover {
    let fns: [RegisterFn; 1] = [demo];
    let registry = Arc::new(Registry::new(&fns).expect("the demo adapter validates"));
    let home = win(&sb.p("home"));
    let demo_home = win(&sb.p("home/.demo"));
    let env = EnvSnapshot::new(
        home.to_str(),
        home.to_str(),
        &[("DEMO_HOME", demo_home.to_str().unwrap())],
    );
    FileDiscover::new(registry, env)
}

fn id() -> AdapterId {
    AdapterId("demo".into())
}

#[test]
fn a_present_file_is_read_and_fingerprinted_and_a_missing_one_is_reported_absent() {
    let sb = Sandbox::new("d-basic");
    put(&sb.p("home/.demo/config.toml"), b"[mcp]\n");
    let d = discover(&sb).discover(&id()).unwrap();
    // two plain-file sources, no observation for the folder-shaped one
    assert_eq!(d.files.len(), 2);
    assert_eq!(d.obs.sources.len(), 2);
    let cfg = d.obs.get(&SourceId("demo.config".into())).unwrap();
    assert_eq!(cfg.state, ReadState::Present);
    assert_eq!(cfg.bytes, b"[mcp]\n");
    assert!(!cfg.linked);
    let f = d.file(&SourceId("demo.config".into())).unwrap();
    assert_eq!(f.display, "$DEMO_HOME/config.toml");
    assert_eq!(f.scope, ScopeKind::User);
    assert!(!f.linked);
    assert_eq!(f.surfaces.len(), 1);
    assert_eq!(f.path, target(&sb.p("home/.demo/config.toml")));
    let extra = d.obs.get(&SourceId("demo.extra".into())).unwrap();
    assert_eq!(extra.state, ReadState::NotFound);
    // the path of a missing file is still named: the plan decides what to do with it
    assert!(d.file(&SourceId("demo.extra".into())).is_some());
}

#[test]
fn the_fingerprint_of_the_observation_equals_the_write_ports_fingerprint() {
    let sb = Sandbox::new("d-fp");
    put(&sb.p("home/.demo/config.toml"), b"v = 1");
    let d = discover(&sb).discover(&id()).unwrap();
    let f = d.file(&SourceId("demo.config".into())).unwrap();
    let w = FileWrite::new(sb.p("locks"));
    let fp = w.fingerprint(&f.path).unwrap();
    assert_eq!(fp, FileFp::of(b"v = 1"));
    let o = d.obs.get(&f.source).unwrap();
    assert_eq!(FileFp::of(&o.bytes), fp);
}

#[test]
fn an_outside_edit_between_discovery_and_the_write_aborts_the_write() {
    let sb = Sandbox::new("d-race");
    let p = sb.p("home/.demo/config.toml");
    put(&p, b"v = 1");
    let port = discover(&sb);
    let d = port.discover(&id()).unwrap();
    let f = d.file(&SourceId("demo.config".into())).unwrap().clone();
    let planned = FileFp::of(&d.obs.get(&f.source).unwrap().bytes);
    put(&p, b"v = 2 # edited by the user");
    let w = FileWrite::new(sb.p("locks"));
    let e = w
        .write(
            &WriteRequest {
                target: &f.path,
                expected: &planned,
                bytes: b"v = 3",
            },
            &mut |_| {},
        )
        .unwrap_err();
    assert_eq!(e, ams_core::txports::WriteError::Changed);
    assert_eq!(get(&p), b"v = 2 # edited by the user");
    // a second discovery sees the edit
    let again = port.discover(&id()).unwrap();
    assert_eq!(
        again.obs.get(&f.source).unwrap().bytes,
        b"v = 2 # edited by the user"
    );
}

#[test]
fn a_linked_file_is_read_for_display_and_marked_linked() {
    let sb = Sandbox::new("d-link");
    put(&sb.p("elsewhere/config.toml"), b"shared");
    std::fs::create_dir_all(sb.p("home")).unwrap();
    create_junction(&win(&sb.p("home/.demo")), &win(&sb.p("elsewhere"))).unwrap();
    let d = discover(&sb).discover(&id()).unwrap();
    let f = d.file(&SourceId("demo.config".into())).unwrap();
    assert!(f.linked);
    let o = d.obs.get(&f.source).unwrap();
    assert!(o.linked);
    assert_eq!(
        (o.state, o.bytes.as_slice()),
        (ReadState::Present, &b"shared"[..])
    );
    // and the write port refuses it
    let w = FileWrite::new(sb.p("locks"));
    let e = w
        .write(
            &WriteRequest {
                target: &f.path,
                expected: &FileFp::of(b"shared"),
                bytes: b"x",
            },
            &mut |_| {},
        )
        .unwrap_err();
    assert_eq!(e, ams_core::txports::WriteError::Linked);
    std::fs::remove_dir(sb.p("home/.demo")).unwrap();
}

#[test]
fn an_oversized_file_and_a_folder_in_place_of_a_file_are_states_not_failures() {
    let sb = Sandbox::new("d-limits");
    put(&sb.p("home/.demo/config.toml"), &[b'x'; 100]);
    std::fs::create_dir_all(sb.p("home/.demo/sub dir/\u{e9}xtra.json")).unwrap();
    let d = discover(&sb).with_max_bytes(50).discover(&id()).unwrap();
    assert_eq!(
        d.obs.get(&SourceId("demo.config".into())).unwrap().state,
        ReadState::TooLarge
    );
    assert_eq!(
        d.obs.get(&SourceId("demo.extra".into())).unwrap().state,
        ReadState::Unreadable
    );
}

#[test]
fn an_unknown_adapter_is_not_found_and_an_unresolvable_source_is_absent() {
    let sb = Sandbox::new("d-unknown");
    assert_eq!(
        discover(&sb)
            .discover(&AdapterId("nope".into()))
            .unwrap_err(),
        PortFailure::NotFound
    );
    // no DEMO_HOME and no HOME: no safe default, so the source is not there
    let fns: [RegisterFn; 1] = [demo];
    let registry = Arc::new(Registry::new(&fns).unwrap());
    let d = FileDiscover::new(registry, EnvSnapshot::new(None, None, &[]))
        .discover(&id())
        .unwrap();
    assert!(d.files.is_empty());
    assert!(d.obs.sources.iter().all(|o| o.state == ReadState::NotFound));
    let _ = TargetPath(String::new());
}
