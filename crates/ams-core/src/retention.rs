//! Snapshot retention (AMS-D30): a pure function from the snapshot index to a prune plan.
//!
//! * Age rule: a snapshot goes when it is older than `keep_days` and is not among the last
//!   `keep_last` snapshots of any target it covers.
//! * Cap rule: when the new snapshot would pass the total cap, the oldest snapshots beyond the
//!   last `cap_keep_last` per target go, oldest first, until the new one fits or nothing more may go.
//! * The newest known-good snapshot of every target never goes, under either rule.

use std::collections::{BTreeMap, BTreeSet};

use crate::ops::{SnapshotId, TargetPath};
use crate::txports::{PrunePlan, RetentionPolicy, SnapshotInfo};

const DAY: i64 = 86_400;

/// The ids that are among the newest `n` snapshots of at least one of their targets.
fn newest_per_target(infos: &[&SnapshotInfo], n: u32) -> BTreeSet<SnapshotId> {
    let mut by_target: BTreeMap<&TargetPath, Vec<&SnapshotInfo>> = BTreeMap::new();
    for i in infos {
        for t in &i.targets {
            by_target.entry(t).or_default().push(i);
        }
    }
    let mut keep = BTreeSet::new();
    for list in by_target.values_mut() {
        list.sort_by_key(|i| std::cmp::Reverse((i.created, i.id)));
        keep.extend(list.iter().take(n as usize).map(|i| i.id));
    }
    keep
}

/// The newest known-good snapshot of every target.
fn last_known_good(infos: &[&SnapshotInfo]) -> BTreeSet<SnapshotId> {
    let mut best: BTreeMap<&TargetPath, &SnapshotInfo> = BTreeMap::new();
    for i in infos.iter().filter(|i| i.known_good) {
        for t in &i.targets {
            let newer = best
                .get(t)
                .is_none_or(|b| (i.created, i.id) > (b.created, b.id));
            if newer {
                best.insert(t, i);
            }
        }
    }
    best.values().map(|i| i.id).collect()
}

/// Computes what would be pruned now, given the bytes of the snapshot about to be made.
pub fn plan_prune(
    infos: &[SnapshotInfo],
    now: i64,
    incoming_bytes: u64,
    policy: &RetentionPolicy,
) -> PrunePlan {
    let all: Vec<&SnapshotInfo> = infos.iter().collect();
    let total: u64 = all.iter().map(|i| i.bytes).sum();
    let good = last_known_good(&all);

    // age rule
    let keep_recent = newest_per_target(&all, policy.keep_last);
    let max_age = i64::from(policy.keep_days) * DAY;
    let mut by_age: Vec<&SnapshotInfo> = all
        .iter()
        .copied()
        .filter(|i| {
            now - i.created >= max_age && !keep_recent.contains(&i.id) && !good.contains(&i.id)
        })
        .collect();
    by_age.sort_by_key(|i| (i.created, i.id));
    let age_ids: BTreeSet<SnapshotId> = by_age.iter().map(|i| i.id).collect();
    let age_bytes: u64 = by_age.iter().map(|i| i.bytes).sum();

    // cap rule, over what the age rule leaves
    let would_pass_cap = total.saturating_add(incoming_bytes) > policy.cap_bytes;
    let remaining: Vec<&SnapshotInfo> = all
        .iter()
        .copied()
        .filter(|i| !age_ids.contains(&i.id))
        .collect();
    let mut level = total - age_bytes;
    let mut by_cap: Vec<&SnapshotInfo> = Vec::new();
    if would_pass_cap && level.saturating_add(incoming_bytes) > policy.cap_bytes {
        let keep_cap = newest_per_target(&remaining, policy.cap_keep_last);
        let mut candidates: Vec<&SnapshotInfo> = remaining
            .iter()
            .copied()
            .filter(|i| !keep_cap.contains(&i.id) && !good.contains(&i.id))
            .collect();
        candidates.sort_by_key(|i| (i.created, i.id));
        for c in candidates {
            if level.saturating_add(incoming_bytes) <= policy.cap_bytes {
                break;
            }
            level -= c.bytes;
            by_cap.push(c);
        }
    }
    let cap_bytes: u64 = by_cap.iter().map(|i| i.bytes).sum();
    PrunePlan {
        by_age: by_age.iter().map(|i| i.id).collect(),
        by_cap: by_cap.iter().map(|i| i.id).collect(),
        freed_bytes: age_bytes + cap_bytes,
        total_bytes: total,
        incoming_bytes,
        would_pass_cap,
        still_over_cap: level.saturating_add(incoming_bytes) > policy.cap_bytes,
    }
}

