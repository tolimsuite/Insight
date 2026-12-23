//! Use cases for managing monitored live rooms.

use std::sync::Arc;

use chrono::{DateTime, Utc};
use insight_domain::error::DomainError;
use insight_domain::ports::{RepositoryError, RoomRepository};
use insight_domain::room::{MonitorRoom, MonitorRoomUpdate, NewMonitorRoom};
use thiserror::Error;
use uuid::Uuid;

/// Default number of rooms returned by a listing.
pub const DEFAULT_PAGE_SIZE: u32 = 20;
/// Largest number of rooms a listing may return.
pub const MAX_PAGE_SIZE: u32 = 100;

/// A validated one-based page request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PageRequest {
    page: u32,
    size: u32,
}

impl PageRequest {
    /// Create a page request within the allowed size bounds.
    pub fn new(page: u32, size: u32) -> Result<Self, DomainError> {
        if page == 0 {
            return Err(DomainError::OutOfRange {
                field: "page",
                min: 1,
                max: u32::MAX,
            });
        }
        if size == 0 || size > MAX_PAGE_SIZE {
            return Err(DomainError::OutOfRange {
                field: "size",
                min: 1,
                max: MAX_PAGE_SIZE,
            });
        }
        Ok(Self { page, size })
    }

    /// One-based page number.
    pub const fn page(self) -> u32 {
        self.page
    }

    /// Requested page size.
    pub const fn size(self) -> u32 {
        self.size
    }

    /// Zero-based offset for the requested page.
    pub fn offset(self) -> u64 {
        u64::from(self.page - 1) * u64::from(self.size)
    }
}

/// One page of monitored rooms.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoomPage {
    /// Rooms on this page.
    pub items: Vec<MonitorRoom>,
    /// Total number of rooms.
    pub total: u64,
    /// One-based page number.
    pub page: u32,
    /// Requested page size.
    pub size: u32,
}

