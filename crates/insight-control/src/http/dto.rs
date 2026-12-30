//! Transport request and response types.

use std::collections::BTreeMap;

use chrono::{DateTime, Utc};
use insight_application::analytics::{
    AnalysisBackfillReport, AnalysisSummary, VideoAnalysisDetail,
};
use insight_application::endpoint::{
    BindingUpdateInput, EndpointDeviceView, EndpointPage, RegisteredAgent, ScreenshotUploadResult,
};
use insight_application::operations::{
    DeadLetterView, InboxRecord, InboxStats, OperationsPage, OutboxRecord, OutboxStats,
    ReplayReport,
};
use insight_application::query::{CurrentMonitoringStatus, MonitoringPage};
use insight_application::storage_settings::{
    StorageSettingsError, StorageSettingsInput, StorageSettingsSource, StorageSettingsView,
};
use insight_application::targets::RoomPage;
use insight_domain::alert::{HostLiveAlert, HostLiveState};
use insight_domain::analytics::{
    AnalysisDetection, HostFaceProfileMetadata, NormalizedBox, VideoAnalysis,
};
use insight_domain::danmaku::DanmakuMessage;
use insight_domain::endpoint::{
    AgentHeartbeat, AgentRegistration, Employee, EndpointBinding, EndpointCommand, EndpointEvent,
    EndpointPolicy, EndpointPolicyPatch, EndpointSummary, NewEndpointEvent, ScreenshotMetadata,
    ScreenshotUpload,
};
use insight_domain::error::DomainError;
use insight_domain::platform::Platform;
use insight_domain::recording::{RecordingRun, RecordingSegment};
use insight_domain::room::{MonitorRoom, MonitorRoomUpdate, NewMonitorRoom};
use insight_domain::session::LiveSession;
use insight_domain::snapshot::{RoomSnapshot, ViewerHeat};
use insight_shared::config::StorageProvider;
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::auth::SessionIdentity;
use crate::http::router::API_PREFIX;

/// Response body for the health endpoint.
#[derive(Debug, Serialize, ToSchema)]
pub struct HealthResponse {
    /// Liveness indicator; `ok` means the HTTP process is accepting requests.
    pub status: &'static str,
}

/// Request body for creating a monitored room.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct CreateRoomRequest {
    /// Platform identifier; only `douyin` is supported.
    pub platform: String,
    /// Room identifier within the platform.
    pub platform_room_id: String,
    /// Human-friendly room or streamer name.
    pub display_name: Option<String>,
    /// Public room URL.
    pub room_url: Option<String>,
    /// Whether the room is included in monitoring.
    #[serde(default = "enabled_by_default")]
    pub enabled: bool,
    /// Polling interval in seconds.
    pub poll_interval_secs: u32,
}

fn enabled_by_default() -> bool {
    true
}

impl CreateRoomRequest {
    /// Convert the request into validated domain creation input.
    pub fn into_input(self) -> Result<NewMonitorRoom, DomainError> {
        let platform = self.platform.parse::<Platform>()?;
        Ok(NewMonitorRoom {
            platform,
            platform_room_id: self.platform_room_id,
            display_name: self.display_name,
            room_url: self.room_url,
            enabled: self.enabled,
            poll_interval_secs: self.poll_interval_secs,
        })
    }
}

/// Request body for replacing the mutable fields of a room.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct UpdateRoomRequest {
    /// Human-friendly room or streamer name.
    pub display_name: Option<String>,
    /// Public room URL.
    pub room_url: Option<String>,
    /// Whether the room is included in monitoring.
    pub enabled: bool,
    /// Polling interval in seconds.
    pub poll_interval_secs: u32,
}

impl From<UpdateRoomRequest> for MonitorRoomUpdate {
    fn from(request: UpdateRoomRequest) -> Self {
        Self {
            display_name: request.display_name,
            room_url: request.room_url,
            enabled: request.enabled,
            poll_interval_secs: request.poll_interval_secs,
        }
    }
}

/// Query parameters for a paginated room listing.
#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
#[serde(rename_all = "camelCase")]
pub struct ListRoomsQuery {
    /// One-based page number.
    pub page: Option<u32>,
    /// Page size, at most 100.
    pub size: Option<u32>,
}

/// Query parameters of the OIDC callback.
#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct CallbackQuery {
    /// Authorization code returned by BrainID.
    pub code: Option<String>,
    /// Opaque state returned by BrainID.
    pub state: Option<String>,
    /// OAuth error code returned by BrainID.
    pub error: Option<String>,
}

/// Representation of a monitored room.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct RoomResponse {
    /// Room identifier.
    pub id: Uuid,
    /// Platform identifier.
    pub platform: String,
    /// Room identifier within the platform.
    pub platform_room_id: String,
    /// Human-friendly room or streamer name.
    pub display_name: Option<String>,
    /// Public room URL.
    pub room_url: Option<String>,
    /// Whether the room is included in monitoring.
    pub enabled: bool,
    /// Polling interval in seconds.
    pub poll_interval_secs: u32,
    /// Creation timestamp.
    pub created_at: DateTime<Utc>,
    /// Last update timestamp.
    pub updated_at: DateTime<Utc>,
}

impl From<MonitorRoom> for RoomResponse {
    fn from(room: MonitorRoom) -> Self {
        Self {
            id: room.id,
            platform: room.platform.to_string(),
            platform_room_id: room.platform_room_id,
            display_name: room.display_name,
            room_url: room.room_url,
            enabled: room.enabled,
            poll_interval_secs: room.poll_interval_secs,
            created_at: room.created_at,
            updated_at: room.updated_at,
        }
    }
}

/// One page of monitored rooms.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct RoomListResponse {
    /// Rooms on this page.
    pub items: Vec<RoomResponse>,
    /// Total number of rooms.
    pub total: u64,
    /// One-based page number.
    pub page: u32,
    /// Page size.
    pub size: u32,
}

impl From<RoomPage> for RoomListResponse {
    fn from(page: RoomPage) -> Self {
        Self {
            items: page.items.into_iter().map(RoomResponse::from).collect(),
            total: page.total,
            page: page.page,
            size: page.size,
        }
    }
}

/// Latest known monitoring state for one room.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct CurrentMonitoringResponse {
    /// Room identifier.
    pub room_id: Uuid,
    /// Latest live state, or null before the first observation.
    pub live: Option<bool>,
    /// Latest viewer count, when reported.
    pub viewer_count: Option<u32>,
    /// Time of the latest observation.
    pub captured_at: Option<DateTime<Utc>>,
    /// Open live session, when currently live.
    pub live_session_id: Option<Uuid>,
    /// Start time of the open live session, when currently live.
    pub live_started_at: Option<DateTime<Utc>>,
}

impl From<CurrentMonitoringStatus> for CurrentMonitoringResponse {
    fn from(status: CurrentMonitoringStatus) -> Self {
        Self {
            room_id: status.room_id,
            live: status.status.map(|status| status.is_live()),
            viewer_count: status.viewer_count,
            captured_at: status.captured_at,
            live_session_id: status.live_session_id,
            live_started_at: status.live_started_at,
        }
    }
}

/// A temporary browser-playable URL for the room's current live stream.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct LiveStreamResponse {
    /// Short-lived FLV media URL resolved from the platform's live room data.
    pub url: String,
}

/// One recorded room status and viewer-count snapshot.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct RoomSnapshotResponse {
    /// Snapshot identifier.
    pub id: Uuid,
    /// Room this observation belongs to.
    pub room_id: Uuid,
    /// Live session linked to the observation, when known.
    pub live_session_id: Option<Uuid>,
    /// Observation time.
    pub captured_at: DateTime<Utc>,
    /// Observed live state: `live` or `offline`.
    pub status: String,
    /// Observed viewer count, when reported.
    pub viewer_count: Option<u32>,
}

impl From<RoomSnapshot> for RoomSnapshotResponse {
    fn from(snapshot: RoomSnapshot) -> Self {
        Self {
            id: snapshot.id,
            room_id: snapshot.room_id,
            live_session_id: snapshot.live_session_id,
            captured_at: snapshot.captured_at,
            status: snapshot.status.as_str().to_string(),
            viewer_count: snapshot.viewer_count,
        }
    }
}

/// One page of room snapshots.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct SnapshotListResponse {
    /// Snapshots on this page.
    pub items: Vec<RoomSnapshotResponse>,
    /// Total number of snapshots for the room.
    pub total: u64,
    /// One-based page number.
    pub page: u32,
    /// Requested page size.
    pub size: u32,
}

impl From<MonitoringPage<RoomSnapshot>> for SnapshotListResponse {
    fn from(page: MonitoringPage<RoomSnapshot>) -> Self {
        Self {
            items: page
                .items
                .into_iter()
                .map(RoomSnapshotResponse::from)
                .collect(),
            total: page.total,
            page: page.page,
            size: page.size,
        }
    }
}

/// Query parameters for a room viewer-heat time range.
#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
#[serde(rename_all = "camelCase")]
pub struct ViewerHeatQuery {
    /// Inclusive start of the range (RFC 3339).
    pub from: DateTime<Utc>,
    /// Exclusive end of the range (RFC 3339).
    pub to: DateTime<Utc>,
}

/// Viewer counts aggregated into one UTC minute.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ViewerHeatBucketResponse {
    /// Inclusive bucket start.
    pub started_at: DateTime<Utc>,
    /// Exclusive bucket end.
    pub ended_at: DateTime<Utc>,
    /// Highest viewer count reported in the bucket.
    pub max_viewers: u32,
    /// Mean viewer count across snapshots that reported a count.
    pub average_viewers: f64,
    /// Number of live snapshots with a viewer count in the bucket.
    pub sample_count: u32,
}

/// One host-present window over the requested range.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct HostPresenceIntervalResponse {
    /// Inclusive start of the window.
    pub started_at: DateTime<Utc>,
    /// Exclusive end, or null while the host is still present.
    pub ended_at: Option<DateTime<Utc>>,
}

/// Viewer heat and host-presence evidence for one room time range.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ViewerHeatResponse {
    /// Room whose snapshots were aggregated.
    pub room_id: Uuid,
    /// Inclusive start of the requested range.
    pub from: DateTime<Utc>,
    /// Exclusive end of the requested range.
    pub to: DateTime<Utc>,
    /// Width of each viewer-count bucket in seconds.
    pub bucket_seconds: u32,
    /// Aggregated viewer counts in ascending time order; empty buckets are omitted.
    pub buckets: Vec<ViewerHeatBucketResponse>,
    /// Host-present windows derived from host-live transition alerts.
    pub host_intervals: Vec<HostPresenceIntervalResponse>,
}

