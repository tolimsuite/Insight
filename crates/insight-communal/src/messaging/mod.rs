//! RabbitMQ publisher, consumer, and durable topology for reliable analytics work.

use async_trait::async_trait;
use futures_util::StreamExt;
use insight_application::events::{
    EventEnvelope, EventPublishError, EventPublisher, RECORDING_SEGMENT_READY_EVENT,
};
use insight_application::operations::{
    DeadLetterOperations, DeadLetterView, EventOperationsError, ReplayReport,
};
use lapin::message::Delivery;
use lapin::options::{
    BasicAckOptions, BasicConsumeOptions, BasicGetOptions, BasicNackOptions, BasicPublishOptions,
    BasicQosOptions, BasicRejectOptions, ConfirmSelectOptions, ExchangeDeclareOptions,
    QueueBindOptions, QueueDeclareOptions,
};
use lapin::types::{AMQPValue, FieldTable};
use lapin::{
    BasicProperties, Channel, Confirmation, Connection, ConnectionProperties, Consumer,
    ExchangeKind,
};

/// Topic exchange for domain events.
pub const EVENTS_EXCHANGE: &str = "insight.events";
/// Direct exchange receiving delayed retry deliveries.
pub const RETRY_EXCHANGE: &str = "insight.retry";
/// Direct exchange receiving poison and exhausted deliveries.
pub const DEAD_EXCHANGE: &str = "insight.dead";
/// Main analytics consumer queue.
pub const ANALYTICS_QUEUE: &str = "insight.worker.analytics";
/// Retry queue; per-message expiration feeds it back to the main exchange.
pub const ANALYTICS_RETRY_QUEUE: &str = "insight.worker.analytics.retry";
/// Dead-letter queue for invalid or exhausted analytics messages.
pub const ANALYTICS_DEAD_QUEUE: &str = "insight.worker.analytics.dead";
/// Routing key for the analytics retry queue.
pub const ANALYTICS_RETRY_KEY: &str = "analytics.retry";
/// Routing key for the analytics dead queue.
pub const ANALYTICS_DEAD_KEY: &str = "analytics.dead";
/// Stable inbox consumer name for the analytics queue worker.
pub const ANALYTICS_CONSUMER_NAME: &str = "insight.worker.analytics";
const RETRY_HEADER: &str = "x-insight-retry";

/// Errors from a message broker operation.
#[derive(Debug, thiserror::Error)]
#[error("message broker operation failed: {0}")]
pub struct MessagingError(pub String);

impl From<lapin::Error> for MessagingError {
    fn from(error: lapin::Error) -> Self {
        Self(error.to_string())
    }
}

/// Durable RabbitMQ topology owner and connection holder.
pub struct RabbitMqBroker {
    connection: Connection,
    publish_channel: Channel,
}

impl RabbitMqBroker {
    /// Connect to RabbitMQ, declare the durable analytics topology, and enable confirms.
    pub async fn connect(url: &str) -> Result<Self, MessagingError> {
        let connection = Connection::connect(url, ConnectionProperties::default()).await?;
        let topology_channel = connection.create_channel().await?;
        declare_topology(&topology_channel).await?;
        let publish_channel = connection.create_channel().await?;
        publish_channel
            .confirm_select(ConfirmSelectOptions::default())
            .await?;
        Ok(Self {
            connection,
            publish_channel,
        })
    }

    /// Clone the confirmed publisher channel.
    pub fn publisher(&self) -> RabbitMqPublisher {
        RabbitMqPublisher {
            channel: self.publish_channel.clone(),
        }
    }

    /// Open a manual-ack analytics consumer with the requested prefetch count.
    pub async fn analytics_consumer(
        &self,
        prefetch_count: u16,
    ) -> Result<AnalyticsConsumer, MessagingError> {
        self.consumer_for_queue(ANALYTICS_QUEUE, prefetch_count)
            .await
    }

    /// Open a manual-ack consumer for an already declared queue (used for dead-letter inspection).
    pub async fn consumer_for_queue(
        &self,
        queue: &str,
        prefetch_count: u16,
    ) -> Result<AnalyticsConsumer, MessagingError> {
        let channel = self.connection.create_channel().await?;
        channel
            .basic_qos(prefetch_count, BasicQosOptions::default())
            .await?;
        let consumer = channel
            .basic_consume(
                queue.into(),
                "".into(),
                BasicConsumeOptions::default(),
                FieldTable::default(),
            )
            .await?;
        Ok(AnalyticsConsumer {
            _channel: channel,
            consumer,
        })
    }
}

