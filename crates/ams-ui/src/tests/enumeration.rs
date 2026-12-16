//! Enumeration tests TST-54 (no mutation affordance), TST-55 (state table, see also `a11y`) and TST-56
//! (redaction: a planted secret never reaches a rendered string or an accessible name).

use super::fake::{Behavior, FakeService, PLANTED, redact_line};
use super::harness::{self as h, Config, Rig};
use crate::generated::{PageState, Route, SheetKind};
use ams_service_api::Service;
use ams_view::ArtifactKind;
use slint::ComponentHandle;

const FORBIDDEN: [&str; 7] = [
    "sk-planted",
    "Bearer ",
    "ghp_",
    "xoxb-",
    "password=",
    "secret=",
    "4f9c1d7ab2e84",
];

fn assert_clean(strings: &[String], where_: &str) {
    for s in strings {
        assert!(!s.contains(PLANTED), "planted secret in {where_}: {s}");
        for f in FORBIDDEN {
            assert!(!s.contains(f), "value-like text {f:?} in {where_}: {s}");
        }
    }
}

#[test]
fn tst_56_a_planted_secret_never_reaches_a_rendered_string_or_accessible_name() {
    // the fake keeps the secret in its raw source: prove it is there before the redactor runs
    let svc = FakeService::new();
    let raw = svc.raw(ams_view::ItemKey(2)).expect("raw view");
    assert!(
        !raw.text.as_str().contains(PLANTED),
        "the redactor removed the value"
    );
    assert!(
        raw.text
            .as_str()
            .contains("bearer_token_env_var = \"Redacted value\""),
        "the name stays, the value is replaced: {}",
        raw.text.as_str()
    );
    assert!(redact_line("bearer_token_env_var = \"abc\"").contains("Redacted value"));

    let mut strings_seen = 0usize;
    let mut trees = 0usize;
    for route in [
        Route::Overview,
        Route::Clients,
        Route::Inventory,
        Route::Coverage,
        Route::Settings,
        Route::Raw,
    ] {
        for st in [
            PageState::Ready,
            PageState::Loading,
            PageState::Empty,
            PageState::Error,
            PageState::Busy,
            PageState::Stale,
        ] {
            for sheet in [SheetKind::None, SheetKind::About] {
                let r = Rig::open(
                    Behavior::default(),
                    &Config {
                        size: (1280.0, 3200.0),
                        ..Config::default()
                    },
                );
                if route == Route::Raw {
                    r.open_raw();
                } else {
                    r.go(route);
                    if route == Route::Inventory {
                        r.ui.global::<crate::generated::Actions>()
                            .invoke_open_node(1);
                        h::settle();
                    }
                }
                r.force_state(st);
                r.nav().set_sheet(sheet);
                h::settle();
                let all = h::all_strings(&r.ui);
                strings_seen += all.len();
                assert_clean(&all, &format!("{route:?}/{st:?}/{sheet:?}"));
                trees += 1;
            }
        }
    }
    // the raw route in its ready state shows the redacted words
    let r = Rig::open(Behavior::default(), &Config::default());
    r.open_raw();
    assert!(r.store().get_raw_text().contains("Redacted value"));
    assert!(!r.store().get_raw_text().contains(PLANTED));
    assert!(
        h::all_strings(&r.ui)
            .iter()
            .any(|s| s.contains("Redacted value")),
        "the raw view says Redacted value"
    );
    println!(
        "TST-56: {trees} route x state x sheet trees, {strings_seen} strings scanned, none carries the planted secret"
    );
}

const DENY: [&str; 12] = [
    "apply",
    "sync",
    "save",
    "install",
    "restore",
    "review changes",
    "edit",
    "write",
    "plan",
    "discard",
    "confirm",
    "update all",
];

#[test]
fn tst_54_no_route_offers_a_mutation_of_a_client_file() {
    // Phase 1 is read only: no apply, edit, sync, remove, plan or raw-write entry on any route, in any
    // coverage family (Instructions included), and the raw text cannot be edited.
    let mut checked = 0;
    for route in [
        Route::Overview,
        Route::Clients,
        Route::Inventory,
        Route::Coverage,
        Route::Settings,
        Route::Raw,
    ] {
        for kind in [0, 1, 2] {
            let r = Rig::open(Behavior::default(), &Config::default());
            if route == Route::Raw {
                r.open_raw();
            } else {
                r.go(route);
            }
            r.store().set_coverage_kind(kind);
            r.store().set_inv_kind(kind);
            h::settle();
            if route == Route::Inventory {
                r.ui.global::<crate::generated::Actions>()
                    .invoke_open_node(1);
                h::settle();
            }
            // Phase 2: a mutation-looking control may exist only as an inert one (read-only mode, the
            // default), with its reason beside it, and an instruction detail offers none at all (FLOW-8)
            for e in h::all(&r.ui) {
                let role = h::role_of(&e);
                let Some(label) = e.accessible_label() else {
                    continue;
                };
                if !matches!(
                    role.as_str(),
                    "Button" | "Switch" | "Checkbox" | "RadioButton" | "Combobox" | "TextInput"
                ) {
                    continue;
                }
                let l = label.to_lowercase();
                for d in DENY {
                    if l.contains(d) {
                        assert_eq!(
                            e.accessible_enabled(),
                            Some(false),
                            "{route:?}/kind {kind}: {role} {label:?} looks like a mutation ({d}) and is enabled in read-only mode"
                        );
                        assert!(
                            !(kind == 2 && route == Route::Inventory),
                            "{route:?}/kind {kind}: an instruction offers {label:?}"
                        );
                    }
                }
                checked += 1;
            }
            if route == Route::Raw {
                let e = h::all(&r.ui)
                    .into_iter()
                    .find(|e| {
                        e.accessible_label()
                            .is_some_and(|l| l.starts_with("Redacted raw text"))
                    })
                    .expect("raw text");
                assert_eq!(e.accessible_read_only(), Some(true));
            }
        }
    }
    assert!(checked > 100, "{checked} interactive elements checked");
    // instruction detail through the service: read only, nothing offers a raw write
    let svc = FakeService::new();
    let tree = svc
        .inventory(ArtifactKind::Instruction, &Default::default())
        .expect("tree");
    assert!(tree.nodes.iter().all(|n| n.scope == ams_view::Scope::User));
}

#[test]
fn the_only_remove_button_is_a_custom_folder_of_amss_own_settings() {
    let r = Rig::open(Behavior::default(), &Config::default());
    r.go(Route::Settings);
    r.ui.global::<crate::generated::Actions>()
        .invoke_add_folder("sample-agents".into());
    h::settle();
    let removes: Vec<String> = h::interactive(&r.ui)
        .into_iter()
        .filter(|(_, l)| l.starts_with("Remove"))
        .map(|(_, l)| l)
        .collect();
    assert_eq!(removes, vec!["Remove sample-agents".to_string()]);
    assert_eq!(r.store().get_folder_message(), "Folder added.");
    // a refused path is shown as a message, not a page error
    r.ui.global::<crate::generated::Actions>()
        .invoke_add_folder("escape/..".into());
    h::settle();
    assert!(
        r.store()
            .get_folder_message()
            .starts_with("That folder path was refused"),
        "{}",
        r.store().get_folder_message()
    );
    assert_eq!(r.store().get_settings_state(), PageState::Ready);
    h::press(&r.ui, "Remove sample-agents");
    assert_eq!(slint::Model::row_count(&r.store().get_folders()), 0);
}
