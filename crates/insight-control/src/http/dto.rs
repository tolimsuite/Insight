//! Transport request and response types.

use std::collections::BTreeMap;

use chrono::{DateTime, Utc};
use insight_application::analytics::{
    AnalysisBackfillReport, AnalysisSummary, VideoAnalysisDetail,
};
use insight_application::danmaku::{DanmakuAssOptions, DanmakuScrollSpeedMode};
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
use insight_domain::configuration::{
    AccountInput, AccountPoolPolicy, AccountPurpose, AccountSelectionPolicy, ConcurrencyPatch,
    ConcurrencySettings, ConfigPatch, ConfigTemplate, ConfigTemplateInput, DanmakuOutputFormat,
    EffectiveConfig, GlobalConfig, OutputFormat, PlatformAccount, PlatformConfigOverride,
    ProxyInput, ProxyRoute, ProxyScheme, RecordingEngine, RecordingSchedule,
    RecordingScheduleInput, RoomConfigOverride, SavedProxy, Weekday, WeeklyWindow,
};
use insight_domain::danmaku::{
    DanmakuGiftSummary, DanmakuHighlight, DanmakuMessage, DanmakuMinuteBucket, DanmakuStatistics,
    DanmakuStatisticsOptions, DanmakuWordCount,
};
use insight_domain::endpoint::{
    AgentHeartbeat, AgentRegistration, Employee, EndpointBinding, EndpointCommand, EndpointEvent,
    EndpointPolicy, EndpointPolicyPatch, EndpointSummary, NewEndpointEvent, ScreenshotMetadata,
    ScreenshotUpload,
};
use insight_domain::error::DomainError;
use insight_domain::notification::{
    ChannelLanguage, DeliveryAttempt, DingTalkConfig, DingTalkFormat, EmailConfig, EmailTlsMode,
    FeishuConfig, NotificationCategory, NotificationChannel, NotificationChannelConfig,
    NotificationEvent, NotificationEventKind, NotificationPriority, NotificationStats,
    NotificationSubscriptions, ProxyConfig, WebhookAuth, WebhookConfig, WebhookHeader,
};
use insight_domain::platform::Platform;
use insight_domain::recording::{RecordingRun, RecordingSegment};
use insight_domain::room::{MonitorRoom, MonitorRoomUpdate, NewMonitorRoom};
use insight_domain::session::LiveSession;
use insight_domain::snapshot::{RoomSnapshot, ViewerHeat};
use insight_domain::workflow::{
    OperationPreset, ProcessorKind, Recipe, RecipeStage, RetryPolicy, SkippedFile, StepProgress,
    StepRun, StepRunStatus, TaskMetadata, TaskProgress, TaskStatus, TriggerStage,
    WorkflowDefinition, WorkflowSettings, WorkflowStep, WorkflowTask,
};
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
    /// Event category (`chat`, `gift`, `superchat`, `guard`, or `enter`).
    pub kind: String,
    /// Platform sender identifier or stable hash, when provided.
    pub sender_id: Option<String>,
    /// Gift or guard display name.
    pub gift_name: Option<String>,
    /// Gift item count or guard count.
    pub gift_count: Option<u32>,
    /// Price in milli-yuan (`1000` = 1 CNY).
    pub price_milli_yuan: Option<i64>,
    /// Guard tier (`1` Governor, `2` Admiral, `3` Captain).
    pub guard_level: Option<u32>,
    /// Platform-specific extras captured during ingestion or XML parsing.
    #[schema(value_type = Option<Object>)]
    pub raw_extras: Option<serde_json::Value>,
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
            kind: message.kind.as_str().to_string(),
            sender_id: message.sender_id,
            gift_name: message.gift_name,
            gift_count: message.gift_count,
            price_milli_yuan: message.price_milli_yuan,
            guard_level: message.guard_level,
            raw_extras: message.raw_extras,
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

/// Recording container format.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum OutputFormatDto {
    /// FLV container.
    #[default]
    Flv,
    /// MP4 container.
    Mp4,
    /// MPEG-TS container.
    Ts,
}

impl From<OutputFormat> for OutputFormatDto {
    fn from(value: OutputFormat) -> Self {
        match value {
            OutputFormat::Flv => Self::Flv,
            OutputFormat::Mp4 => Self::Mp4,
            OutputFormat::Ts => Self::Ts,
        }
    }
}

impl From<OutputFormatDto> for OutputFormat {
    fn from(value: OutputFormatDto) -> Self {
        match value {
            OutputFormatDto::Flv => Self::Flv,
            OutputFormatDto::Mp4 => Self::Mp4,
            OutputFormatDto::Ts => Self::Ts,
        }
    }
}

/// Output format for recorded danmaku.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum DanmakuOutputFormatDto {
    /// JSON lines.
    #[default]
    Json,
    /// XML document.
    Xml,
    /// ASS subtitle.
    Ass,
}

impl From<DanmakuOutputFormat> for DanmakuOutputFormatDto {
    fn from(value: DanmakuOutputFormat) -> Self {
        match value {
            DanmakuOutputFormat::Json => Self::Json,
            DanmakuOutputFormat::Xml => Self::Xml,
            DanmakuOutputFormat::Ass => Self::Ass,
        }
    }
}

impl From<DanmakuOutputFormatDto> for DanmakuOutputFormat {
    fn from(value: DanmakuOutputFormatDto) -> Self {
        match value {
            DanmakuOutputFormatDto::Json => Self::Json,
            DanmakuOutputFormatDto::Xml => Self::Xml,
            DanmakuOutputFormatDto::Ass => Self::Ass,
        }
    }
}

/// Recording engine selection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum RecordingEngineDto {
    /// Embedded Mesio downloader.
    #[default]
    Mesio,
    /// Embedded FFmpeg recorder.
    Ffmpeg,
}

impl From<RecordingEngine> for RecordingEngineDto {
    fn from(value: RecordingEngine) -> Self {
        match value {
            RecordingEngine::Mesio => Self::Mesio,
            RecordingEngine::Ffmpeg => Self::Ffmpeg,
        }
    }
}

impl From<RecordingEngineDto> for RecordingEngine {
    fn from(value: RecordingEngineDto) -> Self {
        match value {
            RecordingEngineDto::Mesio => Self::Mesio,
            RecordingEngineDto::Ffmpeg => Self::Ffmpeg,
        }
    }
}

/// Proxy route selected for a configuration scope or account.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ProxyRouteDto {
    /// Inherit the route from the next lower configuration layer.
    #[default]
    Inherit,
    /// Connect directly.
    Direct,
    /// Use process environment proxy settings.
    System,
    /// Use a saved proxy by identifier.
    Saved(Uuid),
}

impl From<ProxyRoute> for ProxyRouteDto {
    fn from(value: ProxyRoute) -> Self {
        match value {
            ProxyRoute::Inherit => Self::Inherit,
            ProxyRoute::Direct => Self::Direct,
            ProxyRoute::System => Self::System,
            ProxyRoute::Saved(id) => Self::Saved(id),
        }
    }
}

impl From<ProxyRouteDto> for ProxyRoute {
    fn from(value: ProxyRouteDto) -> Self {
        match value {
            ProxyRouteDto::Inherit => Self::Inherit,
            ProxyRouteDto::Direct => Self::Direct,
            ProxyRouteDto::System => Self::System,
            ProxyRouteDto::Saved(id) => Self::Saved(id),
        }
    }
}

/// Transport scheme of a saved proxy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ProxySchemeDto {
    /// Plain HTTP proxy.
    Http,
    /// HTTPS proxy.
    Https,
    /// SOCKS5 proxy with local DNS resolution.
    Socks5,
    /// SOCKS5 proxy with remote DNS resolution.
    Socks5h,
}

impl From<ProxyScheme> for ProxySchemeDto {
    fn from(value: ProxyScheme) -> Self {
        match value {
            ProxyScheme::Http => Self::Http,
            ProxyScheme::Https => Self::Https,
            ProxyScheme::Socks5 => Self::Socks5,
            ProxyScheme::Socks5h => Self::Socks5h,
        }
    }
}

impl From<ProxySchemeDto> for ProxyScheme {
    fn from(value: ProxySchemeDto) -> Self {
        match value {
            ProxySchemeDto::Http => Self::Http,
            ProxySchemeDto::Https => Self::Https,
            ProxySchemeDto::Socks5 => Self::Socks5,
            ProxySchemeDto::Socks5h => Self::Socks5h,
        }
    }
}

/// Operations a platform account may serve.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(default, rename_all = "camelCase")]
pub struct AccountPurposeDto {
    /// Live-status and stream-URL checks.
    pub check: bool,
    /// Recording and playback.
    pub record: bool,
    /// Danmaku collection.
    pub danmaku: bool,
}

impl Default for AccountPurposeDto {
    fn default() -> Self {
        Self {
            check: true,
            record: true,
            danmaku: true,
        }
    }
}

impl From<AccountPurpose> for AccountPurposeDto {
    fn from(value: AccountPurpose) -> Self {
        Self {
            check: value.check,
            record: value.record,
            danmaku: value.danmaku,
        }
    }
}

impl From<AccountPurposeDto> for AccountPurpose {
    fn from(value: AccountPurposeDto) -> Self {
        Self {
            check: value.check,
            record: value.record,
            danmaku: value.danmaku,
        }
    }
}

/// Strategy applied to an account pool.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum AccountPoolPolicyDto {
    /// Always use the single configured account.
    Fixed,
    /// Prefer higher-priority accounts in saved order.
    #[default]
    PreferOrdered,
    /// Rotate through accounts in saved order.
    RoundRobin,
}

impl From<AccountPoolPolicy> for AccountPoolPolicyDto {
    fn from(value: AccountPoolPolicy) -> Self {
        match value {
            AccountPoolPolicy::Fixed => Self::Fixed,
            AccountPoolPolicy::PreferOrdered => Self::PreferOrdered,
            AccountPoolPolicy::RoundRobin => Self::RoundRobin,
        }
    }
}

impl From<AccountPoolPolicyDto> for AccountPoolPolicy {
    fn from(value: AccountPoolPolicyDto) -> Self {
        match value {
            AccountPoolPolicyDto::Fixed => Self::Fixed,
            AccountPoolPolicyDto::PreferOrdered => Self::PreferOrdered,
            AccountPoolPolicyDto::RoundRobin => Self::RoundRobin,
        }
    }
}

fn account_pool_failover_default() -> bool {
    true
}

fn account_pool_max_attempts_default() -> u8 {
    3
}

/// Account selection policy stored in a configuration layer.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, ToSchema)]
#[serde(tag = "mode", rename_all = "snake_case")]
pub enum AccountSelectionPolicyDto {
    /// Inherit the lower layer's selection.
    #[default]
    Inherit,
    /// Explicitly use no account.
    None,
    /// Use one fixed account without failover.
    Fixed {
        /// Account identifier.
        #[serde(rename = "accountId")]
        account_id: Uuid,
        /// Optional purpose override.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        purpose: Option<AccountPurposeDto>,
    },
    /// Use an ordered pool of accounts.
    Pool {
        /// Candidate account identifiers in saved order.
        #[serde(rename = "accountIds")]
        account_ids: Vec<Uuid>,
        /// Pool policy.
        #[serde(default)]
        policy: AccountPoolPolicyDto,
        /// Whether a failed attempt may fail over to the next account.
        #[serde(default = "account_pool_failover_default")]
        failover: bool,
        /// Maximum total attempts when failover is enabled.
        #[serde(rename = "maxAttempts", default = "account_pool_max_attempts_default")]
        max_attempts: u8,
        /// Whether checks continue anonymously when no account is usable.
        #[serde(rename = "anonymousFallback", default)]
        anonymous_fallback: bool,
        /// Optional purpose override.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        purpose: Option<AccountPurposeDto>,
    },
}

impl From<AccountSelectionPolicy> for AccountSelectionPolicyDto {
    fn from(value: AccountSelectionPolicy) -> Self {
        match value {
            AccountSelectionPolicy::Inherit => Self::Inherit,
            AccountSelectionPolicy::None => Self::None,
            AccountSelectionPolicy::Fixed {
                account_id,
                purpose,
            } => Self::Fixed {
                account_id,
                purpose: purpose.map(AccountPurposeDto::from),
            },
            AccountSelectionPolicy::Pool {
                account_ids,
                policy,
                failover,
                max_attempts,
                anonymous_fallback,
                purpose,
            } => Self::Pool {
                account_ids,
                policy: policy.into(),
                failover,
                max_attempts,
                anonymous_fallback,
                purpose: purpose.map(AccountPurposeDto::from),
            },
        }
    }
}

impl From<AccountSelectionPolicyDto> for AccountSelectionPolicy {
    fn from(value: AccountSelectionPolicyDto) -> Self {
        match value {
            AccountSelectionPolicyDto::Inherit => Self::Inherit,
            AccountSelectionPolicyDto::None => Self::None,
            AccountSelectionPolicyDto::Fixed {
                account_id,
                purpose,
            } => Self::Fixed {
                account_id,
                purpose: purpose.map(AccountPurpose::from),
            },
            AccountSelectionPolicyDto::Pool {
                account_ids,
                policy,
                failover,
                max_attempts,
                anonymous_fallback,
                purpose,
            } => Self::Pool {
                account_ids,
                policy: policy.into(),
                failover,
                max_attempts,
                anonymous_fallback,
                purpose: purpose.map(AccountPurpose::from),
            },
        }
    }
}

/// Partial concurrency overrides used in the configuration hierarchy.
#[derive(Debug, Clone, Default, Serialize, Deserialize, ToSchema)]
#[serde(default, rename_all = "camelCase")]
pub struct ConcurrencyPatchDto {
    /// Override for the global download limit.
    pub max_concurrent_downloads: Option<u32>,
    /// Override for the global post-processor limit.
    pub max_concurrent_postprocessors: Option<u32>,
    /// Per-platform overrides merged key by key.
    #[schema(value_type = Option<Object>)]
    pub platform_limits: Option<BTreeMap<String, u32>>,
}