async fn declare_topology(channel: &Channel) -> Result<(), MessagingError> {
    let durable = ExchangeDeclareOptions {
        durable: true,
        ..ExchangeDeclareOptions::default()
    };
    channel
        .exchange_declare(
            EVENTS_EXCHANGE.into(),
            ExchangeKind::Topic,
            durable,
            FieldTable::default(),
        )
        .await?;
    channel
        .exchange_declare(
            RETRY_EXCHANGE.into(),
            ExchangeKind::Direct,
            durable,
            FieldTable::default(),
        )
        .await?;
    channel
        .exchange_declare(
            DEAD_EXCHANGE.into(),
            ExchangeKind::Direct,
            durable,
            FieldTable::default(),
        )
        .await?;

    let mut main_arguments = FieldTable::default();
    main_arguments.insert(
        "x-dead-letter-exchange".into(),
        AMQPValue::LongString(DEAD_EXCHANGE.to_string().into()),
    );
    main_arguments.insert(
        "x-dead-letter-routing-key".into(),
        AMQPValue::LongString(ANALYTICS_DEAD_KEY.to_string().into()),
    );
    channel
        .queue_declare(
            ANALYTICS_QUEUE.into(),
            QueueDeclareOptions {
                durable: true,
                ..QueueDeclareOptions::default()
            },
            main_arguments,
        )
        .await?;
    channel
        .queue_bind(
            ANALYTICS_QUEUE.into(),
            EVENTS_EXCHANGE.into(),
            RECORDING_SEGMENT_READY_EVENT.into(),
            QueueBindOptions::default(),
            FieldTable::default(),
        )
        .await?;

    let mut retry_arguments = FieldTable::default();
    retry_arguments.insert(
        "x-dead-letter-exchange".into(),
        AMQPValue::LongString(EVENTS_EXCHANGE.to_string().into()),
    );
    retry_arguments.insert(
        "x-dead-letter-routing-key".into(),
        AMQPValue::LongString(RECORDING_SEGMENT_READY_EVENT.to_string().into()),
    );
    channel
        .queue_declare(
            ANALYTICS_RETRY_QUEUE.into(),
            QueueDeclareOptions {
                durable: true,
                ..QueueDeclareOptions::default()
            },
            retry_arguments,
        )
        .await?;
    channel
        .queue_bind(
            ANALYTICS_RETRY_QUEUE.into(),
            RETRY_EXCHANGE.into(),
            ANALYTICS_RETRY_KEY.into(),
            QueueBindOptions::default(),
            FieldTable::default(),
        )
        .await?;

    channel
        .queue_declare(
            ANALYTICS_DEAD_QUEUE.into(),
            QueueDeclareOptions {
                durable: true,
                ..QueueDeclareOptions::default()
            },
            FieldTable::default(),
        )
        .await?;
    channel
        .queue_bind(
            ANALYTICS_DEAD_QUEUE.into(),
            DEAD_EXCHANGE.into(),
            ANALYTICS_DEAD_KEY.into(),
            QueueBindOptions::default(),
            FieldTable::default(),
        )
        .await?;
    Ok(())
}

/// Confirmed RabbitMQ publisher with persistent, JSON-typed messages and retry helpers.
#[derive(Clone)]
pub struct RabbitMqPublisher {
    channel: Channel,
}

impl RabbitMqPublisher {
    async fn publish_to(
        &self,
        exchange: &str,
        routing_key: &str,
        payload: &[u8],
        properties: BasicProperties,
    ) -> Result<(), MessagingError> {
        let confirm = self
            .channel
            .basic_publish(
                exchange.into(),
                routing_key.into(),
                BasicPublishOptions {
                    mandatory: true,
                    immediate: false,
                },
                payload,
                properties,
            )
            .await?;
        match confirm.await? {
            Confirmation::Ack(None) => Ok(()),
            Confirmation::Ack(Some(returned)) => Err(MessagingError(format!(
                "broker returned unroutable message: {}",
                returned.routing_key
            ))),
            Confirmation::Nack(_) => Err(MessagingError(
                "broker negatively confirmed publish".to_string(),
            )),
            Confirmation::NotRequested => Err(MessagingError(
                "publisher confirms were not enabled".to_string(),
            )),
        }
    }

