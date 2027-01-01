//! Transport-level error mapping and request correlation.

use std::error::Error as StdError;

use axum::Json;
use axum::http::{HeaderValue, Method, StatusCode, header::CONTENT_TYPE};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use insight_application::alerts::HostLiveError;
use insight_application::analytics::{AnalyticsError, VideoAnalysisError};
use insight_application::configuration::ConfigurationServiceError;
use insight_application::danmaku::{DanmakuAssError, DanmakuExportError, DanmakuStatisticsError};
use insight_application::endpoint::EndpointServiceError;
use insight_application::engine::{DirectDownloadError, EngineConfigServiceError};
use insight_application::live_stream::LiveStreamError;
use insight_application::notification::NotificationError;
use insight_application::operations::EventOperationsError;
use insight_application::query::{MonitoringQueryError, RecordingQueryError};
use insight_application::storage_settings::StorageSettingsError;
use insight_application::targets::RoomServiceError;
use insight_application::workflow::WorkflowError;
use insight_domain::ports::RepositoryError;
use uuid::Uuid;

use crate::auth::AuthFlowError;
use crate::http::dto::ProblemDetails;

/// A transport error that is converted into an RFC 9457 response at the boundary.
#[derive(Debug)]
pub struct ApiError {
    status: StatusCode,
    code: &'static str,
    title: &'static str,
    detail: Option<String>,
    source: Option<Box<dyn StdError + Send + Sync>>,
}

impl ApiError {
    fn client(
        status: StatusCode,
        code: &'static str,
        title: &'static str,
        detail: Option<String>,
    ) -> Self {
        Self {
            status,
            code,
            title,
            detail,
            source: None,
        }
    }

    fn server(source: Box<dyn StdError + Send + Sync>) -> Self {
        Self {
            status: StatusCode::INTERNAL_SERVER_ERROR,
            code: "INTERNAL_ERROR",
            title: "Internal server error",
            detail: None,
            source: Some(source),
        }
    }

    pub(crate) fn bad_request(code: &'static str, detail: impl Into<String>) -> Self {
        Self::client(
            StatusCode::BAD_REQUEST,
            code,
            "Invalid request",
            Some(detail.into()),
        )
    }

    pub(crate) fn unauthenticated() -> Self {
        Self::client(
            StatusCode::UNAUTHORIZED,
            "AUTHENTICATION_REQUIRED",
            "Authentication required",
            Some("Sign in through BrainID OIDC to continue.".to_string()),
        )
    }

    pub(crate) fn admin_required() -> Self {
        Self::client(
            StatusCode::FORBIDDEN,
            "ADMIN_REQUIRED",
            "Administrator access required",
            Some("This operation requires the admin role.".to_string()),
        )
    }

    pub(crate) fn route_not_found() -> Self {
        Self::client(
            StatusCode::NOT_FOUND,
            "ROUTE_NOT_FOUND",
            "Route not found",
            Some("No API route matches this request.".to_string()),
        )
    }

    pub(crate) fn analytics_disabled() -> Self {
        Self::client(
            StatusCode::SERVICE_UNAVAILABLE,
            "ANALYTICS_DISABLED",
            "Video analytics is disabled",
            Some(
                "Configure the analytics models and enable analytics before using this endpoint."
                    .to_string(),
            ),
        )
    }

    pub(crate) fn host_live_disabled() -> Self {
        Self::client(
            StatusCode::SERVICE_UNAVAILABLE,
            "HOST_LIVE_DISABLED",
            "Real-time host-live detection is disabled",
            Some("Enable realtime to inspect built-in YuNet face-box presence.".to_string()),
        )
    }

    pub(crate) fn event_operations_unavailable() -> Self {
        Self::client(
            StatusCode::SERVICE_UNAVAILABLE,
            "EVENT_OPERATIONS_UNAVAILABLE",
            "Event operations are unavailable",
            Some("Event-delivery operations are not wired in this process.".to_string()),
        )
    }

    pub(crate) fn notification_event_not_found() -> Self {
        Self::client(
            StatusCode::NOT_FOUND,
            "NOTIFICATION_EVENT_NOT_FOUND",
            "Notification event not found",
            Some("The requested notification event does not exist.".to_string()),
        )
    }

    pub(crate) fn workflow_not_found() -> Self {
        Self::client(
            StatusCode::NOT_FOUND,
            "WORKFLOW_NOT_FOUND",
            "Workflow not found",
            Some("The requested workflow does not exist.".to_string()),
        )
    }

    pub(crate) fn workflow_task_not_active() -> Self {
        Self::client(
            StatusCode::CONFLICT,
            "WORKFLOW_TASK_NOT_ACTIVE",
            "Workflow task is not active",
            Some("The workflow task is not queued or running.".to_string()),
        )
    }