impl From<ConcurrencyPatch> for ConcurrencyPatchDto {
    fn from(value: ConcurrencyPatch) -> Self {
        Self {
            max_concurrent_downloads: value.max_concurrent_downloads,
            max_concurrent_postprocessors: value.max_concurrent_postprocessors,
            platform_limits: value.platform_limits,
        }
    }
}

impl From<ConcurrencyPatchDto> for ConcurrencyPatch {
    fn from(value: ConcurrencyPatchDto) -> Self {
        Self {
            max_concurrent_downloads: value.max_concurrent_downloads,
            max_concurrent_postprocessors: value.max_concurrent_postprocessors,
            platform_limits: value.platform_limits,
        }
    }
}

/// Fully resolved concurrency settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(default, rename_all = "camelCase")]
pub struct ConcurrencySettingsDto {
    /// Maximum simultaneous recording downloads.
    pub max_concurrent_downloads: u32,
    /// Maximum simultaneous post-processing jobs.
    pub max_concurrent_postprocessors: u32,
    /// Optional per-platform download limits.
    pub platform_limits: BTreeMap<String, u32>,
}

impl Default for ConcurrencySettingsDto {
    fn default() -> Self {
        let defaults = ConcurrencySettings::default();
        Self {
            max_concurrent_downloads: defaults.max_concurrent_downloads,
            max_concurrent_postprocessors: defaults.max_concurrent_postprocessors,
            platform_limits: defaults.platform_limits,
        }
    }
}

impl From<ConcurrencySettings> for ConcurrencySettingsDto {
    fn from(value: ConcurrencySettings) -> Self {
        Self {
            max_concurrent_downloads: value.max_concurrent_downloads,
            max_concurrent_postprocessors: value.max_concurrent_postprocessors,
            platform_limits: value.platform_limits,
        }
    }
}

/// Partial configuration for one layer of the hierarchy. Unset fields inherit.
#[derive(Debug, Clone, Default, Serialize, Deserialize, ToSchema)]
#[serde(default, rename_all = "camelCase")]
pub struct ConfigPatchDto {
    /// Whether recording is enabled.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub recording_enabled: Option<bool>,
    /// Recording engine selection.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub download_engine: Option<RecordingEngineDto>,
    /// Output container format.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub output_format: Option<OutputFormatDto>,
    /// Maximum segment duration in seconds; zero means unlimited.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_segment_duration_secs: Option<u32>,
    /// Maximum segment size in bytes; zero means unlimited.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_segment_size_bytes: Option<u64>,
    /// Minimum retained segment size in bytes.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min_segment_size_bytes: Option<u64>,
    /// Output directory for recordings.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub output_directory: Option<String>,
    /// Whether danmaku collection is enabled.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub record_danmaku: Option<bool>,
    /// Danmaku output format.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub danmaku_output: Option<DanmakuOutputFormatDto>,
    /// Polling interval in seconds.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub poll_interval_secs: Option<u32>,
    /// Concurrency overrides.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub concurrency: Option<ConcurrencyPatchDto>,
    /// Optional recording schedule assignment.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub schedule_id: Option<Uuid>,
    /// Proxy route; `Inherit` leaves the lower layer's route in effect.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub proxy_route: Option<ProxyRouteDto>,
    /// Account selection policy; `Inherit` leaves the lower layer's policy in effect.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub account_selection: Option<AccountSelectionPolicyDto>,
    /// Whether outbound notifications are enabled.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notifications_enabled: Option<bool>,
    /// Engine-specific override object.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(value_type = Option<Object>)]
    pub engine_overrides: Option<serde_json::Value>,
    /// Platform-specific options merged key by key.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(value_type = Option<Object>)]
    pub platform_options: Option<BTreeMap<String, serde_json::Value>>,
}

impl From<ConfigPatch> for ConfigPatchDto {
    fn from(value: ConfigPatch) -> Self {
        Self {
            recording_enabled: value.recording_enabled,
            download_engine: value.download_engine.map(RecordingEngineDto::from),
            output_format: value.output_format.map(OutputFormatDto::from),
            max_segment_duration_secs: value.max_segment_duration_secs,
            max_segment_size_bytes: value.max_segment_size_bytes,
            min_segment_size_bytes: value.min_segment_size_bytes,
            output_directory: value.output_directory,
            record_danmaku: value.record_danmaku,
            danmaku_output: value.danmaku_output.map(DanmakuOutputFormatDto::from),
            poll_interval_secs: value.poll_interval_secs,
            concurrency: value.concurrency.map(ConcurrencyPatchDto::from),
            schedule_id: value.schedule_id,
            proxy_route: value.proxy_route.map(ProxyRouteDto::from),
            account_selection: value.account_selection.map(AccountSelectionPolicyDto::from),
            notifications_enabled: value.notifications_enabled,
            engine_overrides: value.engine_overrides,
            platform_options: value.platform_options,
        }
    }
}

impl From<ConfigPatchDto> for ConfigPatch {
    fn from(value: ConfigPatchDto) -> Self {
        Self {
            recording_enabled: value.recording_enabled,
            download_engine: value.download_engine.map(RecordingEngine::from),
            output_format: value.output_format.map(OutputFormat::from),
            max_segment_duration_secs: value.max_segment_duration_secs,
            max_segment_size_bytes: value.max_segment_size_bytes,
            min_segment_size_bytes: value.min_segment_size_bytes,
            output_directory: value.output_directory,
            record_danmaku: value.record_danmaku,
            danmaku_output: value.danmaku_output.map(DanmakuOutputFormat::from),
            poll_interval_secs: value.poll_interval_secs,
            concurrency: value.concurrency.map(ConcurrencyPatch::from),
            schedule_id: value.schedule_id,
            proxy_route: value.proxy_route.map(ProxyRoute::from),
            account_selection: value.account_selection.map(AccountSelectionPolicy::from),
            notifications_enabled: value.notifications_enabled,
            engine_overrides: value.engine_overrides,
            platform_options: value.platform_options,
            extra: BTreeMap::new(),
        }
    }
}

/// Request body for updating the global configuration layer.
#[derive(Debug, Clone, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct GlobalConfigRequest {
    /// Global configuration patch.
    pub config: ConfigPatchDto,
}

/// Stored global configuration layer.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct GlobalConfigResponse {
    /// Global configuration patch.
    pub config: ConfigPatchDto,
    /// Last update timestamp.
    pub updated_at: DateTime<Utc>,
}

impl From<GlobalConfig> for GlobalConfigResponse {
    fn from(value: GlobalConfig) -> Self {
        Self {
            config: ConfigPatchDto::from(value.config),
            updated_at: value.updated_at,
        }
    }
}

/// Request body for creating or updating a configuration template.
#[derive(Debug, Clone, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ConfigTemplateRequest {
    /// Display name.
    pub name: String,
    /// Optional platform restriction.
    pub platform: Option<String>,
    /// Template overrides.
    pub config: ConfigPatchDto,
}

impl ConfigTemplateRequest {
    /// Convert into validated template input.
    pub fn into_input(self) -> Result<ConfigTemplateInput, String> {
        let platform = match self.platform {
            Some(value) if !value.trim().is_empty() => Some(
                value
                    .parse::<Platform>()
                    .map_err(|error| error.to_string())?,
            ),
            Some(_) | None => None,
        };
        Ok(ConfigTemplateInput {
            name: self.name,
            platform,
            config: self.config.into(),
        })
    }
}

/// Stored configuration template.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ConfigTemplateResponse {
    /// Stable identifier.
    pub id: Uuid,
    /// Display name.
    pub name: String,
    /// Optional platform restriction.
    pub platform: Option<String>,
    /// Template overrides.
    pub config: ConfigPatchDto,
    /// Creation timestamp.
    pub created_at: DateTime<Utc>,
    /// Last update timestamp.
    pub updated_at: DateTime<Utc>,
}

impl From<ConfigTemplate> for ConfigTemplateResponse {
    fn from(value: ConfigTemplate) -> Self {
        Self {
            id: value.id,
            name: value.name,
            platform: value.platform.map(|platform| platform.as_str().to_string()),
            config: ConfigPatchDto::from(value.config),
            created_at: value.created_at,
            updated_at: value.updated_at,
        }
    }
}

/// One page of configuration templates.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ConfigTemplateListResponse {
    /// Templates on this page.
    pub items: Vec<ConfigTemplateResponse>,
    /// Total number of templates.
    pub total: u64,
    /// One-based page number.
    pub page: u32,
    /// Requested page size.
    pub size: u32,
}

/// Request body for saving a platform configuration override.
#[derive(Debug, Clone, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct PlatformConfigRequest {
    /// Platform override patch.
    pub config: ConfigPatchDto,
}

/// Stored platform configuration override.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct PlatformConfigResponse {
    /// Platform identifier.
    pub platform: String,
    /// Platform override patch.
    pub config: ConfigPatchDto,
    /// Last update timestamp.
    pub updated_at: DateTime<Utc>,
}

impl From<PlatformConfigOverride> for PlatformConfigResponse {
    fn from(value: PlatformConfigOverride) -> Self {
        Self {
            platform: value.platform.as_str().to_string(),
            config: ConfigPatchDto::from(value.config),
            updated_at: value.updated_at,
        }
    }
}

/// Request body for saving a room configuration override and template assignment.
#[derive(Debug, Clone, Default, Deserialize, ToSchema)]
#[serde(default, rename_all = "camelCase")]
pub struct RoomConfigRequest {
    /// Optional template assigned to the room.
    pub template_id: Option<Uuid>,
    /// Room override patch.
    pub config: ConfigPatchDto,
}

/// Stored room configuration override.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct RoomConfigResponse {
    /// Room identifier.
    pub room_id: Uuid,
    /// Optional template assigned to the room.
    pub template_id: Option<Uuid>,
    /// Room override patch.
    pub config: ConfigPatchDto,
    /// Last update timestamp.
    pub updated_at: DateTime<Utc>,
}

impl From<RoomConfigOverride> for RoomConfigResponse {
    fn from(value: RoomConfigOverride) -> Self {
        Self {
            room_id: value.room_id,
            template_id: value.template_id,
            config: ConfigPatchDto::from(value.config),
            updated_at: value.updated_at,
        }
    }
}

/// Day of week used by weekly schedule windows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum WeekdayDto {
    /// Monday.
    Monday,
    /// Tuesday.
    Tuesday,
    /// Wednesday.
    Wednesday,
    /// Thursday.
    Thursday,
    /// Friday.
    Friday,
    /// Saturday.
    Saturday,
    /// Sunday.
    Sunday,
}

impl From<Weekday> for WeekdayDto {
    fn from(value: Weekday) -> Self {
        match value {
            Weekday::Monday => Self::Monday,
            Weekday::Tuesday => Self::Tuesday,
            Weekday::Wednesday => Self::Wednesday,
            Weekday::Thursday => Self::Thursday,
            Weekday::Friday => Self::Friday,
            Weekday::Saturday => Self::Saturday,
            Weekday::Sunday => Self::Sunday,
        }
    }
}

impl From<WeekdayDto> for Weekday {
    fn from(value: WeekdayDto) -> Self {
        match value {
            WeekdayDto::Monday => Self::Monday,
            WeekdayDto::Tuesday => Self::Tuesday,
            WeekdayDto::Wednesday => Self::Wednesday,
            WeekdayDto::Thursday => Self::Thursday,
            WeekdayDto::Friday => Self::Friday,
            WeekdayDto::Saturday => Self::Saturday,
            WeekdayDto::Sunday => Self::Sunday,
        }
    }
}

/// A weekly local-time schedule window.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct WeeklyWindowDto {
    /// Days on which the window starts.
    pub days_of_week: Vec<WeekdayDto>,
    /// Start local time (`HH:MM` or `HH:MM:SS`).
    pub start_time: String,
    /// End local time (`HH:MM` or `HH:MM:SS`).
    pub end_time: String,
    /// Optional IANA timezone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timezone: Option<String>,
}

impl From<WeeklyWindow> for WeeklyWindowDto {
    fn from(value: WeeklyWindow) -> Self {
        Self {
            days_of_week: value
                .days_of_week
                .into_iter()
                .map(WeekdayDto::from)
                .collect(),
            start_time: value.start_time.format("%H:%M:%S").to_string(),
            end_time: value.end_time.format("%H:%M:%S").to_string(),
            timezone: value.timezone,
        }
    }
}

impl WeeklyWindowDto {
    fn into_window(self) -> Result<WeeklyWindow, String> {
        WeeklyWindow::from_hhmm(
            self.days_of_week.into_iter().map(Weekday::from).collect(),
            &self.start_time,
            &self.end_time,
            self.timezone,
        )
        .map_err(|error| error.to_string())
    }
}

fn recording_schedule_enabled_default() -> bool {
    true
}

/// Request body for creating or updating a recording schedule.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(default, rename_all = "camelCase")]
pub struct RecordingScheduleRequest {
    /// Display name.
    pub name: String,
    /// Whether the schedule is active.
    pub enabled: bool,
    /// Weekly local-time windows.
    pub weekly_windows: Vec<WeeklyWindowDto>,
    /// Optional cron expression filter.
    pub cron_expression: Option<String>,
    /// Optional timezone for the cron expression.
    pub cron_timezone: Option<String>,
    /// Allowed categories; empty allows any category.
    pub categories: Vec<String>,
}

impl Default for RecordingScheduleRequest {
    fn default() -> Self {
        Self {
            name: String::new(),
            enabled: recording_schedule_enabled_default(),
            weekly_windows: Vec::new(),
            cron_expression: None,
            cron_timezone: None,
            categories: Vec::new(),
        }
    }
}

