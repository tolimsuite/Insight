//! Read-side queries for dashboards and APIs.

use std::path::PathBuf;
use std::sync::Arc;

use chrono::{DateTime, Utc};
use insight_domain::danmaku::DanmakuMessage;
use insight_domain::error::DomainError;
use insight_domain::ports::{
    DanmakuReadRepository, MonitoringReadRepository, MonitoringRepository, RecordingReadRepository,
    RecordingRepository, RepositoryError,
};
use insight_domain::recording::{RecordingRun, RecordingSegment, RecordingSegmentStatus};
use insight_domain::session::{LiveSession, LiveStatus};
use insight_domain::snapshot::{RoomSnapshot, ViewerHeat};
use thiserror::Error;
use tokio::sync::Mutex;
use uuid::Uuid;

use crate::recording::{RecordingError, spool_segment_path, upload_segment_file};
use crate::storage_settings::StorageRegistry;
use crate::targets::{PageRequest, RoomService, RoomServiceError};

/// Errors returned by monitoring read use cases.
#[derive(Debug, Error)]
pub enum MonitoringQueryError {
    /// Pagination or another input failed domain validation.
    #[error(transparent)]
    Invalid(#[from] DomainError),
    /// The requested room does not exist.
    #[error("room not found")]
    RoomNotFound,
    /// A viewer-heat time range is empty or too wide.
    #[error("{0}")]
    InvalidRange(String),
    /// The read repository failed.
    #[error(transparent)]
    Repository(#[from] RepositoryError),
}

/// Errors returned by recording query and recovery use cases.
#[derive(Debug, Error)]
pub enum RecordingQueryError {
    /// Pagination or another input failed domain validation.
    #[error(transparent)]
    Invalid(#[from] DomainError),
    /// The requested room does not exist.
    #[error("room not found")]
    RoomNotFound,
    /// The requested recording run does not belong to the room or does not exist.
    #[error("recording run not found")]
    RunNotFound,
    /// The requested recording segment does not belong to the room or does not exist.
    #[error("recording segment not found")]
    SegmentNotFound,
    /// A pending unmounted state does not allow reading the segment content.
    #[error("recording segment is not ready")]
    SegmentNotReady,
    /// The segment exceeded its retention window and is being or has been deleted.
    #[error("recording segment expired and was deleted")]
    SegmentExpired,
    /// Only a failed segment can be retried manually.
    #[error("recording segment is not retryable")]
    SegmentNotRetryable,
    /// The metadata exists but the object storage file is missing.
    #[error("recording segment content not found")]
    SegmentContentNotFound,
    /// The read repository failed.
    #[error(transparent)]
    Repository(#[from] RepositoryError),
    /// The storage adapter failed.
    #[error(transparent)]
    Storage(#[from] insight_domain::ports::RecordingStorageError),
    /// Re-uploading the segment failed after updating its metadata.
    #[error(transparent)]
    Recording(#[from] RecordingError),
}

/// Result of retrying every pending or failed recording segment at startup.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RecoveryReport {
    /// Segments that were attempted.
    pub attempted: u64,
    /// Segments uploaded successfully during this pass.
    pub recovered: u64,
    /// Segments that still failed to upload.
    pub failed: u64,
}

/// Metadata and bytes needed to serve one recording segment.
#[derive(Debug, Clone)]
pub struct RecordingSegmentContent {
    /// Stored segment metadata.
    pub segment: RecordingSegment,
    /// The MPEG-TS bytes stored under the segment object key.
    pub bytes: Vec<u8>,
}

/// One page of monitoring read models.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MonitoringPage<T> {
    /// Items on this page.
    pub items: Vec<T>,
    /// Total number of matching items.
    pub total: u64,
    /// One-based page number.
    pub page: u32,
    /// Requested page size.
    pub size: u32,
}

/// Latest known monitoring state for a room.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CurrentMonitoringStatus {
    /// Room identifier.
    pub room_id: Uuid,
    /// Latest observed live status, or `None` before the first observation.
    pub status: Option<LiveStatus>,
    /// Latest observed viewer count.
    pub viewer_count: Option<u32>,
    /// Time of the latest observation.
    pub captured_at: Option<DateTime<Utc>>,
    /// Open live session, when the room is currently live.
    pub live_session_id: Option<Uuid>,
    /// Start time of the open live session, when known.
    pub live_started_at: Option<DateTime<Utc>>,
}

/// Use cases for current status, snapshot history, and live session lists.
#[derive(Clone)]
pub struct MonitoringQueryService {
    rooms: Arc<RoomService>,
    snapshots: Arc<dyn MonitoringReadRepository>,
    sessions: Arc<dyn MonitoringRepository>,
}

impl MonitoringQueryService {
    /// Create a query service from room and monitoring repositories.
    pub fn new(
        rooms: Arc<RoomService>,
        snapshots: Arc<dyn MonitoringReadRepository>,
        sessions: Arc<dyn MonitoringRepository>,
    ) -> Self {
        Self {
            rooms,
            snapshots,
            sessions,
        }
    }

    /// Return the current state, viewer count, and active session for a room.
    pub async fn current_status(
        &self,
        room_id: Uuid,
    ) -> Result<CurrentMonitoringStatus, MonitoringQueryError> {
        self.ensure_room(room_id).await?;
        let snapshot = self.snapshots.latest_snapshot(room_id).await?;
        let open_session = self.sessions.find_open_session(room_id).await?;
        let is_live = snapshot.as_ref().is_some_and(RoomSnapshot::is_live);
        Ok(CurrentMonitoringStatus {
            room_id,
            status: snapshot.as_ref().map(|snapshot| snapshot.status),
            viewer_count: snapshot.as_ref().and_then(|snapshot| snapshot.viewer_count),
            captured_at: snapshot.as_ref().map(|snapshot| snapshot.captured_at),
            live_session_id: if is_live {
                snapshot
                    .as_ref()
                    .and_then(|snapshot| snapshot.live_session_id)
            } else {
                None
            },
            live_started_at: open_session.map(|session| session.started_at),
        })
    }

    /// Return one page of snapshots for a room, newest first.
    pub async fn list_snapshots(
        &self,
        room_id: Uuid,
        page: PageRequest,
    ) -> Result<MonitoringPage<RoomSnapshot>, MonitoringQueryError> {
        self.ensure_room(room_id).await?;
        let items = self
            .snapshots
            .list_snapshots(room_id, page.size(), page.offset())
            .await?;
        let total = self.snapshots.count_snapshots(room_id).await?;
        Ok(MonitoringPage {
            items,
            total,
            page: page.page(),
            size: page.size(),
        })
    }

    /// Aggregate viewer counts into minutes and derive host-present windows for a range.
    pub async fn viewer_heat(
        &self,
        room_id: Uuid,
        from: DateTime<Utc>,
        to: DateTime<Utc>,
    ) -> Result<ViewerHeat, MonitoringQueryError> {
        if from >= to {
            return Err(MonitoringQueryError::InvalidRange(
                "viewer heat range must start before it ends".to_string(),
            ));
        }
        if to - from > chrono::Duration::hours(48) {
            return Err(MonitoringQueryError::InvalidRange(
                "viewer heat range must not exceed 48 hours".to_string(),
            ));
        }
        self.ensure_room(room_id).await?;
        Ok(self.snapshots.viewer_heat(room_id, from, to).await?)
    }

    /// Return one page of live sessions for a room, newest first.
    pub async fn list_sessions(
        &self,
        room_id: Uuid,
        page: PageRequest,
    ) -> Result<MonitoringPage<LiveSession>, MonitoringQueryError> {
        self.ensure_room(room_id).await?;
        let items = self
            .snapshots
            .list_sessions(room_id, page.size(), page.offset())
            .await?;
        let total = self.snapshots.count_sessions(room_id).await?;
        Ok(MonitoringPage {
            items,
            total,
            page: page.page(),
            size: page.size(),
        })
    }

    async fn ensure_room(&self, room_id: Uuid) -> Result<(), MonitoringQueryError> {
        match self.rooms.get_room(room_id).await {
            Ok(_) => Ok(()),
            Err(RoomServiceError::NotFound) => Err(MonitoringQueryError::RoomNotFound),
            Err(RoomServiceError::Invalid(error)) => Err(MonitoringQueryError::Invalid(error)),
            Err(RoomServiceError::Repository(error)) => {
                Err(MonitoringQueryError::Repository(error))
            }
            Err(RoomServiceError::AlreadyExists) => Err(MonitoringQueryError::Repository(
                RepositoryError::InvalidData("unexpected room conflict".to_string()),
            )),
        }
    }
}

/// Use cases for recording history, playback content, and segment recovery.
#[derive(Clone)]
pub struct RecordingQueryService {
    rooms: Arc<RoomService>,
    read: Arc<dyn RecordingReadRepository>,
    write: Arc<dyn RecordingRepository>,
    storage: Arc<StorageRegistry>,
    spool_root: PathBuf,
    upload_attempts: u32,
    recovery_lock: Arc<Mutex<()>>,
}

impl RecordingQueryService {
    /// Create a recording query service using the same storage and spool as live recording.
    pub fn new(
        rooms: Arc<RoomService>,
        read: Arc<dyn RecordingReadRepository>,
        write: Arc<dyn RecordingRepository>,
        storage: Arc<StorageRegistry>,
        spool_root: PathBuf,
        upload_attempts: u32,
    ) -> Self {
        Self {
            rooms,
            read,
            write,
            storage,
            spool_root,
            upload_attempts,
            recovery_lock: Arc::new(Mutex::new(())),
        }
    }

    /// List recording runs for a room, newest first.
    pub async fn list_runs(
        &self,
        room_id: Uuid,
        page: PageRequest,
    ) -> Result<MonitoringPage<RecordingRun>, RecordingQueryError> {
        self.ensure_room(room_id).await?;
        let items = self
            .read
            .list_runs(room_id, page.size(), page.offset())
            .await?;
        let total = self.read.count_runs(room_id).await?;
        Ok(MonitoringPage {
            items,
            total,
            page: page.page(),
            size: page.size(),
        })
    }

    /// List finalized segments of a room's recording run in playback order.
    pub async fn list_segments(
        &self,
        room_id: Uuid,
        run_id: Uuid,
        page: PageRequest,
    ) -> Result<MonitoringPage<RecordingSegment>, RecordingQueryError> {
        self.ensure_room(room_id).await?;
        if self.read.find_run(room_id, run_id).await?.is_none() {
            return Err(RecordingQueryError::RunNotFound);
        }
        let items = self
            .read
            .list_segments(run_id, page.size(), page.offset())
            .await?;
        let total = self.read.count_segments(run_id).await?;
        Ok(MonitoringPage {
            items,
            total,
            page: page.page(),
            size: page.size(),
        })
    }

    /// Load bytes for a ready segment after checking that its run belongs to the room.
    pub async fn load_segment_content(
        &self,
        room_id: Uuid,
        segment_id: Uuid,
    ) -> Result<RecordingSegmentContent, RecordingQueryError> {
        self.ensure_room(room_id).await?;
        let segment = self
            .read
            .find_segment(room_id, segment_id)
            .await?
            .ok_or(RecordingQueryError::SegmentNotFound)?;
        if matches!(
            segment.status,
            RecordingSegmentStatus::Deleting | RecordingSegmentStatus::Deleted
        ) {
            return Err(RecordingQueryError::SegmentExpired);
        }
        if segment.status != RecordingSegmentStatus::Ready {
            return Err(RecordingQueryError::SegmentNotReady);
        }
        let target = self.storage.for_segment(segment.storage_profile_id).await?;
        let bytes = target
            .storage
            .get_bytes(&segment.object_key)
            .await?
            .ok_or(RecordingQueryError::SegmentContentNotFound)?;
        Ok(RecordingSegmentContent { segment, bytes })
    }

    /// Retry a failed segment once through the configured bounded upload attempts.
    pub async fn retry_segment(
        &self,
        room_id: Uuid,
        segment_id: Uuid,
    ) -> Result<RecordingSegment, RecordingQueryError> {
        let _guard = self.recovery_lock.lock().await;
        self.ensure_room(room_id).await?;
        let segment = self
            .read
            .find_segment(room_id, segment_id)
            .await?
            .ok_or(RecordingQueryError::SegmentNotFound)?;
        if segment.status != RecordingSegmentStatus::Failed {
            return Err(RecordingQueryError::SegmentNotRetryable);
        }
        let path = spool_segment_path(&self.spool_root, segment.run_id, segment.sequence);
        let target = self.storage.for_segment(segment.storage_profile_id).await?;
        upload_segment_file(
            &self.write,
            &target.storage,
            segment,
            &path,
            self.upload_attempts,
        )
        .await
        .map_err(RecordingQueryError::Recording)
    }

    /// Retry every pending or failed segment left from an earlier process.
    pub async fn recover_pending_segments(&self) -> Result<RecoveryReport, RecordingError> {
        let _guard = self.recovery_lock.lock().await;
        let segments = self.read.list_recoverable_segments().await?;
        let mut report = RecoveryReport::default();
        for segment in segments {
            report.attempted += 1;
            let segment_id = segment.id;
            let path = spool_segment_path(&self.spool_root, segment.run_id, segment.sequence);
            let target = match self.storage.for_segment(segment.storage_profile_id).await {
                Ok(target) => target,
                Err(error) => {
                    report.failed += 1;
                    tracing::warn!(%error, %segment_id, "recording segment recovery failed");
                    continue;
                }
            };
            match upload_segment_file(
                &self.write,
                &target.storage,
                segment,
                &path,
                self.upload_attempts,
            )
            .await
            {
                Ok(_) => report.recovered += 1,
                Err(error) => {
                    report.failed += 1;
                    tracing::warn!(%error, %segment_id, "recording segment recovery failed");
                }
            }
        }
        Ok(report)
    }

    async fn ensure_room(&self, room_id: Uuid) -> Result<(), RecordingQueryError> {
        match self.rooms.get_room(room_id).await {
            Ok(_) => Ok(()),
            Err(RoomServiceError::NotFound) => Err(RecordingQueryError::RoomNotFound),
            Err(RoomServiceError::Invalid(error)) => Err(RecordingQueryError::Invalid(error)),
            Err(RoomServiceError::Repository(error)) => Err(RecordingQueryError::Repository(error)),
            Err(RoomServiceError::AlreadyExists) => Err(RecordingQueryError::Repository(
                RepositoryError::InvalidData("unexpected room conflict".to_string()),
            )),
        }
    }
}

/// Use cases for stored danmaku history.
#[derive(Clone)]
pub struct DanmakuQueryService {
    rooms: Arc<RoomService>,
    messages: Arc<dyn DanmakuReadRepository>,
}

impl DanmakuQueryService {
    /// Create a danmaku history query service.
    pub fn new(rooms: Arc<RoomService>, messages: Arc<dyn DanmakuReadRepository>) -> Self {
        Self { rooms, messages }
    }

    /// List chat messages for a room, newest first, optionally filtered by live session.
    pub async fn list_messages(
        &self,
        room_id: Uuid,
        live_session_id: Option<Uuid>,
        page: PageRequest,
    ) -> Result<MonitoringPage<DanmakuMessage>, MonitoringQueryError> {
        match self.rooms.get_room(room_id).await {
            Ok(_) => {}
            Err(RoomServiceError::NotFound) => return Err(MonitoringQueryError::RoomNotFound),
            Err(RoomServiceError::Invalid(error)) => {
                return Err(MonitoringQueryError::Invalid(error));
            }
            Err(RoomServiceError::Repository(error)) => {
                return Err(MonitoringQueryError::Repository(error));
            }
            Err(RoomServiceError::AlreadyExists) => {
                return Err(MonitoringQueryError::Repository(
                    RepositoryError::InvalidData("unexpected room conflict".to_string()),
                ));
            }
        }
        let items = self
            .messages
            .list_messages(room_id, live_session_id, page.size(), page.offset())
            .await?;
        let total = self
            .messages
            .count_messages(room_id, live_session_id)
            .await?;
        Ok(MonitoringPage {
            items,
            total,
            page: page.page(),
            size: page.size(),
        })
    }
}
