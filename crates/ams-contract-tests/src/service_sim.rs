//! A minimal service-side state machine for the boundary proofs (P5-16): it mints the confirm token
//! when a plan is shown and refuses `ConfirmApply` without the matching, unused token.
use ams_service_api::{Command, Event};
use ams_view::{ConfirmToken, InventoryView, PlanId, PlanView, SafeText, UserFacingError};
use std::sync::Arc;

pub const CODE_BAD_CONFIRMATION: &str = "AMS-SVC-002";
pub const CODE_READ_ONLY: &str = "AMS-SVC-003";

fn text(s: &str) -> SafeText {
    SafeText::__from_redactor(s.to_owned())
}

fn failed(code: &'static str, what: &str, next: &str) -> UserFacingError {
    UserFacingError {
        code,
        what_failed: text(what),
        what_was_protected: text("Nothing was written."),
        cause: None,
        next_action: text(next),
    }
}

#[derive(Debug)]
pub struct FakeService {
    pub read_only: bool,
    /// Number of times the simulated pipeline wrote a file. Rejections must leave it unchanged.
    pub writes: u32,
    generation: u64,
    next_plan: u64,
    seed: u128,
    live: Option<(PlanId, ConfirmToken)>,
}

impl FakeService {
    pub fn new(read_only: bool) -> Self {
        Self {
            read_only,
            writes: 0,
            generation: 0,
            next_plan: 1,
            seed: 0x9E37_79B9_7F4A_7C15_F39C_C060_5CED_C834,
            live: None,
        }
    }

    fn mint(&mut self) -> ConfirmToken {
        // xorshift: unpredictable enough for a simulation, and never 0
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 7;
        self.seed ^= self.seed << 17;
        ConfirmToken(self.seed | 1)
    }

    pub fn handle(&mut self, c: Command) -> Event {
        match c {
            Command::ScanAll { .. } => {
                self.generation += 1;
                Event::Inventory(InventoryView {
                    generation: self.generation,
                    rows: Arc::from(Vec::new()),
                })
            }
            Command::BuildPlan { op, .. } => {
                if self.read_only {
                    return Event::Failed {
                        op,
                        error: failed(
                            CODE_READ_ONLY,
                            "The app is in read-only mode.",
                            "Switch to edit mode.",
                        ),
                    };
                }
                let plan = PlanId(self.next_plan);
                self.next_plan += 1;
                let token = self.mint();
                self.live = Some((plan, token));
                Event::PlanReady(PlanView {
                    plan,
                    paths: Vec::new(),
                    diff_lines: Vec::new(),
                    snapshot_note: text("A snapshot is taken first."),
                    rollback_note: text("The change can be undone."),
                    warnings: Vec::new(),
                    confirm_token: token,
                })
            }
            Command::ConfirmApply { op, plan, token } => {
                if self.read_only {
                    return Event::Failed {
                        op,
                        error: failed(
                            CODE_READ_ONLY,
                            "The app is in read-only mode.",
                            "Switch to edit mode.",
                        ),
                    };
                }
                match self.live {
                    Some((p, t)) if p == plan && t == token => {
                        self.live = None; // a token is single use
                        self.writes += 1;
                        Event::Applied { op }
                    }
                    _ => Event::Failed {
                        op,
                        error: failed(
                            CODE_BAD_CONFIRMATION,
                            "The confirmation is missing or out of date.",
                            "Review the plan again and confirm.",
                        ),
                    },
                }
            }
            Command::Cancel { op } | Command::SubmitRawEdit { op, .. } => Event::Failed {
                op,
                error: failed(
                    CODE_BAD_CONFIRMATION,
                    "Not handled by the simulation.",
                    "None.",
                ),
            },
            Command::OpenDetail { .. } | Command::Shutdown => Event::Progress {
                op: ams_view::OpId(0),
                done: 0,
                total: 0,
            },
        }
    }
}
