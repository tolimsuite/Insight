//! Insight standalone worker: outbox relay plus idempotent RabbitMQ analytics consumer.

use std::sync::Arc;
use std::time::Duration;

use anyhow::Context;
use insight_application::analytics::{VideoAnalysisOptions, VideoAnalysisService};
use insight_application::events::{
    EventEnvelope, EventPublisher, InboxRepository, OutboxRepository,
};
use insight_application::storage_settings::{
    RecordingStorageFactory, StorageRegistry, StorageSettingsRepository,
};
use insight_application::targets::RoomService;
use insight_application::worker::{
    SegmentReadyHandler, SegmentReadyHandlerError, SegmentReadyOutcome,
};
use insight_communal::analytics::{FfmpegFrameExtractor, OrtVisionEngine};
use insight_communal::messaging::{
    ANALYTICS_CONSUMER_NAME, AnalyticsConsumer, RabbitMqBroker, RabbitMqPublisher, retry_count,
    retry_delay_ms,
};
use insight_communal::persistence::{
    PostgresAnalyticsRepository, PostgresOutboxRepository, PostgresRecordingRepository,
    PostgresRoomRepository, PostgresStorageSettingsRepository,
};
use insight_communal::recording::OpenDalRecordingStorageFactory;
use insight_communal::startup::{STARTUP_ATTEMPTS, retry_until_ready};
use insight_domain::ports::{AnalysisRepository, HostFaceRepository, RecordingReadRepository};
use insight_scheduler::outbox::{OutboxRelay, OutboxRelayOptions};
use insight_shared::config::{Settings, WorkerSettings};
use insight_shared::telemetry;
use sqlx::PgPool;
use sqlx::postgres::PgPoolOptions;
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let settings = Settings::load().context("load settings")?;
    settings.validate().context("validate settings")?;
    telemetry::init().map_err(|error| anyhow::anyhow!("initialize telemetry: {error}"))?;
    if settings.messaging.url.trim().is_empty() {
        anyhow::bail!("messaging.url must be configured to run insight-worker");
    }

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
    let outbox_store = Arc::new(PostgresOutboxRepository::new(pool.clone()));
    let outbox_repository: Arc<dyn OutboxRepository> = outbox_store.clone();
    let inbox_repository: Arc<dyn InboxRepository> = outbox_store;
    let analytics = build_analytics_service(&settings, &pool)?;
    let handler = SegmentReadyHandler::new(
        analytics,
        inbox_repository,
        ANALYTICS_CONSUMER_NAME,
        settings.worker.inbox_claim_ttl_secs,
    );
    let broker = retry_until_ready("RabbitMQ analytics topology", STARTUP_ATTEMPTS, || {
        let url = settings.messaging.url.clone();
        async move { RabbitMqBroker::connect(&url).await }
    })
    .await
    .context("connect to RabbitMQ and declare analytics topology")?;
    let publisher = broker.publisher();
    let mut consumer = broker
        .analytics_consumer(settings.worker.consumer_prefetch)
        .await
        .context("start analytics queue consumer")?;

    let cancellation = CancellationToken::new();
    let shutdown_token = cancellation.clone();
    tokio::spawn(async move {
        shutdown_signal().await;
        shutdown_token.cancel();
    });

    let event_publisher: Arc<dyn EventPublisher> = Arc::new(publisher.clone());
    let relay = OutboxRelay::new(
        outbox_repository,
        event_publisher,
        format!("insight-worker:{}", Uuid::now_v7()),
        OutboxRelayOptions {
            poll_interval: Duration::from_millis(settings.worker.outbox_poll_interval_ms),
            claim_ttl_ms: settings.worker.outbox_claim_ttl_ms,
            batch_size: settings.worker.outbox_batch_size,
            retry_base_delay: Duration::from_millis(settings.worker.retry_base_delay_ms),
            retry_max_delay: Duration::from_millis(settings.worker.retry_max_delay_ms),
        },
    );
    let relay_handle = tokio::spawn(relay.run(cancellation.child_token()));
    tracing::info!("insight-worker started");
    let consume_result = consume_analytics(
        &mut consumer,
        &publisher,
        &handler,
        &settings.worker,
        cancellation.child_token(),
    )
    .await;
    cancellation.cancel();
    match relay_handle.await {
        Ok(()) => {}
        Err(error) => tracing::error!(%error, "outbox relay task failed"),
    }
    consume_result.context("consume analytics queue")?;
    tracing::info!("insight-worker stopped");
    Ok(())
}