    pub(crate) fn operation_preset_not_found() -> Self {
        Self::client(
            StatusCode::NOT_FOUND,
            "OPERATION_PRESET_NOT_FOUND",
            "Operation preset not found",
            Some("The requested operation preset does not exist.".to_string()),
        )
    }

    pub(crate) fn recipe_not_found() -> Self {
        Self::client(
            StatusCode::NOT_FOUND,
            "RECIPE_NOT_FOUND",
            "Recipe not found",
            Some("The requested workflow recipe does not exist.".to_string()),
        )
    }

    pub(crate) fn unsupported_media_type(detail: impl Into<String>) -> Self {
        Self::client(
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            "UNSUPPORTED_MEDIA_TYPE",
            "Unsupported media type",
            Some(detail.into()),
        )
    }

    pub(crate) fn internal(source: impl StdError + Send + Sync + 'static) -> Self {
        Self::server(Box::new(source))
    }

    fn is_expected_disabled(&self) -> bool {
        matches!(
            self.code,
            "ANALYTICS_DISABLED"
                | "HOST_LIVE_DISABLED"
                | "SETTINGS_ENCRYPTION_KEY_NOT_CONFIGURED"
                | "ENDPOINT_ENROLLMENT_DISABLED"
        )
    }
}

impl From<EndpointServiceError> for ApiError {
    fn from(error: EndpointServiceError) -> Self {
        match error {
            EndpointServiceError::EnrollmentDisabled => Self::client(
                StatusCode::SERVICE_UNAVAILABLE,
                "ENDPOINT_ENROLLMENT_DISABLED",
                "Endpoint enrollment is disabled",
                Some(
                    "Configure endpoint.enrollment_token to enable agent registration.".to_string(),
                ),
            ),
            EndpointServiceError::InvalidEnrollmentToken => Self::client(
                StatusCode::UNAUTHORIZED,
                "INVALID_ENROLLMENT_TOKEN",
                "Invalid enrollment token",
                Some("The enrollment token does not match the server configuration.".to_string()),
            ),
            EndpointServiceError::InvalidDeviceToken => Self::client(
                StatusCode::UNAUTHORIZED,
                "INVALID_DEVICE_TOKEN",
                "Invalid device token",
                Some("The device bearer token is missing or invalid.".to_string()),
            ),
            EndpointServiceError::InvalidRegistration(detail) => Self::client(
                StatusCode::BAD_REQUEST,
                "INVALID_AGENT_REGISTRATION",
                "Invalid agent registration",
                Some(detail),
            ),
            EndpointServiceError::InvalidHeartbeat(detail) => Self::client(
                StatusCode::BAD_REQUEST,
                "INVALID_HEARTBEAT",
                "Invalid heartbeat",
                Some(detail),
            ),
            EndpointServiceError::InvalidBinding(detail) => Self::client(
                StatusCode::BAD_REQUEST,
                "INVALID_BINDING",
                "Invalid binding",
                Some(detail),
            ),
            EndpointServiceError::EmployeeAlreadyBound => Self::client(
                StatusCode::CONFLICT,
                "EMPLOYEE_ALREADY_BOUND",
                "Employee already bound",
                Some("The employee is already bound to another device.".to_string()),
            ),
            EndpointServiceError::RoomAlreadyBound => Self::client(
                StatusCode::CONFLICT,
                "ROOM_ALREADY_BOUND",
                "Room already bound",
                Some("The room is already bound to another device.".to_string()),
            ),
            EndpointServiceError::DeviceNumberAlreadyExists => Self::client(
                StatusCode::CONFLICT,
                "DEVICE_NUMBER_ALREADY_EXISTS",
                "Device number already exists",
                Some("A device with this device number already exists.".to_string()),
            ),
            EndpointServiceError::EmployeeNotFound => Self::client(
                StatusCode::NOT_FOUND,
                "EMPLOYEE_NOT_FOUND",
                "Employee not found",
                Some("The requested employee does not exist.".to_string()),
            ),
            EndpointServiceError::RoomNotFound => Self::client(
                StatusCode::NOT_FOUND,
                "ROOM_NOT_FOUND",
                "Room not found",
                Some("The requested room does not exist.".to_string()),
            ),
            EndpointServiceError::EndpointDeviceNotFound => Self::client(
                StatusCode::NOT_FOUND,
                "ENDPOINT_DEVICE_NOT_FOUND",
                "Endpoint device not found",
                Some("The requested endpoint device does not exist.".to_string()),
            ),
            EndpointServiceError::ScreenshotNotFound => Self::client(
                StatusCode::NOT_FOUND,
                "SCREENSHOT_NOT_FOUND",
                "Screenshot not found",
                Some("The requested screenshot does not exist for this device.".to_string()),
            ),
            EndpointServiceError::CommandNotFound => Self::client(
                StatusCode::NOT_FOUND,
                "COMMAND_NOT_FOUND",
                "Command not found",
                Some("The requested command does not belong to this device.".to_string()),
            ),
            EndpointServiceError::CommandAlreadyCompleted => Self::client(
                StatusCode::CONFLICT,
                "COMMAND_ALREADY_COMPLETED",
                "Command already completed",
                Some("The command already has a terminal result.".to_string()),
            ),
            EndpointServiceError::DirectoryNotConfigured => Self::client(
                StatusCode::SERVICE_UNAVAILABLE,
                "BRAINID_DIRECTORY_NOT_CONFIGURED",
                "BrainID directory is not configured",
                Some(
                    "Configure brainid.* credentials and an Open API origin to list employees."
                        .to_string(),
                ),
            ),
            EndpointServiceError::DirectoryUnavailable(detail) => Self::client(
                StatusCode::BAD_GATEWAY,
                "BRAINID_DIRECTORY_UNAVAILABLE",
                "BrainID directory is unavailable",
                Some(detail),
            ),
            EndpointServiceError::InvalidDevice(detail) => Self::client(
                StatusCode::BAD_REQUEST,
                "INVALID_ENDPOINT_DEVICE",
                "Invalid endpoint device input",
                Some(detail),
            ),
            EndpointServiceError::InvalidPolicy(detail) => Self::client(
                StatusCode::BAD_REQUEST,
                "INVALID_ENDPOINT_POLICY",
                "Invalid endpoint policy",
                Some(detail),
            ),
            EndpointServiceError::InvalidCommand(detail) => Self::client(
                StatusCode::BAD_REQUEST,
                "INVALID_COMMAND",
                "Invalid command",
                Some(detail),
            ),
            EndpointServiceError::InvalidAgentEvents(detail) => Self::client(
                StatusCode::BAD_REQUEST,
                "INVALID_AGENT_EVENTS",
                "Invalid agent events",
                Some(detail),
            ),
            EndpointServiceError::InvalidAgentScreenshot(detail) => Self::client(
                StatusCode::BAD_REQUEST,
                "INVALID_AGENT_SCREENSHOT",
                "Invalid agent screenshot",
                Some(detail),
            ),
            EndpointServiceError::ScreenshotTooLarge => Self::client(
                StatusCode::PAYLOAD_TOO_LARGE,
                "SCREENSHOT_TOO_LARGE",
                "Screenshot is too large",
                Some("The decoded screenshot exceeds endpoint.max_screenshot_bytes.".to_string()),
            ),
            EndpointServiceError::InvalidQuery(detail) => Self::client(
                StatusCode::BAD_REQUEST,
                "INVALID_QUERY_PARAMETERS",
                "Invalid query parameters",
                Some(detail),
            ),
            EndpointServiceError::Repository(error) => Self::internal(error),
        }
    }
}

