//! HTTP route definitions.

use axum::Router;
use axum::extract::{DefaultBodyLimit, Extension, Request, State};
use axum::http::{HeaderMap, HeaderValue, header};
use axum::middleware;
use axum::middleware::Next;
use axum::response::Response;
use insight_shared::config::{SameSiteSetting, SessionSettings};
use tower_http::trace::{DefaultOnFailure, OnFailure, TraceLayer};
use tower_sessions::cookie::Cookie;
use tower_sessions::cookie::SameSite;
use tower_sessions::cookie::time::Duration;
use tower_sessions::session::Id;
use tower_sessions::{Expiry, SessionManagerLayer, SessionStore};
use utoipa::openapi::security::{ApiKey, ApiKeyValue, Http, HttpAuthScheme, SecurityScheme};
use utoipa::openapi::{Components, Info, OpenApi, Server};
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::http::configuration_handlers::{
    __path_create_account, __path_create_config_template, __path_create_proxy,
    __path_create_schedule, __path_delete_account, __path_delete_config_template,
    __path_delete_platform_config, __path_delete_proxy, __path_delete_room_config,
    __path_delete_schedule, __path_get_account, __path_get_config_template,
    __path_get_effective_config, __path_get_global_config, __path_get_platform_config,
    __path_get_proxy, __path_get_room_config, __path_get_schedule, __path_list_accounts,
    __path_list_config_templates, __path_list_proxies, __path_list_schedules,
    __path_update_account, __path_update_config_template, __path_update_global_config,
    __path_update_platform_config, __path_update_proxy, __path_update_room_config,
    __path_update_schedule, create_account, create_config_template, create_proxy, create_schedule,
    delete_account, delete_config_template, delete_platform_config, delete_proxy,
    delete_room_config, delete_schedule, get_account, get_config_template, get_effective_config,
    get_global_config, get_platform_config, get_proxy, get_room_config, get_schedule,
    list_accounts, list_config_templates, list_proxies, list_schedules, update_account,
    update_config_template, update_global_config, update_platform_config, update_proxy,
    update_room_config, update_schedule,
};
use crate::http::danmaku_handlers::{
    __path_convert_room_danmaku_to_ass, __path_export_room_danmaku,
    __path_get_room_danmaku_statistics, convert_room_danmaku_to_ass, export_room_danmaku,
    get_room_danmaku_statistics,
};
use crate::http::endpoint_handlers::{
    __path_agent_control, __path_agent_heartbeat, __path_agent_report_command_result,
    __path_agent_upload_events, __path_agent_upload_screenshot, __path_bind_endpoint_device,
    __path_create_endpoint_command, __path_get_endpoint_device,
    __path_get_endpoint_screenshot_content, __path_get_endpoint_summary, __path_list_employees,
    __path_list_endpoint_commands, __path_list_endpoint_devices, __path_list_endpoint_events,
    __path_list_endpoint_screenshots, __path_register_agent_device, __path_update_endpoint_device,
    __path_update_endpoint_policy, agent_control, agent_heartbeat, agent_report_command_result,
    agent_upload_events, agent_upload_screenshot, bind_endpoint_device, create_endpoint_command,
    get_endpoint_device, get_endpoint_screenshot_content, get_endpoint_summary, list_employees,
    list_endpoint_commands, list_endpoint_devices, list_endpoint_events, list_endpoint_screenshots,
    register_agent_device, update_endpoint_device, update_endpoint_policy,
};
use crate::http::engine_handlers::{
    __path_cancel_direct_download, __path_create_direct_download, __path_create_engine_config,
    __path_delete_engine_config, __path_get_direct_download, __path_get_engine_config,
    __path_list_direct_downloads, __path_list_engine_configs, __path_resolve_engine_config,
    __path_retry_direct_download, __path_update_engine_config, cancel_direct_download,
    create_direct_download, create_engine_config, delete_engine_config, get_direct_download,
    get_engine_config, list_direct_downloads, list_engine_configs, resolve_engine_config,
    retry_direct_download, update_engine_config,
};
use crate::http::error::attach_request_context;
use crate::http::handlers::{
    __path_analyze_recording_segment, __path_backfill_room_analysis, __path_complete_login,
    __path_create_room, __path_current_user, __path_delete_host_face, __path_delete_room,
    __path_enroll_host_face, __path_get_analysis_run, __path_get_analysis_summary,
    __path_get_current_room_status, __path_get_host_face_profile, __path_get_host_live_status,
    __path_get_inbox_operations, __path_get_object_storage_settings, __path_get_outbox_operations,
    __path_get_recording_segment_content, __path_get_room, __path_get_room_live_stream,
    __path_get_room_viewer_heat, __path_health, __path_list_analysis_runs,
    __path_list_dead_letters, __path_list_host_live_alerts, __path_list_recording_run_segments,
    __path_list_room_danmaku_messages, __path_list_room_live_sessions,
    __path_list_room_recording_runs, __path_list_room_snapshots, __path_list_rooms, __path_logout,
    __path_receive_logout_notification, __path_replay_dead_letters, __path_retry_recording_segment,
    __path_start_login, __path_test_object_storage_connection,
    __path_update_object_storage_settings, __path_update_room, analyze_recording_segment,
    backfill_room_analysis, complete_login, create_room, current_user, delete_host_face,
    delete_room, enroll_host_face, get_analysis_run, get_analysis_summary, get_current_room_status,
    get_host_face_profile, get_host_live_status, get_inbox_operations, get_object_storage_settings,
    get_outbox_operations, get_recording_segment_content, get_room, get_room_live_stream,
    get_room_viewer_heat, health, list_analysis_runs, list_dead_letters, list_host_live_alerts,
    list_recording_run_segments, list_room_danmaku_messages, list_room_live_sessions,
    list_room_recording_runs, list_room_snapshots, list_rooms, logout, receive_logout_notification,
    replay_dead_letters, retry_recording_segment, route_not_found, start_login,
    test_object_storage_connection, update_object_storage_settings, update_room,
};
use crate::http::middleware::{require_admin, require_device, require_user};
use crate::http::notification_handlers::{
    __path_create_notification_channel, __path_delete_notification_channel,
    __path_get_notification_event, __path_get_notification_stats,
    __path_list_notification_channels, __path_list_notification_deliveries,
    __path_list_notification_events, __path_test_notification_channel,
    __path_update_notification_channel, create_notification_channel, delete_notification_channel,
    get_notification_event, get_notification_stats, list_notification_channels,
    list_notification_deliveries, list_notification_events, test_notification_channel,
    update_notification_channel,
};
use crate::http::state::AppState;
use crate::http::workflow_handlers::{
    __path_cancel_workflow_task, __path_create_workflow, __path_create_workflow_preset,
    __path_create_workflow_recipe, __path_create_workflow_task, __path_delete_workflow,
    __path_delete_workflow_preset, __path_delete_workflow_recipe, __path_get_workflow,
    __path_get_workflow_preset, __path_get_workflow_recipe, __path_get_workflow_task,
    __path_list_workflow_presets, __path_list_workflow_recipes, __path_list_workflow_tasks,
    __path_list_workflows, __path_update_workflow, __path_update_workflow_preset,
    __path_update_workflow_recipe, __path_validate_workflow, cancel_workflow_task, create_workflow,
    create_workflow_preset, create_workflow_recipe, create_workflow_task, delete_workflow,
    delete_workflow_preset, delete_workflow_recipe, get_workflow, get_workflow_preset,
    get_workflow_recipe, get_workflow_task, list_workflow_presets, list_workflow_recipes,
    list_workflow_tasks, list_workflows, update_workflow, update_workflow_preset,
    update_workflow_recipe, validate_workflow,
};
use crate::http::ws::{__path_stream_danmaku, stream_danmaku};

/// Every business route lives below this prefix.
pub const API_PREFIX: &str = "/apis/insight.tolim.cn/v1";

const AGENT_BODY_LIMIT_BYTES: usize = 32 * 1024 * 1024;

/// Build the HTTP application router.
pub fn router(state: AppState) -> Router {
    let (router, _) = configured_routes().split_for_parts();
    let endpoint = state.endpoint.clone();
    let default_on_failure = DefaultOnFailure::default();
    router
        .with_state(state)
        .layer(Extension(endpoint))
        .fallback(route_not_found)
        .layer(TraceLayer::new_for_http().on_failure(
            move |classification: tower_http::classify::ServerErrorsFailureClass,
                  latency: std::time::Duration,
                  span: &tracing::Span| {
                if matches!(
                    classification,
                    tower_http::classify::ServerErrorsFailureClass::StatusCode(
                        axum::http::StatusCode::SERVICE_UNAVAILABLE
                    )
                ) {
                    return;
                }
                default_on_failure
                    .clone()
                    .on_failure(classification, latency, span);
            },
        ))
        .layer(middleware::from_fn(attach_request_context))
}

/// Generate the OpenAPI contract from the same route table.
pub fn openapi() -> OpenApi {
    let (_, mut api) = configured_routes().split_for_parts();
    api.info = Info::new("Insight", env!("CARGO_PKG_VERSION"));
    api.servers = Some(vec![Server::new("/")]);
    let components = api.components.get_or_insert_with(Components::default);
    components.security_schemes.insert(
        "sessionCookie".to_string(),
        SecurityScheme::ApiKey(ApiKey::Cookie(ApiKeyValue::new(
            "insight_session".to_string(),
        )))
        .into(),
    );
    components.security_schemes.insert(
        "deviceToken".to_string(),
        SecurityScheme::Http(Http::new(HttpAuthScheme::Bearer)).into(),
    );
    api
}

fn configured_routes() -> OpenApiRouter<AppState> {
    let public = OpenApiRouter::new()
        .routes(routes!(health))
        .routes(routes!(start_login))
        .routes(routes!(complete_login))
        .routes(routes!(receive_logout_notification))
        .routes(routes!(register_agent_device));
    let authenticated = OpenApiRouter::new()
        .routes(routes!(current_user))
        .routes(routes!(logout))
        .route_layer(middleware::from_fn(require_user));
    let admin = OpenApiRouter::new()
        .routes(routes!(list_rooms))
        .routes(routes!(create_room))
        .routes(routes!(get_room))
        .routes(routes!(update_room))
        .routes(routes!(delete_room))
        .routes(routes!(get_current_room_status))
        .routes(routes!(get_room_live_stream))
        .routes(routes!(list_room_snapshots))
        .routes(routes!(get_room_viewer_heat))
        .routes(routes!(list_room_live_sessions))
        .routes(routes!(stream_danmaku))
        .routes(routes!(list_room_recording_runs))
        .routes(routes!(list_recording_run_segments))
        .routes(routes!(get_recording_segment_content))
        .routes(routes!(retry_recording_segment))
        .routes(routes!(list_room_danmaku_messages))
        .routes(routes!(analyze_recording_segment))
        .routes(routes!(backfill_room_analysis))
        .routes(routes!(list_analysis_runs))
        .routes(routes!(get_analysis_run))
        .routes(routes!(get_analysis_summary))
        .routes(routes!(get_host_face_profile))
        .routes(routes!(enroll_host_face))
        .routes(routes!(delete_host_face))
        .routes(routes!(get_host_live_status))
        .routes(routes!(list_host_live_alerts))
        .routes(routes!(get_outbox_operations))
        .routes(routes!(get_inbox_operations))
        .routes(routes!(list_dead_letters))
        .routes(routes!(replay_dead_letters))
        .routes(routes!(get_object_storage_settings))
        .routes(routes!(update_object_storage_settings))
        .routes(routes!(test_object_storage_connection))
        .routes(routes!(list_employees))
        .routes(routes!(get_endpoint_summary))
        .routes(routes!(list_endpoint_devices))
        .routes(routes!(get_endpoint_device))
        .routes(routes!(update_endpoint_device))
        .routes(routes!(bind_endpoint_device))
        .routes(routes!(update_endpoint_policy))
        .routes(routes!(list_endpoint_events))
        .routes(routes!(list_endpoint_screenshots))
        .routes(routes!(get_endpoint_screenshot_content))
        .routes(routes!(create_endpoint_command))
        .routes(routes!(list_endpoint_commands))
        .routes(routes!(get_global_config))
        .routes(routes!(update_global_config))
        .routes(routes!(list_config_templates))
        .routes(routes!(create_config_template))
        .routes(routes!(get_config_template))
        .routes(routes!(update_config_template))
        .routes(routes!(delete_config_template))
        .routes(routes!(get_platform_config))
        .routes(routes!(update_platform_config))
        .routes(routes!(delete_platform_config))
        .routes(routes!(get_room_config))
        .routes(routes!(update_room_config))
        .routes(routes!(delete_room_config))
        .routes(routes!(list_schedules))
        .routes(routes!(create_schedule))
        .routes(routes!(get_schedule))
        .routes(routes!(update_schedule))
        .routes(routes!(delete_schedule))
        .routes(routes!(list_proxies))
        .routes(routes!(create_proxy))
        .routes(routes!(get_proxy))
        .routes(routes!(update_proxy))
        .routes(routes!(delete_proxy))
        .routes(routes!(list_accounts))
        .routes(routes!(create_account))
        .routes(routes!(get_account))
        .routes(routes!(update_account))
        .routes(routes!(delete_account))
        .routes(routes!(get_effective_config))
        .routes(routes!(list_notification_channels))
        .routes(routes!(create_notification_channel))
        .routes(routes!(update_notification_channel))
        .routes(routes!(delete_notification_channel))
        .routes(routes!(test_notification_channel))
        .routes(routes!(list_notification_events))
        .routes(routes!(get_notification_event))
        .routes(routes!(list_notification_deliveries))
        .routes(routes!(get_notification_stats))
        .routes(routes!(list_workflows))
        .routes(routes!(create_workflow))
        .routes(routes!(validate_workflow))
        .routes(routes!(get_workflow))
        .routes(routes!(update_workflow))
        .routes(routes!(delete_workflow))
        .routes(routes!(list_workflow_presets))
        .routes(routes!(create_workflow_preset))
        .routes(routes!(get_workflow_preset))
        .routes(routes!(update_workflow_preset))
        .routes(routes!(delete_workflow_preset))
        .routes(routes!(list_workflow_recipes))
        .routes(routes!(create_workflow_recipe))
        .routes(routes!(get_workflow_recipe))
        .routes(routes!(update_workflow_recipe))
        .routes(routes!(delete_workflow_recipe))
        .routes(routes!(list_workflow_tasks))
        .routes(routes!(create_workflow_task))
        .routes(routes!(get_workflow_task))
        .routes(routes!(list_engine_configs))
        .routes(routes!(create_engine_config))
        .routes(routes!(get_engine_config))
        .routes(routes!(update_engine_config))
        .routes(routes!(delete_engine_config))
        .routes(routes!(resolve_engine_config))
        .routes(routes!(list_direct_downloads))
        .routes(routes!(create_direct_download))
        .routes(routes!(get_direct_download))
        .routes(routes!(cancel_direct_download))
        .routes(routes!(retry_direct_download))
        .routes(routes!(cancel_workflow_task))
        .routes(routes!(export_room_danmaku))
        .routes(routes!(convert_room_danmaku_to_ass))
        .routes(routes!(get_room_danmaku_statistics))
        .route_layer(middleware::from_fn(require_admin));
    let agent_device = OpenApiRouter::new()
        .routes(routes!(agent_heartbeat))
        .routes(routes!(agent_control))
        .routes(routes!(agent_report_command_result))
        .routes(routes!(agent_upload_events))
        .routes(routes!(agent_upload_screenshot))
        .route_layer(middleware::from_fn(require_device))
        .layer(DefaultBodyLimit::max(AGENT_BODY_LIMIT_BYTES));

    OpenApiRouter::new().nest(
        API_PREFIX,
        public.merge(authenticated).merge(admin).merge(agent_device),
    )
}

/// Apply the configured cookie settings to any tower-sessions store.
pub fn session_manager_layer<S>(store: S, settings: &SessionSettings) -> SessionManagerLayer<S>
where
    S: SessionStore,
{
    let layer = SessionManagerLayer::new(store)
        .with_name(settings.cookie_name.clone())
        .with_secure(settings.cookie_secure)
        .with_same_site(cookie_same_site(settings.cookie_same_site))
        .with_http_only(true)
        .with_expiry(Expiry::OnInactivity(Duration::seconds(
            i64::try_from(settings.idle_timeout_secs).unwrap_or(i64::MAX),
        )));
    let cookie_domain = settings.cookie_domain.trim();
    if cookie_domain.is_empty() {
        layer
    } else {
        layer.with_domain(cookie_domain.to_string())
    }
}

fn cookie_same_site(setting: SameSiteSetting) -> SameSite {
    match setting {
        SameSiteSetting::Strict => SameSite::Strict,
        SameSiteSetting::Lax => SameSite::Lax,
        SameSiteSetting::None => SameSite::None,
    }
}

#[derive(Clone)]
struct DuplicateSessionCookieCleanup<S> {
    store: S,
    cookie_name: String,
    host_only_removal: HeaderValue,
}

/// Apply the session cookie layer, including cleanup for older host-only cookies.
///
/// Browsers do not include the `Domain` attribute in request cookies, and a cookie jar
/// collapses same-name cookies by name. After switching a hostname to a shared parent-domain
/// cookie, an older host-only cookie can therefore survive a logout response that only expires
/// the configured domain. Every response that sets or removes the session cookie also expires
/// the host-only scope, and a removal revokes every candidate session ID sent by the request.
pub fn with_session_management<S>(
    router: Router,
    session_store: S,
    settings: &SessionSettings,
) -> Router
where
    S: SessionStore + Clone,
{
    let cleanup = (!settings.cookie_domain.trim().is_empty()).then(|| {
        let mut host_only = Cookie::build((settings.cookie_name.clone(), ""))
            .path("/")
            .http_only(true)
            .secure(settings.cookie_secure)
            .same_site(cookie_same_site(settings.cookie_same_site))
            .build();
        host_only.make_removal();
        DuplicateSessionCookieCleanup {
            store: session_store.clone(),
            cookie_name: settings.cookie_name.clone(),
            host_only_removal: HeaderValue::from_str(&host_only.to_string())
                .expect("configured session cookie name builds a valid Set-Cookie header"),
        }
    });
    let app = router.layer(session_manager_layer(session_store, settings));
    match cleanup {
        Some(cleanup) => app.layer(middleware::from_fn_with_state(
            cleanup,
            clean_up_duplicate_session_cookies,
        )),
        None => app,
    }
}

fn session_cookie_ids(headers: &HeaderMap, cookie_name: &str) -> Vec<Id> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| Cookie::split_parse_encoded(value.to_owned()).flatten())
        .filter(|cookie| cookie.name() == cookie_name)
        .filter_map(|cookie| cookie.value().parse::<Id>().ok())
        .collect()
}

fn response_session_cookies(response: &Response, cookie_name: &str) -> Vec<Cookie<'static>> {
    response
        .headers()
        .get_all(header::SET_COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .filter_map(|value| Cookie::parse_encoded(value.to_owned()).ok())
        .filter(|cookie| cookie.name() == cookie_name)
        .collect()
}

