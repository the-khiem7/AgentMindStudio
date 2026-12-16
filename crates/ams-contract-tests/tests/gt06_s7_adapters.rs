#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::print_stdout
)] // test code
//! GT-06 read foundation boundary suite (TST-S7), adapter parts, run against the product adapters.
//! TST-S7 adapter parts: safe errors (no secret value in a warning, an error or a parser message),
//! error code catalogue, state-transition style rejections in the service. Source: SPK-5 P5-9 to P5-13, P5-16.
use std::collections::BTreeSet;

use ams_adapter_api::error::{AdapterError, BoundedName, ErrorCode, SafeWarning};
use ams_adapter_api::model::*;
use ams_adapter_api::tokens::EnvSnapshot;
use ams_contract_tests::catalogue::present;
use ams_contract_tests::service_sim::{CODE_BAD_CONFIRMATION, CODE_READ_ONLY, FakeService};
use ams_service_api::{Command, Event, PlanIntent};
use ams_view::{ConfirmToken, ItemKey, OpId, PlanId};
use sha2::{Digest, Sha256};

const SENTINEL: &str = "AMS_SENTINEL_SECRET_7f3a";

fn obs(id: &str, bytes: &[u8]) -> ObservationSet {
    ObservationSet {
        sources: vec![ObservedSource::present(
            SourceId(id.to_owned()),
            bytes.to_vec(),
            Sha256::digest(bytes).into(),
        )],
        env: EnvSnapshot::new(
            Some(r"C:\Users\test"),
            Some(r"C:\Users\test\AppData\Roaming"),
            &[],
        ),
    }
}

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

fn everything(out: &ReadOutput) -> String {
    format!("{}\n{out:?}", serde_json::to_string(&out.warnings).unwrap())
}

fn plan_cmd() -> Command {
    Command::BuildPlan {
        op: OpId(1),
        intent: PlanIntent::Disable { item: ItemKey(1) },
    }
}

#[test]
fn s7_16_adapter_safe_errors() {
    // (a) sentinel in client file values never reaches a warning or a Debug dump of the output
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
        assert!(
            !everything(out).contains(SENTINEL),
            "value leaked into adapter output"
        );
    }

    // (b) parser errors reduce to position and kind; the raw parser text would carry the value (control)
    let bad_toml = format!("token = \"{SENTINEL}\" !\n");
    let bad_jsonc = format!("{{\n  \"a\": \"{SENTINEL}\" ?\n}}");
    let raw = bad_toml.parse::<toml_edit::DocumentMut>();
    assert!(
        raw.is_err_and(|e| e.to_string().contains(SENTINEL)),
        "control: the raw parser message contains the value"
    );
    let c2 = ams_adapter_codex::register()
        .reader
        .unwrap()
        .read(&obs("codex.config", bad_toml.as_bytes()))
        .unwrap();
    let k2 = ams_adapter_kilo::register()
        .reader
        .unwrap()
        .read(&obs("kilo.config", bad_jsonc.as_bytes()))
        .unwrap();
    for (name, out, kind) in [("codex", &c2, "toml syntax"), ("kilo", &k2, "jsonc syntax")] {
        assert_eq!(out.warnings.len(), 1, "{name}");
        let w: &SafeWarning = &out.warnings[0];
        assert_eq!(w.code, ErrorCode::SourceMalformed);
        let d = w.diag.unwrap();
        assert_eq!(d.kind, kind);
        assert!(d.line >= 1 && d.column >= 1);
        assert!(!everything(out).contains(SENTINEL), "{name}");
    }

    // (c) the error type: variants without name fields carry only integers and static text
    let plain = [
        AdapterError::ContractMismatch {
            adapter_major: 1,
            adapter_minor: 2,
            host_major: 3,
            host_minor: 4,
        },
        AdapterError::ValidationFailed {
            rule: "toml reparse",
        },
        AdapterError::Internal {
            site: "codex.apply.source",
        },
    ];
    for e in &plain {
        assert!(!format!("{e} {e:?}").contains(SENTINEL));
    }
    // BoundedName bounds length and charset only (recorded finding: it must be fed names, never values)
    assert_eq!(BoundedName::new("a b\nc").as_str(), "a?b?c");
    assert_eq!(BoundedName::new(&"x".repeat(200)).as_str().len(), 64);

    // (d) catalogue: 16 unique stable codes, each with four non-empty texts and no sentinel
    let mut seen = BTreeSet::new();
    for (i, c) in ALL_CODES.iter().enumerate() {
        assert_eq!(c.as_str(), format!("AMS-ADP-{:03}", i + 1));
        assert!(seen.insert(c.as_str()));
        let e = present(*c);
        for t in [
            e.what_failed.as_str(),
            e.what_was_protected.as_str(),
            e.next_action.as_str(),
            e.cause.as_ref().unwrap().as_str(),
        ] {
            assert!(!t.trim().is_empty() && !t.contains(SENTINEL));
        }
    }

    // (e) service state rules: a stale or made-up confirm token is refused, read-only refuses every mutation
    let mut s = FakeService::new(false);
    let ev = s.handle(Command::ConfirmApply {
        op: OpId(2),
        plan: PlanId(1),
        token: ConfirmToken(0),
    });
    assert!(matches!(&ev, Event::Failed { error, .. } if error.code == CODE_BAD_CONFIRMATION));
    let Event::PlanReady(p1) = s.handle(plan_cmd()) else {
        panic!("plan")
    };
    let Event::PlanReady(p2) = s.handle(plan_cmd()) else {
        panic!("plan")
    };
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
    assert!(matches!(
        s.handle(Command::ConfirmApply {
            op: OpId(4),
            plan: p2.plan,
            token: p2.confirm_token
        }),
        Event::Applied { .. }
    ));
    assert!(
        matches!(
            s.handle(Command::ConfirmApply {
                op: OpId(5),
                plan: p2.plan,
                token: p2.confirm_token
            }),
            Event::Failed { .. }
        ),
        "replay refused"
    );
    assert_eq!(s.writes, 1);
    let mut ro = FakeService::new(true);
    assert!(
        matches!(&ro.handle(plan_cmd()), Event::Failed { error, .. } if error.code == CODE_READ_ONLY)
    );
    assert_eq!(ro.writes, 0);
    part(
        "S7-16",
        "TST-S7 adapter safe error",
        "sentinel in Codex TOML and Kilo JSONC values; parser errors reduced to line, column, kind; error variants; 16 catalogue codes; confirm token and read-only service rules",
        "0 sentinel bytes in warnings or Debug output; control: raw parser message does contain it; 16 codes AMS-ADP-001..016 unique with 4 texts each; stale token, replay and read-only refused, 1 write only",
    );
}

/// One evidence line in a fixed shape so a run can be searched: `PART <id> | <item> | <what> | <detail>`.
fn part(id: &str, item: &str, what: &str, detail: &str) {
    println!("PART {id} | {item} | {what} | {detail}");
}