impl From<ConfigurationServiceError> for ApiError {
    fn from(error: ConfigurationServiceError) -> Self {
        match error {
            ConfigurationServiceError::Validation(error) => Self::client(
                StatusCode::BAD_REQUEST,
                "INVALID_CONFIGURATION",
                "Invalid configuration",
                Some(error.to_string()),
            ),
            ConfigurationServiceError::Repository(error) => from_admin_repository(error),
            ConfigurationServiceError::TemplateNotFound => Self::client(
                StatusCode::NOT_FOUND,
                "CONFIG_TEMPLATE_NOT_FOUND",
                "Configuration template not found",
                Some("The requested configuration template does not exist.".to_string()),
            ),
            ConfigurationServiceError::PlatformConfigNotFound => Self::client(
                StatusCode::NOT_FOUND,
                "PLATFORM_CONFIG_NOT_FOUND",
                "Platform configuration not found",
                Some("No configuration override exists for this platform.".to_string()),
            ),
            ConfigurationServiceError::RoomConfigNotFound => Self::client(
                StatusCode::NOT_FOUND,
                "ROOM_CONFIG_NOT_FOUND",
                "Room configuration not found",
                Some("No configuration override exists for this room.".to_string()),
            ),
            ConfigurationServiceError::ScheduleNotFound => Self::client(
                StatusCode::NOT_FOUND,
                "RECORDING_SCHEDULE_NOT_FOUND",
                "Recording schedule not found",
                Some("The requested recording schedule does not exist.".to_string()),
            ),
            ConfigurationServiceError::ProxyNotFound => Self::client(
                StatusCode::NOT_FOUND,
                "SAVED_PROXY_NOT_FOUND",
                "Saved proxy not found",
                Some("The requested saved proxy does not exist.".to_string()),
            ),
            ConfigurationServiceError::AccountNotFound => Self::client(
                StatusCode::NOT_FOUND,
                "PLATFORM_ACCOUNT_NOT_FOUND",
                "Platform account not found",
                Some("The requested platform account does not exist.".to_string()),
            ),
            ConfigurationServiceError::TemplatePlatformMismatch { .. } => Self::client(
                StatusCode::BAD_REQUEST,
                "CONFIG_TEMPLATE_PLATFORM_MISMATCH",
                "Template platform mismatch",
                Some(error.to_string()),
            ),
        }
    }
}

