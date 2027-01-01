//! Notification orchestration: event log, filtered fan-out, retries, and
//! per-channel circuit breaking.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use insight_domain::notification::{
    DeliveryAttempt, DeliveryStatus, NotificationChannel, NotificationEvent, NotificationLanguage,
    NotificationStats, channel_accepts_event,
};
use insight_domain::ports::RepositoryError;
use thiserror::Error;
use tracing::{debug, warn};
use uuid::Uuid;

use super::circuit::{CircuitBreaker, CircuitState};
use super::retry::RetryPolicy;

/// Safe persistence port used by the notification service.
#[async_trait]
pub trait NotificationRepository: Send + Sync {
    /// List all configured channels in stable order.
    async fn list_channels(&self) -> Result<Vec<NotificationChannel>, RepositoryError>;

    /// Find one channel by identifier.
    async fn find_channel(&self, id: Uuid) -> Result<Option<NotificationChannel>, RepositoryError>;

    /// Insert or update one channel.
    async fn upsert_channel(&self, channel: &NotificationChannel) -> Result<(), RepositoryError>;

    /// Delete one channel; returns whether it existed.
    async fn delete_channel(&self, id: Uuid) -> Result<bool, RepositoryError>;

    /// Append one event to the event log.
    async fn insert_event(&self, event: &NotificationEvent) -> Result<(), RepositoryError>;

    /// Find one event by identifier.
    async fn find_event(&self, id: Uuid) -> Result<Option<NotificationEvent>, RepositoryError>;

    /// List events, newest first.
    async fn list_events(
        &self,
        limit: u32,
        offset: u64,
    ) -> Result<Vec<NotificationEvent>, RepositoryError>;

    /// Count all logged events.
    async fn count_events(&self) -> Result<u64, RepositoryError>;

    /// Insert one pending delivery record.
    async fn insert_delivery(&self, delivery: &DeliveryAttempt) -> Result<(), RepositoryError>;

    /// Update an existing delivery record.
    async fn update_delivery(&self, delivery: &DeliveryAttempt) -> Result<(), RepositoryError>;

    /// List pending deliveries whose next attempt is due at or before `now`.
    async fn list_due_deliveries(
        &self,
        now: DateTime<Utc>,
        limit: u32,
    ) -> Result<Vec<DeliveryAttempt>, RepositoryError>;

    /// List deliveries ordered newest first, optionally filtered by event.
    async fn list_deliveries(
        &self,
        event_id: Option<Uuid>,
        limit: u32,
        offset: u64,
    ) -> Result<Vec<DeliveryAttempt>, RepositoryError>;

    /// Count deliveries, optionally filtered by event.
    async fn count_deliveries(&self, event_id: Option<Uuid>) -> Result<u64, RepositoryError>;

    /// Load aggregate notification counters.
    async fn load_stats(&self) -> Result<NotificationStats, RepositoryError>;

    /// Atomically add counter deltas.
    async fn add_stats(&self, delta: &NotificationStats) -> Result<(), RepositoryError>;
}

/// Adapter that delivers one rendered event to one channel.
///
/// Implementations must return short, secret-free error strings because errors
/// are persisted on delivery records and may be shown in the admin console.
#[async_trait]
pub trait ChannelSender: Send + Sync {
    /// Deliver `event` to `channel` in `language`.
    async fn send(
        &self,
        channel: &NotificationChannel,
        event: &NotificationEvent,
        language: NotificationLanguage,
    ) -> Result<(), String>;
}

/// Dispatch policy shared by every channel.
#[derive(Debug, Clone)]
pub struct NotificationDispatchConfig {
    /// Bounded exponential retry policy.
    pub retry: RetryPolicy,
    /// Consecutive failures before a channel circuit opens.
    pub circuit_failure_threshold: u32,
    /// How long an open circuit stays open before a half-open trial.
    pub circuit_cooldown: Duration,
    /// Default language used by channels set to `auto`.
    pub server_language: NotificationLanguage,
}

