//! Insight main entry point.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use anyhow::Context;
use chrono::Utc;
use insight_application::alerts::{
    AlertNotifier, HostLiveQueryService, HostLiveRepository, HostLiveRules, HostLiveService,
};
use insight_application::analytics::{
    LiveFrameSourceFactory, VideoAnalysisOptions, VideoAnalysisService, VisionEngine,
};
use insight_application::configuration::{ConfigurationRepository, ConfigurationService};
use insight_application::coordination::LeaderLease;
use insight_application::danmaku::{
    DanmakuHub, DanmakuService, DanmakuStatisticsService, DanmakuXmlExporter,
};
use insight_application::endpoint::EndpointService;
use insight_application::engine::{
    DirectDownloadService, DirectDownloadServiceConfig, EngineConfigService,
};
use insight_application::live_stream::LiveStreamService;
use insight_application::monitoring::MonitoringService;
use insight_application::notification::{
    ChannelSender, NotificationDispatchConfig, NotificationRepository, NotificationService,
};
use insight_application::operations::{DeadLetterOperations, EventOperationsService};
use insight_application::query::{
    DanmakuQueryService, MonitoringQueryService, RecordingQueryService,
};
use insight_application::recording::RecordingService;
use insight_application::retention::{RecordingRetentionRepository, RetentionService};
use insight_application::storage_settings::{
    RecordingStorageFactory, StorageRegistry, StorageSettingsRepository, StorageSettingsService,
};
use insight_application::targets::RoomService;
use insight_application::workflow::{TaskQueue, WorkflowRepository, WorkflowService};
use insight_communal::analytics::{
    FfmpegFrameExtractor, FfmpegLiveFrameSampler, OrtVisionEngine, YuNetFaceDetector,
};
use insight_communal::cache::RedisLeaderLease;
use insight_communal::directory::BrainIdDirectoryClient;
use insight_communal::messaging::RabbitMqBroker;
use insight_communal::notify::{NotificationSender, WebhookNotifier};
use insight_communal::persistence::{
    PostgresAnalyticsRepository, PostgresBrainIdSessionLinkRepository,
    PostgresConfigurationRepository, PostgresDanmakuRepository, PostgresDirectDownloadRepository,
    PostgresEndpointRepository, PostgresEngineConfigRepository, PostgresMonitoringRepository,
    PostgresNotificationRepository, PostgresOutboxRepository, PostgresRecordingRepository,
    PostgresRoomRepository, PostgresStorageSettingsRepository, PostgresWorkflowRepository,
};
use insight_communal::platform::{
    MultiPlatformDanmakuSource, MultiPlatformLiveProbe, PlatformConnectionResolver,
};
use insight_communal::recording::{
    HttpDirectDownloadProbe, OpenDalRecordingStorageFactory, default_direct_download_executor,
    recording_engine_registry,
};
use insight_communal::startup::{STARTUP_ATTEMPTS, retry_until_ready};
use insight_communal::workflow::{WorkflowProcessorRunner, WorkflowToolConfig};
use insight_control::auth::AuthState;
use insight_control::http::router::{router, with_session_management};
use insight_control::http::state::AppState;
use insight_domain::endpoint::{EmployeeDirectory, EndpointRepository};
use insight_domain::engine::{EngineConfig, EngineSelectionConfig};
use insight_domain::ports::{
    AnalysisRepository, BrainIdSessionLinkRepository, DanmakuReadRepository, DanmakuRepository,
    HostFaceRepository, LiveStatusProbe, LiveStreamProvider, MonitoringReadRepository,
    MonitoringRepository, RecordingReadRepository, RecordingRepository, RoomRepository,
};
use insight_scheduler::lease::run_leader_elected;
use insight_scheduler::retention::run_retention_cleanup;
use insight_scheduler::scheduler::MonitoringScheduler;
use insight_shared::config::Settings;
use insight_shared::telemetry;
use sqlx::postgres::PgPoolOptions;
use tokio_util::sync::CancellationToken;
use tower_sessions_sqlx_store::PostgresStore;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let settings = Settings::load().context("load settings")?;
    settings.validate().context("validate settings")?;
    telemetry::init().map_err(|error| anyhow::anyhow!("initialize telemetry: {error}"))?;
    let redis_lease_enabled = !settings.redis.url.trim().is_empty();

    let database_max_connections = settings.database.max_connections;
    let database_url = settings.database.url.clone();
    let pool = retry_until_ready("PostgreSQL", STARTUP_ATTEMPTS, || {
        let database_url = database_url.clone();
        async move {
            PgPoolOptions::new()
                .max_connections(database_max_connections)
                .connect(&database_url)
                .await
        }
    })
    .await
    .context("connect to PostgreSQL")?;

    let credential_cipher = settings
        .credentials
        .cipher()
        .map_err(|error| anyhow::anyhow!("validate credentials.master_key: {error}"))?;
    let credential_key_configured = credential_cipher.is_some();
    let credential_cipher = credential_cipher.map(Arc::new);

    let room_repository: Arc<dyn RoomRepository> =
        Arc::new(PostgresRoomRepository::new(pool.clone()));
    let monitoring_store = Arc::new(PostgresMonitoringRepository::new(pool.clone()));
    let monitoring_repository: Arc<dyn MonitoringRepository> = monitoring_store.clone();
    let monitoring_read_repository: Arc<dyn MonitoringReadRepository> = monitoring_store;
    let rooms = Arc::new(RoomService::new(room_repository));
    let monitoring = Arc::new(MonitoringService::new(monitoring_repository.clone()));
    let monitoring_queries = Arc::new(MonitoringQueryService::new(
        rooms.clone(),
        monitoring_read_repository,
        monitoring_repository,
    ));

    let logout_session_links: Arc<dyn BrainIdSessionLinkRepository> =
        Arc::new(PostgresBrainIdSessionLinkRepository::new(pool.clone()));
    let auth = Arc::new(
        AuthState::from_settings(&settings.oidc)
            .context("initialize BrainID authentication SDK")?
            .with_logout_session_links(logout_session_links),
    );

    let configuration_repository: Arc<dyn ConfigurationRepository> = Arc::new(
        PostgresConfigurationRepository::with_cipher(pool.clone(), credential_cipher.clone()),
    );
    let configuration = Arc::new(ConfigurationService::new(configuration_repository));
    let notification_repository: Arc<dyn NotificationRepository> =
        Arc::new(PostgresNotificationRepository::new(pool.clone()));
    let notification_sender: Arc<dyn ChannelSender> = Arc::new(NotificationSender::new());
    let notifications = Arc::new(NotificationService::new(
        notification_repository,
        notification_sender,
        NotificationDispatchConfig::default(),
    ));

    let platform_http = reqwest::Client::builder()
        .timeout(Duration::from_secs(settings.douyin.request_timeout_secs))
        .redirect(reqwest::redirect::Policy::limited(5))
        .build()
        .context("build platform HTTP client")?;
    let platform_connection = Arc::new(
        PlatformConnectionResolver::new(configuration.clone(), Some(notifications.clone()))
            .with_request_timeout(Duration::from_secs(settings.douyin.request_timeout_secs)),
    );
    let platform_probe = Arc::new(
        MultiPlatformLiveProbe::new(platform_http.clone(), settings.douyin.cookie.clone(), None)
            .with_timeout(Duration::from_secs(settings.douyin.request_timeout_secs))
            .with_connection_resolver(platform_connection.clone()),
    );
    let probe: Arc<dyn LiveStatusProbe> = platform_probe.clone();
    let stream_provider: Arc<dyn LiveStreamProvider> = platform_probe;
    let live_stream = Arc::new(LiveStreamService::new(
        rooms.clone(),
        stream_provider.clone(),
    ));
    let danmaku_source = Arc::new(
        MultiPlatformDanmakuSource::new(platform_http, settings.douyin.cookie.clone(), None)
            .with_timeout(Duration::from_secs(settings.douyin.request_timeout_secs))
            .with_connection_resolver(platform_connection),
    );
    let danmaku_hub = Arc::new(DanmakuHub::new(512));
    let danmaku_store = Arc::new(PostgresDanmakuRepository::new(pool.clone()));
    let danmaku_repository: Arc<dyn DanmakuRepository> = danmaku_store.clone();
    let danmaku_read_repository: Arc<dyn DanmakuReadRepository> = danmaku_store;
    let danmaku = Arc::new(DanmakuService::new(
        danmaku_repository,
        danmaku_source,
        danmaku_hub.clone(),
    ));
    let danmaku_export = Arc::new(DanmakuXmlExporter::new(danmaku_read_repository.clone()));
    let danmaku_statistics = Arc::new(DanmakuStatisticsService::new(
        danmaku_read_repository.clone(),
    ));
    let danmaku_queries = Arc::new(DanmakuQueryService::new(
        rooms.clone(),
        danmaku_read_repository,
    ));

    let spool_dir = absolute_directory(&settings.recording.spool_dir)
        .context("prepare recording spool directory")?;
    let storage_settings_repository: Arc<dyn StorageSettingsRepository> = Arc::new(
        PostgresStorageSettingsRepository::new(pool.clone(), credential_cipher),
    );
    let storage_factory: Arc<dyn RecordingStorageFactory> =
        Arc::new(OpenDalRecordingStorageFactory);
    let storage_registry = Arc::new(StorageRegistry::new(
        storage_settings_repository.clone(),
        storage_factory.clone(),
        settings.storage.clone(),
    ));
    let storage_settings = Arc::new(StorageSettingsService::new(
        storage_settings_repository,
        storage_factory,
        settings.storage.clone(),
        credential_key_configured,
    ));
    let recording_store = Arc::new(PostgresRecordingRepository::new(pool.clone()));
    let recording_repository: Arc<dyn RecordingRepository> = recording_store.clone();
    let recording_read_repository: Arc<dyn RecordingReadRepository> = recording_store.clone();
    let recording_queries = Arc::new(RecordingQueryService::new(
        rooms.clone(),
        recording_read_repository.clone(),
        recording_repository.clone(),
        storage_registry.clone(),
        spool_dir.clone(),
        settings.recording.upload_attempts,
    ));
    let retention_repository: Arc<dyn RecordingRetentionRepository> = recording_store;
    let retention = Arc::new(RetentionService::new(
        retention_repository,
        storage_registry.clone(),
        spool_dir.clone(),
        settings.recording.retention_days,
        100,
    ));
    let retention_scan_interval =
        Duration::from_secs(settings.recording.retention_scan_interval_secs);
    let analytics_store = Arc::new(PostgresAnalyticsRepository::new(pool.clone()));
    let analytics = if settings.analytics.enabled {
        let analytics_spool = absolute_directory(&settings.analytics.spool_dir)
            .context("prepare analytics spool directory")?;
        let analysis_repository: Arc<dyn AnalysisRepository> = analytics_store.clone();
        let host_face_repository: Arc<dyn HostFaceRepository> = analytics_store.clone();
        let frames = Arc::new(FfmpegFrameExtractor::new(analytics_spool));
        let vision: Arc<dyn VisionEngine> = Arc::new(
            OrtVisionEngine::from_settings(&settings.analytics)
                .map_err(|error| anyhow::anyhow!("initialize video analytics models: {error}"))?,
        );
        let options = VideoAnalysisOptions {
            frame_interval_secs: settings.analytics.frame_interval_secs,
            max_frames_per_segment: settings.analytics.max_frames_per_segment,
            face_similarity_threshold: settings.analytics.face_similarity_threshold,
        };
        tracing::info!("offline video analytics is enabled");
        Some(Arc::new(VideoAnalysisService::new(
            rooms.clone(),
            recording_read_repository.clone(),
            storage_registry.clone(),
            analysis_repository,
            host_face_repository,
            frames,
            vision,
            options,
        )))
    } else {
        None
    };
    let host_live_repository: Arc<dyn HostLiveRepository> = analytics_store.clone();
    let host_live_queries = Arc::new(HostLiveQueryService::new(
        rooms.clone(),
        host_live_repository.clone(),
    ));
    let detector = Arc::new(YuNetFaceDetector::new().map_err(|error| {
        anyhow::anyhow!("initialize mandatory realtime built-in YuNet face-box detector: {error}")
    })?);
    let notifier: Option<Arc<dyn AlertNotifier>> =
        if settings.realtime.webhook_url.trim().is_empty() {
            None
        } else {
            Some(Arc::new(
                WebhookNotifier::new(
                    settings.realtime.webhook_url.clone(),
                    Duration::from_secs(settings.realtime.webhook_timeout_secs),
                )
                .context("initialize host-live webhook notifier")?,
            ))
        };
    let frames: Arc<dyn LiveFrameSourceFactory> = Arc::new(FfmpegLiveFrameSampler::new());
    let rules = HostLiveRules {
        sample_interval_secs: settings.realtime.sample_interval_secs,
        present_confirmations: settings.realtime.present_confirmations,
        absent_confirmations: settings.realtime.absent_confirmations,
        notification_max_attempts: settings.realtime.notification_max_attempts,
    };
    tracing::info!("mandatory real-time face-box presence detection is enabled");
    let host_live = Arc::new(HostLiveService::new(
        stream_provider.clone(),
        frames,
        detector,
        host_live_repository,
        notifier,
        rules,
    ));
    let engine_config_repository = Arc::new(PostgresEngineConfigRepository::new(pool.clone()));
    let engine_configs = Arc::new(EngineConfigService::new(engine_config_repository));
    let direct_downloads = Arc::new(
        DirectDownloadService::new(
            Arc::new(PostgresDirectDownloadRepository::new(pool.clone())),
            Arc::new(HttpDirectDownloadProbe::default()),
            default_direct_download_executor(),
            DirectDownloadServiceConfig::new(
                spool_dir.join("direct-downloads"),
                EngineConfig::default(),
            ),
        )
        .with_engine_config_service(engine_configs.clone()),
    );
    if let Err(error) = direct_downloads.probe_output_root() {
        tracing::warn!(%error, "direct download output root probe failed");
    }
    let recording = if settings.recording.enabled {
        let registry = Arc::new(recording_engine_registry(
            spool_dir.clone(),
            EngineConfig::default(),
            EngineSelectionConfig::default(),
        ));
        Some(Arc::new(
            RecordingService::new_with_engine_registry(
                recording_repository,
                storage_registry,
                stream_provider,
                settings.recording.segment_seconds,
                settings.recording.upload_attempts,
                registry,
            )
            .with_engine_config_service(engine_configs.clone()),
        ))
    } else {
        None
    };
    if !redis_lease_enabled {
        recover_recording_segments(&recording_queries).await;
    }

    let outbox_store = Arc::new(PostgresOutboxRepository::new(pool.clone()));
    let rabbitmq_url = settings.messaging.url.clone();
    let dead_letter_operations: Option<Arc<dyn DeadLetterOperations>> = if rabbitmq_url
        .trim()
        .is_empty()
    {
        None
    } else {
        match retry_until_ready("RabbitMQ dead-letter operations", STARTUP_ATTEMPTS, || {
            let rabbitmq_url = rabbitmq_url.clone();
            async move {
                let broker = RabbitMqBroker::connect(&rabbitmq_url).await?;
                broker.into_event_operations().await
            }
        })
        .await
        {
            Ok(operations) => Some(Arc::new(operations)),
            Err(error) => {
                tracing::warn!(%error, "RabbitMQ unavailable; dead-letter operations are disabled");
                None
            }
        }
    };
    let operations = Arc::new(EventOperationsService::new(
        outbox_store,
        dead_letter_operations,
    ));
    let endpoint_repository: Arc<dyn EndpointRepository> =
        Arc::new(PostgresEndpointRepository::new(pool.clone()));
    let employee_directory: Arc<dyn EmployeeDirectory> = Arc::new(
        BrainIdDirectoryClient::new(&settings.brainid, &settings.oidc)
            .context("initialize BrainID employee directory client")?,
    );
    let endpoint = Arc::new(EndpointService::new(
        endpoint_repository,
        employee_directory,
        settings.endpoint.clone(),
    ));
    let workflow_repository: Arc<dyn WorkflowRepository> =
        Arc::new(PostgresWorkflowRepository::new(pool.clone()));
    let workflow_runner = Arc::new(WorkflowProcessorRunner::new(WorkflowToolConfig::default()));
    let workflows = Arc::new(WorkflowService::new(workflow_repository, workflow_runner));
    let workflow_queue = Arc::new(TaskQueue::new(workflows.clone(), 4));

    let session_store = PostgresStore::new(pool.clone())
        .with_schema_name("public")
        .expect("static session schema name is valid")
        .with_table_name("insight_session")
        .expect("static session table name is valid");

    let state = AppState {
        rooms: rooms.clone(),
        monitoring: monitoring_queries,
        recording: recording_queries.clone(),
        live_stream,
        danmaku_queries,
        auth,
        danmaku_hub,
        analytics,
        host_live: Some(host_live_queries),
        operations: Some(operations),
        storage_settings,
        endpoint,
        configuration: configuration.clone(),
        notifications: notifications.clone(),
        workflows,
        workflow_queue,
        danmaku_export,
        danmaku_statistics,
        engine_configs,
        direct_downloads: direct_downloads.clone(),
    };
    let app = with_session_management(router(state), session_store, &settings.session);

    let mut scheduler = MonitoringScheduler::new(
        rooms,
        monitoring,
        probe,
        Duration::from_secs(settings.monitoring.scan_interval_secs),
        settings.monitoring.max_concurrent_polls,
    );
    if let Some(recording) = &recording {
        scheduler = scheduler.with_recording(recording.clone());
        tracing::info!("live recording is enabled");
    }
    scheduler = scheduler.with_danmaku(danmaku.clone());
    scheduler = scheduler.with_host_live(
        host_live.clone(),
        Duration::from_secs(settings.realtime.notification_scan_interval_secs),
    );
    let server_timezone = std::env::var("TZ")
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| "UTC".to_string());
    scheduler = scheduler.with_configuration(configuration.clone(), server_timezone);
    let cancellation = CancellationToken::new();
    let notification_dispatch_handle = tokio::spawn(run_notification_dispatch(
        notifications.clone(),
        cancellation.child_token(),
    ));
    let direct_download_handle = tokio::spawn(run_direct_download_worker(
        direct_downloads.clone(),
        cancellation.child_token(),
    ));
    let mut retention_handle: Option<tokio::task::JoinHandle<()>> = None;
    let scheduler_handle = if !redis_lease_enabled {
        tracing::info!(
            "monitoring scheduler runs without a distributed lease (redis.url is empty)"
        );
        let scheduler_handle = tokio::spawn(scheduler.run(cancellation.child_token()));
        retention_handle = Some(tokio::spawn(run_retention_cleanup(
            retention.clone(),
            retention_scan_interval,
            cancellation.child_token(),
        )));
        scheduler_handle
    } else {
        let lease: Arc<dyn LeaderLease> = Arc::new(
            RedisLeaderLease::connect(
                &settings.redis.url,
                "insight:scheduler:monitoring:leader",
                Duration::from_millis(settings.redis.lease_ttl_ms),
            )
            .await
            .context("connect to Redis for the monitoring scheduler lease")?,
        );
        let scheduler_for_lease = scheduler.clone();
        let recovery_for_lease = recording_queries.clone();
        let retention_for_lease = retention.clone();
        let recording_for_lease = recording.clone();
        let danmaku_for_lease = danmaku.clone();
        tracing::info!("monitoring scheduler runs under a Redis leader lease");
        tokio::spawn(run_leader_elected(
            lease,
            Duration::from_millis(settings.redis.lease_retry_ms),
            Duration::from_millis(settings.redis.lease_renew_ms),
            cancellation.child_token(),
            move |token| {
                let scheduler = scheduler_for_lease.clone();
                let recovery = recovery_for_lease.clone();
                let retention = retention_for_lease.clone();
                let recording = recording_for_lease.clone();
                let danmaku = danmaku_for_lease.clone();
                async move {
                    if token.is_cancelled() {
                        return;
                    }
                    recover_recording_segments(&recovery).await;
                    let work_token = token.child_token();
                    tokio::join!(
                        scheduler.run(work_token.clone()),
                        run_retention_cleanup(retention, retention_scan_interval, work_token)
                    );
                    if let Some(recording) = &recording {
                        recording.shutdown().await;
                    }
                    danmaku.shutdown().await;
                }
            },
        ))
    };

    let listener = tokio::net::TcpListener::bind(settings.http.bind)
        .await
        .with_context(|| format!("bind HTTP listener on {}", settings.http.bind))?;
    let address = listener
        .local_addr()
        .context("read HTTP listener address")?;
    tracing::info!(%address, "insight-apps listening");

    let serve_result = axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal())
        .await;
    cancellation.cancel();
    match scheduler_handle.await {
        Ok(()) => {}
        Err(error) => {
            tracing::error!(%error, "monitoring scheduler task failed");
        }
    }
    if let Some(handle) = retention_handle {
        match handle.await {
            Ok(()) => {}
            Err(error) => tracing::error!(%error, "recording retention cleanup task failed"),
        }
    }
    match notification_dispatch_handle.await {
        Ok(()) => {}
        Err(error) => tracing::error!(%error, "notification dispatch task failed"),
    }
    match direct_download_handle.await {
        Ok(()) => {}
        Err(error) => tracing::error!(%error, "direct download worker task failed"),
    }
    if let Some(recording) = &recording {
        recording.shutdown().await;
    }
    danmaku.shutdown().await;
    serve_result.context("serve HTTP API")?;
    Ok(())
}