impl From<NotificationError> for ApiError {
    fn from(error: NotificationError) -> Self {
        match error {
            NotificationError::Repository(error) => from_admin_repository(error),
            NotificationError::ChannelNotFound => Self::client(
                StatusCode::NOT_FOUND,
                "NOTIFICATION_CHANNEL_NOT_FOUND",
                "Notification channel not found",
                Some("The requested notification channel does not exist.".to_string()),
            ),
            NotificationError::ChannelDisabled => Self::client(
                StatusCode::CONFLICT,
                "NOTIFICATION_CHANNEL_DISABLED",
                "Notification channel is disabled",
                Some("Enable the notification channel before testing delivery.".to_string()),
            ),
            NotificationError::InvalidChannel(detail) => Self::client(
                StatusCode::BAD_REQUEST,
                "INVALID_NOTIFICATION_CHANNEL",
                "Invalid notification channel",
                Some(detail),
            ),
            NotificationError::DeliveryFailed(detail) => Self::client(
                StatusCode::BAD_GATEWAY,
                "NOTIFICATION_DELIVERY_FAILED",
                "Notification delivery failed",
                Some(detail),
            ),
        }
    }
}

impl From<WorkflowError> for ApiError {
    fn from(error: WorkflowError) -> Self {
        match error {
            WorkflowError::Validation(validation) => Self::client(
                StatusCode::BAD_REQUEST,
                validation.code(),
                "Invalid workflow",
                Some(validation.to_string()),
            ),
            WorkflowError::RecipeValidation(validation) => Self::client(
                StatusCode::BAD_REQUEST,
                validation.code(),
                "Invalid workflow recipe",
                Some(validation.to_string()),
            ),
            WorkflowError::Repository(error) => from_admin_repository(error),
            WorkflowError::TaskNotFound(_) => Self::client(
                StatusCode::NOT_FOUND,
                "WORKFLOW_TASK_NOT_FOUND",
                "Workflow task not found",
                Some("The requested workflow task does not exist.".to_string()),
            ),
            WorkflowError::TaskAlreadyRunning(_) => Self::client(
                StatusCode::CONFLICT,
                "WORKFLOW_TASK_RUNNING",
                "Workflow task is already running",
                Some("The workflow task is already executing.".to_string()),
            ),
            WorkflowError::TaskAlreadySucceeded(_) => Self::client(
                StatusCode::CONFLICT,
                "WORKFLOW_TASK_SUCCEEDED",
                "Workflow task already succeeded",
                Some("A succeeded workflow task cannot be executed again.".to_string()),
            ),
            error @ WorkflowError::Execution(_) => Self::server(Box::new(error)),
        }
    }
}

impl From<DanmakuExportError> for ApiError {
    fn from(error: DanmakuExportError) -> Self {
        match error {
            DanmakuExportError::Repository(error) => from_admin_repository(error),
            DanmakuExportError::Xml(error) => Self::client(
                StatusCode::BAD_REQUEST,
                "INVALID_DANMAKU_XML",
                "Invalid danmaku XML",
                Some(error.to_string()),
            ),
            error @ (DanmakuExportError::ReadXmlFile { .. }
            | DanmakuExportError::WriteXmlFile { .. }) => Self::server(Box::new(error)),
        }
    }
}

impl From<DanmakuStatisticsError> for ApiError {
    fn from(error: DanmakuStatisticsError) -> Self {
        match error {
            DanmakuStatisticsError::Repository(error) => from_admin_repository(error),
        }
    }
}

impl From<DanmakuAssError> for ApiError {
    fn from(error: DanmakuAssError) -> Self {
        match error {
            DanmakuAssError::InvalidConfig(detail) => Self::client(
                StatusCode::BAD_REQUEST,
                "INVALID_DANMAKU_ASS_CONFIG",
                "Invalid danmaku ASS configuration",
                Some(detail),
            ),
            DanmakuAssError::Conversion(error) => Self::client(
                StatusCode::BAD_REQUEST,
                "DANMAKU_ASS_CONVERSION_FAILED",
                "Danmaku ASS conversion failed",
                Some(error.to_string()),
            ),
        }
    }
}

impl From<RoomServiceError> for ApiError {
    fn from(error: RoomServiceError) -> Self {
        match error {
            RoomServiceError::Invalid(domain) => {
                let code = domain.code();
                let detail = domain.to_string();
                Self::client(
                    StatusCode::BAD_REQUEST,
                    code,
                    "Invalid room input",
                    Some(detail),
                )
            }
            RoomServiceError::NotFound => Self::client(
                StatusCode::NOT_FOUND,
                "ROOM_NOT_FOUND",
                "Room not found",
                Some("The requested room does not exist.".to_string()),
            ),
            RoomServiceError::AlreadyExists => Self::client(
                StatusCode::CONFLICT,
                "ROOM_ALREADY_EXISTS",
                "Room already exists",
                Some("A room with this platform and room identifier already exists.".to_string()),
            ),
            RoomServiceError::Repository(error) => from_repository(error),
        }
    }
}

