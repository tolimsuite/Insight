//! PostgreSQL implementations of the domain persistence ports.

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use insight_domain::danmaku::DanmakuMessage;
use insight_domain::platform::Platform;
use insight_domain::ports::{
    DanmakuReadRepository, DanmakuRepository, MonitoringReadRepository, MonitoringRepository,
    RecordingReadRepository, RecordingRepository, RepositoryError, RoomRepository,
};
use insight_domain::recording::{
    RecordingRun, RecordingRunStatus, RecordingSegment, RecordingSegmentStatus,
};
use insight_domain::room::MonitorRoom;
use insight_domain::session::{LiveSession, LiveStatus};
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
struct SnapshotRow {
    id: Uuid,
    room_id: Uuid,
    live_session_id: Option<Uuid>,
    captured_at: DateTime<Utc>,
    status: String,
    viewer_count: Option<i64>,
}

fn snapshot_from_row(row: SnapshotRow) -> Result<RoomSnapshot, RepositoryError> {
    let status = match row.status.as_str() {
        "live" => LiveStatus::Live,
        "offline" => LiveStatus::Offline,
        other => {
            return Err(RepositoryError::InvalidData(format!(
                "unknown snapshot status: {other}"
            )));
        }
    };
    let viewer_count = row
        .viewer_count
        .map(|count| {
            u32::try_from(count).map_err(|_| {
                RepositoryError::InvalidData("viewer count is out of range".to_string())
            })
        })
        .transpose()?;
    Ok(RoomSnapshot {
        id: row.id,
        room_id: row.room_id,
        live_session_id: row.live_session_id,
        captured_at: row.captured_at,
        status,
        viewer_count,
    })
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

#[async_trait]
impl MonitoringReadRepository for PostgresMonitoringRepository {
    async fn latest_snapshot(
        &self,
        room_id: Uuid,
    ) -> Result<Option<RoomSnapshot>, RepositoryError> {
        let row = sqlx::query_as::<_, SnapshotRow>(
            "SELECT id, room_id, live_session_id, captured_at, status, viewer_count FROM insight_room_snapshot WHERE room_id = $1 ORDER BY captured_at DESC, id DESC LIMIT 1",
        )
        .bind(room_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| RepositoryError::Unavailable(Box::new(error)))?;
        row.map(snapshot_from_row).transpose()
    }

    async fn list_snapshots(
        &self,
        room_id: Uuid,
        limit: u32,
        offset: u64,
    ) -> Result<Vec<RoomSnapshot>, RepositoryError> {
        let offset = i64::try_from(offset).map_err(|_| {
            RepositoryError::InvalidData("pagination offset is out of range".to_string())
        })?;
        let rows = sqlx::query_as::<_, SnapshotRow>(
            "SELECT id, room_id, live_session_id, captured_at, status, viewer_count FROM insight_room_snapshot WHERE room_id = $1 ORDER BY captured_at DESC, id DESC LIMIT $2 OFFSET $3",
        )
        .bind(room_id)
        .bind(i64::from(limit))
        .bind(offset)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| RepositoryError::Unavailable(Box::new(error)))?;
        rows.into_iter().map(snapshot_from_row).collect()
    }

    async fn count_snapshots(&self, room_id: Uuid) -> Result<u64, RepositoryError> {
        let count = sqlx::query_scalar::<_, i64>(
            "SELECT COUNT(*) FROM insight_room_snapshot WHERE room_id = $1",
        )
        .bind(room_id)
        .fetch_one(&self.pool)
        .await
        .map_err(|error| RepositoryError::Unavailable(Box::new(error)))?;
        u64::try_from(count)
            .map_err(|_| RepositoryError::InvalidData("negative snapshot count".to_string()))
    }

    async fn list_sessions(
        &self,
        room_id: Uuid,
        limit: u32,
        offset: u64,
    ) -> Result<Vec<LiveSession>, RepositoryError> {
        let offset = i64::try_from(offset).map_err(|_| {
            RepositoryError::InvalidData("pagination offset is out of range".to_string())
        })?;
        let rows = sqlx::query_as::<_, LiveSessionRow>(
            "SELECT id, room_id, started_at, last_seen_live_at, ended_at FROM insight_live_session WHERE room_id = $1 ORDER BY started_at DESC, id DESC LIMIT $2 OFFSET $3",
        )
        .bind(room_id)
        .bind(i64::from(limit))
        .bind(offset)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| RepositoryError::Unavailable(Box::new(error)))?;
        Ok(rows.into_iter().map(LiveSession::from).collect())
    }

    async fn count_sessions(&self, room_id: Uuid) -> Result<u64, RepositoryError> {
        let count = sqlx::query_scalar::<_, i64>(
            "SELECT COUNT(*) FROM insight_live_session WHERE room_id = $1",
        )
        .bind(room_id)
        .fetch_one(&self.pool)
        .await
        .map_err(|error| RepositoryError::Unavailable(Box::new(error)))?;
        u64::try_from(count)
            .map_err(|_| RepositoryError::InvalidData("negative session count".to_string()))
    }
}

