//! PostgreSQL implementations of the domain persistence ports.

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use insight_application::alerts::HostLiveRepository;
use insight_application::events::{
    RecordingSegmentReadyPayload, recording_segment_ready_envelope, segment_ready_dedup_key,
};
use insight_application::retention::RecordingRetentionRepository;
use insight_domain::alert::{HostLiveAlert, HostLiveAlertKind, HostLiveState, HostPresenceState};
use insight_domain::analytics::{
    AnalysisDetection, AnalysisSegmentState, AnalysisStatus, DetectionKind, HostFaceProfile,
    NormalizedBox, VideoAnalysis,
};
use insight_domain::danmaku::{
    DanmakuKind, DanmakuMessage, DanmakuStatistics, DanmakuStatsSnapshot,
};
use insight_domain::platform::Platform;
use insight_domain::ports::{
    AnalysisRepository, DanmakuReadRepository, DanmakuRepository, HostFaceRepository,
    MonitoringReadRepository, MonitoringRepository, RecordingReadRepository, RecordingRepository,
    RepositoryError, RoomRepository,
};
use insight_domain::recording::{
    RecordingRun, RecordingRunStatus, RecordingSegment, RecordingSegmentStatus,
};
use insight_domain::room::MonitorRoom;
use insight_domain::session::{LiveSession, LiveStatus};
use insight_domain::snapshot::{
    HostPresenceInterval, RoomSnapshot, ViewerCountBucket, ViewerHeat, host_presence_intervals,
};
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

#[derive(sqlx::FromRow)]
struct ViewerCountBucketRow {
    bucket_start: DateTime<Utc>,
    max_viewers: i64,
    average_viewers: f64,
    sample_count: i64,
}

#[derive(sqlx::FromRow)]
struct HostLiveTransitionRow {
    kind: String,
    occurred_at: DateTime<Utc>,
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

    async fn viewer_heat(
        &self,
        room_id: Uuid,
        from: DateTime<Utc>,
        to: DateTime<Utc>,
    ) -> Result<ViewerHeat, RepositoryError> {
        let rows = sqlx::query_as::<_, ViewerCountBucketRow>(
            "SELECT date_trunc('minute', captured_at) AS bucket_start, MAX(viewer_count)::bigint AS max_viewers, AVG(viewer_count)::float8 AS average_viewers, COUNT(*)::bigint AS sample_count FROM insight_room_snapshot WHERE room_id = $1 AND captured_at >= $2 AND captured_at < $3 AND status = 'live' AND viewer_count IS NOT NULL GROUP BY 1 ORDER BY 1",
        )
        .bind(room_id)
        .bind(from)
        .bind(to)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| RepositoryError::Unavailable(Box::new(error)))?;
        let mut buckets = Vec::with_capacity(rows.len());
        for row in rows {
            let max_viewers = u32::try_from(row.max_viewers).map_err(|_| {
                RepositoryError::InvalidData("viewer count is out of range".to_string())
            })?;
            let sample_count = u32::try_from(row.sample_count).map_err(|_| {
                RepositoryError::InvalidData("viewer sample count is out of range".to_string())
            })?;
            if !row.average_viewers.is_finite() {
                return Err(RepositoryError::InvalidData(
                    "viewer count average is not finite".to_string(),
                ));
            }
            let started_at = row.bucket_start.max(from);
            let ended_at = (row.bucket_start + chrono::Duration::minutes(1)).min(to);
            if ended_at <= started_at {
                continue;
            }
            buckets.push(ViewerCountBucket {
                started_at,
                ended_at,
                max_viewers,
                average_viewers: row.average_viewers,
                sample_count,
            });
        }