impl ViewerHeatResponse {
    /// Build a transport response from the aggregated heat and requested range.
    pub fn new(room_id: Uuid, from: DateTime<Utc>, to: DateTime<Utc>, heat: ViewerHeat) -> Self {
        Self {
            room_id,
            from,
            to,
            bucket_seconds: 60,
            buckets: heat
                .buckets
                .into_iter()
                .map(|bucket| ViewerHeatBucketResponse {
                    started_at: bucket.started_at,
                    ended_at: bucket.ended_at,
                    max_viewers: bucket.max_viewers,
                    average_viewers: bucket.average_viewers,
                    sample_count: bucket.sample_count,
                })
                .collect(),
            host_intervals: heat
                .host_intervals
                .into_iter()
                .map(|interval| HostPresenceIntervalResponse {
                    started_at: interval.started_at,
                    ended_at: interval.ended_at,
                })
                .collect(),
        }
    }
}

/// One live session of a room.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct LiveSessionResponse {
    /// Session identifier.
    pub id: Uuid,
    /// Room this session belongs to.
    pub room_id: Uuid,
    /// When the session was first observed live.
    pub started_at: DateTime<Utc>,
    /// Latest time the session was observed live.
    pub last_seen_live_at: DateTime<Utc>,
    /// Session end time, or null while still live.
    pub ended_at: Option<DateTime<Utc>>,
}

impl From<LiveSession> for LiveSessionResponse {
    fn from(session: LiveSession) -> Self {
        Self {
            id: session.id,
            room_id: session.room_id,
            started_at: session.started_at,
            last_seen_live_at: session.last_seen_live_at,
            ended_at: session.ended_at,
        }
    }
}

/// One page of live sessions.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct LiveSessionListResponse {
    /// Sessions on this page.
    pub items: Vec<LiveSessionResponse>,
    /// Total number of sessions for the room.
    pub total: u64,
    /// One-based page number.
    pub page: u32,
    /// Requested page size.
    pub size: u32,
}

impl From<MonitoringPage<LiveSession>> for LiveSessionListResponse {
    fn from(page: MonitoringPage<LiveSession>) -> Self {
        Self {
            items: page
                .items
                .into_iter()
                .map(LiveSessionResponse::from)
                .collect(),
            total: page.total,
            page: page.page,
            size: page.size,
        }
    }
}

/// One realtime danmaku message pushed over a WebSocket.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct DanmakuMessageResponse {
    /// Local message identifier.
    pub id: Uuid,
    /// Room that produced the message.
    pub room_id: Uuid,
    /// Live session active when the message was received.
    pub live_session_id: Option<Uuid>,
    /// Display name of the sender, when observed.
    pub username: Option<String>,
    /// Untrusted chat message text.
    pub content: String,
    /// When this process received the message.
    pub received_at: DateTime<Utc>,
}

impl From<DanmakuMessage> for DanmakuMessageResponse {
    fn from(message: DanmakuMessage) -> Self {
        Self {
            id: message.id,
            room_id: message.room_id,
            live_session_id: message.live_session_id,
            username: message.username,
            content: message.content,
            received_at: message.received_at,
        }
    }
}

/// Query parameters for a room's stored danmaku history.
#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
#[serde(rename_all = "camelCase")]
pub struct DanmakuHistoryQuery {
    /// One-based page number.
    pub page: Option<u32>,
    /// Page size, at most 100.
    pub size: Option<u32>,
    /// Restrict history to one live session of the room.
    pub live_session_id: Option<Uuid>,
}

/// One page of stored danmaku messages.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct DanmakuMessageListResponse {
    /// Messages on this page, newest first.
    pub items: Vec<DanmakuMessageResponse>,
    /// Total number of matching messages.
    pub total: u64,
    /// One-based page number.
    pub page: u32,
    /// Requested page size.
    pub size: u32,
}

impl From<MonitoringPage<DanmakuMessage>> for DanmakuMessageListResponse {
    fn from(page: MonitoringPage<DanmakuMessage>) -> Self {
        Self {
            items: page
                .items
                .into_iter()
                .map(DanmakuMessageResponse::from)
                .collect(),
            total: page.total,
            page: page.page,
            size: page.size,
        }
    }
}

/// One recording run attempt for a room.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct RecordingRunResponse {
    /// Recording run identifier.
    pub id: Uuid,
    /// Room this run belongs to.
    pub room_id: Uuid,
    /// Live session covered by this run.
    pub live_session_id: Uuid,
    /// Recording state: `running`, `completed`, `failed`, or `interrupted`.
    pub status: String,
    /// When the recorder process started.
    pub started_at: DateTime<Utc>,
    /// When the recording ended, if finished.
    pub ended_at: Option<DateTime<Utc>>,
    /// Process exit code, when available.
    pub exit_code: Option<i32>,
    /// Short failure description without secrets.
    pub failure: Option<String>,
}

impl From<RecordingRun> for RecordingRunResponse {
    fn from(run: RecordingRun) -> Self {
        Self {
            id: run.id,
            room_id: run.room_id,
            live_session_id: run.live_session_id,
            status: run.status.as_str().to_string(),
            started_at: run.started_at,
            ended_at: run.ended_at,
            exit_code: run.exit_code,
            failure: run.failure,
        }
    }
}

/// One page of recording runs for a room.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct RecordingRunListResponse {
    /// Runs on this page, newest first.
    pub items: Vec<RecordingRunResponse>,
    /// Total number of runs for the room.
    pub total: u64,
    /// One-based page number.
    pub page: u32,
    /// Requested page size.
    pub size: u32,
}

impl From<MonitoringPage<RecordingRun>> for RecordingRunListResponse {
    fn from(page: MonitoringPage<RecordingRun>) -> Self {
        Self {
            items: page
                .items
                .into_iter()
                .map(RecordingRunResponse::from)
                .collect(),
            total: page.total,
            page: page.page,
            size: page.size,
        }
    }
}

/// One finalized recording segment and its playback endpoint.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct RecordingSegmentResponse {
    /// Recording segment identifier.
    pub id: Uuid,
    /// Recording run that produced this segment.
    pub run_id: Uuid,
    /// Zero-based order within the run.
    pub sequence: u32,
    /// MIME type of the segment bytes.
    pub content_type: String,
    /// Stored size when written successfully.
    pub byte_size: Option<u64>,
    /// Hex SHA-256 checksum when known.
    pub sha256: Option<String>,
    /// Segment start timestamp.
    pub started_at: DateTime<Utc>,
    /// Segment end timestamp.
    pub ended_at: DateTime<Utc>,
    /// Lifecycle state: `pending`, `ready`, `failed`, `deleting`, or `deleted`.
    pub status: String,
    /// Last upload failure, if any.
    pub failure: Option<String>,
    /// Number of retention deletion attempts started.
    pub deletion_attempts: u32,
    /// Last retention deletion failure, if any.
    pub deletion_failure: Option<String>,
    /// When retention first marked this segment for deletion.
    pub deletion_started_at: Option<DateTime<Utc>>,
    /// When retention finished deleting the stored object.
    pub deleted_at: Option<DateTime<Utc>>,
    /// Total upload attempts made so far.
    pub attempts: u32,
    /// When the object became ready.
    pub uploaded_at: Option<DateTime<Utc>>,
    /// Admin endpoint that serves this segment's bytes.
    pub content_url: String,
}

impl RecordingSegmentResponse {
    /// Convert segment metadata and build its playback path for the owning room.
    pub fn from_segment(room_id: Uuid, segment: RecordingSegment) -> Self {
        let content_url = format!(
            "{API_PREFIX}/rooms/{room_id}/recording-segments/{}/content",
            segment.id
        );
        Self {
            id: segment.id,
            run_id: segment.run_id,
            sequence: segment.sequence,
            content_type: segment.content_type,
            byte_size: segment.byte_size,
            sha256: segment.sha256,
            started_at: segment.started_at,
            ended_at: segment.ended_at,
            status: segment.status.as_str().to_string(),
            failure: segment.failure,
            deletion_attempts: segment.deletion_attempts,
            deletion_failure: segment.deletion_failure,
            deletion_started_at: segment.deletion_started_at,
            deleted_at: segment.deleted_at,
            attempts: segment.attempts,
            uploaded_at: segment.uploaded_at,
            content_url,
        }
    }
}

/// One page of finalized recording segments in playback order.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct RecordingSegmentListResponse {
    /// Segments on this page, in recording order.
    pub items: Vec<RecordingSegmentResponse>,
    /// Total number of segments for the run.
    pub total: u64,
    /// One-based page number.
    pub page: u32,
    /// Requested page size.
    pub size: u32,
}

impl RecordingSegmentListResponse {
    /// Convert a page of segments for one room's recording run.
    pub fn from_page(room_id: Uuid, page: MonitoringPage<RecordingSegment>) -> Self {
        Self {
            items: page
                .items
                .into_iter()
                .map(|segment| RecordingSegmentResponse::from_segment(room_id, segment))
                .collect(),
            total: page.total,
            page: page.page,
            size: page.size,
        }
    }
}

/// One offline analysis attempt over a recording segment.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AnalysisRunResponse {
    /// Analysis run identifier.
    pub id: Uuid,
    /// Room whose recording is analyzed.
    pub room_id: Uuid,
    /// Live session that produced the recorded segment.
    pub live_session_id: Uuid,
    /// Finalized recording segment analyzed by this run.
    pub segment_id: Uuid,
    /// Analysis state: `running`, `completed`, or `failed`.
    pub status: String,
    /// Sampling interval in seconds used for this analysis.
    pub frame_interval_secs: u32,
    /// Number of frames sampled.
    pub sampled_frames: u32,
    /// Number of persisted person detections.
    pub person_detections: u32,
    /// Number of persisted face detections.
    pub face_detections: u32,
    /// Number of face detections matching the enrolled host profile.
    pub matched_faces: u32,
    /// When the analysis started.
    pub started_at: DateTime<Utc>,
    /// When the analysis reached a terminal state.
    pub completed_at: Option<DateTime<Utc>>,
    /// Short failure description without biometric values.
    pub failure: Option<String>,
}

