//! PostgreSQL persistence for notification channels, events, deliveries, and stats.

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use insight_application::notification::NotificationRepository;
use insight_domain::notification::{
    ChannelLanguage, DeliveryAttempt, DeliveryStatus, NotificationCategory, NotificationChannel,
    NotificationChannelConfig, NotificationChannelKind, NotificationEvent, NotificationEventKind,
    NotificationLanguage, NotificationPriority, NotificationStats, NotificationSubscriptions,
};
use insight_domain::ports::RepositoryError;
use serde_json::Value;
use sqlx::PgPool;
use uuid::Uuid;

/// PostgreSQL-backed notification repository.
#[derive(Debug, Clone)]
pub struct PostgresNotificationRepository {
    pool: PgPool,
}

impl PostgresNotificationRepository {
    /// Create a notification repository backed by the supplied pool.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[derive(sqlx::FromRow)]
struct ChannelRow {
    id: Uuid,
    name: String,
    kind: String,
    enabled: bool,
    min_priority: i16,
    language: String,
    config: Value,
    subscriptions: Value,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
}

#[derive(sqlx::FromRow)]
struct EventRow {
    id: Uuid,
    kind: String,
    priority: i16,
    category: String,
    title: String,
    body: String,
    language: String,
    occurred_at: DateTime<Utc>,
    data: Value,
}

#[derive(sqlx::FromRow)]
struct DeliveryRow {
    id: Uuid,
    event_id: Uuid,
    channel_id: Uuid,
    status: String,
    attempts: i32,
    last_error: Option<String>,
    next_attempt_at: Option<DateTime<Utc>>,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
    delivered_at: Option<DateTime<Utc>>,
}

#[derive(sqlx::FromRow)]
struct StatsRow {
    queued: i64,
    delivered: i64,
    failed: i64,
    dropped: i64,
}

fn invalid(message: &str) -> RepositoryError {
    RepositoryError::InvalidData(message.to_string())
}

fn priority_from_db(value: i16) -> Result<NotificationPriority, RepositoryError> {
    let value = u8::try_from(value).map_err(|_| invalid("notification priority is negative"))?;
    NotificationPriority::from_int(value)
        .ok_or_else(|| invalid("notification priority is outside 0..=10"))
}

fn priority_to_db(priority: NotificationPriority) -> i16 {
    i16::from(priority.as_int())
}

fn attempts_to_db(attempts: u32) -> Result<i32, RepositoryError> {
    i32::try_from(attempts).map_err(|_| invalid("notification attempts are out of range"))
}

fn attempts_from_db(attempts: i32) -> Result<u32, RepositoryError> {
    u32::try_from(attempts).map_err(|_| invalid("notification attempts are negative"))
}

fn count_from_db(value: i64) -> Result<u64, RepositoryError> {
    u64::try_from(value).map_err(|_| invalid("notification counter is negative"))
}

fn delta_to_db(value: u64) -> Result<i64, RepositoryError> {
    i64::try_from(value).map_err(|_| invalid("notification counter is out of range"))
}

fn pagination(limit: u32, offset: u64) -> Result<(i64, i64), RepositoryError> {
    let limit = i64::from(limit);
    let offset = i64::try_from(offset)
        .map_err(|_| invalid("notification pagination offset is out of range"))?;
    Ok((limit, offset))
}

fn channel_from_row(row: ChannelRow) -> Result<NotificationChannel, RepositoryError> {
    let kind = NotificationChannelKind::parse(&row.kind)
        .ok_or_else(|| invalid("notification channel kind is unknown"))?;
    let min_priority = priority_from_db(row.min_priority)?;
    let language = ChannelLanguage::parse(&row.language)
        .ok_or_else(|| invalid("notification channel language is unknown"))?;
    let config: NotificationChannelConfig = serde_json::from_value(row.config)
        .map_err(|_| invalid("notification channel configuration is invalid"))?;
    if config.kind() != kind {
        return Err(invalid(
            "notification channel kind does not match its configuration",
        ));
    }
    let subscriptions: NotificationSubscriptions = serde_json::from_value(row.subscriptions)
        .map_err(|_| invalid("notification channel subscriptions are invalid"))?;
    Ok(NotificationChannel {
        id: row.id,
        name: row.name,
        kind,
        enabled: row.enabled,
        min_priority,
        language,
        config,
        subscriptions,
        created_at: row.created_at,
        updated_at: row.updated_at,
    })
}

fn event_from_row(row: EventRow) -> Result<NotificationEvent, RepositoryError> {
    let priority = priority_from_db(row.priority)?;
    let language = NotificationLanguage::parse(&row.language)
        .ok_or_else(|| invalid("notification event language is unknown"))?;
    Ok(NotificationEvent {
        id: row.id,
        kind: NotificationEventKind::parse(&row.kind),
        priority,
        category: NotificationCategory::parse(&row.category),
        title: row.title,
        body: row.body,
        language,
        occurred_at: row.occurred_at,
        data: row.data,
    })
}

fn delivery_from_row(row: DeliveryRow) -> Result<DeliveryAttempt, RepositoryError> {
    let status = DeliveryStatus::parse(&row.status)
        .ok_or_else(|| invalid("notification delivery status is unknown"))?;
    Ok(DeliveryAttempt {
        id: row.id,
        event_id: row.event_id,
        channel_id: row.channel_id,
        status,
        attempts: attempts_from_db(row.attempts)?,
        last_error: row.last_error,
        next_attempt_at: row.next_attempt_at,
        created_at: row.created_at,
        updated_at: row.updated_at,
        delivered_at: row.delivered_at,
    })
}

fn channel_config_value(config: &NotificationChannelConfig) -> Result<Value, RepositoryError> {
    serde_json::to_value(config)
        .map_err(|_| invalid("notification channel configuration could not be serialized"))
}

fn subscriptions_value(
    subscriptions: &NotificationSubscriptions,
) -> Result<Value, RepositoryError> {
    serde_json::to_value(subscriptions)
        .map_err(|_| invalid("notification channel subscriptions could not be serialized"))
}

const LIST_CHANNELS_SQL: &str = "SELECT id, name, kind, enabled, min_priority, language, config, subscriptions, created_at, updated_at FROM insight_notification_channel ORDER BY created_at ASC, id ASC";
const FIND_CHANNEL_SQL: &str = "SELECT id, name, kind, enabled, min_priority, language, config, subscriptions, created_at, updated_at FROM insight_notification_channel WHERE id = $1";
const FIND_EVENT_SQL: &str = "SELECT id, kind, priority, category, title, body, language, occurred_at, data FROM insight_notification_event WHERE id = $1";
const LIST_EVENTS_SQL: &str = "SELECT id, kind, priority, category, title, body, language, occurred_at, data FROM insight_notification_event ORDER BY occurred_at DESC, id DESC LIMIT $1 OFFSET $2";
const LIST_DUE_DELIVERIES_SQL: &str = "SELECT id, event_id, channel_id, status, attempts, last_error, next_attempt_at, created_at, updated_at, delivered_at FROM insight_notification_delivery WHERE status = 'pending' AND next_attempt_at IS NOT NULL AND next_attempt_at <= $1 ORDER BY next_attempt_at ASC, created_at ASC, id ASC LIMIT $2";
const LIST_DELIVERIES_SQL: &str = "SELECT id, event_id, channel_id, status, attempts, last_error, next_attempt_at, created_at, updated_at, delivered_at FROM insight_notification_delivery WHERE ($1::uuid IS NULL OR event_id = $1) ORDER BY created_at DESC, id DESC LIMIT $2 OFFSET $3";

#[async_trait]
impl NotificationRepository for PostgresNotificationRepository {
    async fn list_channels(&self) -> Result<Vec<NotificationChannel>, RepositoryError> {
        let rows = sqlx::query_as::<_, ChannelRow>(LIST_CHANNELS_SQL)
            .fetch_all(&self.pool)
            .await
            .map_err(|error| RepositoryError::Unavailable(Box::new(error)))?;
        rows.into_iter().map(channel_from_row).collect()
    }

