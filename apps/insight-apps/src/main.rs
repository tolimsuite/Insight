//! Insight main entry point.

use std::num::NonZeroU32;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use anyhow::Context;
use insight_application::analytics::{VideoAnalysisOptions, VideoAnalysisService};
use insight_application::coordination::LeaderLease;
use insight_application::danmaku::{DanmakuHub, DanmakuService};
use insight_application::monitoring::MonitoringService;
use insight_application::query::{
    DanmakuQueryService, MonitoringQueryService, RecordingQueryService,
};
use insight_application::recording::RecordingService;
use insight_application::targets::RoomService;
use insight_communal::analytics::{FfmpegFrameExtractor, OrtVisionEngine};
use insight_communal::cache::RedisLeaderLease;
use insight_communal::persistence::{
    PostgresAnalyticsRepository, PostgresDanmakuRepository, PostgresMonitoringRepository,
    PostgresRecordingRepository, PostgresRoomRepository,
};
use insight_communal::platform::{DouyinDanmakuSource, DouyinLiveProbe};
use insight_communal::recording::{FfmpegLiveRecorder, OpenDalRecordingStorage};
use insight_control::auth::AuthState;
use insight_control::http::router::{router, session_manager_layer};
use insight_control::http::state::AppState;
use insight_domain::ports::{
    AnalysisRepository, DanmakuReadRepository, DanmakuRepository, HostFaceRepository,
    LiveStatusProbe, LiveStreamProvider, MonitoringReadRepository, MonitoringRepository,
    RecordingReadRepository, RecordingRepository, RecordingStorage, RoomRepository,
};
use insight_scheduler::lease::run_leader_elected;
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

    let pool = PgPoolOptions::new()
        .max_connections(settings.database.max_connections)
        .connect(&settings.database.url)
        .await
        .context("connect to PostgreSQL")?;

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

    let auth = Arc::new(
        AuthState::from_settings(&settings.oidc)
            .await
            .context("initialize BrainID OIDC")?,
    );

    let douyin_base_url =
        reqwest::Url::parse(&settings.douyin.base_url).context("parse Douyin base URL")?;
    let douyin_http = reqwest::Client::builder()
        .timeout(Duration::from_secs(settings.douyin.request_timeout_secs))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .context("build Douyin HTTP client")?;
    let requests_per_second = NonZeroU32::new(settings.douyin.requests_per_second)
        .context("validate Douyin rate limit")?;
    let douyin_probe = Arc::new(DouyinLiveProbe::new(
        douyin_http.clone(),
        douyin_base_url.clone(),
        settings.douyin.cookie.clone(),
        requests_per_second,
    ));
    let danmaku_http = douyin_http.clone();
    let danmaku_base_url = douyin_base_url.clone();
    let probe: Arc<dyn LiveStatusProbe> = douyin_probe.clone();
    let stream_provider: Arc<dyn LiveStreamProvider> = douyin_probe;
    let danmaku_source = Arc::new(DouyinDanmakuSource::new(
        danmaku_http,
        danmaku_base_url,
        settings.douyin.cookie.clone(),
    ));
    let danmaku_hub = Arc::new(DanmakuHub::new(512));
    let danmaku_store = Arc::new(PostgresDanmakuRepository::new(pool.clone()));
    let danmaku_repository: Arc<dyn DanmakuRepository> = danmaku_store.clone();
    let danmaku_read_repository: Arc<dyn DanmakuReadRepository> = danmaku_store;
    let danmaku = Arc::new(DanmakuService::new(
        danmaku_repository,
        danmaku_source,
        danmaku_hub.clone(),
    ));
    let danmaku_queries = Arc::new(DanmakuQueryService::new(
        rooms.clone(),
        danmaku_read_repository,
    ));

    let spool_dir = absolute_directory(&settings.recording.spool_dir)
        .context("prepare recording spool directory")?;
    let storage: Arc<dyn RecordingStorage> = Arc::new(
        OpenDalRecordingStorage::from_settings(&settings.storage)
            .map_err(|error| anyhow::anyhow!("initialize recording storage: {error}"))?,
    );
    let recording_store = Arc::new(PostgresRecordingRepository::new(pool.clone()));
    let recording_repository: Arc<dyn RecordingRepository> = recording_store.clone();
    let recording_read_repository: Arc<dyn RecordingReadRepository> = recording_store;
    let recording_queries = Arc::new(RecordingQueryService::new(
        rooms.clone(),
        recording_read_repository.clone(),
        recording_repository.clone(),
        storage.clone(),
        spool_dir.clone(),
        settings.recording.upload_attempts,
    ));
    let analytics = if settings.analytics.enabled {
        let analytics_spool = absolute_directory(&settings.analytics.spool_dir)
            .context("prepare analytics spool directory")?;
        let analytics_store = Arc::new(PostgresAnalyticsRepository::new(pool.clone()));
        let analysis_repository: Arc<dyn AnalysisRepository> = analytics_store.clone();
        let host_face_repository: Arc<dyn HostFaceRepository> = analytics_store;
        let frames = Arc::new(FfmpegFrameExtractor::new(
            PathBuf::from(&settings.analytics.ffmpeg_path),
            analytics_spool,
        ));
        let vision = Arc::new(OrtVisionEngine::from_settings(&settings.analytics).map_err(
            |error| anyhow::anyhow!("initialize offline video analytics models: {error}"),
        )?);
        let options = VideoAnalysisOptions {
            frame_interval_secs: settings.analytics.frame_interval_secs,
            max_frames_per_segment: settings.analytics.max_frames_per_segment,
            face_similarity_threshold: settings.analytics.face_similarity_threshold,
        };
        tracing::info!("offline video analytics is enabled");
        Some(Arc::new(VideoAnalysisService::new(
            rooms.clone(),
            recording_read_repository.clone(),
            storage.clone(),
            analysis_repository,
            host_face_repository,
            frames,
            vision,
            options,
        )))
    } else {
        None
    };
    let recording = if settings.recording.enabled {
        let recorder =
            FfmpegLiveRecorder::new(PathBuf::from(&settings.recording.ffmpeg_path), spool_dir);
        Some(Arc::new(RecordingService::new(
            recording_repository,
            storage,
            Arc::new(recorder),
            stream_provider,
            settings.storage.bucket.clone(),
            settings.recording.segment_seconds,
            settings.recording.upload_attempts,
        )))
    } else {
        None
    };
    if !redis_lease_enabled {
        recover_recording_segments(&recording_queries).await;
    }

    let session_store = PostgresStore::new(pool.clone())
        .with_schema_name("public")
        .expect("static session schema name is valid")
        .with_table_name("insight_session")
        .expect("static session table name is valid");

    let state = AppState {
        rooms: rooms.clone(),
        monitoring: monitoring_queries,
        recording: recording_queries.clone(),
        danmaku_queries,
        auth,
        danmaku_hub,
        analytics,
    };
    let app = router(state).layer(session_manager_layer(session_store, &settings.session));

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
    let cancellation = CancellationToken::new();
    let scheduler_handle = if !redis_lease_enabled {
        tracing::info!(
            "monitoring scheduler runs without a distributed lease (redis.url is empty)"
        );
        tokio::spawn(scheduler.run(cancellation.child_token()))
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
                let recording = recording_for_lease.clone();
                let danmaku = danmaku_for_lease.clone();
                async move {
                    if token.is_cancelled() {
                        return;
                    }
                    recover_recording_segments(&recovery).await;
                    scheduler.run(token.child_token()).await;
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
    if let Some(recording) = &recording {
        recording.shutdown().await;
    }
    danmaku.shutdown().await;
    serve_result.context("serve HTTP API")?;
    Ok(())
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
