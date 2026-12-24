//! OpenDAL-backed storage for finalized recording segments.

use std::path::Path;

use async_trait::async_trait;
use insight_application::storage_settings::RecordingStorageFactory;
use insight_domain::ports::{RecordingStorage, RecordingStorageError};
use insight_shared::config::{StorageProvider, StorageSettings};
use opendal::Operator;
use opendal::services::{Cos, Fs, Oss, S3};

/// Local filesystem object storage used as the default recording backend.
#[derive(Clone)]
pub struct OpenDalRecordingStorage {
    operator: Operator,
}

/// Builds OpenDAL-backed recording storage from one validated settings profile.
#[derive(Debug, Clone, Copy, Default)]
pub struct OpenDalRecordingStorageFactory;

impl RecordingStorageFactory for OpenDalRecordingStorageFactory {
    fn create(
        &self,
        settings: &StorageSettings,
    ) -> Result<std::sync::Arc<dyn RecordingStorage>, RecordingStorageError> {
        let storage: std::sync::Arc<dyn RecordingStorage> =
            std::sync::Arc::new(OpenDalRecordingStorage::from_settings(settings)?);
        Ok(storage)
    }
}

impl OpenDalRecordingStorage {
    /// Build a filesystem operator rooted at `root`.
    pub fn filesystem(root: &Path) -> Result<Self, RecordingStorageError> {
        let root = root.to_str().ok_or_else(|| {
            RecordingStorageError::Unavailable("storage root is not valid UTF-8".into())
        })?;
        let operator = Operator::new(Fs::default().root(root))
            .map_err(|error| RecordingStorageError::Unavailable(Box::new(error)))?;
        Ok(Self { operator })
    }

    /// Build the configured filesystem, OSS, COS, or S3-compatible operator.
    ///
    /// Remote builders have environment/default credential loading disabled so only
    /// explicitly configured provider credentials and endpoints are used.
    pub fn from_settings(settings: &StorageSettings) -> Result<Self, RecordingStorageError> {
        opendal::install_default();
        let operator = match settings.provider {
            StorageProvider::Filesystem => {
                let root = if settings.root.is_absolute() {
                    settings.root.clone()
                } else {
                    std::env::current_dir()
                        .map_err(|error| RecordingStorageError::Unavailable(Box::new(error)))?
                        .join(&settings.root)
                };
                std::fs::create_dir_all(&root)
                    .map_err(|error| RecordingStorageError::Unavailable(Box::new(error)))?;
                let root = root.to_str().ok_or_else(|| {
                    RecordingStorageError::Unavailable("storage root is not valid UTF-8".into())
                })?;
                Operator::new(Fs::default().root(root))
                    .map_err(|error| RecordingStorageError::Unavailable(Box::new(error)))?
            }
            StorageProvider::Oss => {
                let builder = Oss::default()
                    .root("/")
                    .bucket(&settings.bucket)
                    .endpoint(&settings.endpoint)
                    .access_key_id(&settings.access_key_id)
                    .access_key_secret(&settings.secret_access_key)
                    .disable_config_load();
                Operator::new(builder)
                    .map_err(|error| RecordingStorageError::Unavailable(Box::new(error)))?
            }
            StorageProvider::Cos => {
                let builder = Cos::default()
                    .root("/")
                    .bucket(&settings.bucket)
                    .endpoint(&settings.endpoint)
                    .secret_id(&settings.access_key_id)
                    .secret_key(&settings.secret_access_key)
                    .disable_config_load();
                Operator::new(builder)
                    .map_err(|error| RecordingStorageError::Unavailable(Box::new(error)))?
            }
            StorageProvider::S3 => {
                let builder = S3::default()
                    .root("/")
                    .bucket(&settings.bucket)
                    .endpoint(&settings.endpoint)
                    .region(&settings.region)
                    .access_key_id(&settings.access_key_id)
                    .secret_access_key(&settings.secret_access_key)
                    .disable_config_load();
                Operator::new(builder)
                    .map_err(|error| RecordingStorageError::Unavailable(Box::new(error)))?
            }
        };
        Ok(Self { operator })
    }
}

