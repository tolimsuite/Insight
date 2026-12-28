//! Port traits implemented by infrastructure adapters.

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use uuid::Uuid;

use crate::analytics::{AnalysisDetection, AnalysisSegmentState, HostFaceProfile, VideoAnalysis};
use crate::danmaku::DanmakuMessage;
use crate::platform::Platform;
use crate::recording::{RecordingRun, RecordingSegment};
use crate::room::MonitorRoom;
use crate::session::{LiveRoomObservation, LiveSession};
use crate::snapshot::{RoomSnapshot, ViewerHeat};

/// Errors a repository can return.
#[derive(Debug, thiserror::Error)]
pub enum RepositoryError {
    /// A unique business key is already in use.
    #[error("a record with the same unique key already exists")]
    AlreadyExists,
    /// A live session is already open for the room.
    #[error("a live session is already open for this room")]
    LiveSessionAlreadyOpen,
    /// A stored row cannot be converted back into a valid domain value.
    #[error("stored data is invalid: {0}")]
    InvalidData(String),
    /// The repository could not complete the operation.
    #[error("repository operation failed")]
    Unavailable(#[source] Box<dyn std::error::Error + Send + Sync>),
}

/// Persistence port for monitored rooms.
#[async_trait]
pub trait RoomRepository: Send + Sync {
    /// Insert a new room.
    async fn insert(&self, room: &MonitorRoom) -> Result<(), RepositoryError>;

    /// Find a room by its identifier.
    async fn find_by_id(&self, id: Uuid) -> Result<Option<MonitorRoom>, RepositoryError>;

    /// List rooms in a stable order.
    async fn list(&self, limit: u32, offset: u64) -> Result<Vec<MonitorRoom>, RepositoryError>;

    /// List all enabled rooms for monitoring.
    async fn list_enabled(&self) -> Result<Vec<MonitorRoom>, RepositoryError>;

    /// Count all rooms.
    async fn count(&self) -> Result<u64, RepositoryError>;

    /// Persist the mutable fields of a room. Returns whether the room exists.
    async fn update(&self, room: &MonitorRoom) -> Result<bool, RepositoryError>;

    /// Delete a room. Returns whether the room existed.
    async fn delete(&self, id: Uuid) -> Result<bool, RepositoryError>;
}

/// Persistence port for live sessions and room snapshots.
#[async_trait]
pub trait MonitoringRepository: Send + Sync {
    /// Find the currently open session for a room.
    async fn find_open_session(
        &self,
        room_id: Uuid,
    ) -> Result<Option<LiveSession>, RepositoryError>;

    /// Insert a newly started session.
    async fn insert_session(&self, session: &LiveSession) -> Result<(), RepositoryError>;

    /// Persist the latest state of an existing session.
    async fn update_session(&self, session: &LiveSession) -> Result<(), RepositoryError>;

    /// Persist one room observation.
    async fn insert_snapshot(&self, snapshot: &RoomSnapshot) -> Result<(), RepositoryError>;
}

/// Read-side queries over live sessions and snapshots.
#[async_trait]
pub trait MonitoringReadRepository: Send + Sync {
    /// Return the most recent snapshot for a room.
    async fn latest_snapshot(&self, room_id: Uuid)
    -> Result<Option<RoomSnapshot>, RepositoryError>;

    /// List snapshots for a room, newest first.
    async fn list_snapshots(
        &self,
        room_id: Uuid,
        limit: u32,
        offset: u64,
    ) -> Result<Vec<RoomSnapshot>, RepositoryError>;

    /// Count snapshots recorded for a room.
    async fn count_snapshots(&self, room_id: Uuid) -> Result<u64, RepositoryError>;

    /// Aggregate viewer counts into UTC-minute buckets and derive host-present windows.
    async fn viewer_heat(
        &self,
        room_id: Uuid,
        from: DateTime<Utc>,
        to: DateTime<Utc>,
    ) -> Result<ViewerHeat, RepositoryError>;

    /// List live sessions for a room, newest first.
    async fn list_sessions(
        &self,
        room_id: Uuid,
        limit: u32,
        offset: u64,
    ) -> Result<Vec<LiveSession>, RepositoryError>;

