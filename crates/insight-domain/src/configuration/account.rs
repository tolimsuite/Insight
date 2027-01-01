//! Platform accounts, account usage flags, and account selection policies.

use std::collections::HashSet;
use std::fmt;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::ConfigurationError;
use super::proxy::ProxyRoute;
use crate::platform::Platform;

const ACCOUNT_NAME_MAX_CHARS: usize = 128;
const ACCOUNT_SECRET_MAX_CHARS: usize = 65_536;
const MAX_POOL_ATTEMPTS: u8 = 10;

/// Operation class an account may be used for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AccountUsage {
    /// Live-status and stream-URL checks.
    Check,
    /// Recording download and playback.
    Record,
    /// Danmaku collection.
    Danmaku,
}

/// Flags declaring which operations an account may serve.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "snake_case")]
pub struct AccountPurpose {
    /// Whether the account may be used for live checks and stream extraction.
    pub check: bool,
    /// Whether the account may be used for recording and playback.
    pub record: bool,
    /// Whether the account may be used for danmaku collection.
    pub danmaku: bool,
}

impl Default for AccountPurpose {
    fn default() -> Self {
        Self::ALL
    }
}

impl AccountPurpose {
    /// All operations allowed.
    pub const ALL: Self = Self {
        check: true,
        record: true,
        danmaku: true,
    };
    /// Only danmaku collection allowed.
    pub const DANMAKU_ONLY: Self = Self {
        check: false,
        record: false,
        danmaku: true,
    };
    /// No operations allowed.
    pub const NONE: Self = Self {
        check: false,
        record: false,
        danmaku: false,
    };

    /// Whether this purpose permits `usage`.
    pub const fn allows(self, usage: AccountUsage) -> bool {
        match usage {
            AccountUsage::Check => self.check,
            AccountUsage::Record => self.record,
            AccountUsage::Danmaku => self.danmaku,
        }
    }

    /// Intersect two purpose flag sets.
    pub const fn and(self, other: Self) -> Self {
        Self {
            check: self.check && other.check,
            record: self.record && other.record,
            danmaku: self.danmaku && other.danmaku,
        }
    }
}

/// Strategy applied to an account pool.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AccountPoolPolicy {
    /// Always use the single configured account without failover.
    Fixed,
    /// Prefer higher-priority accounts in saved order.
    #[default]
    PreferOrdered,
    /// Rotate through accounts in saved order.
    RoundRobin,
}

/// Account selection policy stored in a configuration layer.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "snake_case")]
pub enum AccountSelectionPolicy {
    /// Inherit the lower layer's selection.
    #[default]
    Inherit,
    /// Explicitly use no account.
    None,
    /// Use one fixed account without failover.
    Fixed {
        /// Account identifier.
        account_id: Uuid,
        /// Optional purpose override.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        purpose: Option<AccountPurpose>,
    },
    /// Use an ordered pool of accounts.
    Pool {
        /// Candidate account identifiers in saved order.
        account_ids: Vec<Uuid>,
        /// Pool policy.
        #[serde(default)]
        policy: AccountPoolPolicy,
        /// Whether a failed attempt may fail over to the next account.
        #[serde(default = "default_failover")]
        failover: bool,
        /// Maximum total attempts when failover is enabled.
        #[serde(default = "default_max_attempts")]
        max_attempts: u8,
        /// Whether checks continue anonymously when no account is usable.
        #[serde(default)]
        anonymous_fallback: bool,
        /// Optional purpose override.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        purpose: Option<AccountPurpose>,
    },
}

fn default_failover() -> bool {
    true
}

fn default_max_attempts() -> u8 {
    3
}

impl AccountSelectionPolicy {
    /// Build a fixed-account policy.
    pub fn fixed(account_id: Uuid, purpose: Option<AccountPurpose>) -> Self {
        Self::Fixed {
            account_id,
            purpose,
        }
    }