/// PostgreSQL repository for recording runs and finalized segment metadata.
#[derive(Debug, Clone)]
pub struct PostgresRecordingRepository {
    pool: PgPool,
}

impl PostgresRecordingRepository {
    /// Create a recording repository backed by the supplied pool.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[derive(sqlx::FromRow)]
struct RecordingRunRow {
    id: Uuid,
    room_id: Uuid,
    live_session_id: Uuid,
    status: String,
    started_at: DateTime<Utc>,
    ended_at: Option<DateTime<Utc>>,
    exit_code: Option<i32>,
    failure: Option<String>,
}

#[derive(sqlx::FromRow)]
struct RecordingSegmentRow {
    id: Uuid,
    run_id: Uuid,
    sequence: i32,
    object_key: String,
    bucket: String,
    content_type: String,
    byte_size: Option<i64>,
    sha256: Option<String>,
    started_at: DateTime<Utc>,
    ended_at: DateTime<Utc>,
    status: String,
    failure: Option<String>,
    attempts: i32,
    uploaded_at: Option<DateTime<Utc>>,
}

fn recording_run_from_row(row: RecordingRunRow) -> Result<RecordingRun, RepositoryError> {
    let status = match row.status.as_str() {
        "running" => RecordingRunStatus::Running,
        "completed" => RecordingRunStatus::Completed,
        "failed" => RecordingRunStatus::Failed,
        "interrupted" => RecordingRunStatus::Interrupted,
        other => {
            return Err(RepositoryError::InvalidData(format!(
                "unknown recording run status: {other}"
            )));
        }
    };
    Ok(RecordingRun {
        id: row.id,
        room_id: row.room_id,
        live_session_id: row.live_session_id,
        started_at: row.started_at,
        ended_at: row.ended_at,
        status,
        exit_code: row.exit_code,
        failure: row.failure,
    })
}

fn recording_segment_from_row(
    row: RecordingSegmentRow,
) -> Result<RecordingSegment, RepositoryError> {
    let sequence = u32::try_from(row.sequence)
        .map_err(|_| RepositoryError::InvalidData("segment sequence is negative".to_string()))?;
    let status = match row.status.as_str() {
        "pending" => RecordingSegmentStatus::Pending,
        "ready" => RecordingSegmentStatus::Ready,
        "failed" => RecordingSegmentStatus::Failed,
        other => {
            return Err(RepositoryError::InvalidData(format!(
                "unknown recording segment status: {other}"
            )));
        }
    };
    let byte_size = row
        .byte_size
        .map(|value| {
            u64::try_from(value)
                .map_err(|_| RepositoryError::InvalidData("segment size is negative".to_string()))
        })
        .transpose()?;
    let attempts = u32::try_from(row.attempts)
        .map_err(|_| RepositoryError::InvalidData("segment attempts is negative".to_string()))?;
    Ok(RecordingSegment {
        id: row.id,
        run_id: row.run_id,
        sequence,
        object_key: row.object_key,
        bucket: row.bucket,
        content_type: row.content_type,
        byte_size,
        sha256: row.sha256,
        started_at: row.started_at,
        ended_at: row.ended_at,
        status,
        failure: row.failure,
        attempts,
        uploaded_at: row.uploaded_at,
    })
}

#[async_trait]
impl RecordingRepository for PostgresRecordingRepository {
    async fn insert_run(&self, run: &RecordingRun) -> Result<(), RepositoryError> {
        sqlx::query(
            "INSERT INTO insight_recording_run (id, room_id, live_session_id, status, started_at, ended_at, exit_code, failure) VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
        )
        .bind(run.id)
        .bind(run.room_id)
        .bind(run.live_session_id)
        .bind(run.status.as_str())
        .bind(run.started_at)
        .bind(run.ended_at)
        .bind(run.exit_code)
        .bind(&run.failure)
        .execute(&self.pool)
        .await
        .map_err(|error| RepositoryError::Unavailable(Box::new(error)))?;
        Ok(())
    }