impl Default for NotificationDispatchConfig {
    fn default() -> Self {
        Self {
            retry: RetryPolicy::default(),
            circuit_failure_threshold: 5,
            circuit_cooldown: Duration::from_secs(30),
            server_language: NotificationLanguage::En,
        }
    }
}

/// Errors returned by notification use cases.
#[derive(Debug, Error)]
pub enum NotificationError {
    /// Persistence failed.
    #[error(transparent)]
    Repository(#[from] RepositoryError),
    /// The requested channel does not exist.
    #[error("notification channel not found")]
    ChannelNotFound,
    /// The requested channel is disabled.
    #[error("notification channel is disabled")]
    ChannelDisabled,
    /// The supplied channel kind and configuration disagree.
    #[error("invalid notification channel: {0}")]
    InvalidChannel(String),
    /// A channel test delivery failed.
    #[error("notification delivery failed: {0}")]
    DeliveryFailed(String),
}

/// Result of logging an event and scheduling its deliveries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnqueueOutcome {
    /// Logged event identifier.
    pub event_id: Uuid,
    /// Pending deliveries created for matching channels.
    pub deliveries: Vec<DeliveryAttempt>,
    /// True when no enabled subscribed channel accepted the event.
    pub dropped: bool,
}

/// Counters describing one dispatch pass.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DispatchSummary {
    /// Newly queued deliveries in this pass.
    pub queued: u32,
    /// Deliveries that succeeded.
    pub delivered: u32,
    /// Deliveries that exhausted retries or failed permanently.
    pub failed: u32,
    /// Deliveries scheduled for a later retry attempt.
    pub retrying: u32,
    /// Deliveries or events dropped without sending.
    pub dropped: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AttemptOutcome {
    Delivered,
    Retrying,
    Failed,
    Dropped,
}

impl DispatchSummary {
    fn record(&mut self, outcome: AttemptOutcome) {
        match outcome {
            AttemptOutcome::Delivered => self.delivered = self.delivered.saturating_add(1),
            AttemptOutcome::Retrying => self.retrying = self.retrying.saturating_add(1),
            AttemptOutcome::Failed => self.failed = self.failed.saturating_add(1),
            AttemptOutcome::Dropped => self.dropped = self.dropped.saturating_add(1),
        }
    }
}

/// Notification dispatcher with event logging, filtering, retries, and
/// per-channel circuit breakers.
pub struct NotificationService {
    repository: Arc<dyn NotificationRepository>,
    sender: Arc<dyn ChannelSender>,
    config: NotificationDispatchConfig,
    breakers: Mutex<HashMap<Uuid, CircuitBreaker>>,
}

impl NotificationService {
    /// Create a notification service.
    pub fn new(
        repository: Arc<dyn NotificationRepository>,
        sender: Arc<dyn ChannelSender>,
        config: NotificationDispatchConfig,
    ) -> Self {
        Self {
            repository,
            sender,
            config,
            breakers: Mutex::new(HashMap::new()),
        }
    }

    /// Create a notification service with the default dispatch policy.
    pub fn with_default_config(
        repository: Arc<dyn NotificationRepository>,
        sender: Arc<dyn ChannelSender>,
    ) -> Self {
        Self::new(repository, sender, NotificationDispatchConfig::default())
    }

    /// Active dispatch policy.
    pub fn config(&self) -> &NotificationDispatchConfig {
        &self.config
    }