impl From<VideoAnalysis> for AnalysisRunResponse {
    fn from(analysis: VideoAnalysis) -> Self {
        Self {
            id: analysis.id,
            room_id: analysis.room_id,
            live_session_id: analysis.live_session_id,
            segment_id: analysis.segment_id,
            status: analysis.status.as_str().to_string(),
            frame_interval_secs: analysis.frame_interval_secs,
            sampled_frames: analysis.sampled_frames,
            person_detections: analysis.person_detections,
            face_detections: analysis.face_detections,
            matched_faces: analysis.matched_faces,
            started_at: analysis.started_at,
            completed_at: analysis.completed_at,
            failure: analysis.failure,
        }
    }
}

/// One page of offline analysis runs for a room.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AnalysisRunListResponse {
    /// Analysis runs on this page, newest first.
    pub items: Vec<AnalysisRunResponse>,
    /// Total number of runs for the room.
    pub total: u64,
    /// One-based page number.
    pub page: u32,
    /// Requested page size.
    pub size: u32,
}

impl From<MonitoringPage<VideoAnalysis>> for AnalysisRunListResponse {
    fn from(page: MonitoringPage<VideoAnalysis>) -> Self {
        Self {
            items: page
                .items
                .into_iter()
                .map(AnalysisRunResponse::from)
                .collect(),
            total: page.total,
            page: page.page,
            size: page.size,
        }
    }
}

/// A normalized frame bounding box.
#[derive(Debug, Serialize, ToSchema)]
pub struct AnalysisBoundingBoxResponse {
    /// Left edge in the range 0..=1.
    pub x1: f32,
    /// Top edge in the range 0..=1.
    pub y1: f32,
    /// Right edge in the range 0..=1.
    pub x2: f32,
    /// Bottom edge in the range 0..=1.
    pub y2: f32,
}

impl From<NormalizedBox> for AnalysisBoundingBoxResponse {
    fn from(bounds: NormalizedBox) -> Self {
        Self {
            x1: bounds.x1,
            y1: bounds.y1,
            x2: bounds.x2,
            y2: bounds.y2,
        }
    }
}

/// One person or face detection from a sampled frame.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AnalysisDetectionResponse {
    /// Detection identifier.
    pub id: Uuid,
    /// Analysis run that produced the detection.
    pub analysis_id: Uuid,
    /// Zero-based sampled frame index.
    pub frame_index: u32,
    /// Timestamp of the sampled frame within the recording.
    pub frame_timestamp: DateTime<Utc>,
    /// Detection kind: `person` or `face`.
    pub kind: String,
    /// Normalized bounding box in the sampled frame.
    pub bounding_box: AnalysisBoundingBoxResponse,
    /// Detector confidence in the range 0..=1.
    pub confidence: f32,
    /// Detection model name.
    pub model_name: String,
    /// Detection model version.
    pub model_version: String,
    /// Cosine similarity to the room host embedding, for face detections when enrolled.
    pub similarity: Option<f32>,
    /// Whether the similarity passed the configured host match threshold.
    pub matched: Option<bool>,
}

impl From<AnalysisDetection> for AnalysisDetectionResponse {
    fn from(detection: AnalysisDetection) -> Self {
        Self {
            id: detection.id,
            analysis_id: detection.analysis_id,
            frame_index: detection.frame_index,
            frame_timestamp: detection.frame_timestamp,
            kind: detection.kind.as_str().to_string(),
            bounding_box: AnalysisBoundingBoxResponse::from(detection.bounds),
            confidence: detection.confidence,
            model_name: detection.model_name,
            model_version: detection.model_version,
            similarity: detection.similarity,
            matched: detection.matched,
        }
    }
}

/// One analysis run with all of its detections.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AnalysisRunDetailResponse {
    /// Aggregate analysis state and counts.
    pub analysis: AnalysisRunResponse,
    /// Detections in sampled frame order.
    pub detections: Vec<AnalysisDetectionResponse>,
}

impl From<VideoAnalysisDetail> for AnalysisRunDetailResponse {
    fn from(detail: VideoAnalysisDetail) -> Self {
        Self {
            analysis: AnalysisRunResponse::from(detail.analysis),
            detections: detail
                .detections
                .into_iter()
                .map(AnalysisDetectionResponse::from)
                .collect(),
        }
    }
}

/// Non-biometric metadata about a room's enrolled host reference face.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct HostFaceProfileResponse {
    /// Whether this room currently has an enrolled host face.
    pub enrolled: bool,
    /// Embedding model name, when enrolled.
    pub model_name: Option<String>,
    /// Embedding model version, when enrolled.
    pub model_version: Option<String>,
    /// Number of embedding dimensions, when enrolled.
    pub dimensions: Option<usize>,
    /// Last enrollment time, when enrolled.
    pub updated_at: Option<DateTime<Utc>>,
}

impl From<Option<HostFaceProfileMetadata>> for HostFaceProfileResponse {
    fn from(profile: Option<HostFaceProfileMetadata>) -> Self {
        match profile {
            Some(profile) => Self {
                enrolled: true,
                model_name: Some(profile.model_name),
                model_version: Some(profile.model_version),
                dimensions: Some(profile.dimensions),
                updated_at: Some(profile.updated_at),
            },
            None => Self {
                enrolled: false,
                model_name: None,
                model_version: None,
                dimensions: None,
                updated_at: None,
            },
        }
    }
}

/// Identity attached to the current server-side session.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct CurrentUserResponse {
    /// Stable subject identifier from the validated ID token.
    pub subject: String,
    /// Preferred username from the validated ID token.
    pub username: Option<String>,
    /// The validated BrainID `user_type` claim, when present and known.
    pub user_type: Option<String>,
}

impl From<SessionIdentity> for CurrentUserResponse {
    fn from(identity: SessionIdentity) -> Self {
        Self {
            subject: identity.subject,
            username: identity.username,
            user_type: identity.user_type.map(|value| value.as_str().to_string()),
        }
    }
}

/// Result of revoking the current server-side session.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct LogoutResponse {
    /// BrainID end-session URL the browser must visit to finish logout.
    pub logout_url: String,
}

/// RFC 9457 problem details returned for every API error.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ProblemDetails {
    /// URI identifying the problem type.
    #[serde(rename = "type")]
    pub type_uri: String,
    /// Short, human-readable summary of the problem.
    pub title: String,
    /// HTTP status code.
    pub status: u16,
    /// Human-readable explanation for client errors.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    /// Stable machine-readable error code.
    pub code: String,
    /// Trace identifier for correlation with logs.
    pub trace_id: String,
}

/// Counts for outbox delivery state.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct OutboxStatsResponse {
    /// Unpublished rows due and unclaimed.
    pub pending: u64,
    /// Unpublished rows waiting for their backoff time.
    pub scheduled: u64,
    /// Unpublished rows owned by an active claim lease.
    pub claimed: u64,
    /// Rows confirmed and marked published.
    pub published: u64,
}

/// One outbox row shown to an operator.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct OutboxRecordResponse {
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
    /// When a broker-confirmed row was marked published.
    pub published_at: Option<DateTime<Utc>>,
    /// When the row was created.
    pub created_at: DateTime<Utc>,
}

/// Outbox counts and one page of recent rows.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct OutboxOperationsResponse {
    /// Current delivery-state counts.
    pub counts: OutboxStatsResponse,
    /// Recent outbox rows.
    pub items: Vec<OutboxRecordResponse>,
    /// Total number of outbox rows.
    pub total: u64,
    /// One-based page number.
    pub page: u32,
    /// Requested page size.
    pub size: u32,
}

/// Counts for inbox completion state.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct InboxStatsResponse {
    /// Claims not completed yet.
    pub in_progress: u64,
    /// Messages marked completed by a consumer.
    pub completed: u64,
}

/// One consumer inbox row shown to an operator.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct InboxRecordResponse {
    /// Stable consumer name.
    pub consumer_name: String,
    /// Envelope message identifier.
    pub message_id: Uuid,
    /// When the current claim was taken.
    pub claimed_at: DateTime<Utc>,
    /// When processing completed, if it did.
    pub completed_at: Option<DateTime<Utc>>,
}

/// Inbox counts and one page of recent rows.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct InboxOperationsResponse {
    /// Current completion-state counts.
    pub counts: InboxStatsResponse,
    /// Recent inbox rows.
    pub items: Vec<InboxRecordResponse>,
    /// Total number of inbox rows.
    pub total: u64,
    /// One-based page number.
    pub page: u32,
    /// Requested page size.
    pub size: u32,
}

/// One dead-letter message returned for inspection.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct DeadLetterResponse {
    /// Envelope message id when the payload is a valid event envelope.
    pub message_id: Option<Uuid>,
    /// Envelope event type when the payload is a valid event envelope.
    pub event_type: Option<String>,
    /// Retry counter carried by dead-letter headers.
    pub retry_count: u32,
    /// Whether RabbitMQ marked the delivery as redelivered.
    pub redelivered: bool,
    /// Raw message payload for diagnosis.
    pub payload: String,
}

/// Query parameters for dead-letter listing.
#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
#[serde(rename_all = "camelCase")]
pub struct DeadLetterQuery {
    /// Maximum number of dead letters to inspect; clamped to 1..=100.
    pub limit: Option<u16>,
}

/// Bounded dead-letter list response.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct DeadLetterListResponse {
    /// Inspected dead letters, still retained in the DLQ.
    pub items: Vec<DeadLetterResponse>,
    /// Number of items returned.
    pub count: u32,
}

/// Request body for bounded dead-letter replay.
#[derive(Debug, Default, Deserialize, ToSchema)]
#[serde(default, rename_all = "camelCase")]
pub struct ReplayDeadLettersRequest {
    /// Maximum number of dead letters to process; clamped to 1..=100.
    pub limit: Option<u16>,
}

/// Outcome counts of a dead-letter replay.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ReplayDeadLettersResponse {
    /// Dead letters confirmed back to the main exchange and acked.
    pub replayed: u32,
    /// Invalid dead letters left in place.
    pub skipped: u32,
}

impl From<OutboxStats> for OutboxStatsResponse {
    fn from(stats: OutboxStats) -> Self {
        Self {
            pending: stats.pending,
            scheduled: stats.scheduled,
            claimed: stats.claimed,
            published: stats.published,
        }
    }
}