    /// Publish a retry copy with per-message TTL and increment the retry counter header.
    pub async fn publish_retry(
        &self,
        payload: &[u8],
        next_retry_count: u32,
        delay_ms: u64,
    ) -> Result<(), MessagingError> {
        let mut headers = FieldTable::default();
        headers.insert(RETRY_HEADER.into(), AMQPValue::LongUInt(next_retry_count));
        let properties = BasicProperties::default()
            .with_content_type("application/json".into())
            .with_delivery_mode(2)
            .with_headers(headers)
            .with_expiration(delay_ms.to_string().into());
        self.publish_to(RETRY_EXCHANGE, ANALYTICS_RETRY_KEY, payload, properties)
            .await
    }
}

#[async_trait]
impl EventPublisher for RabbitMqPublisher {
    async fn publish(&self, routing_key: &str, payload: &[u8]) -> Result<(), EventPublishError> {
        let properties = BasicProperties::default()
            .with_content_type("application/json".into())
            .with_delivery_mode(2);
        self.publish_to(EVENTS_EXCHANGE, routing_key, payload, properties)
            .await
            .map_err(|error| EventPublishError::Unavailable(error.to_string()))
    }
}

/// Manual-ack consumer for the analytics work queue.
pub struct AnalyticsConsumer {
    _channel: Channel,
    consumer: Consumer,
}

impl AnalyticsConsumer {
    /// Receive the next delivery, or `None` if the consumer was cancelled.
    pub async fn next(&mut self) -> Result<Option<Delivery>, MessagingError> {
        match self.consumer.next().await {
            Some(Ok(delivery)) => Ok(Some(delivery)),
            Some(Err(error)) => Err(error.into()),
            None => Ok(None),
        }
    }

    /// Acknowledge a delivery after its handler or retry/dead routing succeeded.
    pub async fn ack(&self, delivery: &Delivery) -> Result<(), MessagingError> {
        delivery.ack(BasicAckOptions::default()).await?;
        Ok(())
    }

    /// Reject without requeue so the main queue dead-letters the message.
    pub async fn reject(&self, delivery: &Delivery) -> Result<(), MessagingError> {
        delivery
            .reject(BasicRejectOptions { requeue: false })
            .await?;
        Ok(())
    }

    /// Return an unprocessable delivery to the main queue after a transient transport failure.
    pub async fn requeue(&self, delivery: &Delivery) -> Result<(), MessagingError> {
        delivery
            .nack(BasicNackOptions {
                multiple: false,
                requeue: true,
            })
            .await?;
        Ok(())
    }
}

/// Number of retries already scheduled for this delivery (zero for the first attempt).
pub fn retry_count(delivery: &Delivery) -> u32 {
    let Some(headers) = delivery.properties.headers() else {
        return 0;
    };
    let Some(value) = headers.inner().get(RETRY_HEADER) else {
        return 0;
    };
    match value {
        AMQPValue::LongUInt(value) => *value,
        AMQPValue::LongInt(value) => u32::try_from(*value).unwrap_or(0),
        AMQPValue::LongLongInt(value) => u32::try_from(*value).unwrap_or(0),
        AMQPValue::ShortUInt(value) => u32::from(*value),
        AMQPValue::ShortShortUInt(value) => u32::from(*value),
        _ => 0,
    }
}

/// Exponential retry delay for the next retry count, capped at `max_ms`.
pub fn retry_delay_ms(next_retry_count: u32, base_ms: u64, max_ms: u64) -> u64 {
    let exponent = next_retry_count.saturating_sub(1).min(20);
    let multiplier = 1_u128 << exponent;
    let delay = u128::from(base_ms)
        .saturating_mul(multiplier)
        .min(u128::from(max_ms));
    u64::try_from(delay).unwrap_or(max_ms)
}

/// Confirmed admin operations over the dead-letter queue.
pub struct RabbitMqEventOperations {
    broker: RabbitMqBroker,
    channel: Channel,
}

impl RabbitMqBroker {
    /// Take ownership of the broker and open a separate channel for dead-letter operations.
    pub async fn into_event_operations(self) -> Result<RabbitMqEventOperations, MessagingError> {
        let channel = self.connection.create_channel().await?;
        Ok(RabbitMqEventOperations {
            broker: self,
            channel,
        })
    }
}

fn dead_letter_view(delivery: &Delivery) -> DeadLetterView {
    let envelope = serde_json::from_slice::<EventEnvelope>(&delivery.data).ok();
    DeadLetterView {
        message_id: envelope.as_ref().map(|envelope| envelope.message_id),
        event_type: envelope.map(|envelope| envelope.event_type),
        retry_count: retry_count(delivery),
        redelivered: delivery.redelivered,
        payload: String::from_utf8_lossy(&delivery.data).into_owned(),
    }
}