    /// Log an event and create pending deliveries for every accepted channel.
    ///
    /// Priority and subscription filters are applied here; an event that
    /// matches no channel increments the dropped counter.
    pub async fn enqueue(
        &self,
        event: &NotificationEvent,
        now: DateTime<Utc>,
    ) -> Result<EnqueueOutcome, NotificationError> {
        self.repository.insert_event(event).await?;
        self.repository
            .add_stats(&NotificationStats::queued())
            .await?;

        let channels = self.repository.list_channels().await?;
        let mut deliveries = Vec::new();
        for channel in channels {
            if !channel_accepts_event(&channel, event) {
                continue;
            }
            let attempt = DeliveryAttempt::pending(event.id, channel.id, now);
            self.repository.insert_delivery(&attempt).await?;
            deliveries.push(attempt);
        }
        let dropped = deliveries.is_empty();
        if dropped {
            self.repository
                .add_stats(&NotificationStats::dropped())
                .await?;
        }
        debug!(
            event_id = %event.id,
            kind = event.kind.as_str(),
            priority = event.priority.as_int(),
            deliveries = deliveries.len(),
            dropped,
            "notification event enqueued"
        );
        Ok(EnqueueOutcome {
            event_id: event.id,
            deliveries,
            dropped,
        })
    }

    /// Log an event and immediately attempt its first delivery pass.
    ///
    /// Failures are scheduled for later retries according to the configured
    /// bounded backoff policy; call [`Self::dispatch_pending`] periodically to
    /// process retries.
    pub async fn publish(
        &self,
        event: NotificationEvent,
        now: DateTime<Utc>,
    ) -> Result<DispatchSummary, NotificationError> {
        let outcome = self.enqueue(&event, now).await?;
        let mut summary = DispatchSummary {
            queued: u32::try_from(outcome.deliveries.len()).unwrap_or(u32::MAX),
            dropped: u32::from(outcome.dropped),
            ..DispatchSummary::default()
        };
        for delivery in outcome.deliveries {
            let outcome = self.deliver_attempt(delivery, &event, now).await?;
            summary.record(outcome);
        }
        Ok(summary)
    }

    /// Alias for [`Self::publish`] for callers that treat the service as a
    /// dispatcher.
    pub async fn dispatch_event(
        &self,
        event: NotificationEvent,
        now: DateTime<Utc>,
    ) -> Result<DispatchSummary, NotificationError> {
        self.publish(event, now).await
    }

    /// Attempt every pending delivery whose next attempt is due at `now`.
    pub async fn dispatch_pending(
        &self,
        now: DateTime<Utc>,
        limit: u32,
    ) -> Result<DispatchSummary, NotificationError> {
        let due = self
            .repository
            .list_due_deliveries(now, limit.max(1))
            .await?;
        let mut summary = DispatchSummary::default();
        for delivery in due {
            let Some(event) = self.repository.find_event(delivery.event_id).await? else {
                let outcome = self
                    .drop_attempt(delivery, now, "notification event not found")
                    .await?;
                summary.record(outcome);
                continue;
            };
            let outcome = self.deliver_attempt(delivery, &event, now).await?;
            summary.record(outcome);
        }
        Ok(summary)
    }

    /// Send a Normal-priority test event directly to one channel.
    ///
    /// The test bypasses minimum-priority, subscription, retry, and circuit
    /// breaker filtering, but a disabled channel is rejected.
    pub async fn test_channel(
        &self,
        channel_id: Uuid,
        now: DateTime<Utc>,
    ) -> Result<DeliveryAttempt, NotificationError> {
        let channel = self
            .repository
            .find_channel(channel_id)
            .await?
            .ok_or(NotificationError::ChannelNotFound)?;
        if !channel.enabled {
            return Err(NotificationError::ChannelDisabled);
        }
        let language = channel.resolved_language(self.config.server_language);
        let event = NotificationEvent::test(language, now);

        self.repository.insert_event(&event).await?;
        self.repository
            .add_stats(&NotificationStats::queued())
            .await?;
        let mut attempt = DeliveryAttempt::pending(event.id, channel.id, now);
        self.repository.insert_delivery(&attempt).await?;
        attempt.attempts = 1;
        attempt.updated_at = now;
        match self.sender.send(&channel, &event, language).await {
            Ok(()) => {
                attempt.status = DeliveryStatus::Delivered;
                attempt.delivered_at = Some(now);
                attempt.next_attempt_at = None;
                attempt.last_error = None;
                self.repository.update_delivery(&attempt).await?;
                self.repository
                    .add_stats(&NotificationStats::delivered())
                    .await?;
                debug!(channel_id = %channel.id, event_id = %event.id, "notification channel test delivered");
                Ok(attempt)
            }
            Err(error) => {
                let safe = sanitize_error(&error);
                attempt.status = DeliveryStatus::Failed;
                attempt.next_attempt_at = None;
                attempt.last_error = Some(safe.clone());
                self.repository.update_delivery(&attempt).await?;
                self.repository
                    .add_stats(&NotificationStats::failed())
                    .await?;
                warn!(channel_id = %channel.id, event_id = %event.id, "notification channel test failed");
                Err(NotificationError::DeliveryFailed(safe))
            }
        }
    }

