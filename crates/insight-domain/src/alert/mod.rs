//! Host-live states and alert records.

use chrono::{DateTime, Utc};
use uuid::Uuid;

use crate::analytics::NormalizedBox;

/// Rule-based state for whether the room host is currently present in the live stream.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HostPresenceState {
    /// Not enough samples yet or no current live session.
    Unknown,
    /// A face box has been detected in enough recent samples.
    HostPresent,
    /// No face box has been confirmed in enough recent samples.
    HostAbsent,
}

impl HostPresenceState {
    /// Stable value stored in PostgreSQL.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Unknown => "unknown",
            Self::HostPresent => "host_present",
            Self::HostAbsent => "host_absent",
        }
    }
}

/// Latest real-time host-presence state for one room.
#[derive(Debug, Clone, PartialEq)]
pub struct HostLiveState {
    /// Room whose stream is sampled.
    pub room_id: Uuid,
    /// Live session the counters describe.
    pub live_session_id: Uuid,
    /// Confirmed state.
    pub state: HostPresenceState,
    /// Consecutive successful samples with at least one face box.
    pub consecutive_present: u32,
    /// Consecutive successful samples without a face box.
    pub consecutive_absent: u32,
    /// Time of the most recent completed sample.
    pub last_sample_at: Option<DateTime<Utc>>,
    /// Legacy person detections; not populated by face-box-only realtime sampling.
    pub last_person_detections: Option<u32>,
    /// Detected face boxes in the most recent sample.
    pub last_matched_faces: Option<u32>,
    /// Normalized face boxes from the most recent completed sample.
    pub last_face_boxes: Option<Vec<NormalizedBox>>,
    /// Most recent sampling error, if any.
    pub last_error: Option<String>,
    /// When the confirmed state last changed.
    pub changed_at: Option<DateTime<Utc>>,
    /// When the state row was last updated.
    pub updated_at: DateTime<Utc>,
}

impl HostLiveState {
    /// Fresh unknown state for a new live session.
    pub fn initial(room_id: Uuid, live_session_id: Uuid, now: DateTime<Utc>) -> Self {
        Self {
            room_id,
            live_session_id,
            state: HostPresenceState::Unknown,
            consecutive_present: 0,
            consecutive_absent: 0,
            last_sample_at: None,
            last_person_detections: None,
            last_matched_faces: None,
            last_face_boxes: None,
            last_error: None,
            changed_at: None,
            updated_at: now,
        }
    }
}

/// Rule transition recorded as an alert.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HostLiveAlertKind {
    /// The host was confirmed present after absence/unknown.
    HostLiveStarted,
    /// The host was confirmed absent after being present.
    HostLiveEnded,
}

impl HostLiveAlertKind {
    /// Stable value stored in PostgreSQL.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::HostLiveStarted => "host_live_started",
            Self::HostLiveEnded => "host_live_ended",
        }
    }
}

/// One host-live transition alert and its webhook delivery state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostLiveAlert {
    /// Alert identifier.
    pub id: Uuid,
    /// Room whose stream produced the alert.
    pub room_id: Uuid,
    /// Live session in which the transition occurred.
    pub live_session_id: Uuid,
    /// Transition kind.
    pub kind: HostLiveAlertKind,
    /// When the transition was confirmed.
    pub occurred_at: DateTime<Utc>,
    /// Safe reason text without biometric data.
    pub reason: String,
    /// Legacy person detections; zero for face-box-only realtime sampling.
    pub person_detections: u32,
    /// Detected face boxes in the confirming sample.
    pub matched_faces: u32,
    /// When a webhook delivery succeeded.
    pub notified_at: Option<DateTime<Utc>>,
    /// Number of webhook attempts made.
    pub notification_attempts: u32,
    /// Next eligible webhook attempt; null means no pending delivery.
    pub next_notification_at: Option<DateTime<Utc>>,
    /// Last webhook failure text, if any.
    pub last_notification_error: Option<String>,
}

impl HostLiveAlert {
    /// Create a pending alert with a fresh identifier.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        room_id: Uuid,
        live_session_id: Uuid,
        kind: HostLiveAlertKind,
        occurred_at: DateTime<Utc>,
        reason: String,
        person_detections: u32,
        matched_faces: u32,
        next_notification_at: Option<DateTime<Utc>>,
    ) -> Self {
        Self {
            id: Uuid::now_v7(),
            room_id,
            live_session_id,
            kind,
            occurred_at,
            reason,
            person_detections,
            matched_faces,
            notified_at: None,
            notification_attempts: 0,
            next_notification_at,
            last_notification_error: None,
        }
    }
}
