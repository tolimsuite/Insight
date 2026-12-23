//! Resolve a temporary playback URL for a currently live room.

use std::sync::Arc;

use insight_domain::ports::{LiveStatusProbeError, LiveStreamProvider};
use thiserror::Error;
use uuid::Uuid;

use crate::targets::{RoomService, RoomServiceError};

/// Errors returned while resolving a current live stream URL.
#[derive(Debug, Error)]
pub enum LiveStreamError {
    /// The requested room could not be loaded.
    #[error(transparent)]
    Room(#[from] RoomServiceError),
    /// The room is offline or the platform did not expose a stream URL.
    #[error("live stream is unavailable")]
    Unavailable,
    /// The platform adapter could not resolve a live stream URL.
    #[error(transparent)]
    Provider(#[from] LiveStatusProbeError),
}

/// Resolves the current short-lived media URL for a room.
pub struct LiveStreamService {
    rooms: Arc<RoomService>,
    streams: Arc<dyn LiveStreamProvider>,
}

impl LiveStreamService {
    /// Create a live-stream lookup service.
    pub fn new(rooms: Arc<RoomService>, streams: Arc<dyn LiveStreamProvider>) -> Self {
        Self { rooms, streams }
    }

    /// Return the current stream URL when the room is live.
    pub async fn current_stream_url(&self, room_id: Uuid) -> Result<String, LiveStreamError> {
        let room = self.rooms.get_room(room_id).await?;
        self.streams
            .resolve_stream_url(&room)
            .await?
            .ok_or(LiveStreamError::Unavailable)
    }
}
