//! Shared state for the HTTP transport.

use std::sync::Arc;

use insight_application::alerts::HostLiveQueryService;
use insight_application::analytics::VideoAnalysisService;
use insight_application::configuration::ConfigurationService;
use insight_application::danmaku::{DanmakuHub, DanmakuStatisticsService, DanmakuXmlExporter};
use insight_application::endpoint::EndpointService;
use insight_application::engine::{DirectDownloadService, EngineConfigService};
use insight_application::live_stream::LiveStreamService;
use insight_application::notification::NotificationService;
use insight_application::operations::EventOperationsService;
use insight_application::query::{
    DanmakuQueryService, MonitoringQueryService, RecordingQueryService,
};
use insight_application::storage_settings::StorageSettingsService;
use insight_application::targets::RoomService;
use insight_application::workflow::{TaskQueue, WorkflowService};

use crate::auth::AuthState;

/// State wired into the HTTP handlers.
#[derive(Clone)]
pub struct AppState {
    /// Room management use cases.
    pub rooms: Arc<RoomService>,
    /// Monitoring read-side use cases.
    pub monitoring: Arc<MonitoringQueryService>,
    /// Recording history, playback, and retry use cases.
    pub recording: Arc<RecordingQueryService>,
    /// Current live-stream playback URL lookup.
    pub live_stream: Arc<LiveStreamService>,
    /// Stored danmaku history queries.
    pub danmaku_queries: Arc<DanmakuQueryService>,
    /// BrainID OIDC state.
    pub auth: Arc<AuthState>,
    /// In-process fan-out for live danmaku WebSocket subscribers.
    pub danmaku_hub: Arc<DanmakuHub>,
    /// Optional offline video-analysis use cases when models are configured.
    pub analytics: Option<Arc<VideoAnalysisService>>,
    /// Optional real-time host-live status and alert queries.
    pub host_live: Option<Arc<HostLiveQueryService>>,
    /// Event-delivery inspection and dead-letter operations.
    pub operations: Option<Arc<EventOperationsService>>,
    /// Administrator-managed object-storage settings.
    pub storage_settings: Arc<StorageSettingsService>,
    /// Endpoint device management and agent ingestion use cases.
    pub endpoint: Arc<EndpointService>,
    /// Configuration hierarchy, templates, schedules, proxies, and accounts.
    pub configuration: Arc<ConfigurationService>,
    /// Notification channels, event log, deliveries, and dispatch.
    pub notifications: Arc<NotificationService>,
    /// Post-processing workflow definitions and task tracking.
    pub workflows: Arc<WorkflowService>,
    /// Bounded queue that executes workflow tasks.
    pub workflow_queue: Arc<TaskQueue>,
    /// Stored danmaku XML export.
    pub danmaku_export: Arc<DanmakuXmlExporter>,
    /// Stored danmaku statistics computation.
    pub danmaku_statistics: Arc<DanmakuStatisticsService>,
    /// Recording and direct-download engine configuration profiles.
    pub engine_configs: Arc<EngineConfigService>,
    /// Direct FLV/HLS/DASH download queue.
    pub direct_downloads: Arc<DirectDownloadService>,
}
