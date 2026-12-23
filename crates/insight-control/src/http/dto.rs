//! Transport request and response types.

use chrono::{DateTime, Utc};
use insight_application::analytics::VideoAnalysisDetail;
use insight_application::query::{CurrentMonitoringStatus, MonitoringPage};
use insight_application::targets::RoomPage;
use insight_domain::analytics::{
    AnalysisDetection, HostFaceProfileMetadata, NormalizedBox, VideoAnalysis,
};
use insight_domain::danmaku::DanmakuMessage;
use insight_domain::error::DomainError;
use insight_domain::platform::Platform;
use insight_domain::recording::{RecordingRun, RecordingSegment};
use insight_domain::room::{MonitorRoom, MonitorRoomUpdate, NewMonitorRoom};
use insight_domain::session::LiveSession;
use insight_domain::snapshot::RoomSnapshot;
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
    /// Upload state: `pending`, `ready`, or `failed`.
    pub status: String,
    /// Last upload failure, if any.
    pub failure: Option<String>,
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
