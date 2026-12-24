//! Ignored integration tests for recording retention cleanup against PostgreSQL and real filesystem storage.

use std::collections::HashSet;
use std::path::Path;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use insight_application::query::{RecordingQueryError, RecordingQueryService};
use insight_application::recording::spool_segment_path;
use insight_application::retention::{RecordingRetentionRepository, RetentionService};
use insight_application::storage_settings::StorageRegistry;
use insight_application::targets::RoomService;
use insight_communal::persistence::{
    PostgresAnalyticsRepository, PostgresMonitoringRepository, PostgresRecordingRepository,
    PostgresRoomRepository,
};
use insight_communal::recording::OpenDalRecordingStorage;
use insight_domain::analytics::VideoAnalysis;
use insight_domain::platform::Platform;
use insight_domain::ports::{
    AnalysisRepository, MonitoringRepository, RecordingReadRepository, RecordingRepository,
    RecordingStorage, RecordingStorageError, RoomRepository,
};
use insight_domain::recording::{RecordingRun, RecordingSegment, RecordingSegmentStatus};
use insight_domain::room::{MonitorRoom, NewMonitorRoom};
use insight_domain::session::LiveSession;
use sqlx::PgPool;
use sqlx::postgres::PgPoolOptions;
use uuid::Uuid;

async fn test_pool() -> PgPool {
    let url = std::env::var("INSIGHT_TEST_DATABASE_URL")
        .expect("INSIGHT_TEST_DATABASE_URL must point to a migrated PostgreSQL database");
    PgPoolOptions::new()
        .max_connections(4)
        .connect(&url)
        .await
        .expect("test PostgreSQL database is reachable")
}

struct FlakyStorage {
    inner: OpenDalRecordingStorage,
    failing_delete_keys: Mutex<HashSet<String>>,
}

impl FlakyStorage {
    fn new(root: &Path) -> Self {
        Self {
            inner: OpenDalRecordingStorage::filesystem(root).unwrap(),
            failing_delete_keys: Mutex::new(HashSet::new()),
        }
    }

    fn fail_delete(&self, key: &str) {
        self.failing_delete_keys
            .lock()
            .unwrap()
            .insert(key.to_string());
    }

    fn allow_delete(&self, key: &str) {
        self.failing_delete_keys.lock().unwrap().remove(key);
    }
}

#[async_trait]
impl RecordingStorage for FlakyStorage {
    async fn put_bytes(
        &self,
        object_key: &str,
        bytes: Vec<u8>,
    ) -> Result<(), RecordingStorageError> {
        self.inner.put_bytes(object_key, bytes).await
    }

    async fn get_bytes(&self, object_key: &str) -> Result<Option<Vec<u8>>, RecordingStorageError> {
        self.inner.get_bytes(object_key).await
    }

    async fn delete_bytes(&self, object_key: &str) -> Result<(), RecordingStorageError> {
        if self
            .failing_delete_keys
            .lock()
            .unwrap()
            .contains(object_key)
        {
            return Err(RecordingStorageError::Unavailable(Box::new(
                std::io::Error::other("simulated retention delete failure"),
            )));
        }
        self.inner.delete_bytes(object_key).await
    }
}

fn ready_segment(run_id: Uuid, sequence: u32, uploaded_at: DateTime<Utc>) -> RecordingSegment {
    let start = uploaded_at - chrono::Duration::seconds(10);
    let mut segment = RecordingSegment::pending(
        run_id,
        sequence,
        format!("recordings/retention/{run_id}/{sequence}.ts"),
        "local".to_string(),
        "video/mp2t".to_string(),
        start,
        start + chrono::Duration::seconds(5),
    );
    segment.status = RecordingSegmentStatus::Ready;
    segment.byte_size = Some(4);
    segment.attempts = 1;
    segment.uploaded_at = Some(uploaded_at);
    segment
}

async fn write_spool_file(root: &Path, run_id: Uuid, sequence: u32) {
    let path = spool_segment_path(root, run_id, sequence);
    tokio::fs::create_dir_all(path.parent().unwrap())
        .await
        .unwrap();
    tokio::fs::write(path, b"spool").await.unwrap();
}

