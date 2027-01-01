//! Concurrency limits and per-connection rate-limit policy.

use std::collections::BTreeMap;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use super::ConfigurationError;

/// Default maximum concurrent recording downloads.
pub const DEFAULT_MAX_CONCURRENT_DOWNLOADS: u32 = 6;
/// Default maximum concurrent post-processing jobs.
pub const DEFAULT_MAX_CONCURRENT_POSTPROCESSORS: u32 = 2;
/// Smallest accepted concurrency limit.
pub const MIN_CONCURRENCY_LIMIT: u32 = 1;
/// Largest accepted concurrency limit.
pub const MAX_CONCURRENCY_LIMIT: u32 = 256;

/// Smallest accepted Retry-After delay in seconds.
pub const MIN_RETRY_AFTER_SECS: u64 = 1;
/// Largest accepted Retry-After delay in seconds.
pub const MAX_RETRY_AFTER_SECS: u64 = 900;

/// Fully resolved concurrency limits.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ConcurrencySettings {
    /// Maximum simultaneous recording downloads.
    pub max_concurrent_downloads: u32,
    /// Maximum simultaneous post-processing jobs.
    pub max_concurrent_postprocessors: u32,
    /// Optional per-platform download limits keyed by platform identifier.
    pub platform_limits: BTreeMap<String, u32>,
}

impl Default for ConcurrencySettings {
    fn default() -> Self {
        Self {
            max_concurrent_downloads: DEFAULT_MAX_CONCURRENT_DOWNLOADS,
            max_concurrent_postprocessors: DEFAULT_MAX_CONCURRENT_POSTPROCESSORS,
            platform_limits: BTreeMap::new(),
        }
    }
}

impl ConcurrencySettings {
    /// Validate all concurrency limits.
    pub fn validate(&self) -> Result<(), ConfigurationError> {
        validate_limit("max_concurrent_downloads", self.max_concurrent_downloads)?;
        validate_limit(
            "max_concurrent_postprocessors",
            self.max_concurrent_postprocessors,
        )?;
        validate_platform_limits(&self.platform_limits)
    }

    /// Limit that applies to a platform, falling back to the global download limit.
    pub fn limit_for_platform(&self, platform: &str) -> u32 {
        let normalized = platform.trim().to_ascii_lowercase();
        self.platform_limits
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(&normalized))
            .map(|(_, limit)| *limit)
            .unwrap_or(self.max_concurrent_downloads)
    }
}

/// Partial concurrency overrides used in the configuration hierarchy.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ConcurrencyPatch {
    /// Override for the global download limit.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_concurrent_downloads: Option<u32>,
    /// Override for the global post-processor limit.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_concurrent_postprocessors: Option<u32>,
    /// Per-platform overrides merged key by key.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub platform_limits: Option<BTreeMap<String, u32>>,
}

impl ConcurrencyPatch {
    /// Validate the overrides.
    pub fn validate(&self) -> Result<(), ConfigurationError> {
        if let Some(limit) = self.max_concurrent_downloads {
            validate_limit("concurrency.max_concurrent_downloads", limit)?;
        }
        if let Some(limit) = self.max_concurrent_postprocessors {
            validate_limit("concurrency.max_concurrent_postprocessors", limit)?;
        }
        if let Some(limits) = &self.platform_limits {
            validate_platform_limits(limits)?;
        }
        Ok(())
    }

    /// Apply a higher-priority patch over this one.
    pub fn overlay(&mut self, higher: &ConcurrencyPatch) {
        if let Some(limit) = higher.max_concurrent_downloads {
            self.max_concurrent_downloads = Some(limit);
        }
        if let Some(limit) = higher.max_concurrent_postprocessors {
            self.max_concurrent_postprocessors = Some(limit);
        }
        if let Some(higher_limits) = &higher.platform_limits {
            let target = self.platform_limits.get_or_insert_with(BTreeMap::new);
            for (platform, limit) in higher_limits {
                target.insert(platform.clone(), *limit);
            }
        }
    }

    /// Resolve partial overrides on top of [`ConcurrencySettings::default`].
    pub fn resolve(&self) -> ConcurrencySettings {
        let defaults = ConcurrencySettings::default();
        ConcurrencySettings {
            max_concurrent_downloads: self
                .max_concurrent_downloads
                .unwrap_or(defaults.max_concurrent_downloads),
            max_concurrent_postprocessors: self
                .max_concurrent_postprocessors
                .unwrap_or(defaults.max_concurrent_postprocessors),
            platform_limits: self.platform_limits.clone().unwrap_or_default(),
        }
    }
}