    /// Build a pool policy.
    pub fn pool(
        account_ids: Vec<Uuid>,
        policy: AccountPoolPolicy,
        failover: bool,
        max_attempts: u8,
        anonymous_fallback: bool,
        purpose: Option<AccountPurpose>,
    ) -> Self {
        Self::Pool {
            account_ids,
            policy,
            failover,
            max_attempts,
            anonymous_fallback,
            purpose,
        }
    }

    /// Validate the selection policy.
    pub fn validate(&self) -> Result<(), ConfigurationError> {
        match self {
            Self::Inherit | Self::None => Ok(()),
            Self::Fixed { account_id, .. } => {
                if *account_id == Uuid::nil() {
                    return Err(ConfigurationError::field(
                        "account_selection.account_id",
                        "account id must not be nil",
                    ));
                }
                Ok(())
            }
            Self::Pool {
                account_ids,
                policy,
                max_attempts,
                ..
            } => {
                if account_ids.is_empty() {
                    return Err(ConfigurationError::field(
                        "account_selection.account_ids",
                        "an account pool needs at least one account",
                    ));
                }
                let mut seen = HashSet::with_capacity(account_ids.len());
                for id in account_ids {
                    if *id == Uuid::nil() {
                        return Err(ConfigurationError::field(
                            "account_selection.account_ids",
                            "account ids must not be nil",
                        ));
                    }
                    if !seen.insert(*id) {
                        return Err(ConfigurationError::field(
                            "account_selection.account_ids",
                            "account ids in a pool must be unique",
                        ));
                    }
                }
                if !(1..=MAX_POOL_ATTEMPTS).contains(max_attempts) {
                    return Err(ConfigurationError::field(
                        "account_selection.max_attempts",
                        format!("max attempts must be between 1 and {MAX_POOL_ATTEMPTS}"),
                    ));
                }
                if matches!(policy, AccountPoolPolicy::Fixed) && account_ids.len() != 1 {
                    return Err(ConfigurationError::field(
                        "account_selection.policy",
                        "a fixed pool policy requires exactly one account",
                    ));
                }
                Ok(())
            }
        }
    }

    /// Whether this policy defers to a lower layer.
    pub const fn is_inherit(&self) -> bool {
        matches!(self, Self::Inherit)
    }

    /// Whether the policy permits anonymous fallback.
    pub const fn anonymous_fallback(&self) -> bool {
        matches!(
            self,
            Self::Pool {
                anonymous_fallback: true,
                ..
            }
        )
    }

    /// Whether the policy rotates through accounts.
    pub fn is_round_robin(&self) -> bool {
        matches!(
            self,
            Self::Pool {
                policy: AccountPoolPolicy::RoundRobin,
                ..
            }
        )
    }

    /// Account identifiers referenced by the policy.
    pub fn candidate_ids(&self) -> Vec<Uuid> {
        match self {
            Self::Fixed { account_id, .. } => vec![*account_id],
            Self::Pool { account_ids, .. } => account_ids.clone(),
            Self::Inherit | Self::None => Vec::new(),
        }
    }

