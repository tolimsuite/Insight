//! OpenDAL-backed storage for finalized recording segments.

use std::path::Path;

use async_trait::async_trait;
use insight_domain::ports::{RecordingStorage, RecordingStorageError};
use opendal::Operator;
use opendal::services::Fs;

/// Local filesystem object storage used as the default recording backend.
#[derive(Clone)]
pub struct OpenDalRecordingStorage {
    operator: Operator,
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
        assert!(storage.get_bytes("../escape").await.is_err());
        let _ = tokio::fs::remove_dir_all(root).await;
    }
}
