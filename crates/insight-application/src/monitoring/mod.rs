//! Orchestration for live-room status observations.

use std::sync::Arc;

use chrono::{DateTime, Utc};
use insight_domain::error::DomainError;
use insight_domain::ports::{MonitoringRepository, RepositoryError};
use insight_domain::room::MonitorRoom;
use insight_domain::session::{LiveRoomObservation, LiveSession, LiveStatus};
use insight_domain::snapshot::RoomSnapshot;
use thiserror::Error;
use uuid::Uuid;

/// The state transition produced by one observation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MonitoringOutcome {
    /// A new live session was opened.
    Started { session_id: Uuid },
    /// An existing live session was kept open.
    Continued { session_id: Uuid },
    /// The open live session was closed.
    Ended { session_id: Uuid },
    /// The room was already offline and no session was open.
    StillOffline,
}

/// Errors returned while applying one observation.
#[derive(Debug, Error)]
pub enum MonitoringError {
    /// The observation violates a domain invariant.
    #[error(transparent)]
    Invalid(#[from] DomainError),
    /// The repository could not store the observation.
    #[error(transparent)]
    Repository(#[from] RepositoryError),
}

/// Records observations and maintains the open live session for a room.
#[derive(Clone)]
pub struct MonitoringService {
    repository: Arc<dyn MonitoringRepository>,
}

impl MonitoringService {
    /// Create a service backed by the supplied repository.
    pub fn new(repository: Arc<dyn MonitoringRepository>) -> Self {
        Self { repository }
    }

    /// Apply one observation to a room and persist its snapshot.
    pub async fn observe_room(
        &self,
        room: &MonitorRoom,
        observation: LiveRoomObservation,
        observed_at: DateTime<Utc>,
    ) -> Result<MonitoringOutcome, MonitoringError> {
        let open_session = self.repository.find_open_session(room.id).await?;
        let (outcome, session) = match observation.status {
            LiveStatus::Live => match open_session {
                Some(mut session) => {
                    session.touch(observed_at)?;
                    self.repository.update_session(&session).await?;
                    (
                        MonitoringOutcome::Continued {
                            session_id: session.id,
                        },
                        Some(session),
                    )
                }
                None => {
                    let session = LiveSession::start(room.id, observed_at);
                    self.repository.insert_session(&session).await?;
                    (
                        MonitoringOutcome::Started {
                            session_id: session.id,
                        },
                        Some(session),
                    )
                }
            },
            LiveStatus::Offline => match open_session {
                Some(mut session) => {
                    session.end(observed_at)?;
                    self.repository.update_session(&session).await?;
                    (
                        MonitoringOutcome::Ended {
                            session_id: session.id,
                        },
                        Some(session),
                    )
                }
                None => (MonitoringOutcome::StillOffline, None),
            },
        };

        let snapshot = RoomSnapshot::new(
            room.id,
            session.as_ref(),
            observed_at,
            observation.status,
            observation.viewer_count,
        )?;
        self.repository.insert_snapshot(&snapshot).await?;

        Ok(outcome)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use async_trait::async_trait;
    use insight_domain::platform::Platform;
    use insight_domain::room::NewMonitorRoom;

    use super::*;

    #[derive(Default)]
    struct FakeMonitoringRepository {
        state: Mutex<FakeState>,
    }

    #[derive(Default)]
    struct FakeState {
        sessions: Vec<LiveSession>,
        snapshots: Vec<RoomSnapshot>,
    }

    #[async_trait]
    impl MonitoringRepository for FakeMonitoringRepository {
        async fn find_open_session(
            &self,
            room_id: Uuid,
        ) -> Result<Option<LiveSession>, RepositoryError> {
            let state = self.state.lock().expect("state lock is not poisoned");
            Ok(state
                .sessions
                .iter()
                .find(|session| session.room_id == room_id && session.is_open())
                .cloned())
        }

        async fn insert_session(&self, session: &LiveSession) -> Result<(), RepositoryError> {
            let mut state = self.state.lock().expect("state lock is not poisoned");
            if state
                .sessions
                .iter()
                .any(|stored| stored.room_id == session.room_id && stored.is_open())
            {
                return Err(RepositoryError::LiveSessionAlreadyOpen);
            }
            state.sessions.push(session.clone());
            Ok(())
        }

        async fn update_session(&self, session: &LiveSession) -> Result<(), RepositoryError> {
            let mut state = self.state.lock().expect("state lock is not poisoned");
            let Some(stored) = state
                .sessions
                .iter_mut()
                .find(|stored| stored.id == session.id)
            else {
                return Err(RepositoryError::InvalidData(
                    "session disappeared".to_string(),
                ));
            };
            *stored = session.clone();
            Ok(())
        }

        async fn insert_snapshot(&self, snapshot: &RoomSnapshot) -> Result<(), RepositoryError> {
            self.state
                .lock()
                .expect("state lock is not poisoned")
                .snapshots
                .push(snapshot.clone());
            Ok(())
        }
    }

    fn ts(seconds: i64) -> DateTime<Utc> {
        DateTime::from_timestamp(seconds, 0).expect("valid timestamp")
    }

    fn room() -> MonitorRoom {
        MonitorRoom::create(NewMonitorRoom::new(Platform::Douyin, "123", 30), ts(1_000))
            .expect("room is valid")
    }

    fn observation(status: LiveStatus, viewer_count: Option<u32>) -> LiveRoomObservation {
        LiveRoomObservation {
            status,
            viewer_count,
        }
    }

    #[tokio::test]
    async fn starts_a_session_on_the_first_live_observation() {
        let repository = Arc::new(FakeMonitoringRepository::default());
        let service = MonitoringService::new(repository.clone());
        let room = room();

        let outcome = service
            .observe_room(&room, observation(LiveStatus::Live, Some(12)), ts(1_010))
            .await
            .unwrap();

        let MonitoringOutcome::Started { session_id } = outcome else {
            panic!("expected Started");
        };
        let state = repository.state.lock().unwrap();
        assert_eq!(state.sessions.len(), 1);
        assert_eq!(state.sessions[0].id, session_id);
        assert_eq!(state.sessions[0].started_at, ts(1_010));
        assert_eq!(state.snapshots.len(), 1);
        assert_eq!(state.snapshots[0].live_session_id, Some(session_id));
        assert_eq!(state.snapshots[0].viewer_count, Some(12));
    }

    #[tokio::test]
    async fn continues_the_open_session_while_still_live() {
        let repository = Arc::new(FakeMonitoringRepository::default());
        let service = MonitoringService::new(repository.clone());
        let room = room();
        service
            .observe_room(&room, observation(LiveStatus::Live, None), ts(1_010))
            .await
            .unwrap();

        let outcome = service
            .observe_room(&room, observation(LiveStatus::Live, Some(20)), ts(1_040))
            .await
            .unwrap();

        assert!(matches!(outcome, MonitoringOutcome::Continued { .. }));
        let state = repository.state.lock().unwrap();
        assert_eq!(state.sessions.len(), 1);
        assert_eq!(state.sessions[0].last_seen_live_at, ts(1_040));
        assert_eq!(state.snapshots.len(), 2);
        assert_eq!(state.snapshots[1].viewer_count, Some(20));
    }

    #[tokio::test]
    async fn ends_the_session_when_the_room_goes_offline() {
        let repository = Arc::new(FakeMonitoringRepository::default());
        let service = MonitoringService::new(repository.clone());
        let room = room();
        service
            .observe_room(&room, observation(LiveStatus::Live, None), ts(1_010))
            .await
            .unwrap();

        let outcome = service
            .observe_room(&room, observation(LiveStatus::Offline, None), ts(1_060))
            .await
            .unwrap();

        assert!(matches!(outcome, MonitoringOutcome::Ended { .. }));
        let state = repository.state.lock().unwrap();
        assert_eq!(state.sessions.len(), 1);
        assert_eq!(state.sessions[0].ended_at, Some(ts(1_060)));
        assert_eq!(state.snapshots.len(), 2);
    }

    #[tokio::test]
    async fn stays_offline_without_opening_a_session() {
        let repository = Arc::new(FakeMonitoringRepository::default());
        let service = MonitoringService::new(repository.clone());

        let outcome = service
            .observe_room(&room(), observation(LiveStatus::Offline, None), ts(1_010))
            .await
            .unwrap();

        assert_eq!(outcome, MonitoringOutcome::StillOffline);
        let state = repository.state.lock().unwrap();
        assert!(state.sessions.is_empty());
        assert_eq!(state.snapshots.len(), 1);
        assert_eq!(state.snapshots[0].live_session_id, None);
    }

    #[tokio::test]
    async fn starts_a_new_session_after_the_previous_one_ended() {
        let repository = Arc::new(FakeMonitoringRepository::default());
        let service = MonitoringService::new(repository.clone());
        let room = room();
        service
            .observe_room(&room, observation(LiveStatus::Live, None), ts(1_010))
            .await
            .unwrap();
        service
            .observe_room(&room, observation(LiveStatus::Offline, None), ts(1_020))
            .await
            .unwrap();

        let outcome = service
            .observe_room(&room, observation(LiveStatus::Live, None), ts(1_030))
            .await
            .unwrap();

        assert!(matches!(outcome, MonitoringOutcome::Started { .. }));
        let state = repository.state.lock().unwrap();
        assert_eq!(state.sessions.len(), 2);
        assert!(state.sessions[0].ended_at.is_some());
        assert!(state.sessions[1].is_open());
    }
}
