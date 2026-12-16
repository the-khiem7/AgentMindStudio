//! SPK-5 proofs P5-9 to P5-13 and P5-16: sentinel secret, parser errors, code uniqueness,
//! catalogue completeness, and the confirm token.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod common;

use ams_adapter_api::error::{AdapterError, BoundedName, ErrorCode, ParseDiag, SafeWarning};
use ams_adapter_api::model::*;
use ams_contract_tests::catalogue::present;
use ams_contract_tests::service_sim::{CODE_BAD_CONFIRMATION, CODE_READ_ONLY, FakeService};
use ams_service_api::{Command, Event, PlanIntent};
use ams_view::{ConfirmToken, ItemKey, OpId, PlanId};
use common::*;
use std::collections::BTreeSet;

const SENTINEL: &str = "AMS_SENTINEL_SECRET_7f3a";

const ALL_CODES: [ErrorCode; 16] = [
    ErrorCode::ContractMismatch,
    ErrorCode::VersionUnverified,
    ErrorCode::SourceNotFound,
    ErrorCode::SourceUnreadable,
    ErrorCode::SourceMalformed,
    ErrorCode::SchemaUnsupported,
    ErrorCode::ArtifactUnsupported,
    ErrorCode::WriteUnsupported,
    ErrorCode::WriteBlocked,
    ErrorCode::LossyWriteBlocked,
    ErrorCode::PreservationUnproven,
    ErrorCode::ValidationFailed,
    ErrorCode::ExternalChange,
    ErrorCode::SecretRedactionFailed,
    ErrorCode::InternalAdapterFailure,
    ErrorCode::SourceAmbiguous,
];

/// Exhaustive on purpose: adding an `ErrorCode` variant breaks this function until `ALL_CODES` is updated.
fn ordinal(c: ErrorCode) -> usize {
    match c {
        ErrorCode::ContractMismatch => 0,
        ErrorCode::VersionUnverified => 1,
        ErrorCode::SourceNotFound => 2,
        ErrorCode::SourceUnreadable => 3,
        ErrorCode::SourceMalformed => 4,
        ErrorCode::SchemaUnsupported => 5,
        ErrorCode::ArtifactUnsupported => 6,
        ErrorCode::WriteUnsupported => 7,
        ErrorCode::WriteBlocked => 8,
        ErrorCode::LossyWriteBlocked => 9,
        ErrorCode::PreservationUnproven => 10,
        ErrorCode::ValidationFailed => 11,
        ErrorCode::ExternalChange => 12,
        ErrorCode::SecretRedactionFailed => 13,
        ErrorCode::InternalAdapterFailure => 14,
        ErrorCode::SourceAmbiguous => 15,
    }
}

// ---- P5-12 -------------------------------------------------------------------------------------

#[test]
fn p5_12_codes_are_unique_stable_and_in_inv13_order() {
    let mut seen = BTreeSet::new();
    for (i, c) in ALL_CODES.iter().enumerate() {
        assert_eq!(ordinal(*c), i, "list order must equal enum order");
        assert_eq!(
            c.as_str(),
            format!("AMS-ADP-{:03}", i + 1),
            "append-only numbering"
        );
        assert!(seen.insert(c.as_str()), "duplicate {}", c.as_str());
    }
    assert_eq!(seen.len(), 16);
}

// ---- P5-13 -------------------------------------------------------------------------------------

#[test]
fn p5_13_every_code_has_four_nonempty_texts_and_no_sentinel() {
    for c in ALL_CODES {
        let e = present(c);
        assert_eq!(e.code, c.as_str());
        for t in [
            e.what_failed.as_str(),
            e.what_was_protected.as_str(),
            e.next_action.as_str(),
            e.cause.as_ref().unwrap().as_str(),
        ] {
            assert!(!t.trim().is_empty(), "{}", c.as_str());
            assert!(!t.contains(SENTINEL));
        }
    }
    // INV-15 example: external change maps to the documented sentence pattern
    let e = present(ErrorCode::ExternalChange);
    assert!(
        e.what_failed
            .as_str()
            .contains("changed after the plan was created")
    );
    assert!(
        e.what_was_protected
            .as_str()
            .contains("Nothing was written")
    );
    assert!(e.next_action.as_str().contains("Rescan"));
}

// ---- P5-9 --------------------------------------------------------------------------------------

/// Every variant of `AdapterError`, built from the only field types the model allows. Fields that
/// hold names are fed with the sentinel to measure what the type does with hostile input.
fn every_variant(name_input: &str) -> Vec<AdapterError> {
    vec![
        AdapterError::ContractMismatch {
            adapter_major: 1,
            adapter_minor: 2,
            host_major: 3,
            host_minor: 4,
        },
        AdapterError::SourceMalformed {
            diag: ParseDiag {
                line: 3,
                column: 7,
                kind: "toml syntax",
            },
        },
        AdapterError::WriteUnsupported {
            row: BoundedName::new(name_input),
        },
        AdapterError::LossyWriteBlocked {
            field: BoundedName::new(name_input),
        },
        AdapterError::PreservationUnproven {
            row: BoundedName::new(name_input),
        },
        AdapterError::ValidationFailed {
            rule: "toml reparse",
        },
        AdapterError::ExternalChange {
            source_id: BoundedName::new(name_input),
        },
        AdapterError::Internal {
            site: "codex.apply.source",
        },
    ]
}

