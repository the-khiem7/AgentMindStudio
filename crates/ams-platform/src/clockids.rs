//! Real time and identifiers for the engine (`ClockIds`): wall-clock seconds, identifiers drawn from
//! UUID version 7 and confirm tokens drawn from the operating system (SPK-4 H10).

use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use ams_core::txports::ClockIds;
use uuid::{ContextV7, Timestamp, Uuid};

/// The system clock and identifier source.
///
/// `next_id` takes the upper 64 bits of a version 7 UUID (48-bit millisecond timestamp, version
/// nibble, 12-bit counter) and forces the result above the previous one, so identifiers are unique
/// and increase for the life of the process. `mint_token` is 128 random bits from the operating
/// system.
pub struct SystemClockIds {
    state: Mutex<IdState>,
}

struct IdState {
    ctx: ContextV7,
    last: u64,
}

impl std::fmt::Debug for SystemClockIds {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("SystemClockIds")
    }
}

impl Default for SystemClockIds {
    fn default() -> Self {
        Self::new()
    }
}

impl SystemClockIds {
    pub fn new() -> Self {
        Self {
            state: Mutex::new(IdState {
                ctx: ContextV7::new(),
                last: 0,
            }),
        }
    }
}

impl ClockIds for SystemClockIds {
    fn now(&self) -> i64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
    }

    fn next_id(&self) -> u64 {
        let mut g = match self.state.lock() {
            Ok(g) => g,
            Err(p) => p.into_inner(),
        };
        let u = Uuid::new_v7(Timestamp::now(&g.ctx));
        let hi = (u.as_u128() >> 64) as u64;
        let id = hi.max(g.last.saturating_add(1));
        g.last = id;
        id
    }

    fn mint_token(&self) -> u128 {
        Uuid::new_v4().as_u128()
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn identifiers_are_unique_and_increasing() {
        let c = SystemClockIds::new();
        let mut prev = 0;
        for _ in 0..100_000 {
            let id = c.next_id();
            assert!(id > prev);
            prev = id;
        }
    }

    #[test]
    fn tokens_differ_and_the_clock_is_recent() {
        let c = SystemClockIds::new();
        assert_ne!(c.mint_token(), c.mint_token());
        assert!(c.now() > 1_700_000_000);
    }
}
