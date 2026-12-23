//! Stable message contracts and outbox/inbox ports for reliable event delivery.

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use insight_domain::ports::RepositoryError;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::Value;
use uuid::Uuid;

/// Routing key and event type emitted after a finalized recording segment becomes ready.
pub const RECORDING_SEGMENT_READY_EVENT: &str = "insight.recording.segment_ready";
/// Schema version of [`RecordingSegmentReadyPayload`].
pub const RECORDING_SEGMENT_READY_SCHEMA_VERSION: u16 = 1;

/// Stable envelope carried by every RabbitMQ event and outbox row.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EventEnvelope {
    /// Unique message identifier used for consumer deduplication.
    pub message_id: Uuid,
    /// Lowercase dotted event type and routing key.
    #[serde(rename = "type")]
    pub event_type: String,
    /// Payload schema version.
    pub schema_version: u16,
    /// When the domain event occurred.
    pub occurred_at: DateTime<Utc>,
    /// Optional correlation identifier.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub trace_id: Option<String>,
    /// Event-specific JSON payload.
    pub payload: Value,
}

impl EventEnvelope {
    /// Build a new envelope with a fresh message identifier.
    pub fn new<T: Serialize>(
        event_type: &str,
        schema_version: u16,
        occurred_at: DateTime<Utc>,
        payload: &T,
    ) -> Result<Self, serde_json::Error> {
        Ok(Self {
            message_id: Uuid::now_v7(),
            event_type: event_type.to_string(),
            schema_version,
            occurred_at,
            trace_id: None,
            payload: serde_json::to_value(payload)?,
        })
    }

    /// Deserialize the event-specific payload, returning an error for shape mismatches.
    pub fn decode_payload<T: DeserializeOwned>(&self) -> Result<T, serde_json::Error> {
        serde_json::from_value(self.payload.clone())
    }
}

/// Payload for `insight.recording.segment_ready`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecordingSegmentReadyPayload {
    /// Room that owns the recording.
    pub room_id: Uuid,
    /// Live session that produced the segment.
    pub live_session_id: Uuid,
    /// Recording run that produced the segment.
    pub recording_run_id: Uuid,
    /// Finalized segment identifier.
    pub segment_id: Uuid,
    /// Zero-based sequence within the run.
    pub sequence: u32,
    /// Logical storage bucket recorded in segment metadata.
    pub bucket: String,
    /// Server-generated object key.
    pub object_key: String,
    /// Segment MIME type.
    pub content_type: String,
    /// Stored byte length.
    pub byte_size: u64,
    /// Hex SHA-256 checksum.
    pub sha256: Option<String>,
    /// Segment start time.
    pub started_at: DateTime<Utc>,
    /// Segment end time.
    pub ended_at: DateTime<Utc>,
    /// When the segment became ready.
    pub uploaded_at: DateTime<Utc>,
}

/// Build the `insight.recording.segment_ready` envelope for a ready segment.
pub fn recording_segment_ready_envelope(
    payload: &RecordingSegmentReadyPayload,
    occurred_at: DateTime<Utc>,
) -> Result<EventEnvelope, serde_json::Error> {
    EventEnvelope::new(
        RECORDING_SEGMENT_READY_EVENT,
        RECORDING_SEGMENT_READY_SCHEMA_VERSION,
        occurred_at,
        payload,
    )
}

/// Stable deduplication key for a segment-ready outbox row.
pub fn segment_ready_dedup_key(segment_id: Uuid) -> String {
    format!("recording.segment_ready:{segment_id}")
}

/// One claimed outbox row ready to publish.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutboxEntry {
    /// Outbox row identifier.
    pub id: Uuid,
    /// Envelope message identifier.
    pub message_id: Uuid,
    /// Event type and routing key.
    pub event_type: String,
    /// Serialized event envelope JSON.
    pub payload: String,
    /// Number of claims/publish attempts including the current claim.
    pub attempts: u32,
}

/// Error from a message publisher.
#[derive(Debug, thiserror::Error)]
pub enum EventPublishError {
    /// The broker did not confirm the publish.
    #[error("event publish failed: {0}")]
    Unavailable(String),
}

/// Publisher transport used by the outbox relay.
#[async_trait]
pub trait EventPublisher: Send + Sync {
    /// Publish raw envelope JSON with the event type as routing key.
    async fn publish(&self, routing_key: &str, payload: &[u8]) -> Result<(), EventPublishError>;
}

