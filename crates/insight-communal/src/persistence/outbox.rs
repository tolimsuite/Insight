//! PostgreSQL-backed transactional outbox and idempotent consumer inbox.

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use insight_application::events::{InboxClaim, InboxRepository, OutboxEntry, OutboxRepository};
use insight_domain::ports::RepositoryError;
use sqlx::PgPool;
use uuid::Uuid;

/// PostgreSQL repository for the outbox relay and consumer inbox leases.
#[derive(Debug, Clone)]
pub struct PostgresOutboxRepository {
    pool: PgPool,
}

impl PostgresOutboxRepository {
    /// Create a reliability repository backed by the supplied pool.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[derive(sqlx::FromRow)]
struct OutboxRow {
    id: Uuid,
    message_id: Uuid,
    event_type: String,
    payload: String,
    attempts: i32,
}

fn millis_duration(milliseconds: u64) -> Result<chrono::Duration, RepositoryError> {
    let milliseconds = i64::try_from(milliseconds)
        .map_err(|_| RepositoryError::InvalidData("outbox lease is out of range".to_string()))?;
    Ok(chrono::Duration::milliseconds(milliseconds))
}

#[async_trait]
impl OutboxRepository for PostgresOutboxRepository {
    async fn claim_outbox(
        &self,
        claimer: &str,
        now: DateTime<Utc>,
        claim_ttl_ms: u64,
        limit: u32,
    ) -> Result<Vec<OutboxEntry>, RepositoryError> {
        let claimed_until = now
            .checked_add_signed(millis_duration(claim_ttl_ms)?)
            .ok_or_else(|| {
                RepositoryError::InvalidData("outbox claim time overflow".to_string())
            })?;
        let rows = sqlx::query_as::<_, OutboxRow>(
            "WITH due AS (SELECT id FROM insight_outbox WHERE published_at IS NULL AND available_at <= $3 AND (claimed_until IS NULL OR claimed_until <= $3) ORDER BY available_at ASC, created_at ASC LIMIT $2 FOR UPDATE SKIP LOCKED) UPDATE insight_outbox AS outbox SET claimed_by = $1, claimed_until = $4, attempts = outbox.attempts + 1 FROM due WHERE outbox.id = due.id RETURNING outbox.id, outbox.message_id, outbox.event_type, outbox.payload, outbox.attempts",
        )
        .bind(claimer)
        .bind(i64::from(limit))
        .bind(now)
        .bind(claimed_until)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| RepositoryError::Unavailable(Box::new(error)))?;
        let mut entries = Vec::with_capacity(rows.len());
        for row in rows {
            let attempts = u32::try_from(row.attempts).map_err(|_| {
                RepositoryError::InvalidData("negative outbox attempts".to_string())
            })?;
            entries.push(OutboxEntry {
                id: row.id,
                message_id: row.message_id,
                event_type: row.event_type,
                payload: row.payload,
                attempts,
            });
        }
        Ok(entries)
    }

    async fn mark_outbox_published(
        &self,
        id: Uuid,
        published_at: DateTime<Utc>,
    ) -> Result<(), RepositoryError> {
        sqlx::query(
            "UPDATE insight_outbox SET published_at = $2, claimed_by = NULL, claimed_until = NULL, last_error = NULL WHERE id = $1 AND published_at IS NULL",
        )
        .bind(id)
        .bind(published_at)
        .execute(&self.pool)
        .await
        .map_err(|error| RepositoryError::Unavailable(Box::new(error)))?;
        Ok(())
    }

    async fn reschedule_outbox(
        &self,
        id: Uuid,
        available_at: DateTime<Utc>,
        last_error: &str,
    ) -> Result<(), RepositoryError> {
        sqlx::query(
            "UPDATE insight_outbox SET available_at = $2, claimed_by = NULL, claimed_until = NULL, last_error = $3 WHERE id = $1 AND published_at IS NULL",
        )
        .bind(id)
        .bind(available_at)
        .bind(last_error)
        .execute(&self.pool)
        .await
        .map_err(|error| RepositoryError::Unavailable(Box::new(error)))?;
        Ok(())
    }
}

#[async_trait]
impl InboxRepository for PostgresOutboxRepository {
    async fn claim_message(
        &self,
        consumer: &str,
        message_id: Uuid,
        now: DateTime<Utc>,
        lease_secs: u64,
    ) -> Result<InboxClaim, RepositoryError> {
        let lease_secs = i64::try_from(lease_secs)
            .map_err(|_| RepositoryError::InvalidData("inbox lease is out of range".to_string()))?;
        let stale_before = now
            .checked_sub_signed(chrono::Duration::seconds(lease_secs))
            .ok_or_else(|| RepositoryError::InvalidData("inbox lease time overflow".to_string()))?;
        let state = sqlx::query_scalar::<_, String>(
            "WITH inserted AS (INSERT INTO insight_consumer_inbox (consumer_name, message_id, claimed_at, completed_at) VALUES ($1, $2, $3, NULL) ON CONFLICT (consumer_name, message_id) DO NOTHING RETURNING 1), updated AS (UPDATE insight_consumer_inbox SET claimed_at = $3 WHERE consumer_name = $1 AND message_id = $2 AND completed_at IS NULL AND claimed_at <= $4 RETURNING 1) SELECT CASE WHEN EXISTS (SELECT 1 FROM inserted) OR EXISTS (SELECT 1 FROM updated) THEN 'claimed' WHEN EXISTS (SELECT 1 FROM insight_consumer_inbox WHERE consumer_name = $1 AND message_id = $2 AND completed_at IS NOT NULL) THEN 'completed' ELSE 'in_progress' END",
        )
        .bind(consumer)
        .bind(message_id)
        .bind(now)
        .bind(stale_before)
        .fetch_one(&self.pool)
        .await
        .map_err(|error| RepositoryError::Unavailable(Box::new(error)))?;
        match state.as_str() {
            "claimed" => Ok(InboxClaim::Claimed),
            "completed" => Ok(InboxClaim::AlreadyCompleted),
            "in_progress" => Ok(InboxClaim::InProgress),
            other => Err(RepositoryError::InvalidData(format!(
                "unexpected inbox claim state: {other}"
            ))),
        }
    }

    async fn complete_message(
        &self,
        consumer: &str,
        message_id: Uuid,
    ) -> Result<(), RepositoryError> {
        sqlx::query(
            "UPDATE insight_consumer_inbox SET completed_at = CURRENT_TIMESTAMP WHERE consumer_name = $1 AND message_id = $2 AND completed_at IS NULL",
        )
        .bind(consumer)
        .bind(message_id)
        .execute(&self.pool)
        .await
        .map_err(|error| RepositoryError::Unavailable(Box::new(error)))?;
        Ok(())
    }

    async fn release_message(
        &self,
        consumer: &str,
        message_id: Uuid,
    ) -> Result<(), RepositoryError> {
        sqlx::query(
            "DELETE FROM insight_consumer_inbox WHERE consumer_name = $1 AND message_id = $2 AND completed_at IS NULL",
        )
        .bind(consumer)
        .bind(message_id)
        .execute(&self.pool)
        .await
        .map_err(|error| RepositoryError::Unavailable(Box::new(error)))?;
        Ok(())
    }
}