async fn run_notification_dispatch(
    notifications: Arc<NotificationService>,
    cancellation: CancellationToken,
) {
    let mut interval = tokio::time::interval(Duration::from_secs(5));
    interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    loop {
        tokio::select! {
            _ = cancellation.cancelled() => break,
            _ = interval.tick() => {
                match notifications.dispatch_pending(Utc::now(), 100).await {
                    Ok(summary)
                        if summary.queued > 0
                            || summary.delivered > 0
                            || summary.failed > 0
                            || summary.retrying > 0
                            || summary.dropped > 0 =>
                    {
                        tracing::debug!(
                            queued = summary.queued,
                            delivered = summary.delivered,
                            failed = summary.failed,
                            retrying = summary.retrying,
                            dropped = summary.dropped,
                            "notification dispatch pass completed"
                        );
                    }
                    Ok(_) => {}
                    Err(error) => {
                        tracing::warn!(%error, "notification dispatch pass failed");
                    }
                }
            }
        }
    }
}

async fn run_direct_download_worker(
    downloads: Arc<DirectDownloadService>,
    cancellation: CancellationToken,
) {
    let mut interval = tokio::time::interval(Duration::from_secs(2));
    interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    loop {
        tokio::select! {
            _ = cancellation.cancelled() => break,
            _ = interval.tick() => {
                loop {
                    match downloads.process_next().await {
                        Ok(Some(job)) => {
                            tracing::debug!(job_id = %job.id, status = job.status.as_str(), "direct download job processed");
                        }
                        Ok(None) => break,
                        Err(error) => {
                            tracing::warn!(%error, "direct download worker pass failed");
                            break;
                        }
                    }
                }
            }
        }
    }
}

async fn recover_recording_segments(recording_queries: &RecordingQueryService) {
    match recording_queries.recover_pending_segments().await {
        Ok(report) if report.attempted > 0 => tracing::info!(
            attempted = report.attempted,
            recovered = report.recovered,
            failed = report.failed,
            "recording segment recovery pass completed"
        ),
        Ok(_) => {}
        Err(error) => tracing::warn!(%error, "recording segment recovery scan failed"),
    }
}

fn absolute_directory(path: &Path) -> anyhow::Result<PathBuf> {
    let path = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()?.join(path)
    };
    std::fs::create_dir_all(&path)?;
    Ok(path)
}

async fn shutdown_signal() {
    let ctrl_c = async {
        if let Err(error) = tokio::signal::ctrl_c().await {
            tracing::error!(%error, "failed to install Ctrl+C handler");
            std::future::pending::<()>().await;
        }
    };

    #[cfg(unix)]
    let terminate = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut signal) => {
                signal.recv().await;
            }
            Err(error) => {
                tracing::error!(%error, "failed to install SIGTERM handler");
                std::future::pending::<()>().await;
            }
        }
    };

    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        _ = ctrl_c => {},
        _ = terminate => {},
    }
}