    async fn update_run(&self, run: &RecordingRun) -> Result<(), RepositoryError> {
        let result = sqlx::query(
            "UPDATE insight_recording_run SET status = $2, ended_at = $3, exit_code = $4, failure = $5 WHERE id = $1",
        )
        .bind(run.id)
        .bind(run.status.as_str())
        .bind(run.ended_at)
        .bind(run.exit_code)
        .bind(&run.failure)
        .execute(&self.pool)
        .await
        .map_err(|error| RepositoryError::Unavailable(Box::new(error)))?;
        if result.rows_affected() == 0 {
            return Err(RepositoryError::InvalidData(
                "recording run disappeared".to_string(),
            ));
        }
        Ok(())
    }

    async fn interrupt_running_runs(
        &self,
        live_session_id: Uuid,
        ended_at: DateTime<Utc>,
        failure: &str,
    ) -> Result<u64, RepositoryError> {
        let result = sqlx::query(
            "UPDATE insight_recording_run SET status = 'interrupted', ended_at = $2, failure = $3 WHERE live_session_id = $1 AND status = 'running'",
        )
        .bind(live_session_id)
        .bind(ended_at)
        .bind(failure)
        .execute(&self.pool)
        .await
        .map_err(|error| RepositoryError::Unavailable(Box::new(error)))?;
        Ok(result.rows_affected())
    }

    async fn insert_segment(&self, segment: &RecordingSegment) -> Result<(), RepositoryError> {
        let byte_size = segment
            .byte_size
            .map(|value| {
                i64::try_from(value).map_err(|_| {
                    RepositoryError::InvalidData("segment size is out of range".to_string())
                })
            })
            .transpose()?;
        sqlx::query(
            "INSERT INTO insight_recording_segment (id, run_id, sequence, object_key, bucket, content_type, byte_size, sha256, started_at, ended_at, status, failure, attempts, uploaded_at) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14)",
        )
        .bind(segment.id)
        .bind(segment.run_id)
        .bind(i32::try_from(segment.sequence).map_err(|_| {
            RepositoryError::InvalidData("segment sequence is out of range".to_string())
        })?)
        .bind(&segment.object_key)
        .bind(&segment.bucket)
        .bind(&segment.content_type)
        .bind(byte_size)
        .bind(&segment.sha256)
        .bind(segment.started_at)
        .bind(segment.ended_at)
        .bind(segment.status.as_str())
        .bind(&segment.failure)
        .bind(i32::try_from(segment.attempts).unwrap_or(i32::MAX))
        .bind(segment.uploaded_at)
        .execute(&self.pool)
        .await
        .map_err(|error| RepositoryError::Unavailable(Box::new(error)))?;
        Ok(())
    }

    async fn update_segment(&self, segment: &RecordingSegment) -> Result<(), RepositoryError> {
        let byte_size = segment
            .byte_size
            .map(|value| {
                i64::try_from(value).map_err(|_| {
                    RepositoryError::InvalidData("segment size is out of range".to_string())
                })
            })
            .transpose()?;
        let result = sqlx::query(
            "UPDATE insight_recording_segment SET byte_size = $2, sha256 = $3, status = $4, failure = $5, attempts = $6, uploaded_at = $7 WHERE id = $1",
        )
        .bind(segment.id)
        .bind(byte_size)
        .bind(&segment.sha256)
        .bind(segment.status.as_str())
        .bind(&segment.failure)
        .bind(i32::try_from(segment.attempts).unwrap_or(i32::MAX))
        .bind(segment.uploaded_at)
        .execute(&self.pool)
        .await
        .map_err(|error| RepositoryError::Unavailable(Box::new(error)))?;
        if result.rows_affected() == 0 {
            return Err(RepositoryError::InvalidData(
                "recording segment disappeared".to_string(),
            ));
        }
        Ok(())
    }
}

#[async_trait]
impl RecordingReadRepository for PostgresRecordingRepository {
    async fn list_runs(
        &self,
        room_id: Uuid,
        limit: u32,
        offset: u64,
    ) -> Result<Vec<RecordingRun>, RepositoryError> {
        let offset = i64::try_from(offset).map_err(|_| {
            RepositoryError::InvalidData("pagination offset is out of range".to_string())
        })?;
        let rows = sqlx::query_as::<_, RecordingRunRow>(
            "SELECT id, room_id, live_session_id, status, started_at, ended_at, exit_code, failure FROM insight_recording_run WHERE room_id = $1 ORDER BY started_at DESC, id DESC LIMIT $2 OFFSET $3",
        )
            .bind(room_id)
            .bind(i64::from(limit))
            .bind(offset)
            .fetch_all(&self.pool)
            .await
            .map_err(|error| RepositoryError::Unavailable(Box::new(error)))?;
        rows.into_iter().map(recording_run_from_row).collect()
    }