    /// Ordered candidates for an attempt. The returned list is already limited by
    /// failover/max-attempts semantics and excludes disabled, excluded, or purpose-restricted accounts.
    pub fn failover_candidates<'a>(
        &self,
        accounts: &'a [PlatformAccount],
        usage: AccountUsage,
        excluded: &HashSet<Uuid>,
        round_robin_start: Option<usize>,
    ) -> Vec<&'a PlatformAccount> {
        match self {
            Self::Inherit | Self::None => Vec::new(),
            Self::Fixed {
                account_id,
                purpose,
            } => accounts
                .iter()
                .find(|account| {
                    account.id == *account_id && is_eligible(account, usage, excluded, *purpose)
                })
                .into_iter()
                .collect(),
            Self::Pool {
                account_ids,
                policy,
                failover,
                max_attempts,
                purpose,
                ..
            } => {
                let mut entries: Vec<(usize, &PlatformAccount)> = account_ids
                    .iter()
                    .enumerate()
                    .filter_map(|(index, id)| {
                        accounts
                            .iter()
                            .find(|account| account.id == *id)
                            .filter(|account| is_eligible(account, usage, excluded, *purpose))
                            .map(|account| (index, account))
                    })
                    .collect();

                match policy {
                    AccountPoolPolicy::Fixed => {
                        entries.truncate(1);
                        return entries.into_iter().map(|(_, account)| account).collect();
                    }
                    AccountPoolPolicy::PreferOrdered => {
                        entries.sort_by(|(left_index, left), (right_index, right)| {
                            right
                                .priority
                                .cmp(&left.priority)
                                .then(left_index.cmp(right_index))
                        });
                    }
                    AccountPoolPolicy::RoundRobin => {
                        if !entries.is_empty() {
                            let start = round_robin_start.unwrap_or(0) % account_ids.len();
                            let position = entries
                                .iter()
                                .position(|(index, _)| *index >= start)
                                .unwrap_or(0);
                            entries.rotate_left(position);
                        }
                    }
                }

                let limit = if *failover {
                    usize::from(*max_attempts).max(1)
                } else {
                    1
                };
                entries.truncate(limit);
                entries.into_iter().map(|(_, account)| account).collect()
            }
        }
    }

    /// Select the first eligible account according to this policy.
    pub fn select_account<'a>(
        &self,
        accounts: &'a [PlatformAccount],
        usage: AccountUsage,
        excluded: &HashSet<Uuid>,
    ) -> Option<&'a PlatformAccount> {
        self.failover_candidates(accounts, usage, excluded, None)
            .into_iter()
            .next()
    }
}

fn is_eligible(
    account: &PlatformAccount,
    usage: AccountUsage,
    excluded: &HashSet<Uuid>,
    purpose_override: Option<AccountPurpose>,
) -> bool {
    account.enabled
        && !excluded.contains(&account.id)
        && account.use_purpose.allows(usage)
        && purpose_override.is_none_or(|purpose| purpose.allows(usage))
}

/// Input used to create or update a platform account.
#[derive(Clone, PartialEq, Eq)]
pub struct AccountInput {
    /// Account platform.
    pub platform: Platform,
    /// Display name.
    pub name: String,
    /// Whether the account may be selected.
    pub enabled: bool,
    /// Cookie secret; on update `None` keeps the stored value and an empty value clears it.
    pub cookie: Option<String>,
    /// Token secret; same update semantics as `cookie`.
    pub token: Option<String>,
    /// Refresh-token secret; same update semantics as `cookie`.
    pub refresh_token: Option<String>,
    /// Higher priority accounts are preferred by ordered pools.
    pub priority: i32,
    /// Proxy route for operations performed with this account.
    pub proxy_route: ProxyRoute,
    /// Operations this account may serve.
    pub use_purpose: AccountPurpose,
}

impl fmt::Debug for AccountInput {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("AccountInput")
            .field("platform", &self.platform)
            .field("name", &self.name)
            .field("enabled", &self.enabled)
            .field("cookie", &self.cookie.as_ref().map(|_| "<redacted>"))
            .field("token", &self.token.as_ref().map(|_| "<redacted>"))
            .field(
                "refresh_token",
                &self.refresh_token.as_ref().map(|_| "<redacted>"),
            )
            .field("priority", &self.priority)
            .field("proxy_route", &self.proxy_route)
            .field("use_purpose", &self.use_purpose)
            .finish()
    }
}

/// A persisted platform account. Secrets are redacted from `Debug` and omitted from serialization.
#[derive(Clone, Serialize, Deserialize)]
pub struct PlatformAccount {
    /// Stable identifier.
    pub id: Uuid,
    /// Account platform.
    #[serde(with = "crate::configuration::platform_serde")]
    pub platform: Platform,
    /// Display name.
    pub name: String,
    /// Whether the account may be selected.
    pub enabled: bool,
    /// Cookie secret.
    #[serde(default, skip_serializing)]
    pub cookie: Option<String>,
    /// Token secret.
    #[serde(default, skip_serializing)]
    pub token: Option<String>,
    /// Refresh-token secret.
    #[serde(default, skip_serializing)]
    pub refresh_token: Option<String>,
    /// Higher priority accounts are preferred by ordered pools.
    pub priority: i32,
    /// Proxy route for operations performed with this account.
    #[serde(default)]
    pub proxy_route: ProxyRoute,
    /// Operations this account may serve.
    #[serde(default)]
    pub use_purpose: AccountPurpose,
    /// Creation timestamp.
    pub created_at: DateTime<Utc>,
    /// Last update timestamp.
    pub updated_at: DateTime<Utc>,
}