impl From<OutboxRecord> for OutboxRecordResponse {
    fn from(record: OutboxRecord) -> Self {
        Self {
            id: record.id,
            message_id: record.message_id,
            dedup_key: record.dedup_key,
            event_type: record.event_type,
            attempts: record.attempts,
            available_at: record.available_at,
            claimed_by: record.claimed_by,
            claimed_until: record.claimed_until,
            last_error: record.last_error,
            published_at: record.published_at,
            created_at: record.created_at,
        }
    }
}

impl OutboxOperationsResponse {
    /// Build a response from aggregate counts and one data page.
    pub fn from_parts(stats: OutboxStats, data: OperationsPage<OutboxRecord>) -> Self {
        Self {
            counts: stats.into(),
            items: data.items.into_iter().map(Into::into).collect(),
            total: data.total,
            page: data.page,
            size: data.size,
        }
    }
}

impl From<InboxStats> for InboxStatsResponse {
    fn from(stats: InboxStats) -> Self {
        Self {
            in_progress: stats.in_progress,
            completed: stats.completed,
        }
    }
}

impl From<InboxRecord> for InboxRecordResponse {
    fn from(record: InboxRecord) -> Self {
        Self {
            consumer_name: record.consumer_name,
            message_id: record.message_id,
            claimed_at: record.claimed_at,
            completed_at: record.completed_at,
        }
    }
}

impl InboxOperationsResponse {
    /// Build a response from aggregate counts and one data page.
    pub fn from_parts(stats: InboxStats, data: OperationsPage<InboxRecord>) -> Self {
        Self {
            counts: stats.into(),
            items: data.items.into_iter().map(Into::into).collect(),
            total: data.total,
            page: data.page,
            size: data.size,
        }
    }
}

impl From<DeadLetterView> for DeadLetterResponse {
    fn from(view: DeadLetterView) -> Self {
        Self {
            message_id: view.message_id,
            event_type: view.event_type,
            retry_count: view.retry_count,
            redelivered: view.redelivered,
            payload: view.payload,
        }
    }
}

impl From<ReplayReport> for ReplayDeadLettersResponse {
    fn from(report: ReplayReport) -> Self {
        Self {
            replayed: report.replayed,
            skipped: report.skipped,
        }
    }
}

/// Request body for bounded room analysis backfill.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AnalysisBackfillRequest {
    /// Inclusive start of the segment time window.
    pub from: DateTime<Utc>,
    /// Exclusive end of the segment time window.
    pub to: DateTime<Utc>,
    /// Whether segments whose latest analysis failed should be retried.
    #[serde(default)]
    pub retry_failed: bool,
    /// Maximum number of segments to analyze (default 20, maximum 100).
    pub limit: Option<u32>,
}

/// One segment that failed during a backfill call.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AnalysisBackfillFailureResponse {
    /// Recording segment identifier.
    pub segment_id: Uuid,
    /// Safe error summary without biometric values.
    pub error: String,
}

/// Outcome of one bounded room analysis backfill call.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AnalysisBackfillResponse {
    /// Room whose segments were backfilled.
    pub room_id: Uuid,
    /// Inclusive start of the requested time window.
    pub from: DateTime<Utc>,
    /// Exclusive end of the requested time window.
    pub to: DateTime<Utc>,
    /// Whether failed segments were eligible for retry.
    pub retry_failed: bool,
    /// Maximum number of selected segments.
    pub limit: u32,
    /// Number of candidate segments selected for this call.
    pub selected: u32,
    /// Number of analyses that completed.
    pub completed: u32,
    /// Number of analyses that failed during this call.
    pub failed: u32,
    /// Whether the candidate query filled the requested limit.
    pub limit_reached: bool,
    /// Failures in candidate order.
    pub failures: Vec<AnalysisBackfillFailureResponse>,
}

impl From<AnalysisBackfillReport> for AnalysisBackfillResponse {
    fn from(report: AnalysisBackfillReport) -> Self {
        Self {
            room_id: report.room_id,
            from: report.from,
            to: report.to,
            retry_failed: report.retry_failed,
            limit: report.limit,
            selected: report.selected,
            completed: report.completed,
            failed: report.failed,
            limit_reached: report.limit_reached,
            failures: report
                .failures
                .into_iter()
                .map(|failure| AnalysisBackfillFailureResponse {
                    segment_id: failure.segment_id,
                    error: failure.error,
                })
                .collect(),
        }
    }
}

/// Query parameters for a room time-range analysis summary.
#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
#[serde(rename_all = "camelCase")]
pub struct AnalysisSummaryQuery {
    /// Inclusive start of the summary range (RFC 3339).
    pub from: DateTime<Utc>,
    /// Exclusive end of the summary range (RFC 3339).
    pub to: DateTime<Utc>,
    /// Bucket width in seconds (default 3600).
    pub bucket_secs: Option<u32>,
}

/// Aggregated latest-analysis state for one time bucket.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AnalysisSummaryBucketResponse {
    /// Bucket start time.
    pub start: DateTime<Utc>,
    /// Bucket end time.
    pub end: DateTime<Utc>,
    /// Ready segments whose clipped start falls in this bucket.
    pub total_segments: u64,
    /// Segments whose latest analysis completed.
    pub analyzed_segments: u64,
    /// Segments whose latest analysis is still running.
    pub running_segments: u64,
    /// Segments whose latest analysis failed.
    pub failed_segments: u64,
    /// Segments with no analysis run.
    pub unanalyzed_segments: u64,
    /// Completed segments with at least one host-face match.
    pub host_present_segments: u64,
    /// Clipped duration covered by host-present completed segments.
    pub host_present_seconds: u64,
}

/// Time-range analysis summary used as host-live evidence.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AnalysisSummaryResponse {
    /// Room whose recording analyses were summarized.
    pub room_id: Uuid,
    /// Inclusive start of the summary range.
    pub from: DateTime<Utc>,
    /// Exclusive end of the summary range.
    pub to: DateTime<Utc>,
    /// Bucket width in seconds.
    pub bucket_secs: u32,
    /// Ready segments in the range.
    pub total_segments: u64,
    /// Segments whose latest analysis completed.
    pub analyzed_segments: u64,
    /// Segments whose latest analysis is still running.
    pub running_segments: u64,
    /// Segments whose latest analysis failed.
    pub failed_segments: u64,
    /// Segments with no analysis run.
    pub unanalyzed_segments: u64,
    /// Completed segments with at least one host-face match.
    pub host_present_segments: u64,
    /// Clipped duration covered by host-present completed segments.
    pub host_present_seconds: u64,
    /// Per-bucket aggregates in ascending time order.
    pub buckets: Vec<AnalysisSummaryBucketResponse>,
}

impl From<AnalysisSummary> for AnalysisSummaryResponse {
    fn from(summary: AnalysisSummary) -> Self {
        Self {
            room_id: summary.room_id,
            from: summary.from,
            to: summary.to,
            bucket_secs: summary.bucket_secs,
            total_segments: summary.total_segments,
            analyzed_segments: summary.analyzed_segments,
            running_segments: summary.running_segments,
            failed_segments: summary.failed_segments,
            unanalyzed_segments: summary.unanalyzed_segments,
            host_present_segments: summary.host_present_segments,
            host_present_seconds: summary.host_present_seconds,
            buckets: summary
                .buckets
                .into_iter()
                .map(|bucket| AnalysisSummaryBucketResponse {
                    start: bucket.start,
                    end: bucket.end,
                    total_segments: bucket.total_segments,
                    analyzed_segments: bucket.analyzed_segments,
                    running_segments: bucket.running_segments,
                    failed_segments: bucket.failed_segments,
                    unanalyzed_segments: bucket.unanalyzed_segments,
                    host_present_segments: bucket.host_present_segments,
                    host_present_seconds: bucket.host_present_seconds,
                })
                .collect(),
        }
    }
}

/// Current real-time host-live state for one room (flattened for nullable state).
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct HostLiveStatusResponse {
    /// Room identifier.
    pub room_id: Uuid,
    /// Confirmed state: `unknown`, `host_present`, `host_absent`, or null before sampling.
    pub state: Option<String>,
    /// Live session the counters describe.
    pub live_session_id: Option<Uuid>,
    /// Consecutive successful samples with at least one detected face box.
    pub consecutive_present: u32,
    /// Consecutive successful samples without a detected face box.
    pub consecutive_absent: u32,
    /// Time of the most recent completed sample.
    pub last_sample_at: Option<DateTime<Utc>>,
    /// Legacy person detections; not populated by face-box-only realtime sampling.
    pub last_person_detections: Option<u32>,
    /// Detected face boxes in the most recent sample.
    pub last_matched_faces: Option<u32>,
    /// Normalized face boxes from the most recent completed sample, for the live overlay.
    pub face_boxes: Vec<AnalysisBoundingBoxResponse>,
    /// Most recent sampling error, if any.
    pub last_error: Option<String>,
    /// When the confirmed state last changed.
    pub changed_at: Option<DateTime<Utc>>,
    /// When the state row was last updated.
    pub updated_at: Option<DateTime<Utc>>,
}

impl HostLiveStatusResponse {
    /// Build a flattened response from an optional latest state row.
    pub fn from_state(room_id: Uuid, state: Option<HostLiveState>) -> Self {
        let Some(state) = state else {
            return Self {
                room_id,
                state: None,
                live_session_id: None,
                consecutive_present: 0,
                consecutive_absent: 0,
                last_sample_at: None,
                last_person_detections: None,
                last_matched_faces: None,
                face_boxes: Vec::new(),
                last_error: None,
                changed_at: None,
                updated_at: None,
            };
        };
        Self {
            room_id,
            state: Some(state.state.as_str().to_string()),
            live_session_id: Some(state.live_session_id),
            consecutive_present: state.consecutive_present,
            consecutive_absent: state.consecutive_absent,
            last_sample_at: state.last_sample_at,
            last_person_detections: state.last_person_detections,
            last_matched_faces: state.last_matched_faces,
            face_boxes: state
                .last_face_boxes
                .unwrap_or_default()
                .into_iter()
                .map(AnalysisBoundingBoxResponse::from)
                .collect(),
            last_error: state.last_error,
            changed_at: state.changed_at,
            updated_at: Some(state.updated_at),
        }
    }
}

