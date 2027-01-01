//! Per-channel circuit breaker state machine.

use std::time::Duration;

use chrono::{DateTime, Utc};

/// Visible circuit state for diagnostics and tests.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CircuitState {
    /// Deliveries are allowed and consecutive failures are counted.
    Closed,
    /// Deliveries are blocked until the cooldown ends.
    Open,
    /// The cooldown ended; one trial delivery is allowed.
    HalfOpen,
}

/// Consecutive-failure circuit breaker with a fixed cooldown.
#[derive(Debug, Clone)]
pub struct CircuitBreaker {
    failure_threshold: u32,
    cooldown: chrono::Duration,
    consecutive_failures: u32,
    state: CircuitState,
    opened_until: Option<DateTime<Utc>>,
}

impl CircuitBreaker {
    /// Create a breaker that opens after `failure_threshold` consecutive
    /// failures and stays open for `cooldown`.
    pub fn new(failure_threshold: u32, cooldown: Duration) -> Self {
        let millis = cooldown.as_millis().min(i64::MAX as u128) as i64;
        Self {
            failure_threshold: failure_threshold.max(1),
            cooldown: chrono::Duration::milliseconds(millis),
            consecutive_failures: 0,
            state: CircuitState::Closed,
            opened_until: None,
        }
    }

    /// Current circuit state.
    pub const fn state(&self) -> CircuitState {
        self.state
    }

    /// Consecutive failure count since the last success.
    pub const fn consecutive_failures(&self) -> u32 {
        self.consecutive_failures
    }

    /// When the open circuit becomes eligible for a half-open trial.
    pub const fn opened_until(&self) -> Option<DateTime<Utc>> {
        self.opened_until
    }

    /// Whether a delivery attempt may proceed at `now`.
    ///
    /// An open circuit whose cooldown elapsed transitions to half-open and
    /// releases exactly one trial attempt. Further calls remain blocked until
    /// the trial result is recorded.
    pub fn allow(&mut self, now: DateTime<Utc>) -> bool {
        match self.state {
            CircuitState::Closed => true,
            CircuitState::Open => {
                if self.opened_until.is_none_or(|until| now >= until) {
                    self.state = CircuitState::HalfOpen;
                    true
                } else {
                    false
                }
            }
            CircuitState::HalfOpen => false,
        }
    }

    /// Earliest time a blocked circuit can be retried, when known.
    pub fn retry_at(&self, now: DateTime<Utc>) -> Option<DateTime<Utc>> {
        match self.state {
            CircuitState::Open => self.opened_until.filter(|until| *until > now),
            CircuitState::Closed | CircuitState::HalfOpen => None,
        }
    }

    /// Record a successful delivery; closes the circuit and resets failures.
    pub fn record_success(&mut self, _now: DateTime<Utc>) {
        self.consecutive_failures = 0;
        self.state = CircuitState::Closed;
        self.opened_until = None;
    }

    /// Record a failed delivery; opens the circuit at the threshold or after a
    /// failed half-open trial.
    pub fn record_failure(&mut self, now: DateTime<Utc>) {
        self.consecutive_failures = self.consecutive_failures.saturating_add(1);
        match self.state {
            CircuitState::Closed => {
                if self.consecutive_failures >= self.failure_threshold {
                    self.open(now);
                }
            }
            CircuitState::HalfOpen | CircuitState::Open => self.open(now),
        }
    }

    fn open(&mut self, now: DateTime<Utc>) {
        self.state = CircuitState::Open;
        self.opened_until = Some(now.checked_add_signed(self.cooldown).unwrap_or(now));
    }
}
