//! Administrator-managed object-storage settings and resolved recording storage targets.

use std::path::PathBuf;
use std::sync::Arc;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use insight_domain::ports::{RecordingStorage, RecordingStorageError, RepositoryError};
use insight_shared::config::{StorageProvider, StorageSettings};
use thiserror::Error;
use uuid::Uuid;

/// One immutable object-storage configuration version bound to recording segments.
#[derive(Debug, Clone)]
pub struct StorageProfile {
    /// Stable profile identifier stored with every segment uploaded with this configuration.
    pub id: Uuid,
    /// Decrypted storage settings used to build an OpenDAL operator.
    pub settings: StorageSettings,
    /// When the profile was saved through the settings API.
    pub created_at: DateTime<Utc>,
}

/// Persistence boundary for immutable object-storage profiles.
#[async_trait]
pub trait StorageSettingsRepository: Send + Sync {
    /// Return the profile currently selected for new uploads.
    async fn active_profile(&self) -> Result<Option<StorageProfile>, RepositoryError>;

    /// Return one immutable profile by identifier.
    async fn find_profile(&self, id: Uuid) -> Result<Option<StorageProfile>, RepositoryError>;

    /// Create a profile, select it for new uploads, and bind legacy unbound segments to `legacy_settings`.
    async fn save_active(
        &self,
        settings: &StorageSettings,
        legacy_settings: &StorageSettings,
    ) -> Result<StorageProfile, RepositoryError>;
}

/// Build one recording storage adapter from a validated settings value.
pub trait RecordingStorageFactory: Send + Sync {
    /// Build the storage adapter without performing network I/O.
    fn create(
        &self,
        settings: &StorageSettings,
    ) -> Result<Arc<dyn RecordingStorage>, RecordingStorageError>;
}

/// A storage adapter plus the immutable profile and bucket identity of the target.
#[derive(Clone)]
pub struct ResolvedStorage {
    /// Profile used for the operation; `None` selects the environment fallback.
    pub profile_id: Option<Uuid>,
    /// Bucket recorded on new segment metadata.
    pub bucket: String,
    /// Adapter that can read and write the selected storage target.
    pub storage: Arc<dyn RecordingStorage>,
}

#[derive(Clone)]
enum StorageRegistrySource {
    Dynamic {
        repository: Arc<dyn StorageSettingsRepository>,
        factory: Arc<dyn RecordingStorageFactory>,
        defaults: StorageSettings,
    },
    Fixed(ResolvedStorage),
}

/// Resolves the current or a segment-bound object-storage target at operation time.
///
/// The dynamic form reads PostgreSQL on each resolution, so updates made through one process
/// become visible to every API and worker process without a restart.
#[derive(Clone)]
pub struct StorageRegistry {
    source: Arc<StorageRegistrySource>,
}

impl StorageRegistry {
    /// Create a registry backed by the persisted settings repository and environment defaults.
    pub fn new(
        repository: Arc<dyn StorageSettingsRepository>,
        factory: Arc<dyn RecordingStorageFactory>,
        defaults: StorageSettings,
    ) -> Self {
        Self {
            source: Arc::new(StorageRegistrySource::Dynamic {
                repository,
                factory,
                defaults,
            }),
        }
    }

    /// Create a fixed registry for isolated tests or single-storage callers.
    pub fn fixed(storage: Arc<dyn RecordingStorage>, bucket: impl Into<String>) -> Self {
        Self {
            source: Arc::new(StorageRegistrySource::Fixed(ResolvedStorage {
                profile_id: None,
                bucket: bucket.into(),
                storage,
            })),
        }
    }

    /// Resolve the currently active profile, falling back to the environment settings.
    pub async fn current(&self) -> Result<ResolvedStorage, RecordingStorageError> {
        match self.source.as_ref() {
            StorageRegistrySource::Fixed(resolved) => Ok(resolved.clone()),
            StorageRegistrySource::Dynamic {
                repository,
                factory,
                defaults,
            } => {
                let profile = repository
                    .active_profile()
                    .await
                    .map_err(|error| RecordingStorageError::Unavailable(Box::new(error)))?;
                let (profile_id, settings) = match profile {
                    Some(profile) => (Some(profile.id), profile.settings),
                    None => (None, defaults.clone()),
                };
                let storage = factory.create(&settings)?;
                Ok(ResolvedStorage {
                    profile_id,
                    bucket: settings.bucket,
                    storage,
                })
            }
        }
    }