impl RecordingScheduleRequest {
    /// Convert into validated schedule input.
    pub fn into_input(self) -> Result<RecordingScheduleInput, String> {
        let weekly_windows = self
            .weekly_windows
            .into_iter()
            .map(WeeklyWindowDto::into_window)
            .collect::<Result<Vec<_>, _>>()?;
        Ok(RecordingScheduleInput {
            name: self.name,
            enabled: self.enabled,
            weekly_windows,
            cron_expression: self.cron_expression,
            cron_timezone: self.cron_timezone,
            categories: self.categories,
        })
    }
}

/// Stored recording schedule.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct RecordingScheduleResponse {
    /// Stable identifier.
    pub id: Uuid,
    /// Display name.
    pub name: String,
    /// Whether the schedule is active.
    pub enabled: bool,
    /// Weekly local-time windows.
    pub weekly_windows: Vec<WeeklyWindowDto>,
    /// Optional cron expression filter.
    pub cron_expression: Option<String>,
    /// Optional timezone for the cron expression.
    pub cron_timezone: Option<String>,
    /// Allowed categories.
    pub categories: Vec<String>,
    /// Creation timestamp.
    pub created_at: DateTime<Utc>,
    /// Last update timestamp.
    pub updated_at: DateTime<Utc>,
}

impl From<RecordingSchedule> for RecordingScheduleResponse {
    fn from(value: RecordingSchedule) -> Self {
        Self {
            id: value.id,
            name: value.name,
            enabled: value.enabled,
            weekly_windows: value
                .weekly_windows
                .into_iter()
                .map(WeeklyWindowDto::from)
                .collect(),
            cron_expression: value.cron_expression,
            cron_timezone: value.cron_timezone,
            categories: value.categories,
            created_at: value.created_at,
            updated_at: value.updated_at,
        }
    }
}

/// One page of recording schedules.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct RecordingScheduleListResponse {
    /// Schedules on this page.
    pub items: Vec<RecordingScheduleResponse>,
    /// Total number of schedules.
    pub total: u64,
    /// One-based page number.
    pub page: u32,
    /// Requested page size.
    pub size: u32,
}

/// Request body for creating or updating a saved proxy.
#[derive(Debug, Clone, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct SavedProxyRequest {
    /// Display name.
    pub name: String,
    /// Proxy transport scheme.
    pub scheme: ProxySchemeDto,
    /// Proxy host without scheme or path.
    pub host: String,
    /// Proxy port.
    pub port: u16,
    /// Optional username.
    pub username: Option<String>,
    /// Optional password; omitted or blank on update keeps the stored value.
    pub password: Option<String>,
}

impl SavedProxyRequest {
    /// Convert into proxy input; blank password is treated as omitted.
    pub fn into_input(self) -> ProxyInput {
        ProxyInput {
            name: self.name,
            scheme: self.scheme.into(),
            host: self.host,
            port: self.port,
            username: self.username,
            password: self.password.filter(|value| !value.trim().is_empty()),
        }
    }
}

/// Stored saved proxy without credentials.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct SavedProxyResponse {
    /// Stable identifier.
    pub id: Uuid,
    /// Display name.
    pub name: String,
    /// Proxy transport scheme.
    pub scheme: ProxySchemeDto,
    /// Proxy host.
    pub host: String,
    /// Proxy port.
    pub port: u16,
    /// Optional username.
    pub username: Option<String>,
    /// Whether a password is stored.
    pub has_password: bool,
    /// Creation timestamp.
    pub created_at: DateTime<Utc>,
    /// Last update timestamp.
    pub updated_at: DateTime<Utc>,
}

impl From<SavedProxy> for SavedProxyResponse {
    fn from(value: SavedProxy) -> Self {
        Self {
            id: value.id,
            name: value.name,
            scheme: value.scheme.into(),
            host: value.host,
            port: value.port,
            username: value.username,
            has_password: value.password.is_some(),
            created_at: value.created_at,
            updated_at: value.updated_at,
        }
    }
}

/// One page of saved proxies.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct SavedProxyListResponse {
    /// Proxies on this page.
    pub items: Vec<SavedProxyResponse>,
    /// Total number of proxies.
    pub total: u64,
    /// One-based page number.
    pub page: u32,
    /// Requested page size.
    pub size: u32,
}

fn platform_account_enabled_default() -> bool {
    true
}

/// Request body for creating or updating a platform account.
#[derive(Debug, Clone, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct PlatformAccountRequest {
    /// Account platform.
    pub platform: String,
    /// Display name.
    pub name: String,
    /// Whether the account may be selected.
    #[serde(default = "platform_account_enabled_default")]
    pub enabled: bool,
    /// Cookie secret; omitted keeps the stored value, blank clears it on update.
    pub cookie: Option<String>,
    /// Token secret; omitted keeps the stored value, blank clears it on update.
    pub token: Option<String>,
    /// Refresh-token secret; omitted keeps the stored value, blank clears it on update.
    pub refresh_token: Option<String>,
    /// Higher priority accounts are preferred by ordered pools.
    #[serde(default)]
    pub priority: i32,
    /// Proxy route for operations performed with this account.
    #[serde(default)]
    pub proxy_route: ProxyRouteDto,
    /// Operations this account may serve.
    #[serde(default)]
    pub use_purpose: AccountPurposeDto,
}

impl PlatformAccountRequest {
    /// Convert into account input.
    pub fn into_input(self) -> Result<AccountInput, String> {
        let platform = self
            .platform
            .parse::<Platform>()
            .map_err(|error| error.to_string())?;
        Ok(AccountInput {
            platform,
            name: self.name,
            enabled: self.enabled,
            cookie: self.cookie,
            token: self.token,
            refresh_token: self.refresh_token,
            priority: self.priority,
            proxy_route: self.proxy_route.into(),
            use_purpose: self.use_purpose.into(),
        })
    }
}

/// Stored platform account without credentials.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct PlatformAccountResponse {
    /// Stable identifier.
    pub id: Uuid,
    /// Account platform.
    pub platform: String,
    /// Display name.
    pub name: String,
    /// Whether the account may be selected.
    pub enabled: bool,
    /// Whether a cookie is stored.
    pub has_cookie: bool,
    /// Whether a token is stored.
    pub has_token: bool,
    /// Whether a refresh token is stored.
    pub has_refresh_token: bool,
    /// Priority.
    pub priority: i32,
    /// Proxy route.
    pub proxy_route: ProxyRouteDto,
    /// Operations this account may serve.
    pub use_purpose: AccountPurposeDto,
    /// Creation timestamp.
    pub created_at: DateTime<Utc>,
    /// Last update timestamp.
    pub updated_at: DateTime<Utc>,
}

impl From<PlatformAccount> for PlatformAccountResponse {
    fn from(value: PlatformAccount) -> Self {
        Self {
            id: value.id,
            platform: value.platform.as_str().to_string(),
            name: value.name,
            enabled: value.enabled,
            has_cookie: value.cookie.is_some(),
            has_token: value.token.is_some(),
            has_refresh_token: value.refresh_token.is_some(),
            priority: value.priority,
            proxy_route: value.proxy_route.into(),
            use_purpose: value.use_purpose.into(),
            created_at: value.created_at,
            updated_at: value.updated_at,
        }
    }
}

/// One page of platform accounts.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct PlatformAccountListResponse {
    /// Accounts on this page.
    pub items: Vec<PlatformAccountResponse>,
    /// Total number of accounts.
    pub total: u64,
    /// One-based page number.
    pub page: u32,
    /// Requested page size.
    pub size: u32,
}

/// Query parameters for resolving effective configuration.
#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
#[serde(rename_all = "camelCase")]
pub struct EffectiveConfigQuery {
    /// Platform identifier; defaults to `douyin`.
    pub platform: Option<String>,
    /// Room identifier whose override layer should be included.
    pub room_id: Option<Uuid>,
    /// Template identifier to layer directly instead of the room's assignment.
    pub template_id: Option<Uuid>,
}

/// Fully resolved effective configuration.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct EffectiveConfigResponse {
    /// Whether recording is enabled.
    pub recording_enabled: bool,
    /// Selected recording engine.
    pub download_engine: RecordingEngineDto,
    /// Selected output format.
    pub output_format: OutputFormatDto,
    /// Maximum segment duration in seconds.
    pub max_segment_duration_secs: u32,
    /// Maximum segment size in bytes.
    pub max_segment_size_bytes: u64,
    /// Minimum retained segment size in bytes.
    pub min_segment_size_bytes: u64,
    /// Output directory for recordings.
    pub output_directory: Option<String>,
    /// Whether danmaku collection is enabled.
    pub record_danmaku: bool,
    /// Danmaku output format.
    pub danmaku_output: DanmakuOutputFormatDto,
    /// Polling interval in seconds.
    pub poll_interval_secs: u32,
    /// Resolved concurrency settings.
    pub concurrency: ConcurrencySettingsDto,
    /// Assigned template identifier.
    pub template_id: Option<Uuid>,
    /// Assigned recording schedule identifier.
    pub schedule_id: Option<Uuid>,
    /// Resolved proxy route.
    pub proxy_route: ProxyRouteDto,
    /// Resolved account selection policy.
    pub account_selection: AccountSelectionPolicyDto,
    /// Whether notifications are enabled.
    pub notifications_enabled: bool,
    /// Merged engine override object.
    #[schema(value_type = Object)]
    pub engine_overrides: serde_json::Value,
    /// Merged platform options.
    #[schema(value_type = Object)]
    pub platform_options: BTreeMap<String, serde_json::Value>,
}

impl From<EffectiveConfig> for EffectiveConfigResponse {
    fn from(value: EffectiveConfig) -> Self {
        Self {
            recording_enabled: value.recording_enabled,
            download_engine: value.download_engine.into(),
            output_format: value.output_format.into(),
            max_segment_duration_secs: value.max_segment_duration_secs,
            max_segment_size_bytes: value.max_segment_size_bytes,
            min_segment_size_bytes: value.min_segment_size_bytes,
            output_directory: value.output_directory,
            record_danmaku: value.record_danmaku,
            danmaku_output: value.danmaku_output.into(),
            poll_interval_secs: value.poll_interval_secs,
            concurrency: value.concurrency.into(),
            template_id: value.template_id,
            schedule_id: value.schedule_id,
            proxy_route: value.proxy_route.into(),
            account_selection: value.account_selection.into(),
            notifications_enabled: value.notifications_enabled,
            engine_overrides: value.engine_overrides,
            platform_options: value.platform_options,
        }
    }
}

/// Proxy route used by notification channels.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum NotificationProxyConfigDto {
    /// Follow process/system proxy environment variables.
    Inherit,
    /// Connect directly without any proxy.
    Direct,
    /// Use an explicit proxy URL.
    Explicit {
        /// Proxy URL; omitted or blank on update keeps the stored URL.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        url: Option<String>,
    },
}

impl From<NotificationProxyConfigDto> for ProxyConfig {
    fn from(value: NotificationProxyConfigDto) -> Self {
        match value {
            NotificationProxyConfigDto::Inherit => Self::Inherit,
            NotificationProxyConfigDto::Direct => Self::Direct,
            NotificationProxyConfigDto::Explicit { url } => Self::Explicit {
                url: url.unwrap_or_default(),
            },
        }
    }
}

/// One custom header for a generic webhook.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct WebhookHeaderDto {
    /// Header name.
    pub name: String,
    /// Header value; omitted or blank on update keeps the stored value.
    pub value: Option<String>,
}

/// Authentication for a generic webhook.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum WebhookAuthDto {
    /// `Authorization: Bearer <token>`.
    Bearer {
        /// Bearer token.
        #[serde(default)]
        token: Option<String>,
    },
    /// HTTP Basic authentication.
    Basic {
        /// Basic username.
        #[serde(default)]
        username: Option<String>,
        /// Basic password.
        #[serde(default)]
        password: Option<String>,
    },
    /// Arbitrary authentication header.
    Header {
        /// Header name.
        name: String,
        /// Header value.
        #[serde(default)]
        value: Option<String>,
    },
}

/// Channel-kind-specific configuration input.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum NotificationChannelConfigDto {
    /// Generic webhook.
    Webhook {
        /// Destination URL; omitted or blank on update keeps the stored URL.
        #[serde(default)]
        url: Option<String>,
        /// HTTP method.
        #[serde(default)]
        method: Option<String>,
        /// Extra headers.
        #[serde(default)]
        headers: Option<Vec<WebhookHeaderDto>>,
        /// Optional authentication.
        #[serde(default)]
        auth: Option<WebhookAuthDto>,
        /// Request timeout in seconds.
        #[serde(default, rename = "timeoutSecs")]
        timeout_secs: Option<u64>,
        /// Proxy route.
        #[serde(default)]
        proxy: Option<NotificationProxyConfigDto>,
    },
    /// SMTP email.
    Email {
        /// SMTP host.
        #[serde(default)]
        host: Option<String>,
        /// SMTP port.
        #[serde(default)]
        port: Option<u16>,
        /// Optional SMTP username.
        #[serde(default)]
        username: Option<String>,
        /// Optional SMTP password; omitted or blank on update keeps the stored value.
        #[serde(default)]
        password: Option<String>,
        /// Sender mailbox address.
        #[serde(default)]
        from: Option<String>,
        /// Recipient mailbox addresses.
        #[serde(default)]
        to: Option<Vec<String>>,
        /// TLS mode (`none`, `starttls`, or `tls`).
        #[serde(default)]
        tls: Option<String>,
        /// SMTP timeout in seconds.
        #[serde(default, rename = "timeoutSecs")]
        timeout_secs: Option<u64>,
    },
    /// Feishu custom-bot webhook.
    Feishu {
        /// Feishu webhook URL; omitted or blank on update keeps the stored URL.
        #[serde(default, rename = "webhookUrl")]
        webhook_url: Option<String>,
        /// Optional signing secret; omitted or blank on update keeps the stored value.
        #[serde(default)]
        secret: Option<String>,
        /// Request timeout in seconds.
        #[serde(default, rename = "timeoutSecs")]
        timeout_secs: Option<u64>,
        /// Proxy route.
        #[serde(default)]
        proxy: Option<NotificationProxyConfigDto>,
    },
    /// DingTalk custom-robot webhook.
    #[serde(rename = "dingtalk")]
    DingTalk {
        /// DingTalk webhook URL; omitted or blank on update keeps the stored URL.
        #[serde(default, rename = "webhookUrl")]
        webhook_url: Option<String>,
        /// Optional HMAC signing secret; omitted or blank on update keeps the stored value.
        #[serde(default)]
        secret: Option<String>,
        /// Message format (`markdown` or `action_card`).
        #[serde(default)]
        format: Option<String>,
        /// Optional security keyword.
        #[serde(default)]
        keyword: Option<String>,
        /// Request timeout in seconds.
        #[serde(default, rename = "timeoutSecs")]
        timeout_secs: Option<u64>,
        /// Proxy route.
        #[serde(default)]
        proxy: Option<NotificationProxyConfigDto>,
    },
}

