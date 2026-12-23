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

#[async_trait]
impl RecordingStorage for OpenDalRecordingStorage {
    async fn put_bytes(
        &self,
        object_key: &str,
        bytes: Vec<u8>,
    ) -> Result<(), RecordingStorageError> {
        if object_key.is_empty() || object_key.starts_with('/') || object_key.contains("..") {
            return Err(RecordingStorageError::Unavailable(
                "invalid generated object key".into(),
            ));
        }
        self.operator
            .write(object_key, bytes)
            .await
            .map_err(|error| RecordingStorageError::Unavailable(Box::new(error)))?;
        Ok(())
    }
}
