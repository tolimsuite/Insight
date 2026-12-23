//! Ignored integration test for the RabbitMQ topology, confirms, retries, and dead-letter path.

use std::time::Duration;

use insight_application::events::{EventPublisher, RECORDING_SEGMENT_READY_EVENT};
use insight_communal::messaging::{
    ANALYTICS_DEAD_QUEUE, AnalyticsConsumer, RabbitMqBroker, retry_count,
};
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

    let mut dead = broker
        .consumer_for_queue(ANALYTICS_DEAD_QUEUE, 1)
        .await
        .unwrap();
    let delivery = next_delivery(&mut dead).await;
    assert_eq!(delivery.data, b"poison");
    dead.ack(&delivery).await.unwrap();
}
