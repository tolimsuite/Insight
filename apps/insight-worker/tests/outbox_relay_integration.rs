//! Ignored integration test combining PostgreSQL outbox rows with confirmed RabbitMQ publishing.

use std::sync::Arc;
use std::time::Duration;

use insight_application::events::{
    EventEnvelope, EventPublisher, OutboxRepository, RECORDING_SEGMENT_READY_EVENT,
};
use insight_communal::messaging::RabbitMqBroker;
use insight_communal::persistence::PostgresOutboxRepository;
use insight_scheduler::outbox::{OutboxRelay, OutboxRelayOptions};
use serde_json::json;
use sqlx::postgres::PgPoolOptions;
use uuid::Uuid;

#[ignore = "requires INSIGHT_TEST_DATABASE_URL and INSIGHT_TEST_RABBITMQ_URL for disposable services"]
#[tokio::test]
async fn outbox_relay_publishes_a_confirmed_envelope_and_marks_the_row_published() {
    let database_url = std::env::var("INSIGHT_TEST_DATABASE_URL").expect("database URL is set");
    let rabbitmq_url = std::env::var("INSIGHT_TEST_RABBITMQ_URL").expect("RabbitMQ URL is set");
    let pool = PgPoolOptions::new()
        .max_connections(4)
        .connect(&database_url)
        .await
        .unwrap();
    let broker = RabbitMqBroker::connect(&rabbitmq_url).await.unwrap();
    let publisher = broker.publisher();
    let outbox = Arc::new(PostgresOutboxRepository::new(pool.clone()));
    let repository: Arc<dyn OutboxRepository> = outbox;
    let event_publisher: Arc<dyn EventPublisher> = Arc::new(publisher);

    let row_id = Uuid::now_v7();
    let message_id = Uuid::now_v7();
    let segment_id = Uuid::now_v7();
    let envelope = json!({
        "message_id": message_id.to_string(),
        "type": RECORDING_SEGMENT_READY_EVENT,
        "schema_version": 1,
        "occurred_at": "2026-01-01T00:00:00Z",
        "payload": {
            "room_id": Uuid::now_v7().to_string(),
            "live_session_id": Uuid::now_v7().to_string(),
            "recording_run_id": Uuid::now_v7().to_string(),
            "segment_id": segment_id.to_string(),
            "sequence": 2,
            "bucket": "local",
            "object_key": "recordings/test/relay/000002.ts",
            "content_type": "video/mp2t",
            "byte_size": 4096,
            "sha256": null,
            "started_at": "2026-01-01T00:00:00Z",
            "ended_at": "2026-01-01T00:00:10Z",
            "uploaded_at": "2026-01-01T00:00:11Z"
        }
    });
    sqlx::query(
        "INSERT INTO insight_outbox (id, message_id, dedup_key, event_type, schema_version, payload, occurred_at, available_at) VALUES ($1, $2, $3, $4, 1, $5, CURRENT_TIMESTAMP - interval '1 second', CURRENT_TIMESTAMP - interval '1 second')",
    )
    .bind(row_id)
    .bind(message_id)
    .bind(format!("worker-relay-test:{row_id}"))
    .bind(RECORDING_SEGMENT_READY_EVENT)
    .bind(envelope.to_string())
    .execute(&pool)
    .await
    .unwrap();

    let relay = OutboxRelay::new(
        repository,
        event_publisher,
        format!("relay-test:{}", Uuid::now_v7()),
        OutboxRelayOptions {
            poll_interval: Duration::from_millis(100),
            claim_ttl_ms: 30_000,
            batch_size: 1000,
            retry_base_delay: Duration::from_millis(100),
            retry_max_delay: Duration::from_secs(1),
        },
    );
    let report = relay.run_once().await.unwrap();
    assert!(report.claimed >= 1);
    assert!(report.published >= 1);
    let published: bool =
        sqlx::query_scalar("SELECT published_at IS NOT NULL FROM insight_outbox WHERE id = $1")
            .bind(row_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert!(
        published,
        "relay marks a row published after broker confirmation"
    );

    let mut consumer = broker.analytics_consumer(32).await.unwrap();
    let mut received = false;
    for _ in 0..100 {
        let delivery = tokio::time::timeout(Duration::from_secs(10), consumer.next())
            .await
            .expect("delivery before timeout")
            .unwrap()
            .expect("consumer active");
        let parsed: EventEnvelope = serde_json::from_slice(&delivery.data).unwrap();
        consumer.ack(&delivery).await.unwrap();
        if parsed.message_id == message_id {
            assert_eq!(parsed.event_type, RECORDING_SEGMENT_READY_EVENT);
            assert_eq!(parsed.schema_version, 1);
            received = true;
            break;
        }
    }
    assert!(
        received,
        "the confirmed outbox envelope is delivered to the analytics queue"
    );

    sqlx::query("DELETE FROM insight_outbox WHERE id = $1")
        .bind(row_id)
        .execute(&pool)
        .await
        .unwrap();
}