    async fn find_channel(&self, id: Uuid) -> Result<Option<NotificationChannel>, RepositoryError> {
        let row = sqlx::query_as::<_, ChannelRow>(FIND_CHANNEL_SQL)
            .bind(id)
            .fetch_optional(&self.pool)
            .await
            .map_err(|error| RepositoryError::Unavailable(Box::new(error)))?;
        row.map(channel_from_row).transpose()
    }

    async fn upsert_channel(&self, channel: &NotificationChannel) -> Result<(), RepositoryError> {
        let config = channel_config_value(&channel.config)?;
        let subscriptions = subscriptions_value(&channel.subscriptions)?;
        sqlx::query(
            "INSERT INTO insight_notification_channel (id, name, kind, enabled, min_priority, language, config, subscriptions, created_at, updated_at) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10) ON CONFLICT (id) DO UPDATE SET name = EXCLUDED.name, kind = EXCLUDED.kind, enabled = EXCLUDED.enabled, min_priority = EXCLUDED.min_priority, language = EXCLUDED.language, config = EXCLUDED.config, subscriptions = EXCLUDED.subscriptions, updated_at = EXCLUDED.updated_at",
        )
        .bind(channel.id)
        .bind(&channel.name)
        .bind(channel.kind.as_str())
        .bind(channel.enabled)
        .bind(priority_to_db(channel.min_priority))
        .bind(channel.language.as_str())
        .bind(config)
        .bind(subscriptions)
        .bind(channel.created_at)
        .bind(channel.updated_at)
        .execute(&self.pool)
        .await
        .map_err(|error| RepositoryError::Unavailable(Box::new(error)))?;
        Ok(())
    }