impl fmt::Debug for PlatformAccount {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("PlatformAccount")
            .field("id", &self.id)
            .field("platform", &self.platform)
            .field("name", &self.name)
            .field("enabled", &self.enabled)
            .field("cookie", &self.cookie.as_ref().map(|_| "<redacted>"))
            .field("token", &self.token.as_ref().map(|_| "<redacted>"))
            .field(
                "refresh_token",
                &self.refresh_token.as_ref().map(|_| "<redacted>"),
            )
            .field("priority", &self.priority)
            .field("proxy_route", &self.proxy_route)
            .field("use_purpose", &self.use_purpose)
            .field("created_at", &self.created_at)
            .field("updated_at", &self.updated_at)
            .finish()
    }
}

impl PlatformAccount {
    /// Validate and create an account.
    pub fn create(input: AccountInput, now: DateTime<Utc>) -> Result<Self, ConfigurationError> {
        let account = Self {
            id: Uuid::now_v7(),
            platform: input.platform,
            name: input.name.trim().to_owned(),
            enabled: input.enabled,
            cookie: normalize_secret_input(None, input.cookie),
            token: normalize_secret_input(None, input.token),
            refresh_token: normalize_secret_input(None, input.refresh_token),
            priority: input.priority,
            proxy_route: input.proxy_route,
            use_purpose: input.use_purpose,
            created_at: now,
            updated_at: now,
        };
        account.validate()?;
        Ok(account)
    }

    /// Validate and apply an update. Omitted secrets keep their stored values; empty values clear them.
    pub fn update(
        &mut self,
        input: AccountInput,
        now: DateTime<Utc>,
    ) -> Result<(), ConfigurationError> {
        let candidate = Self {
            id: self.id,
            platform: input.platform,
            name: input.name.trim().to_owned(),
            enabled: input.enabled,
            cookie: normalize_secret_input(self.cookie.as_deref(), input.cookie),
            token: normalize_secret_input(self.token.as_deref(), input.token),
            refresh_token: normalize_secret_input(
                self.refresh_token.as_deref(),
                input.refresh_token,
            ),
            priority: input.priority,
            proxy_route: input.proxy_route,
            use_purpose: input.use_purpose,
            created_at: self.created_at,
            updated_at: now,
        };
        candidate.validate()?;
        *self = candidate;
        Ok(())
    }

    /// Validate account fields.
    pub fn validate(&self) -> Result<(), ConfigurationError> {
        if self.name.is_empty() {
            return Err(ConfigurationError::field(
                "account.name",
                "name must not be empty",
            ));
        }
        if self.name.chars().count() > ACCOUNT_NAME_MAX_CHARS {
            return Err(ConfigurationError::field(
                "account.name",
                format!("name must be at most {ACCOUNT_NAME_MAX_CHARS} characters"),
            ));
        }
        for (field, secret) in [
            ("account.cookie", self.cookie.as_deref()),
            ("account.token", self.token.as_deref()),
            ("account.refresh_token", self.refresh_token.as_deref()),
        ] {
            if let Some(secret) = secret
                && secret.chars().count() > ACCOUNT_SECRET_MAX_CHARS
            {
                return Err(ConfigurationError::field(
                    field,
                    format!("secret must be at most {ACCOUNT_SECRET_MAX_CHARS} characters"),
                ));
            }
        }
        self.proxy_route.validate()?;
        Ok(())
    }