/// One host-live transition alert and webhook delivery metadata.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct HostLiveAlertResponse {
    /// Alert identifier.
    pub id: Uuid,
    /// Room whose stream produced the alert.
    pub room_id: Uuid,
    /// Live session in which the transition occurred.
    pub live_session_id: Uuid,
    /// Alert kind: `host_live_started` or `host_live_ended`.
    pub kind: String,
    /// When the transition was confirmed.
    pub occurred_at: DateTime<Utc>,
    /// Safe reason text without biometric data.
    pub reason: String,
    /// Legacy person detections; zero for face-box-only realtime sampling.
    pub person_detections: u32,
    /// Detected face boxes in the confirming sample.
    pub matched_faces: u32,
    /// When a webhook delivery succeeded.
    pub notified_at: Option<DateTime<Utc>>,
    /// Number of webhook attempts made.
    pub notification_attempts: u32,
    /// Next eligible webhook attempt, if pending.
    pub next_notification_at: Option<DateTime<Utc>>,
    /// Last webhook failure text, if any.
    pub last_notification_error: Option<String>,
}

impl From<HostLiveAlert> for HostLiveAlertResponse {
    fn from(alert: HostLiveAlert) -> Self {
        Self {
            id: alert.id,
            room_id: alert.room_id,
            live_session_id: alert.live_session_id,
            kind: alert.kind.as_str().to_string(),
            occurred_at: alert.occurred_at,
            reason: alert.reason,
            person_detections: alert.person_detections,
            matched_faces: alert.matched_faces,
            notified_at: alert.notified_at,
            notification_attempts: alert.notification_attempts,
            next_notification_at: alert.next_notification_at,
            last_notification_error: alert.last_notification_error,
        }
    }
}

/// One page of host-live alerts for a room, newest first.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct HostLiveAlertListResponse {
    /// Alerts on this page, newest first.
    pub items: Vec<HostLiveAlertResponse>,
    /// Total alerts for the room.
    pub total: u64,
    /// One-based page number.
    pub page: u32,
    /// Requested page size.
    pub size: u32,
}

impl From<MonitoringPage<HostLiveAlert>> for HostLiveAlertListResponse {
    fn from(page: MonitoringPage<HostLiveAlert>) -> Self {
        Self {
            items: page.items.into_iter().map(Into::into).collect(),
            total: page.total,
            page: page.page,
            size: page.size,
        }
    }
}

/// Request body for testing or saving administrator-managed object-storage settings.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ObjectStorageSettingsRequest {
    /// Storage backend: `filesystem`, `oss`, `cos`, or `s3`.
    pub provider: String,
    /// Bucket name, or a logical label for the filesystem provider.
    pub bucket: String,
    /// Filesystem root; required only for the filesystem provider.
    #[serde(default)]
    pub root: String,
    /// Provider endpoint for remote storage.
    #[serde(default)]
    pub endpoint: String,
    /// S3-compatible signing region.
    #[serde(default)]
    pub region: String,
    /// Replacement access key identifier; omit or leave empty to keep the current value.
    pub access_key_id: Option<String>,
    /// Replacement secret access key; omit or leave empty to keep the current value.
    pub secret_access_key: Option<String>,
}

impl ObjectStorageSettingsRequest {
    /// Convert the transport request into the application settings input.
    pub fn into_input(self) -> Result<StorageSettingsInput, StorageSettingsError> {
        let provider = StorageProvider::parse(self.provider.trim()).ok_or_else(|| {
            StorageSettingsError::Invalid(
                "storage.provider must be filesystem, oss, cos, or s3".to_string(),
            )
        })?;
        Ok(StorageSettingsInput {
            provider,
            bucket: self.bucket,
            root: self.root,
            endpoint: self.endpoint,
            region: self.region,
            access_key_id: self.access_key_id,
            secret_access_key: self.secret_access_key,
        })
    }
}

/// Effective object-storage settings without credential values.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ObjectStorageSettingsResponse {
    /// Storage backend: `filesystem`, `oss`, `cos`, or `s3`.
    pub provider: String,
    /// Bucket name.
    pub bucket: String,
    /// Filesystem root.
    pub root: String,
    /// Remote endpoint URL.
    pub endpoint: String,
    /// S3-compatible signing region.
    pub region: String,
    /// Whether both credential fields currently hold a value.
    pub credentials_configured: bool,
    /// Effective settings origin: `environment` or `database`.
    pub source: String,
    /// When the active profile was saved; null for environment settings.
    pub updated_at: Option<DateTime<Utc>>,
    /// Whether this process has a valid credentials master key and can save profiles.
    pub credential_key_configured: bool,
}

impl From<StorageSettingsView> for ObjectStorageSettingsResponse {
    fn from(view: StorageSettingsView) -> Self {
        Self {
            provider: view.provider.as_str().to_string(),
            bucket: view.bucket,
            root: view.root,
            endpoint: view.endpoint,
            region: view.region,
            credentials_configured: view.credentials_configured,
            source: match view.source {
                StorageSettingsSource::Environment => "environment".to_string(),
                StorageSettingsSource::Database => "database".to_string(),
            },
            updated_at: view.updated_at,
            credential_key_configured: view.credential_key_configured,
        }
    }
}

/// Employee representation synced from the BrainID directory.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct EmployeeResponse {
    /// Local employee identifier used for device binding.
    pub id: Uuid,
    /// BrainID user identifier.
    pub brainid_user_id: String,
    /// Unique employee number (BrainID username).
    pub employee_number: String,
    /// Display name.
    pub name: String,
    /// Optional department (BrainID organization display path).
    pub department: Option<String>,
    /// Optional email address.
    pub email: Option<String>,
    /// Optional phone number.
    pub phone: Option<String>,
    /// Optional BrainID account status.
    pub status: Option<String>,
    /// Creation timestamp.
    pub created_at: DateTime<Utc>,
    /// Last update timestamp.
    pub updated_at: DateTime<Utc>,
}

impl From<Employee> for EmployeeResponse {
    fn from(employee: Employee) -> Self {
        Self {
            id: employee.id,
            brainid_user_id: employee.brainid_user_id,
            employee_number: employee.employee_number,
            name: employee.name,
            department: employee.department,
            email: employee.email,
            phone: employee.phone,
            status: employee.status,
            created_at: employee.created_at,
            updated_at: employee.updated_at,
        }
    }
}

/// One page of employees.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct EmployeeListResponse {
    /// Employees on this page.
    pub items: Vec<EmployeeResponse>,
    /// Total matching employees.
    pub total: u64,
    /// One-based page number.
    pub page: u32,
    /// Requested page size.
    pub size: u32,
}

impl From<EndpointPage<Employee>> for EmployeeListResponse {
    fn from(page: EndpointPage<Employee>) -> Self {
        Self {
            items: page.items.into_iter().map(EmployeeResponse::from).collect(),
            total: page.total,
            page: page.page,
            size: page.size,
        }
    }
}

/// Query parameters for listing employees.
#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
#[serde(rename_all = "camelCase")]
pub struct EmployeeListQuery {
    /// One-based page number.
    pub page: Option<u32>,
    /// Page size, at most 100.
    pub size: Option<u32>,
    /// Case-insensitive keyword search in the BrainID directory.
    pub search: Option<String>,
}

/// Shared capture policy returned in responses.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct EndpointPolicyResponse {
    /// Whether endpoint capture is enabled.
    pub capture_enabled: bool,
    /// Whether activity tracking is enabled.
    pub activity_enabled: bool,
    /// Activity sampling interval in seconds.
    pub activity_interval_secs: u64,
    /// Whether process tracking is enabled.
    pub process_tracking_enabled: bool,
    /// Whether communication tracking is enabled.
    pub communication_tracking_enabled: bool,
    /// Whether internet tracking is enabled.
    pub internet_tracking_enabled: bool,
    /// Whether domain access policy is enabled.
    pub domain_policy_enabled: bool,
    /// Normalized blocked domain rules.
    pub blocked_domains: Vec<String>,
    /// Normalized allowed domain rules; non-empty enables allowlist mode.
    pub allowed_domains: Vec<String>,
    /// Whether screen recording is enabled.
    pub screen_recording_enabled: bool,
    /// Recording frame interval in seconds.
    pub recording_frame_interval_secs: u64,
    /// Whether DLP is enabled.
    pub dlp_enabled: bool,
    /// Whether clipboard DLP is enabled.
    pub clipboard_dlp_enabled: bool,
    /// Whether sensitive clipboard content is blocked.
    pub block_sensitive_clipboard: bool,
    /// File extensions considered sensitive.
    pub sensitive_extensions: Vec<String>,
    /// Keywords considered sensitive.
    pub sensitive_keywords: Vec<String>,
    /// Watched directories; empty uses platform defaults.
    pub watched_directories: Vec<String>,
    /// Whether remote assistance is enabled.
    pub remote_assistance_enabled: bool,
}

impl From<&EndpointPolicy> for EndpointPolicyResponse {
    fn from(policy: &EndpointPolicy) -> Self {
        Self {
            capture_enabled: policy.capture_enabled,
            activity_enabled: policy.activity_enabled,
            activity_interval_secs: policy.activity_interval_secs,
            process_tracking_enabled: policy.process_tracking_enabled,
            communication_tracking_enabled: policy.communication_tracking_enabled,
            internet_tracking_enabled: policy.internet_tracking_enabled,
            domain_policy_enabled: policy.domain_policy_enabled,
            blocked_domains: policy.blocked_domains.clone(),
            allowed_domains: policy.allowed_domains.clone(),
            screen_recording_enabled: policy.screen_recording_enabled,
            recording_frame_interval_secs: policy.recording_frame_interval_secs,
            dlp_enabled: policy.dlp_enabled,
            clipboard_dlp_enabled: policy.clipboard_dlp_enabled,
            block_sensitive_clipboard: policy.block_sensitive_clipboard,
            sensitive_extensions: policy.sensitive_extensions.clone(),
            sensitive_keywords: policy.sensitive_keywords.clone(),
            watched_directories: policy.watched_directories.clone(),
            remote_assistance_enabled: policy.remote_assistance_enabled,
        }
    }
}