/// Custom header name on a channel response.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct WebhookHeaderResponse {
    /// Header name.
    pub name: String,
}

/// Redacted channel-kind-specific configuration response.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum NotificationChannelConfigResponse {
    /// Generic webhook, without URL, header values, or authentication.
    Webhook {
        /// Whether a destination URL is configured.
        #[serde(rename = "urlConfigured")]
        url_configured: bool,
        /// HTTP method.
        method: String,
        /// Configured header names.
        headers: Vec<WebhookHeaderResponse>,
        /// Authentication scheme type, when configured.
        #[serde(rename = "authType")]
        auth_type: Option<String>,
        /// Whether authentication is configured.
        #[serde(rename = "authConfigured")]
        auth_configured: bool,
        /// Request timeout in seconds.
        #[serde(rename = "timeoutSecs")]
        timeout_secs: u64,
        /// Redacted proxy route.
        proxy: NotificationProxyConfigDto,
    },
    /// SMTP email, without password.
    Email {
        /// SMTP host.
        host: String,
        /// SMTP port.
        port: u16,
        /// Optional SMTP username.
        username: Option<String>,
        /// Sender mailbox address.
        from: String,
        /// Recipient mailbox addresses.
        to: Vec<String>,
        /// TLS mode.
        tls: String,
        /// SMTP timeout in seconds.
        #[serde(rename = "timeoutSecs")]
        timeout_secs: u64,
        /// Whether a password is stored.
        #[serde(rename = "passwordConfigured")]
        password_configured: bool,
    },
    /// Feishu webhook, without URL or signing secret.
    Feishu {
        /// Whether a webhook URL is configured.
        #[serde(rename = "webhookUrlConfigured")]
        webhook_url_configured: bool,
        /// Whether a signing secret is stored.
        #[serde(rename = "secretConfigured")]
        secret_configured: bool,
        /// Request timeout in seconds.
        #[serde(rename = "timeoutSecs")]
        timeout_secs: u64,
        /// Redacted proxy route.
        proxy: NotificationProxyConfigDto,
    },
    /// DingTalk webhook, without URL or signing secret.
    #[serde(rename = "dingtalk")]
    DingTalk {
        /// Whether a webhook URL is configured.
        #[serde(rename = "webhookUrlConfigured")]
        webhook_url_configured: bool,
        /// Whether a signing secret is stored.
        #[serde(rename = "secretConfigured")]
        secret_configured: bool,
        /// Message format.
        format: String,
        /// Optional security keyword.
        keyword: Option<String>,
        /// Request timeout in seconds.
        #[serde(rename = "timeoutSecs")]
        timeout_secs: u64,
        /// Redacted proxy route.
        proxy: NotificationProxyConfigDto,
    },
}

/// Event subscriptions for one notification channel.
#[derive(Debug, Clone, Default, Serialize, Deserialize, ToSchema)]
#[serde(default, rename_all = "camelCase")]
pub struct NotificationSubscriptionsDto {
    /// Explicitly subscribed event kinds.
    pub event_kinds: Vec<String>,
    /// Explicitly subscribed categories.
    pub categories: Vec<String>,
}

impl From<NotificationSubscriptions> for NotificationSubscriptionsDto {
    fn from(value: NotificationSubscriptions) -> Self {
        Self {
            event_kinds: value
                .event_kinds
                .into_iter()
                .map(|kind| kind.as_str().to_string())
                .collect(),
            categories: value
                .categories
                .into_iter()
                .map(|category| category.as_str().to_string())
                .collect(),
        }
    }
}

impl From<NotificationSubscriptionsDto> for NotificationSubscriptions {
    fn from(value: NotificationSubscriptionsDto) -> Self {
        Self {
            event_kinds: value
                .event_kinds
                .into_iter()
                .map(|kind| NotificationEventKind::parse(&kind))
                .collect(),
            categories: value
                .categories
                .into_iter()
                .map(|category| NotificationCategory::parse(&category))
                .collect(),
        }
    }
}

fn notification_channel_enabled_default() -> bool {
    true
}

fn notification_channel_priority_default() -> u8 {
    NotificationPriority::Normal.as_int()
}

fn notification_channel_language_default() -> String {
    ChannelLanguage::Auto.as_str().to_string()
}

/// Request body for creating or updating a notification channel.
#[derive(Debug, Clone, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct NotificationChannelRequest {
    /// Human-readable channel name.
    pub name: String,
    /// Whether regular deliveries are enabled.
    #[serde(default = "notification_channel_enabled_default")]
    pub enabled: bool,
    /// Minimum event priority on the 0-10 scale.
    #[serde(default = "notification_channel_priority_default")]
    pub min_priority: u8,
    /// Rendering language (`auto`, `en`, or `zh-CN`).
    #[serde(default = "notification_channel_language_default")]
    pub language: String,
    /// Kind-specific configuration.
    pub config: NotificationChannelConfigDto,
    /// Event subscriptions.
    #[serde(default)]
    pub subscriptions: NotificationSubscriptionsDto,
}

impl NotificationChannelRequest {
    /// Resolve the channel with secret preservation for updates.
    pub fn into_channel(
        self,
        now: DateTime<Utc>,
        existing: Option<&NotificationChannel>,
    ) -> Result<NotificationChannel, String> {
        let name = self.name.trim().to_string();
        if name.is_empty() {
            return Err("notification channel name must not be empty".to_string());
        }
        if name.chars().count() > 200 {
            return Err("notification channel name must be at most 200 characters".to_string());
        }
        let min_priority = NotificationPriority::from_int(self.min_priority)
            .ok_or_else(|| "minPriority must be between 0 and 10".to_string())?;
        let language = ChannelLanguage::parse(&self.language)
            .ok_or_else(|| format!("unknown notification language `{}`", self.language))?;
        let config =
            resolve_notification_config(self.config, existing.map(|channel| &channel.config))?;
        if let Some(existing) = existing
            && existing.kind != config.kind()
        {
            return Err("channel kind cannot change on update".to_string());
        }
        let subscriptions: NotificationSubscriptions = self.subscriptions.into();
        let (id, created_at) = match existing {
            Some(channel) => (channel.id, channel.created_at),
            None => (Uuid::now_v7(), now),
        };
        Ok(NotificationChannel {
            id,
            name,
            kind: config.kind(),
            enabled: self.enabled,
            min_priority,
            language,
            config,
            subscriptions,
            created_at,
            updated_at: now,
        })
    }
}

fn non_blank_text(value: String) -> Option<String> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

fn non_blank_secret(value: Option<String>) -> Option<String> {
    value.filter(|value| !value.trim().is_empty())
}

fn resolve_notification_proxy(
    input: Option<NotificationProxyConfigDto>,
    existing: Option<&ProxyConfig>,
) -> Result<ProxyConfig, String> {
    match input {
        None => Ok(existing.cloned().unwrap_or(ProxyConfig::Inherit)),
        Some(NotificationProxyConfigDto::Inherit) => Ok(ProxyConfig::Inherit),
        Some(NotificationProxyConfigDto::Direct) => Ok(ProxyConfig::Direct),
        Some(NotificationProxyConfigDto::Explicit { url }) => {
            let url = non_blank_secret(url).or_else(|| match existing {
                Some(ProxyConfig::Explicit { url }) => Some(url.clone()),
                _ => None,
            });
            let url = url.ok_or_else(|| "explicit proxy url is required".to_string())?;
            Ok(ProxyConfig::Explicit { url })
        }
    }
}

fn proxy_config_response(proxy: ProxyConfig) -> NotificationProxyConfigDto {
    match proxy {
        ProxyConfig::Inherit => NotificationProxyConfigDto::Inherit,
        ProxyConfig::Direct => NotificationProxyConfigDto::Direct,
        ProxyConfig::Explicit { .. } => NotificationProxyConfigDto::Explicit { url: None },
    }
}

fn resolve_webhook_headers(
    input: Option<Vec<WebhookHeaderDto>>,
    existing: &[WebhookHeader],
) -> Result<Vec<WebhookHeader>, String> {
    let Some(headers) = input else {
        return Ok(existing.to_vec());
    };
    let mut resolved = Vec::with_capacity(headers.len());
    for header in headers {
        let name = non_blank_text(header.name)
            .ok_or_else(|| "webhook header name is required".to_string())?;
        let value = non_blank_secret(header.value)
            .or_else(|| {
                existing
                    .iter()
                    .find(|stored| stored.name.eq_ignore_ascii_case(&name))
                    .map(|stored| stored.value.clone())
            })
            .unwrap_or_default();
        resolved.push(WebhookHeader { name, value });
    }
    Ok(resolved)
}

fn resolve_webhook_auth(
    input: WebhookAuthDto,
    existing: Option<&WebhookAuth>,
) -> Result<WebhookAuth, String> {
    match input {
        WebhookAuthDto::Bearer { token } => {
            let token = non_blank_secret(token)
                .or_else(|| match existing {
                    Some(WebhookAuth::Bearer { token }) => Some(token.clone()),
                    _ => None,
                })
                .ok_or_else(|| "bearer token is required".to_string())?;
            Ok(WebhookAuth::Bearer { token })
        }
        WebhookAuthDto::Basic { username, password } => {
            let username = username
                .and_then(non_blank_text)
                .or_else(|| match existing {
                    Some(WebhookAuth::Basic { username, .. }) => Some(username.clone()),
                    _ => None,
                })
                .ok_or_else(|| "basic auth username is required".to_string())?;
            let password = non_blank_secret(password)
                .or_else(|| match existing {
                    Some(WebhookAuth::Basic { password, .. }) => Some(password.clone()),
                    _ => None,
                })
                .ok_or_else(|| "basic auth password is required".to_string())?;
            Ok(WebhookAuth::Basic { username, password })
        }
        WebhookAuthDto::Header { name, value } => {
            let name =
                non_blank_text(name).ok_or_else(|| "auth header name is required".to_string())?;
            let value = non_blank_secret(value)
                .or_else(|| match existing {
                    Some(WebhookAuth::Header {
                        name: existing_name,
                        value,
                    }) if existing_name.eq_ignore_ascii_case(&name) => Some(value.clone()),
                    _ => None,
                })
                .ok_or_else(|| "auth header value is required".to_string())?;
            Ok(WebhookAuth::Header { name, value })
        }
    }
}

fn parse_email_tls(value: &str) -> Result<EmailTlsMode, String> {
    match value.trim().to_ascii_lowercase().as_str() {
        "none" | "plain" => Ok(EmailTlsMode::None),
        "starttls" | "start_tls" => Ok(EmailTlsMode::StartTls),
        "tls" | "ssl" | "implicit" => Ok(EmailTlsMode::Tls),
        _ => Err(format!("unknown email TLS mode `{value}`")),
    }
}

fn parse_dingtalk_format(value: &str) -> Result<DingTalkFormat, String> {
    match value.trim().to_ascii_lowercase().as_str() {
        "markdown" => Ok(DingTalkFormat::Markdown),
        "action_card" | "actioncard" => Ok(DingTalkFormat::ActionCard),
        _ => Err(format!("unknown DingTalk format `{value}`")),
    }
}

fn positive_timeout(value: u64, field: &str) -> Result<u64, String> {
    if value == 0 {
        Err(format!("{field} must be greater than zero"))
    } else {
        Ok(value)
    }
}