        let rows = sqlx::query_as::<_, HostLiveTransitionRow>(
            "WITH transitions AS ((SELECT id, kind, occurred_at FROM insight_host_live_alert WHERE room_id = $1 AND occurred_at < $2 ORDER BY occurred_at DESC, id DESC LIMIT 1) UNION ALL (SELECT id, kind, occurred_at FROM insight_host_live_alert WHERE room_id = $1 AND occurred_at >= $2 AND occurred_at < $3)) SELECT kind, occurred_at FROM transitions ORDER BY occurred_at ASC, id ASC",
        )
        .bind(room_id)
        .bind(from)
        .bind(to)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| RepositoryError::Unavailable(Box::new(error)))?;
        let mut transitions = Vec::with_capacity(rows.len());
        for row in rows {
            let kind = match row.kind.as_str() {
                "host_live_started" => HostLiveAlertKind::HostLiveStarted,
                "host_live_ended" => HostLiveAlertKind::HostLiveEnded,
                other => {
                    return Err(RepositoryError::InvalidData(format!(
                        "unknown host-live alert kind: {other}"
                    )));
                }
            };
            transitions.push((kind, row.occurred_at));
        }
        let host_intervals: Vec<HostPresenceInterval> =
            host_presence_intervals(&transitions, from, to);
        Ok(ViewerHeat {
            buckets,
            host_intervals,
        })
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
    storage_profile_id: Option<Uuid>,
    content_type: String,
    byte_size: Option<i64>,
    sha256: Option<String>,
    started_at: DateTime<Utc>,
    ended_at: DateTime<Utc>,
    status: String,
    failure: Option<String>,
    attempts: i32,
    uploaded_at: Option<DateTime<Utc>>,
    deletion_attempts: i32,
    deletion_failure: Option<String>,
    deletion_started_at: Option<DateTime<Utc>>,
    deleted_at: Option<DateTime<Utc>>,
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
        "deleting" => RecordingSegmentStatus::Deleting,
        "deleted" => RecordingSegmentStatus::Deleted,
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
    let deletion_attempts = u32::try_from(row.deletion_attempts).map_err(|_| {
        RepositoryError::InvalidData("segment deletion attempts is negative".to_string())
    })?;
    Ok(RecordingSegment {
        id: row.id,
        run_id: row.run_id,
        sequence,
        object_key: row.object_key,
        bucket: row.bucket,
        storage_profile_id: row.storage_profile_id,
        content_type: row.content_type,
        byte_size,
        sha256: row.sha256,
        started_at: row.started_at,
        ended_at: row.ended_at,
        status,
        failure: row.failure,
        attempts,
        uploaded_at: row.uploaded_at,
        deletion_attempts,
        deletion_failure: row.deletion_failure,
        deletion_started_at: row.deletion_started_at,
        deleted_at: row.deleted_at,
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
            "INSERT INTO insight_recording_segment (id, run_id, sequence, object_key, bucket, storage_profile_id, content_type, byte_size, sha256, started_at, ended_at, status, failure, attempts, uploaded_at) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15)",
        )
        .bind(segment.id)
        .bind(segment.run_id)
        .bind(i32::try_from(segment.sequence).map_err(|_| {
            RepositoryError::InvalidData("segment sequence is out of range".to_string())
        })?)
        .bind(&segment.object_key)
        .bind(&segment.bucket)
        .bind(segment.storage_profile_id)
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
        let mut transaction = self
            .pool
            .begin()
            .await
            .map_err(|error| RepositoryError::Unavailable(Box::new(error)))?;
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
        .execute(&mut *transaction)
        .await
        .map_err(|error| RepositoryError::Unavailable(Box::new(error)))?;
        if result.rows_affected() == 0 {
            return Err(RepositoryError::InvalidData(
                "recording segment disappeared".to_string(),
            ));
        }
        if segment.status == RecordingSegmentStatus::Ready {
            let run = sqlx::query_as::<_, (Uuid, Uuid)>(
                "SELECT room_id, live_session_id FROM insight_recording_run WHERE id = $1",
            )
            .bind(segment.run_id)
            .fetch_optional(&mut *transaction)
            .await
            .map_err(|error| RepositoryError::Unavailable(Box::new(error)))?
            .ok_or_else(|| {
                RepositoryError::InvalidData(
                    "recording run disappeared while emitting segment event".to_string(),
                )
            })?;
            let uploaded_at = segment.uploaded_at.unwrap_or_else(Utc::now);
            let payload = RecordingSegmentReadyPayload {
                room_id: run.0,
                live_session_id: run.1,
                recording_run_id: segment.run_id,
                segment_id: segment.id,
                sequence: segment.sequence,
                bucket: segment.bucket.clone(),
                object_key: segment.object_key.clone(),
                content_type: segment.content_type.clone(),
                byte_size: segment.byte_size.unwrap_or_default(),
                sha256: segment.sha256.clone(),
                started_at: segment.started_at,
                ended_at: segment.ended_at,
                uploaded_at,
            };
            let envelope =
                recording_segment_ready_envelope(&payload, uploaded_at).map_err(|error| {
                    RepositoryError::InvalidData(format!(
                        "could not serialize recording segment event: {error}"
                    ))
                })?;
            let serialized = serde_json::to_string(&envelope).map_err(|error| {
                RepositoryError::InvalidData(format!(
                    "could not serialize recording segment envelope: {error}"
                ))
            })?;
            sqlx::query(
                "INSERT INTO insight_outbox (id, message_id, dedup_key, event_type, schema_version, payload, occurred_at) VALUES ($1, $2, $3, $4, $5, $6, $7) ON CONFLICT (dedup_key) DO NOTHING",
            )
            .bind(Uuid::now_v7())
            .bind(envelope.message_id)
            .bind(segment_ready_dedup_key(segment.id))
            .bind(&envelope.event_type)
            .bind(i32::from(envelope.schema_version))
            .bind(serialized)
            .bind(envelope.occurred_at)
            .execute(&mut *transaction)
            .await
            .map_err(|error| RepositoryError::Unavailable(Box::new(error)))?;
        }
        transaction
            .commit()
            .await
            .map_err(|error| RepositoryError::Unavailable(Box::new(error)))?;
        Ok(())
    }
}

