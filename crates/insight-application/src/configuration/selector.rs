//! Stateful account-pool selection and schedule checking helpers.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};

use chrono::{DateTime, Utc};
use insight_domain::configuration::{
    AccountSelectionPolicy, AccountUsage, PlatformAccount, RecordingSchedule,
};
use insight_domain::platform::Platform;
use uuid::Uuid;

/// Result of selecting candidates from an account pool.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccountPoolSelection {
    /// First account to try, when any account is eligible.
    pub primary_id: Option<Uuid>,
    /// Ordered identifiers to attempt for failover, bounded by the policy attempt limit.
    pub candidate_ids: Vec<Uuid>,
    /// Whether the policy allows proceeding anonymously when no account is usable.
    pub anonymous_fallback: bool,
}

impl AccountPoolSelection {
    /// Whether the caller should continue without an account.
    pub const fn should_fallback_anonymous(&self) -> bool {
        self.primary_id.is_none() && self.anonymous_fallback
    }
}

/// Observes account selection for one scope and keeps round-robin cursors per room/platform.
#[derive(Debug, Clone, Default)]
pub struct AccountPoolSelector {
    cursors: Arc<Mutex<HashMap<(Uuid, Platform), usize>>>,
}

impl AccountPoolSelector {
    /// Create a selector with empty round-robin state.
    pub fn new() -> Self {
        Self::default()
    }

    /// Select ordered account candidates for `scope_id` (typically the room id) and platform.
    pub fn select(
        &self,
        scope_id: Uuid,
        platform: Platform,
        policy: &AccountSelectionPolicy,
        accounts: &[PlatformAccount],
        usage: AccountUsage,
        excluded: &HashSet<Uuid>,
    ) -> AccountPoolSelection {
        let start = if policy.is_round_robin() {
            self.cursor(scope_id, platform)
        } else {
            0
        };
        let candidates = policy.failover_candidates(accounts, usage, excluded, Some(start));
        let candidate_ids: Vec<Uuid> = candidates.iter().map(|account| account.id).collect();
        let primary_id = candidate_ids.first().copied();

        if policy.is_round_robin() {
            let count = policy.candidate_ids().len();
            if count > 0 {
                self.advance(scope_id, platform, (start + 1) % count);
            }
        }

        AccountPoolSelection {
            primary_id,
            candidate_ids,
            anonymous_fallback: policy.anonymous_fallback(),
        }
    }

    /// Reset round-robin state for one scope across all platforms.
    pub fn reset_scope(&self, scope_id: Uuid) {
        let mut cursors = self
            .cursors
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        cursors.retain(|(scope, _), _| *scope != scope_id);
    }

    fn cursor(&self, scope_id: Uuid, platform: Platform) -> usize {
        let cursors = self
            .cursors
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        cursors.get(&(scope_id, platform)).copied().unwrap_or(0)
    }

    fn advance(&self, scope_id: Uuid, platform: Platform, next: usize) {
        let mut cursors = self
            .cursors
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        cursors.insert((scope_id, platform), next);
    }
}

/// Evaluates recording schedules, treating an absent schedule as all-allowed.
#[derive(Debug, Clone, Copy, Default)]
pub struct ScheduleChecker;

impl ScheduleChecker {
    /// Evaluate a concrete schedule.
    pub fn is_allowed(
        &self,
        schedule: &RecordingSchedule,
        now_utc: DateTime<Utc>,
        live_category: Option<&str>,
        server_timezone: &str,
    ) -> bool {
        schedule.is_allowed(now_utc, live_category, server_timezone)
    }