impl From<StorageSettingsError> for ApiError {
    fn from(error: StorageSettingsError) -> Self {
        match error {
            StorageSettingsError::Invalid(message) => Self::client(
                StatusCode::BAD_REQUEST,
                "INVALID_STORAGE_SETTINGS",
                "Invalid object storage settings",
                Some(message),
            ),
            StorageSettingsError::CredentialKeyMissing => Self::client(
                StatusCode::SERVICE_UNAVAILABLE,
                "SETTINGS_ENCRYPTION_KEY_NOT_CONFIGURED",
                "Object-storage settings are read-only",
                Some(
                    "Set credentials.master_key before saving administrator-managed storage credentials."
                        .to_string(),
                ),
            ),
            StorageSettingsError::Connection(error) => {
                let mut api = Self::client(
                    StatusCode::BAD_GATEWAY,
                    "OBJECT_STORAGE_CONNECTION_FAILED",
                    "Object storage connection test failed",
                    Some(
                        "The candidate storage settings could not complete a write, read, and delete probe."
                            .to_string(),
                    ),
                );
                api.source = Some(Box::new(error));
                api
            }
            StorageSettingsError::Repository(error) => from_repository(error),
        }
    }
}

fn from_admin_repository(error: RepositoryError) -> ApiError {
    match &error {
        RepositoryError::AlreadyExists => ApiError::client(
            StatusCode::CONFLICT,
            "RESOURCE_ALREADY_EXISTS",
            "Resource already exists",
            Some("A record with the same unique key already exists.".to_string()),
        ),
        RepositoryError::InvalidData(_) | RepositoryError::Unavailable(_) => {
            ApiError::internal(error)
        }
        RepositoryError::LiveSessionAlreadyOpen => ApiError::client(
            StatusCode::CONFLICT,
            "LIVE_SESSION_ALREADY_OPEN",
            "Live session already open",
            Some("A live session is already open for this room.".to_string()),
        ),
    }
}

fn from_repository(error: RepositoryError) -> ApiError {
    match &error {
        RepositoryError::AlreadyExists => ApiError::client(
            StatusCode::CONFLICT,
            "ROOM_ALREADY_EXISTS",
            "Room already exists",
            Some("A room with this platform and room identifier already exists.".to_string()),
        ),
        RepositoryError::InvalidData(_) | RepositoryError::Unavailable(_) => {
            ApiError::internal(error)
        }
        RepositoryError::LiveSessionAlreadyOpen => ApiError::client(
            StatusCode::CONFLICT,
            "LIVE_SESSION_ALREADY_OPEN",
            "Live session already open",
            Some("A live session is already open for this room.".to_string()),
        ),
    }
}

impl From<AuthFlowError> for ApiError {
    fn from(error: AuthFlowError) -> Self {
        match error {
            AuthFlowError::MissingState
            | AuthFlowError::StateMismatch
            | AuthFlowError::AudienceMismatch
            | AuthFlowError::MissingCode
            | AuthFlowError::ProviderError => Self::client(
                StatusCode::BAD_REQUEST,
                "INVALID_AUTH_CALLBACK",
                "Invalid sign-in callback",
                Some("The sign-in callback is invalid or has expired.".to_string()),
            ),
            error @ (AuthFlowError::TokenExchange(_)
            | AuthFlowError::MissingIdToken
            | AuthFlowError::InvalidIdToken(_)
            | AuthFlowError::AccessTokenMismatch) => {
                let mut api = Self::client(
                    StatusCode::UNAUTHORIZED,
                    "AUTHENTICATION_FAILED",
                    "Sign-in failed",
                    Some("Sign-in could not be completed.".to_string()),
                );
                api.source = Some(Box::new(error));
                api
            }
            AuthFlowError::InvalidLogoutNotification(_) => Self::client(
                StatusCode::BAD_REQUEST,
                "INVALID_LOGOUT_NOTIFICATION",
                "Invalid logout notification",
                Some("The BrainID logout notification is invalid or expired.".to_string()),
            ),
            AuthFlowError::Session(_)
            | AuthFlowError::MissingLogoutToken
            | AuthFlowError::TokenIntrospection(_)
            | AuthFlowError::TokenRefresh(_)
            | AuthFlowError::LogoutNotificationKeys(_) => Self::internal(error),
        }
    }
}