    /// Resolve the immutable profile captured by a segment, or the environment fallback.
    pub async fn for_segment(
        &self,
        profile_id: Option<Uuid>,
    ) -> Result<ResolvedStorage, RecordingStorageError> {
        match self.source.as_ref() {
            StorageRegistrySource::Fixed(resolved) => Ok(resolved.clone()),
            StorageRegistrySource::Dynamic {
                repository,
                factory,
                defaults,
            } => match profile_id {
                None => {
                    let storage = factory.create(defaults)?;
                    Ok(ResolvedStorage {
                        profile_id: None,
                        bucket: defaults.bucket.clone(),
                        storage,
                    })
                }
                Some(profile_id) => {
                    let profile = repository
                        .find_profile(profile_id)
                        .await
                        .map_err(|error| RecordingStorageError::Unavailable(Box::new(error)))?;
                    let profile = profile.ok_or_else(|| {
                        RecordingStorageError::Unavailable(Box::new(std::io::Error::new(
                            std::io::ErrorKind::NotFound,
                            format!("storage profile {profile_id} was not found"),
                        )))
                    })?;
                    let storage = factory.create(&profile.settings)?;
                    Ok(ResolvedStorage {
                        profile_id: Some(profile.id),
                        bucket: profile.settings.bucket,
                        storage,
                    })
                }
            },
        }
    }
}

/// Input accepted by the administrator object-storage settings mutation and test use cases.
#[derive(Debug, Clone)]
pub struct StorageSettingsInput {
    /// Selected object-storage backend.
    pub provider: StorageProvider,
    /// Bucket name, or a logical label for the filesystem provider.
    pub bucket: String,
    /// Filesystem root; empty for remote providers.
    pub root: String,
    /// Remote endpoint URL.
    pub endpoint: String,
    /// S3-compatible signing region.
    pub region: String,
    /// Replacement access key identifier; `None` keeps the stored or environment value.
    pub access_key_id: Option<String>,
    /// Replacement secret access key; `None` keeps the stored or environment value.
    pub secret_access_key: Option<String>,
}

/// Origin of the effective object-storage settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StorageSettingsSource {
    /// Startup environment configuration, used before the first saved profile.
    Environment,
    /// A persisted immutable profile selected by the settings API.
    Database,
}

/// Safe representation of the effective object-storage settings; credentials are never echoed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StorageSettingsView {
    /// Selected object-storage backend.
    pub provider: StorageProvider,
    /// Bucket name.
    pub bucket: String,
    /// Filesystem root, as displayed to the administrator.
    pub root: String,
    /// Remote endpoint URL.
    pub endpoint: String,
    /// S3-compatible signing region.
    pub region: String,
    /// Whether both credential fields hold a value.
    pub credentials_configured: bool,
    /// Whether the effective settings come from the database or environment.
    pub source: StorageSettingsSource,
    /// When the active profile was saved, or `None` for environment settings.
    pub updated_at: Option<DateTime<Utc>>,
    /// Whether an administrator can save new profiles in this process.
    pub credential_key_configured: bool,
}

