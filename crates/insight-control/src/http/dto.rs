//! Transport request and response types.

use chrono::{DateTime, Utc};
use insight_application::targets::RoomPage;
use insight_domain::error::DomainError;
use insight_domain::platform::Platform;
use insight_domain::room::{MonitorRoom, MonitorRoomUpdate, NewMonitorRoom};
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
