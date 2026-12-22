//! Insight main entry point.

use std::num::NonZeroU32;
use std::sync::Arc;
use std::time::Duration;

use anyhow::Context;
use insight_application::monitoring::MonitoringService;
use insight_application::targets::RoomService;
use insight_communal::persistence::{PostgresMonitoringRepository, PostgresRoomRepository};
use insight_communal::platform::DouyinLiveProbe;
use insight_control::auth::AuthState;
use insight_control::http::router::{router, session_manager_layer};
use insight_control::http::state::AppState;
use insight_domain::ports::{LiveStatusProbe, MonitoringRepository, RoomRepository};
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

    let pool = PgPoolOptions::new()
        .max_connections(settings.database.max_connections)
        .connect(&settings.database.url)
        .await
        .context("connect to PostgreSQL")?;

    let room_repository: Arc<dyn RoomRepository> =
        Arc::new(PostgresRoomRepository::new(pool.clone()));
    let monitoring_repository: Arc<dyn MonitoringRepository> =
        Arc::new(PostgresMonitoringRepository::new(pool.clone()));
    let rooms = Arc::new(RoomService::new(room_repository));
    let monitoring = Arc::new(MonitoringService::new(monitoring_repository));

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
    let probe: Arc<dyn LiveStatusProbe> = Arc::new(DouyinLiveProbe::new(
        douyin_http,
        douyin_base_url,
        settings.douyin.cookie.clone(),
        requests_per_second,
    ));

    let session_store = PostgresStore::new(pool.clone())
        .with_schema_name("public")
        .expect("static session schema name is valid")
        .with_table_name("insight_session")
        .expect("static session table name is valid");

    let state = AppState {
        rooms: rooms.clone(),
        auth,
    };
    let app = router(state).layer(session_manager_layer(session_store, &settings.session));

    let scheduler = MonitoringScheduler::new(
        rooms,
        monitoring,
        probe,
        Duration::from_secs(settings.monitoring.scan_interval_secs),
        settings.monitoring.max_concurrent_polls,
    );
    let cancellation = CancellationToken::new();
    let scheduler_handle = tokio::spawn(scheduler.run(cancellation.child_token()));

    let listener = tokio::net::TcpListener::bind(settings.http.bind)
        .await
        .with_context(|| format!("bind HTTP listener on {}", settings.http.bind))?;
    let address = listener
        .local_addr()
        .context("read HTTP listener address")?;
    tracing::info!(%address, "insight-apps listening");
    tracing::info!("monitoring scheduler started");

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
    serve_result.context("serve HTTP API")?;
    Ok(())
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