    /// Count live sessions recorded for a room.
    async fn count_sessions(&self, room_id: Uuid) -> Result<u64, RepositoryError>;
}

/// Errors returned by a platform live-status probe.
#[derive(Debug, thiserror::Error)]
pub enum LiveStatusProbeError {
    /// This probe does not support the room's platform.
    #[error("live status probe does not support platform `{0}`")]
    UnsupportedPlatform(Platform),
    /// The platform request failed before a usable response was received.
    #[error("live status request failed: {0}")]
    RequestFailed(String),
    /// The platform returned data that does not match the expected shape.
    #[error("unexpected live status response: {0}")]
    InvalidResponse(String),
}

/// Port implemented by platform-specific live-status collectors.
#[async_trait]
pub trait LiveStatusProbe: Send + Sync {
    /// Fetch the current live status and viewer count for a room.
    async fn probe(&self, room: &MonitorRoom) -> Result<LiveRoomObservation, LiveStatusProbeError>;
}

/// Port that resolves a temporary media URL for a live room.
#[async_trait]
pub trait LiveStreamProvider: Send + Sync {
    /// Return the current stream URL when the room is live.
    async fn resolve_stream_url(
        &self,
        room: &MonitorRoom,
    ) -> Result<Option<String>, LiveStatusProbeError>;
}

/// Persistence port for recording runs and finalized media segments.
#[async_trait]
pub trait RecordingRepository: Send + Sync {
    /// Insert a newly started recording run.
    async fn insert_run(&self, run: &RecordingRun) -> Result<(), RepositoryError>;

    /// Update an existing recording run.
    async fn update_run(&self, run: &RecordingRun) -> Result<(), RepositoryError>;

    /// Mark stale running attempts for a session as interrupted and return how many were changed.
    async fn interrupt_running_runs(
        &self,
        live_session_id: Uuid,
        ended_at: DateTime<Utc>,
        failure: &str,
    ) -> Result<u64, RepositoryError>;

    /// Insert a pending segment row before uploading its bytes.
    async fn insert_segment(&self, segment: &RecordingSegment) -> Result<(), RepositoryError>;

    /// Persist the latest upload state of a segment.
    async fn update_segment(&self, segment: &RecordingSegment) -> Result<(), RepositoryError>;
}

/// Read-side queries over recording runs and finalized segments.
#[async_trait]
pub trait RecordingReadRepository: Send + Sync {
    /// List recording runs for a room, newest first.
    async fn list_runs(
        &self,
        room_id: Uuid,
        limit: u32,
        offset: u64,
    ) -> Result<Vec<RecordingRun>, RepositoryError>;

    /// Count recording runs for a room.
    async fn count_runs(&self, room_id: Uuid) -> Result<u64, RepositoryError>;

    /// Find one recording run belonging to a room.
    async fn find_run(
        &self,
        room_id: Uuid,
        run_id: Uuid,
    ) -> Result<Option<RecordingRun>, RepositoryError>;

    /// List finalized segments of a run in playback order.
    async fn list_segments(
        &self,
        run_id: Uuid,
        limit: u32,
        offset: u64,
    ) -> Result<Vec<RecordingSegment>, RepositoryError>;

    /// Count finalized segments of a run.
    async fn count_segments(&self, run_id: Uuid) -> Result<u64, RepositoryError>;

    /// Find one segment only when its run belongs to the room.
    async fn find_segment(
        &self,
        room_id: Uuid,
        segment_id: Uuid,
    ) -> Result<Option<RecordingSegment>, RepositoryError>;

    /// List all pending or failed segments that can still be uploaded.
    async fn list_recoverable_segments(&self) -> Result<Vec<RecordingSegment>, RepositoryError>;
}

/// Errors returned by the recording object-storage port.
#[derive(Debug, thiserror::Error)]
pub enum RecordingStorageError {
    /// The storage adapter could not complete the operation.
    #[error("recording storage operation failed")]
    Unavailable(#[source] Box<dyn std::error::Error + Send + Sync>),
}

/// Port that stores finalized segment bytes outside PostgreSQL.
#[async_trait]
pub trait RecordingStorage: Send + Sync {
    /// Store bytes under a server-generated object key.
    async fn put_bytes(
        &self,
        object_key: &str,
        bytes: Vec<u8>,
    ) -> Result<(), RecordingStorageError>;

    /// Read stored bytes under a server-generated object key.
    async fn get_bytes(&self, object_key: &str) -> Result<Option<Vec<u8>>, RecordingStorageError>;