    async fn count_runs(&self, room_id: Uuid) -> Result<u64, RepositoryError> {
        let count = sqlx::query_scalar::<_, i64>(
            "SELECT COUNT(*) FROM insight_recording_run WHERE room_id = $1",
        )
        .bind(room_id)
        .fetch_one(&self.pool)
        .await
        .map_err(|error| RepositoryError::Unavailable(Box::new(error)))?;
        u64::try_from(count)
            .map_err(|_| RepositoryError::InvalidData("negative recording run count".to_string()))
    }

    async fn find_run(
        &self,
        room_id: Uuid,
        run_id: Uuid,
    ) -> Result<Option<RecordingRun>, RepositoryError> {
        let row = sqlx::query_as::<_, RecordingRunRow>(
            "SELECT id, room_id, live_session_id, status, started_at, ended_at, exit_code, failure FROM insight_recording_run WHERE id = $1 AND room_id = $2",
        )
            .bind(run_id)
            .bind(room_id)
            .fetch_optional(&self.pool)
            .await
            .map_err(|error| RepositoryError::Unavailable(Box::new(error)))?;
        row.map(recording_run_from_row).transpose()
    }

    async fn list_segments(
        &self,
        run_id: Uuid,
        limit: u32,
        offset: u64,
    ) -> Result<Vec<RecordingSegment>, RepositoryError> {
        let offset = i64::try_from(offset).map_err(|_| {
            RepositoryError::InvalidData("pagination offset is out of range".to_string())
        })?;
        let rows = sqlx::query_as::<_, RecordingSegmentRow>(
            "SELECT id, run_id, sequence, object_key, bucket, content_type, byte_size, sha256, started_at, ended_at, status, failure, attempts, uploaded_at FROM insight_recording_segment WHERE run_id = $1 ORDER BY sequence ASC LIMIT $2 OFFSET $3",
        )
            .bind(run_id)
            .bind(i64::from(limit))
            .bind(offset)
            .fetch_all(&self.pool)
            .await
            .map_err(|error| RepositoryError::Unavailable(Box::new(error)))?;
        rows.into_iter().map(recording_segment_from_row).collect()
    }

    async fn count_segments(&self, run_id: Uuid) -> Result<u64, RepositoryError> {
        let count = sqlx::query_scalar::<_, i64>(
            "SELECT COUNT(*) FROM insight_recording_segment WHERE run_id = $1",
        )
        .bind(run_id)
        .fetch_one(&self.pool)
        .await
        .map_err(|error| RepositoryError::Unavailable(Box::new(error)))?;
        u64::try_from(count).map_err(|_| {
            RepositoryError::InvalidData("negative recording segment count".to_string())
        })
    }

    async fn find_segment(
        &self,
        room_id: Uuid,
        segment_id: Uuid,
    ) -> Result<Option<RecordingSegment>, RepositoryError> {
        let row = sqlx::query_as::<_, RecordingSegmentRow>(
            "SELECT s.id, s.run_id, s.sequence, s.object_key, s.bucket, s.content_type, s.byte_size, s.sha256, s.started_at, s.ended_at, s.status, s.failure, s.attempts, s.uploaded_at FROM insight_recording_segment s JOIN insight_recording_run r ON r.id = s.run_id WHERE s.id = $1 AND r.room_id = $2",
        )
            .bind(segment_id)
            .bind(room_id)
            .fetch_optional(&self.pool)
            .await
            .map_err(|error| RepositoryError::Unavailable(Box::new(error)))?;
        row.map(recording_segment_from_row).transpose()
    }

