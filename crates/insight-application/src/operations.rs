//! Read and replay tooling for reliable event delivery.

use std::sync::Arc;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use insight_domain::ports::RepositoryError;
use thiserror::Error;
use uuid::Uuid;

use crate::targets::PageRequest;

/// Counts for the outbox table at a point in time.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct OutboxStats {
    /// Unpublished rows that are due and unclaimed.
    pub pending: u64,
    /// Unpublished rows waiting for their backoff time.
    pub scheduled: u64,
    /// Unpublished rows currently owned by a relay claim lease.
    pub claimed: u64,
    /// Rows marked published.
    pub published: u64,
}

/// One outbox row shown to an operator.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutboxRecord {
    /// Outbox row identifier.
    pub id: Uuid,
    /// Envelope message identifier.
    pub message_id: Uuid,
    /// Domain idempotency key.
    pub dedup_key: String,
    /// Event type and routing key.
    pub event_type: String,
    /// Number of publish claims attempted.
    pub attempts: u32,
    /// Earliest time the row may be claimed.
    pub available_at: DateTime<Utc>,
    /// Current claim owner, if any.
    pub claimed_by: Option<String>,
    /// Current claim lease expiry, if any.
    pub claimed_until: Option<DateTime<Utc>>,
    /// Last publish or validation failure, if any.
    pub last_error: Option<String>,
    /// When the broker-confirmed row was marked published.
    pub published_at: Option<DateTime<Utc>>,
    /// When the row was created.
    pub created_at: DateTime<Utc>,
}

/// Counts for the consumer inbox at a point in time.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct InboxStats {
    /// Claims that are not completed yet.
    pub in_progress: u64,
    /// Messages marked completed by a consumer.
    pub completed: u64,
}

/// One consumer inbox row shown to an operator.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InboxRecord {
    /// Stable consumer name.
    pub consumer_name: String,
    /// Envelope message identifier.
    pub message_id: Uuid,
    /// When the current claim was taken.
    pub claimed_at: DateTime<Utc>,
    /// When processing completed, if it did.
    pub completed_at: Option<DateTime<Utc>>,
}

/// One page of event-delivery operations data.
#[derive(Debug, Clone)]
pub struct OperationsPage<T> {
    /// Rows on this page.
    pub items: Vec<T>,
    /// Total number of rows.
    pub total: u64,
    /// One-based page number.
    pub page: u32,
    /// Requested page size.
    pub size: u32,
}

/// Persistence queries for event-delivery operators.
#[async_trait]
pub trait EventOperationsRepository: Send + Sync {
    /// Count outbox rows by delivery state.
    async fn outbox_stats(&self, now: DateTime<Utc>) -> Result<OutboxStats, RepositoryError>;

    /// Count all outbox rows.
    async fn count_outbox(&self) -> Result<u64, RepositoryError>;

    /// List outbox rows newest first.
    async fn list_outbox(
        &self,
        limit: u32,
        offset: u64,
    ) -> Result<Vec<OutboxRecord>, RepositoryError>;

    /// Count inbox rows by completion state.
    async fn inbox_stats(&self) -> Result<InboxStats, RepositoryError>;

    /// Count all inbox rows.
    async fn count_inbox(&self) -> Result<u64, RepositoryError>;

    /// List inbox rows most recently claimed first.
    async fn list_inbox(
        &self,
        limit: u32,
        offset: u64,
    ) -> Result<Vec<InboxRecord>, RepositoryError>;
}

/// One dead-letter message visible to an operator.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeadLetterView {
    /// Envelope message id when the payload is a valid event envelope.
    pub message_id: Option<Uuid>,
    /// Envelope event type when the payload is a valid event envelope.
    pub event_type: Option<String>,
    /// Retry counter carried by the dead-letter headers.
    pub retry_count: u32,
    /// Whether RabbitMQ marked the delivery as redelivered.
    pub redelivered: bool,
    /// Raw payload rendered as UTF-8 for inspection.
    pub payload: String,
}

