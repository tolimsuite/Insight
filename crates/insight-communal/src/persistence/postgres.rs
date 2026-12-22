//! PostgreSQL implementations of the domain persistence ports.

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use insight_domain::platform::Platform;
use insight_domain::ports::{MonitoringRepository, RepositoryError, RoomRepository};
use insight_domain::room::MonitorRoom;
use insight_domain::session::LiveSession;
use insight_domain::snapshot::RoomSnapshot;
use sqlx::PgPool;
use uuid::Uuid;

#[derive(Debug, Clone)]
pub struct PostgresRoomRepository {
    pool: PgPool,
}

impl PostgresRoomRepository {
    /// Create a room repository backed by the supplied pool.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[derive(sqlx::FromRow)]
struct RoomRow {
    id: Uuid,
    platform: String,
    platform_room_id: String,
    display_name: Option<String>,
    room_url: Option<String>,
    enabled: bool,
    poll_interval_secs: i32,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
}

fn room_from_row(row: RoomRow) -> Result<MonitorRoom, RepositoryError> {
    let platform = row
        .platform
        .parse::<Platform>()
        .map_err(|error| RepositoryError::InvalidData(error.to_string()))?;
    let poll_interval_secs = u32::try_from(row.poll_interval_secs)
        .map_err(|_| RepositoryError::InvalidData("poll interval is negative".to_string()))?;
    Ok(MonitorRoom {
        id: row.id,
        platform,
        platform_room_id: row.platform_room_id,
        display_name: row.display_name,
        room_url: row.room_url,
        enabled: row.enabled,
        poll_interval_secs,
        created_at: row.created_at,
        updated_at: row.updated_at,
    })
}

fn constraint_is(error: &sqlx::Error, name: &str) -> bool {
    match error {
        sqlx::Error::Database(database_error) => database_error.constraint() == Some(name),
        _ => false,
    }
}

fn map_room_error(error: sqlx::Error) -> RepositoryError {
    if constraint_is(&error, "uq_insight_room_platform_room") {
        RepositoryError::AlreadyExists
    } else {
        RepositoryError::Unavailable(Box::new(error))
    }
}

fn map_monitoring_error(error: sqlx::Error) -> RepositoryError {
    if constraint_is(&error, "uq_insight_live_session_open_room") {
        RepositoryError::LiveSessionAlreadyOpen
    } else {
        RepositoryError::Unavailable(Box::new(error))
    }
}

#[async_trait]
impl RoomRepository for PostgresRoomRepository {
    async fn insert(&self, room: &MonitorRoom) -> Result<(), RepositoryError> {
        sqlx::query(
            "INSERT INTO insight_room (id, platform, platform_room_id, display_name, room_url, enabled, poll_interval_secs, created_at, updated_at) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
        )
        .bind(room.id)
        .bind(room.platform.as_str())
        .bind(&room.platform_room_id)
        .bind(&room.display_name)
        .bind(&room.room_url)
        .bind(room.enabled)
        .bind(i32::try_from(room.poll_interval_secs).expect("validated poll interval fits i32"))
        .bind(room.created_at)
        .bind(room.updated_at)
        .execute(&self.pool)
        .await
        .map_err(map_room_error)?;
        Ok(())
    }

    async fn find_by_id(&self, id: Uuid) -> Result<Option<MonitorRoom>, RepositoryError> {
        let row = sqlx::query_as::<_, RoomRow>(
            "SELECT id, platform, platform_room_id, display_name, room_url, enabled, poll_interval_secs, created_at, updated_at FROM insight_room WHERE id = $1",
        )
            .bind(id)
            .fetch_optional(&self.pool)
            .await
            .map_err(|error| RepositoryError::Unavailable(Box::new(error)))?;
        row.map(room_from_row).transpose()
    }

    async fn list(&self, limit: u32, offset: u64) -> Result<Vec<MonitorRoom>, RepositoryError> {
        let offset = i64::try_from(offset).map_err(|_| {
            RepositoryError::InvalidData("pagination offset is out of range".to_string())
        })?;
        let rows = sqlx::query_as::<_, RoomRow>(
            "SELECT id, platform, platform_room_id, display_name, room_url, enabled, poll_interval_secs, created_at, updated_at FROM insight_room ORDER BY created_at DESC, id DESC LIMIT $1 OFFSET $2",
        )
            .bind(i64::from(limit))
            .bind(offset)
            .fetch_all(&self.pool)
            .await
            .map_err(|error| RepositoryError::Unavailable(Box::new(error)))?;
        rows.into_iter().map(room_from_row).collect()
    }

    async fn list_enabled(&self) -> Result<Vec<MonitorRoom>, RepositoryError> {
        let rows = sqlx::query_as::<_, RoomRow>(
            "SELECT id, platform, platform_room_id, display_name, room_url, enabled, poll_interval_secs, created_at, updated_at FROM insight_room WHERE enabled ORDER BY created_at ASC, id ASC",
        )
            .fetch_all(&self.pool)
            .await
            .map_err(|error| RepositoryError::Unavailable(Box::new(error)))?;
        rows.into_iter().map(room_from_row).collect()
    }