fn resolve_notification_config(
    input: NotificationChannelConfigDto,
    existing: Option<&NotificationChannelConfig>,
) -> Result<NotificationChannelConfig, String> {
    match input {
        NotificationChannelConfigDto::Webhook {
            url,
            method,
            headers,
            auth,
            timeout_secs,
            proxy,
        } => {
            if let Some(NotificationChannelConfig::Webhook(existing)) = existing {
                let url = non_blank_secret(url).unwrap_or_else(|| existing.url.clone());
                if url.trim().is_empty() {
                    return Err("webhook url is required".to_string());
                }
                let method = method
                    .and_then(non_blank_text)
                    .unwrap_or_else(|| existing.method.clone());
                let headers = resolve_webhook_headers(headers, &existing.headers)?;
                let auth = match auth {
                    Some(auth) => Some(resolve_webhook_auth(auth, existing.auth.as_ref())?),
                    None => existing.auth.clone(),
                };
                let timeout_secs =
                    positive_timeout(timeout_secs.unwrap_or(existing.timeout_secs), "timeoutSecs")?;
                let proxy = resolve_notification_proxy(proxy, Some(&existing.proxy))?;
                Ok(NotificationChannelConfig::Webhook(WebhookConfig {
                    url,
                    method,
                    headers,
                    auth,
                    timeout_secs,
                    proxy,
                }))
            } else {
                let url =
                    non_blank_secret(url).ok_or_else(|| "webhook url is required".to_string())?;
                let method = method
                    .and_then(non_blank_text)
                    .unwrap_or_else(|| "POST".to_string());
                let headers = resolve_webhook_headers(headers, &[])?;
                let auth = auth
                    .map(|auth| resolve_webhook_auth(auth, None))
                    .transpose()?;
                let timeout_secs = positive_timeout(timeout_secs.unwrap_or(30), "timeoutSecs")?;
                let proxy = resolve_notification_proxy(proxy, None)?;
                Ok(NotificationChannelConfig::Webhook(WebhookConfig {
                    url,
                    method,
                    headers,
                    auth,
                    timeout_secs,
                    proxy,
                }))
            }
        }
        NotificationChannelConfigDto::Email {
            host,
            port,
            username,
            password,
            from,
            to,
            tls,
            timeout_secs,
        } => {
            if let Some(NotificationChannelConfig::Email(existing)) = existing {
                let host = host
                    .and_then(non_blank_text)
                    .unwrap_or_else(|| existing.host.clone());
                if host.is_empty() {
                    return Err("email host is required".to_string());
                }
                let port = port.unwrap_or(existing.port);
                if port == 0 {
                    return Err("email port must be between 1 and 65535".to_string());
                }
                let username = match username {
                    Some(value) => non_blank_text(value),
                    None => existing.username.clone(),
                };
                let password = non_blank_secret(password).or_else(|| existing.password.clone());
                let from = from
                    .and_then(non_blank_text)
                    .unwrap_or_else(|| existing.from.clone());
                if from.is_empty() {
                    return Err("email from address is required".to_string());
                }
                let to = match to {
                    Some(list) => list
                        .into_iter()
                        .filter_map(non_blank_text)
                        .collect::<Vec<_>>(),
                    None => existing.to.clone(),
                };
                if to.is_empty() {
                    return Err("email recipient list is required".to_string());
                }
                let tls = match tls {
                    Some(value) => parse_email_tls(&value)?,
                    None => existing.tls,
                };
                let timeout_secs =
                    positive_timeout(timeout_secs.unwrap_or(existing.timeout_secs), "timeoutSecs")?;
                Ok(NotificationChannelConfig::Email(EmailConfig {
                    host,
                    port,
                    username,
                    password,
                    from,
                    to,
                    tls,
                    timeout_secs,
                }))
            } else {
                let host = host
                    .and_then(non_blank_text)
                    .ok_or_else(|| "email host is required".to_string())?;
                let port = port.unwrap_or(587);
                if port == 0 {
                    return Err("email port must be between 1 and 65535".to_string());
                }
                let username = username.and_then(non_blank_text);
                let password = non_blank_secret(password);
                let from = from
                    .and_then(non_blank_text)
                    .ok_or_else(|| "email from address is required".to_string())?;
                let to = to
                    .unwrap_or_default()
                    .into_iter()
                    .filter_map(non_blank_text)
                    .collect::<Vec<_>>();
                if to.is_empty() {
                    return Err("email recipient list is required".to_string());
                }
                let tls = match tls {
                    Some(value) => parse_email_tls(&value)?,
                    None => EmailTlsMode::StartTls,
                };
                let timeout_secs = positive_timeout(timeout_secs.unwrap_or(30), "timeoutSecs")?;
                Ok(NotificationChannelConfig::Email(EmailConfig {
                    host,
                    port,
                    username,
                    password,
                    from,
                    to,
                    tls,
                    timeout_secs,
                }))
            }
        }
        NotificationChannelConfigDto::Feishu {
            webhook_url,
            secret,
            timeout_secs,
            proxy,
        } => {
            if let Some(NotificationChannelConfig::Feishu(existing)) = existing {
                let webhook_url =
                    non_blank_secret(webhook_url).unwrap_or_else(|| existing.webhook_url.clone());
                if webhook_url.trim().is_empty() {
                    return Err("feishu webhookUrl is required".to_string());
                }
                let secret = non_blank_secret(secret).or_else(|| existing.secret.clone());
                let timeout_secs =
                    positive_timeout(timeout_secs.unwrap_or(existing.timeout_secs), "timeoutSecs")?;
                let proxy = resolve_notification_proxy(proxy, Some(&existing.proxy))?;
                Ok(NotificationChannelConfig::Feishu(FeishuConfig {
                    webhook_url,
                    secret,
                    timeout_secs,
                    proxy,
                }))
            } else {
                let webhook_url = non_blank_secret(webhook_url)
                    .ok_or_else(|| "feishu webhookUrl is required".to_string())?;
                let secret = non_blank_secret(secret);
                let timeout_secs = positive_timeout(timeout_secs.unwrap_or(30), "timeoutSecs")?;
                let proxy = resolve_notification_proxy(proxy, None)?;
                Ok(NotificationChannelConfig::Feishu(FeishuConfig {
                    webhook_url,
                    secret,
                    timeout_secs,
                    proxy,
                }))
            }
        }
        NotificationChannelConfigDto::DingTalk {
            webhook_url,
            secret,
            format,
            keyword,
            timeout_secs,
            proxy,
        } => {
            if let Some(NotificationChannelConfig::DingTalk(existing)) = existing {
                let webhook_url =
                    non_blank_secret(webhook_url).unwrap_or_else(|| existing.webhook_url.clone());
                if webhook_url.trim().is_empty() {
                    return Err("dingtalk webhookUrl is required".to_string());
                }
                let secret = non_blank_secret(secret).or_else(|| existing.secret.clone());
                let format = match format {
                    Some(value) => parse_dingtalk_format(&value)?,
                    None => existing.format,
                };
                let keyword = match keyword {
                    Some(value) => non_blank_text(value),
                    None => existing.keyword.clone(),
                };
                let timeout_secs =
                    positive_timeout(timeout_secs.unwrap_or(existing.timeout_secs), "timeoutSecs")?;
                let proxy = resolve_notification_proxy(proxy, Some(&existing.proxy))?;
                Ok(NotificationChannelConfig::DingTalk(DingTalkConfig {
                    webhook_url,
                    secret,
                    format,
                    keyword,
                    timeout_secs,
                    proxy,
                }))
            } else {
                let webhook_url = non_blank_secret(webhook_url)
                    .ok_or_else(|| "dingtalk webhookUrl is required".to_string())?;
                let secret = non_blank_secret(secret);
                let format = match format {
                    Some(value) => parse_dingtalk_format(&value)?,
                    None => DingTalkFormat::Markdown,
                };
                let keyword = keyword.and_then(non_blank_text);
                let timeout_secs = positive_timeout(timeout_secs.unwrap_or(30), "timeoutSecs")?;
                let proxy = resolve_notification_proxy(proxy, None)?;
                Ok(NotificationChannelConfig::DingTalk(DingTalkConfig {
                    webhook_url,
                    secret,
                    format,
                    keyword,
                    timeout_secs,
                    proxy,
                }))
            }
        }
    }
}

/// Configured notification channel with redacted secrets.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct NotificationChannelResponse {
    /// Channel identifier.
    pub id: Uuid,
    /// Human-readable channel name.
    pub name: String,
    /// Channel kind.
    pub kind: String,
    /// Whether regular deliveries are enabled.
    pub enabled: bool,
    /// Minimum event priority on the 0-10 scale.
    pub min_priority: u8,
    /// Rendering language.
    pub language: String,
    /// Redacted kind-specific configuration.
    pub config: NotificationChannelConfigResponse,
    /// Event subscriptions.
    pub subscriptions: NotificationSubscriptionsDto,
    /// Creation timestamp.
    pub created_at: DateTime<Utc>,
    /// Last update timestamp.
    pub updated_at: DateTime<Utc>,
}

impl From<NotificationChannel> for NotificationChannelResponse {
    fn from(channel: NotificationChannel) -> Self {
        let config = match channel.config {
            NotificationChannelConfig::Webhook(config) => {
                let auth_type = config.auth.as_ref().map(|auth| match auth {
                    WebhookAuth::Bearer { .. } => "bearer".to_string(),
                    WebhookAuth::Basic { .. } => "basic".to_string(),
                    WebhookAuth::Header { .. } => "header".to_string(),
                });
                NotificationChannelConfigResponse::Webhook {
                    url_configured: !config.url.trim().is_empty(),
                    method: config.method,
                    headers: config
                        .headers
                        .into_iter()
                        .map(|header| WebhookHeaderResponse { name: header.name })
                        .collect(),
                    auth_type,
                    auth_configured: config.auth.is_some(),
                    timeout_secs: config.timeout_secs,
                    proxy: proxy_config_response(config.proxy),
                }
            }
            NotificationChannelConfig::Email(config) => NotificationChannelConfigResponse::Email {
                host: config.host,
                port: config.port,
                username: config.username,
                from: config.from,
                to: config.to,
                tls: config.tls.as_str().to_string(),
                timeout_secs: config.timeout_secs,
                password_configured: config.password.is_some(),
            },
            NotificationChannelConfig::Feishu(config) => {
                NotificationChannelConfigResponse::Feishu {
                    webhook_url_configured: !config.webhook_url.trim().is_empty(),
                    secret_configured: config.secret.is_some(),
                    timeout_secs: config.timeout_secs,
                    proxy: proxy_config_response(config.proxy),
                }
            }
            NotificationChannelConfig::DingTalk(config) => {
                NotificationChannelConfigResponse::DingTalk {
                    webhook_url_configured: !config.webhook_url.trim().is_empty(),
                    secret_configured: config.secret.is_some(),
                    format: config.format.as_str().to_string(),
                    keyword: config.keyword,
                    timeout_secs: config.timeout_secs,
                    proxy: proxy_config_response(config.proxy),
                }
            }
        };
        Self {
            id: channel.id,
            name: channel.name,
            kind: channel.kind.as_str().to_string(),
            enabled: channel.enabled,
            min_priority: channel.min_priority.as_int(),
            language: channel.language.as_str().to_string(),
            config,
            subscriptions: channel.subscriptions.into(),
            created_at: channel.created_at,
            updated_at: channel.updated_at,
        }
    }
}

/// One page of notification channels.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct NotificationChannelListResponse {
    /// Channels on this page.
    pub items: Vec<NotificationChannelResponse>,
    /// Total number of channels.
    pub total: u64,
    /// One-based page number.
    pub page: u32,
    /// Requested page size.
    pub size: u32,
}

/// One logged notification event.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct NotificationEventResponse {
    /// Event identifier.
    pub id: Uuid,
    /// Event kind.
    pub kind: String,
    /// Priority on the 0-10 scale.
    pub priority: u8,
    /// Routing category.
    pub category: String,
    /// Short title.
    pub title: String,
    /// Human-readable body.
    pub body: String,
    /// Event language.
    pub language: String,
    /// Occurrence timestamp.
    pub occurred_at: DateTime<Utc>,
    /// Structured payload.
    #[schema(value_type = Object)]
    pub data: serde_json::Value,
}

impl From<NotificationEvent> for NotificationEventResponse {
    fn from(event: NotificationEvent) -> Self {
        Self {
            id: event.id,
            kind: event.kind.as_str().to_string(),
            priority: event.priority.as_int(),
            category: event.category.as_str().to_string(),
            title: event.title,
            body: event.body,
            language: event.language.as_str().to_string(),
            occurred_at: event.occurred_at,
            data: event.data,
        }
    }
}

/// One page of notification events.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct NotificationEventListResponse {
    /// Events on this page, newest first.
    pub items: Vec<NotificationEventResponse>,
    /// One-based page number.
    pub page: u32,
    /// Requested page size.
    pub size: u32,
    /// Whether another page may exist.
    pub has_more: bool,
}

/// One notification channel delivery attempt.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct NotificationDeliveryResponse {
    /// Delivery identifier.
    pub id: Uuid,
    /// Event being delivered.
    pub event_id: Uuid,
    /// Target channel.
    pub channel_id: Uuid,
    /// Delivery status.
    pub status: String,
    /// Number of send attempts.
    pub attempts: u32,
    /// Safe last error summary.
    pub last_error: Option<String>,
    /// Next scheduled attempt time.
    pub next_attempt_at: Option<DateTime<Utc>>,
    /// Creation timestamp.
    pub created_at: DateTime<Utc>,
    /// Last update timestamp.
    pub updated_at: DateTime<Utc>,
    /// Successful delivery timestamp.
    pub delivered_at: Option<DateTime<Utc>>,
}

impl From<DeliveryAttempt> for NotificationDeliveryResponse {
    fn from(value: DeliveryAttempt) -> Self {
        Self {
            id: value.id,
            event_id: value.event_id,
            channel_id: value.channel_id,
            status: value.status.as_str().to_string(),
            attempts: value.attempts,
            last_error: value.last_error,
            next_attempt_at: value.next_attempt_at,
            created_at: value.created_at,
            updated_at: value.updated_at,
            delivered_at: value.delivered_at,
        }
    }
}

/// One page of notification deliveries.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct NotificationDeliveryListResponse {
    /// Deliveries on this page, newest first.
    pub items: Vec<NotificationDeliveryResponse>,
    /// One-based page number.
    pub page: u32,
    /// Requested page size.
    pub size: u32,
    /// Whether another page may exist.
    pub has_more: bool,
}

/// Query parameters for paginated notification deliveries.
#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
#[serde(rename_all = "camelCase")]
pub struct NotificationDeliveryQuery {
    /// One-based page number.
    pub page: Option<u32>,
    /// Page size, at most 100.
    pub size: Option<u32>,
    /// Restrict deliveries to one event.
    pub event_id: Option<Uuid>,
}