fn validate_object_key(object_key: &str) -> Result<(), RecordingStorageError> {
    if object_key.is_empty() || object_key.starts_with('/') || object_key.contains("..") {
        return Err(RecordingStorageError::Unavailable(
            "invalid generated object key".into(),
        ));
    }
    Ok(())
}

#[async_trait]
impl RecordingStorage for OpenDalRecordingStorage {
    async fn put_bytes(
        &self,
        object_key: &str,
        bytes: Vec<u8>,
    ) -> Result<(), RecordingStorageError> {
        validate_object_key(object_key)?;
        self.operator
            .write(object_key, bytes)
            .await
            .map_err(|error| RecordingStorageError::Unavailable(Box::new(error)))?;
        Ok(())
    }

    async fn get_bytes(&self, object_key: &str) -> Result<Option<Vec<u8>>, RecordingStorageError> {
        validate_object_key(object_key)?;
        match self.operator.read(object_key).await {
            Ok(buffer) => Ok(Some(buffer.to_bytes().to_vec())),
            Err(error) if error.kind() == opendal::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(RecordingStorageError::Unavailable(Box::new(error))),
        }
    }

    async fn delete_bytes(&self, object_key: &str) -> Result<(), RecordingStorageError> {
        validate_object_key(object_key)?;
        match self.operator.delete(object_key).await {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == opendal::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(RecordingStorageError::Unavailable(Box::new(error))),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    #[tokio::test]
    async fn filesystem_stores_reads_and_returns_none_for_missing_objects() {
        let root = std::env::temp_dir().join(format!("insight-storage-{}", Uuid::now_v7()));
        tokio::fs::create_dir_all(&root).await.unwrap();
        let storage = OpenDalRecordingStorage::filesystem(&root).unwrap();
        let key = "recordings/test/segment.ts";
        storage.put_bytes(key, b"video".to_vec()).await.unwrap();
        assert_eq!(
            storage.get_bytes(key).await.unwrap(),
            Some(b"video".to_vec())
        );
        assert_eq!(
            storage
                .get_bytes("recordings/test/missing.ts")
                .await
                .unwrap(),
            None
        );
        storage
            .delete_bytes("recordings/test/segment.ts")
            .await
            .unwrap();
        assert_eq!(
            storage
                .get_bytes("recordings/test/segment.ts")
                .await
                .unwrap(),
            None
        );
        storage
            .delete_bytes("recordings/test/segment.ts")
            .await
            .unwrap();
        assert!(storage.get_bytes("../escape").await.is_err());
        let _ = tokio::fs::remove_dir_all(root).await;
    }

    #[test]
    fn builds_each_supported_provider_from_settings() {
        let cases = [
            (StorageProvider::Oss, "https://oss-cn-hangzhou.aliyuncs.com"),
            (
                StorageProvider::Cos,
                "https://cos.ap-guangzhou.myqcloud.com",
            ),
            (StorageProvider::S3, "https://s3-cn-east-1.qiniucs.com"),
        ];
        for (provider, endpoint) in cases {
            let settings = StorageSettings {
                provider,
                bucket: "insight-segments".to_string(),
                endpoint: endpoint.to_string(),
                region: "us-east-1".to_string(),
                access_key_id: "test-access-key".to_string(),
                secret_access_key: "test-secret-key".to_string(),
                ..StorageSettings::default()
            };
            assert!(
                OpenDalRecordingStorage::from_settings(&settings).is_ok(),
                "{provider:?} builder should construct without network I/O"
            );
        }
    }

    #[tokio::test]
    async fn settings_filesystem_creates_root_and_round_trips() {
        let root =
            std::env::temp_dir().join(format!("insight-storage-settings-{}", Uuid::now_v7()));
        let settings = StorageSettings {
            root: root.clone(),
            ..StorageSettings::default()
        };
        let storage = OpenDalRecordingStorage::from_settings(&settings).unwrap();
        storage
            .put_bytes("recordings/settings/segment.ts", b"video".to_vec())
            .await
            .unwrap();
        assert_eq!(
            storage
                .get_bytes("recordings/settings/segment.ts")
                .await
                .unwrap(),
            Some(b"video".to_vec())
        );
        let _ = tokio::fs::remove_dir_all(root).await;
    }
}