#[ignore = "requires INSIGHT_TEST_DATABASE_URL with Liquibase 0.6.0 migrations applied"]
#[tokio::test]
async fn retention_deletes_expired_objects_protects_running_analysis_and_retries_failures() {
    let pool = test_pool().await;
    let workdir = std::env::temp_dir().join(format!("insight-retention-{}", Uuid::now_v7()));
    let object_root = workdir.join("objects");
    let spool_root = workdir.join("spool");
    tokio::fs::create_dir_all(&object_root).await.unwrap();
    tokio::fs::create_dir_all(&spool_root).await.unwrap();
    let flaky = Arc::new(FlakyStorage::new(&object_root));
    let storage: Arc<dyn RecordingStorage> = flaky.clone();

    let room_repo = Arc::new(PostgresRoomRepository::new(pool.clone()));
    let now = DateTime::from_timestamp(1_700_000_000, 0).unwrap();
    let room = MonitorRoom::create(
        NewMonitorRoom::new(
            Platform::Douyin,
            format!("retention-{}", Uuid::now_v7()),
            30,
        ),
        now - chrono::Duration::days(1),
    )
    .unwrap();
    room_repo.insert(&room).await.unwrap();
    let monitoring = PostgresMonitoringRepository::new(pool.clone());
    let session = LiveSession::start(room.id, now - chrono::Duration::days(1));
    monitoring.insert_session(&session).await.unwrap();
    let recording_store = Arc::new(PostgresRecordingRepository::new(pool.clone()));
    let recording_repo: Arc<dyn RecordingRepository> = recording_store.clone();
    let recording_read: Arc<dyn RecordingReadRepository> = recording_store.clone();
    let retention_repo: Arc<dyn RecordingRetentionRepository> = recording_store.clone();
    let run = RecordingRun::start(room.id, session.id, now - chrono::Duration::days(10));
    recording_repo.insert_run(&run).await.unwrap();

    let old_upload = now - chrono::Duration::days(10);
    let fresh_upload = now - chrono::Duration::days(1);
    let expired_ok = ready_segment(run.id, 0, old_upload);
    let expired_missing = ready_segment(run.id, 1, old_upload);
    let expired_failing = ready_segment(run.id, 2, old_upload);
    let expired_analyzing = ready_segment(run.id, 3, old_upload);
    let fresh = ready_segment(run.id, 4, fresh_upload);
    for segment in [
        &expired_ok,
        &expired_missing,
        &expired_failing,
        &expired_analyzing,
        &fresh,
    ] {
        recording_repo.insert_segment(segment).await.unwrap();
    }
    storage
        .put_bytes(&expired_ok.object_key, b"old1".to_vec())
        .await
        .unwrap();
    storage
        .put_bytes(&expired_failing.object_key, b"old3".to_vec())
        .await
        .unwrap();
    storage
        .put_bytes(&expired_analyzing.object_key, b"old4".to_vec())
        .await
        .unwrap();
    storage
        .put_bytes(&fresh.object_key, b"new5".to_vec())
        .await
        .unwrap();
    write_spool_file(&spool_root, run.id, expired_ok.sequence).await;
    write_spool_file(&spool_root, run.id, expired_missing.sequence).await;
    write_spool_file(&spool_root, run.id, expired_failing.sequence).await;
    flaky.fail_delete(&expired_failing.object_key);

    let analytics_store = Arc::new(PostgresAnalyticsRepository::new(pool.clone()));
    let running_analysis = VideoAnalysis::start(room.id, session.id, expired_analyzing.id, 10, now);
    analytics_store
        .insert_analysis(&running_analysis)
        .await
        .unwrap();

    let storage_registry = Arc::new(StorageRegistry::fixed(storage.clone(), "local"));
    let service = RetentionService::new(
        retention_repo,
        storage_registry.clone(),
        spool_root.clone(),
        7,
        100,
    );
    let report = service.run_once(now).await.unwrap();
    assert_eq!(report.attempted, 3);
    assert_eq!(report.deleted, 2);
    assert_eq!(report.failed, 1);

    let expired_ok = recording_read
        .find_segment(room.id, expired_ok.id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(expired_ok.status, RecordingSegmentStatus::Deleted);
    assert_eq!(expired_ok.deletion_attempts, 1);
    assert!(expired_ok.deleted_at.is_some());
    assert!(expired_ok.deletion_failure.is_none());
    assert_eq!(
        storage.get_bytes(&expired_ok.object_key).await.unwrap(),
        None
    );
    assert!(!spool_segment_path(&spool_root, run.id, expired_ok.sequence).exists());

    let expired_missing = recording_read
        .find_segment(room.id, expired_missing.id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        expired_missing.status,
        RecordingSegmentStatus::Deleted,
        "a missing object is treated as successful deletion"
    );
    assert!(expired_missing.deleted_at.is_some());
    assert!(!spool_segment_path(&spool_root, run.id, expired_missing.sequence).exists());

    let failed = recording_read
        .find_segment(room.id, expired_failing.id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(failed.status, RecordingSegmentStatus::Deleting);
    assert_eq!(failed.deletion_attempts, 1);
    assert!(failed.deletion_failure.is_some());
    assert!(failed.deleted_at.is_none());
    assert!(
        storage
            .get_bytes(&failed.object_key)
            .await
            .unwrap()
            .is_some()
    );
    assert!(spool_segment_path(&spool_root, run.id, failed.sequence).exists());

    let analyzing = recording_read
        .find_segment(room.id, expired_analyzing.id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        analyzing.status,
        RecordingSegmentStatus::Ready,
        "a segment with a running analysis is protected"
    );
    assert_eq!(analyzing.deletion_attempts, 0);
    assert!(
        storage
            .get_bytes(&analyzing.object_key)
            .await
            .unwrap()
            .is_some()
    );
    let fresh = recording_read
        .find_segment(room.id, fresh.id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(fresh.status, RecordingSegmentStatus::Ready);
    assert_eq!(fresh.deletion_attempts, 0);
    assert!(
        storage
            .get_bytes(&fresh.object_key)
            .await
            .unwrap()
            .is_some()
    );

    let query_service = RecordingQueryService::new(
        Arc::new(RoomService::new(room_repo.clone())),
        recording_read,
        recording_repo,
        storage_registry,
        spool_root.clone(),
        3,
    );
    let playback_error = query_service
        .load_segment_content(room.id, expired_ok.id)
        .await
        .unwrap_err();
    assert!(matches!(
        playback_error,
        RecordingQueryError::SegmentExpired
    ));
    let deleting_playback = query_service
        .load_segment_content(room.id, failed.id)
        .await
        .unwrap_err();
    assert!(matches!(
        deleting_playback,
        RecordingQueryError::SegmentExpired
    ));
    let fresh_playback = query_service
        .load_segment_content(room.id, fresh.id)
        .await
        .unwrap();
    assert_eq!(fresh_playback.bytes, b"new5");

    flaky.allow_delete(&failed.object_key);
    let retry_report = service.run_once(now).await.unwrap();
    assert_eq!(retry_report.attempted, 1);
    assert_eq!(retry_report.deleted, 1);
    assert_eq!(retry_report.failed, 0);
    let retried = recording_read_by_id(&pool, failed.id).await;
    assert_eq!(retried.status, RecordingSegmentStatus::Deleted);
    assert_eq!(retried.deletion_attempts, 2);
    assert!(retried.deletion_failure.is_none());
    assert!(retried.deleted_at.is_some());
    assert_eq!(storage.get_bytes(&retried.object_key).await.unwrap(), None);
    assert!(!spool_segment_path(&spool_root, run.id, retried.sequence).exists());

    let analysis_after_deletion = VideoAnalysis::start(room.id, session.id, expired_ok.id, 10, now);
    assert!(
        analytics_store
            .insert_analysis(&analysis_after_deletion)
            .await
            .is_err()
    );

    room_repo.delete(room.id).await.unwrap();
    let _ = tokio::fs::remove_dir_all(&workdir).await;
}

async fn recording_read_by_id(pool: &PgPool, segment_id: Uuid) -> RecordingSegment {
    let store = PostgresRecordingRepository::new(pool.clone());
    // The owning room is recovered from the segment's run only by the normal read query.
    let room_id: Uuid = sqlx::query_scalar(
        "SELECT room_id FROM insight_recording_run WHERE id = (SELECT run_id FROM insight_recording_segment WHERE id = $1)",
    )
    .bind(segment_id)
    .fetch_one(pool)
    .await
    .unwrap();
    store
        .find_segment(room_id, segment_id)
        .await
        .unwrap()
        .unwrap()
}