fn build_analytics_service(
    settings: &Settings,
    pool: &PgPool,
) -> anyhow::Result<Option<Arc<VideoAnalysisService>>> {
    if !settings.analytics.enabled {
        tracing::info!(
            "analytics is disabled; segment-ready events will be acknowledged without work"
        );
        return Ok(None);
    }
    let rooms = Arc::new(RoomService::new(Arc::new(PostgresRoomRepository::new(
        pool.clone(),
    ))));
    let recording_store = Arc::new(PostgresRecordingRepository::new(pool.clone()));
    let recording_read: Arc<dyn RecordingReadRepository> = recording_store;
    let credential_cipher = settings
        .credentials
        .cipher()
        .map_err(|error| anyhow::anyhow!("validate credentials.master_key: {error}"))?
        .map(Arc::new);
    let storage_settings_repository: Arc<dyn StorageSettingsRepository> = Arc::new(
        PostgresStorageSettingsRepository::new(pool.clone(), credential_cipher),
    );
    let storage_factory: Arc<dyn RecordingStorageFactory> =
        Arc::new(OpenDalRecordingStorageFactory);
    let storage_registry = Arc::new(StorageRegistry::new(
        storage_settings_repository,
        storage_factory,
        settings.storage.clone(),
    ));
    let analytics_store = Arc::new(PostgresAnalyticsRepository::new(pool.clone()));
    let analysis_repository: Arc<dyn AnalysisRepository> = analytics_store.clone();
    let host_face_repository: Arc<dyn HostFaceRepository> = analytics_store;
    let frames = Arc::new(FfmpegFrameExtractor::new(
        settings.analytics.spool_dir.clone(),
    ));
    let vision = Arc::new(
        OrtVisionEngine::from_settings(&settings.analytics)
            .map_err(|error| anyhow::anyhow!("initialize worker analytics models: {error}"))?,
    );
    let options = VideoAnalysisOptions {
        frame_interval_secs: settings.analytics.frame_interval_secs,
        max_frames_per_segment: settings.analytics.max_frames_per_segment,
        face_similarity_threshold: settings.analytics.face_similarity_threshold,
    };
    tracing::info!("auto analytics for ready recording segments is enabled");
    Ok(Some(Arc::new(VideoAnalysisService::new(
        rooms,
        recording_read,
        storage_registry,
        analysis_repository,
        host_face_repository,
        frames,
        vision,
        options,
    ))))
}

