//! Port traits implemented by infrastructure adapters.

use async_trait::async_trait;
use uuid::Uuid;

use crate::platform::Platform;
use crate::room::MonitorRoom;
use crate::session::{LiveRoomObservation, LiveSession};
use crate::snapshot::RoomSnapshot;

/// Errors a repository can return.
#[derive(Debug, thiserror::Error)]
pub enum RepositoryError {
    /// A unique business key is already in use.
    #[error("a record with the same unique key already exists")]
    AlreadyExists,
    /// A live session is already open for the room.
    #[error("a live session is already open for this room")]
    LiveSessionAlreadyOpen,
    /// A stored row cannot be converted back into a valid domain value.
    #[error("stored data is invalid: {0}")]
    InvalidData(String),
    /// The repository could not complete the operation.
    #[error("repository operation failed")]
    Unavailable(#[source] Box<dyn std::error::Error + Send + Sync>),
}

/// Persistence port for monitored rooms.
#[async_trait]
pub trait RoomRepository: Send + Sync {
    /// Insert a new room.
    async fn insert(&self, room: &MonitorRoom) -> Result<(), RepositoryError>;

    /// Find a room by its identifier.
    async fn find_by_id(&self, id: Uuid) -> Result<Option<MonitorRoom>, RepositoryError>;

    /// List rooms in a stable order.
    async fn list(&self, limit: u32, offset: u64) -> Result<Vec<MonitorRoom>, RepositoryError>;

    /// List all enabled rooms for monitoring.
    async fn list_enabled(&self) -> Result<Vec<MonitorRoom>, RepositoryError>;

    /// Count all rooms.
    async fn count(&self) -> Result<u64, RepositoryError>;

    /// Persist the mutable fields of a room. Returns whether the room exists.
    async fn update(&self, room: &MonitorRoom) -> Result<bool, RepositoryError>;

    /// Delete a room. Returns whether the room existed.
    async fn delete(&self, id: Uuid) -> Result<bool, RepositoryError>;
}

/// Persistence port for live sessions and room snapshots.
#[async_trait]
pub trait MonitoringRepository: Send + Sync {
    /// Find the currently open session for a room.
    async fn find_open_session(
        &self,
        room_id: Uuid,
    ) -> Result<Option<LiveSession>, RepositoryError>;

    /// Insert a newly started session.
    async fn insert_session(&self, session: &LiveSession) -> Result<(), RepositoryError>;

    /// Persist the latest state of an existing session.
    async fn update_session(&self, session: &LiveSession) -> Result<(), RepositoryError>;

    /// Persist one room observation.
    async fn insert_snapshot(&self, snapshot: &RoomSnapshot) -> Result<(), RepositoryError>;
}

/// Errors returned by a platform live-status probe.
#[derive(Debug, thiserror::Error)]
pub enum LiveStatusProbeError {
    /// This probe does not support the room's platform.
    #[error("live status probe does not support platform `{0}`")]
    UnsupportedPlatform(Platform),
    /// The platform request failed before a usable response was received.
    #[error("live status request failed: {0}")]
    RequestFailed(String),
    /// The platform returned data that does not match the expected shape.
    #[error("unexpected live status response: {0}")]
    InvalidResponse(String),
}

/// Port implemented by platform-specific live-status collectors.
#[async_trait]
pub trait LiveStatusProbe: Send + Sync {
    /// Fetch the current live status and viewer count for a room.
    async fn probe(&self, room: &MonitorRoom) -> Result<LiveRoomObservation, LiveStatusProbeError>;
}