/// Partial capture policy patch; omitted fields keep their current values.
#[derive(Debug, Clone, Default, Deserialize, ToSchema)]
#[serde(default, rename_all = "camelCase")]
pub struct UpdateEndpointPolicyRequest {
    /// Whether endpoint capture is enabled.
    pub capture_enabled: Option<bool>,
    /// Whether activity tracking is enabled.
    pub activity_enabled: Option<bool>,
    /// Activity sampling interval in seconds.
    pub activity_interval_secs: Option<u64>,
    /// Whether process tracking is enabled.
    pub process_tracking_enabled: Option<bool>,
    /// Whether communication tracking is enabled.
    pub communication_tracking_enabled: Option<bool>,
    /// Whether internet tracking is enabled.
    pub internet_tracking_enabled: Option<bool>,
    /// Whether domain access policy is enabled.
    pub domain_policy_enabled: Option<bool>,
    /// Blocked domain rules; normalized and deduplicated by the server.
    pub blocked_domains: Option<Vec<String>>,
    /// Allowed domain rules; normalized and deduplicated by the server.
    pub allowed_domains: Option<Vec<String>>,
    /// Whether screen recording is enabled.
    pub screen_recording_enabled: Option<bool>,
    /// Recording frame interval in seconds.
    pub recording_frame_interval_secs: Option<u64>,
    /// Whether DLP is enabled.
    pub dlp_enabled: Option<bool>,
    /// Whether clipboard DLP is enabled.
    pub clipboard_dlp_enabled: Option<bool>,
    /// Whether sensitive clipboard content is blocked.
    pub block_sensitive_clipboard: Option<bool>,
    /// File extensions considered sensitive.
    pub sensitive_extensions: Option<Vec<String>>,
    /// Keywords considered sensitive.
    pub sensitive_keywords: Option<Vec<String>>,
    /// Watched directories; empty uses platform defaults.
    pub watched_directories: Option<Vec<String>>,
    /// Whether remote assistance is enabled.
    pub remote_assistance_enabled: Option<bool>,
}

impl From<UpdateEndpointPolicyRequest> for EndpointPolicyPatch {
    fn from(request: UpdateEndpointPolicyRequest) -> Self {
        Self {
            capture_enabled: request.capture_enabled,
            activity_enabled: request.activity_enabled,
            activity_interval_secs: request.activity_interval_secs,
            process_tracking_enabled: request.process_tracking_enabled,
            communication_tracking_enabled: request.communication_tracking_enabled,
            internet_tracking_enabled: request.internet_tracking_enabled,
            domain_policy_enabled: request.domain_policy_enabled,
            blocked_domains: request.blocked_domains,
            allowed_domains: request.allowed_domains,
            screen_recording_enabled: request.screen_recording_enabled,
            recording_frame_interval_secs: request.recording_frame_interval_secs,
            dlp_enabled: request.dlp_enabled,
            clipboard_dlp_enabled: request.clipboard_dlp_enabled,
            block_sensitive_clipboard: request.block_sensitive_clipboard,
            sensitive_extensions: request.sensitive_extensions,
            sensitive_keywords: request.sensitive_keywords,
            watched_directories: request.watched_directories,
            remote_assistance_enabled: request.remote_assistance_enabled,
        }
    }
}

/// Compact employee summary embedded in a binding.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct EmployeeBindingResponse {
    /// Employee identifier.
    pub id: Uuid,
    /// BrainID user identifier.
    pub brainid_user_id: String,
    /// Unique employee number.
    pub employee_number: String,
    /// Display name.
    pub name: String,
    /// Optional department.
    pub department: Option<String>,
    /// Optional email address.
    pub email: Option<String>,
    /// Optional phone number.
    pub phone: Option<String>,
    /// Optional BrainID account status.
    pub status: Option<String>,
}

/// Compact room summary embedded in a binding.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct RoomBindingResponse {
    /// Room identifier.
    pub id: Uuid,
    /// Platform identifier.
    pub platform: String,
    /// Platform room identifier.
    pub platform_room_id: String,
    /// Optional display name.
    pub display_name: Option<String>,
}

/// Device binding representation.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct BindingResponse {
    /// Binding kind: `unbound`, `employee`, or `room`.
    pub kind: String,
    /// Bound employee summary, when bound to an employee.
    pub employee: Option<EmployeeBindingResponse>,
    /// Bound room summary, when bound to a room.
    pub room: Option<RoomBindingResponse>,
}

impl From<EndpointBinding> for BindingResponse {
    fn from(binding: EndpointBinding) -> Self {
        Self {
            kind: binding.kind.as_str().to_string(),
            employee: binding.employee.map(|employee| EmployeeBindingResponse {
                id: employee.id,
                brainid_user_id: employee.brainid_user_id,
                employee_number: employee.employee_number,
                name: employee.name,
                department: employee.department,
                email: employee.email,
                phone: employee.phone,
                status: employee.status,
            }),
            room: binding.room.map(|room| RoomBindingResponse {
                id: room.id,
                platform: room.platform,
                platform_room_id: room.platform_room_id,
                display_name: room.display_name,
            }),
        }
    }
}

/// Request body for updating a device binding.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct BindingRequest {
    /// Binding kind: `unbound`, `employee`, or `room`.
    #[serde(default)]
    pub kind: String,
    /// Target employee identifier.
    pub employee_id: Option<Uuid>,
    /// Target room identifier.
    pub room_id: Option<Uuid>,
}

impl BindingRequest {
    /// Convert into application input.
    pub fn into_input(self) -> BindingUpdateInput {
        BindingUpdateInput {
            kind: self.kind,
            employee_id: self.employee_id,
            room_id: self.room_id,
        }
    }
}

/// Endpoint device representation.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct EndpointDeviceResponse {
    /// Device identifier.
    pub id: Uuid,
    /// Stable agent device UID.
    pub device_uid: String,
    /// Short device code.
    pub device_code: String,
    /// Optional unique device number.
    pub device_number: Option<String>,
    /// Optional display name.
    pub name: Option<String>,
    /// Hostname.
    pub hostname: String,
    /// Operating system name.
    pub os: String,
    /// Operating system version.
    pub os_version: String,
    /// CPU architecture.
    pub arch: String,
    /// Agent version.
    pub agent_version: String,
    /// Whether the device heartbeated within the offline threshold.
    pub online: bool,
    /// Whether the device is enabled.
    pub enabled: bool,
    /// Device status value.
    pub status: String,
    /// Local IP address.
    pub local_ip: Option<String>,
    /// Foreground application.
    pub current_app: Option<String>,
    /// Foreground window title.
    pub current_window: Option<String>,
    /// Foreground URL.
    pub current_url: Option<String>,
    /// Whether capture is enabled.
    pub capture_enabled: bool,
    /// Whether screen recording is active.
    pub screen_recording: bool,
    /// Pending spool item count.
    pub spool_pending: u32,
    /// Agent permission flags.
    pub permissions: BTreeMap<String, String>,
    /// Current capture policy.
    pub policy: EndpointPolicyResponse,
    /// Policy revision.
    pub policy_revision: i64,
    /// Current binding.
    pub binding: BindingResponse,
    /// Enrollment timestamp.
    pub enrolled_at: DateTime<Utc>,
    /// Last heartbeat timestamp.
    pub last_seen_at: Option<DateTime<Utc>>,
    /// Creation timestamp.
    pub created_at: DateTime<Utc>,
    /// Last update timestamp.
    pub updated_at: DateTime<Utc>,
}

impl From<EndpointDeviceView> for EndpointDeviceResponse {
    fn from(view: EndpointDeviceView) -> Self {
        let device = view.device;
        let binding = BindingResponse::from(device.binding());
        let policy = EndpointPolicyResponse::from(&device.policy);
        Self {
            id: device.id,
            device_uid: device.device_uid,
            device_code: device.device_code,
            device_number: device.device_number,
            name: device.name,
            hostname: device.hostname,
            os: device.os,
            os_version: device.os_version,
            arch: device.arch,
            agent_version: device.agent_version,
            online: view.online,
            enabled: device.enabled,
            status: device.status.as_str().to_string(),
            local_ip: device.local_ip,
            current_app: device.current_app,
            current_window: device.current_window,
            current_url: device.current_url,
            capture_enabled: device.capture_enabled,
            screen_recording: device.screen_recording,
            spool_pending: device.spool_pending,
            permissions: device.permissions,
            policy,
            policy_revision: device.policy_revision,
            binding,
            enrolled_at: device.enrolled_at,
            last_seen_at: device.last_seen_at,
            created_at: device.created_at,
            updated_at: device.updated_at,
        }
    }
}

/// One page of endpoint devices.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct EndpointDeviceListResponse {
    /// Devices on this page.
    pub items: Vec<EndpointDeviceResponse>,
    /// Total matching devices.
    pub total: u64,
    /// One-based page number.
    pub page: u32,
    /// Requested page size.
    pub size: u32,
}

impl From<EndpointPage<EndpointDeviceView>> for EndpointDeviceListResponse {
    fn from(page: EndpointPage<EndpointDeviceView>) -> Self {
        Self {
            items: page
                .items
                .into_iter()
                .map(EndpointDeviceResponse::from)
                .collect(),
            total: page.total,
            page: page.page,
            size: page.size,
        }
    }
}

/// Aggregate endpoint summary counts.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct EndpointSummaryResponse {
    /// Total enrolled devices.
    pub total: u64,
    /// Devices seen within the offline threshold.
    pub online: u64,
    /// Devices not seen within the offline threshold.
    pub offline: u64,
    /// DLP alerts in the last 24 hours.
    pub dlp_alerts_last_24h: u64,
    /// Pending queued commands.
    pub pending_commands: u64,
}

impl From<EndpointSummary> for EndpointSummaryResponse {
    fn from(summary: EndpointSummary) -> Self {
        Self {
            total: summary.total,
            online: summary.online,
            offline: summary.offline,
            dlp_alerts_last_24h: summary.dlp_alerts_last_24h,
            pending_commands: summary.pending_commands,
        }
    }
}

/// Query parameters for listing endpoint devices.
#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
#[serde(rename_all = "camelCase")]
pub struct EndpointDeviceListQuery {
    /// One-based page number.
    pub page: Option<u32>,
    /// Page size, at most 100.
    pub size: Option<u32>,
    /// Exact device status filter.
    pub status: Option<String>,
    /// Binding kind filter: `unbound`, `employee`, or `room`.
    pub binding_kind: Option<String>,
    /// Case-insensitive search over device, employee, and room fields.
    pub search: Option<String>,
}