    async fn list_recoverable_segments(&self) -> Result<Vec<RecordingSegment>, RepositoryError> {
        let rows = sqlx::query_as::<_, RecordingSegmentRow>(
            "SELECT id, run_id, sequence, object_key, bucket, content_type, byte_size, sha256, started_at, ended_at, status, failure, attempts, uploaded_at FROM insight_recording_segment WHERE status IN ('pending', 'failed') ORDER BY created_at ASC, id ASC",
        )
            .fetch_all(&self.pool)
            .await
            .map_err(|error| RepositoryError::Unavailable(Box::new(error)))?;
        rows.into_iter().map(recording_segment_from_row).collect()
    }
}

/// PostgreSQL repository for collected danmaku messages.
#[derive(Debug, Clone)]
pub struct PostgresDanmakuRepository {
    pool: PgPool,
}

impl PostgresDanmakuRepository {
    /// Create a danmaku repository backed by the supplied pool.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl DanmakuRepository for PostgresDanmakuRepository {
    async fn insert(&self, message: &DanmakuMessage) -> Result<(), RepositoryError> {
        sqlx::query(
            "INSERT INTO insight_danmaku_message (id, room_id, live_session_id, platform_message_id, username, content, received_at) VALUES ($1, $2, $3, $4, $5, $6, $7) ON CONFLICT DO NOTHING",
        )
        .bind(message.id)
        .bind(message.room_id)
        .bind(message.live_session_id)
        .bind(&message.platform_message_id)
        .bind(&message.username)
        .bind(&message.content)
        .bind(message.received_at)
        .execute(&self.pool)
        .await
        .map_err(|error| RepositoryError::Unavailable(Box::new(error)))?;
        Ok(())
    }
}

#[derive(sqlx::FromRow)]
struct DanmakuMessageRow {
    id: Uuid,
    room_id: Uuid,
    live_session_id: Option<Uuid>,
    platform_message_id: Option<String>,
    username: Option<String>,
    content: String,
    received_at: DateTime<Utc>,
}

impl From<DanmakuMessageRow> for DanmakuMessage {
    fn from(row: DanmakuMessageRow) -> Self {
        Self {
            id: row.id,
            room_id: row.room_id,
            live_session_id: row.live_session_id,
            platform_message_id: row.platform_message_id,
            username: row.username,
            content: row.content,
            received_at: row.received_at,
        }
    }
}

#[async_trait]
impl DanmakuReadRepository for PostgresDanmakuRepository {
    async fn list_messages(
        &self,
        room_id: Uuid,
        live_session_id: Option<Uuid>,
        limit: u32,
        offset: u64,
    ) -> Result<Vec<DanmakuMessage>, RepositoryError> {
        let offset = i64::try_from(offset).map_err(|_| {
            RepositoryError::InvalidData("pagination offset is out of range".to_string())
        })?;
        let rows = sqlx::query_as::<_, DanmakuMessageRow>(
            "SELECT id, room_id, live_session_id, platform_message_id, username, content, received_at FROM insight_danmaku_message WHERE room_id = $1 AND ($2::uuid IS NULL OR live_session_id = $2) ORDER BY received_at DESC, id DESC LIMIT $3 OFFSET $4",
        )
        .bind(room_id)
        .bind(live_session_id)
        .bind(i64::from(limit))
        .bind(offset)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| RepositoryError::Unavailable(Box::new(error)))?;
        Ok(rows.into_iter().map(DanmakuMessage::from).collect())
    }

    async fn count_messages(
        &self,
        room_id: Uuid,
        live_session_id: Option<Uuid>,
    ) -> Result<u64, RepositoryError> {
        let count = sqlx::query_scalar::<_, i64>(
            "SELECT COUNT(*) FROM insight_danmaku_message WHERE room_id = $1 AND ($2::uuid IS NULL OR live_session_id = $2)",
        )
        .bind(room_id)
        .bind(live_session_id)
        .fetch_one(&self.pool)
        .await
        .map_err(|error| RepositoryError::Unavailable(Box::new(error)))?;
        u64::try_from(count)
            .map_err(|_| RepositoryError::InvalidData("negative danmaku count".to_string()))
    }
}