fn validate_limit(field: &'static str, limit: u32) -> Result<(), ConfigurationError> {
    if !(MIN_CONCURRENCY_LIMIT..=MAX_CONCURRENCY_LIMIT).contains(&limit) {
        return Err(ConfigurationError::field(
            field,
            format!("limit must be between {MIN_CONCURRENCY_LIMIT} and {MAX_CONCURRENCY_LIMIT}"),
        ));
    }
    Ok(())
}

fn validate_platform_limits(limits: &BTreeMap<String, u32>) -> Result<(), ConfigurationError> {
    for (platform, limit) in limits {
        if platform.trim().is_empty() {
            return Err(ConfigurationError::field(
                "concurrency.platform_limits",
                "platform keys must not be empty",
            ));
        }
        validate_limit("concurrency.platform_limits", *limit)?;
    }
    Ok(())
}

/// Rate-limit policy applied to one network connection (direct, system, or a saved proxy).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct RateLimitPolicy {
    /// Maximum requests allowed per minute on the connection.
    pub requests_per_minute: u32,
    /// Token-bucket burst capacity.
    pub burst_size: u32,
    /// Retry delay used when a response carries no valid `Retry-After` header.
    pub default_retry_after_secs: u64,
}

impl Default for RateLimitPolicy {
    fn default() -> Self {
        Self {
            requests_per_minute: 60,
            burst_size: 10,
            default_retry_after_secs: 60,
        }
    }
}

impl RateLimitPolicy {
    /// Validate the rate-limit policy.
    pub fn validate(&self) -> Result<(), ConfigurationError> {
        if self.requests_per_minute == 0 || self.requests_per_minute > 60_000 {
            return Err(ConfigurationError::field(
                "rate_limit.requests_per_minute",
                "requests per minute must be between 1 and 60000",
            ));
        }
        if self.burst_size == 0 || self.burst_size > 10_000 {
            return Err(ConfigurationError::field(
                "rate_limit.burst_size",
                "burst size must be between 1 and 10000",
            ));
        }
        if !(MIN_RETRY_AFTER_SECS..=MAX_RETRY_AFTER_SECS).contains(&self.default_retry_after_secs) {
            return Err(ConfigurationError::field(
                "rate_limit.default_retry_after_secs",
                format!(
                    "default retry delay must be between {MIN_RETRY_AFTER_SECS} and {MAX_RETRY_AFTER_SECS} seconds"
                ),
            ));
        }
        Ok(())
    }
}

/// Rate-limit configuration with a default policy and per-connection overrides.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct RateLimitSettings {
    /// Policy used for connections without an explicit override.
    pub default_policy: RateLimitPolicy,
    /// Per-connection policies keyed by connection identifier (for example `direct`, `system`, or `proxy:<id>`).
    pub per_connection: BTreeMap<String, RateLimitPolicy>,
}

impl RateLimitSettings {
    /// Validate every configured policy.
    pub fn validate(&self) -> Result<(), ConfigurationError> {
        self.default_policy.validate()?;
        for (connection, policy) in &self.per_connection {
            if connection.trim().is_empty() {
                return Err(ConfigurationError::field(
                    "rate_limit.per_connection",
                    "connection keys must not be empty",
                ));
            }
            policy.validate()?;
        }
        Ok(())
    }

    /// Return the policy for a connection, falling back to the default policy.
    pub fn policy_for(&self, connection: &str) -> &RateLimitPolicy {
        self.per_connection
            .get(connection)
            .unwrap_or(&self.default_policy)
    }
}

/// Clamp a Retry-After delay to the supported range `1..=900` seconds.
pub fn clamp_retry_after_secs(seconds: i64) -> u64 {
    seconds.clamp(MIN_RETRY_AFTER_SECS as i64, MAX_RETRY_AFTER_SECS as i64) as u64
}

/// Parse an integer-seconds `Retry-After` value without clamping.
pub fn parse_retry_after_seconds(value: &str) -> Option<u64> {
    let trimmed = value.trim();
    if trimmed.is_empty() || !trimmed.chars().all(|character| character.is_ascii_digit()) {
        return None;
    }
    trimmed.parse::<u64>().ok()
}

