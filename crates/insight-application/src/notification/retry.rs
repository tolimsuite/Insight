//! Bounded exponential retry policy for notification deliveries.

use std::time::Duration;

use chrono::{DateTime, Utc};

/// Maximum number of send attempts and backoff bounds for one delivery.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RetryPolicy {
    /// Maximum attempts including the first attempt; values below one behave as one.
    pub max_attempts: u32,
    /// Delay before the second attempt; doubles per further attempt.
    pub initial_backoff: Duration,
    /// Upper bound applied to every backoff delay.
    pub max_backoff: Duration,
}

impl Default for RetryPolicy {
    fn default() -> Self {
        Self {
            max_attempts: 3,
            initial_backoff: Duration::from_secs(2),
            max_backoff: Duration::from_secs(30),
        }
    }
}

impl RetryPolicy {
    /// Create a policy, treating zero attempts as a single attempt.
    pub fn new(max_attempts: u32, initial_backoff: Duration, max_backoff: Duration) -> Self {
        Self {
            max_attempts: max_attempts.max(1),
            initial_backoff,
            max_backoff,
        }
    }

    /// Whether another attempt is allowed after `attempts_made` attempts.
    pub fn should_retry(&self, attempts_made: u32) -> bool {
        attempts_made < self.max_attempts.max(1)
    }

    /// Exponential backoff delay after `attempts_made` failed attempts.
    ///
    /// The first failed attempt waits `initial_backoff`; every subsequent
    /// failure doubles the delay, capped at `max_backoff`.
    pub fn backoff(&self, attempts_made: u32) -> Duration {
        let exponent = attempts_made.saturating_sub(1).min(31);
        let multiplier = 1_u32 << exponent;
        self.initial_backoff
            .checked_mul(multiplier)
            .unwrap_or(self.max_backoff)
            .min(self.max_backoff)
    }

    /// Compute the next attempt timestamp, or `None` once retries are exhausted.
    pub fn next_attempt_at(&self, attempts_made: u32, now: DateTime<Utc>) -> Option<DateTime<Utc>> {
        if !self.should_retry(attempts_made) {
            return None;
        }
        let delay = chrono::Duration::from_std(self.backoff(attempts_made)).ok()?;
        now.checked_add_signed(delay)
    }
}