/// Errors returned by room management use cases.
#[derive(Debug, Error)]
pub enum RoomServiceError {
    /// The domain rejected the input.
    #[error(transparent)]
    Invalid(#[from] DomainError),
    /// The requested room does not exist.
    #[error("room not found")]
    NotFound,
    /// A room with the same platform and room identifier exists.
    #[error("a room with the same platform and room identifier already exists")]
    AlreadyExists,
    /// The repository could not complete the operation.
    #[error(transparent)]
    Repository(#[from] RepositoryError),
}

/// Room management use cases.
#[derive(Clone)]
pub struct RoomService {
    repository: Arc<dyn RoomRepository>,
}

impl RoomService {
    /// Create a service backed by the supplied repository.
    pub fn new(repository: Arc<dyn RoomRepository>) -> Self {
        Self { repository }
    }

    /// Create a validated room and persist it.
    pub async fn create_room(
        &self,
        input: NewMonitorRoom,
        now: DateTime<Utc>,
    ) -> Result<MonitorRoom, RoomServiceError> {
        let room = MonitorRoom::create(input, now)?;
        self.repository
            .insert(&room)
            .await
            .map_err(map_repository_error)?;
        Ok(room)
    }

    /// Find a room by identifier.
    pub async fn get_room(&self, id: Uuid) -> Result<MonitorRoom, RoomServiceError> {
        self.repository
            .find_by_id(id)
            .await
            .map_err(map_repository_error)?
            .ok_or(RoomServiceError::NotFound)
    }

    /// List rooms with one-based pagination.
    pub async fn list_rooms(&self, page: PageRequest) -> Result<RoomPage, RoomServiceError> {
        let offset = page.offset();
        let items = self
            .repository
            .list(page.size(), offset)
            .await
            .map_err(map_repository_error)?;
        let total = self
            .repository
            .count()
            .await
            .map_err(map_repository_error)?;
        Ok(RoomPage {
            items,
            total,
            page: page.page(),
            size: page.size(),
        })
    }

    /// Return all enabled rooms for monitoring.
    pub async fn list_enabled_rooms(&self) -> Result<Vec<MonitorRoom>, RoomServiceError> {
        self.repository
            .list_enabled()
            .await
            .map_err(map_repository_error)
    }

    /// Validate and apply updates to an existing room.
    pub async fn update_room(
        &self,
        id: Uuid,
        update: MonitorRoomUpdate,
        now: DateTime<Utc>,
    ) -> Result<MonitorRoom, RoomServiceError> {
        let mut room = self.get_room(id).await?;
        room.update(update, now)?;
        let updated = self
            .repository
            .update(&room)
            .await
            .map_err(map_repository_error)?;
        if !updated {
            return Err(RoomServiceError::NotFound);
        }
        Ok(room)
    }

    /// Delete a room.
    pub async fn delete_room(&self, id: Uuid) -> Result<(), RoomServiceError> {
        let deleted = self
            .repository
            .delete(id)
            .await
            .map_err(map_repository_error)?;
        if deleted {
            Ok(())
        } else {
            Err(RoomServiceError::NotFound)
        }
    }
}

fn map_repository_error(error: RepositoryError) -> RoomServiceError {
    match error {
        RepositoryError::AlreadyExists => RoomServiceError::AlreadyExists,
        other => RoomServiceError::Repository(other),
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use async_trait::async_trait;
    use insight_domain::platform::Platform;

    use super::*;

    #[derive(Default)]
    struct FakeRoomRepository {
        rooms: Mutex<Vec<MonitorRoom>>,
    }

    #[async_trait]
    impl RoomRepository for FakeRoomRepository {
        async fn insert(&self, room: &MonitorRoom) -> Result<(), RepositoryError> {
            let mut rooms = self.rooms.lock().expect("rooms lock is not poisoned");
            if rooms.iter().any(|stored| {
                stored.platform == room.platform && stored.platform_room_id == room.platform_room_id
            }) {
                return Err(RepositoryError::AlreadyExists);
            }
            rooms.push(room.clone());
            Ok(())
        }

        async fn find_by_id(&self, id: Uuid) -> Result<Option<MonitorRoom>, RepositoryError> {
            let rooms = self.rooms.lock().expect("rooms lock is not poisoned");
            Ok(rooms.iter().find(|room| room.id == id).cloned())
        }

        async fn list(&self, limit: u32, offset: u64) -> Result<Vec<MonitorRoom>, RepositoryError> {
            let rooms = self.rooms.lock().expect("rooms lock is not poisoned");
            Ok(rooms
                .iter()
                .skip(offset as usize)
                .take(limit as usize)
                .cloned()
                .collect())
        }

        async fn list_enabled(&self) -> Result<Vec<MonitorRoom>, RepositoryError> {
            let rooms = self.rooms.lock().expect("rooms lock is not poisoned");
            Ok(rooms.iter().filter(|room| room.enabled).cloned().collect())
        }

        async fn count(&self) -> Result<u64, RepositoryError> {
            Ok(self.rooms.lock().expect("rooms lock is not poisoned").len() as u64)
        }

        async fn update(&self, room: &MonitorRoom) -> Result<bool, RepositoryError> {
            let mut rooms = self.rooms.lock().expect("rooms lock is not poisoned");
            let Some(stored) = rooms.iter_mut().find(|stored| stored.id == room.id) else {
                return Ok(false);
            };
            *stored = room.clone();
            Ok(true)
        }

        async fn delete(&self, id: Uuid) -> Result<bool, RepositoryError> {
            let mut rooms = self.rooms.lock().expect("rooms lock is not poisoned");
            let previous_len = rooms.len();
            rooms.retain(|room| room.id != id);
            Ok(rooms.len() != previous_len)
        }
    }

    fn now() -> DateTime<Utc> {
        DateTime::from_timestamp(1_790_000_000, 0).expect("valid timestamp")
    }

    fn input(room_id: &str) -> NewMonitorRoom {
        NewMonitorRoom::new(Platform::Douyin, room_id, 30)
    }

    fn service_with(repository: Arc<FakeRoomRepository>) -> RoomService {
        RoomService::new(repository)
    }

    #[tokio::test]
    async fn creates_and_reads_back_a_room() {
        let repository = Arc::new(FakeRoomRepository::default());
        let service = service_with(repository);

        let room = service
            .create_room(input("123"), now())
            .await
            .expect("room is created");
        let fetched = service.get_room(room.id).await.expect("room is readable");

        assert_eq!(fetched, room);
    }

    #[tokio::test]
    async fn create_rejects_a_duplicate_platform_room() {
        let service = service_with(Arc::new(FakeRoomRepository::default()));
        service.create_room(input("123"), now()).await.unwrap();

        let error = service
            .create_room(input("123"), now())
            .await
            .expect_err("duplicate is rejected");

        assert!(matches!(error, RoomServiceError::AlreadyExists));
    }

    #[tokio::test]
    async fn list_rooms_returns_the_requested_page_and_total() {
        let service = service_with(Arc::new(FakeRoomRepository::default()));
        for room_id in ["1", "2", "3"] {
            service.create_room(input(room_id), now()).await.unwrap();
        }

        let page = service
            .list_rooms(PageRequest::new(2, 2).unwrap())
            .await
            .unwrap();

        assert_eq!(page.items.len(), 1);
        assert_eq!(page.total, 3);
        assert_eq!(page.page, 2);
        assert_eq!(page.size, 2);
    }

    #[tokio::test]
    async fn update_and_delete_report_a_missing_room() {
        let service = service_with(Arc::new(FakeRoomRepository::default()));
        let id = Uuid::now_v7();
        let update = MonitorRoomUpdate {
            display_name: None,
            room_url: None,
            enabled: true,
            poll_interval_secs: 30,
        };

        assert!(matches!(
            service.update_room(id, update, now()).await,
            Err(RoomServiceError::NotFound)
        ));
        assert!(matches!(
            service.delete_room(id).await,
            Err(RoomServiceError::NotFound)
        ));
    }

    #[tokio::test]
    async fn page_request_rejects_out_of_range_values() {
        assert!(matches!(
            PageRequest::new(0, DEFAULT_PAGE_SIZE),
            Err(DomainError::OutOfRange { field: "page", .. })
        ));
        assert!(matches!(
            PageRequest::new(1, MAX_PAGE_SIZE + 1),
            Err(DomainError::OutOfRange { field: "size", .. })
        ));
    }
}