/// Result of attempting to claim a consumer message id.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InboxClaim {
    /// This consumer now owns the message and should run its handler.
    Claimed,
    /// The message id was already completed and must be acknowledged as a duplicate.
    AlreadyCompleted,
    /// Another delivery holds an unexpired in-progress claim; do not run and do not discard.
    InProgress,
}

/// Durable outbox store used by the relay.
#[async_trait]
pub trait OutboxRepository: Send + Sync {
    /// Claim due, unpublished rows for at most `claim_ttl_ms` milliseconds.
    async fn claim_outbox(
        &self,
        claimer: &str,
        now: DateTime<Utc>,
        claim_ttl_ms: u64,
        limit: u32,
    ) -> Result<Vec<OutboxEntry>, RepositoryError>;

    /// Mark a row published after the broker confirmed it.
    async fn mark_outbox_published(
        &self,
        id: Uuid,
        published_at: DateTime<Utc>,
    ) -> Result<(), RepositoryError>;

    /// Return a claimed row to the due set after a failed publish attempt.
    async fn reschedule_outbox(
        &self,
        id: Uuid,
        available_at: DateTime<Utc>,
        last_error: &str,
    ) -> Result<(), RepositoryError>;
}

/// Durable consumer inbox used for idempotent at-least-once delivery.
#[async_trait]
pub trait InboxRepository: Send + Sync {
    /// Atomically claim a message for a consumer and report whether it is completed or busy.
    async fn claim_message(
        &self,
        consumer: &str,
        message_id: Uuid,
        now: DateTime<Utc>,
        lease_secs: u64,
    ) -> Result<InboxClaim, RepositoryError>;

    /// Mark a claimed message completed after the handler succeeds.
    async fn complete_message(
        &self,
        consumer: &str,
        message_id: Uuid,
    ) -> Result<(), RepositoryError>;

    /// Release an unfinished claim so a retried delivery can claim it immediately.
    async fn release_message(
        &self,
        consumer: &str,
        message_id: Uuid,
    ) -> Result<(), RepositoryError>;
}

#[cfg(test)]
mod tests {
    use chrono::TimeZone;
    use serde_json::json;

    use super::*;

    #[test]
    fn segment_ready_envelope_round_trips_and_uses_stable_contract_fields() {
        let occurred_at = Utc.with_ymd_and_hms(2026, 12, 23, 1, 0, 0).unwrap();
        let payload = RecordingSegmentReadyPayload {
            room_id: Uuid::now_v7(),
            live_session_id: Uuid::now_v7(),
            recording_run_id: Uuid::now_v7(),
            segment_id: Uuid::now_v7(),
            sequence: 3,
            bucket: "local".to_string(),
            object_key: "recordings/room/session/run/000003.ts".to_string(),
            content_type: "video/mp2t".to_string(),
            byte_size: 42,
            sha256: Some("a".repeat(64)),
            started_at: occurred_at,
            ended_at: occurred_at,
            uploaded_at: occurred_at,
        };
        let envelope = recording_segment_ready_envelope(&payload, occurred_at).unwrap();
        let encoded = serde_json::to_string(&envelope).unwrap();
        let value: Value = serde_json::from_str(&encoded).unwrap();
        assert_eq!(value["type"], RECORDING_SEGMENT_READY_EVENT);
        assert_eq!(
            value["schema_version"],
            RECORDING_SEGMENT_READY_SCHEMA_VERSION
        );
        assert!(value.get("trace_id").is_none());
        assert_eq!(value["payload"]["segment_id"], json!(payload.segment_id));
        let decoded: EventEnvelope = serde_json::from_str(&encoded).unwrap();
        assert_eq!(decoded, envelope);
        let decoded_payload: RecordingSegmentReadyPayload = decoded.decode_payload().unwrap();
        assert_eq!(decoded_payload, payload);
        assert_eq!(
            segment_ready_dedup_key(payload.segment_id),
            format!("recording.segment_ready:{}", payload.segment_id)
        );
    }

    #[test]
    fn envelope_rejects_invalid_event_type_and_schema_on_decode() {
        let envelope = EventEnvelope {
            message_id: Uuid::now_v7(),
            event_type: "insight.other.event".to_string(),
            schema_version: 1,
            occurred_at: Utc::now(),
            trace_id: Some("trace-1".to_string()),
            payload: json!({}),
        };
        assert_ne!(envelope.event_type, RECORDING_SEGMENT_READY_EVENT);
        assert!(
            envelope
                .decode_payload::<RecordingSegmentReadyPayload>()
                .is_err()
        );
    }
}