#[async_trait]
impl RecordingRetentionRepository for PostgresRecordingRepository {
    async fn claim_due_deletions(
        &self,
        cutoff: DateTime<Utc>,
        now: DateTime<Utc>,
        limit: u32,
    ) -> Result<Vec<RecordingSegment>, RepositoryError> {
        let rows = sqlx::query_as::<_, RecordingSegmentRow>(
            "WITH due AS (SELECT s.id FROM insight_recording_segment AS s WHERE ((s.status = 'ready' AND s.uploaded_at IS NOT NULL AND s.uploaded_at <= $1 AND NOT EXISTS (SELECT 1 FROM insight_analysis_run AS a WHERE a.segment_id = s.id AND a.status = 'running')) OR s.status = 'deleting') ORDER BY s.uploaded_at ASC NULLS LAST, s.id ASC LIMIT $2 FOR UPDATE OF s SKIP LOCKED) UPDATE insight_recording_segment AS s SET status = 'deleting', deletion_started_at = COALESCE(s.deletion_started_at, $3), deletion_attempts = s.deletion_attempts + 1 FROM due WHERE s.id = due.id RETURNING s.id, s.run_id, s.sequence, s.object_key, s.bucket, s.storage_profile_id, s.content_type, s.byte_size, s.sha256, s.started_at, s.ended_at, s.status, s.failure, s.attempts, s.uploaded_at, s.deletion_attempts, s.deletion_failure, s.deletion_started_at, s.deleted_at",
        )
        .bind(cutoff)
        .bind(i64::from(limit))
        .bind(now)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| RepositoryError::Unavailable(Box::new(error)))?;
        rows.into_iter().map(recording_segment_from_row).collect()
    }

    async fn mark_segment_deleted(
        &self,
        segment_id: Uuid,
        deleted_at: DateTime<Utc>,
    ) -> Result<(), RepositoryError> {
        let result = sqlx::query(
            "UPDATE insight_recording_segment SET status = 'deleted', deletion_failure = NULL, deleted_at = $2 WHERE id = $1 AND status = 'deleting'",
        )
        .bind(segment_id)
        .bind(deleted_at)
        .execute(&self.pool)
        .await
        .map_err(|error| RepositoryError::Unavailable(Box::new(error)))?;
        if result.rows_affected() == 0 {
            return Err(RepositoryError::InvalidData(
                "recording segment is not in deleting state".to_string(),
            ));
        }
        Ok(())
    }

    async fn record_deletion_failure(
        &self,
        segment_id: Uuid,
        failure: &str,
    ) -> Result<(), RepositoryError> {
        let result = sqlx::query(
            "UPDATE insight_recording_segment SET deletion_failure = $2 WHERE id = $1 AND status = 'deleting'",
        )
        .bind(segment_id)
        .bind(failure)
        .execute(&self.pool)
        .await
        .map_err(|error| RepositoryError::Unavailable(Box::new(error)))?;
        if result.rows_affected() == 0 {
            return Err(RepositoryError::InvalidData(
                "recording segment is not in deleting state".to_string(),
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
            "SELECT id, run_id, sequence, object_key, bucket, storage_profile_id, content_type, byte_size, sha256, started_at, ended_at, status, failure, attempts, uploaded_at, deletion_attempts, deletion_failure, deletion_started_at, deleted_at FROM insight_recording_segment WHERE run_id = $1 ORDER BY sequence ASC LIMIT $2 OFFSET $3",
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
            "SELECT s.id, s.run_id, s.sequence, s.object_key, s.bucket, s.storage_profile_id, s.content_type, s.byte_size, s.sha256, s.started_at, s.ended_at, s.status, s.failure, s.attempts, s.uploaded_at, s.deletion_attempts, s.deletion_failure, s.deletion_started_at, s.deleted_at FROM insight_recording_segment s JOIN insight_recording_run r ON r.id = s.run_id WHERE s.id = $1 AND r.room_id = $2",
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
            "SELECT id, run_id, sequence, object_key, bucket, storage_profile_id, content_type, byte_size, sha256, started_at, ended_at, status, failure, attempts, uploaded_at, deletion_attempts, deletion_failure, deletion_started_at, deleted_at FROM insight_recording_segment WHERE status IN ('pending', 'failed') ORDER BY created_at ASC, id ASC",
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

    /// Persist one computed statistics snapshot for a room or session.
    pub async fn insert_stats_snapshot(
        &self,
        snapshot: &DanmakuStatsSnapshot,
    ) -> Result<(), RepositoryError> {
        sqlx::query(
            "INSERT INTO insight_danmaku_stats_snapshot (id, room_id, live_session_id, captured_at, statistics) VALUES ($1, $2, $3, $4, $5) ON CONFLICT (id) DO NOTHING",
        )
        .bind(snapshot.id)
        .bind(snapshot.room_id)
        .bind(snapshot.live_session_id)
        .bind(snapshot.captured_at)
        .bind(sqlx::types::Json(snapshot.statistics.clone()))
        .execute(&self.pool)
        .await
        .map_err(|error| RepositoryError::Unavailable(Box::new(error)))?;
        Ok(())
    }

    /// Read the newest statistics snapshot for a room, optionally restricted to one session.
    pub async fn latest_stats_snapshot(
        &self,
        room_id: Uuid,
        live_session_id: Option<Uuid>,
    ) -> Result<Option<DanmakuStatsSnapshot>, RepositoryError> {
        let row = sqlx::query_as::<_, DanmakuStatsSnapshotRow>(
            "SELECT id, room_id, live_session_id, captured_at, statistics FROM insight_danmaku_stats_snapshot WHERE room_id = $1 AND ($2::uuid IS NULL OR live_session_id = $2) ORDER BY captured_at DESC, id DESC LIMIT 1",
        )
        .bind(room_id)
        .bind(live_session_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| RepositoryError::Unavailable(Box::new(error)))?;
        row.map(DanmakuStatsSnapshot::try_from).transpose()
    }
}

#[async_trait]
impl DanmakuRepository for PostgresDanmakuRepository {
    async fn insert(&self, message: &DanmakuMessage) -> Result<(), RepositoryError> {
        sqlx::query(
            "INSERT INTO insight_danmaku_message (id, room_id, live_session_id, platform_message_id, username, content, received_at, kind, sender_id, gift_name, gift_count, price_milli_yuan, guard_level, raw_extras) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14) ON CONFLICT DO NOTHING",
        )
        .bind(message.id)
        .bind(message.room_id)
        .bind(message.live_session_id)
        .bind(&message.platform_message_id)
        .bind(&message.username)
        .bind(&message.content)
        .bind(message.received_at)
        .bind(message.kind.as_str())
        .bind(&message.sender_id)
        .bind(&message.gift_name)
        .bind(message.gift_count.map(i64::from))
        .bind(message.price_milli_yuan)
        .bind(message.guard_level.map(i64::from))
        .bind(message.raw_extras.clone().map(sqlx::types::Json))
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
    kind: String,
    sender_id: Option<String>,
    gift_name: Option<String>,
    gift_count: Option<i64>,
    price_milli_yuan: Option<i64>,
    guard_level: Option<i64>,
    raw_extras: Option<sqlx::types::Json<serde_json::Value>>,
}

fn danmaku_message_from_row(row: DanmakuMessageRow) -> Result<DanmakuMessage, RepositoryError> {
    let kind = DanmakuKind::from_wire(&row.kind).ok_or_else(|| {
        RepositoryError::InvalidData(format!("unknown danmaku kind '{}'", row.kind))
    })?;
    let gift_count = row
        .gift_count
        .map(|value| {
            u32::try_from(value).map_err(|_| {
                RepositoryError::InvalidData(format!("invalid danmaku gift count {value}"))
            })
        })
        .transpose()?;
    let guard_level = row
        .guard_level
        .map(|value| {
            u32::try_from(value).map_err(|_| {
                RepositoryError::InvalidData(format!("invalid danmaku guard level {value}"))
            })
        })
        .transpose()?;
    if row.price_milli_yuan.is_some_and(|price| price < 0) {
        return Err(RepositoryError::InvalidData(
            "danmaku price must not be negative".to_string(),
        ));
    }
    Ok(DanmakuMessage {
        id: row.id,
        room_id: row.room_id,
        live_session_id: row.live_session_id,
        platform_message_id: row.platform_message_id,
        username: row.username,
        content: row.content,
        received_at: row.received_at,
        kind,
        sender_id: row.sender_id,
        gift_name: row.gift_name,
        gift_count,
        price_milli_yuan: row.price_milli_yuan,
        guard_level,
        raw_extras: row.raw_extras.map(|value| value.0),
    })
}

#[derive(sqlx::FromRow)]
struct DanmakuStatsSnapshotRow {
    id: Uuid,
    room_id: Uuid,
    live_session_id: Option<Uuid>,
    captured_at: DateTime<Utc>,
    statistics: sqlx::types::Json<DanmakuStatistics>,
}

impl TryFrom<DanmakuStatsSnapshotRow> for DanmakuStatsSnapshot {
    type Error = RepositoryError;

    fn try_from(row: DanmakuStatsSnapshotRow) -> Result<Self, Self::Error> {
        Ok(Self {
            id: row.id,
            room_id: row.room_id,
            live_session_id: row.live_session_id,
            captured_at: row.captured_at,
            statistics: row.statistics.0,
        })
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
            "SELECT id, room_id, live_session_id, platform_message_id, username, content, received_at, kind, sender_id, gift_name, gift_count, price_milli_yuan, guard_level, raw_extras FROM insight_danmaku_message WHERE room_id = $1 AND ($2::uuid IS NULL OR live_session_id = $2) ORDER BY received_at DESC, id DESC LIMIT $3 OFFSET $4",
        )
        .bind(room_id)
        .bind(live_session_id)
        .bind(i64::from(limit))
        .bind(offset)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| RepositoryError::Unavailable(Box::new(error)))?;
        rows.into_iter().map(danmaku_message_from_row).collect()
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
/// PostgreSQL repository for offline analysis runs, detections, and host face profiles.
#[derive(Debug, Clone)]
pub struct PostgresAnalyticsRepository {
    pool: PgPool,
}

impl PostgresAnalyticsRepository {
    /// Create an analytics repository backed by the supplied pool.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[derive(sqlx::FromRow)]
struct AnalysisRow {
    id: Uuid,
    room_id: Uuid,
    live_session_id: Uuid,
    segment_id: Uuid,
    status: String,
    frame_interval_secs: i32,
    sampled_frames: i32,
    person_detections: i32,
    face_detections: i32,
    matched_faces: i32,
    started_at: DateTime<Utc>,
    completed_at: Option<DateTime<Utc>>,
    failure: Option<String>,
}

#[derive(sqlx::FromRow)]
struct DetectionRow {
    id: Uuid,
    analysis_id: Uuid,
    frame_index: i32,
    frame_timestamp: DateTime<Utc>,
    kind: String,
    x1: f32,
    y1: f32,
    x2: f32,
    y2: f32,
    confidence: f32,
    model_name: String,
    model_version: String,
    similarity: Option<f32>,
    matched: Option<bool>,
}

#[derive(sqlx::FromRow)]
struct AnalysisSegmentStateRow {
    segment_id: Uuid,
    started_at: DateTime<Utc>,
    ended_at: DateTime<Utc>,
    latest_status: Option<String>,
    latest_matched_faces: i32,
}

#[derive(sqlx::FromRow)]
struct HostFaceRow {
    room_id: Uuid,
    model_name: String,
    model_version: String,
    embedding: Vec<u8>,
    embedding_dimensions: i32,
    image_sha256: String,
    updated_at: DateTime<Utc>,
}

fn analysis_segment_state_from_row(
    row: AnalysisSegmentStateRow,
) -> Result<AnalysisSegmentState, RepositoryError> {
    let latest_status = match row.latest_status.as_deref() {
        None => None,
        Some("running") => Some(AnalysisStatus::Running),
        Some("completed") => Some(AnalysisStatus::Completed),
        Some("failed") => Some(AnalysisStatus::Failed),
        Some(other) => {
            return Err(RepositoryError::InvalidData(format!(
                "unknown analysis status: {other}"
            )));
        }
    };
    Ok(AnalysisSegmentState {
        segment_id: row.segment_id,
        started_at: row.started_at,
        ended_at: row.ended_at,
        latest_status,
        latest_matched_faces: non_negative(row.latest_matched_faces, "matched face count")?,
    })
}

fn non_negative(value: i32, field: &str) -> Result<u32, RepositoryError> {
    u32::try_from(value).map_err(|_| RepositoryError::InvalidData(format!("{field} is negative")))
}

fn count_to_i32(value: u32, field: &str) -> Result<i32, RepositoryError> {
    i32::try_from(value)
        .map_err(|_| RepositoryError::InvalidData(format!("{field} is out of range")))
}

fn analysis_from_row(row: AnalysisRow) -> Result<VideoAnalysis, RepositoryError> {
    let status = match row.status.as_str() {
        "running" => AnalysisStatus::Running,
        "completed" => AnalysisStatus::Completed,
        "failed" => AnalysisStatus::Failed,
        other => {
            return Err(RepositoryError::InvalidData(format!(
                "unknown analysis status: {other}"
            )));
        }
    };
    Ok(VideoAnalysis {
        id: row.id,
        room_id: row.room_id,
        live_session_id: row.live_session_id,
        segment_id: row.segment_id,
        status,
        frame_interval_secs: non_negative(row.frame_interval_secs, "frame interval")?,
        sampled_frames: non_negative(row.sampled_frames, "sampled frame count")?,
        person_detections: non_negative(row.person_detections, "person detection count")?,
        face_detections: non_negative(row.face_detections, "face detection count")?,
        matched_faces: non_negative(row.matched_faces, "matched face count")?,
        started_at: row.started_at,
        completed_at: row.completed_at,
        failure: row.failure,
    })
}

fn detection_from_row(row: DetectionRow) -> Result<AnalysisDetection, RepositoryError> {
    let kind = match row.kind.as_str() {
        "person" => DetectionKind::Person,
        "face" => DetectionKind::Face,
        other => {
            return Err(RepositoryError::InvalidData(format!(
                "unknown detection kind: {other}"
            )));
        }
    };
    Ok(AnalysisDetection {
        id: row.id,
        analysis_id: row.analysis_id,
        frame_index: non_negative(row.frame_index, "frame index")?,
        frame_timestamp: row.frame_timestamp,
        kind,
        bounds: NormalizedBox {
            x1: row.x1,
            y1: row.y1,
            x2: row.x2,
            y2: row.y2,
        },
        confidence: row.confidence,
        model_name: row.model_name,
        model_version: row.model_version,
        similarity: row.similarity,
        matched: row.matched,
    })
}

fn host_face_from_row(row: HostFaceRow) -> Result<HostFaceProfile, RepositoryError> {
    let dimensions = usize::try_from(row.embedding_dimensions)
        .map_err(|_| RepositoryError::InvalidData("embedding dimensions are negative".into()))?;
    let expected_bytes = dimensions
        .checked_mul(4)
        .ok_or_else(|| RepositoryError::InvalidData("embedding size overflows".into()))?;
    if dimensions == 0 || row.embedding.len() != expected_bytes {
        return Err(RepositoryError::InvalidData(
            "host face embedding length does not match dimensions".into(),
        ));
    }
    let embedding = row
        .embedding
        .as_chunks::<4>()
        .0
        .iter()
        .map(|chunk| f32::from_le_bytes(*chunk))
        .collect();
    Ok(HostFaceProfile {
        room_id: row.room_id,
        model_name: row.model_name,
        model_version: row.model_version,
        embedding,
        image_sha256: row.image_sha256,
        updated_at: row.updated_at,
    })
}

#[async_trait]
impl AnalysisRepository for PostgresAnalyticsRepository {
    async fn insert_analysis(&self, analysis: &VideoAnalysis) -> Result<(), RepositoryError> {
        let mut transaction = self
            .pool
            .begin()
            .await
            .map_err(|error| RepositoryError::Unavailable(Box::new(error)))?;
        let segment_status: Option<String> = sqlx::query_scalar(
            "SELECT status FROM insight_recording_segment WHERE id = $1 FOR SHARE",
        )
        .bind(analysis.segment_id)
        .fetch_optional(&mut *transaction)
        .await
        .map_err(|error| RepositoryError::Unavailable(Box::new(error)))?;
        if segment_status.as_deref() != Some("ready") {
            return Err(RepositoryError::InvalidData(
                "recording segment is not ready for analysis".to_string(),
            ));
        }
        sqlx::query(
            "INSERT INTO insight_analysis_run (id, room_id, live_session_id, segment_id, status, frame_interval_secs, sampled_frames, person_detections, face_detections, matched_faces, started_at, completed_at, failure) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13)",
        )
        .bind(analysis.id)
        .bind(analysis.room_id)
        .bind(analysis.live_session_id)
        .bind(analysis.segment_id)
        .bind(analysis.status.as_str())
        .bind(count_to_i32(analysis.frame_interval_secs, "frame interval")?)
        .bind(count_to_i32(analysis.sampled_frames, "sampled frame count")?)
        .bind(count_to_i32(analysis.person_detections, "person detection count")?)
        .bind(count_to_i32(analysis.face_detections, "face detection count")?)
        .bind(count_to_i32(analysis.matched_faces, "matched face count")?)
        .bind(analysis.started_at)
        .bind(analysis.completed_at)
        .bind(&analysis.failure)
        .execute(&mut *transaction)
        .await
        .map_err(|error| RepositoryError::Unavailable(Box::new(error)))?;
        transaction
            .commit()
            .await
            .map_err(|error| RepositoryError::Unavailable(Box::new(error)))?;
        Ok(())
    }

    async fn update_analysis(&self, analysis: &VideoAnalysis) -> Result<(), RepositoryError> {
        let result = sqlx::query(
            "UPDATE insight_analysis_run SET status = $2, sampled_frames = $3, person_detections = $4, face_detections = $5, matched_faces = $6, completed_at = $7, failure = $8 WHERE id = $1",
        )
        .bind(analysis.id)
        .bind(analysis.status.as_str())
        .bind(count_to_i32(analysis.sampled_frames, "sampled frame count")?)
        .bind(count_to_i32(analysis.person_detections, "person detection count")?)
        .bind(count_to_i32(analysis.face_detections, "face detection count")?)
        .bind(count_to_i32(analysis.matched_faces, "matched face count")?)
        .bind(analysis.completed_at)
        .bind(&analysis.failure)
        .execute(&self.pool)
        .await
        .map_err(|error| RepositoryError::Unavailable(Box::new(error)))?;
        if result.rows_affected() == 0 {
            return Err(RepositoryError::InvalidData(
                "analysis run disappeared".to_string(),
            ));
        }
        Ok(())
    }

    async fn find_analysis(
        &self,
        room_id: Uuid,
        analysis_id: Uuid,
    ) -> Result<Option<VideoAnalysis>, RepositoryError> {
        let row = sqlx::query_as::<_, AnalysisRow>(
            "SELECT id, room_id, live_session_id, segment_id, status, frame_interval_secs, sampled_frames, person_detections, face_detections, matched_faces, started_at, completed_at, failure FROM insight_analysis_run WHERE id = $1 AND room_id = $2",
        )
        .bind(analysis_id)
        .bind(room_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| RepositoryError::Unavailable(Box::new(error)))?;
        row.map(analysis_from_row).transpose()
    }

    async fn list_analyses(
        &self,
        room_id: Uuid,
        limit: u32,
        offset: u64,
    ) -> Result<Vec<VideoAnalysis>, RepositoryError> {
        let offset = i64::try_from(offset).map_err(|_| {
            RepositoryError::InvalidData("pagination offset is out of range".to_string())
        })?;
        let rows = sqlx::query_as::<_, AnalysisRow>(
            "SELECT id, room_id, live_session_id, segment_id, status, frame_interval_secs, sampled_frames, person_detections, face_detections, matched_faces, started_at, completed_at, failure FROM insight_analysis_run WHERE room_id = $1 ORDER BY started_at DESC, id DESC LIMIT $2 OFFSET $3",
        )
        .bind(room_id)
        .bind(i64::from(limit))
        .bind(offset)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| RepositoryError::Unavailable(Box::new(error)))?;
        rows.into_iter().map(analysis_from_row).collect()
    }

    async fn count_analyses(&self, room_id: Uuid) -> Result<u64, RepositoryError> {
        let count = sqlx::query_scalar::<_, i64>(
            "SELECT COUNT(*) FROM insight_analysis_run WHERE room_id = $1",
        )
        .bind(room_id)
        .fetch_one(&self.pool)
        .await
        .map_err(|error| RepositoryError::Unavailable(Box::new(error)))?;
        u64::try_from(count)
            .map_err(|_| RepositoryError::InvalidData("negative analysis count".to_string()))
    }

    async fn insert_detections(
        &self,
        detections: &[AnalysisDetection],
    ) -> Result<(), RepositoryError> {
        if detections.is_empty() {
            return Ok(());
        }
        let mut transaction = self
            .pool
            .begin()
            .await
            .map_err(|error| RepositoryError::Unavailable(Box::new(error)))?;
        for detection in detections {
            sqlx::query(
                "INSERT INTO insight_analysis_detection (id, analysis_id, frame_index, frame_timestamp, kind, x1, y1, x2, y2, confidence, model_name, model_version, similarity, matched) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14)",
            )
            .bind(detection.id)
            .bind(detection.analysis_id)
            .bind(count_to_i32(detection.frame_index, "frame index")?)
            .bind(detection.frame_timestamp)
            .bind(detection.kind.as_str())
            .bind(detection.bounds.x1)
            .bind(detection.bounds.y1)
            .bind(detection.bounds.x2)
            .bind(detection.bounds.y2)
            .bind(detection.confidence)
            .bind(&detection.model_name)
            .bind(&detection.model_version)
            .bind(detection.similarity)
            .bind(detection.matched)
            .execute(&mut *transaction)
            .await
            .map_err(|error| RepositoryError::Unavailable(Box::new(error)))?;
        }
        transaction
            .commit()
            .await
            .map_err(|error| RepositoryError::Unavailable(Box::new(error)))?;
        Ok(())
    }

    async fn list_detections(
        &self,
        analysis_id: Uuid,
    ) -> Result<Vec<AnalysisDetection>, RepositoryError> {
        let rows = sqlx::query_as::<_, DetectionRow>(
            "SELECT id, analysis_id, frame_index, frame_timestamp, kind, x1, y1, x2, y2, confidence, model_name, model_version, similarity, matched FROM insight_analysis_detection WHERE analysis_id = $1 ORDER BY frame_index ASC, kind ASC, confidence DESC, id ASC",
        )
        .bind(analysis_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| RepositoryError::Unavailable(Box::new(error)))?;
        rows.into_iter().map(detection_from_row).collect()
    }

    async fn list_analysis_segment_states(
        &self,
        room_id: Uuid,
        from: DateTime<Utc>,
        to: DateTime<Utc>,
    ) -> Result<Vec<AnalysisSegmentState>, RepositoryError> {
        let rows = sqlx::query_as::<_, AnalysisSegmentStateRow>(
            "SELECT s.id AS segment_id, s.started_at, s.ended_at, latest.status AS latest_status, COALESCE(latest.matched_faces, 0) AS latest_matched_faces FROM insight_recording_segment s JOIN insight_recording_run r ON r.id = s.run_id LEFT JOIN LATERAL (SELECT a.status, a.matched_faces FROM insight_analysis_run a WHERE a.segment_id = s.id ORDER BY a.started_at DESC, a.id DESC LIMIT 1) latest ON TRUE WHERE r.room_id = $1 AND s.status = 'ready' AND s.started_at < $3 AND s.ended_at > $2 ORDER BY s.started_at ASC, s.id ASC",
        )
        .bind(room_id)
        .bind(from)
        .bind(to)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| RepositoryError::Unavailable(Box::new(error)))?;
        rows.into_iter()
            .map(analysis_segment_state_from_row)
            .collect()
    }

    async fn list_backfill_candidates(
        &self,
        room_id: Uuid,
        from: DateTime<Utc>,
        to: DateTime<Utc>,
        retry_failed: bool,
        limit: u32,
    ) -> Result<Vec<AnalysisSegmentState>, RepositoryError> {
        let limit = i64::from(limit);
        let rows = sqlx::query_as::<_, AnalysisSegmentStateRow>(
            "SELECT s.id AS segment_id, s.started_at, s.ended_at, latest.status AS latest_status, COALESCE(latest.matched_faces, 0) AS latest_matched_faces FROM insight_recording_segment s JOIN insight_recording_run r ON r.id = s.run_id LEFT JOIN LATERAL (SELECT a.status, a.matched_faces FROM insight_analysis_run a WHERE a.segment_id = s.id ORDER BY a.started_at DESC, a.id DESC LIMIT 1) latest ON TRUE WHERE r.room_id = $1 AND s.status = 'ready' AND s.started_at < $3 AND s.ended_at > $2 AND (latest.status IS NULL OR ($4 AND latest.status = 'failed')) AND NOT EXISTS (SELECT 1 FROM insight_analysis_run running WHERE running.segment_id = s.id AND running.status = 'running') ORDER BY s.started_at ASC, s.id ASC LIMIT $5",
        )
        .bind(room_id)
        .bind(from)
        .bind(to)
        .bind(retry_failed)
        .bind(limit)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| RepositoryError::Unavailable(Box::new(error)))?;
        rows.into_iter()
            .map(analysis_segment_state_from_row)
            .collect()
    }
}

#[async_trait]
impl HostFaceRepository for PostgresAnalyticsRepository {
    async fn get(&self, room_id: Uuid) -> Result<Option<HostFaceProfile>, RepositoryError> {
        let row = sqlx::query_as::<_, HostFaceRow>(
            "SELECT room_id, model_name, model_version, embedding, embedding_dimensions, image_sha256, updated_at FROM insight_host_face_profile WHERE room_id = $1",
        )
        .bind(room_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| RepositoryError::Unavailable(Box::new(error)))?;
        row.map(host_face_from_row).transpose()
    }

    async fn upsert(&self, profile: &HostFaceProfile) -> Result<(), RepositoryError> {
        let dimensions = i32::try_from(profile.embedding.len()).map_err(|_| {
            RepositoryError::InvalidData("embedding dimensions are too large".into())
        })?;
        let mut embedding = Vec::with_capacity(profile.embedding.len().saturating_mul(4));
        for value in &profile.embedding {
            embedding.extend_from_slice(&value.to_le_bytes());
        }
        sqlx::query(
            "INSERT INTO insight_host_face_profile (room_id, model_name, model_version, embedding, embedding_dimensions, image_sha256, updated_at) VALUES ($1, $2, $3, $4, $5, $6, $7) ON CONFLICT (room_id) DO UPDATE SET model_name = EXCLUDED.model_name, model_version = EXCLUDED.model_version, embedding = EXCLUDED.embedding, embedding_dimensions = EXCLUDED.embedding_dimensions, image_sha256 = EXCLUDED.image_sha256, updated_at = EXCLUDED.updated_at",
        )
        .bind(profile.room_id)
        .bind(&profile.model_name)
        .bind(&profile.model_version)
        .bind(embedding)
        .bind(dimensions)
        .bind(&profile.image_sha256)
        .bind(profile.updated_at)
        .execute(&self.pool)
        .await
        .map_err(|error| RepositoryError::Unavailable(Box::new(error)))?;
        Ok(())
    }

    async fn delete(&self, room_id: Uuid) -> Result<bool, RepositoryError> {
        let result = sqlx::query("DELETE FROM insight_host_face_profile WHERE room_id = $1")
            .bind(room_id)
            .execute(&self.pool)
            .await
            .map_err(|error| RepositoryError::Unavailable(Box::new(error)))?;
        Ok(result.rows_affected() > 0)
    }
}

#[derive(sqlx::FromRow)]
struct HostLiveStateRow {
    room_id: Uuid,
    live_session_id: Uuid,
    state: String,
    consecutive_present: i32,
    consecutive_absent: i32,
    last_sample_at: Option<DateTime<Utc>>,
    last_person_detections: Option<i32>,
    last_matched_faces: Option<i32>,
    last_face_boxes: Option<sqlx::types::Json<Vec<NormalizedBox>>>,
    last_error: Option<String>,
    changed_at: Option<DateTime<Utc>>,
    updated_at: DateTime<Utc>,
}

#[derive(sqlx::FromRow)]
struct HostLiveAlertRow {
    id: Uuid,
    room_id: Uuid,
    live_session_id: Uuid,
    kind: String,
    occurred_at: DateTime<Utc>,
    reason: String,
    person_detections: i32,
    matched_faces: i32,
    notified_at: Option<DateTime<Utc>>,
    notification_attempts: i32,
    next_notification_at: Option<DateTime<Utc>>,
    last_notification_error: Option<String>,
}

fn optional_non_negative(value: Option<i32>, field: &str) -> Result<Option<u32>, RepositoryError> {
    value.map(|value| non_negative(value, field)).transpose()
}

fn host_live_state_from_row(row: HostLiveStateRow) -> Result<HostLiveState, RepositoryError> {
    let state = match row.state.as_str() {
        "unknown" => HostPresenceState::Unknown,
        "host_present" => HostPresenceState::HostPresent,
        "host_absent" => HostPresenceState::HostAbsent,
        other => {
            return Err(RepositoryError::InvalidData(format!(
                "unknown host-live state: {other}"
            )));
        }
    };
    Ok(HostLiveState {
        room_id: row.room_id,
        live_session_id: row.live_session_id,
        state,
        consecutive_present: non_negative(row.consecutive_present, "consecutive present")?,
        consecutive_absent: non_negative(row.consecutive_absent, "consecutive absent")?,
        last_sample_at: row.last_sample_at,
        last_person_detections: optional_non_negative(
            row.last_person_detections,
            "last person detections",
        )?,
        last_matched_faces: optional_non_negative(row.last_matched_faces, "last matched faces")?,
        last_face_boxes: row.last_face_boxes.map(|boxes| boxes.0),
        last_error: row.last_error,
        changed_at: row.changed_at,
        updated_at: row.updated_at,
    })
}

fn host_live_alert_from_row(row: HostLiveAlertRow) -> Result<HostLiveAlert, RepositoryError> {
    let kind = match row.kind.as_str() {
        "host_live_started" => HostLiveAlertKind::HostLiveStarted,
        "host_live_ended" => HostLiveAlertKind::HostLiveEnded,
        other => {
            return Err(RepositoryError::InvalidData(format!(
                "unknown host-live alert kind: {other}"
            )));
        }
    };
    Ok(HostLiveAlert {
        id: row.id,
        room_id: row.room_id,
        live_session_id: row.live_session_id,
        kind,
        occurred_at: row.occurred_at,
        reason: row.reason,
        person_detections: non_negative(row.person_detections, "person detections")?,
        matched_faces: non_negative(row.matched_faces, "matched faces")?,
        notified_at: row.notified_at,
        notification_attempts: non_negative(row.notification_attempts, "notification attempts")?,
        next_notification_at: row.next_notification_at,
        last_notification_error: row.last_notification_error,
    })
}

#[async_trait]
impl HostLiveRepository for PostgresAnalyticsRepository {
    async fn load_state(&self, room_id: Uuid) -> Result<Option<HostLiveState>, RepositoryError> {
        let row = sqlx::query_as::<_, HostLiveStateRow>(
            "SELECT room_id, live_session_id, state, consecutive_present, consecutive_absent, last_sample_at, last_person_detections, last_matched_faces, last_face_boxes, last_error, changed_at, updated_at FROM insight_host_live_state WHERE room_id = $1",
        )
        .bind(room_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| RepositoryError::Unavailable(Box::new(error)))?;
        row.map(host_live_state_from_row).transpose()
    }

    async fn save_state(&self, state: &HostLiveState) -> Result<(), RepositoryError> {
        sqlx::query(
            "INSERT INTO insight_host_live_state (room_id, live_session_id, state, consecutive_present, consecutive_absent, last_sample_at, last_person_detections, last_matched_faces, last_face_boxes, last_error, changed_at, updated_at) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12) ON CONFLICT (room_id) DO UPDATE SET live_session_id = EXCLUDED.live_session_id, state = EXCLUDED.state, consecutive_present = EXCLUDED.consecutive_present, consecutive_absent = EXCLUDED.consecutive_absent, last_sample_at = EXCLUDED.last_sample_at, last_person_detections = EXCLUDED.last_person_detections, last_matched_faces = EXCLUDED.last_matched_faces, last_face_boxes = EXCLUDED.last_face_boxes, last_error = EXCLUDED.last_error, changed_at = EXCLUDED.changed_at, updated_at = EXCLUDED.updated_at",
        )
        .bind(state.room_id)
        .bind(state.live_session_id)
        .bind(state.state.as_str())
        .bind(count_to_i32(state.consecutive_present, "consecutive present")?)
        .bind(count_to_i32(state.consecutive_absent, "consecutive absent")?)
        .bind(state.last_sample_at)
        .bind(state.last_person_detections.map(|value| count_to_i32(value, "person detections")).transpose()?)
        .bind(state.last_matched_faces.map(|value| count_to_i32(value, "matched faces")).transpose()?)
        .bind(
            state
                .last_face_boxes
                .as_ref()
                .map(|boxes| sqlx::types::Json(boxes.clone())),
        )
        .bind(&state.last_error)
        .bind(state.changed_at)
        .bind(state.updated_at)
        .execute(&self.pool)
        .await
        .map_err(|error| RepositoryError::Unavailable(Box::new(error)))?;
        Ok(())
    }

    async fn insert_alert(&self, alert: &HostLiveAlert) -> Result<(), RepositoryError> {
        sqlx::query(
            "INSERT INTO insight_host_live_alert (id, room_id, live_session_id, kind, occurred_at, reason, person_detections, matched_faces, notified_at, notification_attempts, next_notification_at, last_notification_error) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)",
        )
        .bind(alert.id)
        .bind(alert.room_id)
        .bind(alert.live_session_id)
        .bind(alert.kind.as_str())
        .bind(alert.occurred_at)
        .bind(&alert.reason)
        .bind(count_to_i32(alert.person_detections, "person detections")?)
        .bind(count_to_i32(alert.matched_faces, "matched faces")?)
        .bind(alert.notified_at)
        .bind(count_to_i32(alert.notification_attempts, "notification attempts")?)
        .bind(alert.next_notification_at)
        .bind(&alert.last_notification_error)
        .execute(&self.pool)
        .await
        .map_err(|error| RepositoryError::Unavailable(Box::new(error)))?;
        Ok(())
    }

    async fn list_alerts(
        &self,
        room_id: Uuid,
        limit: u32,
        offset: u64,
    ) -> Result<Vec<HostLiveAlert>, RepositoryError> {
        let offset = i64::try_from(offset).map_err(|_| {
            RepositoryError::InvalidData("pagination offset is out of range".to_string())
        })?;
        let rows = sqlx::query_as::<_, HostLiveAlertRow>(
            "SELECT id, room_id, live_session_id, kind, occurred_at, reason, person_detections, matched_faces, notified_at, notification_attempts, next_notification_at, last_notification_error FROM insight_host_live_alert WHERE room_id = $1 ORDER BY occurred_at DESC, id DESC LIMIT $2 OFFSET $3",
        )
        .bind(room_id)
        .bind(i64::from(limit))
        .bind(offset)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| RepositoryError::Unavailable(Box::new(error)))?;
        rows.into_iter().map(host_live_alert_from_row).collect()
    }

    async fn count_alerts(&self, room_id: Uuid) -> Result<u64, RepositoryError> {
        let count = sqlx::query_scalar::<_, i64>(
            "SELECT COUNT(*) FROM insight_host_live_alert WHERE room_id = $1",
        )
        .bind(room_id)
        .fetch_one(&self.pool)
        .await
        .map_err(|error| RepositoryError::Unavailable(Box::new(error)))?;
        u64::try_from(count)
            .map_err(|_| RepositoryError::InvalidData("negative alert count".to_string()))
    }

    async fn list_due_alerts(
        &self,
        now: DateTime<Utc>,
        max_attempts: u32,
        limit: u32,
    ) -> Result<Vec<HostLiveAlert>, RepositoryError> {
        let rows = sqlx::query_as::<_, HostLiveAlertRow>(
            "SELECT id, room_id, live_session_id, kind, occurred_at, reason, person_detections, matched_faces, notified_at, notification_attempts, next_notification_at, last_notification_error FROM insight_host_live_alert WHERE notified_at IS NULL AND next_notification_at IS NOT NULL AND next_notification_at <= $1 AND notification_attempts < $2 ORDER BY next_notification_at ASC, occurred_at ASC LIMIT $3",
        )
        .bind(now)
        .bind(count_to_i32(max_attempts, "max notification attempts")?)
        .bind(i64::from(limit))
        .fetch_all(&self.pool)
        .await
        .map_err(|error| RepositoryError::Unavailable(Box::new(error)))?;
        rows.into_iter().map(host_live_alert_from_row).collect()
    }

    async fn update_alert_delivery(&self, alert: &HostLiveAlert) -> Result<(), RepositoryError> {
        let result = sqlx::query(
            "UPDATE insight_host_live_alert SET notified_at = $2, notification_attempts = $3, next_notification_at = $4, last_notification_error = $5 WHERE id = $1 AND notified_at IS NULL",
        )
        .bind(alert.id)
        .bind(alert.notified_at)
        .bind(count_to_i32(alert.notification_attempts, "notification attempts")?)
        .bind(alert.next_notification_at)
        .bind(&alert.last_notification_error)
        .execute(&self.pool)
        .await
        .map_err(|error| RepositoryError::Unavailable(Box::new(error)))?;
        if result.rows_affected() == 0 {
            return Err(RepositoryError::InvalidData(
                "host-live alert is missing or already notified".to_string(),
            ));
        }
        Ok(())
    }
}