    async fn deliver_attempt(
        &self,
        mut attempt: DeliveryAttempt,
        event: &NotificationEvent,
        now: DateTime<Utc>,
    ) -> Result<AttemptOutcome, NotificationError> {
        let Some(channel) = self.repository.find_channel(attempt.channel_id).await? else {
            return self
                .drop_attempt(attempt, now, "notification channel not found")
                .await;
        };
        if !channel.enabled {
            return self
                .drop_attempt(attempt, now, "notification channel is disabled")
                .await;
        }

        let allowed = {
            let mut breakers = self.breakers();
            let breaker = breakers.entry(channel.id).or_insert_with(|| {
                CircuitBreaker::new(
                    self.config.circuit_failure_threshold,
                    self.config.circuit_cooldown,
                )
            });
            breaker.allow(now)
        };
        if !allowed {
            let retry_at = {
                let breakers = self.breakers();
                breakers.get(&channel.id).and_then(|b| b.retry_at(now))
            };
            let next = retry_at.unwrap_or_else(|| now + chrono::Duration::seconds(1));
            attempt.next_attempt_at = Some(next);
            attempt.updated_at = now;
            self.repository.update_delivery(&attempt).await?;
            debug!(
                channel_id = %channel.id,
                event_id = %event.id,
                "notification delivery deferred by open circuit"
            );
            return Ok(AttemptOutcome::Retrying);
        }

        attempt.attempts = attempt.attempts.saturating_add(1);
        attempt.updated_at = now;
        let language = channel.resolved_language(self.config.server_language);
        let result = self.sender.send(&channel, event, language).await;
        {
            let mut breakers = self.breakers();
            let breaker = breakers.entry(channel.id).or_insert_with(|| {
                CircuitBreaker::new(
                    self.config.circuit_failure_threshold,
                    self.config.circuit_cooldown,
                )
            });
            match &result {
                Ok(()) => breaker.record_success(now),
                Err(_) => breaker.record_failure(now),
            }
        }

        match result {
            Ok(()) => {
                attempt.status = DeliveryStatus::Delivered;
                attempt.delivered_at = Some(now);
                attempt.next_attempt_at = None;
                attempt.last_error = None;
                self.repository.update_delivery(&attempt).await?;
                self.repository
                    .add_stats(&NotificationStats::delivered())
                    .await?;
                debug!(
                    channel_id = %channel.id,
                    event_id = %event.id,
                    attempts = attempt.attempts,
                    "notification delivered"
                );
                Ok(AttemptOutcome::Delivered)
            }
            Err(error) => {
                let safe = sanitize_error(&error);
                attempt.last_error = Some(safe);
                attempt.updated_at = now;
                match self.config.retry.next_attempt_at(attempt.attempts, now) {
                    Some(next) => {
                        attempt.status = DeliveryStatus::Pending;
                        attempt.next_attempt_at = Some(next);
                        self.repository.update_delivery(&attempt).await?;
                        debug!(
                            channel_id = %channel.id,
                            event_id = %event.id,
                            attempts = attempt.attempts,
                            "notification delivery failed; retry scheduled"
                        );
                        Ok(AttemptOutcome::Retrying)
                    }
                    None => {
                        attempt.status = DeliveryStatus::Failed;
                        attempt.next_attempt_at = None;
                        self.repository.update_delivery(&attempt).await?;
                        self.repository
                            .add_stats(&NotificationStats::failed())
                            .await?;
                        warn!(
                            channel_id = %channel.id,
                            event_id = %event.id,
                            attempts = attempt.attempts,
                            "notification delivery failed permanently"
                        );
                        Ok(AttemptOutcome::Failed)
                    }
                }
            }
        }
    }