#[test]
fn p5_9_variants_without_name_fields_never_carry_input() {
    // the four variants with no BoundedName have only integers and `&'static str`
    for e in every_variant(SENTINEL).iter().filter(|e| {
        matches!(
            e,
            AdapterError::ContractMismatch { .. }
                | AdapterError::SourceMalformed { .. }
                | AdapterError::ValidationFailed { .. }
                | AdapterError::Internal { .. }
        )
    }) {
        for s in [e.to_string(), format!("{e:?}")] {
            assert!(!s.contains(SENTINEL));
        }
    }
}

#[test]
fn p5_9_bounded_name_is_bounded_but_not_secret_safe() {
    // FINDING: BoundedName limits length and charset, so an identifier-shaped secret passes through.
    // The design rule is therefore "names only": adapters feed it config KEYS, never values.
    let n = BoundedName::new(SENTINEL);
    assert_eq!(n.as_str(), SENTINEL);
    let e = AdapterError::LossyWriteBlocked { field: n };
    assert!(e.to_string().contains(SENTINEL));
    // charset and length are enforced
    assert_eq!(BoundedName::new("a b\nc").as_str(), "a?b?c");
    assert_eq!(BoundedName::new(&"x".repeat(200)).as_str().len(), 64);
}

fn serialize_everything(out: &ReadOutput) -> String {
    // serde_json::to_string on warnings (serializable); Debug on the whole output
    let w = serde_json::to_string(&out.warnings).unwrap();
    format!("{w}\n{out:?}")
}

#[test]
fn p5_9_sentinel_in_values_never_reaches_warnings_or_errors() {
    let toml =
        format!("[mcp_servers.a]\ncommand = \"x\"\n[mcp_servers.a.env]\nTOKEN = \"{SENTINEL}\"\n");
    let jsonc = format!(
        "{{\"mcp\":{{\"a\":{{\"type\":\"remote\",\"url\":\"https://x.invalid\",\"headers\":{{\"Authorization\":\"Bearer {SENTINEL}\"}},\"environment\":{{\"K\":\"{SENTINEL}\"}}}}}}}}"
    );
    let c = ams_adapter_codex::register()
        .reader
        .unwrap()
        .read(&obs("codex.config", toml.as_bytes()))
        .unwrap();
    let k = ams_adapter_kilo::register()
        .reader
        .unwrap()
        .read(&obs("kilo.config", jsonc.as_bytes()))
        .unwrap();
    assert_eq!(c.mcp[0].credential_refs.len(), 1);
    assert_eq!(k.mcp[0].credential_refs.len(), 2);
    for out in [&c, &k] {
        assert!(!serialize_everything(out).contains(SENTINEL));
        assert!(!out.mcp[0].credential_refs.is_empty(), "names only");
    }
}

// ---- P5-10 -------------------------------------------------------------------------------------

#[test]
fn p5_10_parser_errors_reduce_to_position_and_kind() {
    let toml = format!("token = \"{SENTINEL}\" !\n");
    let jsonc = format!("{{\n  \"a\": \"{SENTINEL}\" ?\n}}");
    // control: the raw parser errors DO carry the sentinel when formatted
    let raw_toml = toml.parse::<toml_edit::DocumentMut>().unwrap_err();
    assert!(
        raw_toml.to_string().contains(SENTINEL),
        "toml_edit Display prints the source excerpt"
    );
    let raw_jsonc =
        jsonc_parser::cst::CstRootNode::parse(&jsonc, &jsonc_parser::ParseOptions::default())
            .unwrap_err();
    println!(
        "raw jsonc error text: {}",
        raw_jsonc.to_string().replace(SENTINEL, "<SENTINEL>")
    );

    let c = ams_adapter_codex::register()
        .reader
        .unwrap()
        .read(&obs("codex.config", toml.as_bytes()))
        .unwrap();
    let k = ams_adapter_kilo::register()
        .reader
        .unwrap()
        .read(&obs("kilo.config", jsonc.as_bytes()))
        .unwrap();
    for (name, out, kind) in [("codex", &c, "toml syntax"), ("kilo", &k, "jsonc syntax")] {
        assert_eq!(out.warnings.len(), 1, "{name}");
        let w: &SafeWarning = &out.warnings[0];
        assert_eq!(w.code, ErrorCode::SourceMalformed);
        let d = w.diag.unwrap();
        assert_eq!(d.kind, kind);
        assert!(
            d.line >= 1 && d.column >= 1,
            "1-based position, got {}:{}",
            d.line,
            d.column
        );
        assert!(!serialize_everything(out).contains(SENTINEL), "{name}");
        println!(
            "{name}: warning {}",
            serde_json::to_string(&out.warnings).unwrap()
        );
    }
    // positions point at the stray token
    assert_eq!(
        (
            c.warnings[0].diag.unwrap().line,
            c.warnings[0].diag.unwrap().column
        ),
        (
            1,
            1 + format!("token = \"{SENTINEL}\" ").chars().count() as u32
        )
    );
    assert_eq!(k.warnings[0].diag.unwrap().line, 2);
}

