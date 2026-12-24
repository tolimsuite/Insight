//! Point-in-time measurements collected for a live room.

use chrono::{DateTime, Utc};
use uuid::Uuid;

use crate::alert::HostLiveAlertKind;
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

/// Viewer-count numbers aggregated over one UTC minute.
#[derive(Debug, Clone, PartialEq)]
pub struct ViewerCountBucket {
    /// Inclusive bucket start.
    pub started_at: DateTime<Utc>,
    /// Exclusive bucket end.
    pub ended_at: DateTime<Utc>,
    /// Highest viewer count reported in the bucket.
    pub max_viewers: u32,
    /// Mean viewer count across snapshots that reported a count.
    pub average_viewers: f64,
    /// Number of live snapshots with a viewer count in the bucket.
    pub sample_count: u32,
}

/// A host-present window derived from host-live transition alerts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostPresenceInterval {
    /// Inclusive start of the window, clipped to the requested range.
    pub started_at: DateTime<Utc>,
    /// Exclusive end of the window, or `None` while the host is still present.
    pub ended_at: Option<DateTime<Utc>>,
}

/// Viewer heat and host-presence evidence for one room time range.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ViewerHeat {
    /// Aggregated viewer counts in ascending time order.
    pub buckets: Vec<ViewerCountBucket>,
    /// Host-present windows overlapping the requested range.
    pub host_intervals: Vec<HostPresenceInterval>,
}

/// Fold chronological host-live transitions into clipped presence windows.
///
/// `events` must be ordered by `occurred_at` and then by alert id, including
/// the last transition before `from` so the state at the range start is known.
pub fn host_presence_intervals(
    events: &[(HostLiveAlertKind, DateTime<Utc>)],
    from: DateTime<Utc>,
    to: DateTime<Utc>,
) -> Vec<HostPresenceInterval> {
    if to <= from {
        return Vec::new();
    }
    let mut intervals = Vec::new();
    let mut active_start: Option<DateTime<Utc>> = None;
    for (kind, occurred_at) in events {
        if *occurred_at >= to {
            break;
        }
        match kind {
            HostLiveAlertKind::HostLiveStarted => {
                if active_start.is_none() {
                    active_start = Some(*occurred_at);
                }
            }
            HostLiveAlertKind::HostLiveEnded => {
                if let Some(started_at) = active_start.take() {
                    let clipped_start = started_at.max(from);
                    let clipped_end = (*occurred_at).min(to);
                    if clipped_end > clipped_start {
                        intervals.push(HostPresenceInterval {
                            started_at: clipped_start,
                            ended_at: Some(clipped_end),
                        });
                    }
                }
            }
        }
    }
    if let Some(started_at) = active_start {
        let clipped_start = started_at.max(from);
        if clipped_start < to {
            intervals.push(HostPresenceInterval {
                started_at: clipped_start,
                ended_at: None,
            });
        }
    }
    intervals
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

    #[test]
    fn clips_host_presence_to_the_requested_range() {
        let from = DateTime::from_timestamp(1_000, 0).unwrap();
        let to = DateTime::from_timestamp(1_600, 0).unwrap();
        let events = [
            (
                HostLiveAlertKind::HostLiveStarted,
                DateTime::from_timestamp(900, 0).unwrap(),
            ),
            (
                HostLiveAlertKind::HostLiveEnded,
                DateTime::from_timestamp(1_100, 0).unwrap(),
            ),
            (
                HostLiveAlertKind::HostLiveStarted,
                DateTime::from_timestamp(1_200, 0).unwrap(),
            ),
            (
                HostLiveAlertKind::HostLiveEnded,
                DateTime::from_timestamp(1_500, 0).unwrap(),
            ),
        ];
        assert_eq!(
            host_presence_intervals(&events, from, to),
            vec![
                HostPresenceInterval {
                    started_at: from,
                    ended_at: Some(DateTime::from_timestamp(1_100, 0).unwrap())
                },
                HostPresenceInterval {
                    started_at: DateTime::from_timestamp(1_200, 0).unwrap(),
                    ended_at: Some(DateTime::from_timestamp(1_500, 0).unwrap())
                },
            ]
        );
    }

    #[test]
    fn leaves_a_host_presence_window_open_until_the_range_end() {
        let from = DateTime::from_timestamp(1_000, 0).unwrap();
        let to = DateTime::from_timestamp(1_600, 0).unwrap();
        let events = [
            (
                HostLiveAlertKind::HostLiveStarted,
                DateTime::from_timestamp(1_100, 0).unwrap(),
            ),
            (
                HostLiveAlertKind::HostLiveEnded,
                DateTime::from_timestamp(1_700, 0).unwrap(),
            ),
        ];
        assert_eq!(
            host_presence_intervals(&events, from, to),
            vec![HostPresenceInterval {
                started_at: DateTime::from_timestamp(1_100, 0).unwrap(),
                ended_at: None,
            }]
        );
    }
}