/// Partial device profile update; omitted fields keep their value, null or empty clears.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct UpdateEndpointDeviceRequest {
    /// Optional display name patch.
    #[serde(default, deserialize_with = "deserialize_optional_nullable_string")]
    #[schema(value_type = Option<String>)]
    pub name: Option<Option<String>>,
    /// Optional device number patch.
    #[serde(default, deserialize_with = "deserialize_optional_nullable_string")]
    #[schema(value_type = Option<String>)]
    pub device_number: Option<Option<String>>,
}

fn deserialize_optional_nullable_string<'de, D>(
    deserializer: D,
) -> Result<Option<Option<String>>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    Ok(Some(Option::<String>::deserialize(deserializer)?))
}

/// One endpoint event.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct EndpointEventResponse {
    /// Local event identifier.
    pub id: Uuid,
    /// Owning device identifier.
    pub device_id: Uuid,
    /// Agent-generated event id.
    pub event_id: String,
    /// Event kind value.
    pub kind: String,
    /// When the event occurred on the device.
    pub occurred_at: DateTime<Utc>,
    /// When the server received the event.
    pub received_at: DateTime<Utc>,
    /// Foreground application.
    pub app_name: Option<String>,
    /// Foreground window title.
    pub window_title: Option<String>,
    /// Foreground URL.
    pub url: Option<String>,
    /// Network domain.
    pub domain: Option<String>,
    /// Process id.
    pub pid: Option<i64>,
    /// Process name.
    pub process_name: Option<String>,
    /// File path.
    pub file_path: Option<String>,
    /// Severity value.
    pub severity: Option<String>,
    /// Short summary.
    pub summary: String,
    /// Structured details object.
    #[schema(value_type = Object)]
    pub details: serde_json::Value,
}

impl From<EndpointEvent> for EndpointEventResponse {
    fn from(event: EndpointEvent) -> Self {
        Self {
            id: event.id,
            device_id: event.device_id,
            event_id: event.event_id,
            kind: event.kind.as_str().to_string(),
            occurred_at: event.occurred_at,
            received_at: event.received_at,
            app_name: event.app_name,
            window_title: event.window_title,
            url: event.url,
            domain: event.domain,
            pid: event.pid,
            process_name: event.process_name,
            file_path: event.file_path,
            severity: event.severity.map(|value| value.as_str().to_string()),
            summary: event.summary,
            details: event.details,
        }
    }
}

/// One page of endpoint events.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct EndpointEventListResponse {
    /// Events on this page, newest first.
    pub items: Vec<EndpointEventResponse>,
    /// Total matching events.
    pub total: u64,
    /// One-based page number.
    pub page: u32,
    /// Requested page size.
    pub size: u32,
}

impl From<EndpointPage<EndpointEvent>> for EndpointEventListResponse {
    fn from(page: EndpointPage<EndpointEvent>) -> Self {
        Self {
            items: page
                .items
                .into_iter()
                .map(EndpointEventResponse::from)
                .collect(),
            total: page.total,
            page: page.page,
            size: page.size,
        }
    }
}

/// Query parameters for listing endpoint events.
#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
#[serde(rename_all = "camelCase")]
pub struct EndpointEventListQuery {
    /// Event kind filter.
    pub kind: Option<String>,
    /// Inclusive lower occurrence bound (RFC 3339).
    pub from: Option<DateTime<Utc>>,
    /// Exclusive upper occurrence bound (RFC 3339).
    pub to: Option<DateTime<Utc>>,
    /// One-based page number.
    pub page: Option<u32>,
    /// Page size, at most 200.
    pub size: Option<u32>,
}

/// Screenshot metadata without image bytes.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ScreenshotResponse {
    /// Screenshot identifier.
    pub id: Uuid,
    /// Owning device identifier.
    pub device_id: Uuid,
    /// Agent-generated frame id.
    pub frame_id: String,
    /// Screenshot kind value.
    pub kind: String,
    /// Recording identifier for recording frames.
    pub recording_id: Option<String>,
    /// Capture timestamp.
    pub captured_at: DateTime<Utc>,
    /// Monitor name.
    pub monitor: String,
    /// Image width in pixels.
    pub width: u32,
    /// Image height in pixels.
    pub height: u32,
    /// Stored MIME type.
    pub mime_type: String,
    /// Visual hash.
    pub visual_hash: String,
    /// Decoded byte size.
    pub byte_size: u32,
    /// Creation timestamp.
    pub created_at: DateTime<Utc>,
}

impl From<ScreenshotMetadata> for ScreenshotResponse {
    fn from(screenshot: ScreenshotMetadata) -> Self {
        Self {
            id: screenshot.id,
            device_id: screenshot.device_id,
            frame_id: screenshot.frame_id,
            kind: screenshot.kind.as_str().to_string(),
            recording_id: screenshot.recording_id,
            captured_at: screenshot.captured_at,
            monitor: screenshot.monitor,
            width: screenshot.width,
            height: screenshot.height,
            mime_type: screenshot.mime_type,
            visual_hash: screenshot.visual_hash,
            byte_size: screenshot.byte_size,
            created_at: screenshot.received_at,
        }
    }
}

/// One page of screenshot metadata.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ScreenshotListResponse {
    /// Screenshots on this page, newest first.
    pub items: Vec<ScreenshotResponse>,
    /// Total matching screenshots.
    pub total: u64,
    /// One-based page number.
    pub page: u32,
    /// Requested page size.
    pub size: u32,
}

impl From<EndpointPage<ScreenshotMetadata>> for ScreenshotListResponse {
    fn from(page: EndpointPage<ScreenshotMetadata>) -> Self {
        Self {
            items: page
                .items
                .into_iter()
                .map(ScreenshotResponse::from)
                .collect(),
            total: page.total,
            page: page.page,
            size: page.size,
        }
    }
}

/// Query parameters for listing screenshot metadata.
#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
#[serde(rename_all = "camelCase")]
pub struct ScreenshotListQuery {
    /// Screenshot kind filter: `recording_frame`, or legacy `snapshot`.
    pub kind: Option<String>,
    /// Recording identifier filter.
    pub recording_id: Option<String>,
    /// One-based page number.
    pub page: Option<u32>,
    /// Page size, at most 100.
    pub size: Option<u32>,
}

/// Request body for queueing a device command.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct CreateEndpointCommandRequest {
    /// Command type: `message`, `start_recording`, or `stop_recording`; `capture_snapshot` is rejected.
    #[serde(default)]
    pub command_type: String,
    /// Optional command payload object.
    #[serde(default)]
    #[schema(value_type = Option<Object>)]
    pub payload: Option<serde_json::Value>,
}

/// Persisted command representation.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct CommandResponse {
    /// Command identifier.
    pub id: Uuid,
    /// Owning device identifier.
    pub device_id: Uuid,
    /// Command type value.
    pub command_type: String,
    /// Validated payload object.
    #[schema(value_type = Object)]
    pub payload: serde_json::Value,
    /// Lifecycle status value.
    pub status: String,
    /// Creation timestamp.
    pub created_at: DateTime<Utc>,
    /// Delivery timestamp.
    pub delivered_at: Option<DateTime<Utc>>,
    /// Completion timestamp.
    pub completed_at: Option<DateTime<Utc>>,
    /// Agent-provided result object.
    #[schema(value_type = Option<Object>)]
    pub result: Option<serde_json::Value>,
}

impl From<EndpointCommand> for CommandResponse {
    fn from(command: EndpointCommand) -> Self {
        Self {
            id: command.id,
            device_id: command.device_id,
            command_type: command.command_type.as_str().to_string(),
            payload: command.payload,
            status: command.status.as_str().to_string(),
            created_at: command.created_at,
            delivered_at: command.delivered_at,
            completed_at: command.completed_at,
            result: command.result,
        }
    }
}

/// One page of device commands.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct CommandListResponse {
    /// Commands on this page, newest first.
    pub items: Vec<CommandResponse>,
    /// Total commands for the device.
    pub total: u64,
    /// One-based page number.
    pub page: u32,
    /// Requested page size.
    pub size: u32,
}

impl From<EndpointPage<EndpointCommand>> for CommandListResponse {
    fn from(page: EndpointPage<EndpointCommand>) -> Self {
        Self {
            items: page.items.into_iter().map(CommandResponse::from).collect(),
            total: page.total,
            page: page.page,
            size: page.size,
        }
    }
}

/// Query parameters for listing device commands.
#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
#[serde(rename_all = "camelCase")]
pub struct CommandListQuery {
    /// One-based page number.
    pub page: Option<u32>,
    /// Page size, at most 100.
    pub size: Option<u32>,
}

/// Request body for agent device registration.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct RegisterAgentRequest {
    /// Shared enrollment token.
    #[serde(default)]
    pub enrollment_token: String,
    /// Stable agent device UID.
    #[serde(default)]
    pub device_uid: String,
    /// Hostname.
    #[serde(default)]
    pub hostname: String,
    /// Operating system name.
    #[serde(default)]
    pub os: String,
    /// Operating system version.
    #[serde(default)]
    pub os_version: String,
    /// CPU architecture.
    #[serde(default)]
    pub arch: String,
    /// Agent version.
    #[serde(default)]
    pub agent_version: String,
}

impl RegisterAgentRequest {
    /// Convert into domain registration input.
    pub fn into_input(self) -> insight_application::endpoint::RegisterAgentInput {
        insight_application::endpoint::RegisterAgentInput {
            enrollment_token: self.enrollment_token,
            registration: AgentRegistration {
                device_uid: self.device_uid,
                hostname: self.hostname,
                os: self.os,
                os_version: self.os_version,
                arch: self.arch,
                agent_version: self.agent_version,
            },
        }
    }
}

/// Successful agent registration response with the one-time device token.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AgentRegistrationResponse {
    /// Device identifier.
    pub device_id: Uuid,
    /// Short device code.
    pub device_code: String,
    /// Optional device number.
    pub device_number: Option<String>,
    /// Plaintext device token returned once.
    pub device_token: String,
    /// Current binding.
    pub binding: BindingResponse,
    /// Full capture policy.
    pub policy: EndpointPolicyResponse,
    /// Policy revision.
    pub policy_revision: i64,
    /// Server time at registration.
    pub server_time: DateTime<Utc>,
}