/// Outcome counts of a bounded dead-letter replay.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ReplayReport {
    /// Messages confirmed back onto the main exchange and acked from the DLQ.
    pub replayed: u32,
    /// Invalid messages left in the dead-letter queue.
    pub skipped: u32,
}

/// Dead-letter inspection and replay transport.
#[async_trait]
pub trait DeadLetterOperations: Send + Sync {
    /// Inspect up to `limit` dead letters without removing them.
    async fn list_dead_letters(
        &self,
        limit: u16,
    ) -> Result<Vec<DeadLetterView>, EventOperationsError>;

    /// Replay up to `limit` valid dead letters through confirmed publishing.
    async fn replay_dead_letters(&self, limit: u16) -> Result<ReplayReport, EventOperationsError>;
}

/// Errors returned by event-delivery operations.
#[derive(Debug, Error)]
pub enum EventOperationsError {
    /// PostgreSQL could not read delivery state.
    #[error(transparent)]
    Repository(#[from] RepositoryError),
    /// No message broker is configured for dead-letter operations.
    #[error("event broker is not configured")]
    BrokerUnavailable,
    /// The message broker failed an inspection or replay operation.
    #[error("event broker operation failed: {0}")]
    Broker(String),
}

/// Operator-facing event-delivery queries and dead-letter replay.
#[derive(Clone)]
pub struct EventOperationsService {
    repository: Arc<dyn EventOperationsRepository>,
    dead_letters: Option<Arc<dyn DeadLetterOperations>>,
}

impl EventOperationsService {
    /// Build the operations service with an optional dead-letter transport.
    pub fn new(
        repository: Arc<dyn EventOperationsRepository>,
        dead_letters: Option<Arc<dyn DeadLetterOperations>>,
    ) -> Self {
        Self {
            repository,
            dead_letters,
        }
    }

    /// Read outbox counts plus one page of recent rows.
    pub async fn outbox(
        &self,
        page: PageRequest,
        now: DateTime<Utc>,
    ) -> Result<(OutboxStats, OperationsPage<OutboxRecord>), EventOperationsError> {
        let stats = self.repository.outbox_stats(now).await?;
        let total = self.repository.count_outbox().await?;
        let items = self
            .repository
            .list_outbox(page.size(), page.offset())
            .await?;
        Ok((
            stats,
            OperationsPage {
                items,
                total,
                page: page.page(),
                size: page.size(),
            },
        ))
    }

    /// Read inbox counts plus one page of recent rows.
    pub async fn inbox(
        &self,
        page: PageRequest,
    ) -> Result<(InboxStats, OperationsPage<InboxRecord>), EventOperationsError> {
        let stats = self.repository.inbox_stats().await?;
        let total = self.repository.count_inbox().await?;
        let items = self
            .repository
            .list_inbox(page.size(), page.offset())
            .await?;
        Ok((
            stats,
            OperationsPage {
                items,
                total,
                page: page.page(),
                size: page.size(),
            },
        ))
    }

    /// Inspect dead letters without removing them.
    pub async fn dead_letters(
        &self,
        limit: u16,
    ) -> Result<Vec<DeadLetterView>, EventOperationsError> {
        self.dead_letter_transport()?.list_dead_letters(limit).await
    }

    /// Replay valid dead letters back onto the main exchange.
    pub async fn replay_dead_letters(
        &self,
        limit: u16,
    ) -> Result<ReplayReport, EventOperationsError> {
        self.dead_letter_transport()?
            .replay_dead_letters(limit)
            .await
    }

    fn dead_letter_transport(
        &self,
    ) -> Result<&Arc<dyn DeadLetterOperations>, EventOperationsError> {
        self.dead_letters
            .as_ref()
            .ok_or(EventOperationsError::BrokerUnavailable)
    }
}