/// Aggregate notification counters.
#[derive(Debug, Clone, Copy, Default, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct NotificationStatsResponse {
    /// Events accepted into the notification log.
    pub queued: u64,
    /// Channel deliveries that succeeded.
    pub delivered: u64,
    /// Channel deliveries that failed permanently.
    pub failed: u64,
    /// Events with no matching channel plus dropped deliveries.
    pub dropped: u64,
}

impl From<NotificationStats> for NotificationStatsResponse {
    fn from(value: NotificationStats) -> Self {
        Self {
            queued: value.queued,
            delivered: value.delivered,
            failed: value.failed,
            dropped: value.dropped,
        }
    }
}

/// Stage at which a workflow is triggered.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum TriggerStageDto {
    /// One file finished arriving for a segment.
    #[default]
    Segment,
    /// Both video and danmaku for a segment are ready.
    PairedSegment,
    /// The live session ended.
    SessionComplete,
}

impl From<TriggerStage> for TriggerStageDto {
    fn from(value: TriggerStage) -> Self {
        match value {
            TriggerStage::Segment => Self::Segment,
            TriggerStage::PairedSegment => Self::PairedSegment,
            TriggerStage::SessionComplete => Self::SessionComplete,
        }
    }
}

impl From<TriggerStageDto> for TriggerStage {
    fn from(value: TriggerStageDto) -> Self {
        match value {
            TriggerStageDto::Segment => Self::Segment,
            TriggerStageDto::PairedSegment => Self::PairedSegment,
            TriggerStageDto::SessionComplete => Self::SessionComplete,
        }
    }
}

/// Post-processing operation executed by one workflow step.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ProcessorKindDto {
    /// Remux or transcode.
    #[default]
    Remux,
    /// Concatenate or merge videos.
    #[serde(alias = "concat", alias = "join")]
    Merge,
    /// Extract a thumbnail.
    Thumbnail,
    /// Extract audio.
    AudioExtract,
    /// Create an archive.
    #[serde(alias = "compression", alias = "compress")]
    Archive,
    /// Write metadata.
    Metadata,
    /// Convert danmaku XML to ASS.
    #[serde(alias = "danmaku_factory", alias = "danmu_to_ass")]
    DanmakuToAss,
    /// Burn ASS subtitles into video.
    #[serde(alias = "burn_ass", alias = "burn_subtitles")]
    AssBurnin,
    /// Copy or move files.
    CopyMove,
    /// Write STRM files.
    Strm,
    /// Delete files.
    Delete,
    /// Execute a command.
    #[serde(alias = "command")]
    Execute,
}

impl From<ProcessorKind> for ProcessorKindDto {
    fn from(value: ProcessorKind) -> Self {
        match value {
            ProcessorKind::Remux => Self::Remux,
            ProcessorKind::Merge => Self::Merge,
            ProcessorKind::Thumbnail => Self::Thumbnail,
            ProcessorKind::AudioExtract => Self::AudioExtract,
            ProcessorKind::Archive => Self::Archive,
            ProcessorKind::Metadata => Self::Metadata,
            ProcessorKind::DanmakuToAss => Self::DanmakuToAss,
            ProcessorKind::AssBurnin => Self::AssBurnin,
            ProcessorKind::CopyMove => Self::CopyMove,
            ProcessorKind::Strm => Self::Strm,
            ProcessorKind::Delete => Self::Delete,
            ProcessorKind::Execute => Self::Execute,
        }
    }
}

impl From<ProcessorKindDto> for ProcessorKind {
    fn from(value: ProcessorKindDto) -> Self {
        match value {
            ProcessorKindDto::Remux => Self::Remux,
            ProcessorKindDto::Merge => Self::Merge,
            ProcessorKindDto::Thumbnail => Self::Thumbnail,
            ProcessorKindDto::AudioExtract => Self::AudioExtract,
            ProcessorKindDto::Archive => Self::Archive,
            ProcessorKindDto::Metadata => Self::Metadata,
            ProcessorKindDto::DanmakuToAss => Self::DanmakuToAss,
            ProcessorKindDto::AssBurnin => Self::AssBurnin,
            ProcessorKindDto::CopyMove => Self::CopyMove,
            ProcessorKindDto::Strm => Self::Strm,
            ProcessorKindDto::Delete => Self::Delete,
            ProcessorKindDto::Execute => Self::Execute,
        }
    }
}

/// Lifecycle state of a workflow task.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum TaskStatusDto {
    /// Waiting to run.
    Pending,
    /// Executing.
    Running,
    /// Finished successfully.
    Succeeded,
    /// Finished with failure.
    Failed,
    /// Cancelled before completion.
    Cancelled,
}

impl From<TaskStatus> for TaskStatusDto {
    fn from(value: TaskStatus) -> Self {
        match value {
            TaskStatus::Pending => Self::Pending,
            TaskStatus::Running => Self::Running,
            TaskStatus::Succeeded => Self::Succeeded,
            TaskStatus::Failed => Self::Failed,
            TaskStatus::Cancelled => Self::Cancelled,
        }
    }
}

/// Lifecycle state of a single step run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum StepRunStatusDto {
    /// Waiting to run.
    Pending,
    /// Executing.
    Running,
    /// Finished successfully.
    Succeeded,
    /// Finished with failure.
    Failed,
    /// Cancelled.
    Cancelled,
    /// Skipped.
    Skipped,
}

impl From<StepRunStatus> for StepRunStatusDto {
    fn from(value: StepRunStatus) -> Self {
        match value {
            StepRunStatus::Pending => Self::Pending,
            StepRunStatus::Running => Self::Running,
            StepRunStatus::Succeeded => Self::Succeeded,
            StepRunStatus::Failed => Self::Failed,
            StepRunStatus::Cancelled => Self::Cancelled,
            StepRunStatus::Skipped => Self::Skipped,
        }
    }
}

/// Bounded exponential retry policy for a workflow or a single step.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(default, rename_all = "camelCase")]
pub struct RetryPolicyDto {
    /// Total attempts including the first one.
    pub max_attempts: u32,
    /// Delay before the second attempt in milliseconds.
    pub initial_delay_ms: u64,
    /// Upper bound for any retry delay in milliseconds.
    pub max_delay_ms: u64,
    /// Exponential multiplier for subsequent attempts.
    pub multiplier: f64,
}

impl Default for RetryPolicyDto {
    fn default() -> Self {
        let defaults = RetryPolicy::default();
        Self {
            max_attempts: defaults.max_attempts,
            initial_delay_ms: defaults.initial_delay_ms,
            max_delay_ms: defaults.max_delay_ms,
            multiplier: defaults.multiplier,
        }
    }
}

impl From<RetryPolicy> for RetryPolicyDto {
    fn from(value: RetryPolicy) -> Self {
        Self {
            max_attempts: value.max_attempts,
            initial_delay_ms: value.initial_delay_ms,
            max_delay_ms: value.max_delay_ms,
            multiplier: value.multiplier,
        }
    }
}

impl From<RetryPolicyDto> for RetryPolicy {
    fn from(value: RetryPolicyDto) -> Self {
        Self {
            max_attempts: value.max_attempts,
            initial_delay_ms: value.initial_delay_ms,
            max_delay_ms: value.max_delay_ms,
            multiplier: value.multiplier,
        }
    }
}

fn workflow_max_concurrency_default() -> u16 {
    WorkflowSettings::default().max_concurrency
}

/// Workflow-level concurrency, retry, and timeout settings.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(default, rename_all = "camelCase")]
pub struct WorkflowSettingsDto {
    /// Maximum number of steps that may run concurrently.
    pub max_concurrency: u16,
    /// Default retry policy for steps without their own policy.
    pub retry: RetryPolicyDto,
    /// Default timeout in seconds for each step attempt.
    pub timeout_secs: Option<u64>,
}

impl Default for WorkflowSettingsDto {
    fn default() -> Self {
        let defaults = WorkflowSettings::default();
        Self {
            max_concurrency: workflow_max_concurrency_default(),
            retry: RetryPolicyDto::from(defaults.retry),
            timeout_secs: defaults.timeout_secs,
        }
    }
}

impl From<WorkflowSettings> for WorkflowSettingsDto {
    fn from(value: WorkflowSettings) -> Self {
        Self {
            max_concurrency: value.max_concurrency,
            retry: value.retry.into(),
            timeout_secs: value.timeout_secs,
        }
    }
}

impl From<WorkflowSettingsDto> for WorkflowSettings {
    fn from(value: WorkflowSettingsDto) -> Self {
        Self {
            max_concurrency: value.max_concurrency,
            retry: value.retry.into(),
            timeout_secs: value.timeout_secs,
        }
    }
}

/// One step in a workflow DAG.
#[derive(Debug, Clone, Default, Serialize, Deserialize, ToSchema)]
#[serde(default, rename_all = "camelCase")]
pub struct WorkflowStepDto {
    /// Unique step identifier within the workflow.
    pub id: String,
    /// Optional display name.
    pub name: Option<String>,
    /// Processor executed by this step.
    pub processor: ProcessorKindDto,
    /// Processor configuration object.
    #[schema(value_type = Object)]
    pub config: serde_json::Value,
    /// Direct dependencies whose outputs become this step's inputs.
    pub depends_on: Vec<String>,
    /// Step-level retry override.
    pub retry: Option<RetryPolicyDto>,
    /// Step-level timeout override in seconds.
    pub timeout_secs: Option<u64>,
    /// Whether outputs also forward to the next stage.
    pub forward_to_next_stage: bool,
}

impl From<WorkflowStep> for WorkflowStepDto {
    fn from(value: WorkflowStep) -> Self {
        Self {
            id: value.id,
            name: value.name,
            processor: value.processor.into(),
            config: value.config,
            depends_on: value.depends_on,
            retry: value.retry.map(RetryPolicyDto::from),
            timeout_secs: value.timeout_secs,
            forward_to_next_stage: value.forward_to_next_stage,
        }
    }
}

impl From<WorkflowStepDto> for WorkflowStep {
    fn from(value: WorkflowStepDto) -> Self {
        Self {
            id: value.id,
            name: value.name,
            processor: value.processor.into(),
            config: value.config,
            depends_on: value.depends_on,
            retry: value.retry.map(RetryPolicy::from),
            timeout_secs: value.timeout_secs,
            forward_to_next_stage: value.forward_to_next_stage,
        }
    }
}

/// Request body for creating, updating, or validating a workflow definition.
#[derive(Debug, Clone, Default, Serialize, Deserialize, ToSchema)]
#[serde(default, rename_all = "camelCase")]
pub struct WorkflowRequest {
    /// Workflow display name.
    pub name: String,
    /// Optional description.
    pub description: Option<String>,
    /// Stage at which the workflow is triggered.
    pub trigger_stage: TriggerStageDto,
    /// Ordered workflow steps.
    pub steps: Vec<WorkflowStepDto>,
    /// Workflow-level settings.
    pub settings: WorkflowSettingsDto,
}

impl WorkflowRequest {
    /// Build a workflow definition with the supplied identifier.
    pub fn into_definition(self, id: Uuid) -> WorkflowDefinition {
        WorkflowDefinition {
            id,
            name: self.name,
            description: self.description,
            trigger_stage: self.trigger_stage.into(),
            steps: self.steps.into_iter().map(WorkflowStep::from).collect(),
            settings: self.settings.into(),
        }
    }
}

/// Stored workflow definition.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct WorkflowResponse {
    /// Stable identifier.
    pub id: Uuid,
    /// Workflow display name.
    pub name: String,
    /// Optional description.
    pub description: Option<String>,
    /// Trigger stage.
    pub trigger_stage: TriggerStageDto,
    /// Ordered workflow steps.
    pub steps: Vec<WorkflowStepDto>,
    /// Workflow-level settings.
    pub settings: WorkflowSettingsDto,
}

impl From<WorkflowDefinition> for WorkflowResponse {
    fn from(value: WorkflowDefinition) -> Self {
        Self {
            id: value.id,
            name: value.name,
            description: value.description,
            trigger_stage: value.trigger_stage.into(),
            steps: value.steps.into_iter().map(WorkflowStepDto::from).collect(),
            settings: value.settings.into(),
        }
    }
}

/// One page of workflow definitions.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct WorkflowListResponse {
    /// Workflows on this page.
    pub items: Vec<WorkflowResponse>,
    /// One-based page number.
    pub page: u32,
    /// Requested page size.
    pub size: u32,
    /// Whether another page may exist.
    pub has_more: bool,
}

/// Result of validating a workflow definition.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct WorkflowValidateResponse {
    /// Whether the definition is valid.
    pub valid: bool,
}

/// Request body for creating or updating an operation preset.
#[derive(Debug, Clone, Default, Serialize, Deserialize, ToSchema)]
#[serde(default, rename_all = "camelCase")]
pub struct OperationPresetRequest {
    /// Preset display name.
    pub name: String,
    /// Optional description.
    pub description: Option<String>,
    /// Processor configured by the preset.
    pub processor: ProcessorKindDto,
    /// Processor configuration object.
    #[schema(value_type = Object)]
    pub config: serde_json::Value,
}

impl OperationPresetRequest {
    /// Build a custom preset with the supplied identifier.
    pub fn into_preset(self, id: Uuid) -> OperationPreset {
        let mut preset = OperationPreset::new(self.name, self.processor.into(), self.config);
        preset.id = id;
        preset.description = self.description;
        preset
    }

    /// Build an updated preset while preserving creation metadata and built-in status.
    pub fn into_preset_update(self, existing: &OperationPreset) -> OperationPreset {
        let mut preset = self.into_preset(existing.id);
        preset.built_in = existing.built_in;
        preset.created_at = existing.created_at;
        preset.updated_at = Utc::now();
        preset
    }
}

