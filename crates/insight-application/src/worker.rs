//! Worker-facing use-case orchestration for event-driven jobs.

use std::sync::Arc;

use chrono::Utc;
use insight_domain::ports::RepositoryError;
use thiserror::Error;
use uuid::Uuid;

use crate::analytics::{VideoAnalysisError, VideoAnalysisService};
use crate::events::{
    EventEnvelope, InboxClaim, InboxRepository, RECORDING_SEGMENT_READY_EVENT,
    RECORDING_SEGMENT_READY_SCHEMA_VERSION, RecordingSegmentReadyPayload,
};

/// Result of handling one recording segment-ready event.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SegmentReadyOutcome {
    /// Offline analysis completed and its detections were persisted.
    Processed {
        /// Identifier of the created analysis run.
        analysis_id: Uuid,
        /// Number of faces matched to the host reference.
        matched_faces: u32,
    },
    /// The message id was already completed; the redelivery is a safe duplicate.
    Duplicate,
    /// Another consumer holds an unexpired unfinished claim; the delivery must be retried later.
    InProgress,
    /// Analytics is disabled, so the event is acknowledged without doing work.
    AnalyticsDisabled,
}

/// Errors returned by the segment-ready event handler.
#[derive(Debug, Error)]
pub enum SegmentReadyHandlerError {
    /// The message does not match the expected event contract.
    #[error("invalid segment-ready message: {0}")]
    InvalidEnvelope(String),
    /// The inbox could not be read or written.
    #[error(transparent)]
    Repository(#[from] RepositoryError),
    /// Offline analytics failed or could not persist its result.
    #[error(transparent)]
    Analytics(#[from] VideoAnalysisError),
}

/// Idempotent handler that turns `insight.recording.segment_ready` into an offline analysis run.
#[derive(Clone)]
pub struct SegmentReadyHandler {
    analytics: Option<Arc<VideoAnalysisService>>,
    inbox: Arc<dyn InboxRepository>,
    consumer_name: String,
    inbox_claim_ttl_secs: u64,
}

impl SegmentReadyHandler {
    /// Create a handler with an optional analytics service and a durable consumer inbox.
    pub fn new(
        analytics: Option<Arc<VideoAnalysisService>>,
        inbox: Arc<dyn InboxRepository>,
        consumer_name: impl Into<String>,
        inbox_claim_ttl_secs: u64,
    ) -> Self {
        Self {
            analytics,
            inbox,
            consumer_name: consumer_name.into(),
            inbox_claim_ttl_secs,
        }
    }

    /// Validate the envelope, claim its message id, execute the work, and complete/release the claim.
    pub async fn handle(
        &self,
        envelope: &EventEnvelope,
    ) -> Result<SegmentReadyOutcome, SegmentReadyHandlerError> {
        if envelope.event_type != RECORDING_SEGMENT_READY_EVENT {
            return Err(SegmentReadyHandlerError::InvalidEnvelope(format!(
                "unexpected event type `{}`",
                envelope.event_type
            )));
        }
        if envelope.schema_version != RECORDING_SEGMENT_READY_SCHEMA_VERSION {
            return Err(SegmentReadyHandlerError::InvalidEnvelope(format!(
                "unsupported schema version {}",
                envelope.schema_version
            )));
        }
        if envelope.message_id.is_nil() {
            return Err(SegmentReadyHandlerError::InvalidEnvelope(
                "message id must not be nil".to_string(),
            ));
        }
        let payload: RecordingSegmentReadyPayload = envelope.decode_payload().map_err(|error| {
            SegmentReadyHandlerError::InvalidEnvelope(format!("payload shape mismatch: {error}"))
        })?;
        let Some(analytics) = &self.analytics else {
            return Ok(SegmentReadyOutcome::AnalyticsDisabled);
        };
        match self
            .inbox
            .claim_message(
                &self.consumer_name,
                envelope.message_id,
                Utc::now(),
                self.inbox_claim_ttl_secs,
            )
            .await?
        {
            InboxClaim::Claimed => {}
            InboxClaim::AlreadyCompleted => return Ok(SegmentReadyOutcome::Duplicate),
            InboxClaim::InProgress => return Ok(SegmentReadyOutcome::InProgress),
        }
        match analytics
            .analyze_segment(payload.room_id, payload.segment_id)
            .await
        {
            Ok(detail) => {
                self.inbox
                    .complete_message(&self.consumer_name, envelope.message_id)
                    .await?;
                Ok(SegmentReadyOutcome::Processed {
                    analysis_id: detail.analysis.id,
                    matched_faces: detail.analysis.matched_faces,
                })
            }
            Err(error) => {
                if let Err(release_error) = self
                    .inbox
                    .release_message(&self.consumer_name, envelope.message_id)
                    .await
                {
                    tracing::warn!(
                        %release_error,
                        message_id = %envelope.message_id,
                        "failed to release consumer inbox claim after handler failure"
                    );
                }
                Err(error.into())
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use async_trait::async_trait;
    use chrono::Utc;
    use insight_domain::ports::RepositoryError;
    use serde_json::json;

    use super::*;
    use crate::events::{
        RECORDING_SEGMENT_READY_EVENT, RECORDING_SEGMENT_READY_SCHEMA_VERSION,
        RecordingSegmentReadyPayload,
    };

    struct PanicInbox;

    #[async_trait]
    impl InboxRepository for PanicInbox {
        async fn claim_message(
            &self,
            _: &str,
            _: Uuid,
            _: chrono::DateTime<Utc>,
            _: u64,
        ) -> Result<InboxClaim, RepositoryError> {
            panic!("inbox must not be called when analytics is disabled")
        }

        async fn complete_message(&self, _: &str, _: Uuid) -> Result<(), RepositoryError> {
            panic!("inbox must not be called when analytics is disabled")
        }

        async fn release_message(&self, _: &str, _: Uuid) -> Result<(), RepositoryError> {
            panic!("inbox must not be called when analytics is disabled")
        }
    }

    fn valid_envelope() -> EventEnvelope {
        let timestamp = Utc::now();
        let payload = RecordingSegmentReadyPayload {
            room_id: Uuid::now_v7(),
            live_session_id: Uuid::now_v7(),
            recording_run_id: Uuid::now_v7(),
            segment_id: Uuid::now_v7(),
            sequence: 0,
            bucket: "local".to_string(),
            object_key: "recordings/test/0.ts".to_string(),
            content_type: "video/mp2t".to_string(),
            byte_size: 1,
            sha256: None,
            started_at: timestamp,
            ended_at: timestamp,
            uploaded_at: timestamp,
        };
        EventEnvelope {
            message_id: Uuid::now_v7(),
            event_type: RECORDING_SEGMENT_READY_EVENT.to_string(),
            schema_version: RECORDING_SEGMENT_READY_SCHEMA_VERSION,
            occurred_at: timestamp,
            trace_id: None,
            payload: json!(payload),
        }
    }

    #[tokio::test]
    async fn disabled_analytics_acknowledges_without_claiming_or_work() {
        let handler = SegmentReadyHandler::new(None, Arc::new(PanicInbox), "test", 10);
        let outcome = handler.handle(&valid_envelope()).await.unwrap();
        assert_eq!(outcome, SegmentReadyOutcome::AnalyticsDisabled);
    }

    #[tokio::test]
    async fn invalid_event_type_and_schema_are_rejected_before_inbox_operations() {
        let handler = SegmentReadyHandler::new(None, Arc::new(PanicInbox), "test", 10);
        let mut envelope = valid_envelope();
        envelope.event_type = "insight.other.event".to_string();
        assert!(matches!(
            handler.handle(&envelope).await,
            Err(SegmentReadyHandlerError::InvalidEnvelope(_))
        ));
        let mut envelope = valid_envelope();
        envelope.schema_version = 2;
        assert!(matches!(
            handler.handle(&envelope).await,
            Err(SegmentReadyHandlerError::InvalidEnvelope(_))
        ));
        let mut envelope = valid_envelope();
        envelope.payload = json!({"unexpected": true});
        assert!(matches!(
            handler.handle(&envelope).await,
            Err(SegmentReadyHandlerError::InvalidEnvelope(_))
        ));
    }
}
