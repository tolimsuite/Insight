//! Live sessions and their lifecycle states.

use chrono::{DateTime, Utc};
use uuid::Uuid;

use crate::error::DomainError;

/// Whether a room is currently live.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LiveStatus {
    /// The room is live.
    Live,
    /// The room is not live.
    Offline,
}

impl LiveStatus {
    /// Whether this status represents a live room.
    pub const fn is_live(self) -> bool {
        matches!(self, Self::Live)
    }

    /// Stable identifier stored in the database and API DTOs.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Live => "live",
            Self::Offline => "offline",
        }
    }
}

/// A live-room status observation returned by a platform probe.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LiveRoomObservation {
    /// Whether the room is live.
    pub status: LiveStatus,
    /// Viewer count reported by the platform, when available.
    pub viewer_count: Option<u32>,
}

/// A continuous period during which a room was live.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LiveSession {
    /// Session identifier.
    pub id: Uuid,
    /// Room this session belongs to.
    pub room_id: Uuid,
    /// When the session was first observed as live.
    pub started_at: DateTime<Utc>,
    /// Latest time the session was observed as live.
    pub last_seen_live_at: DateTime<Utc>,
    /// When the session ended, or `None` while it is open.
    pub ended_at: Option<DateTime<Utc>>,
}

impl LiveSession {
    /// Start a new open session at `started_at`.
    pub fn start(room_id: Uuid, started_at: DateTime<Utc>) -> Self {
        Self {
            id: Uuid::now_v7(),
            room_id,
            started_at,
            last_seen_live_at: started_at,
            ended_at: None,
        }
    }

    /// Whether the session is still open.
    pub const fn is_open(&self) -> bool {
        self.ended_at.is_none()
    }

    /// Record another live observation for this session.
    pub fn touch(&mut self, observed_at: DateTime<Utc>) -> Result<(), DomainError> {
        if !self.is_open() {
            return Err(DomainError::SessionAlreadyEnded);
        }
        if observed_at < self.started_at {
            return Err(DomainError::InvalidObservationTime);
        }
        if observed_at > self.last_seen_live_at {
            self.last_seen_live_at = observed_at;
        }
        Ok(())
    }

    /// End the session at `ended_at`.
    pub fn end(&mut self, ended_at: DateTime<Utc>) -> Result<(), DomainError> {
        if !self.is_open() {
            return Err(DomainError::SessionAlreadyEnded);
        }
        if ended_at < self.last_seen_live_at {
            return Err(DomainError::InvalidSessionEnd);
        }
        self.ended_at = Some(ended_at);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ts(seconds: i64) -> DateTime<Utc> {
        DateTime::from_timestamp(seconds, 0).expect("valid timestamp")
    }

    #[test]
    fn starts_open_and_touches_forward() {
        let room_id = Uuid::now_v7();
        let mut session = LiveSession::start(room_id, ts(1_000));
        assert!(session.is_open());
        assert_eq!(session.last_seen_live_at, ts(1_000));

        session.touch(ts(1_010)).expect("touch succeeds");
        assert_eq!(session.last_seen_live_at, ts(1_010));
        session
            .touch(ts(1_005))
            .expect("an older observation is harmless");
        assert_eq!(session.last_seen_live_at, ts(1_010));
    }

    #[test]
    fn ends_once_and_rejects_later_changes() {
        let mut session = LiveSession::start(Uuid::now_v7(), ts(1_000));
        session.end(ts(1_100)).expect("first end succeeds");
        assert!(!session.is_open());
        assert_eq!(session.ended_at, Some(ts(1_100)));

        assert_eq!(
            session.end(ts(1_200)),
            Err(DomainError::SessionAlreadyEnded)
        );
        assert_eq!(
            session.touch(ts(1_050)),
            Err(DomainError::SessionAlreadyEnded)
        );
    }

    #[test]
    fn rejects_end_before_start() {
        let mut session = LiveSession::start(Uuid::now_v7(), ts(1_000));
        assert_eq!(session.end(ts(900)), Err(DomainError::InvalidSessionEnd));
    }

    #[test]
    fn rejects_end_before_the_last_live_observation() {
        let mut session = LiveSession::start(Uuid::now_v7(), ts(1_000));
        session.touch(ts(1_010)).expect("touch succeeds");

        assert_eq!(session.end(ts(1_005)), Err(DomainError::InvalidSessionEnd));
        assert!(session.is_open());
        assert_eq!(session.last_seen_live_at, ts(1_010));

        session
            .end(ts(1_010))
            .expect("end at last live observation succeeds");
        assert_eq!(session.ended_at, Some(ts(1_010)));
    }
}