/// Stored operation preset.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct OperationPresetResponse {
    /// Stable identifier.
    pub id: Uuid,
    /// Preset display name.
    pub name: String,
    /// Optional description.
    pub description: Option<String>,
    /// Processor configured by the preset.
    pub processor: ProcessorKindDto,
    /// Processor configuration object.
    #[schema(value_type = Object)]
    pub config: serde_json::Value,
    /// Whether the preset is bundled with the application.
    pub built_in: bool,
    /// Creation timestamp.
    pub created_at: DateTime<Utc>,
    /// Last update timestamp.
    pub updated_at: DateTime<Utc>,
}

impl From<OperationPreset> for OperationPresetResponse {
    fn from(value: OperationPreset) -> Self {
        Self {
            id: value.id,
            name: value.name,
            description: value.description,
            processor: value.processor.into(),
            config: value.config,
            built_in: value.built_in,
            created_at: value.created_at,
            updated_at: value.updated_at,
        }
    }
}

/// One page of operation presets.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct OperationPresetListResponse {
    /// Presets on this page.
    pub items: Vec<OperationPresetResponse>,
    /// One-based page number.
    pub page: u32,
    /// Requested page size.
    pub size: u32,
    /// Whether another page may exist.
    pub has_more: bool,
}

/// One workflow stage inside a recipe request.
#[derive(Debug, Clone, Default, Serialize, Deserialize, ToSchema)]
#[serde(default, rename_all = "camelCase")]
pub struct RecipeStageRequest {
    /// Stage at which the workflow runs.
    pub stage: TriggerStageDto,
    /// Workflow definition executed for this stage.
    pub workflow: WorkflowRequest,
}

/// One workflow stage inside a stored recipe.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct RecipeStageResponse {
    /// Stage at which the workflow runs.
    pub stage: TriggerStageDto,
    /// Workflow definition executed for this stage.
    pub workflow: WorkflowResponse,
}

impl From<RecipeStage> for RecipeStageResponse {
    fn from(value: RecipeStage) -> Self {
        Self {
            stage: value.stage.into(),
            workflow: value.workflow.into(),
        }
    }
}

/// Request body for creating or updating a workflow recipe.
#[derive(Debug, Clone, Default, Serialize, Deserialize, ToSchema)]
#[serde(default, rename_all = "camelCase")]
pub struct RecipeRequest {
    /// Recipe display name.
    pub name: String,
    /// Optional description.
    pub description: Option<String>,
    /// Workflows bound to trigger stages.
    pub stages: Vec<RecipeStageRequest>,
}

impl RecipeRequest {
    /// Build a recipe with the supplied identifier and fresh stage workflow identifiers.
    pub fn into_recipe(self, id: Uuid) -> Recipe {
        let stages = self
            .stages
            .into_iter()
            .map(|entry| RecipeStage {
                stage: entry.stage.into(),
                workflow: entry.workflow.into_definition(Uuid::now_v7()),
            })
            .collect();
        let mut recipe = Recipe::new(self.name, stages);
        recipe.id = id;
        recipe.description = self.description;
        recipe
    }

    /// Build an updated recipe while preserving creation metadata and stage workflow identifiers.
    pub fn into_recipe_update(self, existing: &Recipe) -> Recipe {
        let stages = self
            .stages
            .into_iter()
            .map(|entry| {
                let stage: TriggerStage = entry.stage.into();
                let workflow_id = existing
                    .stages
                    .iter()
                    .find(|stored| stored.stage == stage)
                    .map(|stored| stored.workflow.id)
                    .unwrap_or_else(Uuid::now_v7);
                RecipeStage {
                    stage,
                    workflow: entry.workflow.into_definition(workflow_id),
                }
            })
            .collect();
        Recipe {
            id: existing.id,
            name: self.name,
            description: self.description,
            stages,
            built_in: existing.built_in,
            created_at: existing.created_at,
            updated_at: Utc::now(),
        }
    }
}

/// Stored workflow recipe.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct RecipeResponse {
    /// Stable identifier.
    pub id: Uuid,
    /// Recipe display name.
    pub name: String,
    /// Optional description.
    pub description: Option<String>,
    /// Workflows bound to trigger stages.
    pub stages: Vec<RecipeStageResponse>,
    /// Whether the recipe is bundled with the application.
    pub built_in: bool,
    /// Creation timestamp.
    pub created_at: DateTime<Utc>,
    /// Last update timestamp.
    pub updated_at: DateTime<Utc>,
}

impl From<Recipe> for RecipeResponse {
    fn from(value: Recipe) -> Self {
        Self {
            id: value.id,
            name: value.name,
            description: value.description,
            stages: value
                .stages
                .into_iter()
                .map(RecipeStageResponse::from)
                .collect(),
            built_in: value.built_in,
            created_at: value.created_at,
            updated_at: value.updated_at,
        }
    }
}

/// One page of workflow recipes.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct RecipeListResponse {
    /// Recipes on this page.
    pub items: Vec<RecipeResponse>,
    /// One-based page number.
    pub page: u32,
    /// Requested page size.
    pub size: u32,
    /// Whether another page may exist.
    pub has_more: bool,
}

/// Task context metadata available to processors.
#[derive(Debug, Clone, Default, Serialize, Deserialize, ToSchema)]
#[serde(default, rename_all = "camelCase")]
pub struct TaskMetadataDto {
    /// Streamer identifier.
    pub streamer_id: Option<String>,
    /// Streamer display name.
    pub streamer_name: Option<String>,
    /// Live session identifier.
    pub session_id: Option<String>,
    /// Live session title.
    pub session_title: Option<String>,
    /// Platform identifier.
    pub platform: Option<String>,
    /// Live session start time.
    pub session_start: Option<DateTime<Utc>>,
    /// Recipe identifier.
    pub recipe_id: Option<Uuid>,
    /// Optional session pairing manifest.
    #[schema(value_type = Option<Object>)]
    pub manifest: Option<serde_json::Value>,
    /// Paths generated by the paired-segment stage.
    pub paired_outputs: Vec<String>,
}

impl From<TaskMetadata> for TaskMetadataDto {
    fn from(value: TaskMetadata) -> Self {
        Self {
            streamer_id: value.streamer_id,
            streamer_name: value.streamer_name,
            session_id: value.session_id,
            session_title: value.session_title,
            platform: value.platform,
            session_start: value.session_start,
            recipe_id: value.recipe_id,
            manifest: value.manifest,
            paired_outputs: value.paired_outputs,
        }
    }
}

impl From<TaskMetadataDto> for TaskMetadata {
    fn from(value: TaskMetadataDto) -> Self {
        Self {
            streamer_id: value.streamer_id,
            streamer_name: value.streamer_name,
            session_id: value.session_id,
            session_title: value.session_title,
            platform: value.platform,
            session_start: value.session_start,
            recipe_id: value.recipe_id,
            manifest: value.manifest,
            paired_outputs: value.paired_outputs,
        }
    }
}

/// Request body for creating and queueing a workflow task.
#[derive(Debug, Clone, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct CreateWorkflowTaskRequest {
    /// Workflow definition to execute.
    pub workflow_id: Uuid,
    /// Input file paths.
    #[serde(default)]
    pub inputs: Vec<String>,
    /// Task context metadata.
    #[serde(default)]
    pub metadata: TaskMetadataDto,
    /// Optional room identifier associated with the task.
    pub room_id: Option<Uuid>,
    /// Optional live session identifier associated with the task.
    pub live_session_id: Option<Uuid>,
    /// Optional recording segment identifier associated with the task.
    pub recording_segment_id: Option<Uuid>,
}

/// Progress snapshot for an entire task.
#[derive(Debug, Clone, Default, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct TaskProgressDto {
    /// Total step count.
    pub total_steps: u32,
    /// Completed steps.
    pub completed_steps: u32,
    /// Failed or cancelled steps.
    pub failed_steps: u32,
    /// Skipped steps.
    pub skipped_steps: u32,
    /// Running steps.
    pub running_steps: u32,
    /// Pending steps.
    pub pending_steps: u32,
    /// Completed terminal steps as a percentage.
    pub percent: f32,
    /// Current running step identifier.
    pub current_step_id: Option<String>,
}

impl From<TaskProgress> for TaskProgressDto {
    fn from(value: TaskProgress) -> Self {
        Self {
            total_steps: value.total_steps,
            completed_steps: value.completed_steps,
            failed_steps: value.failed_steps,
            skipped_steps: value.skipped_steps,
            running_steps: value.running_steps,
            pending_steps: value.pending_steps,
            percent: value.percent,
            current_step_id: value.current_step_id,
        }
    }
}

/// Progress snapshot reported by a running processor.
#[derive(Debug, Clone, Default, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct StepProgressDto {
    /// Percentage in `0.0..=100.0`.
    pub percent: Option<f32>,
    /// Bytes processed.
    pub bytes_done: Option<u64>,
    /// Total bytes.
    pub bytes_total: Option<u64>,
    /// Files processed.
    pub files_done: Option<u64>,
    /// Total files.
    pub files_total: Option<u64>,
    /// Optional progress message.
    pub message: Option<String>,
}

impl From<StepProgress> for StepProgressDto {
    fn from(value: StepProgress) -> Self {
        Self {
            percent: value.percent,
            bytes_done: value.bytes_done,
            bytes_total: value.bytes_total,
            files_done: value.files_done,
            files_total: value.files_total,
            message: value.message,
        }
    }
}

/// One file a processor skipped during a step.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct SkippedFileDto {
    /// Path of the skipped file.
    pub path: String,
    /// Skip reason.
    pub reason: String,
    /// Whether the file passed through to downstream steps.
    pub passed_through: bool,
}

impl From<SkippedFile> for SkippedFileDto {
    fn from(value: SkippedFile) -> Self {
        Self {
            path: value.path,
            reason: value.reason,
            passed_through: value.passed_through,
        }
    }
}

/// Persisted execution record for one workflow step.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct StepRunResponse {
    /// Step run identifier.
    pub id: Uuid,
    /// Task identifier.
    pub task_id: Uuid,
    /// Step identifier within the workflow.
    pub step_id: String,
    /// Processor kind.
    pub processor: ProcessorKindDto,
    /// Step status.
    pub status: StepRunStatusDto,
    /// Current or last attempt number.
    pub attempt: u32,
    /// Input paths.
    pub inputs: Vec<String>,
    /// Output paths passed downstream.
    pub outputs: Vec<String>,
    /// Newly produced paths.
    pub produced: Vec<String>,
    /// Removed paths.
    pub removed: Vec<String>,
    /// Skipped files.
    pub skipped: Vec<SkippedFileDto>,
    /// Step progress.
    pub progress: StepProgressDto,
    /// Captured log output.
    pub logs: String,
    /// Optional processor metadata.
    #[schema(value_type = Option<Object>)]
    pub metadata: Option<serde_json::Value>,
    /// Failure message.
    pub failure: Option<String>,
    /// Skip or cancellation reason.
    pub reason: Option<String>,
    /// Start timestamp.
    pub started_at: Option<DateTime<Utc>>,
    /// Completion timestamp.
    pub completed_at: Option<DateTime<Utc>>,
    /// Creation timestamp.
    pub created_at: DateTime<Utc>,
}

impl From<StepRun> for StepRunResponse {
    fn from(value: StepRun) -> Self {
        Self {
            id: value.id,
            task_id: value.task_id,
            step_id: value.step_id,
            processor: value.processor.into(),
            status: value.status.into(),
            attempt: value.attempt,
            inputs: value.inputs,
            outputs: value.outputs,
            produced: value.produced,
            removed: value.removed,
            skipped: value
                .skipped
                .into_iter()
                .map(SkippedFileDto::from)
                .collect(),
            progress: value.progress.into(),
            logs: value.logs,
            metadata: value.metadata,
            failure: value.failure,
            reason: value.reason,
            started_at: value.started_at,
            completed_at: value.completed_at,
            created_at: value.created_at,
        }
    }
}

/// Persisted workflow task.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct WorkflowTaskResponse {
    /// Task identifier.
    pub id: Uuid,
    /// Source workflow identifier.
    pub workflow_id: Option<Uuid>,
    /// Source workflow name.
    pub workflow_name: String,
    /// Trigger stage.
    pub stage: TriggerStageDto,
    /// Task status.
    pub status: TaskStatusDto,
    /// Optional room identifier.
    pub room_id: Option<Uuid>,
    /// Optional live session identifier.
    pub live_session_id: Option<Uuid>,
    /// Optional recording segment identifier.
    pub recording_segment_id: Option<Uuid>,
    /// Workflow snapshot captured when the task was created.
    pub workflow: WorkflowResponse,
    /// Input paths.
    pub inputs: Vec<String>,
    /// Output paths.
    pub outputs: Vec<String>,
    /// Task progress.
    pub progress: TaskProgressDto,
    /// Failure summary.
    pub failure: Option<String>,
    /// Task context metadata.
    pub metadata: TaskMetadataDto,
    /// Creation timestamp.
    pub created_at: DateTime<Utc>,
    /// Start timestamp.
    pub started_at: Option<DateTime<Utc>>,
    /// Completion timestamp.
    pub completed_at: Option<DateTime<Utc>>,
}

impl From<WorkflowTask> for WorkflowTaskResponse {
    fn from(value: WorkflowTask) -> Self {
        Self {
            id: value.id,
            workflow_id: value.workflow_id,
            workflow_name: value.workflow_name,
            stage: value.stage.into(),
            status: value.status.into(),
            room_id: value.room_id,
            live_session_id: value.live_session_id,
            recording_segment_id: value.recording_segment_id,
            workflow: value.workflow.into(),
            inputs: value.inputs,
            outputs: value.outputs,
            progress: value.progress.into(),
            failure: value.failure,
            metadata: value.metadata.into(),
            created_at: value.created_at,
            started_at: value.started_at,
            completed_at: value.completed_at,
        }
    }
}

/// Workflow task with its step runs.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct WorkflowTaskDetailResponse {
    /// Task state.
    pub task: WorkflowTaskResponse,
    /// Step runs in creation order.
    pub steps: Vec<StepRunResponse>,
}