/// Parse an HTTP `Retry-After` header value (delta-seconds or HTTP-date) and clamp it to `1..=900`.
pub fn parse_retry_after_header(value: &str, now: DateTime<Utc>) -> Option<u64> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Some(seconds) = parse_retry_after_seconds(trimmed) {
        return Some(clamp_retry_after_secs(
            i64::try_from(seconds).unwrap_or(i64::MAX),
        ));
    }
    let retry_at = DateTime::parse_from_rfc2822(trimmed)
        .map(|value| value.with_timezone(&Utc))
        .or_else(|_| DateTime::parse_from_rfc3339(trimmed).map(|value| value.with_timezone(&Utc)))
        .or_else(|_| {
            chrono::NaiveDateTime::parse_from_str(trimmed, "%a, %d %b %Y %H:%M:%S GMT")
                .map(|value| value.and_utc())
        })
        .ok()?;
    let seconds = retry_at.signed_duration_since(now).num_seconds();
    Some(clamp_retry_after_secs(seconds))
}

/// Parse a header when present, otherwise use a clamped fallback delay.
pub fn retry_after_or_default(value: Option<&str>, now: DateTime<Utc>, fallback_secs: u64) -> u64 {
    value
        .and_then(|value| parse_retry_after_header(value, now))
        .unwrap_or_else(|| clamp_retry_after_secs(i64::try_from(fallback_secs).unwrap_or(i64::MAX)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    #[test]
    fn concurrency_resolves_defaults_and_platform_limits() {
        let mut patch = ConcurrencyPatch {
            max_concurrent_downloads: Some(10),
            max_concurrent_postprocessors: None,
            platform_limits: Some(BTreeMap::from([("douyin".to_string(), 3)])),
        };
        patch.overlay(&ConcurrencyPatch {
            max_concurrent_downloads: None,
            max_concurrent_postprocessors: Some(4),
            platform_limits: Some(BTreeMap::from([("douyin".to_string(), 2)])),
        });
        let resolved = patch.resolve();
        assert_eq!(resolved.max_concurrent_downloads, 10);
        assert_eq!(resolved.max_concurrent_postprocessors, 4);
        assert_eq!(resolved.limit_for_platform("douyin"), 2);
        assert_eq!(resolved.limit_for_platform("DOUYIN"), 2);
        assert_eq!(resolved.limit_for_platform("other"), 10);
    }

    #[test]
    fn concurrency_validation_rejects_zero_and_empty_platforms() {
        let mut settings = ConcurrencySettings::default();
        assert!(settings.validate().is_ok());
        settings.max_concurrent_downloads = 0;
        assert!(settings.validate().is_err());

        let patch = ConcurrencyPatch {
            max_concurrent_downloads: None,
            max_concurrent_postprocessors: None,
            platform_limits: Some(BTreeMap::from([(" ".to_string(), 1)])),
        };
        assert!(patch.validate().is_err());
    }

    #[test]
    fn retry_after_parses_numbers_dates_and_clamps() {
        let now = Utc.with_ymd_and_hms(2024, 12, 7, 12, 0, 0).unwrap();
        assert_eq!(parse_retry_after_header("120", now), Some(120));
        assert_eq!(parse_retry_after_header("0", now), Some(1));
        assert_eq!(parse_retry_after_header("100000", now), Some(900));
        assert_eq!(parse_retry_after_header("not-a-date", now), None);
        let http_date = "Sat, 07 Dec 2024 12:05:00 GMT";
        assert_eq!(parse_retry_after_header(http_date, now), Some(300));
        let past_date = "Sat, 07 Dec 2024 11:00:00 GMT";
        assert_eq!(parse_retry_after_header(past_date, now), Some(1));
        assert_eq!(retry_after_or_default(None, now, 5000), 900);
        assert_eq!(retry_after_or_default(Some("42"), now, 60), 42);
    }

    #[test]
    fn rate_limit_policy_validates_and_resolves_per_connection() {
        let settings = RateLimitSettings {
            default_policy: RateLimitPolicy::default(),
            per_connection: BTreeMap::from([(
                "proxy:abc".to_string(),
                RateLimitPolicy {
                    requests_per_minute: 30,
                    ..RateLimitPolicy::default()
                },
            )]),
        };
        assert!(settings.validate().is_ok());
        assert_eq!(settings.policy_for("proxy:abc").requests_per_minute, 30);
        assert_eq!(settings.policy_for("direct").requests_per_minute, 60);

        let invalid = RateLimitPolicy {
            default_retry_after_secs: 901,
            ..RateLimitPolicy::default()
        };
        assert!(invalid.validate().is_err());
    }
}