    async fn drop_attempt(
        &self,
        mut attempt: DeliveryAttempt,
        now: DateTime<Utc>,
        reason: &str,
    ) -> Result<AttemptOutcome, NotificationError> {
        attempt.status = DeliveryStatus::Dropped;
        attempt.last_error = Some(reason.to_string());
        attempt.next_attempt_at = None;
        attempt.updated_at = now;
        self.repository.update_delivery(&attempt).await?;
        self.repository
            .add_stats(&NotificationStats::dropped())
            .await?;
        Ok(AttemptOutcome::Dropped)
    }

    fn breakers(&self) -> MutexGuard<'_, HashMap<Uuid, CircuitBreaker>> {
        self.breakers
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Current circuit state for a channel, defaulting to closed.
    pub fn circuit_state(&self, channel_id: Uuid) -> CircuitState {
        self.breakers()
            .get(&channel_id)
            .map_or(CircuitState::Closed, CircuitBreaker::state)
    }

    /// List configured channels.
    pub async fn list_channels(&self) -> Result<Vec<NotificationChannel>, NotificationError> {
        Ok(self.repository.list_channels().await?)
    }

    /// Find one configured channel.
    pub async fn find_channel(
        &self,
        id: Uuid,
    ) -> Result<Option<NotificationChannel>, NotificationError> {
        Ok(self.repository.find_channel(id).await?)
    }

    /// Insert or update a channel after checking its kind matches its config.
    pub async fn upsert_channel(
        &self,
        channel: &NotificationChannel,
    ) -> Result<(), NotificationError> {
        if channel.kind != channel.config.kind() {
            return Err(NotificationError::InvalidChannel(
                "channel kind does not match its configuration".to_string(),
            ));
        }
        Ok(self.repository.upsert_channel(channel).await?)
    }

    /// Delete a channel.
    pub async fn delete_channel(&self, id: Uuid) -> Result<bool, NotificationError> {
        Ok(self.repository.delete_channel(id).await?)
    }

    /// List logged events, newest first.
    pub async fn list_events(
        &self,
        limit: u32,
        offset: u64,
    ) -> Result<Vec<NotificationEvent>, NotificationError> {
        Ok(self.repository.list_events(limit, offset).await?)
    }

    /// Find one logged event.
    pub async fn find_event(
        &self,
        id: Uuid,
    ) -> Result<Option<NotificationEvent>, NotificationError> {
        Ok(self.repository.find_event(id).await?)
    }

    /// List delivery records, newest first.
    pub async fn list_deliveries(
        &self,
        event_id: Option<Uuid>,
        limit: u32,
        offset: u64,
    ) -> Result<Vec<DeliveryAttempt>, NotificationError> {
        Ok(self
            .repository
            .list_deliveries(event_id, limit, offset)
            .await?)
    }

    /// Load aggregate notification counters.
    pub async fn stats(&self) -> Result<NotificationStats, NotificationError> {
        Ok(self.repository.load_stats().await?)
    }
}

fn sanitize_error(error: &str) -> String {
    let normalized: String = error
        .chars()
        .map(|character| {
            if character.is_control() {
                ' '
            } else {
                character
            }
        })
        .collect();
    let trimmed = normalized.trim();
    if trimmed.is_empty() {
        return "delivery failed".to_string();
    }
    const MAX_ERROR_CHARS: usize = 500;
    if trimmed.chars().count() > MAX_ERROR_CHARS {
        let mut truncated: String = trimmed.chars().take(MAX_ERROR_CHARS - 1).collect();
        truncated.push('…');
        truncated
    } else {
        trimmed.to_string()
    }
}