    /// Whether any credential secret is stored.
    pub fn has_secret(&self) -> bool {
        self.cookie.is_some() || self.token.is_some() || self.refresh_token.is_some()
    }

    /// Whether the account may be used for `usage` with an optional policy purpose override.
    pub fn allows_usage(
        &self,
        usage: AccountUsage,
        policy_purpose: Option<AccountPurpose>,
    ) -> bool {
        self.use_purpose.allows(usage) && policy_purpose.is_none_or(|purpose| purpose.allows(usage))
    }
}

fn normalize_secret_input(existing: Option<&str>, input: Option<String>) -> Option<String> {
    match input {
        None => existing.map(str::to_owned),
        Some(value) => {
            let trimmed = value.trim();
            if trimmed.is_empty() {
                None
            } else {
                Some(trimmed.to_owned())
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn now() -> DateTime<Utc> {
        DateTime::from_timestamp(1_700_000_000, 0).unwrap()
    }

    fn account(id: Uuid, name: &str, priority: i32) -> PlatformAccount {
        PlatformAccount {
            id,
            platform: Platform::Douyin,
            name: name.to_string(),
            enabled: true,
            cookie: Some(format!("cookie-{name}")),
            token: Some(format!("token-{name}")),
            refresh_token: Some(format!("refresh-{name}")),
            priority,
            proxy_route: ProxyRoute::Inherit,
            use_purpose: AccountPurpose::ALL,
            created_at: now(),
            updated_at: now(),
        }
    }

    fn input() -> AccountInput {
        AccountInput {
            platform: Platform::Douyin,
            name: " main ".to_string(),
            enabled: true,
            cookie: Some("session-secret-cookie".to_string()),
            token: Some("access-secret-token".to_string()),
            refresh_token: Some("refresh-secret-token".to_string()),
            priority: 5,
            proxy_route: ProxyRoute::Direct,
            use_purpose: AccountPurpose::ALL,
        }
    }

    #[test]
    fn debug_and_serialization_redact_secrets() {
        let account = PlatformAccount::create(input(), now()).unwrap();
        assert_eq!(account.name, "main");
        let debug = format!("{account:?}");
        assert!(debug.contains("<redacted>"));
        assert!(!debug.contains("session-secret-cookie"));
        assert!(!debug.contains("access-secret-token"));
        assert!(!debug.contains("refresh-secret-token"));

        let serialized = serde_json::to_value(&account).unwrap();
        assert!(serialized.get("cookie").is_none());
        assert!(serialized.get("token").is_none());
        assert!(serialized.get("refresh_token").is_none());
        assert_eq!(serialized["platform"], "douyin");
    }

    #[test]
    fn update_keeps_omitted_secrets_and_clears_empty_ones() {
        let mut account = PlatformAccount::create(input(), now()).unwrap();
        let mut update = input();
        update.cookie = None;
        update.token = Some(String::new());
        account.update(update, now()).unwrap();
        assert_eq!(account.cookie.as_deref(), Some("session-secret-cookie"));
        assert_eq!(account.token, None);
        assert_eq!(
            account.refresh_token.as_deref(),
            Some("refresh-secret-token")
        );
    }

    #[test]
    fn rejects_invalid_account_fields() {
        let mut invalid = input();
        invalid.name = "   ".to_string();
        assert!(PlatformAccount::create(invalid, now()).is_err());

        let mut invalid = input();
        invalid.proxy_route = ProxyRoute::Saved(Uuid::nil());
        assert!(PlatformAccount::create(invalid, now()).is_err());
    }

    #[test]
    fn selects_fixed_account_without_failover() {
        let first = account(Uuid::now_v7(), "first", 0);
        let second = account(Uuid::now_v7(), "second", 0);
        let accounts = vec![first.clone(), second.clone()];
        let policy = AccountSelectionPolicy::fixed(first.id, None);
        let candidates =
            policy.failover_candidates(&accounts, AccountUsage::Check, &HashSet::new(), None);
        assert_eq!(candidates.len(), 1);
        assert_eq!(candidates[0].id, first.id);

        let mut excluded = HashSet::new();
        excluded.insert(first.id);
        assert!(
            policy
                .failover_candidates(&accounts, AccountUsage::Check, &excluded, None)
                .is_empty()
        );
    }

    #[test]
    fn prefer_ordered_uses_priority_and_failover_budget() {
        let low = account(Uuid::now_v7(), "low", 1);
        let high = account(Uuid::now_v7(), "high", 10);
        let accounts = vec![low.clone(), high.clone()];
        let policy = AccountSelectionPolicy::pool(
            vec![low.id, high.id],
            AccountPoolPolicy::PreferOrdered,
            true,
            2,
            false,
            None,
        );
        let candidates =
            policy.failover_candidates(&accounts, AccountUsage::Record, &HashSet::new(), None);
        assert_eq!(
            candidates
                .iter()
                .map(|account| account.id)
                .collect::<Vec<_>>(),
            vec![high.id, low.id]
        );

        let no_failover = AccountSelectionPolicy::pool(
            vec![low.id, high.id],
            AccountPoolPolicy::PreferOrdered,
            false,
            2,
            false,
            None,
        );
        let candidates =
            no_failover.failover_candidates(&accounts, AccountUsage::Record, &HashSet::new(), None);
        assert_eq!(candidates.len(), 1);
        assert_eq!(candidates[0].id, high.id);
    }

    #[test]
    fn round_robin_rotates_and_skips_unusable_accounts() {
        let first = account(Uuid::now_v7(), "first", 0);
        let mut second = account(Uuid::now_v7(), "second", 0);
        second.use_purpose = AccountPurpose::DANMAKU_ONLY;
        let third = account(Uuid::now_v7(), "third", 0);
        let accounts = vec![first.clone(), second.clone(), third.clone()];
        let policy = AccountSelectionPolicy::pool(
            vec![first.id, second.id, third.id],
            AccountPoolPolicy::RoundRobin,
            true,
            2,
            false,
            None,
        );
        let first_pick =
            policy.failover_candidates(&accounts, AccountUsage::Check, &HashSet::new(), Some(0));
        assert_eq!(first_pick[0].id, first.id);
        // Starting at index 1 skips the danmaku-only second account and selects third.
        let second_pick =
            policy.failover_candidates(&accounts, AccountUsage::Check, &HashSet::new(), Some(1));
        assert_eq!(second_pick[0].id, third.id);
        assert!(policy.is_round_robin());
    }

    #[test]
    fn policy_validation_rejects_invalid_pools() {
        let id = Uuid::now_v7();
        assert!(AccountSelectionPolicy::default().validate().is_ok());
        assert!(
            AccountSelectionPolicy::Pool {
                account_ids: vec![id, id],
                policy: AccountPoolPolicy::PreferOrdered,
                failover: true,
                max_attempts: 2,
                anonymous_fallback: false,
                purpose: None,
            }
            .validate()
            .is_err()
        );
        assert!(
            AccountSelectionPolicy::Pool {
                account_ids: vec![id],
                policy: AccountPoolPolicy::PreferOrdered,
                failover: true,
                max_attempts: 0,
                anonymous_fallback: false,
                purpose: None,
            }
            .validate()
            .is_err()
        );
        assert!(
            AccountSelectionPolicy::Pool {
                account_ids: vec![id, Uuid::now_v7()],
                policy: AccountPoolPolicy::Fixed,
                failover: false,
                max_attempts: 1,
                anonymous_fallback: false,
                purpose: None,
            }
            .validate()
            .is_err()
        );
    }

    #[test]
    fn anonymous_fallback_is_reported_only_when_pool_enables_it() {
        let id = Uuid::now_v7();
        let policy = AccountSelectionPolicy::pool(
            vec![id],
            AccountPoolPolicy::PreferOrdered,
            true,
            1,
            true,
            None,
        );
        assert!(policy.anonymous_fallback());
        assert!(!AccountSelectionPolicy::fixed(id, None).anonymous_fallback());
    }
}