/// One page of workflow tasks.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct WorkflowTaskListResponse {
    /// Tasks on this page, newest first.
    pub items: Vec<WorkflowTaskResponse>,
    /// Total number of matching tasks.
    pub total: u64,
    /// One-based page number.
    pub page: u32,
    /// Requested page size.
    pub size: u32,
}

/// Query parameters for listing workflow tasks.
#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
#[serde(rename_all = "camelCase")]
pub struct WorkflowTaskListQuery {
    /// One-based page number.
    pub page: Option<u32>,
    /// Page size, at most 100.
    pub size: Option<u32>,
    /// Restrict to tasks created from this workflow.
    pub workflow_id: Option<Uuid>,
    /// Restrict to one task status.
    pub status: Option<String>,
    /// Restrict to one trigger stage.
    pub stage: Option<String>,
}

/// Result of requesting cancellation of a running workflow task.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct WorkflowTaskCancelResponse {
    /// Task identifier.
    pub task_id: Uuid,
    /// Whether cancellation was requested.
    pub cancellation_requested: bool,
}

/// Query parameters for exporting stored danmaku as XML.
#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
#[serde(rename_all = "camelCase")]
pub struct DanmakuExportQuery {
    /// Restrict export to one live session.
    pub live_session_id: Option<Uuid>,
    /// Timeline origin; defaults to the earliest stored message.
    pub origin: Option<DateTime<Utc>>,
}

/// Configurable parameters for ASS danmaku conversion.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(default, rename_all = "camelCase")]
pub struct DanmakuAssOptionsDto {
    /// Canvas width in pixels.
    pub width: u32,
    /// Canvas height in pixels.
    pub height: u32,
    /// Font family name.
    pub font_name: String,
    /// Baseline font pixel size.
    pub font_size: u32,
    /// Text opacity in `1..=255`.
    pub opacity: u8,
    /// Scrolling traversal duration in seconds.
    pub scroll_time_secs: f64,
    /// Fixed top/bottom danmaku duration in seconds.
    pub fix_time_secs: f64,
    /// Scrolling speed policy (`bilibili_smooth` or `constant_duration`).
    pub scroll_speed: String,
    /// Density mode: `-1` no overlap, `0` unlimited, `> 0` max active.
    pub density: i32,
    /// Fraction of canvas height used by normal danmaku.
    pub display_area: f64,
    /// Fraction of canvas height used by scrolling danmaku.
    pub scroll_area: f64,
    /// Prefix normal danmaku with sender names.
    pub show_usernames: bool,
    /// Render gift, SuperChat, and guard message cards.
    pub show_msgbox: bool,
    /// Minimum message-card value in yuan.
    pub gift_min_price: f64,
    /// Block right-to-left scrolling danmaku.
    pub block_r2l: bool,
    /// Block left-to-right scrolling danmaku.
    pub block_l2r: bool,
    /// Block top-fixed danmaku.
    pub block_top: bool,
    /// Block bottom-fixed danmaku.
    pub block_bottom: bool,
    /// Block Mode-7 special danmaku.
    pub block_special: bool,
    /// Block non-white colored danmaku.
    pub block_color: bool,
    /// Block duplicate active danmaku.
    pub block_repeat: bool,
    /// Blacklist rules.
    pub blacklist_rules: Vec<String>,
    /// Interpret blacklist rules as regular expressions.
    pub blacklist_regex: bool,
    /// Emit blocked danmaku as comment lines.
    pub save_blocked: bool,
    /// Prepend a UTF-8 BOM.
    pub write_utf8_bom: bool,
}

impl Default for DanmakuAssOptionsDto {
    fn default() -> Self {
        let defaults = DanmakuAssOptions::default();
        Self {
            width: defaults.width,
            height: defaults.height,
            font_name: defaults.font_name,
            font_size: defaults.font_size,
            opacity: defaults.opacity,
            scroll_time_secs: defaults.scroll_time_secs,
            fix_time_secs: defaults.fix_time_secs,
            scroll_speed: match defaults.scroll_speed {
                DanmakuScrollSpeedMode::BilibiliSmooth => "bilibili_smooth".to_string(),
                DanmakuScrollSpeedMode::ConstantDuration => "constant_duration".to_string(),
            },
            density: defaults.density,
            display_area: defaults.display_area,
            scroll_area: defaults.scroll_area,
            show_usernames: defaults.show_usernames,
            show_msgbox: defaults.show_msgbox,
            gift_min_price: defaults.gift_min_price,
            block_r2l: defaults.block_r2l,
            block_l2r: defaults.block_l2r,
            block_top: defaults.block_top,
            block_bottom: defaults.block_bottom,
            block_special: defaults.block_special,
            block_color: defaults.block_color,
            block_repeat: defaults.block_repeat,
            blacklist_rules: defaults.blacklist_rules,
            blacklist_regex: defaults.blacklist_regex,
            save_blocked: defaults.save_blocked,
            write_utf8_bom: defaults.write_utf8_bom,
        }
    }
}

impl DanmakuAssOptionsDto {
    /// Convert into validated ASS conversion options.
    pub fn into_options(self) -> Result<DanmakuAssOptions, String> {
        let scroll_speed = match self.scroll_speed.trim().to_ascii_lowercase().as_str() {
            "bilibili_smooth" => DanmakuScrollSpeedMode::BilibiliSmooth,
            "constant_duration" => DanmakuScrollSpeedMode::ConstantDuration,
            other => {
                return Err(format!("unknown scroll speed mode `{other}`"));
            }
        };
        Ok(DanmakuAssOptions {
            width: self.width,
            height: self.height,
            font_name: self.font_name,
            font_size: self.font_size,
            opacity: self.opacity,
            scroll_time_secs: self.scroll_time_secs,
            fix_time_secs: self.fix_time_secs,
            scroll_speed,
            density: self.density,
            display_area: self.display_area,
            scroll_area: self.scroll_area,
            show_usernames: self.show_usernames,
            show_msgbox: self.show_msgbox,
            gift_min_price: self.gift_min_price,
            block_r2l: self.block_r2l,
            block_l2r: self.block_l2r,
            block_top: self.block_top,
            block_bottom: self.block_bottom,
            block_special: self.block_special,
            block_color: self.block_color,
            block_repeat: self.block_repeat,
            blacklist_rules: self.blacklist_rules,
            blacklist_regex: self.blacklist_regex,
            save_blocked: self.save_blocked,
            write_utf8_bom: self.write_utf8_bom,
        })
    }
}

/// Request body for converting stored or provided danmaku to ASS.
#[derive(Debug, Clone, Default, Deserialize, ToSchema)]
#[serde(default, rename_all = "camelCase")]
pub struct DanmakuAssRequest {
    /// Restrict stored messages to one live session.
    pub live_session_id: Option<Uuid>,
    /// Timeline origin; defaults to the earliest stored message.
    pub origin: Option<DateTime<Utc>>,
    /// Optional Bilibili-compatible XML to convert instead of stored messages.
    pub xml: Option<String>,
    /// ASS output options.
    pub options: DanmakuAssOptionsDto,
}

/// Converted ASS subtitle document.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct DanmakuAssResponse {
    /// Output format identifier, always `ass`.
    pub format: String,
    /// ASS subtitle content.
    pub content: String,
}

/// Query parameters for danmaku statistics.
#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
#[serde(rename_all = "camelCase")]
pub struct DanmakuStatisticsQuery {
    /// Restrict statistics to one live session.
    pub live_session_id: Option<Uuid>,
    /// Number of top words returned.
    pub top_words: Option<usize>,
    /// Number of top gifts returned.
    pub top_gifts: Option<usize>,
    /// Maximum number of high-energy moments returned.
    pub max_highlights: Option<usize>,
    /// Rolling window used to estimate peak active viewers.
    pub active_window_secs: Option<u64>,
}

impl DanmakuStatisticsQuery {
    /// Build statistics options from query parameters and defaults.
    pub fn into_options(self) -> DanmakuStatisticsOptions {
        let defaults = DanmakuStatisticsOptions::default();
        DanmakuStatisticsOptions {
            top_words: self.top_words.unwrap_or(defaults.top_words),
            top_gifts: self.top_gifts.unwrap_or(defaults.top_gifts),
            max_highlights: self.max_highlights.unwrap_or(defaults.max_highlights),
            active_window_secs: self
                .active_window_secs
                .unwrap_or(defaults.active_window_secs),
        }
    }
}

/// Counts for one UTC minute of danmaku.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct DanmakuMinuteBucketResponse {
    /// Start of the UTC minute.
    pub minute_start: DateTime<Utc>,
    /// Total messages in the minute.
    pub total_count: u64,
    /// Chat messages in the minute.
    pub chat_count: u64,
    /// Gift notifications in the minute.
    pub gift_count: u64,
    /// SuperChat messages in the minute.
    pub super_chat_count: u64,
    /// Guard notifications in the minute.
    pub guard_count: u64,
    /// Enter notifications in the minute.
    pub enter_count: u64,
    /// Distinct senders in the minute.
    pub unique_senders: u64,
}

impl From<DanmakuMinuteBucket> for DanmakuMinuteBucketResponse {
    fn from(value: DanmakuMinuteBucket) -> Self {
        Self {
            minute_start: value.minute_start,
            total_count: value.total_count,
            chat_count: value.chat_count,
            gift_count: value.gift_count,
            super_chat_count: value.super_chat_count,
            guard_count: value.guard_count,
            enter_count: value.enter_count,
            unique_senders: value.unique_senders,
        }
    }
}

/// One token frequency entry.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct DanmakuWordCountResponse {
    /// Token text.
    pub word: String,
    /// Observed occurrences.
    pub count: u64,
}

impl From<DanmakuWordCount> for DanmakuWordCountResponse {
    fn from(value: DanmakuWordCount) -> Self {
        Self {
            word: value.word,
            count: value.count,
        }
    }
}

/// One gift or guard aggregation entry.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct DanmakuGiftSummaryResponse {
    /// Gift or guard display name.
    pub name: String,
    /// Total item count.
    pub count: u64,
    /// Total value in milli-yuan.
    pub total_value_milli_yuan: i64,
}

impl From<DanmakuGiftSummary> for DanmakuGiftSummaryResponse {
    fn from(value: DanmakuGiftSummary) -> Self {
        Self {
            name: value.name,
            count: value.count,
            total_value_milli_yuan: value.total_value_milli_yuan,
        }
    }
}

/// A high-activity minute.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct DanmakuHighlightResponse {
    /// Minute containing the activity peak.
    pub minute_start: DateTime<Utc>,
    /// Total messages in the minute.
    pub message_count: u64,
    /// Distinct senders in the minute.
    pub unique_senders: u64,
}

impl From<DanmakuHighlight> for DanmakuHighlightResponse {
    fn from(value: DanmakuHighlight) -> Self {
        Self {
            minute_start: value.minute_start,
            message_count: value.message_count,
            unique_senders: value.unique_senders,
        }
    }
}

/// Aggregated danmaku statistics for a room or live session.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct DanmakuStatisticsResponse {
    /// Total messages across every category.
    pub total_count: u64,
    /// Chat messages.
    pub chat_count: u64,
    /// Gift notifications.
    pub gift_count: u64,
    /// SuperChat messages.
    pub super_chat_count: u64,
    /// Guard purchase notifications.
    pub guard_count: u64,
    /// Viewer enter notifications.
    pub enter_count: u64,
    /// Exact number of distinct senders.
    pub unique_senders: u64,
    /// Peak distinct senders observed within the active window.
    pub active_viewer_estimate: u64,
    /// Total value of gifts and guards in milli-yuan.
    pub total_gift_value_milli_yuan: i64,
    /// Total SuperChat value in milli-yuan.
    pub total_super_chat_value_milli_yuan: i64,
    /// Per-minute buckets ordered chronologically.
    pub timeline: Vec<DanmakuMinuteBucketResponse>,
    /// Most frequent tokens across chat and SuperChat content.
    pub top_words: Vec<DanmakuWordCountResponse>,
    /// Gifts and guards aggregated by name.
    pub top_gifts: Vec<DanmakuGiftSummaryResponse>,
    /// Highest-volume minutes ordered chronologically.
    pub high_energy_moments: Vec<DanmakuHighlightResponse>,
    /// Earliest message timestamp.
    pub start_time: Option<DateTime<Utc>>,
    /// Latest message timestamp.
    pub end_time: Option<DateTime<Utc>>,
    /// Time between start and end in seconds.
    pub duration_secs: u64,
}

impl From<DanmakuStatistics> for DanmakuStatisticsResponse {
    fn from(value: DanmakuStatistics) -> Self {
        Self {
            total_count: value.total_count,
            chat_count: value.chat_count,
            gift_count: value.gift_count,
            super_chat_count: value.super_chat_count,
            guard_count: value.guard_count,
            enter_count: value.enter_count,
            unique_senders: value.unique_senders,
            active_viewer_estimate: value.active_viewer_estimate,
            total_gift_value_milli_yuan: value.total_gift_value_milli_yuan,
            total_super_chat_value_milli_yuan: value.total_super_chat_value_milli_yuan,
            timeline: value
                .timeline
                .into_iter()
                .map(DanmakuMinuteBucketResponse::from)
                .collect(),
            top_words: value
                .top_words
                .into_iter()
                .map(DanmakuWordCountResponse::from)
                .collect(),
            top_gifts: value
                .top_gifts
                .into_iter()
                .map(DanmakuGiftSummaryResponse::from)
                .collect(),
            high_energy_moments: value
                .high_energy_moments
                .into_iter()
                .map(DanmakuHighlightResponse::from)
                .collect(),
            start_time: value.start_time,
            end_time: value.end_time,
            duration_secs: value.duration_secs,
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
