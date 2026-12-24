//! Retention cleanup for finalized recording segments.

use std::path::PathBuf;
use std::sync::Arc;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use insight_domain::ports::{RecordingStorageError, RepositoryError};
use insight_domain::recording::RecordingSegment;
use thiserror::Error;
use uuid::Uuid;

use crate::recording::spool_segment_path;
use crate::storage_settings::StorageRegistry;

/// Persistence operations needed by the retention cleanup service.
#[async_trait]
pub trait RecordingRetentionRepository: Send + Sync {
    /// Mark expired ready segments as deleting and claim due deleting rows for one attempt.
    async fn claim_due_deletions(
        &self,
        cutoff: DateTime<Utc>,
        now: DateTime<Utc>,
        limit: u32,
    ) -> Result<Vec<RecordingSegment>, RepositoryError>;

    /// Mark a deleting segment as deleted after its object and spool file are gone.
    async fn mark_segment_deleted(
        &self,
        segment_id: Uuid,
        deleted_at: DateTime<Utc>,
    ) -> Result<(), RepositoryError>;

    /// Record a deletion failure while leaving the segment due for a later retry.
    async fn record_deletion_failure(
        &self,
        segment_id: Uuid,
        failure: &str,
    ) -> Result<(), RepositoryError>;
}

/// Errors that fail an entire retention cleanup pass.
#[derive(Debug, Error)]
pub enum RetentionError {
    /// The persistence adapter failed before per-segment handling could begin.
    #[error(transparent)]
    Repository(#[from] RepositoryError),
    /// The object store failed for one claimed segment.
    #[error(transparent)]
    Storage(#[from] RecordingStorageError),
    /// The local spool file could not be removed.
    #[error("failed to remove recording spool file: {0}")]
    Spool(#[from] std::io::Error),
    /// The configured retention window cannot be represented relative to the clock.
    #[error("recording retention timestamp overflow")]
    TimestampOverflow,
}

/// One retention cleanup pass summary.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RetentionReport {
    /// Segments claimed for a deletion attempt.
    pub attempted: u64,
    /// Segments whose object, spool file, and metadata deletion completed.
    pub deleted: u64,
    /// Segments that failed and remain due for a later retry.
    pub failed: u64,
}

/// Deletes finalized recording objects older than a configured retention window.
#[derive(Clone)]
pub struct RetentionService {
    repository: Arc<dyn RecordingRetentionRepository>,
    storage: Arc<StorageRegistry>,
    spool_root: PathBuf,
    retention_days: u32,
    batch_size: u32,
}

impl RetentionService {
    /// Create a retention service; zero days disables deletion.
    pub fn new(
        repository: Arc<dyn RecordingRetentionRepository>,
        storage: Arc<StorageRegistry>,
        spool_root: PathBuf,
        retention_days: u32,
        batch_size: u32,
    ) -> Self {
        Self {
            repository,
            storage,
            spool_root,
            retention_days,
            batch_size: batch_size.max(1),
        }
    }

    /// Run one bounded cleanup pass using `now` as the retention reference time.
    pub async fn run_once(&self, now: DateTime<Utc>) -> Result<RetentionReport, RetentionError> {
        if self.retention_days == 0 {
            return Ok(RetentionReport::default());
        }
        let cutoff = now
            .checked_sub_signed(chrono::Duration::days(i64::from(self.retention_days)))
            .ok_or(RetentionError::TimestampOverflow)?;
        let segments = self
            .repository
            .claim_due_deletions(cutoff, now, self.batch_size)
            .await?;
        let mut report = RetentionReport::default();
        for segment in segments {
            report.attempted += 1;
            match self.delete_segment(&segment).await {
                Ok(()) => report.deleted += 1,
                Err(error) => {
                    report.failed += 1;
                    let failure = error.to_string();
                    tracing::warn!(
                        %error,
                        segment_id = %segment.id,
                        "recording segment retention deletion failed; it will be retried"
                    );
                    if let Err(record_error) = self
                        .repository
                        .record_deletion_failure(segment.id, &failure)
                        .await
                    {
                        tracing::warn!(
                            %record_error,
                            segment_id = %segment.id,
                            "failed to persist recording segment deletion failure"
                        );
                    }
                }
            }
        }
        Ok(report)
    }

    async fn delete_segment(&self, segment: &RecordingSegment) -> Result<(), RetentionError> {
        let target = self.storage.for_segment(segment.storage_profile_id).await?;
        target.storage.delete_bytes(&segment.object_key).await?;
        let path = spool_segment_path(&self.spool_root, segment.run_id, segment.sequence);
        match tokio::fs::remove_file(&path).await {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(error.into()),
        }
        self.repository
            .mark_segment_deleted(segment.id, Utc::now())
            .await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicBool, Ordering};

    use insight_domain::ports::RecordingStorage;
    use insight_domain::recording::RecordingSegmentStatus;

    use super::*;

    #[derive(Default)]
    struct FakeState {
        candidates: Vec<RecordingSegment>,
        deleted: Vec<Uuid>,
        failures: Vec<(Uuid, String)>,
        claims: u32,
    }

    struct FakeRepository {
        state: Mutex<FakeState>,
    }

    impl FakeRepository {
        fn new(candidates: Vec<RecordingSegment>) -> Self {
            Self {
                state: Mutex::new(FakeState {
                    candidates,
                    ..FakeState::default()
                }),
            }
        }

        fn claims(&self) -> u32 {
            self.state.lock().unwrap().claims
        }
    }

    #[async_trait]
    impl RecordingRetentionRepository for FakeRepository {
        async fn claim_due_deletions(
            &self,
            cutoff: DateTime<Utc>,
            now: DateTime<Utc>,
            limit: u32,
        ) -> Result<Vec<RecordingSegment>, RepositoryError> {
            let mut state = self.state.lock().unwrap();
            state.claims += 1;
            let mut claimed = Vec::new();
            for segment in &mut state.candidates {
                let due = match segment.status {
                    RecordingSegmentStatus::Ready => {
                        segment.uploaded_at.is_some_and(|time| time <= cutoff)
                    }
                    RecordingSegmentStatus::Deleting => true,
                    _ => false,
                };
                if !due || claimed.len() >= limit as usize {
                    continue;
                }
                segment.status = RecordingSegmentStatus::Deleting;
                segment.deletion_attempts += 1;
                segment.deletion_started_at.get_or_insert(now);
                claimed.push(segment.clone());
            }
            Ok(claimed)
        }

        async fn mark_segment_deleted(
            &self,
            segment_id: Uuid,
            deleted_at: DateTime<Utc>,
        ) -> Result<(), RepositoryError> {
            let mut state = self.state.lock().unwrap();
            let segment = state
                .candidates
                .iter_mut()
                .find(|segment| segment.id == segment_id)
                .ok_or_else(|| RepositoryError::InvalidData("missing candidate".to_string()))?;
            segment.status = RecordingSegmentStatus::Deleted;
            segment.deleted_at = Some(deleted_at);
            segment.deletion_failure = None;
            state.deleted.push(segment_id);
            Ok(())
        }

        async fn record_deletion_failure(
            &self,
            segment_id: Uuid,
            failure: &str,
        ) -> Result<(), RepositoryError> {
            let mut state = self.state.lock().unwrap();
            let segment = state
                .candidates
                .iter_mut()
                .find(|segment| segment.id == segment_id)
                .ok_or_else(|| RepositoryError::InvalidData("missing candidate".to_string()))?;
            segment.deletion_failure = Some(failure.to_string());
            state.failures.push((segment_id, failure.to_string()));
            Ok(())
        }
    }

    #[derive(Default)]
    struct FlakyStorage {
        fail: AtomicBool,
    }

    #[async_trait]
    impl RecordingStorage for FlakyStorage {
        async fn put_bytes(&self, _: &str, _: Vec<u8>) -> Result<(), RecordingStorageError> {
            Ok(())
        }

        async fn get_bytes(&self, _: &str) -> Result<Option<Vec<u8>>, RecordingStorageError> {
            Ok(None)
        }

        async fn delete_bytes(&self, _: &str) -> Result<(), RecordingStorageError> {
            if self.fail.load(Ordering::SeqCst) {
                return Err(RecordingStorageError::Unavailable(Box::new(
                    std::io::Error::other("simulated delete failure"),
                )));
            }
            Ok(())
        }
    }

    fn expired_segment(now: DateTime<Utc>) -> RecordingSegment {
        let run_id = Uuid::now_v7();
        let uploaded_at = now - chrono::Duration::days(10);
        let mut segment = RecordingSegment::pending(
            run_id,
            0,
            format!("recordings/{run_id}/0.ts"),
            "local".to_string(),
            "video/mp2t".to_string(),
            uploaded_at - chrono::Duration::seconds(5),
            uploaded_at,
        );
        segment.status = RecordingSegmentStatus::Ready;
        segment.uploaded_at = Some(uploaded_at);
        segment
    }

    #[tokio::test]
    async fn zero_retention_days_skips_all_claims() {
        let now = DateTime::from_timestamp(1_700_000_000, 0).unwrap();
        let repository = Arc::new(FakeRepository::new(vec![expired_segment(now)]));
        let storage = Arc::new(FlakyStorage::default());
        let registry = Arc::new(StorageRegistry::fixed(storage.clone(), "local"));
        let service = RetentionService::new(
            repository.clone(),
            registry,
            PathBuf::from("/tmp/insight-retention-unused"),
            0,
            10,
        );
        let report = service.run_once(now).await.unwrap();
        assert_eq!(report, RetentionReport::default());
        assert_eq!(repository.claims(), 0);
        assert_eq!(
            repository.state.lock().unwrap().candidates[0].deletion_attempts,
            0
        );
    }

    #[tokio::test]
    async fn failed_delete_records_error_and_is_retried_next_pass() {
        let now = DateTime::from_timestamp(1_700_000_000, 0).unwrap();
        let repository = Arc::new(FakeRepository::new(vec![expired_segment(now)]));
        let storage = Arc::new(FlakyStorage {
            fail: AtomicBool::new(true),
        });
        let registry = Arc::new(StorageRegistry::fixed(storage.clone(), "local"));
        let service = RetentionService::new(
            repository.clone(),
            registry,
            PathBuf::from("/tmp/insight-retention-unused"),
            7,
            10,
        );

        let first = service.run_once(now).await.unwrap();
        assert_eq!(
            first,
            RetentionReport {
                attempted: 1,
                deleted: 0,
                failed: 1
            }
        );
        {
            let state = repository.state.lock().unwrap();
            assert!(state.deleted.is_empty());
            assert_eq!(state.failures.len(), 1);
            assert_eq!(state.candidates[0].status, RecordingSegmentStatus::Deleting);
            assert_eq!(state.candidates[0].deletion_attempts, 1);
            assert!(state.candidates[0].deletion_failure.is_some());
        }

        storage.fail.store(false, Ordering::SeqCst);
        let second = service.run_once(now).await.unwrap();
        assert_eq!(
            second,
            RetentionReport {
                attempted: 1,
                deleted: 1,
                failed: 0
            }
        );
        let state = repository.state.lock().unwrap();
        assert_eq!(state.candidates[0].status, RecordingSegmentStatus::Deleted);
        assert_eq!(state.candidates[0].deletion_attempts, 2);
        assert!(state.candidates[0].deletion_failure.is_none());
        assert!(state.candidates[0].deleted_at.is_some());
        assert_eq!(state.deleted, vec![state.candidates[0].id]);
    }
}