impl From<MonitoringQueryError> for ApiError {
    fn from(error: MonitoringQueryError) -> Self {
        match error {
            MonitoringQueryError::Invalid(domain) => Self::client(
                StatusCode::BAD_REQUEST,
                domain.code(),
                "Invalid monitoring query",
                Some(domain.to_string()),
            ),
            MonitoringQueryError::RoomNotFound => Self::client(
                StatusCode::NOT_FOUND,
                "ROOM_NOT_FOUND",
                "Room not found",
                Some("The requested room does not exist.".to_string()),
            ),
            MonitoringQueryError::InvalidRange(message) => Self::client(
                StatusCode::BAD_REQUEST,
                "INVALID_VIEWER_HEAT_RANGE",
                "Invalid viewer heat time range",
                Some(message),
            ),
            MonitoringQueryError::Repository(error) => from_repository(error),
        }
    }
}

impl From<RecordingQueryError> for ApiError {
    fn from(error: RecordingQueryError) -> Self {
        match error {
            RecordingQueryError::Invalid(domain) => Self::client(
                StatusCode::BAD_REQUEST,
                domain.code(),
                "Invalid recording query",
                Some(domain.to_string()),
            ),
            RecordingQueryError::RoomNotFound => Self::client(
                StatusCode::NOT_FOUND,
                "ROOM_NOT_FOUND",
                "Room not found",
                Some("The requested room does not exist.".to_string()),
            ),
            RecordingQueryError::RunNotFound => Self::client(
                StatusCode::NOT_FOUND,
                "RECORDING_RUN_NOT_FOUND",
                "Recording run not found",
                Some("The requested recording run does not exist for this room.".to_string()),
            ),
            RecordingQueryError::SegmentNotFound => Self::client(
                StatusCode::NOT_FOUND,
                "RECORDING_SEGMENT_NOT_FOUND",
                "Recording segment not found",
                Some("The requested recording segment does not exist for this room.".to_string()),
            ),
            RecordingQueryError::SegmentContentNotFound => Self::client(
                StatusCode::NOT_FOUND,
                "RECORDING_SEGMENT_CONTENT_NOT_FOUND",
                "Recording segment content not found",
                Some("The stored content for this segment is missing.".to_string()),
            ),
            RecordingQueryError::SegmentNotReady => Self::client(
                StatusCode::CONFLICT,
                "RECORDING_SEGMENT_NOT_READY",
                "Recording segment is not ready",
                Some("The segment has not been uploaded successfully yet.".to_string()),
            ),
            RecordingQueryError::SegmentExpired => Self::client(
                StatusCode::GONE,
                "RECORDING_SEGMENT_EXPIRED",
                "Recording segment expired",
                Some("The segment exceeded its retention window and has been deleted.".to_string()),
            ),
            RecordingQueryError::SegmentNotRetryable => Self::client(
                StatusCode::CONFLICT,
                "RECORDING_SEGMENT_NOT_RETRYABLE",
                "Recording segment is not retryable",
                Some("Only failed recording segments can be retried manually.".to_string()),
            ),
            RecordingQueryError::Repository(error) => from_repository(error),
            RecordingQueryError::Storage(error) => Self::internal(error),
            RecordingQueryError::Recording(error) => Self::internal(error),
        }
    }
}

impl From<LiveStreamError> for ApiError {
    fn from(error: LiveStreamError) -> Self {
        match error {
            LiveStreamError::Room(error) => Self::from(error),
            LiveStreamError::Unavailable => Self::client(
                StatusCode::CONFLICT,
                "LIVE_STREAM_UNAVAILABLE",
                "Live stream unavailable",
                Some("The room is not live or no playable stream is available.".to_string()),
            ),
            LiveStreamError::Provider(error) => {
                let mut api = Self::client(
                    StatusCode::BAD_GATEWAY,
                    "LIVE_STREAM_UNAVAILABLE",
                    "Live stream unavailable",
                    None,
                );
                api.source = Some(Box::new(error));
                api
            }
        }
    }
}