/// Errors returned by object-storage settings use cases.
#[derive(Debug, Error)]
pub enum StorageSettingsError {
    /// Candidate settings violate provider requirements.
    #[error("invalid storage settings: {0}")]
    Invalid(String),
    /// The configured master key is required but absent or invalid.
    #[error("administrator settings encryption key is not configured")]
    CredentialKeyMissing,
    /// The connection probe failed against the candidate storage target.
    #[error("object storage connection test failed")]
    Connection(#[source] RecordingStorageError),
    /// Persistence or decryption of storage settings failed.
    #[error(transparent)]
    Repository(#[from] RepositoryError),
}

/// Administrator use cases for viewing, testing, and saving object-storage settings.
#[derive(Clone)]
pub struct StorageSettingsService {
    repository: Arc<dyn StorageSettingsRepository>,
    factory: Arc<dyn RecordingStorageFactory>,
    defaults: StorageSettings,
    credential_key_configured: bool,
}

impl StorageSettingsService {
    /// Create the settings service from its persistence, adapter factory, and environment defaults.
    pub fn new(
        repository: Arc<dyn StorageSettingsRepository>,
        factory: Arc<dyn RecordingStorageFactory>,
        defaults: StorageSettings,
        credential_key_configured: bool,
    ) -> Self {
        Self {
            repository,
            factory,
            defaults,
            credential_key_configured,
        }
    }

    /// Return the effective settings without replaying stored credentials.
    pub async fn get(&self) -> Result<StorageSettingsView, StorageSettingsError> {
        let active = self.repository.active_profile().await?;
        Ok(self.view(active.as_ref()))
    }

    /// Validate and persist a new immutable profile, preserving credentials omitted by the caller.
    pub async fn save(
        &self,
        input: StorageSettingsInput,
    ) -> Result<StorageSettingsView, StorageSettingsError> {
        if !self.credential_key_configured {
            return Err(StorageSettingsError::CredentialKeyMissing);
        }
        let candidate = self.resolve_candidate(input).await?;
        candidate
            .validate()
            .map_err(StorageSettingsError::Invalid)?;
        let profile = self
            .repository
            .save_active(&candidate, &self.defaults)
            .await?;
        tracing::info!(
            provider = ?profile.settings.provider,
            bucket = %profile.settings.bucket,
            "object storage settings updated"
        );
        Ok(self.view(Some(&profile)))
    }

    /// Run a write-read-delete probe against the candidate configuration without saving it.
    pub async fn test_connection(
        &self,
        input: StorageSettingsInput,
    ) -> Result<(), StorageSettingsError> {
        let candidate = self.resolve_candidate(input).await?;
        candidate
            .validate()
            .map_err(StorageSettingsError::Invalid)?;
        let storage = self
            .factory
            .create(&candidate)
            .map_err(StorageSettingsError::Connection)?;
        let probe = format!("insight-settings-check/{}.txt", Uuid::now_v7());
        let expected = b"insight object storage connection check".to_vec();
        storage
            .put_bytes(&probe, expected.clone())
            .await
            .map_err(StorageSettingsError::Connection)?;
        let read_result = storage.get_bytes(&probe).await;
        let delete_result = storage.delete_bytes(&probe).await;
        match read_result {
            Ok(Some(bytes)) if bytes == expected => {}
            Ok(_) => {
                return Err(StorageSettingsError::Connection(
                    RecordingStorageError::Unavailable(Box::new(std::io::Error::other(
                        "storage connection probe returned unexpected content",
                    ))),
                ));
            }
            Err(error) => return Err(StorageSettingsError::Connection(error)),
        }
        delete_result.map_err(StorageSettingsError::Connection)?;
        Ok(())
    }

    async fn resolve_candidate(
        &self,
        input: StorageSettingsInput,
    ) -> Result<StorageSettings, StorageSettingsError> {
        let current = self
            .repository
            .active_profile()
            .await?
            .map(|profile| profile.settings)
            .unwrap_or_else(|| self.defaults.clone());
        let keep_or = |value: Option<String>, fallback: String| {
            value
                .map(|value| value.trim().to_string())
                .filter(|value| !value.is_empty())
                .unwrap_or(fallback)
        };
        Ok(StorageSettings {
            provider: input.provider,
            bucket: input.bucket.trim().to_string(),
            root: PathBuf::from(input.root.trim()),
            endpoint: input.endpoint.trim().to_string(),
            region: input.region.trim().to_string(),
            access_key_id: keep_or(input.access_key_id, current.access_key_id),
            secret_access_key: keep_or(input.secret_access_key, current.secret_access_key),
        })
    }

    fn view(&self, active: Option<&StorageProfile>) -> StorageSettingsView {
        let (settings, source, updated_at) = match active {
            Some(profile) => (
                profile.settings.clone(),
                StorageSettingsSource::Database,
                Some(profile.created_at),
            ),
            None => (
                self.defaults.clone(),
                StorageSettingsSource::Environment,
                None,
            ),
        };
        StorageSettingsView {
            provider: settings.provider,
            bucket: settings.bucket,
            root: settings.root.to_string_lossy().into_owned(),
            endpoint: settings.endpoint,
            region: settings.region,
            credentials_configured: !settings.access_key_id.is_empty()
                && !settings.secret_access_key.is_empty(),
            source,
            updated_at,
            credential_key_configured: self.credential_key_configured,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use insight_domain::ports::RecordingStorageError;
    use insight_shared::config::StorageProvider;

    use super::*;

    #[derive(Default)]
    struct FakeRepository {
        active: Mutex<Option<StorageProfile>>,
        saved: Mutex<Vec<StorageSettings>>,
    }

    #[async_trait]
    impl StorageSettingsRepository for FakeRepository {
        async fn active_profile(&self) -> Result<Option<StorageProfile>, RepositoryError> {
            Ok(self.active.lock().unwrap().clone())
        }

        async fn find_profile(&self, id: Uuid) -> Result<Option<StorageProfile>, RepositoryError> {
            Ok(self
                .active
                .lock()
                .unwrap()
                .clone()
                .filter(|profile| profile.id == id))
        }

        async fn save_active(
            &self,
            settings: &StorageSettings,
            _legacy_settings: &StorageSettings,
        ) -> Result<StorageProfile, RepositoryError> {
            self.saved.lock().unwrap().push(settings.clone());
            let profile = StorageProfile {
                id: Uuid::now_v7(),
                settings: settings.clone(),
                created_at: Utc::now(),
            };
            *self.active.lock().unwrap() = Some(profile.clone());
            Ok(profile)
        }
    }

    #[derive(Default)]
    struct FakeStorage {
        objects: Mutex<Vec<(String, Vec<u8>)>>,
        calls: Mutex<Vec<String>>,
    }

    #[async_trait]
    impl RecordingStorage for FakeStorage {
        async fn put_bytes(&self, key: &str, bytes: Vec<u8>) -> Result<(), RecordingStorageError> {
            self.calls.lock().unwrap().push(format!("put:{key}"));
            self.objects.lock().unwrap().push((key.to_string(), bytes));
            Ok(())
        }

        async fn get_bytes(&self, key: &str) -> Result<Option<Vec<u8>>, RecordingStorageError> {
            self.calls.lock().unwrap().push(format!("get:{key}"));
            Ok(self
                .objects
                .lock()
                .unwrap()
                .iter()
                .find(|(name, _)| name == key)
                .map(|(_, bytes)| bytes.clone()))
        }

        async fn delete_bytes(&self, key: &str) -> Result<(), RecordingStorageError> {
            self.calls.lock().unwrap().push(format!("delete:{key}"));
            self.objects.lock().unwrap().retain(|(name, _)| name != key);
            Ok(())
        }
    }

    struct FakeFactory(Arc<FakeStorage>);

    impl RecordingStorageFactory for FakeFactory {
        fn create(
            &self,
            _settings: &StorageSettings,
        ) -> Result<Arc<dyn RecordingStorage>, RecordingStorageError> {
            Ok(self.0.clone())
        }
    }

    fn defaults() -> StorageSettings {
        StorageSettings::default()
    }

    fn input(provider: StorageProvider) -> StorageSettingsInput {
        StorageSettingsInput {
            provider,
            bucket: "bucket".to_string(),
            root: String::new(),
            endpoint: String::new(),
            region: String::new(),
            access_key_id: None,
            secret_access_key: None,
        }
    }

    #[tokio::test]
    async fn current_falls_back_to_environment_and_reads_saved_profiles_by_id() {
        let repository = Arc::new(FakeRepository::default());
        let storage = Arc::new(FakeStorage::default());
        let registry = StorageRegistry::new(
            repository.clone(),
            Arc::new(FakeFactory(storage.clone())),
            defaults(),
        );
        let current = registry.current().await.unwrap();
        assert_eq!(current.profile_id, None);
        assert_eq!(current.bucket, "local");

        let saved = repository
            .save_active(
                &StorageSettings {
                    provider: StorageProvider::S3,
                    bucket: "remote".to_string(),
                    region: "us-east-1".to_string(),
                    ..defaults()
                },
                &defaults(),
            )
            .await
            .unwrap();
        let bound = registry.for_segment(Some(saved.id)).await.unwrap();
        assert_eq!(bound.profile_id, Some(saved.id));
        assert_eq!(bound.bucket, "remote");
        let legacy = registry.for_segment(None).await.unwrap();
        assert_eq!(legacy.profile_id, None);
        assert_eq!(legacy.bucket, "local");
        assert!(matches!(
            registry.for_segment(Some(Uuid::now_v7())).await,
            Err(RecordingStorageError::Unavailable(_))
        ));
    }

    #[tokio::test]
    async fn saving_keeps_existing_credentials_when_omitted() {
        let repository = Arc::new(FakeRepository::default());
        let storage = Arc::new(FakeStorage::default());
        let service = StorageSettingsService::new(
            repository.clone(),
            Arc::new(FakeFactory(storage)),
            defaults(),
            true,
        );
        let mut first = input(StorageProvider::S3);
        first.endpoint = "https://s3.example".to_string();
        first.region = "us-east-1".to_string();
        first.access_key_id = Some("access-id".to_string());
        first.secret_access_key = Some("secret-key".to_string());
        service.save(first).await.unwrap();

        let mut second = input(StorageProvider::S3);
        second.endpoint = "https://s3.example".to_string();
        second.region = "us-east-1".to_string();
        second.bucket = "next".to_string();
        let view = service.save(second).await.unwrap();
        assert_eq!(view.bucket, "next");
        assert!(view.credentials_configured);
        let saved = repository.saved.lock().unwrap();
        assert_eq!(saved.last().unwrap().access_key_id, "access-id");
        assert_eq!(saved.last().unwrap().secret_access_key, "secret-key");
    }

    #[tokio::test]
    async fn saving_without_a_master_key_is_rejected_and_connection_test_cleans_up() {
        let repository = Arc::new(FakeRepository::default());
        let storage = Arc::new(FakeStorage::default());
        let factory = Arc::new(FakeFactory(storage.clone()));
        let locked = StorageSettingsService::new(repository, factory.clone(), defaults(), false);
        assert!(matches!(
            locked.save(input(StorageProvider::Filesystem)).await,
            Err(StorageSettingsError::CredentialKeyMissing)
        ));

        let service = StorageSettingsService::new(
            Arc::new(FakeRepository::default()),
            factory,
            defaults(),
            false,
        );
        let mut candidate = input(StorageProvider::Filesystem);
        candidate.root = "data/recordings".to_string();
        service.test_connection(candidate).await.unwrap();
        assert!(storage.objects.lock().unwrap().is_empty());
        let calls = storage.calls.lock().unwrap();
        assert_eq!(calls.len(), 3);
        assert!(calls[0].starts_with("put:"));
        assert!(calls[1].starts_with("get:"));
        assert!(calls[2].starts_with("delete:"));
    }

    #[tokio::test]
    async fn rejects_remote_settings_without_credentials() {
        let repository = Arc::new(FakeRepository::default());
        let storage = Arc::new(FakeStorage::default());
        let service = StorageSettingsService::new(
            repository,
            Arc::new(FakeFactory(storage)),
            defaults(),
            true,
        );
        let mut candidate = input(StorageProvider::Oss);
        candidate.endpoint = "https://oss.example".to_string();
        assert!(matches!(
            service.test_connection(candidate).await,
            Err(StorageSettingsError::Invalid(_))
        ));
    }
}