    async fn delete_channel(&self, id: Uuid) -> Result<bool, RepositoryError> {
        let result = sqlx::query("DELETE FROM insight_notification_channel WHERE id = $1")
            .bind(id)
            .execute(&self.pool)
            .await
            .map_err(|error| RepositoryError::Unavailable(Box::new(error)))?;
        Ok(result.rows_affected() > 0)
    }

    async fn insert_event(&self, event: &NotificationEvent) -> Result<(), RepositoryError> {
        sqlx::query(
            "INSERT INTO insight_notification_event (id, kind, priority, category, title, body, language, occurred_at, data) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
        )
        .bind(event.id)
        .bind(event.kind.as_str())
        .bind(priority_to_db(event.priority))
        .bind(event.category.as_str())
        .bind(&event.title)
        .bind(&event.body)
        .bind(event.language.as_str())
        .bind(event.occurred_at)
        .bind(&event.data)
        .execute(&self.pool)
        .await
        .map_err(|error| RepositoryError::Unavailable(Box::new(error)))?;
        Ok(())
    }

    async fn find_event(&self, id: Uuid) -> Result<Option<NotificationEvent>, RepositoryError> {
        let row = sqlx::query_as::<_, EventRow>(FIND_EVENT_SQL)
            .bind(id)
            .fetch_optional(&self.pool)
            .await
            .map_err(|error| RepositoryError::Unavailable(Box::new(error)))?;
        row.map(event_from_row).transpose()
    }

    async fn list_events(
        &self,
        limit: u32,
        offset: u64,
    ) -> Result<Vec<NotificationEvent>, RepositoryError> {
        let (limit, offset) = pagination(limit, offset)?;
        let rows = sqlx::query_as::<_, EventRow>(LIST_EVENTS_SQL)
            .bind(limit)
            .bind(offset)
            .fetch_all(&self.pool)
            .await
            .map_err(|error| RepositoryError::Unavailable(Box::new(error)))?;
        rows.into_iter().map(event_from_row).collect()
    }

    async fn count_events(&self) -> Result<u64, RepositoryError> {
        let count = sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM insight_notification_event")
            .fetch_one(&self.pool)
            .await
            .map_err(|error| RepositoryError::Unavailable(Box::new(error)))?;
        count_from_db(count)
    }

    async fn insert_delivery(&self, delivery: &DeliveryAttempt) -> Result<(), RepositoryError> {
        let attempts = attempts_to_db(delivery.attempts)?;
        sqlx::query(
            "INSERT INTO insight_notification_delivery (id, event_id, channel_id, status, attempts, last_error, next_attempt_at, created_at, updated_at, delivered_at) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
        )
        .bind(delivery.id)
        .bind(delivery.event_id)
        .bind(delivery.channel_id)
        .bind(delivery.status.as_str())
        .bind(attempts)
        .bind(&delivery.last_error)
        .bind(delivery.next_attempt_at)
        .bind(delivery.created_at)
        .bind(delivery.updated_at)
        .bind(delivery.delivered_at)
        .execute(&self.pool)
        .await
        .map_err(|error| RepositoryError::Unavailable(Box::new(error)))?;
        Ok(())
    }