impl From<VideoAnalysisError> for ApiError {
    fn from(error: VideoAnalysisError) -> Self {
        match error {
            VideoAnalysisError::Invalid(domain) => Self::client(
                StatusCode::BAD_REQUEST,
                domain.code(),
                "Invalid analytics request",
                Some(domain.to_string()),
            ),
            VideoAnalysisError::RoomNotFound => Self::client(
                StatusCode::NOT_FOUND,
                "ROOM_NOT_FOUND",
                "Room not found",
                Some("The requested room does not exist.".to_string()),
            ),
            VideoAnalysisError::SegmentNotFound => Self::client(
                StatusCode::NOT_FOUND,
                "RECORDING_SEGMENT_NOT_FOUND",
                "Recording segment not found",
                Some("The requested recording segment does not exist for this room.".to_string()),
            ),
            VideoAnalysisError::SegmentNotReady => Self::client(
                StatusCode::CONFLICT,
                "RECORDING_SEGMENT_NOT_READY",
                "Recording segment is not ready",
                Some(
                    "Only finalized segments with readable stored content can be analyzed."
                        .to_string(),
                ),
            ),
            VideoAnalysisError::AnalysisNotFound => Self::client(
                StatusCode::NOT_FOUND,
                "ANALYSIS_RUN_NOT_FOUND",
                "Analysis run not found",
                Some("The requested analysis run does not exist for this room.".to_string()),
            ),
            VideoAnalysisError::InvalidRange(message) => Self::client(
                StatusCode::BAD_REQUEST,
                "INVALID_ANALYSIS_RANGE",
                "Invalid analysis time range",
                Some(message),
            ),
            VideoAnalysisError::HostFaceModelMismatch => Self::client(
                StatusCode::CONFLICT,
                "HOST_FACE_MODEL_MISMATCH",
                "Host face profile uses a different embedding model",
                Some("Re-enroll the room host face with the current embedding model.".to_string()),
            ),
            VideoAnalysisError::NoFaceDetected => Self::client(
                StatusCode::UNPROCESSABLE_ENTITY,
                "NO_FACE_DETECTED",
                "No face was detected",
                Some("Upload a clear JPEG or PNG image containing one face.".to_string()),
            ),
            VideoAnalysisError::Analytics(AnalyticsError::Enrollment(message)) => Self::client(
                StatusCode::BAD_REQUEST,
                "INVALID_HOST_FACE_IMAGE",
                "Invalid host reference image",
                Some(message),
            ),
            VideoAnalysisError::Repository(error) => from_repository(error),
            VideoAnalysisError::Storage(error) => Self::internal(error),
            VideoAnalysisError::Analytics(error) => Self::internal(error),
        }
    }
}

/// Per-request context used for correlation and boundary logging.
#[derive(Clone, Debug)]
pub struct RequestContext {
    trace_id: String,
    method: Method,
    path: String,
}

impl RequestContext {
    /// Create a new context with a fresh trace identifier.
    pub fn new(method: Method, path: String) -> Self {
        Self {
            trace_id: Uuid::now_v7().to_string(),
            method,
            path,
        }
    }

    /// Turn a handler result into a response, logging and mapping an error once.
    pub fn finish<T: IntoResponse>(&self, result: Result<T, ApiError>) -> Response {
        match result {
            Ok(value) => value.into_response(),
            Err(error) => self.reject(error),
        }
    }

    /// Convert an API error into an RFC 9457 response.
    pub fn reject(&self, error: ApiError) -> Response {
        if error.status.is_server_error() && !error.is_expected_disabled() {
            tracing::error!(
                trace_id = %self.trace_id,
                method = %self.method.as_str(),
                path = %self.path,
                code = error.code,
                error = ?error.source,
                "request failed"
            );
        } else {
            tracing::info!(
                trace_id = %self.trace_id,
                method = %self.method.as_str(),
                path = %self.path,
                code = error.code,
                "request rejected"
            );
        }

        let problem = ProblemDetails {
            type_uri: "about:blank".to_string(),
            title: error.title.to_string(),
            status: error.status.as_u16(),
            detail: error.detail,
            code: error.code.to_string(),
            trace_id: self.trace_id.clone(),
        };
        let mut response = (error.status, Json(problem)).into_response();
        response.headers_mut().insert(
            CONTENT_TYPE,
            HeaderValue::from_static("application/problem+json"),
        );
        response
    }
}

/// Attach a request context and return its trace id on every response.
pub async fn attach_request_context(mut request: axum::extract::Request, next: Next) -> Response {
    let context = RequestContext::new(request.method().clone(), request.uri().path().to_owned());
    request.extensions_mut().insert(context.clone());
    let mut response = next.run(request).await;
    if let Ok(value) = HeaderValue::from_str(&context.trace_id) {
        response.headers_mut().insert("x-request-id", value);
    }
    response
}

pub(crate) fn context_from_request(request: &axum::extract::Request) -> RequestContext {
    request
        .extensions()
        .get::<RequestContext>()
        .cloned()
        .unwrap_or_else(|| {
            RequestContext::new(request.method().clone(), request.uri().path().to_owned())
        })
}

pub(crate) fn context_from_parts(parts: &axum::http::request::Parts) -> RequestContext {
    parts
        .extensions
        .get::<RequestContext>()
        .cloned()
        .unwrap_or_else(|| RequestContext::new(parts.method.clone(), parts.uri.path().to_owned()))
}