impl From<RegisteredAgent> for AgentRegistrationResponse {
    fn from(registered: RegisteredAgent) -> Self {
        let binding = BindingResponse::from(registered.device.binding());
        let policy = EndpointPolicyResponse::from(&registered.device.policy);
        Self {
            device_id: registered.device.id,
            device_code: registered.device.device_code,
            device_number: registered.device.device_number,
            device_token: registered.device_token,
            binding,
            policy,
            policy_revision: registered.device.policy_revision,
            server_time: registered.server_time,
        }
    }
}

/// Agent heartbeat request; all fields are optional.
#[derive(Debug, Default, Deserialize, ToSchema)]
#[serde(default, rename_all = "camelCase")]
pub struct AgentHeartbeatRequest {
    /// Agent version.
    pub agent_version: Option<String>,
    /// Hostname.
    pub hostname: Option<String>,
    /// Operating system name.
    pub os: Option<String>,
    /// Operating system version.
    pub os_version: Option<String>,
    /// CPU architecture.
    pub arch: Option<String>,
    /// Status value: `active`, `idle`, `locked`, or `paused`.
    pub status: Option<String>,
    /// Local IP address.
    pub local_ip: Option<String>,
    /// Foreground application.
    pub current_app: Option<String>,
    /// Foreground window title.
    pub current_window: Option<String>,
    /// Foreground URL.
    pub current_url: Option<String>,
    /// Whether capture is enabled.
    pub capture_enabled: Option<bool>,
    /// Whether screen recording is active.
    pub screen_recording: Option<bool>,
    /// Pending spool item count.
    pub spool_pending: Option<u32>,
    /// Agent permission flags.
    pub permissions: Option<BTreeMap<String, String>>,
}

impl From<AgentHeartbeatRequest> for AgentHeartbeat {
    fn from(request: AgentHeartbeatRequest) -> Self {
        Self {
            agent_version: request.agent_version,
            hostname: request.hostname,
            os: request.os,
            os_version: request.os_version,
            arch: request.arch,
            status: request.status,
            local_ip: request.local_ip,
            current_app: request.current_app,
            current_window: request.current_window,
            current_url: request.current_url,
            capture_enabled: request.capture_enabled,
            screen_recording: request.screen_recording,
            spool_pending: request.spool_pending,
            permissions: request.permissions,
        }
    }
}

/// Agent heartbeat response.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AgentHeartbeatResponse {
    /// Whether the heartbeat was accepted.
    pub ok: bool,
    /// Server time.
    pub server_time: DateTime<Utc>,
}

/// Compact device identity in an agent control response.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AgentControlDeviceResponse {
    /// Device identifier.
    pub id: Uuid,
    /// Short device code.
    pub device_code: String,
    /// Optional device number.
    pub device_number: Option<String>,
    /// Optional display name.
    pub name: Option<String>,
}

/// Command delivered by an agent control poll.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AgentCommandResponse {
    /// Command identifier.
    pub id: Uuid,
    /// Command type value (`message`, `start_recording`, or `stop_recording`; legacy `capture_snapshot` rows may still appear).
    pub command_type: String,
    /// Validated payload object.
    #[schema(value_type = Object)]
    pub payload: serde_json::Value,
    /// Creation timestamp.
    pub created_at: DateTime<Utc>,
}

/// Agent control poll response.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AgentControlResponse {
    /// Current device identity.
    pub device: AgentControlDeviceResponse,
    /// Current binding.
    pub binding: BindingResponse,
    /// Full capture policy.
    pub policy: EndpointPolicyResponse,
    /// Policy revision.
    pub policy_revision: i64,
    /// Commands marked delivered by this poll.
    pub commands: Vec<AgentCommandResponse>,
}

/// Agent command result submission.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AgentCommandResultRequest {
    /// Terminal status: `succeeded` or `failed`.
    #[serde(default)]
    pub status: String,
    /// Optional result object.
    #[serde(default)]
    #[schema(value_type = Option<Object>)]
    pub result: Option<serde_json::Value>,
}

/// Simple success acknowledgement.
#[derive(Debug, Serialize, ToSchema)]
pub struct AgentOkResponse {
    /// Whether the request succeeded.
    pub ok: bool,
}

/// One raw event in an agent batch upload.
#[derive(Debug, Default, Deserialize, Serialize, ToSchema)]
#[serde(default, rename_all = "camelCase")]
pub struct AgentEventRequest {
    /// Agent-generated event id.
    pub event_id: Option<String>,
    /// Event kind.
    pub kind: Option<String>,
    /// RFC 3339 occurrence timestamp.
    pub occurred_at: Option<String>,
    /// Foreground application.
    pub app_name: Option<String>,
    /// Foreground window title.
    pub window_title: Option<String>,
    /// Foreground URL.
    pub url: Option<String>,
    /// Network domain.
    pub domain: Option<String>,
    /// Process id.
    pub pid: Option<i64>,
    /// Process name.
    pub process_name: Option<String>,
    /// File path.
    pub file_path: Option<String>,
    /// Severity value.
    pub severity: Option<String>,
    /// Short summary.
    pub summary: Option<String>,
    /// Structured details object.
    #[schema(value_type = Option<Object>)]
    pub details: Option<serde_json::Value>,
}

impl From<AgentEventRequest> for NewEndpointEvent {
    fn from(event: AgentEventRequest) -> Self {
        Self {
            event_id: event.event_id.unwrap_or_default(),
            kind: event.kind.unwrap_or_default(),
            occurred_at: event.occurred_at.unwrap_or_default(),
            app_name: event.app_name,
            window_title: event.window_title,
            url: event.url,
            domain: event.domain,
            pid: event.pid,
            process_name: event.process_name,
            file_path: event.file_path,
            severity: event.severity,
            summary: event.summary.unwrap_or_default(),
            details: event.details.unwrap_or_else(|| serde_json::json!({})),
        }
    }
}

/// Agent event batch request.
#[derive(Debug, Default, Deserialize, ToSchema)]
#[serde(default, rename_all = "camelCase")]
pub struct AgentEventsRequest {
    /// Events to ingest.
    pub events: Vec<AgentEventRequest>,
}

/// Agent event batch ingestion counts.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AgentEventsResponse {
    /// Newly inserted events.
    pub accepted: u64,
    /// Events skipped as duplicates.
    pub duplicates: u64,
}

/// Raw screenshot upload request.
#[derive(Debug, Default, Deserialize, ToSchema)]
#[serde(default, rename_all = "camelCase")]
pub struct AgentScreenshotRequest {
    /// Agent-generated frame id.
    pub frame_id: Option<String>,
    /// RFC 3339 capture timestamp.
    pub captured_at: Option<String>,
    /// Screenshot kind: must be `recording_frame` (`snapshot` uploads are rejected).
    pub kind: Option<String>,
    /// Recording identifier; required for `recording_frame` uploads.
    pub recording_id: Option<String>,
    /// Monitor name.
    pub monitor: Option<String>,
    /// Image width in pixels.
    pub width: Option<i64>,
    /// Image height in pixels.
    pub height: Option<i64>,
    /// MIME type: `image/jpeg` or `image/png`.
    pub mime_type: Option<String>,
    /// Optional visual hash.
    pub visual_hash: Option<String>,
    /// Base64-encoded image bytes.
    pub data_base64: Option<String>,
}

impl From<AgentScreenshotRequest> for ScreenshotUpload {
    fn from(request: AgentScreenshotRequest) -> Self {
        Self {
            frame_id: request.frame_id.unwrap_or_default(),
            captured_at: request.captured_at.unwrap_or_default(),
            kind: request.kind.unwrap_or_default(),
            recording_id: request.recording_id,
            monitor: request.monitor.unwrap_or_default(),
            width: request.width.unwrap_or(0),
            height: request.height.unwrap_or(0),
            mime_type: request.mime_type.unwrap_or_default(),
            visual_hash: request.visual_hash,
            data_base64: request.data_base64.unwrap_or_default(),
        }
    }
}

/// Screenshot upload acknowledgement.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AgentScreenshotResponse {
    /// Screenshot identifier.
    pub id: Uuid,
    /// Agent-generated frame id.
    pub frame_id: String,
    /// Capture timestamp.
    pub captured_at: DateTime<Utc>,
}

impl From<ScreenshotUploadResult> for AgentScreenshotResponse {
    fn from(result: ScreenshotUploadResult) -> Self {
        Self {
            id: result.metadata.id,
            frame_id: result.metadata.frame_id,
            captured_at: result.metadata.captured_at,
        }
    }
}

impl UpdateEndpointDeviceRequest {
    /// Convert into application input.
    pub fn into_input(self) -> insight_application::endpoint::UpdateDeviceProfileInput {
        insight_application::endpoint::UpdateDeviceProfileInput {
            name: self.name,
            device_number: self.device_number,
        }
    }
}

#[cfg(test)]
mod endpoint_dto_tests {
    use super::*;

    #[test]
    fn device_profile_patch_distinguishes_omitted_null_and_value() {
        let omitted: UpdateEndpointDeviceRequest = serde_json::from_str("{}").unwrap();
        assert_eq!(omitted.name, None);
        assert_eq!(omitted.device_number, None);

        let cleared: UpdateEndpointDeviceRequest =
            serde_json::from_str(r#"{"name":null,"deviceNumber":null}"#).unwrap();
        assert_eq!(cleared.name, Some(None));
        assert_eq!(cleared.device_number, Some(None));

        let set: UpdateEndpointDeviceRequest =
            serde_json::from_str(r#"{"name":"Desk","deviceNumber":""}"#).unwrap();
        assert_eq!(set.name, Some(Some("Desk".to_string())));
        assert_eq!(set.device_number, Some(Some(String::new())));
    }

    #[test]
    fn agent_event_request_maps_missing_fields_to_validation_defaults() {
        let request: AgentEventsRequest =
            serde_json::from_str(r#"{"events":[{"kind":"file"}]}"#).unwrap();
        assert_eq!(request.events.len(), 1);
        let event = NewEndpointEvent::from(request.events.into_iter().next().unwrap());
        assert_eq!(event.event_id, "");
        assert_eq!(event.kind, "file");
        assert_eq!(event.occurred_at, "");
        assert_eq!(event.summary, "");
        assert_eq!(event.details, serde_json::json!({}));
    }
}
