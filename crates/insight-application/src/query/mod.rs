//! Read-side queries for dashboards and APIs.

use std::sync::Arc;

use chrono::{DateTime, Utc};
use insight_domain::error::DomainError;
use insight_domain::ports::{MonitoringReadRepository, MonitoringRepository, RepositoryError};
use insight_domain::session::{LiveSession, LiveStatus};
use insight_domain::snapshot::RoomSnapshot;
use thiserror::Error;
use uuid::Uuid;

use crate::targets::{PageRequest, RoomService, RoomServiceError};

/// Errors returned by monitoring read use cases.
#[derive(Debug, Error)]
pub enum MonitoringQueryError {
    /// Pagination or another input failed domain validation.
    #[error(transparent)]
    Invalid(#[from] DomainError),
    /// The requested room does not exist.
    #[error("room not found")]
    RoomNotFound,
    /// The read repository failed.
    #[error(transparent)]
    Repository(#[from] RepositoryError),
}

/// One page of monitoring read models.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MonitoringPage<T> {
    /// Items on this page.
    pub items: Vec<T>,
    /// Total number of matching items.
    pub total: u64,
    /// One-based page number.
    pub page: u32,
    /// Requested page size.
    pub size: u32,
}

/// Latest known monitoring state for a room.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CurrentMonitoringStatus {
    /// Room identifier.
    pub room_id: Uuid,
    /// Latest observed live status, or `None` before the first observation.
    pub status: Option<LiveStatus>,
    /// Latest observed viewer count.
    pub viewer_count: Option<u32>,
    /// Time of the latest observation.
    pub captured_at: Option<DateTime<Utc>>,
    /// Open live session, when the room is currently live.
    pub live_session_id: Option<Uuid>,
    /// Start time of the open live session, when known.
    pub live_started_at: Option<DateTime<Utc>>,
}

/// Use cases for current status, snapshot history, and live session lists.
#[derive(Clone)]
pub struct MonitoringQueryService {
    rooms: Arc<RoomService>,
    snapshots: Arc<dyn MonitoringReadRepository>,
    sessions: Arc<dyn MonitoringRepository>,
}

impl MonitoringQueryService {
    /// Create a query service from room and monitoring repositories.
    pub fn new(
        rooms: Arc<RoomService>,
        snapshots: Arc<dyn MonitoringReadRepository>,
        sessions: Arc<dyn MonitoringRepository>,
    ) -> Self {
        Self {
            rooms,
            snapshots,
            sessions,
        }
    }

    /// Return the current state, viewer count, and active session for a room.
    pub async fn current_status(
        &self,
        room_id: Uuid,
    ) -> Result<CurrentMonitoringStatus, MonitoringQueryError> {
        self.ensure_room(room_id).await?;
        let snapshot = self.snapshots.latest_snapshot(room_id).await?;
        let open_session = self.sessions.find_open_session(room_id).await?;
        let is_live = snapshot.as_ref().is_some_and(RoomSnapshot::is_live);
        Ok(CurrentMonitoringStatus {
            room_id,
            status: snapshot.as_ref().map(|snapshot| snapshot.status),
            viewer_count: snapshot.as_ref().and_then(|snapshot| snapshot.viewer_count),
            captured_at: snapshot.as_ref().map(|snapshot| snapshot.captured_at),
            live_session_id: if is_live {
                snapshot
                    .as_ref()
                    .and_then(|snapshot| snapshot.live_session_id)
            } else {
                None
            },
            live_started_at: open_session.map(|session| session.started_at),
        })
    }

    /// Return one page of snapshots for a room, newest first.
    pub async fn list_snapshots(
        &self,
        room_id: Uuid,
        page: PageRequest,
    ) -> Result<MonitoringPage<RoomSnapshot>, MonitoringQueryError> {
        self.ensure_room(room_id).await?;
        let items = self
            .snapshots
            .list_snapshots(room_id, page.size(), page.offset())
            .await?;
        let total = self.snapshots.count_snapshots(room_id).await?;
        Ok(MonitoringPage {
            items,
            total,
            page: page.page(),
            size: page.size(),
        })
    }

    /// Return one page of live sessions for a room, newest first.
    pub async fn list_sessions(
        &self,
        room_id: Uuid,
        page: PageRequest,
    ) -> Result<MonitoringPage<LiveSession>, MonitoringQueryError> {
        self.ensure_room(room_id).await?;
        let items = self
            .snapshots
            .list_sessions(room_id, page.size(), page.offset())
            .await?;
        let total = self.snapshots.count_sessions(room_id).await?;
        Ok(MonitoringPage {
            items,
            total,
            page: page.page(),
            size: page.size(),
        })
    }

    async fn ensure_room(&self, room_id: Uuid) -> Result<(), MonitoringQueryError> {
        match self.rooms.get_room(room_id).await {
            Ok(_) => Ok(()),
            Err(RoomServiceError::NotFound) => Err(MonitoringQueryError::RoomNotFound),
            Err(RoomServiceError::Invalid(error)) => Err(MonitoringQueryError::Invalid(error)),
            Err(RoomServiceError::Repository(error)) => {
                Err(MonitoringQueryError::Repository(error))
            }
            Err(RoomServiceError::AlreadyExists) => Err(MonitoringQueryError::Repository(
                RepositoryError::InvalidData("unexpected room conflict".to_string()),
            )),
        }
    }
}