impl From<EventOperationsError> for ApiError {
    fn from(error: EventOperationsError) -> Self {
        match error {
            EventOperationsError::Repository(error) => from_repository(error),
            EventOperationsError::BrokerUnavailable => Self::client(
                StatusCode::SERVICE_UNAVAILABLE,
                "EVENT_BROKER_UNAVAILABLE",
                "Event broker is unavailable",
                Some(
                    "Configure messaging and start RabbitMQ to inspect or replay dead letters."
                        .to_string(),
                ),
            ),
            EventOperationsError::Broker(message) => {
                let mut api = Self::client(
                    StatusCode::SERVICE_UNAVAILABLE,
                    "EVENT_BROKER_UNAVAILABLE",
                    "Event broker is unavailable",
                    Some("The message broker could not complete the operation.".to_string()),
                );
                api.source = Some(Box::new(EventOperationsError::Broker(message)));
                api
            }
        }
    }
}

impl From<HostLiveError> for ApiError {
    fn from(error: HostLiveError) -> Self {
        match error {
            HostLiveError::Room(error) => Self::from(error),
            HostLiveError::Repository(error) => from_repository(error),
        }
    }
}

impl From<EngineConfigServiceError> for ApiError {
    fn from(error: EngineConfigServiceError) -> Self {
        match error {
            EngineConfigServiceError::Repository(error) => from_admin_repository(error),
            EngineConfigServiceError::Invalid(error) => Self::client(
                StatusCode::BAD_REQUEST,
                "INVALID_ENGINE_CONFIG",
                "Invalid engine configuration",
                Some(error.to_string()),
            ),
            EngineConfigServiceError::NotFound => Self::client(
                StatusCode::NOT_FOUND,
                "ENGINE_CONFIG_NOT_FOUND",
                "Engine configuration not found",
                Some("The requested engine configuration profile does not exist.".to_string()),
            ),
            EngineConfigServiceError::EmptyName => Self::client(
                StatusCode::BAD_REQUEST,
                "INVALID_ENGINE_CONFIG",
                "Invalid engine configuration",
                Some("Profile name must not be empty.".to_string()),
            ),
        }
    }
}

impl From<DirectDownloadError> for ApiError {
    fn from(error: DirectDownloadError) -> Self {
        match error {
            DirectDownloadError::Validation(error) => Self::client(
                StatusCode::BAD_REQUEST,
                "INVALID_DOWNLOAD_REQUEST",
                "Invalid direct download request",
                Some(error.to_string()),
            ),
            DirectDownloadError::Template(error) => Self::client(
                StatusCode::BAD_REQUEST,
                "INVALID_OUTPUT_TEMPLATE",
                "Invalid output template",
                Some(error.to_string()),
            ),
            DirectDownloadError::Disk(error) => Self::client(
                StatusCode::SERVICE_UNAVAILABLE,
                error.code(),
                "Output directory unavailable",
                Some(error.to_string()),
            ),
            DirectDownloadError::Repository(error) => from_admin_repository(error),
            DirectDownloadError::NotFound => Self::client(
                StatusCode::NOT_FOUND,
                "DIRECT_DOWNLOAD_NOT_FOUND",
                "Direct download not found",
                Some("The requested direct download job does not exist.".to_string()),
            ),
            DirectDownloadError::InvalidUrl(detail) => Self::client(
                StatusCode::BAD_REQUEST,
                "INVALID_DOWNLOAD_URL",
                "Invalid direct download URL",
                Some(detail),
            ),
            DirectDownloadError::EngineUnavailable(engine, protocol) => Self::client(
                StatusCode::SERVICE_UNAVAILABLE,
                "DOWNLOAD_ENGINE_UNAVAILABLE",
                "Download engine unavailable",
                Some(format!(
                    "No executor supports engine {} for protocol {}.",
                    engine.as_str(),
                    protocol.as_str()
                )),
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use axum::http::StatusCode;

    use super::{ApiError, EndpointServiceError};

    #[test]
    fn disabled_optional_features_are_expected_states() {
        assert!(ApiError::analytics_disabled().is_expected_disabled());
        assert!(ApiError::host_live_disabled().is_expected_disabled());
        assert!(!ApiError::event_operations_unavailable().is_expected_disabled());
        assert!(!ApiError::internal(std::io::Error::other("boom")).is_expected_disabled());
    }

    #[test]
    fn brainid_directory_errors_map_to_contract_status_and_codes() {
        let not_configured = ApiError::from(EndpointServiceError::DirectoryNotConfigured);
        assert_eq!(not_configured.status, StatusCode::SERVICE_UNAVAILABLE);
        assert_eq!(not_configured.code, "BRAINID_DIRECTORY_NOT_CONFIGURED");

        let unavailable = ApiError::from(EndpointServiceError::DirectoryUnavailable(
            "BrainID user list error code 10006: insufficient scope".to_string(),
        ));
        assert_eq!(unavailable.status, StatusCode::BAD_GATEWAY);
        assert_eq!(unavailable.code, "BRAINID_DIRECTORY_UNAVAILABLE");
        assert!(
            unavailable
                .detail
                .as_deref()
                .is_some_and(|detail| detail.contains("10006"))
        );
    }
}