#[async_trait]
impl DeadLetterOperations for RabbitMqEventOperations {
    async fn list_dead_letters(
        &self,
        limit: u16,
    ) -> Result<Vec<DeadLetterView>, EventOperationsError> {
        let mut deliveries = Vec::new();
        for _ in 0..limit {
            match self
                .channel
                .basic_get(
                    ANALYTICS_DEAD_QUEUE.into(),
                    BasicGetOptions { no_ack: false },
                )
                .await
            {
                Ok(Some(message)) => deliveries.push(message.delivery),
                Ok(None) => break,
                Err(error) => {
                    for delivery in &deliveries {
                        let _ = delivery
                            .nack(BasicNackOptions {
                                multiple: false,
                                requeue: true,
                            })
                            .await;
                    }
                    return Err(EventOperationsError::Broker(error.to_string()));
                }
            }
        }
        let views = deliveries.iter().map(dead_letter_view).collect();
        for delivery in &deliveries {
            delivery
                .nack(BasicNackOptions {
                    multiple: false,
                    requeue: true,
                })
                .await
                .map_err(|error| EventOperationsError::Broker(error.to_string()))?;
        }
        Ok(views)
    }

    async fn replay_dead_letters(&self, limit: u16) -> Result<ReplayReport, EventOperationsError> {
        let mut report = ReplayReport::default();
        let mut skipped_deliveries = Vec::new();
        for _ in 0..limit {
            let message = match self
                .channel
                .basic_get(
                    ANALYTICS_DEAD_QUEUE.into(),
                    BasicGetOptions { no_ack: false },
                )
                .await
            {
                Ok(Some(message)) => message,
                Ok(None) => break,
                Err(error) => {
                    requeue_skipped(&skipped_deliveries).await;
                    return Err(EventOperationsError::Broker(error.to_string()));
                }
            };
            let delivery = message.delivery;
            let envelope = match serde_json::from_slice::<EventEnvelope>(&delivery.data) {
                Ok(envelope) if !envelope.event_type.is_empty() => envelope,
                _ => {
                    skipped_deliveries.push(delivery);
                    report.skipped += 1;
                    continue;
                }
            };
            if let Err(error) = self
                .broker
                .publisher()
                .publish(&envelope.event_type, &delivery.data)
                .await
            {
                let _ = delivery
                    .nack(BasicNackOptions {
                        multiple: false,
                        requeue: true,
                    })
                    .await;
                requeue_skipped(&skipped_deliveries).await;
                return Err(EventOperationsError::Broker(error.to_string()));
            }
            if let Err(error) = delivery.ack(BasicAckOptions::default()).await {
                requeue_skipped(&skipped_deliveries).await;
                return Err(EventOperationsError::Broker(error.to_string()));
            }
            report.replayed += 1;
        }
        for delivery in &skipped_deliveries {
            delivery
                .nack(BasicNackOptions {
                    multiple: false,
                    requeue: true,
                })
                .await
                .map_err(|error| EventOperationsError::Broker(error.to_string()))?;
        }
        Ok(report)
    }
}

async fn requeue_skipped(deliveries: &[Delivery]) {
    for delivery in deliveries {
        let _ = delivery
            .nack(BasicNackOptions {
                multiple: false,
                requeue: true,
            })
            .await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retry_delays_are_exponential_and_capped() {
        assert_eq!(retry_delay_ms(1, 100, 350), 100);
        assert_eq!(retry_delay_ms(2, 100, 350), 200);
        assert_eq!(retry_delay_ms(3, 100, 350), 350);
        assert_eq!(retry_delay_ms(30, 100, 350), 350);
    }

    #[test]
    fn topology_names_are_stable_and_distinct() {
        let names = [
            EVENTS_EXCHANGE,
            RETRY_EXCHANGE,
            DEAD_EXCHANGE,
            ANALYTICS_QUEUE,
            ANALYTICS_RETRY_QUEUE,
            ANALYTICS_DEAD_QUEUE,
            ANALYTICS_RETRY_KEY,
            ANALYTICS_DEAD_KEY,
        ];
        let unique: std::collections::HashSet<_> = names.iter().copied().collect();
        assert_eq!(unique.len(), names.len());
    }
}
