//! Ignored integration test for the RabbitMQ topology, confirms, retries, and dead-letter path.

use std::time::Duration;

use insight_application::events::{EventEnvelope, RECORDING_SEGMENT_READY_SCHEMA_VERSION};
use insight_application::events::{EventPublisher, RECORDING_SEGMENT_READY_EVENT};
use insight_application::operations::DeadLetterOperations;
use insight_communal::messaging::{AnalyticsConsumer, RabbitMqBroker, retry_count};
use lapin::message::Delivery;

async fn next_delivery(consumer: &mut AnalyticsConsumer) -> Delivery {
    tokio::time::timeout(Duration::from_secs(10), consumer.next())
        .await
        .expect("delivery arrives before timeout")
        .expect("consumer receive succeeds")
        .expect("consumer is still active")
}

#[ignore = "requires INSIGHT_TEST_RABBITMQ_URL pointing to a disposable RabbitMQ server"]
#[tokio::test]
async fn rabbitmq_confirms_retry_ttl_and_dead_letter_topology_round_trip() {
    let url = std::env::var("INSIGHT_TEST_RABBITMQ_URL").expect("RabbitMQ test URL is set");
    let broker = RabbitMqBroker::connect(&url).await.unwrap();
    let publisher = broker.publisher();
    let mut consumer = broker.analytics_consumer(1).await.unwrap();

    publisher
        .publish(RECORDING_SEGMENT_READY_EVENT, b"hello" as &[u8])
        .await
        .unwrap();
    let delivery = next_delivery(&mut consumer).await;
    assert_eq!(delivery.data, b"hello");
    assert_eq!(retry_count(&delivery), 0);
    consumer.ack(&delivery).await.unwrap();

    publisher.publish_retry(b"retry-body", 1, 80).await.unwrap();
    let delivery = next_delivery(&mut consumer).await;
    assert_eq!(delivery.data, b"retry-body");
    assert_eq!(retry_count(&delivery), 1);
    consumer.ack(&delivery).await.unwrap();

    // Confirmed mandatory publish to an unbound routing key must return an error.
    let unroutable = publisher.publish("insight.test.unroutable", b"{}").await;
    assert!(
        unroutable.is_err(),
        "unroutable publish must not confirm as delivered"
    );

    publisher
        .publish(RECORDING_SEGMENT_READY_EVENT, b"poison" as &[u8])
        .await
        .unwrap();
    let delivery = next_delivery(&mut consumer).await;
    assert_eq!(delivery.data, b"poison");
    consumer.reject(&delivery).await.unwrap();

    let operations = broker.into_event_operations().await.unwrap();
    let views = wait_dead_letters(&operations, &["poison"]).await;
    let poison = views.iter().find(|view| view.payload == "poison").unwrap();
    assert!(poison.message_id.is_none());

    let envelope = EventEnvelope::new(
        RECORDING_SEGMENT_READY_EVENT,
        RECORDING_SEGMENT_READY_SCHEMA_VERSION,
        chrono::Utc::now(),
        &serde_json::json!({"probe": "replay"}),
    )
    .unwrap();
    let valid_body = serde_json::to_vec(&envelope).unwrap();
    publisher
        .publish(RECORDING_SEGMENT_READY_EVENT, &valid_body)
        .await
        .unwrap();
    let delivery = next_delivery(&mut consumer).await;
    assert_eq!(delivery.data, valid_body);
    consumer.reject(&delivery).await.unwrap();
    publisher
        .publish(RECORDING_SEGMENT_READY_EVENT, b"poison-replay" as &[u8])
        .await
        .unwrap();
    let delivery = next_delivery(&mut consumer).await;
    assert_eq!(delivery.data, b"poison-replay");
    consumer.reject(&delivery).await.unwrap();

    let views = wait_dead_letters(&operations, &["poison", "poison-replay"]).await;
    let replay_view = views
        .iter()
        .find(|view| view.message_id == Some(envelope.message_id))
        .expect("valid envelope metadata is parsed from the dead letter");
    assert_eq!(
        replay_view.event_type.as_deref(),
        Some(RECORDING_SEGMENT_READY_EVENT)
    );
    assert_eq!(
        views.iter().filter(|view| view.payload == "poison").count(),
        1,
        "listing requeues messages instead of consuming them"
    );
    assert!(views.len() >= 3);

    let report = operations.replay_dead_letters(100).await.unwrap();
    assert_eq!(report.replayed, 1);
    assert_eq!(report.skipped, views.len() as u32 - 1);
    let remaining = operations.list_dead_letters(100).await.unwrap();
    assert_eq!(remaining.len(), views.len() - 1);
    assert!(remaining.iter().any(|view| view.payload == "poison-replay"));
    assert!(
        remaining
            .iter()
            .all(|view| view.message_id != Some(envelope.message_id))
    );

    let replayed = next_delivery(&mut consumer).await;
    assert_eq!(replayed.data, valid_body);
    assert_eq!(retry_count(&replayed), 0, "replay resets the retry budget");
    consumer.ack(&replayed).await.unwrap();
}

async fn wait_dead_letters(
    operations: &insight_communal::messaging::RabbitMqEventOperations,
    expected_payloads: &[&str],
) -> Vec<insight_application::operations::DeadLetterView> {
    for _ in 0..40 {
        let views = operations.list_dead_letters(100).await.unwrap();
        if expected_payloads
            .iter()
            .all(|payload| views.iter().any(|view| view.payload == **payload))
        {
            return views;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("expected dead letters did not appear");
}