    async fn update_delivery(&self, delivery: &DeliveryAttempt) -> Result<(), RepositoryError> {
        let attempts = attempts_to_db(delivery.attempts)?;
        let result = sqlx::query(
            "UPDATE insight_notification_delivery SET status = $2, attempts = $3, last_error = $4, next_attempt_at = $5, updated_at = $6, delivered_at = $7 WHERE id = $1",
        )
        .bind(delivery.id)
        .bind(delivery.status.as_str())
        .bind(attempts)
        .bind(&delivery.last_error)
        .bind(delivery.next_attempt_at)
        .bind(delivery.updated_at)
        .bind(delivery.delivered_at)
        .execute(&self.pool)
        .await
        .map_err(|error| RepositoryError::Unavailable(Box::new(error)))?;
        if result.rows_affected() == 0 {
            return Err(invalid("notification delivery does not exist"));
        }
        Ok(())
    }

    async fn list_due_deliveries(
        &self,
        now: DateTime<Utc>,
        limit: u32,
    ) -> Result<Vec<DeliveryAttempt>, RepositoryError> {
        let rows = sqlx::query_as::<_, DeliveryRow>(LIST_DUE_DELIVERIES_SQL)
            .bind(now)
            .bind(i64::from(limit))
            .fetch_all(&self.pool)
            .await
            .map_err(|error| RepositoryError::Unavailable(Box::new(error)))?;
        rows.into_iter().map(delivery_from_row).collect()
    }

    async fn list_deliveries(
        &self,
        event_id: Option<Uuid>,
        limit: u32,
        offset: u64,
    ) -> Result<Vec<DeliveryAttempt>, RepositoryError> {
        let (limit, offset) = pagination(limit, offset)?;
        let rows = sqlx::query_as::<_, DeliveryRow>(LIST_DELIVERIES_SQL)
            .bind(event_id)
            .bind(limit)
            .bind(offset)
            .fetch_all(&self.pool)
            .await
            .map_err(|error| RepositoryError::Unavailable(Box::new(error)))?;
        rows.into_iter().map(delivery_from_row).collect()
    }

    async fn count_deliveries(&self, event_id: Option<Uuid>) -> Result<u64, RepositoryError> {
        let count = sqlx::query_scalar::<_, i64>(
            "SELECT COUNT(*) FROM insight_notification_delivery WHERE ($1::uuid IS NULL OR event_id = $1)",
        )
        .bind(event_id)
        .fetch_one(&self.pool)
        .await
        .map_err(|error| RepositoryError::Unavailable(Box::new(error)))?;
        count_from_db(count)
    }

    async fn load_stats(&self) -> Result<NotificationStats, RepositoryError> {
        let row = sqlx::query_as::<_, StatsRow>(
            "SELECT queued, delivered, failed, dropped FROM insight_notification_stats WHERE id = 1",
        )
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| RepositoryError::Unavailable(Box::new(error)))?
        .ok_or_else(|| invalid("notification stats row is missing"))?;
        Ok(NotificationStats {
            queued: count_from_db(row.queued)?,
            delivered: count_from_db(row.delivered)?,
            failed: count_from_db(row.failed)?,
            dropped: count_from_db(row.dropped)?,
        })
    }

    async fn add_stats(&self, delta: &NotificationStats) -> Result<(), RepositoryError> {
        sqlx::query(
            "INSERT INTO insight_notification_stats (id, queued, delivered, failed, dropped, updated_at) VALUES (1, $1, $2, $3, $4, now()) ON CONFLICT (id) DO UPDATE SET queued = insight_notification_stats.queued + EXCLUDED.queued, delivered = insight_notification_stats.delivered + EXCLUDED.delivered, failed = insight_notification_stats.failed + EXCLUDED.failed, dropped = insight_notification_stats.dropped + EXCLUDED.dropped, updated_at = now()",
        )
        .bind(delta_to_db(delta.queued)?)
        .bind(delta_to_db(delta.delivered)?)
        .bind(delta_to_db(delta.failed)?)
        .bind(delta_to_db(delta.dropped)?)
        .execute(&self.pool)
        .await
        .map_err(|error| RepositoryError::Unavailable(Box::new(error)))?;
        Ok(())
    }
}
