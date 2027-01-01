//! Stored danmaku statistics query service.

use std::sync::Arc;

use insight_domain::danmaku::{
    DanmakuMessage, DanmakuStatistics, DanmakuStatisticsOptions, compute_danmaku_statistics,
};
use insight_domain::ports::{DanmakuReadRepository, RepositoryError};
use thiserror::Error;
use uuid::Uuid;

use super::paging::load_all_messages;

/// Errors returned by danmaku statistics queries.
#[derive(Debug, Error)]
pub enum DanmakuStatisticsError {
    /// The message repository failed.
    #[error(transparent)]
    Repository(#[from] RepositoryError),
}

/// Query service that loads stored messages and computes statistics.
#[derive(Clone)]
pub struct DanmakuStatisticsService {
    repository: Arc<dyn DanmakuReadRepository>,
}

impl DanmakuStatisticsService {
    /// Create a statistics service over the supplied read repository.
    pub fn new(repository: Arc<dyn DanmakuReadRepository>) -> Self {
        Self { repository }
    }

    /// Load all messages for a room, optionally restricted to one live session.
    pub async fn load_messages(
        &self,
        room_id: Uuid,
        live_session_id: Option<Uuid>,
    ) -> Result<Vec<DanmakuMessage>, DanmakuStatisticsError> {
        Ok(load_all_messages(self.repository.as_ref(), room_id, live_session_id).await?)
    }

    /// Compute statistics for a room, optionally restricted to one live session.
    pub async fn statistics(
        &self,
        room_id: Uuid,
        live_session_id: Option<Uuid>,
        options: &DanmakuStatisticsOptions,
    ) -> Result<DanmakuStatistics, DanmakuStatisticsError> {
        let messages = self.load_messages(room_id, live_session_id).await?;
        Ok(compute_danmaku_statistics(&messages, options))
    }

    /// Compute statistics for one live session with default options.
    pub async fn session_statistics(
        &self,
        room_id: Uuid,
        live_session_id: Uuid,
    ) -> Result<DanmakuStatistics, DanmakuStatisticsError> {
        self.statistics(
            room_id,
            Some(live_session_id),
            &DanmakuStatisticsOptions::default(),
        )
        .await
    }

    /// Compute statistics across all stored messages for one room with default options.
    pub async fn room_statistics(
        &self,
        room_id: Uuid,
    ) -> Result<DanmakuStatistics, DanmakuStatisticsError> {
        self.statistics(room_id, None, &DanmakuStatisticsOptions::default())
            .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use async_trait::async_trait;
    use chrono::{DateTime, TimeDelta, Utc};
    use insight_domain::danmaku::DanmakuKind;
    use std::sync::Mutex;

    struct MemoryMessages {
        messages: Mutex<Vec<DanmakuMessage>>,
    }

    impl MemoryMessages {
        fn new(messages: Vec<DanmakuMessage>) -> Self {
            Self {
                messages: Mutex::new(messages),
            }
        }
    }

    #[async_trait]
    impl DanmakuReadRepository for MemoryMessages {
        async fn list_messages(
            &self,
            room_id: Uuid,
            live_session_id: Option<Uuid>,
            limit: u32,
            offset: u64,
        ) -> Result<Vec<DanmakuMessage>, RepositoryError> {
            let messages = self.messages.lock().unwrap();
            Ok(messages
                .iter()
                .filter(|message| message.room_id == room_id)
                .filter(|message| {
                    live_session_id.is_none() || message.live_session_id == live_session_id
                })
                .rev()
                .skip(usize::try_from(offset).unwrap_or(usize::MAX))
                .take(limit as usize)
                .cloned()
                .collect())
        }

        async fn count_messages(
            &self,
            room_id: Uuid,
            live_session_id: Option<Uuid>,
        ) -> Result<u64, RepositoryError> {
            let messages = self.messages.lock().unwrap();
            Ok(messages
                .iter()
                .filter(|message| message.room_id == room_id)
                .filter(|message| {
                    live_session_id.is_none() || message.live_session_id == live_session_id
                })
                .count() as u64)
        }
    }

    #[tokio::test]
    async fn statistics_service_paginates_and_filters_by_session() {
        let room_id = Uuid::now_v7();
        let session_a = Uuid::now_v7();
        let session_b = Uuid::now_v7();
        let base = DateTime::<Utc>::from_timestamp(1_790_000_000, 0).unwrap();
        let mut messages = Vec::new();
        for index in 0..600u64 {
            let kind = if index == 0 {
                DanmakuKind::Gift
            } else {
                DanmakuKind::Chat
            };
            let mut message = DanmakuMessage::new_event(
                room_id,
                Some(if index == 0 { session_a } else { session_b }),
                None,
                Some(format!("user{}", index % 10)),
                format!("hello {index}"),
                base + TimeDelta::milliseconds(index as i64),
                kind,
            )
            .unwrap();
            if index == 0 {
                message = message
                    .with_gift(Some("Rose".to_string()), Some(3), Some(1_000))
                    .unwrap();
            }
            messages.push(message);
        }
        let repository = Arc::new(MemoryMessages::new(messages));
        let service = DanmakuStatisticsService::new(repository);
        let stats = service.room_statistics(room_id).await.unwrap();
        assert_eq!(stats.total_count, 600);
        assert_eq!(stats.gift_count, 1);
        assert_eq!(stats.total_gift_value_milli_yuan, 3_000);
        let session_stats = service
            .session_statistics(room_id, session_a)
            .await
            .unwrap();
        assert_eq!(session_stats.total_count, 1);
        assert_eq!(session_stats.gift_count, 1);
    }
}
