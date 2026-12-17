//! The rules of the Phase 3 view models that decide what a screen may offer (INV-7, INV-8).

use ams_view::{
    ArtifactKind, CellActionView, ClientCapabilityView, ClientId, CoverageActionRow,
    CoverageActionsView, CoverageState, ItemKey, RowOp, RowWrite, SafeText,
};

fn cell(state: CoverageState, binding: Option<u64>, enabled: Option<bool>) -> CellActionView {
    CellActionView {
        state,
        binding: binding.map(ItemKey),
        enabled,
        read_only: None,
    }
}

fn view(caps: [ClientCapabilityView; ClientId::COUNT], kind: ArtifactKind) -> CoverageActionsView {
    let missing = || cell(CoverageState::Missing, None, None);
    CoverageActionsView {
        generation: 1,
        kind,
        capabilities: caps,
        rows: vec![CoverageActionRow {
            key: ItemKey(1),
            label: SafeText::from_catalogue("one"),
            cells: [
                missing(),
                cell(CoverageState::Present, Some(2), Some(true)),
                cell(CoverageState::Present, Some(3), Some(false)),
                cell(CoverageState::Present, Some(4), None),
                cell(CoverageState::Present, None, Some(true)),
                missing(),
                missing(),
                missing(),
            ],
        }],
    }
}

fn all_ops() -> Vec<RowOp> {
    vec![RowOp::Add, RowOp::Enable, RowOp::Disable, RowOp::Remove]
}

fn open_caps() -> [ClientCapabilityView; ClientId::COUNT] {
    ClientId::ALL.map(|c| ClientCapabilityView::writable(c, all_ops()))
}

#[test]
fn a_verified_row_offers_what_the_cell_and_the_row_allow() {
    let v = view(open_caps(), ArtifactKind::Mcp);
    let row = &v.rows[0];
    assert_eq!(v.offered(row, ClientId::CopilotCli), vec![RowOp::Add]);
    assert_eq!(
        v.offered(row, ClientId::CopilotVsCode),
        vec![RowOp::Disable, RowOp::Remove]
    );
    assert_eq!(
        v.offered(row, ClientId::Codex),
        vec![RowOp::Enable, RowOp::Remove]
    );
    // no enabled flag: only Remove
    assert_eq!(v.offered(row, ClientId::Kiro), vec![RowOp::Remove]);
    // a present cell without a binding has nothing to act on
    assert!(v.offered(row, ClientId::Kilo).is_empty());
}

#[test]
fn an_operation_the_row_does_not_implement_is_not_offered() {
    let mut caps = open_caps();
    caps[0] = ClientCapabilityView::writable(ClientId::CopilotCli, vec![RowOp::Remove]);
    let v = view(caps, ArtifactKind::Mcp);
    assert!(v.offered(&v.rows[0], ClientId::CopilotCli).is_empty());
}

#[test]
fn a_row_that_is_not_writable_offers_nothing_whatever_its_operations_say() {
    for write in [RowWrite::ReadOnly, RowWrite::Unverified] {
        let mut caps = open_caps();
        caps[0] = ClientCapabilityView {
            client: ClientId::CopilotCli,
            write,
            ops: all_ops(),
            reason: None,
        };
        let v = view(caps, ArtifactKind::Mcp);
        assert!(!v.capability(ClientId::CopilotCli).allows(RowOp::Add));
        assert!(v.offered(&v.rows[0], ClientId::CopilotCli).is_empty());
    }
}

#[test]
fn instructions_and_skills_are_not_offered_a_write() {
    for kind in [ArtifactKind::Instruction, ArtifactKind::Skill] {
        let v = view(open_caps(), kind);
        for c in ClientId::ALL {
            assert!(v.offered(&v.rows[0], c).is_empty(), "{kind:?} {c:?}");
        }
    }
}

#[test]
fn the_reason_names_the_client_and_says_why() {
    let c = ClientCapabilityView::closed(ClientId::CopilotCli, RowWrite::Unverified);
    assert_eq!(
        c.reason_text().as_str(),
        "Copilot CLI: not verified on this computer"
    );
    let c = ClientCapabilityView::closed(ClientId::Kilo, RowWrite::ReadOnly);
    assert_eq!(
        c.reason_text().as_str(),
        "Kilo: read only, AMS does not change its files"
    );
    for client in ClientId::ALL {
        for write in [RowWrite::ReadOnly, RowWrite::Unverified] {
            let r = ClientCapabilityView::default_reason(client, write);
            assert!(r.starts_with(client.label()), "{r}");
        }
    }
}
