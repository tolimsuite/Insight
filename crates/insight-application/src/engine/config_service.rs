//! Use cases for persisted engine configuration profiles and scope resolution.

use std::sync::Arc;

use chrono::{DateTime, Utc};
use insight_domain::engine::{
    EngineConfig, EngineConfigError, EngineConfigRecord, EngineConfigRepository, EngineQuery,
    EngineScope, EngineSelectionConfig,
};
use insight_domain::ports::RepositoryError;
use thiserror::Error;
use uuid::Uuid;

/// Errors returned by engine configuration use cases.
#[derive(Debug, Error)]
pub enum EngineConfigServiceError {
    /// Persistence failed.
    #[error(transparent)]
    Repository(#[from] RepositoryError),
    /// The submitted configuration or metadata is invalid.
    #[error("invalid engine configuration: {0}")]
    Invalid(#[from] EngineConfigError),
    /// A requested profile does not exist.
    #[error("engine configuration profile was not found")]
    NotFound,
    /// The profile name is empty.
    #[error("engine configuration profile name must not be empty")]
    EmptyName,
}

/// Service for managing engine configuration profiles.
#[derive(Clone)]
pub struct EngineConfigService {
    repository: Arc<dyn EngineConfigRepository>,
}

impl EngineConfigService {
    /// Create a service backed by the supplied repository.
    pub fn new(repository: Arc<dyn EngineConfigRepository>) -> Self {
        Self { repository }
    }

    /// List profiles newest first.
    pub async fn list(
        &self,
        limit: u32,
        offset: u64,
    ) -> Result<Vec<EngineConfigRecord>, EngineConfigServiceError> {
        let mut records = self.repository.list(limit, offset).await?;
        for record in &mut records {
            record.config.validate()?;
        }
        Ok(records)
    }

    /// Find one profile.
    pub async fn get(
        &self,
        id: Uuid,
    ) -> Result<Option<EngineConfigRecord>, EngineConfigServiceError> {
        let record = self.repository.find(id).await?;
        if let Some(record) = &record {
            record.config.validate()?;
        }
        Ok(record)
    }

    /// Create a new profile.
    pub async fn create(
        &self,
        name: impl Into<String>,
        scope: EngineScope,
        config: EngineConfig,
        now: DateTime<Utc>,
    ) -> Result<EngineConfigRecord, EngineConfigServiceError> {
        let name = name.into();
        if name.trim().is_empty() {
            return Err(EngineConfigServiceError::EmptyName);
        }
        config.validate()?;
        let record = EngineConfigRecord::new(name.trim().to_string(), scope, config, now);
        self.repository.insert(&record).await?;
        Ok(record)
    }

    /// Update an existing profile.
    pub async fn update(
        &self,
        id: Uuid,
        name: impl Into<String>,
        scope: EngineScope,
        config: EngineConfig,
        now: DateTime<Utc>,
    ) -> Result<EngineConfigRecord, EngineConfigServiceError> {
        let name = name.into();
        if name.trim().is_empty() {
            return Err(EngineConfigServiceError::EmptyName);
        }
        config.validate()?;
        let existing = self
            .repository
            .find(id)
            .await?
            .ok_or(EngineConfigServiceError::NotFound)?;
        let record = EngineConfigRecord {
            id,
            name: name.trim().to_string(),
            scope,
            config,
            created_at: existing.created_at,
            updated_at: now.max(existing.created_at),
        };
        if !self.repository.update(&record).await? {
            return Err(EngineConfigServiceError::NotFound);
        }
        Ok(record)
    }

    /// Delete a profile.
    pub async fn delete(&self, id: Uuid) -> Result<bool, EngineConfigServiceError> {
        Ok(self.repository.delete(id).await?)
    }

    /// Resolve the effective engine configuration for a query by checking the
    /// persisted scoped profiles in precedence order.
    pub async fn resolve(
        &self,
        query: &EngineQuery,
    ) -> Result<EngineConfig, EngineConfigServiceError> {
        let records = self.load_all().await?;
        let mut selection = EngineSelectionConfig::default();
        // Records are ordered newest first; the newest profile per scope wins.
        for record in records {
            record.config.validate()?;
            match &record.scope {
                EngineScope::Global => {
                    if selection.global.is_none() {
                        selection.global = Some(record.config);
                    }
                }
                EngineScope::DirectDownload => {
                    if selection.direct_download.is_none() {
                        selection.direct_download = Some(record.config);
                    }
                }
                EngineScope::Platform(platform) => {
                    selection
                        .platforms
                        .entry(platform.clone())
                        .or_insert(record.config);
                }
                EngineScope::Room(room_id) => {
                    selection.rooms.entry(*room_id).or_insert(record.config);
                }
                EngineScope::Template(template) => {
                    selection
                        .templates
                        .entry(template.clone())
                        .or_insert(record.config);
                }
            }
        }
        Ok(selection.resolve(query))
    }

    async fn load_all(&self) -> Result<Vec<EngineConfigRecord>, EngineConfigServiceError> {
        const PAGE: u32 = 500;
        let mut records = Vec::new();
        let mut offset = 0u64;
        loop {
            let page = self.repository.list(PAGE, offset).await?;
            let count = page.len();
            records.extend(page);
            if count < PAGE as usize {
                break;
            }
            offset = offset.saturating_add(count as u64);
        }
        Ok(records)
    }
}

/// Helper for pure scope resolution without persistence.
pub fn resolve_engine_selection(
    selection: &EngineSelectionConfig,
    query: &EngineQuery,
) -> Result<EngineConfig, EngineConfigServiceError> {
    selection.validate()?;
    Ok(selection.resolve(query))
}

#[cfg(test)]
mod tests {
    use super::*;
    use async_trait::async_trait;
    use std::sync::Mutex;

    #[derive(Default)]
    struct FakeRepository {
        records: Mutex<Vec<EngineConfigRecord>>,
    }

    #[async_trait]
    impl EngineConfigRepository for FakeRepository {
        async fn insert(&self, record: &EngineConfigRecord) -> Result<(), RepositoryError> {
            let mut records = self.records.lock().unwrap();
            if records.iter().any(|item| item.scope == record.scope) {
                return Err(RepositoryError::AlreadyExists);
            }
            records.push(record.clone());
            Ok(())
        }

        async fn update(&self, record: &EngineConfigRecord) -> Result<bool, RepositoryError> {
            let mut records = self.records.lock().unwrap();
            let Some(existing) = records.iter_mut().find(|item| item.id == record.id) else {
                return Ok(false);
            };
            *existing = record.clone();
            Ok(true)
        }

        async fn delete(&self, id: Uuid) -> Result<bool, RepositoryError> {
            let mut records = self.records.lock().unwrap();
            let before = records.len();
            records.retain(|item| item.id != id);
            Ok(records.len() != before)
        }

        async fn find(&self, id: Uuid) -> Result<Option<EngineConfigRecord>, RepositoryError> {
            Ok(self
                .records
                .lock()
                .unwrap()
                .iter()
                .find(|item| item.id == id)
                .cloned())
        }

        async fn find_by_scope(
            &self,
            scope: &EngineScope,
        ) -> Result<Option<EngineConfigRecord>, RepositoryError> {
            Ok(self
                .records
                .lock()
                .unwrap()
                .iter()
                .find(|item| &item.scope == scope)
                .cloned())
        }

        async fn list(
            &self,
            limit: u32,
            offset: u64,
        ) -> Result<Vec<EngineConfigRecord>, RepositoryError> {
            Ok(self
                .records
                .lock()
                .unwrap()
                .iter()
                .rev()
                .skip(offset as usize)
                .take(limit as usize)
                .cloned()
                .collect())
        }
    }

    fn now() -> DateTime<Utc> {
        DateTime::parse_from_rfc3339("2026-12-31T12:00:00Z")
            .unwrap()
            .with_timezone(&Utc)
    }

    #[tokio::test]
    async fn create_update_resolve_and_delete_profiles() {
        let repository = Arc::new(FakeRepository::default());
        let service = EngineConfigService::new(repository.clone());

        let room_id = Uuid::now_v7();
        let room_config = EngineConfig {
            kind: insight_domain::engine::EngineKind::Ffmpeg,
            ..EngineConfig::default()
        };
        let room = service
            .create("room", EngineScope::Room(room_id), room_config, now())
            .await
            .unwrap();

        let platform_config = EngineConfig {
            protocol: insight_domain::engine::Protocol::Hls,
            ..EngineConfig::default()
        };
        service
            .create(
                "platform",
                EngineScope::Platform("douyin".into()),
                platform_config,
                now(),
            )
            .await
            .unwrap();

        assert!(matches!(
            service
                .create(
                    "dup",
                    EngineScope::Platform("douyin".into()),
                    EngineConfig::default(),
                    now()
                )
                .await,
            Err(EngineConfigServiceError::Repository(
                RepositoryError::AlreadyExists
            ))
        ));
        assert!(matches!(
            service
                .create(" ", EngineScope::Global, EngineConfig::default(), now())
                .await,
            Err(EngineConfigServiceError::EmptyName)
        ));

        let resolved = service
            .resolve(&EngineQuery {
                platform: Some("douyin".into()),
                room_id: Some(room_id),
                ..EngineQuery::default()
            })
            .await
            .unwrap();
        assert_eq!(resolved.kind, insight_domain::engine::EngineKind::Ffmpeg);

        let resolved = service
            .resolve(&EngineQuery {
                platform: Some("douyin".into()),
                ..EngineQuery::default()
            })
            .await
            .unwrap();
        assert_eq!(resolved.protocol, insight_domain::engine::Protocol::Hls);

        let updated = service
            .update(
                room.id,
                "room-renamed",
                EngineScope::Room(room_id),
                EngineConfig::default(),
                now(),
            )
            .await
            .unwrap();
        assert_eq!(updated.name, "room-renamed");
        assert!(service.delete(room.id).await.unwrap());
        assert!(service.get(room.id).await.unwrap().is_none());
        assert!(matches!(service.delete(room.id).await, Ok(false)));
    }
}
