//! Point-in-time measurements collected for a live room.

use chrono::{DateTime, Utc};
use uuid::Uuid;

use crate::error::DomainError;
use crate::session::{LiveSession, LiveStatus};

/// One observed state of a monitored room.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoomSnapshot {
    /// Snapshot identifier.
    pub id: Uuid,
    /// Room this observation belongs to.
    pub room_id: Uuid,
    /// Live session the observation belongs to, when one is known.
    pub live_session_id: Option<Uuid>,
    /// Time at which the platform data was observed.
    pub captured_at: DateTime<Utc>,
    /// Whether the room was live at that time.
    pub status: LiveStatus,
    /// Viewer count reported by the platform, when available.
    pub viewer_count: Option<u32>,
}

impl RoomSnapshot {
    /// Create a new snapshot at `captured_at`.
    pub fn new(
        room_id: Uuid,
        live_session: Option<&LiveSession>,
        captured_at: DateTime<Utc>,
        status: LiveStatus,
        viewer_count: Option<u32>,
    ) -> Result<Self, DomainError> {
        let live_session_id = match live_session {
            Some(session) => {
                if session.room_id != room_id {
                    return Err(DomainError::RoomSessionMismatch);
                }
                if captured_at < session.started_at {
                    return Err(DomainError::InvalidObservationTime);
                }
                Some(session.id)
            }
            None => None,
        };

        Ok(Self {
            id: Uuid::now_v7(),
            room_id,
            live_session_id,
            captured_at,
            status,
            viewer_count,
        })
    }

    /// Whether the snapshot represents a live room.
    pub const fn is_live(&self) -> bool {
        self.status.is_live()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reports_live_state() {
        let snapshot = RoomSnapshot {
            id: Uuid::now_v7(),
            room_id: Uuid::now_v7(),
            live_session_id: None,
            captured_at: DateTime::from_timestamp(1_000, 0).expect("valid timestamp"),
            status: LiveStatus::Live,
            viewer_count: Some(42),
        };
        assert!(snapshot.is_live());
        assert_eq!(snapshot.viewer_count, Some(42));
    }

    #[test]
    fn links_a_snapshot_to_a_session_in_the_same_room() {
        let room_id = Uuid::now_v7();
        let session = LiveSession::start(room_id, DateTime::from_timestamp(1_000, 0).unwrap());
        let captured_at = DateTime::from_timestamp(1_010, 0).unwrap();
        let snapshot = RoomSnapshot::new(
            room_id,
            Some(&session),
            captured_at,
            LiveStatus::Live,
            Some(7),
        )
        .expect("snapshot is valid");

        assert_eq!(snapshot.live_session_id, Some(session.id));
    }

    #[test]
    fn rejects_a_session_from_another_room() {
        let room_id = Uuid::now_v7();
        let other_session =
            LiveSession::start(Uuid::now_v7(), DateTime::from_timestamp(1_000, 0).unwrap());
        let error = RoomSnapshot::new(
            room_id,
            Some(&other_session),
            DateTime::from_timestamp(1_010, 0).unwrap(),
            LiveStatus::Live,
            None,
        )
        .expect_err("mismatched session is rejected");

        assert_eq!(error, DomainError::RoomSessionMismatch);
    }
}
