//! Transport request and response types.

use chrono::{DateTime, Utc};
use insight_application::query::{CurrentMonitoringStatus, MonitoringPage};
use insight_application::targets::RoomPage;
use insight_domain::danmaku::DanmakuMessage;
use insight_domain::error::DomainError;
use insight_domain::platform::Platform;
use insight_domain::room::{MonitorRoom, MonitorRoomUpdate, NewMonitorRoom};
use insight_domain::session::LiveSession;
use insight_domain::snapshot::RoomSnapshot;
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::auth::SessionIdentity;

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
