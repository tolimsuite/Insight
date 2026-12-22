//! Point-in-time measurements collected for a live room.

use chrono::{DateTime, Utc};
use uuid::Uuid;

use crate::session::LiveStatus;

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
        live_session_id: Option<Uuid>,
        captured_at: DateTime<Utc>,
        status: LiveStatus,
        viewer_count: Option<u32>,
    ) -> Self {
        Self {
            id: Uuid::now_v7(),
            room_id,
            live_session_id,
            captured_at,
            status,
            viewer_count,
        }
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
}