async fn clean_up_duplicate_session_cookies<S: SessionStore>(
    State(cleanup): State<DuplicateSessionCookieCleanup<S>>,
    request: Request,
    next: Next,
) -> Response {
    let candidate_ids = session_cookie_ids(request.headers(), &cleanup.cookie_name);
    let mut response = next.run(request).await;
    let response_cookies = response_session_cookies(&response, &cleanup.cookie_name);
    if response_cookies.is_empty() {
        return response;
    }
    if response_cookies
        .iter()
        .any(|cookie| cookie.max_age() == Some(Duration::ZERO))
    {
        for session_id in &candidate_ids {
            if let Err(error) = cleanup.store.delete(session_id).await {
                tracing::warn!(%error, "failed to revoke a duplicate session");
            }
        }
    }
    response
        .headers_mut()
        .append(header::SET_COOKIE, cleanup.host_only_removal.clone());
    response
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::path::PathBuf;
    use std::sync::{Arc, Mutex};

    use async_trait::async_trait;
    use axum::Router;
    use axum::body::{Body, to_bytes};
    use axum::http::{Method, Request, StatusCode, header};
    use axum::response::Response;
    use chrono::Utc;
    use serde_json::{Value, json};
    use tower::ServiceExt;
    use tower_sessions::cookie::Cookie;
    use tower_sessions::{MemoryStore, Session};

    use insight_application::alerts::{HostLiveQueryService, HostLiveRepository};
    use insight_application::analytics::{
        AnalyticsError, DetectedFace, FrameAnalysis, FrameExtractor, ModelDescriptor,
        RawVisualDetection, ReferenceFace, SampledFrame, VideoAnalysisOptions,
        VideoAnalysisService, VisionEngine, VisionModels,
    };
    use insight_application::configuration::{ConfigurationRepository, ConfigurationService};
    use insight_application::danmaku::{DanmakuHub, DanmakuStatisticsService, DanmakuXmlExporter};
    use insight_application::endpoint::EndpointService;
    use insight_application::engine::{
        DirectDownloadExecutionError, DirectDownloadExecutor, DirectDownloadProbe,
        DirectDownloadProbeRequest, DirectDownloadProbeResult, DirectDownloadService,
        DirectDownloadServiceConfig, DirectDownloadTask, EngineConfigService,
    };
    use insight_application::live_stream::LiveStreamService;
    use insight_application::notification::{
        ChannelSender, NotificationDispatchConfig, NotificationRepository, NotificationService,
    };
    use insight_application::operations::{
        DeadLetterOperations, DeadLetterView, EventOperationsError, EventOperationsRepository,
        EventOperationsService, InboxRecord, InboxStats, OutboxRecord, OutboxStats, ReplayReport,
    };
    use insight_application::query::{
        DanmakuQueryService, MonitoringQueryService, RecordingQueryService,
    };
    use insight_application::recording::spool_segment_path;
    use insight_application::storage_settings::{
        RecordingStorageFactory, StorageProfile, StorageRegistry, StorageSettingsRepository,
        StorageSettingsService,
    };
    use insight_application::targets::RoomService;
    use insight_application::workflow::{
        ProcessContext, ProcessError, ProcessOutcome, ProcessRequest, StepProcessor,
        TaskListFilter, TaskQueue, WorkflowRepository, WorkflowService,
    };
    use insight_domain::alert::{
        HostLiveAlert, HostLiveAlertKind, HostLiveState, HostPresenceState,
    };
    use insight_domain::analytics::{
        AnalysisDetection, AnalysisSegmentState, AnalysisStatus, HostFaceProfile, NormalizedBox,
        VideoAnalysis,
    };
    use insight_domain::configuration::{
        ConfigTemplate, GlobalConfig, PlatformAccount, PlatformConfigOverride, RecordingSchedule,
        RoomConfigOverride, SavedProxy,
    };
    use insight_domain::danmaku::DanmakuMessage;
    use insight_domain::endpoint::{
        CommandCompletion, CommandStatus, DirectoryError, DirectoryUser, DirectoryUserPage,
        DirectoryUserQuery, Employee, EmployeeDirectory, EndpointCommand, EndpointControl,
        EndpointDevice, EndpointDeviceFilter, EndpointEvent, EndpointEventFilter,
        EndpointRepository, EndpointRepositoryError, EndpointSummary, RoomSummary,
        ScreenshotContent, ScreenshotFilter, ScreenshotMetadata, ScreenshotRecord,
    };
    use insight_domain::engine::{
        DirectDownloadJob, DirectDownloadRepository, EngineConfig, EngineConfigRecord,
        EngineConfigRepository, EngineKind, EngineScope, Protocol,
    };
    use insight_domain::notification::{
        DeliveryAttempt, NotificationChannel, NotificationEvent, NotificationLanguage,
        NotificationStats,
    };
    use insight_domain::platform::Platform;
    use insight_domain::ports::{
        AnalysisRepository, DanmakuReadRepository, DanmakuRepository, HostFaceRepository,
        LiveStatusProbeError, LiveStreamProvider, MonitoringReadRepository, MonitoringRepository,
        RecordingReadRepository, RecordingRepository, RecordingStorage, RecordingStorageError,
        RepositoryError, RoomRepository,
    };
    use insight_domain::recording::{
        RecordingRun, RecordingRunStatus, RecordingSegment, RecordingSegmentStatus,
    };
    use insight_domain::room::MonitorRoom;
    use insight_domain::session::{LiveSession, LiveStatus};
    use insight_domain::snapshot::{
        RoomSnapshot, ViewerCountBucket, ViewerHeat, host_presence_intervals,
    };
    use insight_domain::workflow::{
        OperationPreset, Recipe, StepRun, WorkflowDefinition, WorkflowTask,
    };
    use insight_shared::config::{EndpointSettings, SessionSettings, StorageSettings};
    use uuid::Uuid;

    use super::*;
    use crate::auth::{
        AuthState, SESSION_ID_TOKEN_KEY, SESSION_IDENTITY_KEY,
        SESSION_POST_LOGOUT_REDIRECT_URI_KEY, SESSION_TOKENS_KEY, SessionIdentity, SessionTokens,
        UserType,
    };

    #[derive(Default)]
    struct FakeRoomRepository {
        rooms: Mutex<Vec<MonitorRoom>>,
    }

    #[async_trait]
    impl RoomRepository for FakeRoomRepository {
        async fn insert(&self, room: &MonitorRoom) -> Result<(), RepositoryError> {
            let mut rooms = self.rooms.lock().expect("rooms lock is not poisoned");
            if rooms.iter().any(|stored| {
                stored.platform == room.platform && stored.platform_room_id == room.platform_room_id
            }) {
                return Err(RepositoryError::AlreadyExists);
            }
            rooms.push(room.clone());
            Ok(())
        }

        async fn find_by_id(&self, id: Uuid) -> Result<Option<MonitorRoom>, RepositoryError> {
            let rooms = self.rooms.lock().expect("rooms lock is not poisoned");
            Ok(rooms.iter().find(|room| room.id == id).cloned())
        }

        async fn list(&self, limit: u32, offset: u64) -> Result<Vec<MonitorRoom>, RepositoryError> {
            let rooms = self.rooms.lock().expect("rooms lock is not poisoned");
            Ok(rooms
                .iter()
                .skip(offset as usize)
                .take(limit as usize)
                .cloned()
                .collect())
        }

        async fn list_enabled(&self) -> Result<Vec<MonitorRoom>, RepositoryError> {
            let rooms = self.rooms.lock().expect("rooms lock is not poisoned");
            Ok(rooms.iter().filter(|room| room.enabled).cloned().collect())
        }

        async fn count(&self) -> Result<u64, RepositoryError> {
            Ok(self.rooms.lock().expect("rooms lock is not poisoned").len() as u64)
        }

        async fn update(&self, room: &MonitorRoom) -> Result<bool, RepositoryError> {
            let mut rooms = self.rooms.lock().expect("rooms lock is not poisoned");
            let Some(stored) = rooms.iter_mut().find(|stored| stored.id == room.id) else {
                return Ok(false);
            };
            *stored = room.clone();
            Ok(true)
        }

        async fn delete(&self, id: Uuid) -> Result<bool, RepositoryError> {
            let mut rooms = self.rooms.lock().expect("rooms lock is not poisoned");
            let previous_len = rooms.len();
            rooms.retain(|room| room.id != id);
            Ok(rooms.len() != previous_len)
        }
    }

    #[derive(Default)]
    struct FakeMonitoringRepository {
        state: Mutex<FakeMonitoringState>,
    }

    #[derive(Default)]
    struct FakeMonitoringState {
        sessions: Vec<LiveSession>,
        snapshots: Vec<RoomSnapshot>,
        host_live_alerts: Vec<HostLiveAlert>,
    }

    #[async_trait]
    impl MonitoringRepository for FakeMonitoringRepository {
        async fn find_open_session(
            &self,
            room_id: Uuid,
        ) -> Result<Option<LiveSession>, RepositoryError> {
            Ok(self
                .state
                .lock()
                .unwrap()
                .sessions
                .iter()
                .find(|session| session.room_id == room_id && session.is_open())
                .cloned())
        }

        async fn insert_session(&self, session: &LiveSession) -> Result<(), RepositoryError> {
            self.state.lock().unwrap().sessions.push(session.clone());
            Ok(())
        }

        async fn update_session(&self, session: &LiveSession) -> Result<(), RepositoryError> {
            let mut state = self.state.lock().unwrap();
            let Some(stored) = state.sessions.iter_mut().find(|s| s.id == session.id) else {
                return Err(RepositoryError::InvalidData(
                    "session disappeared".to_string(),
                ));
            };
            *stored = session.clone();
            Ok(())
        }

        async fn insert_snapshot(&self, snapshot: &RoomSnapshot) -> Result<(), RepositoryError> {
            self.state.lock().unwrap().snapshots.push(snapshot.clone());
            Ok(())
        }
    }

    #[async_trait]
    impl MonitoringReadRepository for FakeMonitoringRepository {
        async fn latest_snapshot(
            &self,
            room_id: Uuid,
        ) -> Result<Option<RoomSnapshot>, RepositoryError> {
            let state = self.state.lock().unwrap();
            Ok(state
                .snapshots
                .iter()
                .filter(|snapshot| snapshot.room_id == room_id)
                .max_by_key(|snapshot| snapshot.captured_at)
                .cloned())
        }

        async fn list_snapshots(
            &self,
            room_id: Uuid,
            limit: u32,
            offset: u64,
        ) -> Result<Vec<RoomSnapshot>, RepositoryError> {
            let state = self.state.lock().unwrap();
            let mut items: Vec<_> = state
                .snapshots
                .iter()
                .filter(|snapshot| snapshot.room_id == room_id)
                .cloned()
                .collect();
            items.sort_by_key(|item| std::cmp::Reverse(item.captured_at));
            Ok(items
                .into_iter()
                .skip(offset as usize)
                .take(limit as usize)
                .collect())
        }

        async fn count_snapshots(&self, room_id: Uuid) -> Result<u64, RepositoryError> {
            Ok(self
                .state
                .lock()
                .unwrap()
                .snapshots
                .iter()
                .filter(|snapshot| snapshot.room_id == room_id)
                .count() as u64)
        }

        async fn viewer_heat(
            &self,
            room_id: Uuid,
            from: chrono::DateTime<chrono::Utc>,
            to: chrono::DateTime<chrono::Utc>,
        ) -> Result<ViewerHeat, RepositoryError> {
            let state = self.state.lock().unwrap();
            let mut snapshots: Vec<_> = state
                .snapshots
                .iter()
                .filter(|snapshot| {
                    snapshot.room_id == room_id
                        && snapshot.is_live()
                        && snapshot.captured_at >= from
                        && snapshot.captured_at < to
                        && snapshot.viewer_count.is_some()
                })
                .collect();
            snapshots.sort_by_key(|snapshot| snapshot.captured_at);
            let mut grouped: Vec<(chrono::DateTime<chrono::Utc>, Vec<u32>)> = Vec::new();
            for snapshot in snapshots {
                let bucket_start = chrono::DateTime::from_timestamp(
                    snapshot.captured_at.timestamp().div_euclid(60) * 60,
                    0,
                )
                .expect("minute bucket timestamp is valid");
                let viewers = snapshot.viewer_count.expect("viewer count was filtered");
                match grouped.last_mut() {
                    Some((start, values)) if *start == bucket_start => values.push(viewers),
                    _ => grouped.push((bucket_start, vec![viewers])),
                }
            }
            let buckets = grouped
                .into_iter()
                .filter_map(|(bucket_start, viewers)| {
                    let started_at = bucket_start.max(from);
                    let ended_at = (bucket_start + chrono::Duration::minutes(1)).min(to);
                    if ended_at <= started_at {
                        return None;
                    }
                    let max_viewers = viewers.iter().copied().max().unwrap_or(0);
                    let total: u64 = viewers.iter().map(|count| u64::from(*count)).sum();
                    Some(ViewerCountBucket {
                        started_at,
                        ended_at,
                        max_viewers,
                        average_viewers: total as f64 / viewers.len() as f64,
                        sample_count: viewers.len() as u32,
                    })
                })
                .collect();
            let mut alerts: Vec<_> = state
                .host_live_alerts
                .iter()
                .filter(|alert| alert.room_id == room_id && alert.occurred_at < to)
                .collect();
            alerts.sort_by(|left, right| {
                left.occurred_at
                    .cmp(&right.occurred_at)
                    .then_with(|| left.id.cmp(&right.id))
            });
            let transitions: Vec<_> = alerts
                .into_iter()
                .map(|alert| (alert.kind, alert.occurred_at))
                .collect();
            Ok(ViewerHeat {
                buckets,
                host_intervals: host_presence_intervals(&transitions, from, to),
            })
        }

        async fn list_sessions(
            &self,
            room_id: Uuid,
            limit: u32,
            offset: u64,
        ) -> Result<Vec<LiveSession>, RepositoryError> {
            let state = self.state.lock().unwrap();
            let mut items: Vec<_> = state
                .sessions
                .iter()
                .filter(|session| session.room_id == room_id)
                .cloned()
                .collect();
            items.sort_by_key(|item| std::cmp::Reverse(item.started_at));
            Ok(items
                .into_iter()
                .skip(offset as usize)
                .take(limit as usize)
                .collect())
        }

        async fn count_sessions(&self, room_id: Uuid) -> Result<u64, RepositoryError> {
            Ok(self
                .state
                .lock()
                .unwrap()
                .sessions
                .iter()
                .filter(|session| session.room_id == room_id)
                .count() as u64)
        }
    }

    #[derive(Default)]
    struct FakeRecordingRepository {
        state: Mutex<FakeRecordingState>,
    }

    #[derive(Default)]
    struct FakeRecordingState {
        runs: Vec<RecordingRun>,
        segments: Vec<RecordingSegment>,
        objects: HashMap<String, Vec<u8>>,
    }

    #[async_trait]
    impl RecordingRepository for FakeRecordingRepository {
        async fn insert_run(&self, run: &RecordingRun) -> Result<(), RepositoryError> {
            self.state.lock().unwrap().runs.push(run.clone());
            Ok(())
        }

        async fn update_run(&self, run: &RecordingRun) -> Result<(), RepositoryError> {
            let mut state = self.state.lock().unwrap();
            let Some(stored) = state.runs.iter_mut().find(|item| item.id == run.id) else {
                return Err(RepositoryError::InvalidData("run missing".to_string()));
            };
            *stored = run.clone();
            Ok(())
        }

        async fn interrupt_running_runs(
            &self,
            live_session_id: Uuid,
            ended_at: chrono::DateTime<chrono::Utc>,
            failure: &str,
        ) -> Result<u64, RepositoryError> {
            let mut state = self.state.lock().unwrap();
            let mut changed = 0;
            for run in &mut state.runs {
                if run.live_session_id == live_session_id
                    && run.status == RecordingRunStatus::Running
                {
                    run.status = RecordingRunStatus::Interrupted;
                    run.ended_at = Some(ended_at.max(run.started_at));
                    run.failure = Some(failure.to_string());
                    changed += 1;
                }
            }
            Ok(changed)
        }

        async fn insert_segment(&self, segment: &RecordingSegment) -> Result<(), RepositoryError> {
            self.state.lock().unwrap().segments.push(segment.clone());
            Ok(())
        }

        async fn update_segment(&self, segment: &RecordingSegment) -> Result<(), RepositoryError> {
            let mut state = self.state.lock().unwrap();
            let Some(stored) = state.segments.iter_mut().find(|item| item.id == segment.id) else {
                return Err(RepositoryError::InvalidData("segment missing".to_string()));
            };
            *stored = segment.clone();
            Ok(())
        }
    }

    #[async_trait]
    impl RecordingReadRepository for FakeRecordingRepository {
        async fn list_runs(
            &self,
            room_id: Uuid,
            limit: u32,
            offset: u64,
        ) -> Result<Vec<RecordingRun>, RepositoryError> {
            let state = self.state.lock().unwrap();
            let mut items: Vec<_> = state
                .runs
                .iter()
                .filter(|run| run.room_id == room_id)
                .cloned()
                .collect();
            items.sort_by_key(|item| std::cmp::Reverse(item.started_at));
            Ok(items
                .into_iter()
                .skip(offset as usize)
                .take(limit as usize)
                .collect())
        }

        async fn count_runs(&self, room_id: Uuid) -> Result<u64, RepositoryError> {
            Ok(self
                .state
                .lock()
                .unwrap()
                .runs
                .iter()
                .filter(|run| run.room_id == room_id)
                .count() as u64)
        }

        async fn find_run(
            &self,
            room_id: Uuid,
            run_id: Uuid,
        ) -> Result<Option<RecordingRun>, RepositoryError> {
            Ok(self
                .state
                .lock()
                .unwrap()
                .runs
                .iter()
                .find(|run| run.id == run_id && run.room_id == room_id)
                .cloned())
        }

        async fn list_segments(
            &self,
            run_id: Uuid,
            limit: u32,
            offset: u64,
        ) -> Result<Vec<RecordingSegment>, RepositoryError> {
            let state = self.state.lock().unwrap();
            let mut items: Vec<_> = state
                .segments
                .iter()
                .filter(|segment| segment.run_id == run_id)
                .cloned()
                .collect();
            items.sort_by_key(|item| item.sequence);
            Ok(items
                .into_iter()
                .skip(offset as usize)
                .take(limit as usize)
                .collect())
        }

        async fn count_segments(&self, run_id: Uuid) -> Result<u64, RepositoryError> {
            Ok(self
                .state
                .lock()
                .unwrap()
                .segments
                .iter()
                .filter(|segment| segment.run_id == run_id)
                .count() as u64)
        }

        async fn find_segment(
            &self,
            room_id: Uuid,
            segment_id: Uuid,
        ) -> Result<Option<RecordingSegment>, RepositoryError> {
            let state = self.state.lock().unwrap();
            let Some(segment) = state
                .segments
                .iter()
                .find(|segment| segment.id == segment_id)
            else {
                return Ok(None);
            };
            let owns_run = state
                .runs
                .iter()
                .any(|run| run.id == segment.run_id && run.room_id == room_id);
            Ok(owns_run.then(|| segment.clone()))
        }

        async fn list_recoverable_segments(
            &self,
        ) -> Result<Vec<RecordingSegment>, RepositoryError> {
            Ok(self
                .state
                .lock()
                .unwrap()
                .segments
                .iter()
                .filter(|segment| segment.status != RecordingSegmentStatus::Ready)
                .cloned()
                .collect())
        }
    }

    #[async_trait]
    impl RecordingStorage for FakeRecordingRepository {
        async fn put_bytes(
            &self,
            object_key: &str,
            bytes: Vec<u8>,
        ) -> Result<(), RecordingStorageError> {
            self.state
                .lock()
                .unwrap()
                .objects
                .insert(object_key.to_string(), bytes);
            Ok(())
        }

        async fn get_bytes(
            &self,
            object_key: &str,
        ) -> Result<Option<Vec<u8>>, RecordingStorageError> {
            Ok(self.state.lock().unwrap().objects.get(object_key).cloned())
        }

        async fn delete_bytes(&self, object_key: &str) -> Result<(), RecordingStorageError> {
            self.state.lock().unwrap().objects.remove(object_key);
            Ok(())
        }
    }

    #[derive(Default)]
    struct FakeStorageSettingsRepository {
        active: Mutex<Option<StorageProfile>>,
    }

    #[async_trait]
    impl StorageSettingsRepository for FakeStorageSettingsRepository {
        async fn active_profile(&self) -> Result<Option<StorageProfile>, RepositoryError> {
            Ok(self.active.lock().unwrap().clone())
        }

        async fn find_profile(&self, id: Uuid) -> Result<Option<StorageProfile>, RepositoryError> {
            Ok(self
                .active
                .lock()
                .unwrap()
                .clone()
                .filter(|profile| profile.id == id))
        }

        async fn save_active(
            &self,
            settings: &StorageSettings,
            _legacy_settings: &StorageSettings,
        ) -> Result<StorageProfile, RepositoryError> {
            let profile = StorageProfile {
                id: Uuid::now_v7(),
                settings: settings.clone(),
                created_at: Utc::now(),
            };
            *self.active.lock().unwrap() = Some(profile.clone());
            Ok(profile)
        }
    }

    struct FakeRecordingStorageFactory(Arc<dyn RecordingStorage>);

    impl RecordingStorageFactory for FakeRecordingStorageFactory {
        fn create(
            &self,
            _settings: &StorageSettings,
        ) -> Result<Arc<dyn RecordingStorage>, RecordingStorageError> {
            Ok(self.0.clone())
        }
    }

    #[derive(Default)]
    struct FakeDanmakuRepository {
        messages: Mutex<Vec<DanmakuMessage>>,
    }

    #[async_trait]
    impl DanmakuRepository for FakeDanmakuRepository {
        async fn insert(&self, message: &DanmakuMessage) -> Result<(), RepositoryError> {
            self.messages.lock().unwrap().push(message.clone());
            Ok(())
        }
    }

    #[async_trait]
    impl DanmakuReadRepository for FakeDanmakuRepository {
        async fn list_messages(
            &self,
            room_id: Uuid,
            live_session_id: Option<Uuid>,
            limit: u32,
            offset: u64,
        ) -> Result<Vec<DanmakuMessage>, RepositoryError> {
            let messages = self.messages.lock().unwrap();
            let mut items: Vec<_> = messages
                .iter()
                .filter(|message| {
                    message.room_id == room_id
                        && live_session_id
                            .is_none_or(|session| message.live_session_id == Some(session))
                })
                .cloned()
                .collect();
            items.sort_by_key(|item| std::cmp::Reverse((item.received_at, item.id)));
            Ok(items
                .into_iter()
                .skip(offset as usize)
                .take(limit as usize)
                .collect())
        }

        async fn count_messages(
            &self,
            room_id: Uuid,
            live_session_id: Option<Uuid>,
        ) -> Result<u64, RepositoryError> {
            Ok(self
                .messages
                .lock()
                .unwrap()
                .iter()
                .filter(|message| {
                    message.room_id == room_id
                        && live_session_id
                            .is_none_or(|session| message.live_session_id == Some(session))
                })
                .count() as u64)
        }
    }

    #[derive(Default)]
    struct FakeAnalyticsRepository {
        state: Mutex<FakeAnalyticsState>,
    }

    #[derive(Default)]
    struct FakeAnalyticsState {
        analyses: Vec<VideoAnalysis>,
        detections: Vec<AnalysisDetection>,
        host_faces: HashMap<Uuid, HostFaceProfile>,
        segment_states: Vec<AnalysisSegmentState>,
    }

    #[async_trait]
    impl AnalysisRepository for FakeAnalyticsRepository {
        async fn insert_analysis(&self, analysis: &VideoAnalysis) -> Result<(), RepositoryError> {
            self.state.lock().unwrap().analyses.push(analysis.clone());
            Ok(())
        }

        async fn update_analysis(&self, analysis: &VideoAnalysis) -> Result<(), RepositoryError> {
            let mut state = self.state.lock().unwrap();
            let Some(stored) = state
                .analyses
                .iter_mut()
                .find(|item| item.id == analysis.id)
            else {
                return Err(RepositoryError::InvalidData("analysis missing".to_string()));
            };
            *stored = analysis.clone();
            Ok(())
        }

        async fn find_analysis(
            &self,
            room_id: Uuid,
            analysis_id: Uuid,
        ) -> Result<Option<VideoAnalysis>, RepositoryError> {
            Ok(self
                .state
                .lock()
                .unwrap()
                .analyses
                .iter()
                .find(|item| item.id == analysis_id && item.room_id == room_id)
                .cloned())
        }

        async fn list_analyses(
            &self,
            room_id: Uuid,
            limit: u32,
            offset: u64,
        ) -> Result<Vec<VideoAnalysis>, RepositoryError> {
            let mut items: Vec<_> = self
                .state
                .lock()
                .unwrap()
                .analyses
                .iter()
                .filter(|item| item.room_id == room_id)
                .cloned()
                .collect();
            items.sort_by(|left, right| {
                right
                    .started_at
                    .cmp(&left.started_at)
                    .then_with(|| right.id.cmp(&left.id))
            });
            Ok(items
                .into_iter()
                .skip(offset as usize)
                .take(limit as usize)
                .collect())
        }

        async fn count_analyses(&self, room_id: Uuid) -> Result<u64, RepositoryError> {
            Ok(self
                .state
                .lock()
                .unwrap()
                .analyses
                .iter()
                .filter(|item| item.room_id == room_id)
                .count() as u64)
        }

        async fn insert_detections(
            &self,
            detections: &[AnalysisDetection],
        ) -> Result<(), RepositoryError> {
            self.state
                .lock()
                .unwrap()
                .detections
                .extend_from_slice(detections);
            Ok(())
        }

        async fn list_detections(
            &self,
            analysis_id: Uuid,
        ) -> Result<Vec<AnalysisDetection>, RepositoryError> {
            let mut items: Vec<_> = self
                .state
                .lock()
                .unwrap()
                .detections
                .iter()
                .filter(|item| item.analysis_id == analysis_id)
                .cloned()
                .collect();
            items.sort_by(|left, right| {
                left.frame_index
                    .cmp(&right.frame_index)
                    .then_with(|| left.kind.as_str().cmp(right.kind.as_str()))
                    .then_with(|| right.confidence.total_cmp(&left.confidence))
                    .then_with(|| left.id.cmp(&right.id))
            });
            Ok(items)
        }

        async fn list_analysis_segment_states(
            &self,
            _room_id: Uuid,
            from: chrono::DateTime<chrono::Utc>,
            to: chrono::DateTime<chrono::Utc>,
        ) -> Result<Vec<AnalysisSegmentState>, RepositoryError> {
            let mut states: Vec<_> = self
                .state
                .lock()
                .unwrap()
                .segment_states
                .iter()
                .filter(|state| state.started_at < to && state.ended_at > from)
                .cloned()
                .collect();
            states.sort_by(|left, right| {
                left.started_at
                    .cmp(&right.started_at)
                    .then_with(|| left.segment_id.cmp(&right.segment_id))
            });
            Ok(states)
        }

        async fn list_backfill_candidates(
            &self,
            _room_id: Uuid,
            from: chrono::DateTime<chrono::Utc>,
            to: chrono::DateTime<chrono::Utc>,
            retry_failed: bool,
            limit: u32,
        ) -> Result<Vec<AnalysisSegmentState>, RepositoryError> {
            let mut candidates: Vec<_> = self
                .state
                .lock()
                .unwrap()
                .segment_states
                .iter()
                .filter(|state| state.started_at < to && state.ended_at > from)
                .filter(|state| match state.latest_status {
                    None => true,
                    Some(AnalysisStatus::Failed) => retry_failed,
                    Some(AnalysisStatus::Running | AnalysisStatus::Completed) => false,
                })
                .cloned()
                .collect();
            candidates.sort_by(|left, right| {
                left.started_at
                    .cmp(&right.started_at)
                    .then_with(|| left.segment_id.cmp(&right.segment_id))
            });
            candidates.truncate(limit as usize);
            Ok(candidates)
        }
    }

    impl FakeAnalyticsRepository {
        fn set_segment_states(&self, states: Vec<AnalysisSegmentState>) {
            self.state.lock().unwrap().segment_states = states;
        }
    }

    #[async_trait]
    impl HostFaceRepository for FakeAnalyticsRepository {
        async fn get(&self, room_id: Uuid) -> Result<Option<HostFaceProfile>, RepositoryError> {
            Ok(self.state.lock().unwrap().host_faces.get(&room_id).cloned())
        }

        async fn upsert(&self, profile: &HostFaceProfile) -> Result<(), RepositoryError> {
            self.state
                .lock()
                .unwrap()
                .host_faces
                .insert(profile.room_id, profile.clone());
            Ok(())
        }

        async fn delete(&self, room_id: Uuid) -> Result<bool, RepositoryError> {
            Ok(self
                .state
                .lock()
                .unwrap()
                .host_faces
                .remove(&room_id)
                .is_some())
        }
    }

    struct FakeVision {
        models: VisionModels,
    }

    impl FakeVision {
        fn new() -> Self {
            Self {
                models: VisionModels {
                    person: ModelDescriptor {
                        name: "test-person".to_string(),
                        version: "1.0.0".to_string(),
                    },
                    face: ModelDescriptor {
                        name: "test-face".to_string(),
                        version: "1.0.0".to_string(),
                    },
                    embedding: ModelDescriptor {
                        name: "test-embedding".to_string(),
                        version: "1.0.0".to_string(),
                    },
                },
            }
        }
    }

    impl VisionEngine for FakeVision {
        fn models(&self) -> &VisionModels {
            &self.models
        }

        fn analyze_frame(&self, _frame: &SampledFrame) -> Result<FrameAnalysis, AnalyticsError> {
            Ok(FrameAnalysis {
                persons: vec![RawVisualDetection {
                    bounds: NormalizedBox {
                        x1: 0.1,
                        y1: 0.2,
                        x2: 0.5,
                        y2: 0.9,
                    },
                    confidence: 0.9,
                }],
                faces: vec![DetectedFace {
                    bounds: NormalizedBox {
                        x1: 0.2,
                        y1: 0.1,
                        x2: 0.4,
                        y2: 0.4,
                    },
                    confidence: 0.95,
                    landmarks: [0.0; 10],
                    embedding: vec![1.0, 0.0],
                }],
            })
        }

        fn embed_reference_face(
            &self,
            image_bytes: &[u8],
        ) -> Result<Option<ReferenceFace>, AnalyticsError> {
            if image_bytes != b"host-face" {
                return Ok(None);
            }
            Ok(Some(ReferenceFace {
                bounds: NormalizedBox {
                    x1: 0.2,
                    y1: 0.1,
                    x2: 0.4,
                    y2: 0.4,
                },
                confidence: 0.95,
                embedding: vec![1.0, 0.0],
            }))
        }
    }

    struct FakeFrameExtractor;

    #[async_trait]
    impl FrameExtractor for FakeFrameExtractor {
        async fn extract(
            &self,
            segment: &RecordingSegment,
            _segment_bytes: &[u8],
            _interval_secs: u32,
            _max_frames: u32,
        ) -> Result<Vec<SampledFrame>, AnalyticsError> {
            Ok(vec![SampledFrame {
                index: 0,
                timestamp: segment.started_at,
                width: 4,
                height: 4,
                rgb: vec![0; 48],
            }])
        }
    }

    struct TestHandles {
        monitoring: Arc<FakeMonitoringRepository>,
        hub: Arc<DanmakuHub>,
        recording: Arc<FakeRecordingRepository>,
        danmaku: Arc<FakeDanmakuRepository>,
        spool_root: PathBuf,
        analytics: Option<Arc<FakeAnalyticsRepository>>,
        live_stream: Arc<FakeLiveStreamProvider>,
    }

    #[derive(Default)]
    struct FakeLiveStreamProvider {
        url: Mutex<Option<String>>,
    }

    impl FakeLiveStreamProvider {
        fn set_url(&self, url: Option<&str>) {
            *self.url.lock().unwrap() = url.map(str::to_owned);
        }
    }

    #[async_trait]
    impl LiveStreamProvider for FakeLiveStreamProvider {
        async fn resolve_stream_url(
            &self,
            _room: &MonitorRoom,
        ) -> Result<Option<String>, LiveStatusProbeError> {
            Ok(self.url.lock().unwrap().clone())
        }
    }

    async fn set_session_identity(session: &Session, user_type: UserType) {
        let identity = SessionIdentity {
            subject: "subject-1".to_string(),
            username: Some("tester".to_string()),
            user_type: Some(user_type),
        };
        session
            .insert(SESSION_IDENTITY_KEY, &identity)
            .await
            .expect("test session stores identity");
        session
            .insert(SESSION_ID_TOKEN_KEY, "test-id-token".to_string())
            .await
            .expect("test session stores logout token hint");
        session
            .insert(
                SESSION_TOKENS_KEY,
                &SessionTokens {
                    access_token: "test-access-token".to_string(),
                    refresh_token: Some("test-refresh-token".to_string()),
                },
            )
            .await
            .expect("test session stores BrainID tokens");
        session
            .insert(
                SESSION_POST_LOGOUT_REDIRECT_URI_KEY,
                "https://insight.test/".to_string(),
            )
            .await
            .expect("test session stores logout redirect URI");
    }

    async fn login_as_user(session: Session) -> StatusCode {
        set_session_identity(&session, UserType::User).await;
        StatusCode::NO_CONTENT
    }

    async fn login_as_admin(session: Session) -> StatusCode {
        set_session_identity(&session, UserType::Admin).await;
        StatusCode::NO_CONTENT
    }

    #[derive(Default)]
    struct FakeEndpointRepository;

    #[derive(Default)]
    struct FakeEmployeeDirectory;

    #[async_trait]
    impl EmployeeDirectory for FakeEmployeeDirectory {
        async fn list_users(
            &self,
            _: &DirectoryUserQuery,
        ) -> Result<DirectoryUserPage, DirectoryError> {
            Ok(DirectoryUserPage {
                items: Vec::new(),
                total: 0,
            })
        }
    }

    fn endpoint_unavailable() -> EndpointRepositoryError {
        EndpointRepositoryError::Unavailable(Box::new(std::io::Error::other(
            "endpoint repository is not wired in this test",
        )))
    }

    #[async_trait]
    impl EndpointRepository for FakeEndpointRepository {
        async fn upsert_directory_users(
            &self,
            _: &[DirectoryUser],
            _: chrono::DateTime<chrono::Utc>,
        ) -> Result<Vec<Employee>, EndpointRepositoryError> {
            Ok(Vec::new())
        }
        async fn find_employee(
            &self,
            _: Uuid,
        ) -> Result<Option<Employee>, EndpointRepositoryError> {
            Err(endpoint_unavailable())
        }
        async fn find_room_summary(
            &self,
            _: Uuid,
        ) -> Result<Option<RoomSummary>, EndpointRepositoryError> {
            Err(endpoint_unavailable())
        }
        async fn find_device_by_id(
            &self,
            _: Uuid,
        ) -> Result<Option<EndpointDevice>, EndpointRepositoryError> {
            Err(endpoint_unavailable())
        }
        async fn find_device_by_uid(
            &self,
            _: &str,
        ) -> Result<Option<EndpointDevice>, EndpointRepositoryError> {
            Err(endpoint_unavailable())
        }
        async fn find_device_by_token_hash(
            &self,
            _: &str,
        ) -> Result<Option<EndpointDevice>, EndpointRepositoryError> {
            Ok(None)
        }
        async fn insert_device(&self, _: &EndpointDevice) -> Result<(), EndpointRepositoryError> {
            Err(endpoint_unavailable())
        }
        async fn update_device_registration(
            &self,
            _: &EndpointDevice,
        ) -> Result<bool, EndpointRepositoryError> {
            Err(endpoint_unavailable())
        }
        async fn update_device_heartbeat(
            &self,
            _: &EndpointDevice,
        ) -> Result<bool, EndpointRepositoryError> {
            Err(endpoint_unavailable())
        }
        async fn update_device_profile(
            &self,
            _: Uuid,
            _: Option<&str>,
            _: Option<&str>,
            _: chrono::DateTime<chrono::Utc>,
        ) -> Result<bool, EndpointRepositoryError> {
            Err(endpoint_unavailable())
        }
        async fn update_device_binding(
            &self,
            _: Uuid,
            _: Option<Uuid>,
            _: Option<Uuid>,
            _: chrono::DateTime<chrono::Utc>,
        ) -> Result<bool, EndpointRepositoryError> {
            Err(endpoint_unavailable())
        }
        async fn update_device_policy(
            &self,
            _: &EndpointDevice,
        ) -> Result<bool, EndpointRepositoryError> {
            Err(endpoint_unavailable())
        }
        async fn list_devices(
            &self,
            _: &EndpointDeviceFilter,
            _: u32,
            _: u64,
        ) -> Result<Vec<EndpointDevice>, EndpointRepositoryError> {
            Err(endpoint_unavailable())
        }
        async fn count_devices(
            &self,
            _: &EndpointDeviceFilter,
        ) -> Result<u64, EndpointRepositoryError> {
            Err(endpoint_unavailable())
        }
        async fn device_summary(
            &self,
            _: chrono::DateTime<chrono::Utc>,
            _: chrono::DateTime<chrono::Utc>,
        ) -> Result<EndpointSummary, EndpointRepositoryError> {
            Err(endpoint_unavailable())
        }
        async fn insert_events(&self, _: &[EndpointEvent]) -> Result<u64, EndpointRepositoryError> {
            Err(endpoint_unavailable())
        }
        async fn list_events(
            &self,
            _: Uuid,
            _: &EndpointEventFilter,
            _: u32,
            _: u64,
        ) -> Result<Vec<EndpointEvent>, EndpointRepositoryError> {
            Err(endpoint_unavailable())
        }
        async fn count_events(
            &self,
            _: Uuid,
            _: &EndpointEventFilter,
        ) -> Result<u64, EndpointRepositoryError> {
            Err(endpoint_unavailable())
        }
        async fn insert_screenshot_if_absent(
            &self,
            _: &ScreenshotRecord,
        ) -> Result<(ScreenshotMetadata, bool), EndpointRepositoryError> {
            Err(endpoint_unavailable())
        }
        async fn list_screenshots(
            &self,
            _: Uuid,
            _: &ScreenshotFilter,
            _: u32,
            _: u64,
        ) -> Result<Vec<ScreenshotMetadata>, EndpointRepositoryError> {
            Err(endpoint_unavailable())
        }
        async fn count_screenshots(
            &self,
            _: Uuid,
            _: &ScreenshotFilter,
        ) -> Result<u64, EndpointRepositoryError> {
            Err(endpoint_unavailable())
        }
        async fn find_screenshot_content(
            &self,
            _: Uuid,
            _: Uuid,
        ) -> Result<Option<ScreenshotContent>, EndpointRepositoryError> {
            Err(endpoint_unavailable())
        }
        async fn insert_command(&self, _: &EndpointCommand) -> Result<(), EndpointRepositoryError> {
            Err(endpoint_unavailable())
        }
        async fn list_commands(
            &self,
            _: Uuid,
            _: u32,
            _: u64,
        ) -> Result<Vec<EndpointCommand>, EndpointRepositoryError> {
            Err(endpoint_unavailable())
        }
        async fn count_commands(&self, _: Uuid) -> Result<u64, EndpointRepositoryError> {
            Err(endpoint_unavailable())
        }
        async fn complete_command(
            &self,
            _: Uuid,
            _: Uuid,
            _: CommandStatus,
            _: Option<&Value>,
            _: chrono::DateTime<chrono::Utc>,
        ) -> Result<CommandCompletion, EndpointRepositoryError> {
            Err(endpoint_unavailable())
        }
        async fn poll_control(
            &self,
            _: Uuid,
            _: chrono::DateTime<chrono::Utc>,
        ) -> Result<Option<EndpointControl>, EndpointRepositoryError> {
            Err(endpoint_unavailable())
        }
    }

    #[derive(Default)]
    struct FakeConfigurationRepository {
        state: Mutex<FakeConfigurationState>,
    }

    #[derive(Default)]
    struct FakeConfigurationState {
        global: Option<GlobalConfig>,
        templates: Vec<ConfigTemplate>,
        platforms: Vec<PlatformConfigOverride>,
        rooms: Vec<RoomConfigOverride>,
        schedules: Vec<RecordingSchedule>,
        proxies: Vec<SavedProxy>,
        accounts: Vec<PlatformAccount>,
    }

    #[async_trait]
    impl ConfigurationRepository for FakeConfigurationRepository {
        async fn get_global_config(&self) -> Result<Option<GlobalConfig>, RepositoryError> {
            Ok(self.state.lock().unwrap().global.clone())
        }

        async fn save_global_config(&self, config: &GlobalConfig) -> Result<(), RepositoryError> {
            self.state.lock().unwrap().global = Some(config.clone());
            Ok(())
        }

        async fn list_templates(&self) -> Result<Vec<ConfigTemplate>, RepositoryError> {
            Ok(self.state.lock().unwrap().templates.clone())
        }

        async fn find_template(&self, id: Uuid) -> Result<Option<ConfigTemplate>, RepositoryError> {
            Ok(self
                .state
                .lock()
                .unwrap()
                .templates
                .iter()
                .find(|item| item.id == id)
                .cloned())
        }

        async fn insert_template(&self, template: &ConfigTemplate) -> Result<(), RepositoryError> {
            let mut state = self.state.lock().unwrap();
            if state
                .templates
                .iter()
                .any(|item| item.name == template.name)
            {
                return Err(RepositoryError::AlreadyExists);
            }
            state.templates.push(template.clone());
            Ok(())
        }

        async fn update_template(
            &self,
            template: &ConfigTemplate,
        ) -> Result<bool, RepositoryError> {
            let mut state = self.state.lock().unwrap();
            let Some(stored) = state
                .templates
                .iter_mut()
                .find(|item| item.id == template.id)
            else {
                return Ok(false);
            };
            *stored = template.clone();
            Ok(true)
        }

        async fn delete_template(&self, id: Uuid) -> Result<bool, RepositoryError> {
            let mut state = self.state.lock().unwrap();
            let before = state.templates.len();
            state.templates.retain(|item| item.id != id);
            Ok(state.templates.len() != before)
        }

        async fn list_platform_configs(
            &self,
        ) -> Result<Vec<PlatformConfigOverride>, RepositoryError> {
            Ok(self.state.lock().unwrap().platforms.clone())
        }

        async fn find_platform_config(
            &self,
            platform: Platform,
        ) -> Result<Option<PlatformConfigOverride>, RepositoryError> {
            Ok(self
                .state
                .lock()
                .unwrap()
                .platforms
                .iter()
                .find(|item| item.platform == platform)
                .cloned())
        }

        async fn save_platform_config(
            &self,
            config: &PlatformConfigOverride,
        ) -> Result<(), RepositoryError> {
            let mut state = self.state.lock().unwrap();
            if let Some(stored) = state
                .platforms
                .iter_mut()
                .find(|item| item.platform == config.platform)
            {
                *stored = config.clone();
            } else {
                state.platforms.push(config.clone());
            }
            Ok(())
        }

        async fn delete_platform_config(
            &self,
            platform: Platform,
        ) -> Result<bool, RepositoryError> {
            let mut state = self.state.lock().unwrap();
            let before = state.platforms.len();
            state.platforms.retain(|item| item.platform != platform);
            Ok(state.platforms.len() != before)
        }

        async fn list_room_configs(&self) -> Result<Vec<RoomConfigOverride>, RepositoryError> {
            Ok(self.state.lock().unwrap().rooms.clone())
        }

        async fn find_room_config(
            &self,
            room_id: Uuid,
        ) -> Result<Option<RoomConfigOverride>, RepositoryError> {
            Ok(self
                .state
                .lock()
                .unwrap()
                .rooms
                .iter()
                .find(|item| item.room_id == room_id)
                .cloned())
        }

        async fn save_room_config(
            &self,
            config: &RoomConfigOverride,
        ) -> Result<(), RepositoryError> {
            let mut state = self.state.lock().unwrap();
            if let Some(stored) = state
                .rooms
                .iter_mut()
                .find(|item| item.room_id == config.room_id)
            {
                *stored = config.clone();
            } else {
                state.rooms.push(config.clone());
            }
            Ok(())
        }

        async fn delete_room_config(&self, room_id: Uuid) -> Result<bool, RepositoryError> {
            let mut state = self.state.lock().unwrap();
            let before = state.rooms.len();
            state.rooms.retain(|item| item.room_id != room_id);
            Ok(state.rooms.len() != before)
        }

        async fn list_schedules(&self) -> Result<Vec<RecordingSchedule>, RepositoryError> {
            Ok(self.state.lock().unwrap().schedules.clone())
        }

        async fn find_schedule(
            &self,
            id: Uuid,
        ) -> Result<Option<RecordingSchedule>, RepositoryError> {
            Ok(self
                .state
                .lock()
                .unwrap()
                .schedules
                .iter()
                .find(|item| item.id == id)
                .cloned())
        }

        async fn insert_schedule(
            &self,
            schedule: &RecordingSchedule,
        ) -> Result<(), RepositoryError> {
            self.state.lock().unwrap().schedules.push(schedule.clone());
            Ok(())
        }

        async fn update_schedule(
            &self,
            schedule: &RecordingSchedule,
        ) -> Result<bool, RepositoryError> {
            let mut state = self.state.lock().unwrap();
            let Some(stored) = state
                .schedules
                .iter_mut()
                .find(|item| item.id == schedule.id)
            else {
                return Ok(false);
            };
            *stored = schedule.clone();
            Ok(true)
        }

        async fn delete_schedule(&self, id: Uuid) -> Result<bool, RepositoryError> {
            let mut state = self.state.lock().unwrap();
            let before = state.schedules.len();
            state.schedules.retain(|item| item.id != id);
            Ok(state.schedules.len() != before)
        }

        async fn list_proxies(&self) -> Result<Vec<SavedProxy>, RepositoryError> {
            Ok(self.state.lock().unwrap().proxies.clone())
        }

        async fn find_proxy(&self, id: Uuid) -> Result<Option<SavedProxy>, RepositoryError> {
            Ok(self
                .state
                .lock()
                .unwrap()
                .proxies
                .iter()
                .find(|item| item.id == id)
                .cloned())
        }

        async fn insert_proxy(&self, proxy: &SavedProxy) -> Result<(), RepositoryError> {
            let mut state = self.state.lock().unwrap();
            if state.proxies.iter().any(|item| item.name == proxy.name) {
                return Err(RepositoryError::AlreadyExists);
            }
            state.proxies.push(proxy.clone());
            Ok(())
        }

        async fn update_proxy(&self, proxy: &SavedProxy) -> Result<bool, RepositoryError> {
            let mut state = self.state.lock().unwrap();
            let Some(stored) = state.proxies.iter_mut().find(|item| item.id == proxy.id) else {
                return Ok(false);
            };
            *stored = proxy.clone();
            Ok(true)
        }

        async fn delete_proxy(&self, id: Uuid) -> Result<bool, RepositoryError> {
            let mut state = self.state.lock().unwrap();
            let before = state.proxies.len();
            state.proxies.retain(|item| item.id != id);
            Ok(state.proxies.len() != before)
        }

        async fn list_accounts(&self) -> Result<Vec<PlatformAccount>, RepositoryError> {
            Ok(self.state.lock().unwrap().accounts.clone())
        }

        async fn list_accounts_for_platform(
            &self,
            platform: Platform,
        ) -> Result<Vec<PlatformAccount>, RepositoryError> {
            Ok(self
                .state
                .lock()
                .unwrap()
                .accounts
                .iter()
                .filter(|item| item.platform == platform)
                .cloned()
                .collect())
        }

        async fn find_account(&self, id: Uuid) -> Result<Option<PlatformAccount>, RepositoryError> {
            Ok(self
                .state
                .lock()
                .unwrap()
                .accounts
                .iter()
                .find(|item| item.id == id)
                .cloned())
        }

        async fn insert_account(&self, account: &PlatformAccount) -> Result<(), RepositoryError> {
            self.state.lock().unwrap().accounts.push(account.clone());
            Ok(())
        }

        async fn update_account(&self, account: &PlatformAccount) -> Result<bool, RepositoryError> {
            let mut state = self.state.lock().unwrap();
            let Some(stored) = state.accounts.iter_mut().find(|item| item.id == account.id) else {
                return Ok(false);
            };
            *stored = account.clone();
            Ok(true)
        }

        async fn delete_account(&self, id: Uuid) -> Result<bool, RepositoryError> {
            let mut state = self.state.lock().unwrap();
            let before = state.accounts.len();
            state.accounts.retain(|item| item.id != id);
            Ok(state.accounts.len() != before)
        }
    }

    #[derive(Default)]
    struct FakeNotificationRepository {
        state: Mutex<FakeNotificationState>,
    }

    #[derive(Default)]
    struct FakeNotificationState {
        channels: Vec<NotificationChannel>,
        events: Vec<NotificationEvent>,
        deliveries: Vec<DeliveryAttempt>,
        stats: NotificationStats,
    }

    #[async_trait]
    impl NotificationRepository for FakeNotificationRepository {
        async fn list_channels(&self) -> Result<Vec<NotificationChannel>, RepositoryError> {
            Ok(self.state.lock().unwrap().channels.clone())
        }

        async fn find_channel(
            &self,
            id: Uuid,
        ) -> Result<Option<NotificationChannel>, RepositoryError> {
            Ok(self
                .state
                .lock()
                .unwrap()
                .channels
                .iter()
                .find(|item| item.id == id)
                .cloned())
        }

        async fn upsert_channel(
            &self,
            channel: &NotificationChannel,
        ) -> Result<(), RepositoryError> {
            let mut state = self.state.lock().unwrap();
            if let Some(stored) = state.channels.iter_mut().find(|item| item.id == channel.id) {
                *stored = channel.clone();
            } else {
                state.channels.push(channel.clone());
            }
            Ok(())
        }

        async fn delete_channel(&self, id: Uuid) -> Result<bool, RepositoryError> {
            let mut state = self.state.lock().unwrap();
            let before = state.channels.len();
            state.channels.retain(|item| item.id != id);
            Ok(state.channels.len() != before)
        }

        async fn insert_event(&self, event: &NotificationEvent) -> Result<(), RepositoryError> {
            self.state.lock().unwrap().events.push(event.clone());
            Ok(())
        }

        async fn find_event(&self, id: Uuid) -> Result<Option<NotificationEvent>, RepositoryError> {
            Ok(self
                .state
                .lock()
                .unwrap()
                .events
                .iter()
                .find(|item| item.id == id)
                .cloned())
        }

        async fn list_events(
            &self,
            limit: u32,
            offset: u64,
        ) -> Result<Vec<NotificationEvent>, RepositoryError> {
            let mut events = self.state.lock().unwrap().events.clone();
            events.sort_by_key(|event| std::cmp::Reverse((event.occurred_at, event.id)));
            Ok(events
                .into_iter()
                .skip(offset as usize)
                .take(limit as usize)
                .collect())
        }

        async fn count_events(&self) -> Result<u64, RepositoryError> {
            Ok(self.state.lock().unwrap().events.len() as u64)
        }

        async fn insert_delivery(&self, delivery: &DeliveryAttempt) -> Result<(), RepositoryError> {
            self.state.lock().unwrap().deliveries.push(delivery.clone());
            Ok(())
        }

        async fn update_delivery(&self, delivery: &DeliveryAttempt) -> Result<(), RepositoryError> {
            let mut state = self.state.lock().unwrap();
            let Some(stored) = state
                .deliveries
                .iter_mut()
                .find(|item| item.id == delivery.id)
            else {
                return Err(RepositoryError::InvalidData(
                    "notification delivery does not exist".to_string(),
                ));
            };
            *stored = delivery.clone();
            Ok(())
        }

        async fn list_due_deliveries(
            &self,
            now: chrono::DateTime<chrono::Utc>,
            limit: u32,
        ) -> Result<Vec<DeliveryAttempt>, RepositoryError> {
            let state = self.state.lock().unwrap();
            Ok(state
                .deliveries
                .iter()
                .filter(|delivery| {
                    delivery.status == insight_domain::notification::DeliveryStatus::Pending
                        && delivery.next_attempt_at.is_some_and(|next| next <= now)
                })
                .take(limit as usize)
                .cloned()
                .collect())
        }

        async fn list_deliveries(
            &self,
            event_id: Option<Uuid>,
            limit: u32,
            offset: u64,
        ) -> Result<Vec<DeliveryAttempt>, RepositoryError> {
            let mut deliveries: Vec<DeliveryAttempt> = self
                .state
                .lock()
                .unwrap()
                .deliveries
                .iter()
                .filter(|delivery| event_id.is_none_or(|id| delivery.event_id == id))
                .cloned()
                .collect();
            deliveries
                .sort_by_key(|delivery| std::cmp::Reverse((delivery.created_at, delivery.id)));
            Ok(deliveries
                .into_iter()
                .skip(offset as usize)
                .take(limit as usize)
                .collect())
        }

        async fn count_deliveries(&self, event_id: Option<Uuid>) -> Result<u64, RepositoryError> {
            Ok(self
                .state
                .lock()
                .unwrap()
                .deliveries
                .iter()
                .filter(|delivery| event_id.is_none_or(|id| delivery.event_id == id))
                .count() as u64)
        }

        async fn load_stats(&self) -> Result<NotificationStats, RepositoryError> {
            Ok(self.state.lock().unwrap().stats)
        }

        async fn add_stats(&self, delta: &NotificationStats) -> Result<(), RepositoryError> {
            self.state.lock().unwrap().stats.accumulate(delta);
            Ok(())
        }
    }

    struct NoopChannelSender;

    #[async_trait]
    impl ChannelSender for NoopChannelSender {
        async fn send(
            &self,
            _channel: &NotificationChannel,
            _event: &NotificationEvent,
            _language: NotificationLanguage,
        ) -> Result<(), String> {
            Ok(())
        }
    }

    #[derive(Default)]
    struct FakeWorkflowRepository {
        state: Mutex<FakeWorkflowState>,
    }

    #[derive(Default)]
    struct FakeEngineConfigRepository {
        records: std::sync::Mutex<Vec<EngineConfigRecord>>,
    }

    #[async_trait]
    impl EngineConfigRepository for FakeEngineConfigRepository {
        async fn insert(&self, record: &EngineConfigRecord) -> Result<(), RepositoryError> {
            let mut records = self.records.lock().unwrap();
            if records.iter().any(|item| item.scope == record.scope) {
                return Err(RepositoryError::AlreadyExists);
            }
            records.push(record.clone());
            Ok(())
        }

        async fn update(&self, record: &EngineConfigRecord) -> Result<bool, RepositoryError> {
            let mut records = self.records.lock().unwrap();
            let Some(existing) = records.iter_mut().find(|item| item.id == record.id) else {
                return Ok(false);
            };
            *existing = record.clone();
            Ok(true)
        }

        async fn delete(&self, id: Uuid) -> Result<bool, RepositoryError> {
            let mut records = self.records.lock().unwrap();
            let before = records.len();
            records.retain(|item| item.id != id);
            Ok(records.len() != before)
        }

        async fn find(&self, id: Uuid) -> Result<Option<EngineConfigRecord>, RepositoryError> {
            Ok(self
                .records
                .lock()
                .unwrap()
                .iter()
                .find(|item| item.id == id)
                .cloned())
        }

        async fn find_by_scope(
            &self,
            scope: &EngineScope,
        ) -> Result<Option<EngineConfigRecord>, RepositoryError> {
            Ok(self
                .records
                .lock()
                .unwrap()
                .iter()
                .find(|item| &item.scope == scope)
                .cloned())
        }

        async fn list(
            &self,
            limit: u32,
            offset: u64,
        ) -> Result<Vec<EngineConfigRecord>, RepositoryError> {
            Ok(self
                .records
                .lock()
                .unwrap()
                .iter()
                .rev()
                .skip(offset as usize)
                .take(limit as usize)
                .cloned()
                .collect())
        }
    }

    #[derive(Default)]
    struct FakeDirectDownloadRepository {
        jobs: std::sync::Mutex<Vec<DirectDownloadJob>>,
    }

    #[async_trait]
    impl DirectDownloadRepository for FakeDirectDownloadRepository {
        async fn insert(&self, job: &DirectDownloadJob) -> Result<(), RepositoryError> {
            self.jobs.lock().unwrap().push(job.clone());
            Ok(())
        }

        async fn update(&self, job: &DirectDownloadJob) -> Result<bool, RepositoryError> {
            let mut jobs = self.jobs.lock().unwrap();
            let Some(existing) = jobs.iter_mut().find(|item| item.id == job.id) else {
                return Ok(false);
            };
            *existing = job.clone();
            Ok(true)
        }

        async fn find(&self, id: Uuid) -> Result<Option<DirectDownloadJob>, RepositoryError> {
            Ok(self
                .jobs
                .lock()
                .unwrap()
                .iter()
                .find(|item| item.id == id)
                .cloned())
        }

        async fn list(
            &self,
            limit: u32,
            offset: u64,
        ) -> Result<Vec<DirectDownloadJob>, RepositoryError> {
            Ok(self
                .jobs
                .lock()
                .unwrap()
                .iter()
                .rev()
                .skip(offset as usize)
                .take(limit as usize)
                .cloned()
                .collect())
        }

        async fn list_queued(&self, limit: u32) -> Result<Vec<DirectDownloadJob>, RepositoryError> {
            Ok(self
                .jobs
                .lock()
                .unwrap()
                .iter()
                .filter(|item| item.status.is_queued())
                .take(limit as usize)
                .cloned()
                .collect())
        }

        async fn count(&self) -> Result<u64, RepositoryError> {
            Ok(self.jobs.lock().unwrap().len() as u64)
        }
    }

    struct FakeDirectDownloadProbe;

    #[async_trait]
    impl DirectDownloadProbe for FakeDirectDownloadProbe {
        async fn probe(
            &self,
            request: &DirectDownloadProbeRequest,
        ) -> Result<DirectDownloadProbeResult, insight_application::engine::DirectDownloadProbeError>
        {
            Ok(DirectDownloadProbeResult {
                protocol: if request.protocol == Protocol::Auto {
                    Protocol::Hls
                } else {
                    request.protocol
                },
                final_url: request.url.clone(),
                content_type: None,
                content_length: None,
                title: None,
            })
        }
    }

    struct FakeDirectDownloadExecutor;

    #[async_trait]
    impl DirectDownloadExecutor for FakeDirectDownloadExecutor {
        fn supports(&self, engine: EngineKind) -> bool {
            matches!(engine, EngineKind::Mesio | EngineKind::Ffmpeg)
        }

        async fn execute(
            &self,
            _task: DirectDownloadTask,
            _progress: insight_application::engine::DirectDownloadProgressSink,
        ) -> Result<insight_application::engine::DirectDownloadResult, DirectDownloadExecutionError>
        {
            Ok(insight_application::engine::DirectDownloadResult::default())
        }
    }

    #[derive(Default)]
    struct FakeWorkflowState {
        workflows: Vec<WorkflowDefinition>,
        presets: Vec<OperationPreset>,
        recipes: Vec<Recipe>,
        tasks: Vec<WorkflowTask>,
        step_runs: Vec<StepRun>,
    }

    #[async_trait]
    impl WorkflowRepository for FakeWorkflowRepository {
        async fn save_workflow(
            &self,
            workflow: &WorkflowDefinition,
            _now: chrono::DateTime<chrono::Utc>,
        ) -> Result<(), RepositoryError> {
            let mut state = self.state.lock().unwrap();
            if let Some(stored) = state
                .workflows
                .iter_mut()
                .find(|item| item.id == workflow.id)
            {
                *stored = workflow.clone();
            } else {
                state.workflows.push(workflow.clone());
            }
            Ok(())
        }

        async fn find_workflow(
            &self,
            id: Uuid,
        ) -> Result<Option<WorkflowDefinition>, RepositoryError> {
            Ok(self
                .state
                .lock()
                .unwrap()
                .workflows
                .iter()
                .find(|item| item.id == id)
                .cloned())
        }

        async fn list_workflows(
            &self,
            limit: u32,
            offset: u64,
        ) -> Result<Vec<WorkflowDefinition>, RepositoryError> {
            Ok(self
                .state
                .lock()
                .unwrap()
                .workflows
                .iter()
                .skip(offset as usize)
                .take(limit as usize)
                .cloned()
                .collect())
        }

        async fn delete_workflow(&self, id: Uuid) -> Result<bool, RepositoryError> {
            let mut state = self.state.lock().unwrap();
            let before = state.workflows.len();
            state.workflows.retain(|item| item.id != id);
            Ok(state.workflows.len() != before)
        }

        async fn save_preset(&self, preset: &OperationPreset) -> Result<(), RepositoryError> {
            let mut state = self.state.lock().unwrap();
            if let Some(stored) = state.presets.iter_mut().find(|item| item.id == preset.id) {
                *stored = preset.clone();
            } else {
                state.presets.push(preset.clone());
            }
            Ok(())
        }

        async fn find_preset(&self, id: Uuid) -> Result<Option<OperationPreset>, RepositoryError> {
            Ok(self
                .state
                .lock()
                .unwrap()
                .presets
                .iter()
                .find(|item| item.id == id)
                .cloned())
        }

        async fn list_presets(
            &self,
            limit: u32,
            offset: u64,
        ) -> Result<Vec<OperationPreset>, RepositoryError> {
            Ok(self
                .state
                .lock()
                .unwrap()
                .presets
                .iter()
                .skip(offset as usize)
                .take(limit as usize)
                .cloned()
                .collect())
        }

        async fn delete_preset(&self, id: Uuid) -> Result<bool, RepositoryError> {
            let mut state = self.state.lock().unwrap();
            let before = state.presets.len();
            state.presets.retain(|item| item.id != id);
            Ok(state.presets.len() != before)
        }

        async fn save_recipe(&self, recipe: &Recipe) -> Result<(), RepositoryError> {
            let mut state = self.state.lock().unwrap();
            if let Some(stored) = state.recipes.iter_mut().find(|item| item.id == recipe.id) {
                *stored = recipe.clone();
            } else {
                state.recipes.push(recipe.clone());
            }
            Ok(())
        }

        async fn find_recipe(&self, id: Uuid) -> Result<Option<Recipe>, RepositoryError> {
            Ok(self
                .state
                .lock()
                .unwrap()
                .recipes
                .iter()
                .find(|item| item.id == id)
                .cloned())
        }

        async fn list_recipes(
            &self,
            limit: u32,
            offset: u64,
        ) -> Result<Vec<Recipe>, RepositoryError> {
            Ok(self
                .state
                .lock()
                .unwrap()
                .recipes
                .iter()
                .skip(offset as usize)
                .take(limit as usize)
                .cloned()
                .collect())
        }

        async fn delete_recipe(&self, id: Uuid) -> Result<bool, RepositoryError> {
            let mut state = self.state.lock().unwrap();
            let before = state.recipes.len();
            state.recipes.retain(|item| item.id != id);
            Ok(state.recipes.len() != before)
        }

        async fn insert_task(&self, task: &WorkflowTask) -> Result<(), RepositoryError> {
            self.state.lock().unwrap().tasks.push(task.clone());
            Ok(())
        }

        async fn update_task(&self, task: &WorkflowTask) -> Result<(), RepositoryError> {
            let mut state = self.state.lock().unwrap();
            let Some(stored) = state.tasks.iter_mut().find(|item| item.id == task.id) else {
                return Err(RepositoryError::InvalidData(
                    "workflow task does not exist".to_string(),
                ));
            };
            *stored = task.clone();
            Ok(())
        }

        async fn find_task(&self, id: Uuid) -> Result<Option<WorkflowTask>, RepositoryError> {
            Ok(self
                .state
                .lock()
                .unwrap()
                .tasks
                .iter()
                .find(|item| item.id == id)
                .cloned())
        }

        async fn list_tasks(
            &self,
            filter: TaskListFilter,
            limit: u32,
            offset: u64,
        ) -> Result<Vec<WorkflowTask>, RepositoryError> {
            let mut tasks: Vec<WorkflowTask> = self
                .state
                .lock()
                .unwrap()
                .tasks
                .iter()
                .filter(|task| {
                    filter
                        .workflow_id
                        .is_none_or(|id| task.workflow_id == Some(id))
                })
                .filter(|task| filter.status.is_none_or(|status| task.status == status))
                .filter(|task| filter.stage.is_none_or(|stage| task.stage == stage))
                .cloned()
                .collect();
            tasks.sort_by_key(|task| std::cmp::Reverse((task.created_at, task.id)));
            Ok(tasks
                .into_iter()
                .skip(offset as usize)
                .take(limit as usize)
                .collect())
        }

        async fn count_tasks(&self, filter: TaskListFilter) -> Result<u64, RepositoryError> {
            Ok(self
                .state
                .lock()
                .unwrap()
                .tasks
                .iter()
                .filter(|task| {
                    filter
                        .workflow_id
                        .is_none_or(|id| task.workflow_id == Some(id))
                })
                .filter(|task| filter.status.is_none_or(|status| task.status == status))
                .filter(|task| filter.stage.is_none_or(|stage| task.stage == stage))
                .count() as u64)
        }

        async fn insert_step_run(&self, run: &StepRun) -> Result<(), RepositoryError> {
            self.state.lock().unwrap().step_runs.push(run.clone());
            Ok(())
        }

        async fn update_step_run(&self, run: &StepRun) -> Result<(), RepositoryError> {
            let mut state = self.state.lock().unwrap();
            let Some(stored) = state.step_runs.iter_mut().find(|item| item.id == run.id) else {
                return Err(RepositoryError::InvalidData(
                    "workflow step run does not exist".to_string(),
                ));
            };
            *stored = run.clone();
            Ok(())
        }

        async fn list_step_runs(&self, task_id: Uuid) -> Result<Vec<StepRun>, RepositoryError> {
            Ok(self
                .state
                .lock()
                .unwrap()
                .step_runs
                .iter()
                .filter(|run| run.task_id == task_id)
                .cloned()
                .collect())
        }
    }

    struct NoopStepProcessor;

    #[async_trait]
    impl StepProcessor for NoopStepProcessor {
        async fn process(
            &self,
            request: &ProcessRequest,
            _context: &ProcessContext,
        ) -> Result<ProcessOutcome, ProcessError> {
            Ok(ProcessOutcome::passthrough(&request.inputs))
        }
    }

    fn test_app() -> Router {
        test_app_with_services().0
    }

    fn test_app_with_services() -> (Router, TestHandles) {
        test_app_with_optional_analytics(false)
    }

    fn test_app_with_analytics_services() -> (Router, TestHandles) {
        test_app_with_optional_analytics(true)
    }

    fn test_app_with_optional_analytics(with_analytics: bool) -> (Router, TestHandles) {
        test_app_with_optional_operations(with_analytics, None, None, None)
    }

    fn test_app_with_operations(operations: Arc<EventOperationsService>) -> (Router, TestHandles) {
        test_app_with_optional_operations(false, Some(operations), None, None)
    }

    fn test_app_with_host_live(host_live: Arc<dyn HostLiveRepository>) -> (Router, TestHandles) {
        test_app_with_optional_operations(false, None, Some(host_live), None)
    }

    fn test_app_with_auth(auth: Arc<AuthState>) -> Router {
        test_app_with_optional_operations(false, None, None, Some(auth)).0
    }

    fn test_app_with_optional_operations(
        with_analytics: bool,
        operations: Option<Arc<EventOperationsService>>,
        host_live_repository: Option<Arc<dyn HostLiveRepository>>,
        auth: Option<Arc<AuthState>>,
    ) -> (Router, TestHandles) {
        let repository: Arc<dyn RoomRepository> = Arc::new(FakeRoomRepository::default());
        let rooms = Arc::new(RoomService::new(repository));
        let monitoring_store = Arc::new(FakeMonitoringRepository::default());
        let monitoring = Arc::new(MonitoringQueryService::new(
            rooms.clone(),
            monitoring_store.clone(),
            monitoring_store.clone(),
        ));
        let recording_store = Arc::new(FakeRecordingRepository::default());
        let spool_root =
            std::env::temp_dir().join(format!("insight-control-test-{}", Uuid::now_v7()));
        let recording_read: Arc<dyn RecordingReadRepository> = recording_store.clone();
        let recording_write: Arc<dyn RecordingRepository> = recording_store.clone();
        let recording_storage: Arc<dyn RecordingStorage> = recording_store.clone();
        let storage_registry = Arc::new(StorageRegistry::fixed(
            recording_storage.clone(),
            "test-bucket",
        ));
        let storage_settings = Arc::new(StorageSettingsService::new(
            Arc::new(FakeStorageSettingsRepository::default()),
            Arc::new(FakeRecordingStorageFactory(recording_storage.clone())),
            StorageSettings::default(),
            true,
        ));
        let recording = Arc::new(RecordingQueryService::new(
            rooms.clone(),
            recording_read.clone(),
            recording_write,
            storage_registry.clone(),
            spool_root.clone(),
            1,
        ));
        let danmaku_store = Arc::new(FakeDanmakuRepository::default());
        let danmaku_read: Arc<dyn DanmakuReadRepository> = danmaku_store.clone();
        let danmaku_export = Arc::new(DanmakuXmlExporter::new(danmaku_read.clone()));
        let danmaku_statistics = Arc::new(DanmakuStatisticsService::new(danmaku_read.clone()));
        let danmaku_queries = Arc::new(DanmakuQueryService::new(rooms.clone(), danmaku_read));
        let danmaku_hub = Arc::new(DanmakuHub::new(32));
        let analytics_store = with_analytics.then(|| Arc::new(FakeAnalyticsRepository::default()));
        let analytics = if let Some(analytics_store) = &analytics_store {
            let analysis_repository: Arc<dyn AnalysisRepository> = analytics_store.clone();
            let host_face_repository: Arc<dyn HostFaceRepository> = analytics_store.clone();
            Some(Arc::new(VideoAnalysisService::new(
                rooms.clone(),
                recording_read,
                storage_registry,
                analysis_repository,
                host_face_repository,
                Arc::new(FakeFrameExtractor),
                Arc::new(FakeVision::new()),
                VideoAnalysisOptions {
                    frame_interval_secs: 10,
                    max_frames_per_segment: 12,
                    face_similarity_threshold: 0.45,
                },
            )))
        } else {
            None
        };
        let host_live = host_live_repository
            .map(|repository| Arc::new(HostLiveQueryService::new(rooms.clone(), repository)));
        let live_stream_provider = Arc::new(FakeLiveStreamProvider::default());
        let live_stream = Arc::new(LiveStreamService::new(
            rooms.clone(),
            live_stream_provider.clone(),
        ));
        let endpoint = Arc::new(EndpointService::new(
            Arc::new(FakeEndpointRepository),
            Arc::new(FakeEmployeeDirectory),
            EndpointSettings::default(),
        ));
        let configuration = Arc::new(ConfigurationService::new(Arc::new(
            FakeConfigurationRepository::default(),
        )));
        let notifications = Arc::new(NotificationService::new(
            Arc::new(FakeNotificationRepository::default()),
            Arc::new(NoopChannelSender),
            NotificationDispatchConfig::default(),
        ));
        let workflows = Arc::new(WorkflowService::new(
            Arc::new(FakeWorkflowRepository::default()),
            Arc::new(NoopStepProcessor),
        ));
        let workflow_queue = Arc::new(TaskQueue::new(workflows.clone(), 2));
        let engine_configs = Arc::new(EngineConfigService::new(Arc::new(
            FakeEngineConfigRepository::default(),
        )));
        let direct_downloads = Arc::new(DirectDownloadService::new(
            Arc::new(FakeDirectDownloadRepository::default()),
            Arc::new(FakeDirectDownloadProbe),
            Arc::new(FakeDirectDownloadExecutor),
            DirectDownloadServiceConfig::new(spool_root.clone(), EngineConfig::default()),
        ));
        let state = AppState {
            rooms,
            monitoring,
            recording,
            live_stream,
            danmaku_queries,
            auth: auth.unwrap_or_else(|| Arc::new(AuthState::test_state())),
            danmaku_hub: danmaku_hub.clone(),
            analytics,
            host_live,
            operations,
            storage_settings,
            endpoint,
            configuration,
            notifications,
            workflows,
            workflow_queue,
            danmaku_export,
            danmaku_statistics,
            engine_configs,
            direct_downloads,
        };
        let session_routes = Router::new()
            .route("/__test/session/user", axum::routing::get(login_as_user))
            .route("/__test/session/admin", axum::routing::get(login_as_admin));
        let app = with_session_management(
            router(state).merge(session_routes),
            MemoryStore::default(),
            &SessionSettings {
                cookie_secure: false,
                cookie_domain: "insight.test".to_string(),
                ..SessionSettings::default()
            },
        );
        (
            app,
            TestHandles {
                monitoring: monitoring_store,
                hub: danmaku_hub,
                recording: recording_store,
                danmaku: danmaku_store,
                spool_root,
                analytics: analytics_store,
                live_stream: live_stream_provider,
            },
        )
    }

    async fn send(app: &Router, request: Request<Body>) -> Response {
        app.clone().oneshot(request).await.expect("router responds")
    }

    async fn login_cookie(app: &Router, user_type: &str) -> String {
        let response = send(
            app,
            Request::builder()
                .uri(format!("/__test/session/{user_type}"))
                .body(Body::empty())
                .expect("valid request"),
        )
        .await;
        assert_eq!(response.status(), StatusCode::NO_CONTENT);
        response
            .headers()
            .get(header::SET_COOKIE)
            .expect("session cookie is set")
            .to_str()
            .expect("cookie header is ASCII")
            .split(';')
            .next()
            .expect("cookie has a name-value part")
            .to_string()
    }

    fn room_request(method: Method, uri: &str, cookie: &str, body: Option<Value>) -> Request<Body> {
        let mut builder = Request::builder()
            .method(method)
            .uri(uri)
            .header(header::COOKIE, cookie);
        if body.is_some() {
            builder = builder.header(header::CONTENT_TYPE, "application/json");
        }
        builder
            .body(body.map_or_else(Body::empty, |value| Body::from(value.to_string())))
            .expect("valid request")
    }

    fn session_cookies(response: &Response) -> Vec<Cookie<'static>> {
        response
            .headers()
            .get_all(header::SET_COOKIE)
            .iter()
            .filter_map(|value| value.to_str().ok())
            .filter_map(|value| Cookie::parse_encoded(value.to_owned()).ok())
            .filter(|cookie| cookie.name() == "insight_session")
            .collect()
    }

    fn assert_clears_shared_and_host_only_session_cookies(response: &Response) {
        let cookies = session_cookies(response);
        assert_eq!(
            cookies.len(),
            2,
            "both the shared parent-domain and legacy host-only cookies must be expired"
        );
        let parent = cookies
            .iter()
            .find(|cookie| cookie.domain() == Some("insight.test"))
            .expect("the shared parent-domain cookie is expired");
        let host_only = cookies
            .iter()
            .find(|cookie| cookie.domain().is_none())
            .expect("the host-only cookie is expired");
        for cookie in [parent, host_only] {
            assert_eq!(cookie.path(), Some("/"));
            assert_eq!(cookie.max_age(), Some(Duration::ZERO));
        }
    }

    async fn response_json(response: Response) -> Value {
        let bytes = to_bytes(response.into_body(), usize::MAX)
            .await
            .expect("response body is readable");
        serde_json::from_slice(&bytes).expect("response is JSON")
    }

    #[tokio::test]
    async fn health_is_mounted_under_the_api_prefix() {
        let app = test_app();
        let response = send(
            &app,
            Request::builder()
                .uri(format!("{API_PREFIX}/health"))
                .body(Body::empty())
                .unwrap(),
        )
        .await;
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(response_json(response).await["status"], "ok");

        let missing = send(
            &app,
            Request::builder()
                .uri("/health")
                .body(Body::empty())
                .unwrap(),
        )
        .await;
        assert_eq!(missing.status(), StatusCode::NOT_FOUND);
        assert_eq!(response_json(missing).await["code"], "ROUTE_NOT_FOUND");
    }

    #[tokio::test]
    async fn admin_can_manage_rooms_end_to_end() {
        let app = test_app();
        let cookie = login_cookie(&app, "admin").await;
        let rooms_uri = format!("{API_PREFIX}/rooms");
        let create = send(
            &app,
            room_request(
                Method::POST,
                &rooms_uri,
                &cookie,
                Some(json!({
                    "platform": "douyin",
                    "platformRoomId": "123",
                    "displayName": " Test ",
                    "roomUrl": "https://live.douyin.com/123",
                    "pollIntervalSecs": 30
                })),
            ),
        )
        .await;
        assert_eq!(create.status(), StatusCode::CREATED);
        let location = create
            .headers()
            .get(header::LOCATION)
            .expect("created room includes Location")
            .to_str()
            .expect("Location is ASCII")
            .to_string();
        let created = response_json(create).await;
        let id = created["id"]
            .as_str()
            .expect("room id is a string")
            .to_string();
        assert_eq!(location, format!("{API_PREFIX}/rooms/{id}"));
        assert_eq!(created["displayName"], "Test");
        assert_eq!(created["enabled"], true);

        let listed = send(
            &app,
            room_request(
                Method::GET,
                &format!("{rooms_uri}?page=1&size=10"),
                &cookie,
                None,
            ),
        )
        .await;
        assert_eq!(listed.status(), StatusCode::OK);
        let listed = response_json(listed).await;
        assert_eq!(listed["total"], 1);
        assert_eq!(listed["page"], 1);
        assert_eq!(listed["size"], 10);
        assert_eq!(listed["items"].as_array().unwrap().len(), 1);

        let room_uri = format!("{API_PREFIX}/rooms/{id}");
        let read = send(&app, room_request(Method::GET, &room_uri, &cookie, None)).await;
        assert_eq!(read.status(), StatusCode::OK);
        assert_eq!(response_json(read).await["id"], id);

        let updated = send(
            &app,
            room_request(
                Method::PUT,
                &room_uri,
                &cookie,
                Some(json!({
                    "displayName": "Updated",
                    "roomUrl": null,
                    "enabled": false,
                    "pollIntervalSecs": 60
                })),
            ),
        )
        .await;
        assert_eq!(updated.status(), StatusCode::OK);
        let updated = response_json(updated).await;
        assert_eq!(updated["displayName"], "Updated");
        assert_eq!(updated["enabled"], false);
        assert_eq!(updated["pollIntervalSecs"], 60);

        let deleted = send(&app, room_request(Method::DELETE, &room_uri, &cookie, None)).await;
        assert_eq!(deleted.status(), StatusCode::NO_CONTENT);
        let missing = send(&app, room_request(Method::GET, &room_uri, &cookie, None)).await;
        assert_eq!(missing.status(), StatusCode::NOT_FOUND);
        assert_eq!(response_json(missing).await["code"], "ROOM_NOT_FOUND");
    }

    #[tokio::test]
    async fn room_routes_require_authentication_and_admin_role() {
        let app = test_app();
        let rooms_uri = format!("{API_PREFIX}/rooms");
        let unauthorized = send(
            &app,
            Request::builder()
                .uri(&rooms_uri)
                .body(Body::empty())
                .unwrap(),
        )
        .await;
        assert_eq!(unauthorized.status(), StatusCode::UNAUTHORIZED);
        assert_eq!(
            unauthorized.headers().get(header::CONTENT_TYPE).unwrap(),
            "application/problem+json"
        );
        let body = response_json(unauthorized).await;
        assert_eq!(body["code"], "AUTHENTICATION_REQUIRED");
        assert!(body["traceId"].as_str().is_some_and(|id| !id.is_empty()));

        let user_cookie = login_cookie(&app, "user").await;
        let forbidden = send(
            &app,
            room_request(Method::GET, &rooms_uri, &user_cookie, None),
        )
        .await;
        assert_eq!(forbidden.status(), StatusCode::FORBIDDEN);
        assert_eq!(response_json(forbidden).await["code"], "ADMIN_REQUIRED");

        let logout = send(
            &app,
            Request::builder()
                .method(Method::POST)
                .uri(format!("{API_PREFIX}/auth/logout"))
                .header(header::COOKIE, &user_cookie)
                .body(Body::empty())
                .unwrap(),
        )
        .await;
        assert_eq!(logout.status(), StatusCode::OK);
        let logout_body = response_json(logout).await;
        let logout_url = openidconnect::url::Url::parse(
            logout_body["logoutUrl"]
                .as_str()
                .expect("logout returns a URL"),
        )
        .expect("logout URL is valid");
        assert_eq!(
            logout_url.as_str().split('?').next(),
            Some("https://brainid.test/connect/logout")
        );
        let logout_query: std::collections::HashMap<_, _> = logout_url.query_pairs().collect();
        assert_eq!(
            logout_query
                .get("id_token_hint")
                .map(|value| value.as_ref()),
            Some("test-id-token")
        );
        assert_eq!(
            logout_query.get("client_id").map(|value| value.as_ref()),
            Some("insight")
        );
        assert_eq!(
            logout_query
                .get("post_logout_redirect_uri")
                .map(|value| value.as_ref()),
            Some("https://insight.test/")
        );
        let after_logout = send(
            &app,
            Request::builder()
                .uri(format!("{API_PREFIX}/auth/me"))
                .header(header::COOKIE, &user_cookie)
                .body(Body::empty())
                .unwrap(),
        )
        .await;
        assert_eq!(after_logout.status(), StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    async fn logout_clears_host_only_and_parent_domain_session_cookies() {
        let app = test_app();
        let first = login_cookie(&app, "admin").await;
        let second = login_cookie(&app, "admin").await;
        let both = format!("{first}; {second}");

        let logout = send(
            &app,
            Request::builder()
                .method(Method::POST)
                .uri(format!("{API_PREFIX}/auth/logout"))
                .header(header::COOKIE, both)
                .body(Body::empty())
                .unwrap(),
        )
        .await;

        assert_eq!(logout.status(), StatusCode::OK);
        assert_clears_shared_and_host_only_session_cookies(&logout);
        let rooms_uri = format!("{API_PREFIX}/rooms");
        for cookie in [first, second] {
            let rejected = send(&app, room_request(Method::GET, &rooms_uri, &cookie, None)).await;
            assert_eq!(
                rejected.status(),
                StatusCode::UNAUTHORIZED,
                "every duplicate session must be revoked, not only the selected cookie"
            );
        }
    }

    #[tokio::test]
    async fn host_only_session_configuration_keeps_one_session_cookie() {
        let settings = SessionSettings {
            cookie_secure: false,
            ..SessionSettings::default()
        };
        let app = with_session_management(
            Router::new().route("/__test/session/admin", axum::routing::get(login_as_admin)),
            MemoryStore::default(),
            &settings,
        );

        let response = send(
            &app,
            Request::builder()
                .uri("/__test/session/admin")
                .body(Body::empty())
                .unwrap(),
        )
        .await;

        assert_eq!(response.status(), StatusCode::NO_CONTENT);
        let cookies = session_cookies(&response);
        assert_eq!(cookies.len(), 1);
        assert!(cookies[0].domain().is_none());
        assert_ne!(cookies[0].max_age(), Some(Duration::ZERO));
    }

    #[tokio::test]
    async fn auth_me_returns_identity_when_brainid_confirms_the_access_token() {
        use wiremock::matchers::{body_string_contains, method, path};
        use wiremock::{Mock, MockServer, ResponseTemplate};

        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/connect/insight/introspect"))
            .and(body_string_contains("test-access-token"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({"active": true})))
            .expect(1)
            .mount(&server)
            .await;
        let app = test_app_with_auth(Arc::new(AuthState::test_state_with_endpoints(
            &format!("{}/connect/insight/introspect", server.uri()),
            &format!("{}/connect/insight/token", server.uri()),
        )));
        let cookie = login_cookie(&app, "admin").await;

        let me = send(
            &app,
            Request::builder()
                .uri(format!("{API_PREFIX}/auth/me"))
                .header(header::COOKIE, &cookie)
                .body(Body::empty())
                .unwrap(),
        )
        .await;

        assert_eq!(me.status(), StatusCode::OK);
        let body = response_json(me).await;
        assert_eq!(body["subject"], "subject-1");
        assert_eq!(body["userType"], "admin");
        server.verify().await;
    }

    #[tokio::test]
    async fn auth_me_clears_the_session_after_brainid_revokes_its_tokens() {
        use wiremock::matchers::{body_string_contains, method, path};
        use wiremock::{Mock, MockServer, ResponseTemplate};

        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/connect/insight/introspect"))
            .and(body_string_contains("test-access-token"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({"active": false})))
            .expect(1)
            .mount(&server)
            .await;
        Mock::given(method("POST"))
            .and(path("/connect/insight/token"))
            .and(body_string_contains("test-refresh-token"))
            .respond_with(ResponseTemplate::new(400).set_body_json(json!({
                "error": "invalid_grant"
            })))
            .expect(1)
            .mount(&server)
            .await;
        let app = test_app_with_auth(Arc::new(AuthState::test_state_with_endpoints(
            &format!("{}/connect/insight/introspect", server.uri()),
            &format!("{}/connect/insight/token", server.uri()),
        )));
        let old_cookie = login_cookie(&app, "admin").await;
        let cookie = login_cookie(&app, "admin").await;
        let both = format!("{old_cookie}; {cookie}");

        let me = send(
            &app,
            Request::builder()
                .uri(format!("{API_PREFIX}/auth/me"))
                .header(header::COOKIE, both)
                .body(Body::empty())
                .unwrap(),
        )
        .await;

        assert_eq!(me.status(), StatusCode::UNAUTHORIZED);
        assert_clears_shared_and_host_only_session_cookies(&me);
        assert_eq!(response_json(me).await["code"], "AUTHENTICATION_REQUIRED");
        let rooms_uri = format!("{API_PREFIX}/rooms");
        for cookie in [old_cookie, cookie] {
            let after_logout =
                send(&app, room_request(Method::GET, &rooms_uri, &cookie, None)).await;
            assert_eq!(after_logout.status(), StatusCode::UNAUTHORIZED);
        }
        server.verify().await;
    }

    #[tokio::test]
    async fn logout_notification_route_verifies_brainid_jwt_and_revokes_sessions() {
        use crate::auth::test_support;
        use wiremock::matchers::{method, path};
        use wiremock::{Mock, MockServer, ResponseTemplate};

        #[derive(Default)]
        struct RecordingLogoutSessions {
            revoked: Mutex<Vec<(String, String, String)>>,
        }

        #[async_trait]
        impl insight_domain::ports::BrainIdSessionLinkRepository for RecordingLogoutSessions {
            async fn link_session(
                &self,
                _: &str,
                _: &str,
                _: &str,
            ) -> Result<(), insight_domain::ports::RepositoryError> {
                Ok(())
            }

            async fn revoke_sessions(
                &self,
                brainid_sid: &str,
                notification_id: &str,
                subject: &str,
            ) -> Result<u64, insight_domain::ports::RepositoryError> {
                self.revoked.lock().unwrap().push((
                    brainid_sid.to_string(),
                    notification_id.to_string(),
                    subject.to_string(),
                ));
                Ok(1)
            }
        }

        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/oauth2/jwks"))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_json(test_support::jwks_json(&test_support::signing_key())),
            )
            .expect(1)
            .mount(&server)
            .await;
        let sessions = Arc::new(RecordingLogoutSessions::default());
        let auth = AuthState::test_state_with_jwks(
            &format!("{}/connect/insight/introspect", server.uri()),
            &format!("{}/connect/insight/token", server.uri()),
            &format!("{}/oauth2/jwks", server.uri()),
        )
        .with_logout_session_links(sessions.clone());
        let app = test_app_with_auth(Arc::new(auth));
        let uri = format!("{API_PREFIX}/auth/logout-notification");
        let claims = json!({
            "iss": "https://brainid.test/connect/insight",
            "aud": ["brainid-app-1", "insight"],
            "iat": chrono::Utc::now().timestamp(),
            "jti": "notification-1",
            "event": "logout",
            "sub": "subject-1",
            "sid": "brainid-session-hash",
            "events": { "http://schemas.openid.net/event/backchannel-logout": {} }
        });
        let token = test_support::sign_logout_token(&test_support::signing_key(), &claims);

        let wrong_content_type = send(
            &app,
            Request::builder()
                .method(Method::POST)
                .uri(&uri)
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(token.clone()))
                .unwrap(),
        )
        .await;
        assert_eq!(
            wrong_content_type.status(),
            StatusCode::UNSUPPORTED_MEDIA_TYPE
        );

        let invalid = send(
            &app,
            Request::builder()
                .method(Method::POST)
                .uri(&uri)
                .header(header::CONTENT_TYPE, "application/jwt")
                .body(Body::from("not-a-jwt"))
                .unwrap(),
        )
        .await;
        assert_eq!(invalid.status(), StatusCode::BAD_REQUEST);
        assert_eq!(
            response_json(invalid).await["code"],
            "INVALID_LOGOUT_NOTIFICATION"
        );

        let accepted = send(
            &app,
            Request::builder()
                .method(Method::POST)
                .uri(&uri)
                .header(header::CONTENT_TYPE, "application/jwt")
                .body(Body::from(token))
                .unwrap(),
        )
        .await;
        assert_eq!(accepted.status(), StatusCode::NO_CONTENT);
        assert_eq!(
            *sessions.revoked.lock().unwrap(),
            vec![(
                "brainid-session-hash".to_string(),
                "notification-1".to_string(),
                "subject-1".to_string(),
            )]
        );
        server.verify().await;
    }

    #[tokio::test]
    async fn auth_me_keeps_the_session_when_brainid_is_unavailable() {
        use wiremock::matchers::{method, path};
        use wiremock::{Mock, MockServer, ResponseTemplate};

        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/connect/insight/introspect"))
            .respond_with(ResponseTemplate::new(500))
            .expect(1)
            .mount(&server)
            .await;
        let app = test_app_with_auth(Arc::new(AuthState::test_state_with_endpoints(
            &format!("{}/connect/insight/introspect", server.uri()),
            &format!("{}/connect/insight/token", server.uri()),
        )));
        let cookie = login_cookie(&app, "admin").await;

        let me = send(
            &app,
            Request::builder()
                .uri(format!("{API_PREFIX}/auth/me"))
                .header(header::COOKIE, &cookie)
                .body(Body::empty())
                .unwrap(),
        )
        .await;

        assert_eq!(me.status(), StatusCode::INTERNAL_SERVER_ERROR);
        let logout = send(
            &app,
            Request::builder()
                .method(Method::POST)
                .uri(format!("{API_PREFIX}/auth/logout"))
                .header(header::COOKIE, &cookie)
                .body(Body::empty())
                .unwrap(),
        )
        .await;
        assert_eq!(logout.status(), StatusCode::OK);
        server.verify().await;
    }

    #[tokio::test]
    async fn invalid_room_requests_return_problem_details() {
        let app = test_app();
        let cookie = login_cookie(&app, "admin").await;
        let rooms_uri = format!("{API_PREFIX}/rooms");
        let invalid = send(
            &app,
            room_request(
                Method::POST,
                &rooms_uri,
                &cookie,
                Some(json!({
                    "platform": "douyin",
                    "platformRoomId": "123",
                    "pollIntervalSecs": 0
                })),
            ),
        )
        .await;
        assert_eq!(invalid.status(), StatusCode::BAD_REQUEST);
        assert_eq!(
            invalid.headers().get(header::CONTENT_TYPE).unwrap(),
            "application/problem+json"
        );
        let invalid_json = response_json(invalid).await;
        assert_eq!(invalid_json["code"], "FIELD_OUT_OF_RANGE");
        assert_eq!(invalid_json["status"], 400);

        let duplicate_body = json!({
            "platform": "douyin",
            "platformRoomId": "123",
            "pollIntervalSecs": 30
        });
        let first = send(
            &app,
            room_request(
                Method::POST,
                &rooms_uri,
                &cookie,
                Some(duplicate_body.clone()),
            ),
        )
        .await;
        assert_eq!(first.status(), StatusCode::CREATED);
        let duplicate = send(
            &app,
            room_request(Method::POST, &rooms_uri, &cookie, Some(duplicate_body)),
        )
        .await;
        assert_eq!(duplicate.status(), StatusCode::CONFLICT);
        assert_eq!(
            response_json(duplicate).await["code"],
            "ROOM_ALREADY_EXISTS"
        );

        let bad_json = send(
            &app,
            Request::builder()
                .method(Method::POST)
                .uri(&rooms_uri)
                .header(header::COOKIE, &cookie)
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from("{not json"))
                .unwrap(),
        )
        .await;
        assert_eq!(bad_json.status(), StatusCode::BAD_REQUEST);
        assert_eq!(response_json(bad_json).await["code"], "INVALID_JSON_BODY");
    }

    #[tokio::test]
    async fn login_redirect_contains_pkce_and_one_time_state() {
        let app = test_app();
        let login = send(
            &app,
            Request::builder()
                .uri(format!("{API_PREFIX}/auth/login/user"))
                .body(Body::empty())
                .unwrap(),
        )
        .await;
        assert_eq!(login.status(), StatusCode::SEE_OTHER);
        let location = login
            .headers()
            .get(header::LOCATION)
            .expect("login redirects")
            .to_str()
            .expect("Location is ASCII");
        let url = openidconnect::url::Url::parse(location).expect("redirect is a URL");
        let query: std::collections::HashMap<_, _> = url.query_pairs().collect();
        assert_eq!(query.get("client_id").map(|v| v.as_ref()), Some("insight"));
        assert_eq!(
            query.get("redirect_uri").map(|v| v.as_ref()),
            Some("https://insight.test/apis/insight.tolim.cn/v1/auth/callback/user")
        );
        assert_eq!(query.get("response_type").map(|v| v.as_ref()), Some("code"));
        assert_eq!(
            query.get("code_challenge_method").map(|v| v.as_ref()),
            Some("S256")
        );
        assert!(query.get("code_challenge").is_some_and(|v| !v.is_empty()));
        let state = query.get("state").expect("login URL has state").to_string();
        assert!(query.get("nonce").is_some_and(|v| !v.is_empty()));
        let admin_login = send(
            &app,
            Request::builder()
                .uri(format!("{API_PREFIX}/auth/login/admin"))
                .body(Body::empty())
                .unwrap(),
        )
        .await;
        assert_eq!(admin_login.status(), StatusCode::SEE_OTHER);
        let admin_url = openidconnect::url::Url::parse(
            admin_login
                .headers()
                .get(header::LOCATION)
                .expect("admin login redirects")
                .to_str()
                .expect("admin Location is ASCII"),
        )
        .expect("admin redirect is a URL");
        let admin_query: std::collections::HashMap<_, _> = admin_url.query_pairs().collect();
        assert_eq!(
            admin_query.get("client_id").map(|v| v.as_ref()),
            Some("insight")
        );
        assert_eq!(
            admin_query.get("redirect_uri").map(|v| v.as_ref()),
            Some("https://insight.test/apis/insight.tolim.cn/v1/auth/callback/admin")
        );
        let cookie = login
            .headers()
            .get(header::SET_COOKIE)
            .expect("login starts a server-side session")
            .to_str()
            .unwrap();
        assert!(cookie.to_ascii_lowercase().contains("domain=insight.test"));
        let cookies = session_cookies(&login);
        assert_eq!(cookies.len(), 2);
        assert!(cookies.iter().any(|cookie| {
            cookie.domain().is_none()
                && cookie.path() == Some("/")
                && cookie.max_age() == Some(Duration::ZERO)
        }));
        let cookie = cookie.split(';').next().unwrap().to_string();

        let callback = send(
            &app,
            Request::builder()
                .uri(format!("{API_PREFIX}/auth/callback/user?state={state}"))
                .header(header::COOKIE, cookie)
                .body(Body::empty())
                .unwrap(),
        )
        .await;
        assert_eq!(callback.status(), StatusCode::BAD_REQUEST);
        assert_eq!(
            response_json(callback).await["code"],
            "INVALID_AUTH_CALLBACK"
        );
    }

    #[tokio::test]
    async fn monitoring_queries_return_latest_status_history_and_sessions() {
        let (app, handles) = test_app_with_services();
        let monitoring = &handles.monitoring;
        let cookie = login_cookie(&app, "admin").await;
        let rooms_uri = format!("{API_PREFIX}/rooms");
        let created = send(
            &app,
            room_request(
                Method::POST,
                &rooms_uri,
                &cookie,
                Some(json!({"platform":"douyin","platformRoomId":"q1","pollIntervalSecs":30})),
            ),
        )
        .await;
        assert_eq!(created.status(), StatusCode::CREATED);
        let created = response_json(created).await;
        let id = created["id"].as_str().unwrap().to_string();
        let room_id = Uuid::parse_str(&id).unwrap();
        let started_at = chrono::DateTime::from_timestamp(1_790_000_000, 0).unwrap();
        let session = LiveSession::start(room_id, started_at);
        {
            let mut state = monitoring.state.lock().unwrap();
            state.sessions.push(session.clone());
            state.snapshots.push(
                RoomSnapshot::new(
                    room_id,
                    Some(&session),
                    started_at,
                    LiveStatus::Live,
                    Some(12),
                )
                .unwrap(),
            );
            state.snapshots.push(
                RoomSnapshot::new(
                    room_id,
                    Some(&session),
                    started_at + chrono::Duration::seconds(30),
                    LiveStatus::Live,
                    Some(42),
                )
                .unwrap(),
            );
        }

        let status = send(
            &app,
            room_request(
                Method::GET,
                &format!("{API_PREFIX}/rooms/{id}/live-status"),
                &cookie,
                None,
            ),
        )
        .await;
        assert_eq!(status.status(), StatusCode::OK);
        let status = response_json(status).await;
        assert_eq!(status["live"], true);
        assert_eq!(status["viewerCount"], 42);
        assert_eq!(status["liveSessionId"], session.id.to_string());
        assert!(status["capturedAt"].is_string());

        let snapshots = send(
            &app,
            room_request(
                Method::GET,
                &format!("{API_PREFIX}/rooms/{id}/snapshots?page=1&size=1"),
                &cookie,
                None,
            ),
        )
        .await;
        assert_eq!(snapshots.status(), StatusCode::OK);
        let snapshots = response_json(snapshots).await;
        assert_eq!(snapshots["total"], 2);
        assert_eq!(snapshots["page"], 1);
        assert_eq!(snapshots["size"], 1);
        assert_eq!(snapshots["items"].as_array().unwrap().len(), 1);
        assert_eq!(snapshots["items"][0]["viewerCount"], 42);

        let sessions = send(
            &app,
            room_request(
                Method::GET,
                &format!("{API_PREFIX}/rooms/{id}/live-sessions?page=1&size=10"),
                &cookie,
                None,
            ),
        )
        .await;
        assert_eq!(sessions.status(), StatusCode::OK);
        let sessions = response_json(sessions).await;
        assert_eq!(sessions["total"], 1);
        assert_eq!(sessions["items"][0]["id"], session.id.to_string());
        assert!(sessions["items"][0]["endedAt"].is_null());

        let missing = send(
            &app,
            room_request(
                Method::GET,
                &format!("{API_PREFIX}/rooms/{}/live-status", Uuid::now_v7()),
                &cookie,
                None,
            ),
        )
        .await;
        assert_eq!(missing.status(), StatusCode::NOT_FOUND);
        assert_eq!(response_json(missing).await["code"], "ROOM_NOT_FOUND");
    }

    #[tokio::test]
    async fn viewer_heat_aggregates_minutes_and_host_windows() {
        let (app, handles) = test_app_with_services();
        let monitoring = &handles.monitoring;
        let cookie = login_cookie(&app, "admin").await;
        let (id, room_id) = create_test_room(&app, &cookie, "viewer-heat-http").await;
        let from = chrono::DateTime::from_timestamp(1_790_000_040, 0).unwrap();
        let to = from + chrono::Duration::minutes(3);
        let session_id = Uuid::now_v7();
        {
            let mut state = monitoring.state.lock().unwrap();
            state.snapshots.push(
                RoomSnapshot::new(
                    room_id,
                    None,
                    from + chrono::Duration::seconds(10),
                    LiveStatus::Live,
                    Some(20),
                )
                .unwrap(),
            );
            state.snapshots.push(
                RoomSnapshot::new(
                    room_id,
                    None,
                    from + chrono::Duration::seconds(40),
                    LiveStatus::Live,
                    Some(40),
                )
                .unwrap(),
            );
            state.snapshots.push(
                RoomSnapshot::new(
                    room_id,
                    None,
                    from + chrono::Duration::seconds(70),
                    LiveStatus::Live,
                    Some(30),
                )
                .unwrap(),
            );
            state.snapshots.push(
                RoomSnapshot::new(
                    room_id,
                    None,
                    from + chrono::Duration::seconds(80),
                    LiveStatus::Offline,
                    Some(99),
                )
                .unwrap(),
            );
            state.snapshots.push(
                RoomSnapshot::new(
                    room_id,
                    None,
                    from + chrono::Duration::seconds(90),
                    LiveStatus::Live,
                    None,
                )
                .unwrap(),
            );
            state.snapshots.push(
                RoomSnapshot::new(
                    room_id,
                    None,
                    from + chrono::Duration::seconds(130),
                    LiveStatus::Live,
                    Some(15),
                )
                .unwrap(),
            );
            state.host_live_alerts.extend([
                HostLiveAlert::new(
                    room_id,
                    session_id,
                    HostLiveAlertKind::HostLiveStarted,
                    from - chrono::Duration::seconds(30),
                    "present".to_string(),
                    0,
                    1,
                    None,
                ),
                HostLiveAlert::new(
                    room_id,
                    session_id,
                    HostLiveAlertKind::HostLiveEnded,
                    from + chrono::Duration::seconds(50),
                    "absent".to_string(),
                    0,
                    0,
                    None,
                ),
                HostLiveAlert::new(
                    room_id,
                    session_id,
                    HostLiveAlertKind::HostLiveStarted,
                    from + chrono::Duration::seconds(100),
                    "present".to_string(),
                    0,
                    1,
                    None,
                ),
            ]);
        }

        let from_text = from.to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
        let to_text = to.to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
        let uri = format!("{API_PREFIX}/rooms/{id}/viewer-heat?from={from_text}&to={to_text}");
        let response = send(&app, room_request(Method::GET, &uri, &cookie, None)).await;
        assert_eq!(response.status(), StatusCode::OK);
        let body = response_json(response).await;
        assert_eq!(body["roomId"], room_id.to_string());
        assert_eq!(body["bucketSeconds"], 60);
        let buckets = body["buckets"].as_array().unwrap();
        assert_eq!(buckets.len(), 3);
        assert_eq!(buckets[0]["maxViewers"], 40);
        assert_eq!(buckets[0]["sampleCount"], 2);
        assert!((buckets[0]["averageViewers"].as_f64().unwrap() - 30.0).abs() < 1e-9);
        assert_eq!(buckets[1]["maxViewers"], 30);
        assert_eq!(buckets[1]["sampleCount"], 1);
        assert_eq!(buckets[2]["maxViewers"], 15);
        let intervals = body["hostIntervals"].as_array().unwrap();
        assert_eq!(intervals.len(), 2);
        assert!(intervals[0]["endedAt"].is_string());
        assert!(intervals[1]["endedAt"].is_null());

        let invalid = send(
            &app,
            room_request(
                Method::GET,
                &format!("{API_PREFIX}/rooms/{id}/viewer-heat?from={from_text}&to={from_text}"),
                &cookie,
                None,
            ),
        )
        .await;
        assert_eq!(invalid.status(), StatusCode::BAD_REQUEST);
        assert_eq!(
            response_json(invalid).await["code"],
            "INVALID_VIEWER_HEAT_RANGE"
        );

        let missing = send(
            &app,
            room_request(
                Method::GET,
                &format!(
                    "{API_PREFIX}/rooms/{}/viewer-heat?from={from_text}&to={to_text}",
                    Uuid::now_v7()
                ),
                &cookie,
                None,
            ),
        )
        .await;
        assert_eq!(missing.status(), StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn websocket_pushes_only_the_requested_room_danmaku() {
        use futures_util::StreamExt as _;
        use tokio_tungstenite::tungstenite::Message as ClientMessage;
        use tokio_tungstenite::tungstenite::client::IntoClientRequest;

        let (app, handles) = test_app_with_services();
        let hub = &handles.hub;
        let cookie = login_cookie(&app, "admin").await;
        let rooms_uri = format!("{API_PREFIX}/rooms");
        let create = send(
            &app,
            room_request(
                Method::POST,
                &rooms_uri,
                &cookie,
                Some(json!({"platform":"douyin","platformRoomId":"ws1","pollIntervalSecs":30})),
            ),
        )
        .await;
        let created = response_json(create).await;
        let id = created["id"].as_str().unwrap().to_string();
        let room_id = Uuid::parse_str(&id).unwrap();
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let server_app = app.clone();
        let server = tokio::spawn(async move {
            axum::serve(listener, server_app).await.unwrap();
        });
        let mut request = format!("ws://{address}{API_PREFIX}/rooms/{id}/danmaku")
            .into_client_request()
            .unwrap();
        request.headers_mut().insert(
            "cookie",
            cookie
                .parse::<tokio_tungstenite::tungstenite::http::HeaderValue>()
                .unwrap(),
        );
        let (mut websocket, response) = tokio_tungstenite::connect_async(request).await.unwrap();
        assert_eq!(response.status(), StatusCode::SWITCHING_PROTOCOLS);

        let other = insight_domain::danmaku::DanmakuMessage::new(
            Uuid::now_v7(),
            None,
            None,
            Some("other".to_string()),
            "wrong room".to_string(),
            chrono::Utc::now(),
        )
        .unwrap();
        hub.publish(&other);
        let message = insight_domain::danmaku::DanmakuMessage::new(
            room_id,
            None,
            Some("msg-1".to_string()),
            Some("alice".to_string()),
            "hello".to_string(),
            chrono::Utc::now(),
        )
        .unwrap();
        hub.publish(&message);
        let incoming = tokio::time::timeout(std::time::Duration::from_secs(2), websocket.next())
            .await
            .expect("websocket receives a message in time")
            .expect("websocket stream is readable")
            .expect("websocket frame is not an error");
        match incoming {
            ClientMessage::Text(text) => {
                let value: Value = serde_json::from_str(&text).unwrap();
                assert_eq!(value["roomId"], id);
                assert_eq!(value["username"], "alice");
                assert_eq!(value["content"], "hello");
            }
            other => panic!("expected a text danmaku frame, got {other:?}"),
        }
        let _ = websocket.close(None).await;
        server.abort();
    }

    async fn create_test_room(
        app: &Router,
        cookie: &str,
        platform_room_id: &str,
    ) -> (String, Uuid) {
        let created = send(
            app,
            room_request(
                Method::POST,
                &format!("{API_PREFIX}/rooms"),
                cookie,
                Some(json!({"platform":"douyin","platformRoomId":platform_room_id,"pollIntervalSecs":30})),
            ),
        )
        .await;
        assert_eq!(created.status(), StatusCode::CREATED);
        let created = response_json(created).await;
        let id = created["id"].as_str().unwrap().to_string();
        let room_id = Uuid::parse_str(&id).unwrap();
        (id, room_id)
    }

    #[tokio::test]
    async fn recording_queries_return_runs_segments_and_ranged_content() {
        let (app, handles) = test_app_with_services();
        let cookie = login_cookie(&app, "admin").await;
        let (id, room_id) = create_test_room(&app, &cookie, "record-q1").await;
        let started_at = chrono::DateTime::from_timestamp(1_790_000_000, 0).unwrap();
        let mut run = RecordingRun::start(room_id, Uuid::now_v7(), started_at);
        run.finish(
            RecordingRunStatus::Completed,
            started_at + chrono::Duration::seconds(60),
            Some(0),
            None,
        );
        let mut first = RecordingSegment::pending(
            run.id,
            0,
            format!("recordings/{}/0.ts", run.id),
            "local".to_string(),
            "video/mp2t".to_string(),
            started_at,
            started_at + chrono::Duration::seconds(3),
        );
        first.status = RecordingSegmentStatus::Ready;
        first.byte_size = Some(6);
        first.attempts = 1;
        first.uploaded_at = Some(started_at + chrono::Duration::seconds(4));
        let mut second = first.clone();
        second.id = Uuid::now_v7();
        second.sequence = 1;
        second.object_key = format!("recordings/{}/1.ts", run.id);
        {
            let mut state = handles.recording.state.lock().unwrap();
            state
                .objects
                .insert(first.object_key.clone(), b"abcdef".to_vec());
            state.runs.push(run.clone());
            state.segments.push(first.clone());
            state.segments.push(second);
        }
        let runs = send(
            &app,
            room_request(
                Method::GET,
                &format!("{API_PREFIX}/rooms/{id}/recording-runs"),
                &cookie,
                None,
            ),
        )
        .await;
        assert_eq!(runs.status(), StatusCode::OK);
        let runs = response_json(runs).await;
        assert_eq!(runs["total"], 1);
        assert_eq!(runs["items"][0]["id"], run.id.to_string());
        assert_eq!(runs["items"][0]["status"], "completed");

        let segments = send(
            &app,
            room_request(
                Method::GET,
                &format!(
                    "{API_PREFIX}/rooms/{id}/recording-runs/{}/segments?page=1&size=1",
                    run.id
                ),
                &cookie,
                None,
            ),
        )
        .await;
        assert_eq!(segments.status(), StatusCode::OK);
        let segments = response_json(segments).await;
        assert_eq!(segments["total"], 2);
        assert_eq!(segments["items"][0]["sequence"], 0);
        assert_eq!(
            segments["items"][0]["contentUrl"],
            format!(
                "{API_PREFIX}/rooms/{id}/recording-segments/{}/content",
                first.id
            )
        );
        let second_page = send(
            &app,
            room_request(
                Method::GET,
                &format!(
                    "{API_PREFIX}/rooms/{id}/recording-runs/{}/segments?page=2&size=1",
                    run.id
                ),
                &cookie,
                None,
            ),
        )
        .await;
        assert_eq!(response_json(second_page).await["items"][0]["sequence"], 1);

        let content_uri = format!(
            "{API_PREFIX}/rooms/{id}/recording-segments/{}/content",
            first.id
        );
        let content = send(&app, room_request(Method::GET, &content_uri, &cookie, None)).await;
        assert_eq!(content.status(), StatusCode::OK);
        assert_eq!(
            content.headers().get(header::CONTENT_TYPE).unwrap(),
            "video/mp2t"
        );
        assert_eq!(
            content.headers().get(header::ACCEPT_RANGES).unwrap(),
            "bytes"
        );
        assert_eq!(
            to_bytes(content.into_body(), usize::MAX)
                .await
                .unwrap()
                .to_vec(),
            b"abcdef".to_vec()
        );

        let ranged = send(
            &app,
            Request::builder()
                .uri(&content_uri)
                .header(header::COOKIE, &cookie)
                .header(header::RANGE, "bytes=1-3")
                .body(Body::empty())
                .unwrap(),
        )
        .await;
        assert_eq!(ranged.status(), StatusCode::PARTIAL_CONTENT);
        assert_eq!(
            ranged.headers().get(header::CONTENT_RANGE).unwrap(),
            "bytes 1-3/6"
        );
        assert_eq!(ranged.headers().get(header::CONTENT_LENGTH).unwrap(), "3");
        assert_eq!(
            to_bytes(ranged.into_body(), usize::MAX)
                .await
                .unwrap()
                .to_vec(),
            b"bcd".to_vec()
        );

        let unsatisfiable = send(
            &app,
            Request::builder()
                .uri(&content_uri)
                .header(header::COOKIE, &cookie)
                .header(header::RANGE, "bytes=99-100")
                .body(Body::empty())
                .unwrap(),
        )
        .await;
        assert_eq!(unsatisfiable.status(), StatusCode::RANGE_NOT_SATISFIABLE);
        assert_eq!(
            unsatisfiable.headers().get(header::CONTENT_RANGE).unwrap(),
            "bytes */6"
        );

        let missing_run = send(
            &app,
            room_request(
                Method::GET,
                &format!(
                    "{API_PREFIX}/rooms/{id}/recording-runs/{}/segments",
                    Uuid::now_v7()
                ),
                &cookie,
                None,
            ),
        )
        .await;
        assert_eq!(missing_run.status(), StatusCode::NOT_FOUND);
        assert_eq!(
            response_json(missing_run).await["code"],
            "RECORDING_RUN_NOT_FOUND"
        );

        let mut pending = first.clone();
        pending.id = Uuid::now_v7();
        pending.sequence = 2;
        pending.status = RecordingSegmentStatus::Pending;
        pending.byte_size = None;
        pending.uploaded_at = None;
        let pending_id = pending.id;
        handles
            .recording
            .state
            .lock()
            .unwrap()
            .segments
            .push(pending);
        let not_ready = send(
            &app,
            room_request(
                Method::GET,
                &format!("{API_PREFIX}/rooms/{id}/recording-segments/{pending_id}/content"),
                &cookie,
                None,
            ),
        )
        .await;
        assert_eq!(not_ready.status(), StatusCode::CONFLICT);
        assert_eq!(
            response_json(not_ready).await["code"],
            "RECORDING_SEGMENT_NOT_READY"
        );

        {
            let mut state = handles.recording.state.lock().unwrap();
            let stored = state
                .segments
                .iter_mut()
                .find(|segment| segment.id == first.id)
                .unwrap();
            stored.status = RecordingSegmentStatus::Deleted;
            stored.deleted_at = Some(started_at);
            stored.deletion_attempts = 1;
        }
        let expired = send(&app, room_request(Method::GET, &content_uri, &cookie, None)).await;
        assert_eq!(expired.status(), StatusCode::GONE);
        assert_eq!(
            response_json(expired).await["code"],
            "RECORDING_SEGMENT_EXPIRED"
        );
    }

    #[tokio::test]
    async fn failed_segment_retry_uploads_spool_file_and_updates_metadata() {
        let (app, handles) = test_app_with_services();
        let cookie = login_cookie(&app, "admin").await;
        let (id, room_id) = create_test_room(&app, &cookie, "record-retry1").await;
        let now = chrono::DateTime::from_timestamp(1_790_000_000, 0).unwrap();
        let run = RecordingRun::start(room_id, Uuid::now_v7(), now);
        let mut segment = RecordingSegment::pending(
            run.id,
            0,
            format!("recordings/{}/0.ts", run.id),
            "local".to_string(),
            "video/mp2t".to_string(),
            now,
            now + chrono::Duration::seconds(3),
        );
        segment.status = RecordingSegmentStatus::Failed;
        segment.failure = Some("upload failed".to_string());
        segment.attempts = 2;
        let path = spool_segment_path(&handles.spool_root, run.id, segment.sequence);
        tokio::fs::create_dir_all(path.parent().unwrap())
            .await
            .unwrap();
        tokio::fs::write(&path, b"ts-bytes").await.unwrap();
        {
            let mut state = handles.recording.state.lock().unwrap();
            state.runs.push(run);
            state.segments.push(segment.clone());
        }
        let response = send(
            &app,
            room_request(
                Method::POST,
                &format!(
                    "{API_PREFIX}/rooms/{id}/recording-segments/{}/retry",
                    segment.id
                ),
                &cookie,
                None,
            ),
        )
        .await;
        assert_eq!(response.status(), StatusCode::OK);
        let body = response_json(response).await;
        assert_eq!(body["status"], "ready");
        assert_eq!(body["attempts"], 3);
        assert!(body["failure"].is_null());
        assert_eq!(body["byteSize"], 8);
        assert_eq!(body["sha256"].as_str().unwrap().len(), 64);
        assert!(!path.exists());
        {
            let state = handles.recording.state.lock().unwrap();
            assert_eq!(
                state.objects.get(&segment.object_key),
                Some(&b"ts-bytes".to_vec())
            );
            let stored = state
                .segments
                .iter()
                .find(|item| item.id == segment.id)
                .unwrap();
            assert_eq!(stored.status, RecordingSegmentStatus::Ready);
            assert_eq!(stored.attempts, 3);
        }

        let again = send(
            &app,
            room_request(
                Method::POST,
                &format!(
                    "{API_PREFIX}/rooms/{id}/recording-segments/{}/retry",
                    segment.id
                ),
                &cookie,
                None,
            ),
        )
        .await;
        assert_eq!(again.status(), StatusCode::CONFLICT);
        assert_eq!(
            response_json(again).await["code"],
            "RECORDING_SEGMENT_NOT_RETRYABLE"
        );
        let _ = tokio::fs::remove_dir_all(&handles.spool_root).await;
    }

    #[tokio::test]
    async fn danmaku_history_is_paginated_filtered_and_ordered_newest_first() {
        let (app, handles) = test_app_with_services();
        let cookie = login_cookie(&app, "admin").await;
        let (id, room_id) = create_test_room(&app, &cookie, "danmaku-history1").await;
        let other_room = Uuid::now_v7();
        let session_a = Uuid::now_v7();
        let session_b = Uuid::now_v7();
        let now = chrono::DateTime::from_timestamp(1_790_000_000, 0).unwrap();
        let messages = [
            (
                room_id,
                Some(session_a),
                "a1",
                now + chrono::Duration::seconds(1),
            ),
            (
                room_id,
                Some(session_b),
                "b2",
                now + chrono::Duration::seconds(2),
            ),
            (
                room_id,
                Some(session_a),
                "a3",
                now + chrono::Duration::seconds(3),
            ),
            (
                other_room,
                Some(session_a),
                "other",
                now + chrono::Duration::seconds(4),
            ),
        ];
        {
            let mut stored = handles.danmaku.messages.lock().unwrap();
            for (message_room, session, content, received_at) in messages {
                stored.push(
                    DanmakuMessage::new(
                        message_room,
                        session,
                        Some(format!("msg-{content}")),
                        Some("tester".to_string()),
                        content.to_string(),
                        received_at,
                    )
                    .unwrap(),
                );
            }
        }
        let first_page = send(
            &app,
            room_request(
                Method::GET,
                &format!("{API_PREFIX}/rooms/{id}/danmaku/messages?page=1&size=2"),
                &cookie,
                None,
            ),
        )
        .await;
        assert_eq!(first_page.status(), StatusCode::OK);
        let body = response_json(first_page).await;
        assert_eq!(body["total"], 3);
        assert_eq!(body["items"].as_array().unwrap().len(), 2);
        assert_eq!(body["items"][0]["content"], "a3");
        assert_eq!(body["items"][1]["content"], "b2");
        assert_eq!(body["items"][0]["liveSessionId"], session_a.to_string());

        let filtered = send(
            &app,
            room_request(
                Method::GET,
                &format!(
                    "{API_PREFIX}/rooms/{id}/danmaku/messages?liveSessionId={session_a}&size=10"
                ),
                &cookie,
                None,
            ),
        )
        .await;
        assert_eq!(filtered.status(), StatusCode::OK);
        let body = response_json(filtered).await;
        assert_eq!(body["total"], 2);
        assert_eq!(body["items"][0]["content"], "a3");
        assert_eq!(body["items"][1]["content"], "a1");

        let missing = send(
            &app,
            room_request(
                Method::GET,
                &format!("{API_PREFIX}/rooms/{}/danmaku/messages", Uuid::now_v7()),
                &cookie,
                None,
            ),
        )
        .await;
        assert_eq!(missing.status(), StatusCode::NOT_FOUND);
        assert_eq!(response_json(missing).await["code"], "ROOM_NOT_FOUND");
    }

    #[tokio::test]
    async fn analytics_routes_are_admin_only_and_report_when_disabled() {
        let app = test_app();
        let uri = format!("{API_PREFIX}/rooms/{}/analysis-runs", Uuid::now_v7());
        let unauthorized = send(
            &app,
            Request::builder().uri(&uri).body(Body::empty()).unwrap(),
        )
        .await;
        assert_eq!(unauthorized.status(), StatusCode::UNAUTHORIZED);
        let user_cookie = login_cookie(&app, "user").await;
        let forbidden = send(&app, room_request(Method::GET, &uri, &user_cookie, None)).await;
        assert_eq!(forbidden.status(), StatusCode::FORBIDDEN);
        let cookie = login_cookie(&app, "admin").await;
        let disabled = send(&app, room_request(Method::GET, &uri, &cookie, None)).await;
        assert_eq!(disabled.status(), StatusCode::SERVICE_UNAVAILABLE);
        assert_eq!(response_json(disabled).await["code"], "ANALYTICS_DISABLED");
    }

    #[tokio::test]
    async fn analytics_endpoints_enroll_host_analyze_segment_and_query() {
        let (app, handles) = test_app_with_analytics_services();
        let cookie = login_cookie(&app, "admin").await;
        let (id, room_id) = create_test_room(&app, &cookie, "analytics-api").await;
        let host_uri = format!("{API_PREFIX}/rooms/{id}/host-face");

        let initial = send(&app, room_request(Method::GET, &host_uri, &cookie, None)).await;
        assert_eq!(initial.status(), StatusCode::OK);
        assert_eq!(response_json(initial).await["enrolled"], false);

        let host_request = |content_type: &str, bytes: &[u8]| {
            Request::builder()
                .method(Method::PUT)
                .uri(&host_uri)
                .header(header::COOKIE, &cookie)
                .header(header::CONTENT_TYPE, content_type)
                .body(Body::from(bytes.to_vec()))
                .unwrap()
        };
        let unsupported = send(&app, host_request("text/plain", b"host-face")).await;
        assert_eq!(unsupported.status(), StatusCode::UNSUPPORTED_MEDIA_TYPE);
        let no_face = send(
            &app,
            host_request("image/jpeg; charset=binary", b"not-a-face"),
        )
        .await;
        assert_eq!(no_face.status(), StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(response_json(no_face).await["code"], "NO_FACE_DETECTED");
        let enrolled = send(&app, host_request("image/jpeg", b"host-face")).await;
        assert_eq!(enrolled.status(), StatusCode::OK);
        let enrolled_body = response_json(enrolled).await;
        assert_eq!(enrolled_body["enrolled"], true);
        assert_eq!(enrolled_body["modelName"], "test-embedding");
        assert_eq!(enrolled_body["modelVersion"], "1.0.0");
        assert_eq!(enrolled_body["dimensions"], 2);
        assert!(enrolled_body.get("embedding").is_none());

        let started_at = chrono::DateTime::from_timestamp(1_790_000_000, 0).unwrap();
        let mut run = RecordingRun::start(room_id, Uuid::now_v7(), started_at);
        run.finish(
            RecordingRunStatus::Completed,
            started_at + chrono::Duration::seconds(30),
            Some(0),
            None,
        );
        let mut segment = RecordingSegment::pending(
            run.id,
            0,
            format!("recordings/{}/0.ts", run.id),
            "local".to_string(),
            "video/mp2t".to_string(),
            started_at,
            started_at + chrono::Duration::seconds(3),
        );
        segment.status = RecordingSegmentStatus::Ready;
        segment.byte_size = Some(7);
        segment.uploaded_at = Some(started_at + chrono::Duration::seconds(4));
        {
            let mut state = handles.recording.state.lock().unwrap();
            state
                .objects
                .insert(segment.object_key.clone(), b"ts-data".to_vec());
            state.runs.push(run.clone());
            state.segments.push(segment.clone());
        }

        let analyze_uri = format!(
            "{API_PREFIX}/rooms/{id}/recording-segments/{}/analyze",
            segment.id
        );
        let analyzed = send(
            &app,
            room_request(Method::POST, &analyze_uri, &cookie, None),
        )
        .await;
        assert_eq!(analyzed.status(), StatusCode::OK);
        let body = response_json(analyzed).await;
        let analysis_id = body["analysis"]["id"].as_str().unwrap().to_string();
        assert_eq!(body["analysis"]["status"], "completed");
        assert_eq!(body["analysis"]["roomId"], room_id.to_string());
        assert_eq!(
            body["analysis"]["liveSessionId"],
            run.live_session_id.to_string()
        );
        assert_eq!(body["analysis"]["segmentId"], segment.id.to_string());
        assert_eq!(body["analysis"]["frameIntervalSecs"], 10);
        assert_eq!(body["analysis"]["sampledFrames"], 1);
        assert_eq!(body["analysis"]["personDetections"], 1);
        assert_eq!(body["analysis"]["faceDetections"], 1);
        assert_eq!(body["analysis"]["matchedFaces"], 1);
        let detections = body["detections"].as_array().unwrap();
        assert_eq!(detections.len(), 2);
        let face = detections
            .iter()
            .find(|item| item["kind"] == "face")
            .unwrap();
        assert_eq!(face["modelName"], "test-face");
        assert_eq!(face["modelVersion"], "1.0.0");
        assert_eq!(face["matched"], true);
        assert!((face["similarity"].as_f64().unwrap() - 1.0).abs() < 1e-6);
        assert!(face["boundingBox"]["x1"].is_number());
        let person = detections
            .iter()
            .find(|item| item["kind"] == "person")
            .unwrap();
        assert_eq!(person["modelName"], "test-person");
        assert_eq!(person["similarity"], Value::Null);
        assert_eq!(person["matched"], Value::Null);

        let listed = send(
            &app,
            room_request(
                Method::GET,
                &format!("{API_PREFIX}/rooms/{id}/analysis-runs?page=1&size=10"),
                &cookie,
                None,
            ),
        )
        .await;
        assert_eq!(listed.status(), StatusCode::OK);
        let listed_body = response_json(listed).await;
        assert_eq!(listed_body["total"], 1);
        assert_eq!(listed_body["items"][0]["id"], analysis_id);
        let detail_uri = format!("{API_PREFIX}/rooms/{id}/analysis-runs/{analysis_id}");
        let detail = send(&app, room_request(Method::GET, &detail_uri, &cookie, None)).await;
        assert_eq!(detail.status(), StatusCode::OK);
        let detail_body = response_json(detail).await;
        assert_eq!(detail_body["analysis"]["id"], analysis_id);
        assert_eq!(detail_body["detections"].as_array().unwrap().len(), 2);

        let removed = send(&app, room_request(Method::DELETE, &host_uri, &cookie, None)).await;
        assert_eq!(removed.status(), StatusCode::NO_CONTENT);
        let after = send(&app, room_request(Method::GET, &host_uri, &cookie, None)).await;
        assert_eq!(response_json(after).await["enrolled"], false);

        let reanalyzed = send(
            &app,
            room_request(Method::POST, &analyze_uri, &cookie, None),
        )
        .await;
        assert_eq!(reanalyzed.status(), StatusCode::OK);
        let reanalyzed_body = response_json(reanalyzed).await;
        assert_eq!(reanalyzed_body["analysis"]["matchedFaces"], 0);
        let face = reanalyzed_body["detections"]
            .as_array()
            .unwrap()
            .iter()
            .find(|item| item["kind"] == "face")
            .unwrap();
        assert_eq!(face["similarity"], Value::Null);
        assert_eq!(face["matched"], Value::Null);
    }

    #[tokio::test]
    async fn analytics_backfill_retries_failed_segments_and_summarizes_host_presence() {
        let (app, handles) = test_app_with_analytics_services();
        let cookie = login_cookie(&app, "admin").await;
        let (id, room_id) = create_test_room(&app, &cookie, "analysis-backfill1").await;
        let from = chrono::DateTime::from_timestamp(1_800_000_000, 0).unwrap();
        let to = from + chrono::Duration::seconds(7_200);
        let run = RecordingRun::start(room_id, Uuid::now_v7(), from);
        let mut segments = Vec::new();
        for (sequence, offset) in [10_i64, 20, 30, 40].into_iter().enumerate() {
            let start = from + chrono::Duration::seconds(offset);
            let mut segment = RecordingSegment::pending(
                run.id,
                sequence as u32,
                format!("recordings/{}/backfill-{sequence}.ts", run.id),
                "local".to_string(),
                "video/mp2t".to_string(),
                start,
                start + chrono::Duration::seconds(3),
            );
            segment.status = RecordingSegmentStatus::Ready;
            segment.byte_size = Some(7);
            segment.uploaded_at = Some(start + chrono::Duration::seconds(4));
            segments.push(segment);
        }
        {
            let mut state = handles.recording.state.lock().unwrap();
            state.runs.push(run);
            for segment in &segments {
                state
                    .objects
                    .insert(segment.object_key.clone(), b"ts-data".to_vec());
                state.segments.push(segment.clone());
            }
        }
        let analytics_store = handles.analytics.as_ref().expect("analytics is enabled");
        let states = vec![
            AnalysisSegmentState {
                segment_id: segments[0].id,
                started_at: segments[0].started_at,
                ended_at: segments[0].ended_at,
                latest_status: Some(AnalysisStatus::Completed),
                latest_matched_faces: 1,
            },
            AnalysisSegmentState {
                segment_id: segments[1].id,
                started_at: segments[1].started_at,
                ended_at: segments[1].ended_at,
                latest_status: None,
                latest_matched_faces: 0,
            },
            AnalysisSegmentState {
                segment_id: segments[2].id,
                started_at: segments[2].started_at,
                ended_at: segments[2].ended_at,
                latest_status: Some(AnalysisStatus::Failed),
                latest_matched_faces: 0,
            },
            AnalysisSegmentState {
                segment_id: segments[3].id,
                started_at: segments[3].started_at,
                ended_at: segments[3].ended_at,
                latest_status: Some(AnalysisStatus::Running),
                latest_matched_faces: 0,
            },
        ];
        analytics_store.set_segment_states(states);

        let from_text = from.to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
        let to_text = to.to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
        let summary_uri = format!(
            "{API_PREFIX}/rooms/{id}/analysis-summary?from={from_text}&to={to_text}&bucketSecs=3600"
        );
        let summary = send(&app, room_request(Method::GET, &summary_uri, &cookie, None)).await;
        assert_eq!(summary.status(), StatusCode::OK);
        let body = response_json(summary).await;
        assert_eq!(body["roomId"], room_id.to_string());
        assert_eq!(body["bucketSecs"], 3600);
        assert_eq!(body["totalSegments"], 4);
        assert_eq!(body["analyzedSegments"], 1);
        assert_eq!(body["runningSegments"], 1);
        assert_eq!(body["failedSegments"], 1);
        assert_eq!(body["unanalyzedSegments"], 1);
        assert_eq!(body["hostPresentSegments"], 1);
        assert_eq!(body["hostPresentSeconds"], 3);
        assert_eq!(body["buckets"].as_array().unwrap().len(), 2);
        assert_eq!(body["buckets"][0]["totalSegments"], 4);
        assert_eq!(body["buckets"][0]["hostPresentSegments"], 1);
        assert_eq!(body["buckets"][0]["hostPresentSeconds"], 3);
        assert_eq!(body["buckets"][1]["totalSegments"], 0);

        let backfill_uri = format!("{API_PREFIX}/rooms/{id}/analysis-backfills");
        let first = send(
            &app,
            room_request(
                Method::POST,
                &backfill_uri,
                &cookie,
                Some(json!({"from": from, "to": to, "limit": 20})),
            ),
        )
        .await;
        assert_eq!(first.status(), StatusCode::OK);
        let body = response_json(first).await;
        assert_eq!(body["retryFailed"], false);
        assert_eq!(body["selected"], 1);
        assert_eq!(body["completed"], 1);
        assert_eq!(body["failed"], 0);
        assert_eq!(body["limitReached"], false);
        assert_eq!(body["failures"].as_array().unwrap().len(), 0);

        let mut updated = { analytics_store.state.lock().unwrap().segment_states.clone() };
        updated[1].latest_status = Some(AnalysisStatus::Completed);
        analytics_store.set_segment_states(updated);
        let none_left = send(
            &app,
            room_request(
                Method::POST,
                &backfill_uri,
                &cookie,
                Some(json!({"from": from, "to": to})),
            ),
        )
        .await;
        assert_eq!(none_left.status(), StatusCode::OK);
        let body = response_json(none_left).await;
        assert_eq!(body["selected"], 0);
        assert_eq!(body["completed"], 0);

        let retry = send(
            &app,
            room_request(
                Method::POST,
                &backfill_uri,
                &cookie,
                Some(json!({"from": from, "to": to, "retryFailed": true})),
            ),
        )
        .await;
        assert_eq!(retry.status(), StatusCode::OK);
        let body = response_json(retry).await;
        assert_eq!(body["retryFailed"], true);
        assert_eq!(body["selected"], 1);
        assert_eq!(body["completed"], 1);
        assert_eq!(body["failed"], 0);

        let invalid_limit = send(
            &app,
            room_request(
                Method::POST,
                &backfill_uri,
                &cookie,
                Some(json!({"from": from, "to": to, "limit": 101})),
            ),
        )
        .await;
        assert_eq!(invalid_limit.status(), StatusCode::BAD_REQUEST);
        assert_eq!(
            response_json(invalid_limit).await["code"],
            "INVALID_ANALYSIS_RANGE"
        );

        let invalid_range = send(
            &app,
            room_request(
                Method::GET,
                &format!(
                    "{API_PREFIX}/rooms/{id}/analysis-summary?from={from_text}&to={from_text}"
                ),
                &cookie,
                None,
            ),
        )
        .await;
        assert_eq!(invalid_range.status(), StatusCode::BAD_REQUEST);
        assert_eq!(
            response_json(invalid_range).await["code"],
            "INVALID_ANALYSIS_RANGE"
        );
    }

    #[derive(Default)]
    struct FakeHostLiveRepository {
        state: Mutex<Option<HostLiveState>>,
        alerts: Mutex<Vec<HostLiveAlert>>,
    }

    #[async_trait]
    impl HostLiveRepository for FakeHostLiveRepository {
        async fn load_state(
            &self,
            room_id: Uuid,
        ) -> Result<Option<HostLiveState>, RepositoryError> {
            Ok(self
                .state
                .lock()
                .unwrap()
                .as_ref()
                .filter(|state| state.room_id == room_id)
                .cloned())
        }

        async fn save_state(&self, state: &HostLiveState) -> Result<(), RepositoryError> {
            *self.state.lock().unwrap() = Some(state.clone());
            Ok(())
        }

        async fn insert_alert(&self, alert: &HostLiveAlert) -> Result<(), RepositoryError> {
            self.alerts.lock().unwrap().push(alert.clone());
            Ok(())
        }

        async fn list_alerts(
            &self,
            room_id: Uuid,
            limit: u32,
            offset: u64,
        ) -> Result<Vec<HostLiveAlert>, RepositoryError> {
            let mut items: Vec<_> = self
                .alerts
                .lock()
                .unwrap()
                .iter()
                .filter(|alert| alert.room_id == room_id)
                .cloned()
                .collect();
            items.sort_by(|left, right| {
                right
                    .occurred_at
                    .cmp(&left.occurred_at)
                    .then_with(|| right.id.cmp(&left.id))
            });
            Ok(items
                .into_iter()
                .skip(offset as usize)
                .take(limit as usize)
                .collect())
        }

        async fn count_alerts(&self, room_id: Uuid) -> Result<u64, RepositoryError> {
            Ok(self
                .alerts
                .lock()
                .unwrap()
                .iter()
                .filter(|alert| alert.room_id == room_id)
                .count() as u64)
        }

        async fn list_due_alerts(
            &self,
            now: chrono::DateTime<chrono::Utc>,
            max_attempts: u32,
            limit: u32,
        ) -> Result<Vec<HostLiveAlert>, RepositoryError> {
            let mut items: Vec<_> = self
                .alerts
                .lock()
                .unwrap()
                .iter()
                .filter(|alert| {
                    alert.notified_at.is_none()
                        && alert.next_notification_at.is_some_and(|next| next <= now)
                        && alert.notification_attempts < max_attempts
                })
                .cloned()
                .collect();
            items.sort_by_key(|alert| (alert.next_notification_at, alert.occurred_at));
            items.truncate(limit as usize);
            Ok(items)
        }

        async fn update_alert_delivery(
            &self,
            alert: &HostLiveAlert,
        ) -> Result<(), RepositoryError> {
            let mut alerts = self.alerts.lock().unwrap();
            let Some(stored) = alerts.iter_mut().find(|stored| stored.id == alert.id) else {
                return Err(RepositoryError::InvalidData("alert missing".to_string()));
            };
            *stored = alert.clone();
            Ok(())
        }
    }

    #[tokio::test]
    async fn host_live_routes_require_admin_and_return_current_state_and_alerts() {
        let repository = Arc::new(FakeHostLiveRepository::default());
        let (app, _handles) = test_app_with_host_live(repository.clone());
        let unauthorized = send(
            &app,
            Request::builder()
                .uri(format!("{API_PREFIX}/rooms/{}/host-live", Uuid::nil()))
                .body(Body::empty())
                .unwrap(),
        )
        .await;
        assert_eq!(unauthorized.status(), StatusCode::UNAUTHORIZED);
        let cookie = login_cookie(&app, "admin").await;
        let (id, room_id) = create_test_room(&app, &cookie, "host-live-http1").await;
        let status_uri = format!("{API_PREFIX}/rooms/{id}/host-live");
        let response = send(&app, room_request(Method::GET, &status_uri, &cookie, None)).await;
        assert_eq!(response.status(), StatusCode::OK);
        let body = response_json(response).await;
        assert_eq!(body["roomId"], room_id.to_string());
        assert_eq!(body["state"], Value::Null);
        assert_eq!(body["faceBoxes"], Value::Array(Vec::new()));

        let now = chrono::DateTime::from_timestamp(1_800_000_000, 0).unwrap();
        let session_id = Uuid::now_v7();
        let state = HostLiveState {
            room_id,
            live_session_id: session_id,
            state: HostPresenceState::HostPresent,
            consecutive_present: 2,
            consecutive_absent: 0,
            last_sample_at: Some(now),
            last_person_detections: Some(2),
            last_matched_faces: Some(1),
            last_face_boxes: Some(vec![NormalizedBox {
                x1: 0.1,
                y1: 0.2,
                x2: 0.4,
                y2: 0.6,
            }]),
            last_error: None,
            changed_at: Some(now - chrono::Duration::seconds(10)),
            updated_at: now,
        };
        *repository.state.lock().unwrap() = Some(state);
        let mut older = HostLiveAlert::new(
            room_id,
            session_id,
            HostLiveAlertKind::HostLiveStarted,
            now - chrono::Duration::seconds(30),
            "face box detected".to_string(),
            2,
            1,
            Some(now - chrono::Duration::seconds(30)),
        );
        older.notified_at = Some(now - chrono::Duration::seconds(29));
        older.notification_attempts = 1;
        older.next_notification_at = None;
        let newer = HostLiveAlert::new(
            room_id,
            session_id,
            HostLiveAlertKind::HostLiveEnded,
            now,
            "no face box detected".to_string(),
            1,
            0,
            Some(now),
        );
        repository
            .alerts
            .lock()
            .unwrap()
            .extend([older.clone(), newer.clone()]);

        let response = send(&app, room_request(Method::GET, &status_uri, &cookie, None)).await;
        assert_eq!(response.status(), StatusCode::OK);
        let body = response_json(response).await;
        assert_eq!(body["state"], "host_present");
        assert_eq!(body["liveSessionId"], session_id.to_string());
        assert_eq!(body["consecutivePresent"], 2);
        assert_eq!(body["lastMatchedFaces"], 1);
        assert_eq!(body["faceBoxes"].as_array().unwrap().len(), 1);
        assert!((body["faceBoxes"][0]["x1"].as_f64().unwrap() - 0.1).abs() < 1e-6);
        assert!((body["faceBoxes"][0]["y2"].as_f64().unwrap() - 0.6).abs() < 1e-6);
        assert_eq!(body["lastError"], Value::Null);

        let alerts_uri = format!("{API_PREFIX}/rooms/{id}/host-live-alerts?page=1&size=1");
        let response = send(&app, room_request(Method::GET, &alerts_uri, &cookie, None)).await;
        assert_eq!(response.status(), StatusCode::OK);
        let body = response_json(response).await;
        assert_eq!(body["total"], 2);
        assert_eq!(body["items"].as_array().unwrap().len(), 1);
        assert_eq!(body["items"][0]["id"], newer.id.to_string());
        assert_eq!(body["items"][0]["kind"], "host_live_ended");
        assert_eq!(body["items"][0]["notifiedAt"], Value::Null);
        assert!(body["items"][0]["nextNotificationAt"].is_string());
        let second_page = format!("{API_PREFIX}/rooms/{id}/host-live-alerts?page=2&size=1");
        let response = send(&app, room_request(Method::GET, &second_page, &cookie, None)).await;
        assert_eq!(response.status(), StatusCode::OK);
        let body = response_json(response).await;
        assert_eq!(body["items"][0]["id"], older.id.to_string());
        assert_eq!(body["items"][0]["notificationAttempts"], 1);
        assert!(body["items"][0]["notifiedAt"].is_string());

        let disabled = test_app();
        let cookie = login_cookie(&disabled, "admin").await;
        let unavailable = send(
            &disabled,
            room_request(Method::GET, &status_uri, &cookie, None),
        )
        .await;
        assert_eq!(unavailable.status(), StatusCode::SERVICE_UNAVAILABLE);
        assert_eq!(
            response_json(unavailable).await["code"],
            "HOST_LIVE_DISABLED"
        );
    }

    #[tokio::test]
    async fn live_stream_route_requires_admin_and_returns_no_store_playback_url() {
        let (app, handles) = test_app_with_services();
        let nil_uri = format!("{API_PREFIX}/rooms/{}/live-stream", Uuid::nil());
        let anonymous = send(
            &app,
            Request::builder()
                .uri(&nil_uri)
                .body(Body::empty())
                .unwrap(),
        )
        .await;
        assert_eq!(anonymous.status(), StatusCode::UNAUTHORIZED);

        let user_cookie = login_cookie(&app, "user").await;
        let forbidden = send(
            &app,
            room_request(Method::GET, &nil_uri, &user_cookie, None),
        )
        .await;
        assert_eq!(forbidden.status(), StatusCode::FORBIDDEN);

        let cookie = login_cookie(&app, "admin").await;
        let missing = send(&app, room_request(Method::GET, &nil_uri, &cookie, None)).await;
        assert_eq!(missing.status(), StatusCode::NOT_FOUND);
        assert_eq!(response_json(missing).await["code"], "ROOM_NOT_FOUND");

        let (id, _) = create_test_room(&app, &cookie, "live-stream-http1").await;
        let uri = format!("{API_PREFIX}/rooms/{id}/live-stream");
        let offline = send(&app, room_request(Method::GET, &uri, &cookie, None)).await;
        assert_eq!(offline.status(), StatusCode::CONFLICT);
        assert_eq!(
            response_json(offline).await["code"],
            "LIVE_STREAM_UNAVAILABLE"
        );

        let url = "https://media.example.invalid/live.flv";
        handles.live_stream.set_url(Some(url));
        let response = send(&app, room_request(Method::GET, &uri, &cookie, None)).await;
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(
            response.headers().get(header::CACHE_CONTROL).unwrap(),
            "no-store"
        );
        assert_eq!(response_json(response).await["url"], url);
    }

    struct FakeEventOperationsRepository {
        outbox: Vec<OutboxRecord>,
        inbox: Vec<InboxRecord>,
        outbox_stats: OutboxStats,
        inbox_stats: InboxStats,
        outbox_requests: Mutex<Vec<(u32, u64)>>,
        inbox_requests: Mutex<Vec<(u32, u64)>>,
    }

    impl FakeEventOperationsRepository {
        fn new(
            outbox: Vec<OutboxRecord>,
            inbox: Vec<InboxRecord>,
            outbox_stats: OutboxStats,
            inbox_stats: InboxStats,
        ) -> Self {
            Self {
                outbox,
                inbox,
                outbox_stats,
                inbox_stats,
                outbox_requests: Mutex::new(Vec::new()),
                inbox_requests: Mutex::new(Vec::new()),
            }
        }
    }

    #[async_trait]
    impl EventOperationsRepository for FakeEventOperationsRepository {
        async fn outbox_stats(
            &self,
            _now: chrono::DateTime<chrono::Utc>,
        ) -> Result<OutboxStats, RepositoryError> {
            Ok(self.outbox_stats)
        }

        async fn count_outbox(&self) -> Result<u64, RepositoryError> {
            Ok(self.outbox.len() as u64)
        }

        async fn list_outbox(
            &self,
            limit: u32,
            offset: u64,
        ) -> Result<Vec<OutboxRecord>, RepositoryError> {
            self.outbox_requests.lock().unwrap().push((limit, offset));
            Ok(self
                .outbox
                .iter()
                .skip(offset as usize)
                .take(limit as usize)
                .cloned()
                .collect())
        }

        async fn inbox_stats(&self) -> Result<InboxStats, RepositoryError> {
            Ok(self.inbox_stats)
        }

        async fn count_inbox(&self) -> Result<u64, RepositoryError> {
            Ok(self.inbox.len() as u64)
        }

        async fn list_inbox(
            &self,
            limit: u32,
            offset: u64,
        ) -> Result<Vec<InboxRecord>, RepositoryError> {
            self.inbox_requests.lock().unwrap().push((limit, offset));
            Ok(self
                .inbox
                .iter()
                .skip(offset as usize)
                .take(limit as usize)
                .cloned()
                .collect())
        }
    }

    struct FakeDeadLetters {
        views: Vec<DeadLetterView>,
        report: ReplayReport,
        list_limits: Mutex<Vec<u16>>,
        replay_limits: Mutex<Vec<u16>>,
    }

    #[async_trait]
    impl DeadLetterOperations for FakeDeadLetters {
        async fn list_dead_letters(
            &self,
            limit: u16,
        ) -> Result<Vec<DeadLetterView>, EventOperationsError> {
            self.list_limits.lock().unwrap().push(limit);
            Ok(self.views.clone())
        }

        async fn replay_dead_letters(
            &self,
            limit: u16,
        ) -> Result<ReplayReport, EventOperationsError> {
            self.replay_limits.lock().unwrap().push(limit);
            Ok(self.report)
        }
    }

    #[tokio::test]
    async fn event_operations_are_admin_only_and_expose_backlog_inbox_and_dlq_replay() {
        let now = chrono::DateTime::from_timestamp(1_800_000_000, 0).unwrap();
        let message_id = Uuid::now_v7();
        let outbox = OutboxRecord {
            id: Uuid::now_v7(),
            message_id,
            dedup_key: "recording:segment:ready".to_string(),
            event_type: "insight.recording.segment_ready".to_string(),
            attempts: 2,
            available_at: now,
            claimed_by: Some("relay-test".to_string()),
            claimed_until: Some(now + chrono::Duration::seconds(30)),
            last_error: Some("publish timed out".to_string()),
            published_at: None,
            created_at: now - chrono::Duration::seconds(100),
        };
        let inbox = InboxRecord {
            consumer_name: "insight.worker.analytics".to_string(),
            message_id,
            claimed_at: now,
            completed_at: None,
        };
        let repository = Arc::new(FakeEventOperationsRepository::new(
            vec![outbox.clone()],
            vec![inbox.clone()],
            OutboxStats {
                pending: 1,
                scheduled: 2,
                claimed: 3,
                published: 4,
            },
            InboxStats {
                in_progress: 1,
                completed: 5,
            },
        ));
        let dead_message_id = Uuid::now_v7();
        let dead_letters = Arc::new(FakeDeadLetters {
            views: vec![DeadLetterView {
                message_id: Some(dead_message_id),
                event_type: Some("insight.recording.segment_ready".to_string()),
                retry_count: 4,
                redelivered: true,
                payload: "{\"probe\":true}".to_string(),
            }],
            report: ReplayReport {
                replayed: 2,
                skipped: 1,
            },
            list_limits: Mutex::new(Vec::new()),
            replay_limits: Mutex::new(Vec::new()),
        });
        let service = Arc::new(EventOperationsService::new(
            repository.clone(),
            Some(dead_letters.clone()),
        ));
        let (app, _handles) = test_app_with_operations(service);
        let unauthorized = send(
            &app,
            Request::builder()
                .uri(format!("{API_PREFIX}/operations/outbox"))
                .body(Body::empty())
                .unwrap(),
        )
        .await;
        assert_eq!(unauthorized.status(), StatusCode::UNAUTHORIZED);
        let cookie = login_cookie(&app, "admin").await;

        let response = send(
            &app,
            room_request(
                Method::GET,
                &format!("{API_PREFIX}/operations/outbox?page=1&size=1"),
                &cookie,
                None,
            ),
        )
        .await;
        assert_eq!(response.status(), StatusCode::OK);
        let body = response_json(response).await;
        assert_eq!(body["counts"]["pending"], 1);
        assert_eq!(body["counts"]["scheduled"], 2);
        assert_eq!(body["counts"]["claimed"], 3);
        assert_eq!(body["counts"]["published"], 4);
        assert_eq!(body["total"], 1);
        assert_eq!(body["page"], 1);
        assert_eq!(body["size"], 1);
        assert_eq!(body["items"][0]["messageId"], message_id.to_string());
        assert_eq!(body["items"][0]["attempts"], 2);
        assert_eq!(body["items"][0]["lastError"], "publish timed out");
        assert_eq!(*repository.outbox_requests.lock().unwrap(), vec![(1, 0)]);

        let response = send(
            &app,
            room_request(
                Method::GET,
                &format!("{API_PREFIX}/operations/inbox?page=1&size=1"),
                &cookie,
                None,
            ),
        )
        .await;
        assert_eq!(response.status(), StatusCode::OK);
        let body = response_json(response).await;
        assert_eq!(body["counts"]["inProgress"], 1);
        assert_eq!(body["counts"]["completed"], 5);
        assert_eq!(body["items"][0]["consumerName"], inbox.consumer_name);
        assert_eq!(body["items"][0]["messageId"], message_id.to_string());
        assert_eq!(body["items"][0]["completedAt"], Value::Null);
        assert_eq!(*repository.inbox_requests.lock().unwrap(), vec![(1, 0)]);

        let response = send(
            &app,
            room_request(
                Method::GET,
                &format!("{API_PREFIX}/operations/dead-letters?limit=500"),
                &cookie,
                None,
            ),
        )
        .await;
        assert_eq!(response.status(), StatusCode::OK);
        let body = response_json(response).await;
        assert_eq!(body["count"], 1);
        assert_eq!(body["items"][0]["messageId"], dead_message_id.to_string());
        assert_eq!(body["items"][0]["retryCount"], 4);
        assert_eq!(body["items"][0]["redelivered"], true);
        assert_eq!(body["items"][0]["payload"], "{\"probe\":true}");
        assert_eq!(*dead_letters.list_limits.lock().unwrap(), vec![100]);

        let response = send(
            &app,
            room_request(
                Method::POST,
                &format!("{API_PREFIX}/operations/dead-letters/replay"),
                &cookie,
                Some(json!({"limit": 0})),
            ),
        )
        .await;
        assert_eq!(response.status(), StatusCode::OK);
        let body = response_json(response).await;
        assert_eq!(body["replayed"], 2);
        assert_eq!(body["skipped"], 1);
        assert_eq!(*dead_letters.replay_limits.lock().unwrap(), vec![1]);

        let without_broker = Arc::new(EventOperationsService::new(repository, None));
        let (app, _handles) = test_app_with_operations(without_broker);
        let cookie = login_cookie(&app, "admin").await;
        let unavailable = send(
            &app,
            room_request(
                Method::GET,
                &format!("{API_PREFIX}/operations/dead-letters"),
                &cookie,
                None,
            ),
        )
        .await;
        assert_eq!(unavailable.status(), StatusCode::SERVICE_UNAVAILABLE);
        assert_eq!(
            response_json(unavailable).await["code"],
            "EVENT_BROKER_UNAVAILABLE"
        );
    }

    #[tokio::test]
    async fn object_storage_settings_require_an_admin_session() {
        let app = test_app();
        let path = format!("{API_PREFIX}/settings/object-storage");
        let anonymous = send(&app, room_request(Method::GET, &path, "", None)).await;
        assert_eq!(anonymous.status(), StatusCode::UNAUTHORIZED);

        let user_cookie = login_cookie(&app, "user").await;
        let forbidden = send(&app, room_request(Method::GET, &path, &user_cookie, None)).await;
        assert_eq!(forbidden.status(), StatusCode::FORBIDDEN);

        let admin_cookie = login_cookie(&app, "admin").await;
        let response = send(&app, room_request(Method::GET, &path, &admin_cookie, None)).await;
        assert_eq!(response.status(), StatusCode::OK);
        let body = response_json(response).await;
        assert_eq!(body["provider"], "filesystem");
        assert_eq!(body["bucket"], "local");
        assert_eq!(body["source"], "environment");
        assert_eq!(body["credentialsConfigured"], false);
        assert_eq!(body["credentialKeyConfigured"], true);
        assert!(body.get("accessKeyId").is_none());
        assert!(body.get("secretAccessKey").is_none());
    }

    #[tokio::test]
    async fn admin_can_save_and_probe_object_storage_settings_without_credential_echo() {
        let app = test_app();
        let cookie = login_cookie(&app, "admin").await;
        let path = format!("{API_PREFIX}/settings/object-storage");

        let invalid = send(
            &app,
            room_request(
                Method::PUT,
                &path,
                &cookie,
                Some(json!({
                    "provider": "s3",
                    "bucket": "recorded",
                    "endpoint": "https://s3.example",
                    "region": "us-east-1"
                })),
            ),
        )
        .await;
        assert_eq!(invalid.status(), StatusCode::BAD_REQUEST);
        assert_eq!(
            response_json(invalid).await["code"],
            "INVALID_STORAGE_SETTINGS"
        );

        let saved = send(
            &app,
            room_request(
                Method::PUT,
                &path,
                &cookie,
                Some(json!({
                    "provider": "filesystem",
                    "bucket": "recorded",
                    "root": "data/recordings",
                    "accessKeyId": "not-echoed-access",
                    "secretAccessKey": "not-echoed-secret"
                })),
            ),
        )
        .await;
        assert_eq!(saved.status(), StatusCode::OK);
        let body = response_json(saved).await;
        assert_eq!(body["provider"], "filesystem");
        assert_eq!(body["bucket"], "recorded");
        assert_eq!(body["source"], "database");
        assert_eq!(body["credentialsConfigured"], true);
        assert!(body.get("accessKeyId").is_none());
        assert!(body.get("secretAccessKey").is_none());
        assert!(!body.to_string().contains("not-echoed"));

        let probe = send(
            &app,
            room_request(
                Method::POST,
                &format!("{path}/test"),
                &cookie,
                Some(json!({
                    "provider": "filesystem",
                    "bucket": "recorded",
                    "root": "data/recordings"
                })),
            ),
        )
        .await;
        assert_eq!(probe.status(), StatusCode::NO_CONTENT);

        let remote = send(
            &app,
            room_request(
                Method::PUT,
                &path,
                &cookie,
                Some(json!({
                    "provider": "s3",
                    "bucket": "recorded",
                    "endpoint": "https://s3.example",
                    "region": "us-east-1",
                    "accessKeyId": "remote-access",
                    "secretAccessKey": "remote-secret"
                })),
            ),
        )
        .await;
        assert_eq!(remote.status(), StatusCode::OK);
        assert_eq!(response_json(remote).await["provider"], "s3");

        let retained = send(
            &app,
            room_request(
                Method::PUT,
                &path,
                &cookie,
                Some(json!({
                    "provider": "s3",
                    "bucket": "next-recorded",
                    "endpoint": "https://s3.example",
                    "region": "us-east-1",
                    "accessKeyId": "",
                    "secretAccessKey": ""
                })),
            ),
        )
        .await;
        assert_eq!(retained.status(), StatusCode::OK);
        let body = response_json(retained).await;
        assert_eq!(body["bucket"], "next-recorded");
        assert_eq!(body["credentialsConfigured"], true);

        let bad_provider = send(
            &app,
            room_request(
                Method::PUT,
                &path,
                &cookie,
                Some(json!({"provider": "minio", "bucket": "recorded"})),
            ),
        )
        .await;
        assert_eq!(bad_provider.status(), StatusCode::BAD_REQUEST);
        assert_eq!(
            response_json(bad_provider).await["code"],
            "INVALID_STORAGE_SETTINGS"
        );
    }

    #[tokio::test]
    async fn agent_device_routes_require_device_token_and_register_is_public() {
        let app = test_app();
        let anonymous = send(
            &app,
            Request::builder()
                .method(Method::POST)
                .uri(format!("{API_PREFIX}/agent/heartbeat"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from("{}"))
                .unwrap(),
        )
        .await;
        assert_eq!(anonymous.status(), StatusCode::UNAUTHORIZED);
        assert_eq!(
            response_json(anonymous).await["code"],
            "INVALID_DEVICE_TOKEN"
        );

        let wrong_token = send(
            &app,
            Request::builder()
                .method(Method::GET)
                .uri(format!("{API_PREFIX}/agent/control"))
                .header(header::AUTHORIZATION, format!("Bearer {}", "a".repeat(64)))
                .body(Body::empty())
                .unwrap(),
        )
        .await;
        assert_eq!(wrong_token.status(), StatusCode::UNAUTHORIZED);
        assert_eq!(
            response_json(wrong_token).await["code"],
            "INVALID_DEVICE_TOKEN"
        );

        let register = send(
            &app,
            Request::builder()
                .method(Method::POST)
                .uri(format!("{API_PREFIX}/agent/register"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({
                        "enrollmentToken": "test-token",
                        "deviceUid": "device-uid-0001",
                        "hostname": "host-1",
                        "os": "macos",
                        "osVersion": "15.2",
                        "arch": "aarch64",
                        "agentVersion": "0.1.0"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await;
        assert_eq!(register.status(), StatusCode::SERVICE_UNAVAILABLE);
        assert_eq!(
            response_json(register).await["code"],
            "ENDPOINT_ENROLLMENT_DISABLED"
        );
    }

    #[tokio::test]
    async fn employee_routes_require_admin_and_list_empty_page() {
        let app = test_app();
        let path = format!("{API_PREFIX}/employees");
        let anonymous = send(&app, room_request(Method::GET, &path, "", None)).await;
        assert_eq!(anonymous.status(), StatusCode::UNAUTHORIZED);
        let user_cookie = login_cookie(&app, "user").await;
        let forbidden = send(&app, room_request(Method::GET, &path, &user_cookie, None)).await;
        assert_eq!(forbidden.status(), StatusCode::FORBIDDEN);
        let admin_cookie = login_cookie(&app, "admin").await;
        let response = send(&app, room_request(Method::GET, &path, &admin_cookie, None)).await;
        assert_eq!(response.status(), StatusCode::OK);
        let body = response_json(response).await;
        assert_eq!(body["items"], json!([]));
        assert_eq!(body["total"], 0);
        assert_eq!(body["page"], 1);
        assert_eq!(body["size"], 20);
    }
    #[tokio::test]
    async fn configuration_routes_manage_layers_and_redact_secrets() {
        let app = test_app();
        let real_path = format!("{API_PREFIX}/config/global");
        let anonymous = send(&app, room_request(Method::GET, &real_path, "", None)).await;
        assert_eq!(anonymous.status(), StatusCode::UNAUTHORIZED);
        let user_cookie = login_cookie(&app, "user").await;
        let forbidden = send(
            &app,
            room_request(Method::GET, &real_path, &user_cookie, None),
        )
        .await;
        assert_eq!(forbidden.status(), StatusCode::FORBIDDEN);

        let cookie = login_cookie(&app, "admin").await;
        let updated = send(
            &app,
            room_request(
                Method::PUT,
                &real_path,
                &cookie,
                Some(json!({"config": {"pollIntervalSecs": 30}})),
            ),
        )
        .await;
        assert_eq!(updated.status(), StatusCode::OK);
        let body = response_json(updated).await;
        assert_eq!(body["config"]["pollIntervalSecs"], 30);

        let template = send(
            &app,
            room_request(
                Method::POST,
                &format!("{API_PREFIX}/config/templates"),
                &cookie,
                Some(json!({
                    "name": "Default",
                    "platform": "douyin",
                    "config": {"downloadEngine": "ffmpeg"}
                })),
            ),
        )
        .await;
        assert_eq!(template.status(), StatusCode::CREATED);
        let template = response_json(template).await;
        let template_id = template["id"].as_str().unwrap().to_string();
        assert_eq!(template["platform"], "douyin");

        let templates = send(
            &app,
            room_request(
                Method::GET,
                &format!("{API_PREFIX}/config/templates"),
                &cookie,
                None,
            ),
        )
        .await;
        assert_eq!(templates.status(), StatusCode::OK);
        let templates = response_json(templates).await;
        assert_eq!(templates["total"], 1);
        assert_eq!(templates["items"][0]["name"], "Default");

        let platform = send(
            &app,
            room_request(
                Method::PUT,
                &format!("{API_PREFIX}/config/platforms/douyin"),
                &cookie,
                Some(json!({"config": {"pollIntervalSecs": 45}})),
            ),
        )
        .await;
        assert_eq!(platform.status(), StatusCode::OK);

        let proxy = send(
            &app,
            room_request(
                Method::POST,
                &format!("{API_PREFIX}/config/proxies"),
                &cookie,
                Some(json!({
                    "name": "Tokyo",
                    "scheme": "socks5h",
                    "host": "proxy.example",
                    "port": 1080,
                    "username": "alice",
                    "password": "proxy-super-secret"
                })),
            ),
        )
        .await;
        assert_eq!(proxy.status(), StatusCode::CREATED);
        let proxy = response_json(proxy).await;
        assert_eq!(proxy["hasPassword"], true);
        assert!(proxy.get("password").is_none());
        assert!(!proxy.to_string().contains("proxy-super-secret"));
        let proxy_id = proxy["id"].as_str().unwrap().to_string();

        let proxy_update = send(
            &app,
            room_request(
                Method::PUT,
                &format!("{API_PREFIX}/config/proxies/{proxy_id}"),
                &cookie,
                Some(json!({
                    "name": "Tokyo",
                    "scheme": "socks5h",
                    "host": "proxy.example",
                    "port": 1080,
                    "username": "alice"
                })),
            ),
        )
        .await;
        assert_eq!(proxy_update.status(), StatusCode::OK);
        let proxy_update = response_json(proxy_update).await;
        assert_eq!(proxy_update["hasPassword"], true);

        let account = send(
            &app,
            room_request(
                Method::POST,
                &format!("{API_PREFIX}/config/accounts"),
                &cookie,
                Some(json!({
                    "platform": "douyin",
                    "name": "main",
                    "enabled": true,
                    "cookie": "account-cookie-secret",
                    "token": "account-token-secret",
                    "refreshToken": "account-refresh-secret",
                    "priority": 5,
                    "proxyRoute": "inherit",
                    "usePurpose": {"check": true, "record": true, "danmaku": true}
                })),
            ),
        )
        .await;
        assert_eq!(account.status(), StatusCode::CREATED);
        let account = response_json(account).await;
        assert_eq!(account["hasCookie"], true);
        assert_eq!(account["hasToken"], true);
        assert_eq!(account["hasRefreshToken"], true);
        let account_text = account.to_string();
        assert!(!account_text.contains("account-cookie-secret"));
        assert!(!account_text.contains("account-token-secret"));
        assert!(!account_text.contains("account-refresh-secret"));
        let account_id = account["id"].as_str().unwrap().to_string();

        let account_update = send(
            &app,
            room_request(
                Method::PUT,
                &format!("{API_PREFIX}/config/accounts/{account_id}"),
                &cookie,
                Some(json!({
                    "platform": "douyin",
                    "name": "main",
                    "enabled": true,
                    "priority": 6,
                    "proxyRoute": "direct",
                    "usePurpose": {"check": true, "record": true, "danmaku": true}
                })),
            ),
        )
        .await;
        assert_eq!(account_update.status(), StatusCode::OK);
        let account_update = response_json(account_update).await;
        assert_eq!(account_update["hasCookie"], true);
        assert_eq!(account_update["proxyRoute"], "direct");

        let schedule = send(
            &app,
            room_request(
                Method::POST,
                &format!("{API_PREFIX}/config/schedules"),
                &cookie,
                Some(json!({
                    "name": "night",
                    "enabled": true,
                    "weeklyWindows": [{
                        "daysOfWeek": ["monday"],
                        "startTime": "22:00",
                        "endTime": "02:00"
                    }],
                    "categories": ["gaming"]
                })),
            ),
        )
        .await;
        assert_eq!(schedule.status(), StatusCode::CREATED);
        let schedule = response_json(schedule).await;
        assert_eq!(schedule["weeklyWindows"][0]["startTime"], "22:00:00");

        let room_id = Uuid::now_v7();
        let room_config = send(
            &app,
            room_request(
                Method::PUT,
                &format!("{API_PREFIX}/config/rooms/{room_id}"),
                &cookie,
                Some(json!({
                    "templateId": template_id,
                    "config": {"pollIntervalSecs": 5}
                })),
            ),
        )
        .await;
        assert_eq!(room_config.status(), StatusCode::OK);

        let effective = send(
            &app,
            room_request(
                Method::GET,
                &format!("{API_PREFIX}/config/effective?platform=douyin&roomId={room_id}"),
                &cookie,
                None,
            ),
        )
        .await;
        assert_eq!(effective.status(), StatusCode::OK);
        let effective = response_json(effective).await;
        assert_eq!(effective["pollIntervalSecs"], 5);
        assert_eq!(effective["downloadEngine"], "ffmpeg");
        assert_eq!(effective["templateId"], template_id);

        let deleted = send(
            &app,
            room_request(
                Method::DELETE,
                &format!("{API_PREFIX}/config/templates/{template_id}"),
                &cookie,
                None,
            ),
        )
        .await;
        assert_eq!(deleted.status(), StatusCode::NO_CONTENT);
    }

    #[tokio::test]
    async fn notification_routes_redact_secrets_and_preserve_on_update() {
        let app = test_app();
        let cookie = login_cookie(&app, "admin").await;
        let created = send(
            &app,
            room_request(
                Method::POST,
                &format!("{API_PREFIX}/notifications/channels"),
                &cookie,
                Some(json!({
                    "name": "hooks",
                    "enabled": true,
                    "minPriority": 5,
                    "language": "en",
                    "config": {
                        "type": "webhook",
                        "url": "https://example.test/hook?token=secret-url",
                        "method": "POST",
                        "headers": [{"name": "Authorization", "value": "secret-header"}],
                        "auth": {"type": "bearer", "token": "secret-token"},
                        "timeoutSecs": 10,
                        "proxy": {"kind": "direct"}
                    },
                    "subscriptions": {"eventKinds": ["test"], "categories": []}
                })),
            ),
        )
        .await;
        assert_eq!(created.status(), StatusCode::CREATED);
        let created = response_json(created).await;
        let id = created["id"].as_str().unwrap().to_string();
        assert_eq!(created["config"]["type"], "webhook");
        assert_eq!(created["config"]["urlConfigured"], true);
        assert_eq!(created["config"]["authConfigured"], true);
        assert_eq!(created["config"]["authType"], "bearer");
        assert!(created["config"].get("url").is_none());
        assert!(created["config"]["headers"][0].get("value").is_none());
        let text = created.to_string();
        assert!(!text.contains("secret-url"));
        assert!(!text.contains("secret-header"));
        assert!(!text.contains("secret-token"));

        let updated = send(
            &app,
            room_request(
                Method::PUT,
                &format!("{API_PREFIX}/notifications/channels/{id}"),
                &cookie,
                Some(json!({
                    "name": "hooks-renamed",
                    "enabled": true,
                    "minPriority": 5,
                    "language": "en",
                    "config": {
                        "type": "webhook",
                        "method": "PUT",
                        "headers": [{"name": "X-Test"}],
                        "timeoutSecs": 20
                    },
                    "subscriptions": {"eventKinds": ["test"], "categories": []}
                })),
            ),
        )
        .await;
        assert_eq!(updated.status(), StatusCode::OK);
        let updated = response_json(updated).await;
        assert_eq!(updated["name"], "hooks-renamed");
        assert_eq!(updated["config"]["method"], "PUT");
        assert_eq!(updated["config"]["urlConfigured"], true);
        assert_eq!(updated["config"]["authConfigured"], true);
        assert_eq!(updated["config"]["headers"][0]["name"], "X-Test");
        assert_eq!(updated["config"]["timeoutSecs"], 20);

        let tested = send(
            &app,
            room_request(
                Method::POST,
                &format!("{API_PREFIX}/notifications/channels/{id}/test"),
                &cookie,
                None,
            ),
        )
        .await;
        assert_eq!(tested.status(), StatusCode::OK);
        let tested = response_json(tested).await;
        assert_eq!(tested["status"], "delivered");

        let stats = send(
            &app,
            room_request(
                Method::GET,
                &format!("{API_PREFIX}/notifications/stats"),
                &cookie,
                None,
            ),
        )
        .await;
        assert_eq!(stats.status(), StatusCode::OK);
        let stats = response_json(stats).await;
        assert_eq!(stats["queued"], 1);
        assert_eq!(stats["delivered"], 1);

        let events = send(
            &app,
            room_request(
                Method::GET,
                &format!("{API_PREFIX}/notifications/events"),
                &cookie,
                None,
            ),
        )
        .await;
        assert_eq!(events.status(), StatusCode::OK);
        let events = response_json(events).await;
        assert_eq!(events["items"].as_array().unwrap().len(), 1);
        assert_eq!(events["hasMore"], false);

        let deliveries = send(
            &app,
            room_request(
                Method::GET,
                &format!(
                    "{API_PREFIX}/notifications/deliveries?eventId={}",
                    tested["eventId"].as_str().unwrap()
                ),
                &cookie,
                None,
            ),
        )
        .await;
        assert_eq!(deliveries.status(), StatusCode::OK);
        let deliveries = response_json(deliveries).await;
        assert_eq!(deliveries["items"].as_array().unwrap().len(), 1);

        let deleted = send(
            &app,
            room_request(
                Method::DELETE,
                &format!("{API_PREFIX}/notifications/channels/{id}"),
                &cookie,
                None,
            ),
        )
        .await;
        assert_eq!(deleted.status(), StatusCode::NO_CONTENT);
    }

    #[tokio::test]
    async fn workflow_routes_validate_crud_and_execute_tasks() {
        let app = test_app();
        let cookie = login_cookie(&app, "admin").await;
        let workflow = json!({
            "name": "remux",
            "triggerStage": "segment",
            "steps": [{
                "id": "step1",
                "processor": "remux",
                "config": {},
                "dependsOn": []
            }],
            "settings": {}
        });
        let valid = send(
            &app,
            room_request(
                Method::POST,
                &format!("{API_PREFIX}/workflows/validate"),
                &cookie,
                Some(workflow.clone()),
            ),
        )
        .await;
        assert_eq!(valid.status(), StatusCode::OK);
        assert_eq!(response_json(valid).await["valid"], true);

        let mut invalid = workflow.clone();
        invalid["name"] = json!("");
        let invalid = send(
            &app,
            room_request(
                Method::POST,
                &format!("{API_PREFIX}/workflows/validate"),
                &cookie,
                Some(invalid),
            ),
        )
        .await;
        assert_eq!(invalid.status(), StatusCode::BAD_REQUEST);
        assert_eq!(response_json(invalid).await["code"], "WORKFLOW_NAME_EMPTY");

        let created = send(
            &app,
            room_request(
                Method::POST,
                &format!("{API_PREFIX}/workflows"),
                &cookie,
                Some(workflow.clone()),
            ),
        )
        .await;
        assert_eq!(created.status(), StatusCode::CREATED);
        let created = response_json(created).await;
        let workflow_id = created["id"].as_str().unwrap().to_string();
        assert_eq!(created["name"], "remux");

        let task = send(
            &app,
            room_request(
                Method::POST,
                &format!("{API_PREFIX}/workflow-tasks"),
                &cookie,
                Some(json!({
                    "workflowId": workflow_id,
                    "inputs": ["/tmp/example.flv"],
                    "metadata": {"streamerName": "Alice"}
                })),
            ),
        )
        .await;
        assert_eq!(task.status(), StatusCode::CREATED);
        let task = response_json(task).await;
        let task_id = task["id"].as_str().unwrap().to_string();
        assert_eq!(task["metadata"]["streamerName"], "Alice");

        let mut detail = Value::Null;
        for _ in 0..100 {
            let response = send(
                &app,
                room_request(
                    Method::GET,
                    &format!("{API_PREFIX}/workflow-tasks/{task_id}"),
                    &cookie,
                    None,
                ),
            )
            .await;
            assert_eq!(response.status(), StatusCode::OK);
            detail = response_json(response).await;
            let status = detail["task"]["status"].as_str().unwrap();
            if status != "pending" && status != "running" {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        assert_eq!(detail["task"]["status"], "succeeded");
        assert_eq!(detail["steps"][0]["status"], "succeeded");
        assert_eq!(detail["steps"][0]["processor"], "remux");

        let tasks = send(
            &app,
            room_request(
                Method::GET,
                &format!("{API_PREFIX}/workflow-tasks"),
                &cookie,
                None,
            ),
        )
        .await;
        assert_eq!(tasks.status(), StatusCode::OK);
        let tasks = response_json(tasks).await;
        assert_eq!(tasks["total"], 1);
        assert_eq!(tasks["items"].as_array().unwrap().len(), 1);

        let cancel = send(
            &app,
            room_request(
                Method::POST,
                &format!("{API_PREFIX}/workflow-tasks/{task_id}/cancel"),
                &cookie,
                None,
            ),
        )
        .await;
        assert_eq!(cancel.status(), StatusCode::CONFLICT);
        assert_eq!(
            response_json(cancel).await["code"],
            "WORKFLOW_TASK_NOT_ACTIVE"
        );

        let deleted = send(
            &app,
            room_request(
                Method::DELETE,
                &format!("{API_PREFIX}/workflows/{workflow_id}"),
                &cookie,
                None,
            ),
        )
        .await;
        assert_eq!(deleted.status(), StatusCode::NO_CONTENT);
    }

    #[tokio::test]
    async fn workflow_preset_and_recipe_routes_support_crud() {
        let app = test_app();
        let cookie = login_cookie(&app, "admin").await;

        let preset = json!({
            "name": "zip archive",
            "description": "compress output",
            "processor": "archive",
            "config": { "compression_level": 3 }
        });
        let invalid_preset = send(
            &app,
            room_request(
                Method::POST,
                &format!("{API_PREFIX}/workflow-presets"),
                &cookie,
                Some(json!({
                    "name": "",
                    "processor": "archive",
                    "config": { "compression_level": 3 }
                })),
            ),
        )
        .await;
        assert_eq!(invalid_preset.status(), StatusCode::BAD_REQUEST);
        assert_eq!(
            response_json(invalid_preset).await["code"],
            "OPERATION_PRESET_NAME_EMPTY"
        );

        let created = send(
            &app,
            room_request(
                Method::POST,
                &format!("{API_PREFIX}/workflow-presets"),
                &cookie,
                Some(preset),
            ),
        )
        .await;
        assert_eq!(created.status(), StatusCode::CREATED);
        let preset_id = {
            let location = created
                .headers()
                .get(header::LOCATION)
                .unwrap()
                .to_str()
                .unwrap()
                .to_string();
            let created = response_json(created).await;
            let id = created["id"].as_str().unwrap().to_string();
            assert_eq!(location, format!("{API_PREFIX}/workflow-presets/{id}"));
            assert_eq!(created["name"], "zip archive");
            assert_eq!(created["processor"], "archive");
            assert_eq!(created["builtIn"], false);
            assert!(created["createdAt"].is_string());
            assert!(created["updatedAt"].is_string());
            let created_at = created["createdAt"].as_str().unwrap().to_string();
            (id, created_at)
        };
        let (preset_id, preset_created_at) = preset_id;

        let listed = send(
            &app,
            room_request(
                Method::GET,
                &format!("{API_PREFIX}/workflow-presets?page=1&size=10"),
                &cookie,
                None,
            ),
        )
        .await;
        assert_eq!(listed.status(), StatusCode::OK);
        let listed = response_json(listed).await;
        assert_eq!(listed["items"].as_array().unwrap().len(), 1);
        assert_eq!(listed["page"], 1);
        assert_eq!(listed["size"], 10);
        assert_eq!(listed["hasMore"], false);

        let updated = send(
            &app,
            room_request(
                Method::PUT,
                &format!("{API_PREFIX}/workflow-presets/{preset_id}"),
                &cookie,
                Some(json!({
                    "name": "updated archive",
                    "processor": "archive",
                    "config": { "compression_level": 5 }
                })),
            ),
        )
        .await;
        assert_eq!(updated.status(), StatusCode::OK);
        let updated = response_json(updated).await;
        assert_eq!(updated["id"].as_str().unwrap(), preset_id);
        assert_eq!(updated["name"], "updated archive");
        assert_eq!(updated["description"], Value::Null);
        assert_eq!(updated["builtIn"], false);
        assert_eq!(updated["createdAt"].as_str().unwrap(), preset_created_at);

        let fetched = send(
            &app,
            room_request(
                Method::GET,
                &format!("{API_PREFIX}/workflow-presets/{preset_id}"),
                &cookie,
                None,
            ),
        )
        .await;
        assert_eq!(fetched.status(), StatusCode::OK);
        assert_eq!(response_json(fetched).await["name"], "updated archive");

        let deleted = send(
            &app,
            room_request(
                Method::DELETE,
                &format!("{API_PREFIX}/workflow-presets/{preset_id}"),
                &cookie,
                None,
            ),
        )
        .await;
        assert_eq!(deleted.status(), StatusCode::NO_CONTENT);
        let missing = send(
            &app,
            room_request(
                Method::GET,
                &format!("{API_PREFIX}/workflow-presets/{preset_id}"),
                &cookie,
                None,
            ),
        )
        .await;
        assert_eq!(missing.status(), StatusCode::NOT_FOUND);
        assert_eq!(
            response_json(missing).await["code"],
            "OPERATION_PRESET_NOT_FOUND"
        );

        let invalid_recipe = send(
            &app,
            room_request(
                Method::POST,
                &format!("{API_PREFIX}/workflow-recipes"),
                &cookie,
                Some(json!({ "name": "empty recipe", "stages": [] })),
            ),
        )
        .await;
        assert_eq!(invalid_recipe.status(), StatusCode::BAD_REQUEST);
        assert_eq!(
            response_json(invalid_recipe).await["code"],
            "RECIPE_STAGES_EMPTY"
        );

        let recipe = json!({
            "name": "segment recipe",
            "description": "remux segments",
            "stages": [{
                "stage": "segment",
                "workflow": {
                    "name": "remux stage",
                    "triggerStage": "segment",
                    "steps": [{
                        "id": "step1",
                        "processor": "remux",
                        "config": {},
                        "dependsOn": []
                    }],
                    "settings": {}
                }
            }]
        });
        let created = send(
            &app,
            room_request(
                Method::POST,
                &format!("{API_PREFIX}/workflow-recipes"),
                &cookie,
                Some(recipe),
            ),
        )
        .await;
        assert_eq!(created.status(), StatusCode::CREATED);
        let (recipe_id, stage_workflow_id, recipe_created_at) = {
            let location = created
                .headers()
                .get(header::LOCATION)
                .unwrap()
                .to_str()
                .unwrap()
                .to_string();
            let created = response_json(created).await;
            let id = created["id"].as_str().unwrap().to_string();
            assert_eq!(location, format!("{API_PREFIX}/workflow-recipes/{id}"));
            assert_eq!(created["name"], "segment recipe");
            assert_eq!(created["builtIn"], false);
            let stage_workflow_id = created["stages"][0]["workflow"]["id"]
                .as_str()
                .unwrap()
                .to_string();
            let created_at = created["createdAt"].as_str().unwrap().to_string();
            (id, stage_workflow_id, created_at)
        };

        let listed = send(
            &app,
            room_request(
                Method::GET,
                &format!("{API_PREFIX}/workflow-recipes?page=1&size=10"),
                &cookie,
                None,
            ),
        )
        .await;
        assert_eq!(listed.status(), StatusCode::OK);
        let listed = response_json(listed).await;
        assert_eq!(listed["items"].as_array().unwrap().len(), 1);
        assert_eq!(listed["hasMore"], false);

        let updated = send(
            &app,
            room_request(
                Method::PUT,
                &format!("{API_PREFIX}/workflow-recipes/{recipe_id}"),
                &cookie,
                Some(json!({
                    "name": "updated recipe",
                    "description": "remux and thumbnail",
                    "stages": [{
                        "stage": "segment",
                        "workflow": {
                            "name": "updated stage",
                            "triggerStage": "segment",
                            "steps": [{
                                "id": "step1",
                                "processor": "thumbnail",
                                "config": {},
                                "dependsOn": []
                            }],
                            "settings": {}
                        }
                    }]
                })),
            ),
        )
        .await;
        assert_eq!(updated.status(), StatusCode::OK);
        let updated = response_json(updated).await;
        assert_eq!(updated["id"].as_str().unwrap(), recipe_id);
        assert_eq!(updated["name"], "updated recipe");
        assert_eq!(
            updated["stages"][0]["workflow"]["id"].as_str().unwrap(),
            stage_workflow_id
        );
        assert_eq!(updated["createdAt"].as_str().unwrap(), recipe_created_at);

        let fetched = send(
            &app,
            room_request(
                Method::GET,
                &format!("{API_PREFIX}/workflow-recipes/{recipe_id}"),
                &cookie,
                None,
            ),
        )
        .await;
        assert_eq!(fetched.status(), StatusCode::OK);
        assert_eq!(response_json(fetched).await["name"], "updated recipe");

        let deleted = send(
            &app,
            room_request(
                Method::DELETE,
                &format!("{API_PREFIX}/workflow-recipes/{recipe_id}"),
                &cookie,
                None,
            ),
        )
        .await;
        assert_eq!(deleted.status(), StatusCode::NO_CONTENT);
        let missing = send(
            &app,
            room_request(
                Method::GET,
                &format!("{API_PREFIX}/workflow-recipes/{recipe_id}"),
                &cookie,
                None,
            ),
        )
        .await;
        assert_eq!(missing.status(), StatusCode::NOT_FOUND);
        assert_eq!(response_json(missing).await["code"], "RECIPE_NOT_FOUND");
    }

    #[tokio::test]
    async fn danmaku_export_ass_and_statistics_routes_include_metadata() {
        let (app, handles) = test_app_with_services();
        let cookie = login_cookie(&app, "admin").await;
        let (id, room_id) = create_test_room(&app, &cookie, "danmaku-routes").await;
        let base = chrono::DateTime::from_timestamp(1_790_000_000, 0).unwrap();
        let chat = DanmakuMessage::new(
            room_id,
            None,
            Some("m1".to_string()),
            Some("Alice".to_string()),
            "hello".to_string(),
            base,
        )
        .unwrap()
        .with_sender_id(Some("42".to_string()))
        .unwrap();
        let gift = DanmakuMessage::new_event(
            room_id,
            None,
            None,
            Some("Bob".to_string()),
            String::new(),
            base + chrono::Duration::seconds(2),
            insight_domain::danmaku::DanmakuKind::Gift,
        )
        .unwrap()
        .with_gift(Some("Rocket".to_string()), Some(2), Some(5000))
        .unwrap();
        handles.danmaku.insert(&chat).await.unwrap();
        handles.danmaku.insert(&gift).await.unwrap();

        let messages = send(
            &app,
            room_request(
                Method::GET,
                &format!("{API_PREFIX}/rooms/{id}/danmaku/messages"),
                &cookie,
                None,
            ),
        )
        .await;
        assert_eq!(messages.status(), StatusCode::OK);
        let messages = response_json(messages).await;
        let items = messages["items"].as_array().unwrap();
        assert_eq!(items.len(), 2);
        let gift_item = items
            .iter()
            .find(|item| item["kind"] == "gift")
            .expect("gift message is present");
        assert_eq!(gift_item["giftName"], "Rocket");
        assert_eq!(gift_item["giftCount"], 2);
        assert_eq!(gift_item["priceMilliYuan"], 5000);
        let chat_item = items
            .iter()
            .find(|item| item["kind"] == "chat")
            .expect("chat message is present");
        assert_eq!(chat_item["senderId"], "42");

        let exported = send(
            &app,
            room_request(
                Method::GET,
                &format!("{API_PREFIX}/rooms/{id}/danmaku/export"),
                &cookie,
                None,
            ),
        )
        .await;
        assert_eq!(exported.status(), StatusCode::OK);
        assert!(
            exported
                .headers()
                .get(header::CONTENT_TYPE)
                .unwrap()
                .to_str()
                .unwrap()
                .contains("application/xml")
        );
        let xml = String::from_utf8(
            to_bytes(exported.into_body(), usize::MAX)
                .await
                .unwrap()
                .to_vec(),
        )
        .unwrap();
        assert!(xml.contains("<i>"));
        assert!(xml.contains("hello"));
        assert!(xml.contains("Rocket"));

        let ass = send(
            &app,
            room_request(
                Method::POST,
                &format!("{API_PREFIX}/rooms/{id}/danmaku/ass"),
                &cookie,
                Some(json!({
                    "options": {"width": 1280, "height": 720, "fontName": "Arial", "fontSize": 32}
                })),
            ),
        )
        .await;
        assert_eq!(ass.status(), StatusCode::OK);
        let ass = response_json(ass).await;
        assert_eq!(ass["format"], "ass");
        let content = ass["content"].as_str().unwrap();
        assert!(content.contains("[Script Info]"));
        assert!(content.contains("PlayResX: 1280"));
        assert!(content.contains("Arial"));

        let ass_from_xml = send(
            &app,
            room_request(
                Method::POST,
                &format!("{API_PREFIX}/rooms/{id}/danmaku/ass"),
                &cookie,
                Some(json!({
                    "xml": "<i><d p=\"1.000,1,25,16777215,1700000001000,0,a1,1\" user=\"A\">hey</d></i>"
                })),
            ),
        )
        .await;
        assert_eq!(ass_from_xml.status(), StatusCode::OK);
        let ass_from_xml = response_json(ass_from_xml).await;
        assert!(ass_from_xml["content"].as_str().unwrap().contains("hey"));

        let stats = send(
            &app,
            room_request(
                Method::GET,
                &format!("{API_PREFIX}/rooms/{id}/danmaku/statistics"),
                &cookie,
                None,
            ),
        )
        .await;
        assert_eq!(stats.status(), StatusCode::OK);
        let stats = response_json(stats).await;
        assert_eq!(stats["totalCount"], 2);
        assert_eq!(stats["chatCount"], 1);
        assert_eq!(stats["giftCount"], 1);
        assert_eq!(stats["totalGiftValueMilliYuan"], 10000);
        assert_eq!(stats["topGifts"][0]["name"], "Rocket");
    }
}