    /// Delete an object; an object that is already missing is treated as success.
    async fn delete_bytes(&self, object_key: &str) -> Result<(), RecordingStorageError>;
}

/// Persistence port for collected danmaku messages.
#[async_trait]
pub trait DanmakuRepository: Send + Sync {
    /// Store one validated chat message.
    async fn insert(&self, message: &DanmakuMessage) -> Result<(), RepositoryError>;
}

/// Read-side queries over stored danmaku messages.
#[async_trait]
pub trait DanmakuReadRepository: Send + Sync {
    /// List messages for a room, newest first, optionally restricted to one live session.
    async fn list_messages(
        &self,
        room_id: Uuid,
        live_session_id: Option<Uuid>,
        limit: u32,
        offset: u64,
    ) -> Result<Vec<DanmakuMessage>, RepositoryError>;

    /// Count messages for a room, optionally restricted to one live session.
    async fn count_messages(
        &self,
        room_id: Uuid,
        live_session_id: Option<Uuid>,
    ) -> Result<u64, RepositoryError>;
}

/// Persistence port for offline video-analysis runs and their detections.
#[async_trait]
pub trait AnalysisRepository: Send + Sync {
    /// Insert a newly started analysis run.
    async fn insert_analysis(&self, analysis: &VideoAnalysis) -> Result<(), RepositoryError>;

    /// Persist updated analysis state and aggregate counts.
    async fn update_analysis(&self, analysis: &VideoAnalysis) -> Result<(), RepositoryError>;

    /// Find one analysis run belonging to a room.
    async fn find_analysis(
        &self,
        room_id: Uuid,
        analysis_id: Uuid,
    ) -> Result<Option<VideoAnalysis>, RepositoryError>;

    /// List analysis runs for a room, newest first.
    async fn list_analyses(
        &self,
        room_id: Uuid,
        limit: u32,
        offset: u64,
    ) -> Result<Vec<VideoAnalysis>, RepositoryError>;

    /// Count analysis runs for a room.
    async fn count_analyses(&self, room_id: Uuid) -> Result<u64, RepositoryError>;

    /// Insert the detections for one completed analysis atomically.
    async fn insert_detections(
        &self,
        detections: &[AnalysisDetection],
    ) -> Result<(), RepositoryError>;

    /// List detections for an analysis in frame order.
    async fn list_detections(
        &self,
        analysis_id: Uuid,
    ) -> Result<Vec<AnalysisDetection>, RepositoryError>;

    /// List ready segments overlapping a time range with their latest analysis state.
    async fn list_analysis_segment_states(
        &self,
        room_id: Uuid,
        from: DateTime<Utc>,
        to: DateTime<Utc>,
    ) -> Result<Vec<AnalysisSegmentState>, RepositoryError>;

    /// List ready segments that still need analysis within a range.
    ///
    /// Segments with no analysis are always eligible. Failed segments are eligible only
    /// when `retry_failed` is true; completed or running segments are excluded.
    async fn list_backfill_candidates(
        &self,
        room_id: Uuid,
        from: DateTime<Utc>,
        to: DateTime<Utc>,
        retry_failed: bool,
        limit: u32,
    ) -> Result<Vec<AnalysisSegmentState>, RepositoryError>;
}

/// Persistence port for each room host's reference face embedding.
#[async_trait]
pub trait HostFaceRepository: Send + Sync {
    /// Load the enrolled reference face for a room.
    async fn get(&self, room_id: Uuid) -> Result<Option<HostFaceProfile>, RepositoryError>;

    /// Insert or replace the enrolled reference face for a room.
    async fn upsert(&self, profile: &HostFaceProfile) -> Result<(), RepositoryError>;

    /// Remove the enrolled reference face for a room. Returns whether one existed.
    async fn delete(&self, room_id: Uuid) -> Result<bool, RepositoryError>;
}

/// Persistence port linking Insight sessions to their BrainID central session.
#[async_trait]
pub trait BrainIdSessionLinkRepository: Send + Sync {
    /// Record the BrainID session hash (`sid` claim) that authorized an Insight session.
    async fn link_session(
        &self,
        insight_session_id: &str,
        brainid_sid: &str,
        subject: &str,
    ) -> Result<(), RepositoryError>;

    /// Revoke every Insight session linked to a BrainID session hash.
    ///
    /// The notification identifier makes duplicate deliveries idempotent. Returns the
    /// number of Insight sessions removed.
    async fn revoke_sessions(
        &self,
        brainid_sid: &str,
        notification_id: &str,
        subject: &str,
    ) -> Result<u64, RepositoryError>;
}
