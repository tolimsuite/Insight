//! Transactional-outbox relay loop.

use std::sync::Arc;
use std::time::Duration;

use chrono::Utc;
use insight_application::events::{EventPublisher, OutboxEntry, OutboxRepository};
use tokio_util::sync::CancellationToken;

/// Tuning for the outbox relay.
#[derive(Debug, Clone)]
pub struct OutboxRelayOptions {
    /// How long to wait between claim passes when idle.
    pub poll_interval: Duration,
    /// How long a relay instance owns a claimed row before it may be reclaimed.
    pub claim_ttl_ms: u64,
    /// Maximum rows claimed per pass.
    pub batch_size: u32,
    /// Base exponential retry delay after a failed publish.
    pub retry_base_delay: Duration,
    /// Upper bound for the retry delay.
    pub retry_max_delay: Duration,
}

/// Claims due rows from PostgreSQL and publishes them to RabbitMQ with confirms.
pub struct OutboxRelay {
    repository: Arc<dyn OutboxRepository>,
    publisher: Arc<dyn EventPublisher>,
    claimer: String,
    options: OutboxRelayOptions,
}

/// One relay pass summary.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct OutboxPassReport {
    /// Number of due rows claimed.
    pub claimed: u32,
    /// Number of rows confirmed by the broker.
    pub published: u32,
    /// Number of rows rescheduled after a failure.
    pub rescheduled: u32,
}

impl OutboxRelay {
    /// Create an outbox relay with an explicit claimer identity and tuning.
    pub fn new(
        repository: Arc<dyn OutboxRepository>,
        publisher: Arc<dyn EventPublisher>,
        claimer: impl Into<String>,
        options: OutboxRelayOptions,
    ) -> Self {
        Self {
            repository,
            publisher,
            claimer: claimer.into(),
            options,
        }
    }

    /// Run until the cancellation token is triggered.
    pub async fn run(self, cancellation: CancellationToken) {
        tracing::info!("outbox relay started");
        loop {
            if cancellation.is_cancelled() {
                break;
            }
            match self.run_once().await {
                Ok(report) if report.claimed > 0 => tracing::debug!(
                    claimed = report.claimed,
                    published = report.published,
                    rescheduled = report.rescheduled,
                    "outbox relay pass completed"
                ),
                Ok(_) => {}
                Err(error) => tracing::error!(%error, "outbox relay pass failed"),
            }
            tokio::select! {
                _ = cancellation.cancelled() => break,
                _ = tokio::time::sleep(self.options.poll_interval) => {}
            }
        }
        tracing::info!("outbox relay stopped");
    }

    /// Claim and publish one batch.
    pub async fn run_once(&self) -> Result<OutboxPassReport, OutboxRelayError> {
        let now = Utc::now();
        let entries = self
            .repository
            .claim_outbox(
                &self.claimer,
                now,
                self.options.claim_ttl_ms,
                self.options.batch_size,
            )
            .await?;
        let mut report = OutboxPassReport {
            claimed: u32::try_from(entries.len()).unwrap_or(u32::MAX),
            ..OutboxPassReport::default()
        };
        for entry in entries {
            if let Err(error) = self.publish_entry(&entry).await {
                let delay = retry_delay(
                    entry.attempts,
                    self.options.retry_base_delay,
                    self.options.retry_max_delay,
                );
                let next_attempt = Utc::now()
                    .checked_add_signed(chrono::Duration::from_std(delay).unwrap_or_default())
                    .unwrap_or_else(Utc::now);
                let message = error.to_string();
                tracing::warn!(
                    message_id = %entry.message_id,
                    event_type = %entry.event_type,
                    attempts = entry.attempts,
                    retry_in_ms = delay.as_millis(),
                    %message,
                    "outbox publish failed; rescheduling"
                );
                if let Err(repo_error) = self
                    .repository
                    .reschedule_outbox(entry.id, next_attempt, &message)
                    .await
                {
                    tracing::error!(
                        %repo_error,
                        message_id = %entry.message_id,
                        "failed to reschedule outbox row; its claim lease will expire and retry"
                    );
                }
                report.rescheduled += 1;
            } else {
                match self
                    .repository
                    .mark_outbox_published(entry.id, Utc::now())
                    .await
                {
                    Ok(()) => report.published += 1,
                    Err(error) => tracing::error!(
                        %error,
                        message_id = %entry.message_id,
                        "broker confirmed publish but marking outbox row failed; delivery may duplicate"
                    ),
                }
            }
        }
        Ok(report)
    }

    async fn publish_entry(&self, entry: &OutboxEntry) -> Result<(), OutboxRelayError> {
        // Validate the stored envelope before asking the broker to persist it.
        let envelope: serde_json::Value = serde_json::from_str(&entry.payload)
            .map_err(|error| OutboxRelayError(format!("invalid stored envelope JSON: {error}")))?;
        let envelope_type = envelope
            .get("type")
            .and_then(serde_json::Value::as_str)
            .ok_or_else(|| OutboxRelayError("stored envelope is missing type".to_string()))?;
        if envelope_type != entry.event_type {
            return Err(OutboxRelayError(
                "stored envelope type does not match its outbox routing key".to_string(),
            ));
        }
        self.publisher
            .publish(&entry.event_type, entry.payload.as_bytes())
            .await
            .map_err(|error| OutboxRelayError(error.to_string()))?;
        tracing::info!(
            message_id = %entry.message_id,
            event_type = %entry.event_type,
            attempts = entry.attempts,
            "outbox event published"
        );
        Ok(())
    }
}

/// Error returned from one relay pass.
#[derive(Debug, thiserror::Error)]
#[error("outbox relay failed: {0}")]
pub struct OutboxRelayError(String);

impl From<insight_domain::ports::RepositoryError> for OutboxRelayError {
    fn from(error: insight_domain::ports::RepositoryError) -> Self {
        Self(error.to_string())
    }
}

fn retry_delay(attempts: u32, base: Duration, max: Duration) -> Duration {
    let exponent = attempts.saturating_sub(1).min(20);
    let multiplier = 1_u128 << exponent;
    let base_ms = base.as_millis();
    let max_ms = max.as_millis();
    let delay_ms = base_ms.saturating_mul(multiplier).min(max_ms);
    Duration::from_millis(u64::try_from(delay_ms).unwrap_or(u64::MAX))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retry_delay_doubles_and_is_bounded() {
        let base = Duration::from_millis(100);
        let max = Duration::from_millis(350);
        assert_eq!(retry_delay(1, base, max), Duration::from_millis(100));
        assert_eq!(retry_delay(2, base, max), Duration::from_millis(200));
        assert_eq!(retry_delay(3, base, max), Duration::from_millis(350));
        assert_eq!(retry_delay(25, base, max), Duration::from_millis(350));
        assert_eq!(retry_delay(0, base, max), Duration::from_millis(100));
    }
}