// ---- P5-11 -------------------------------------------------------------------------------------

#[test]
fn p5_11_typed_deserialize_errors_can_quote_the_value() {
    let e = serde_json::from_str::<u32>(&format!("\"{SENTINEL}\"")).unwrap_err();
    let text = e.to_string();
    println!(
        "serde_json error text: {}",
        text.replace(SENTINEL, "<SENTINEL>")
    );
    assert!(
        text.contains(SENTINEL),
        "typed Deserialize leaks the value: typed Deserialize on client files is banned"
    );
    // toml_edit typed path
    #[derive(Debug, serde::Deserialize)]
    #[allow(dead_code)]
    struct T {
        n: u32,
    }
    let e = toml_edit::de::from_str::<T>(&format!("n = \"{SENTINEL}\"\n")).unwrap_err();
    println!(
        "toml_edit de error text: {}",
        e.to_string().replace(SENTINEL, "<SENTINEL>")
    );
    println!(
        "toml_edit typed error contains the value: {}",
        e.to_string().contains(SENTINEL)
    );
}

// ---- P5-16 -------------------------------------------------------------------------------------

fn plan_cmd() -> Command {
    Command::BuildPlan {
        op: OpId(1),
        intent: PlanIntent::Disable { item: ItemKey(1) },
    }
}

#[test]
fn p5_16_confirm_token_rules() {
    let mut s = FakeService::new(false);
    // missing token: nothing was planned, a made-up token is rejected
    let ev = s.handle(Command::ConfirmApply {
        op: OpId(2),
        plan: PlanId(1),
        token: ConfirmToken(0),
    });
    assert!(matches!(&ev, Event::Failed { error, .. } if error.code == CODE_BAD_CONFIRMATION));
    assert_eq!(s.writes, 0);

    // plan 1, then plan 2 supersedes it: the stale token from plan 1 is rejected
    let Event::PlanReady(p1) = s.handle(plan_cmd()) else {
        panic!("plan")
    };
    let Event::PlanReady(p2) = s.handle(plan_cmd()) else {
        panic!("plan")
    };
    assert_ne!(p1.confirm_token, p2.confirm_token);
    let ev = s.handle(Command::ConfirmApply {
        op: OpId(3),
        plan: p1.plan,
        token: p1.confirm_token,
    });
    assert!(
        matches!(&ev, Event::Failed { error, .. } if error.code == CODE_BAD_CONFIRMATION),
        "stale token"
    );
    assert_eq!(s.writes, 0);
    // right plan id, wrong token
    let ev = s.handle(Command::ConfirmApply {
        op: OpId(3),
        plan: p2.plan,
        token: p1.confirm_token,
    });
    assert!(matches!(&ev, Event::Failed { .. }));
    assert_eq!(s.writes, 0);
    // the matching token applies exactly once
    let ev = s.handle(Command::ConfirmApply {
        op: OpId(4),
        plan: p2.plan,
        token: p2.confirm_token,
    });
    assert!(matches!(ev, Event::Applied { .. }));
    assert_eq!(s.writes, 1);
    let ev = s.handle(Command::ConfirmApply {
        op: OpId(5),
        plan: p2.plan,
        token: p2.confirm_token,
    });
    assert!(matches!(&ev, Event::Failed { .. }), "replay");
    assert_eq!(s.writes, 1);
}

#[test]
fn p5_16_read_only_mode_rejects_every_mutation_in_one_place() {
    let mut s = FakeService::new(true);
    let ev = s.handle(plan_cmd());
    assert!(matches!(&ev, Event::Failed { error, .. } if error.code == CODE_READ_ONLY));
    let ev = s.handle(Command::ConfirmApply {
        op: OpId(2),
        plan: PlanId(1),
        token: ConfirmToken(1),
    });
    assert!(matches!(&ev, Event::Failed { error, .. } if error.code == CODE_READ_ONLY));
    assert_eq!(s.writes, 0);
    assert!(
        matches!(
            s.handle(Command::ScanAll { op: OpId(9) }),
            Event::Inventory(_)
        ),
        "reads still work"
    );
}

// ---- AMS-Q7 section 4.5 item 5: the Command enum carries no path, command line or secret ----------

/// Exhaustive on purpose: a new `Command` variant fails to compile until it is classified here.
/// Every payload type is an opaque id, a plan intent of opaque ids, a token, or user-typed raw text.
fn classify(c: &Command) -> &'static str {
    match c {
        Command::ScanAll { .. }
        | Command::Cancel { .. }
        | Command::OpenDetail { .. }
        | Command::Shutdown => "ids only",
        Command::BuildPlan { .. } => "ids only",
        Command::ConfirmApply { .. } => "ids and confirm token",
        Command::SubmitRawEdit { .. } => "user-typed text, validated by the service",
    }
}

#[test]
fn command_variants_are_classified() {
    assert_eq!(classify(&plan_cmd()), "ids only");
    assert_eq!(classify(&Command::Shutdown), "ids only");
}