    async fn count(&self) -> Result<u64, RepositoryError> {
        let count = sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM insight_room")
            .fetch_one(&self.pool)
            .await
            .map_err(|error| RepositoryError::Unavailable(Box::new(error)))?;
        u64::try_from(count)
            .map_err(|_| RepositoryError::InvalidData("negative room count".to_string()))
    }

    async fn update(&self, room: &MonitorRoom) -> Result<bool, RepositoryError> {
        let result = sqlx::query(
            "UPDATE insight_room SET display_name = $2, room_url = $3, enabled = $4, poll_interval_secs = $5, updated_at = $6 WHERE id = $1",
        )
        .bind(room.id)
        .bind(&room.display_name)
        .bind(&room.room_url)
        .bind(room.enabled)
        .bind(i32::try_from(room.poll_interval_secs).expect("validated poll interval fits i32"))
        .bind(room.updated_at)
        .execute(&self.pool)
        .await
        .map_err(|error| RepositoryError::Unavailable(Box::new(error)))?;
        Ok(result.rows_affected() > 0)
    }

    async fn delete(&self, id: Uuid) -> Result<bool, RepositoryError> {
        let result = sqlx::query("DELETE FROM insight_room WHERE id = $1")
            .bind(id)
            .execute(&self.pool)
            .await
            .map_err(|error| RepositoryError::Unavailable(Box::new(error)))?;
        Ok(result.rows_affected() > 0)
    }
}

#[derive(Debug, Clone)]
pub struct PostgresMonitoringRepository {
    pool: PgPool,
}

impl PostgresMonitoringRepository {
    /// Create a monitoring repository backed by the supplied pool.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[derive(sqlx::FromRow)]
struct LiveSessionRow {
    id: Uuid,
    room_id: Uuid,
    started_at: DateTime<Utc>,
    last_seen_live_at: DateTime<Utc>,
    ended_at: Option<DateTime<Utc>>,
}

impl From<LiveSessionRow> for LiveSession {
    fn from(row: LiveSessionRow) -> Self {
        Self {
            id: row.id,
            room_id: row.room_id,
            started_at: row.started_at,
            last_seen_live_at: row.last_seen_live_at,
            ended_at: row.ended_at,
        }
    }
}

#[async_trait]
impl MonitoringRepository for PostgresMonitoringRepository {
    async fn find_open_session(
        &self,
        room_id: Uuid,
    ) -> Result<Option<LiveSession>, RepositoryError> {
        let row = sqlx::query_as::<_, LiveSessionRow>(
            "SELECT id, room_id, started_at, last_seen_live_at, ended_at FROM insight_live_session WHERE room_id = $1 AND ended_at IS NULL",
        )
            .bind(room_id)
            .fetch_optional(&self.pool)
            .await
            .map_err(|error| RepositoryError::Unavailable(Box::new(error)))?;
        Ok(row.map(LiveSession::from))
    }

    async fn insert_session(&self, session: &LiveSession) -> Result<(), RepositoryError> {
        sqlx::query(
            "INSERT INTO insight_live_session (id, room_id, started_at, last_seen_live_at, ended_at) VALUES ($1, $2, $3, $4, $5)",
        )
        .bind(session.id)
        .bind(session.room_id)
        .bind(session.started_at)
        .bind(session.last_seen_live_at)
        .bind(session.ended_at)
        .execute(&self.pool)
        .await
        .map_err(map_monitoring_error)?;
        Ok(())
    }

    async fn update_session(&self, session: &LiveSession) -> Result<(), RepositoryError> {
        sqlx::query(
            "UPDATE insight_live_session SET last_seen_live_at = $2, ended_at = $3 WHERE id = $1",
        )
        .bind(session.id)
        .bind(session.last_seen_live_at)
        .bind(session.ended_at)
        .execute(&self.pool)
        .await
        .map_err(|error| RepositoryError::Unavailable(Box::new(error)))?;
        Ok(())
    }

    async fn insert_snapshot(&self, snapshot: &RoomSnapshot) -> Result<(), RepositoryError> {
        sqlx::query(
            "INSERT INTO insight_room_snapshot (id, room_id, live_session_id, captured_at, status, viewer_count) VALUES ($1, $2, $3, $4, $5, $6)",
        )
        .bind(snapshot.id)
        .bind(snapshot.room_id)
        .bind(snapshot.live_session_id)
        .bind(snapshot.captured_at)
        .bind(snapshot.status.as_str())
        .bind(snapshot.viewer_count.map(i64::from))
        .execute(&self.pool)
        .await
        .map_err(|error| RepositoryError::Unavailable(Box::new(error)))?;
        Ok(())
    }
}