    /// Evaluate an optional assigned schedule; no assignment allows everything.
    pub fn check(
        &self,
        schedule: Option<&RecordingSchedule>,
        now_utc: DateTime<Utc>,
        live_category: Option<&str>,
        server_timezone: &str,
    ) -> bool {
        schedule.is_none_or(|schedule| schedule.is_allowed(now_utc, live_category, server_timezone))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use insight_domain::configuration::{
        AccountPoolPolicy, AccountPurpose, ProxyRoute, RecordingScheduleInput, Weekday,
        WeeklyWindow,
    };
    use uuid::Uuid;

    fn now() -> DateTime<Utc> {
        DateTime::from_timestamp(1_700_000_000, 0).unwrap()
    }

    fn account(name: &str) -> PlatformAccount {
        PlatformAccount {
            id: Uuid::now_v7(),
            platform: Platform::Douyin,
            name: name.to_string(),
            enabled: true,
            cookie: None,
            token: None,
            refresh_token: None,
            priority: 0,
            proxy_route: ProxyRoute::Inherit,
            use_purpose: AccountPurpose::ALL,
            created_at: now(),
            updated_at: now(),
        }
    }

    #[test]
    fn round_robin_advances_per_scope_and_platform() {
        let selector = AccountPoolSelector::new();
        let first = account("first");
        let second = account("second");
        let accounts = vec![first.clone(), second.clone()];
        let policy = AccountSelectionPolicy::pool(
            vec![first.id, second.id],
            AccountPoolPolicy::RoundRobin,
            true,
            2,
            false,
            None,
        );
        let scope = Uuid::now_v7();
        let excluded = HashSet::new();

        let pick = selector.select(
            scope,
            Platform::Douyin,
            &policy,
            &accounts,
            AccountUsage::Check,
            &excluded,
        );
        assert_eq!(pick.primary_id, Some(first.id));
        assert_eq!(pick.candidate_ids, vec![first.id, second.id]);

        let pick = selector.select(
            scope,
            Platform::Douyin,
            &policy,
            &accounts,
            AccountUsage::Check,
            &excluded,
        );
        assert_eq!(pick.primary_id, Some(second.id));
        assert_eq!(pick.candidate_ids, vec![second.id, first.id]);

        let pick = selector.select(
            scope,
            Platform::Douyin,
            &policy,
            &accounts,
            AccountUsage::Check,
            &excluded,
        );
        assert_eq!(pick.primary_id, Some(first.id));

        selector.reset_scope(scope);
        let pick = selector.select(
            scope,
            Platform::Douyin,
            &policy,
            &accounts,
            AccountUsage::Check,
            &excluded,
        );
        assert_eq!(pick.primary_id, Some(first.id));
    }

    #[test]
    fn reports_anonymous_fallback_only_when_no_candidate_is_eligible() {
        let selector = AccountPoolSelector::new();
        let disabled = PlatformAccount {
            enabled: false,
            ..account("disabled")
        };
        let policy = AccountSelectionPolicy::pool(
            vec![disabled.id],
            AccountPoolPolicy::PreferOrdered,
            true,
            1,
            true,
            None,
        );
        let pick = selector.select(
            Uuid::now_v7(),
            Platform::Douyin,
            &policy,
            &[disabled],
            AccountUsage::Check,
            &HashSet::new(),
        );
        assert!(pick.primary_id.is_none());
        assert!(pick.anonymous_fallback);
        assert!(pick.should_fallback_anonymous());
    }

    #[test]
    fn schedule_checker_treats_absent_schedule_as_allowed() {
        let checker = ScheduleChecker;
        let time = DateTime::from_timestamp(1_760_000_000, 0).unwrap();
        assert!(checker.check(None, time, None, "UTC"));
        let schedule = RecordingSchedule::create(
            RecordingScheduleInput {
                name: "monday".to_string(),
                weekly_windows: vec![
                    WeeklyWindow::from_hhmm(vec![Weekday::Monday], "10:00", "12:00", None).unwrap(),
                ],
                ..RecordingScheduleInput::default()
            },
            now(),
        )
        .unwrap();
        // 2024-12-02T10:30:00Z is a Monday.
        assert!(checker.is_allowed(
            &schedule,
            DateTime::from_timestamp(1_733_135_400, 0).unwrap(),
            None,
            "UTC"
        ));
        assert!(!checker.is_allowed(&schedule, time, None, "UTC"));
    }
}