impl PrunePlan {
    /// The part that runs after a successful operation: the age rule only.
    pub fn age_only(&self, infos: &[SnapshotInfo]) -> PrunePlan {
        let freed = infos
            .iter()
            .filter(|i| self.by_age.contains(&i.id))
            .map(|i| i.bytes)
            .sum();
        PrunePlan {
            by_age: self.by_age.clone(),
            by_cap: Vec::new(),
            freed_bytes: freed,
            ..self.clone()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ops::OperationId;

    const GIB: u64 = 1024 * 1024 * 1024;

    fn snap(id: u64, days_old: i64, bytes: u64, target: &str, good: bool) -> SnapshotInfo {
        SnapshotInfo {
            id: SnapshotId(id),
            operation: OperationId(id),
            created: 1_000_000_000 - days_old * DAY,
            targets: vec![TargetPath(target.into())],
            bytes,
            known_good: good,
        }
    }

    const NOW: i64 = 1_000_000_000;

    #[test]
    fn a_young_snapshot_is_never_pruned_by_age() {
        let infos: Vec<_> = (0..40).map(|i| snap(i + 1, 5, 10, "a", false)).collect();
        let p = plan_prune(&infos, NOW, 0, &RetentionPolicy::default());
        assert!(p.by_age.is_empty() && p.by_cap.is_empty());
    }

    #[test]
    fn an_old_snapshot_stays_while_it_is_among_the_last_twenty_of_its_target() {
        let infos: Vec<_> = (0..20)
            .map(|i| snap(i + 1, 100 + i as i64, 10, "a", false))
            .collect();
        let p = plan_prune(&infos, NOW, 0, &RetentionPolicy::default());
        assert!(p.by_age.is_empty());
        let mut more = infos.clone();
        more.push(snap(99, 400, 10, "a", false));
        let p = plan_prune(&more, NOW, 0, &RetentionPolicy::default());
        assert_eq!(p.by_age, vec![SnapshotId(99)]);
        assert_eq!(p.freed_bytes, 10);
    }

    #[test]
    fn the_last_known_good_snapshot_of_a_target_is_never_removed() {
        let mut infos: Vec<_> = (0..25)
            .map(|i| snap(i + 1, 100 + i as i64, 10, "a", false))
            .collect();
        // the oldest is the only known-good one
        infos.push(snap(100, 900, 10, "a", true));
        let p = plan_prune(&infos, NOW, 0, &RetentionPolicy::default());
        assert!(!p.by_age.contains(&SnapshotId(100)));
        assert!(!p.all().any(|i| i == SnapshotId(100)));
    }

    #[test]
    fn under_the_cap_nothing_is_pruned_by_the_cap_rule_and_no_warning_is_due() {
        let infos = vec![snap(1, 1, GIB, "a", true), snap(2, 1, GIB, "a", true)];
        let p = plan_prune(&infos, NOW, GIB, &RetentionPolicy::default());
        assert!(!p.would_pass_cap && p.by_cap.is_empty() && !p.still_over_cap);
    }

    #[test]
    fn passing_the_cap_prunes_the_oldest_beyond_the_last_three_per_target_and_reports_the_bytes() {
        // 8 snapshots of 1 GiB on one target; the new one is 1 GiB; the cap is 5 GiB
        let infos: Vec<_> = (0..8)
            .map(|i| snap(i + 1, 8 - i as i64, GIB, "a", false))
            .collect();
        let p = plan_prune(&infos, NOW, GIB, &RetentionPolicy::default());
        assert!(p.would_pass_cap);
        // 8 + 1 = 9 GiB; need <= 5 GiB: remove 4, oldest first (ids 1..4); ids 6,7,8 are the last three
        assert_eq!(
            p.by_cap,
            vec![SnapshotId(1), SnapshotId(2), SnapshotId(3), SnapshotId(4)]
        );
        assert_eq!(p.freed_bytes, 4 * GIB);
        assert!(!p.still_over_cap);
    }

    #[test]
    fn the_last_three_per_target_and_the_known_good_stay_even_when_the_cap_stays_passed() {
        let mut infos: Vec<_> = (0..3)
            .map(|i| snap(i + 1, 3 - i as i64, 3 * GIB, "a", false))
            .collect();
        infos[0].known_good = true; // the oldest is the last known-good for "a"
        let p = plan_prune(&infos, NOW, 3 * GIB, &RetentionPolicy::default());
        assert!(p.would_pass_cap);
        assert!(p.by_cap.is_empty(), "{p:?}");
        assert!(p.still_over_cap);
    }

    #[test]
    fn the_cap_keeps_three_per_target_not_three_overall() {
        let mut infos = Vec::new();
        for i in 0..4u64 {
            infos.push(snap(i + 1, 10 - i as i64, 2 * GIB, "a", false));
            infos.push(snap(i + 11, 10 - i as i64, 2 * GIB, "b", false));
        }
        let p = plan_prune(&infos, NOW, GIB, &RetentionPolicy::default());
        // 16 GiB held; each target keeps its newest three; only the oldest of each can go
        assert!(
            p.by_cap
                .iter()
                .all(|id| *id == SnapshotId(1) || *id == SnapshotId(11))
        );
        assert_eq!(p.by_cap.len(), 2);
    }

    #[test]
    fn age_only_keeps_the_age_part_and_drops_the_cap_part() {
        let mut infos: Vec<_> = (0..22)
            .map(|i| snap(i + 1, 100 + i as i64, GIB, "a", false))
            .collect();
        infos.push(snap(99, 500, GIB, "a", false));
        let p = plan_prune(&infos, NOW, GIB, &RetentionPolicy::default());
        let a = p.age_only(&infos);
        assert!(a.by_cap.is_empty());
        assert_eq!(a.by_age, p.by_age);
    }
}