async fn consume_analytics(
    consumer: &mut AnalyticsConsumer,
    publisher: &RabbitMqPublisher,
    handler: &SegmentReadyHandler,
    settings: &WorkerSettings,
    cancellation: CancellationToken,
) -> anyhow::Result<()> {
    loop {
        let delivery = tokio::select! {
            _ = cancellation.cancelled() => return Ok(()),
            next = consumer.next() => next.context("receive analytics delivery")?,
        };
        let Some(delivery) = delivery else {
            anyhow::bail!("analytics consumer was cancelled by the broker");
        };
        let payload = delivery.data.clone();
        let envelope: EventEnvelope = match serde_json::from_slice(&payload) {
            Ok(envelope) => envelope,
            Err(error) => {
                tracing::warn!(
                    routing_key = %delivery.routing_key,
                    %error,
                    "invalid event JSON rejected to dead-letter queue"
                );
                consumer
                    .reject(&delivery)
                    .await
                    .context("reject invalid event JSON")?;
                continue;
            }
        };
        match handler.handle(&envelope).await {
            Ok(SegmentReadyOutcome::InProgress) => {
                let retries_done = retry_count(&delivery);
                let delay_ms = retry_delay_ms(
                    retries_done.saturating_add(1),
                    settings.retry_base_delay_ms,
                    settings.retry_max_delay_ms,
                );
                tracing::warn!(
                    message_id = %envelope.message_id,
                    event_type = %envelope.event_type,
                    retries_done,
                    delay_ms,
                    "segment event inbox claim is still in progress; scheduling delayed recheck"
                );
                match publisher
                    .publish_retry(&payload, retries_done, delay_ms)
                    .await
                {
                    Ok(()) => {
                        consumer
                            .ack(&delivery)
                            .await
                            .context("acknowledge event after scheduling inbox recheck")?;
                    }
                    Err(retry_error) => {
                        tracing::error!(
                            message_id = %envelope.message_id,
                            %retry_error,
                            "failed to publish inbox recheck; returning original delivery to queue"
                        );
                        consumer
                            .requeue(&delivery)
                            .await
                            .context("requeue after inbox recheck publish failure")?;
                    }
                }
            }
            Ok(outcome) => {
                match outcome {
                    SegmentReadyOutcome::Processed {
                        analysis_id,
                        matched_faces,
                    } => tracing::info!(
                        message_id = %envelope.message_id,
                        event_type = %envelope.event_type,
                        %analysis_id,
                        matched_faces,
                        "segment event processed by worker"
                    ),
                    SegmentReadyOutcome::Duplicate => tracing::info!(
                        message_id = %envelope.message_id,
                        event_type = %envelope.event_type,
                        "duplicate segment event acknowledged"
                    ),
                    SegmentReadyOutcome::AnalyticsDisabled => tracing::debug!(
                        message_id = %envelope.message_id,
                        event_type = %envelope.event_type,
                        "analytics disabled; segment event acknowledged without work"
                    ),
                    SegmentReadyOutcome::InProgress => {
                        unreachable!("in-progress outcome handled before acknowledgement")
                    }
                }
                consumer
                    .ack(&delivery)
                    .await
                    .context("acknowledge processed event")?;
            }
            Err(SegmentReadyHandlerError::InvalidEnvelope(detail)) => {
                tracing::warn!(
                    message_id = %envelope.message_id,
                    event_type = %envelope.event_type,
                    %detail,
                    "invalid event contract rejected to dead-letter queue"
                );
                consumer
                    .reject(&delivery)
                    .await
                    .context("reject invalid event contract")?;
            }
            Err(error) => {
                let retries_done = retry_count(&delivery);
                if retries_done.saturating_add(1) >= settings.max_deliveries {
                    tracing::error!(
                        message_id = %envelope.message_id,
                        event_type = %envelope.event_type,
                        attempts = retries_done.saturating_add(1),
                        %error,
                        "segment event exhausted retries; dead-lettering"
                    );
                    consumer
                        .reject(&delivery)
                        .await
                        .context("reject exhausted segment event")?;
                } else {
                    let next_retry_count = retries_done.saturating_add(1);
                    let delay_ms = retry_delay_ms(
                        next_retry_count,
                        settings.retry_base_delay_ms,
                        settings.retry_max_delay_ms,
                    );
                    tracing::warn!(
                        message_id = %envelope.message_id,
                        event_type = %envelope.event_type,
                        next_retry_count,
                        delay_ms,
                        %error,
                        "segment event failed; scheduling delayed retry"
                    );
                    match publisher
                        .publish_retry(&payload, next_retry_count, delay_ms)
                        .await
                    {
                        Ok(()) => {
                            consumer
                                .ack(&delivery)
                                .await
                                .context("acknowledge event after scheduling retry")?;
                        }
                        Err(retry_error) => {
                            tracing::error!(
                                message_id = %envelope.message_id,
                                %retry_error,
                                "failed to publish retry; returning original delivery to queue"
                            );
                            consumer
                                .requeue(&delivery)
                                .await
                                .context("requeue after retry publish failure")?;
                        }
                    }
                }
            }
        }
    }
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
