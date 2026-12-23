//! Orchestration for FFmpeg recording runs and segment uploads.

use std::collections::HashMap;
use std::fmt;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use insight_domain::ports::{
    LiveStreamProvider, RecordingRepository, RecordingStorage, RecordingStorageError,
    RepositoryError,
};
use insight_domain::recording::{
    RecordingRun, RecordingRunStatus, RecordingSegment, RecordingSegmentStatus,
};
use insight_domain::room::MonitorRoom;
use sha2::{Digest, Sha256};
use thiserror::Error;
use tokio::sync::Mutex;
use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

/// Errors returned by recording orchestration or its adapters.
#[derive(Debug, Error)]
pub enum RecordingError {
    /// The recorder process could not be started or failed internally.
    #[error("recording backend failed: {0}")]
    Backend(String),
    /// Recording metadata persistence failed.
    #[error(transparent)]
    Repository(#[from] RepositoryError),
    /// Segment object-storage access failed.
    #[error(transparent)]
    Storage(#[from] RecordingStorageError),
    /// Local spool file access failed.
    #[error("recording spool I/O failed: {0}")]
    Io(#[from] std::io::Error),
}

/// Input for one recorder process; its stream URL is secret.
pub struct RecorderPlan {
    /// Recording run identifier.
    pub run_id: Uuid,
    /// Room being recorded.
    pub room_id: Uuid,
    /// Live session being recorded.
    pub live_session_id: Uuid,
    /// Temporary signed stream URL.
    pub stream_url: String,
    /// Requested segment duration in seconds.
    pub segment_seconds: u32,
}

impl fmt::Debug for RecorderPlan {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("RecorderPlan")
            .field("run_id", &self.run_id)
            .field("room_id", &self.room_id)
            .field("live_session_id", &self.live_session_id)
            .field("stream_url", &"<redacted>")
            .field("segment_seconds", &self.segment_seconds)
            .finish()
    }
}

/// A finalized local segment reported by a recorder backend.
#[derive(Debug, Clone)]
pub struct FinalizedSegment {
    /// Run that produced the segment.
    pub run_id: Uuid,
    /// Room being recorded.
    pub room_id: Uuid,
    /// Live session being recorded.
    pub live_session_id: Uuid,
    /// Zero-based sequence within the run.
    pub sequence: u32,
    /// Local spool path of the finalized file.
    pub path: PathBuf,
    /// Segment start time.
    pub started_at: DateTime<Utc>,
    /// Segment end time.
    pub ended_at: DateTime<Utc>,
}

/// Result of a recorder process after its output was closed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordingExit {
    /// Whether the process stopped cleanly.
    pub success: bool,
    /// Exit code, when available.
    pub exit_code: Option<i32>,
    /// Short failure description without secrets.
    pub failure: Option<String>,
}

/// Callback implemented by recording orchestration for each finalized segment.
#[async_trait]
pub trait SegmentSink: Send + Sync {
    /// Upload and record one finalized segment.
    async fn finalize(&self, segment: FinalizedSegment) -> Result<(), RecordingError>;
}

/// Platform-independent recorder backend implemented by the FFmpeg adapter.
#[async_trait]
pub trait LiveRecorder: Send + Sync {
    /// Record until the stream ends or cancellation is requested.
    async fn record(
        &self,
        plan: RecorderPlan,
        cancellation: CancellationToken,
        sink: Arc<dyn SegmentSink>,
    ) -> Result<RecordingExit, RecordingError>;
}

struct ActiveRecording {
    cancellation: CancellationToken,
    task: JoinHandle<()>,
}

/// Supervises one background recorder task per live session.
#[derive(Clone)]
pub struct RecordingService {
    repository: Arc<dyn RecordingRepository>,
    storage: Arc<dyn RecordingStorage>,
    recorder: Arc<dyn LiveRecorder>,
    streams: Arc<dyn LiveStreamProvider>,
    bucket: String,
    segment_seconds: u32,
    upload_attempts: u32,
    active: Arc<Mutex<HashMap<Uuid, ActiveRecording>>>,
}

impl RecordingService {
    /// Create a recording service with explicit storage and segment settings.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        repository: Arc<dyn RecordingRepository>,
        storage: Arc<dyn RecordingStorage>,
        recorder: Arc<dyn LiveRecorder>,
        streams: Arc<dyn LiveStreamProvider>,
        bucket: String,
        segment_seconds: u32,
        upload_attempts: u32,
    ) -> Self {
        Self {
            repository,
            storage,
            recorder,
            streams,
            bucket,
            segment_seconds,
            upload_attempts,
            active: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    /// Ensure a recorder is running for a session; a finished task is retried.
    pub async fn ensure_recording(&self, room: &MonitorRoom, live_session_id: Uuid) {
        let mut active = self.active.lock().await;
        if active
            .get(&live_session_id)
            .is_some_and(|recording| !recording.task.is_finished())
        {
            return;
        }
        active.remove(&live_session_id);
        let cancellation = CancellationToken::new();
        let service = self.clone();
        let room = room.clone();
        let task_cancellation = cancellation.clone();
        let task = tokio::spawn(async move {
            service
                .run_session(room, live_session_id, task_cancellation)
                .await;
        });
        active.insert(live_session_id, ActiveRecording { cancellation, task });
    }

    /// Stop the active recorder for a session and wait for its final segment.
    pub async fn stop_recording(&self, live_session_id: Uuid) {
        let active = self.active.lock().await.remove(&live_session_id);
        if let Some(active) = active {
            active.cancellation.cancel();
            if let Err(error) = active.task.await {
                tracing::error!(%error, %live_session_id, "recording task panicked");
            }
        }
    }

    /// Stop all active recorders during application shutdown.
    pub async fn shutdown(&self) {
        let active = {
            let mut guard = self.active.lock().await;
            guard.drain().map(|(_, active)| active).collect::<Vec<_>>()
        };
        let mut tasks = Vec::new();
        for active in active {
            active.cancellation.cancel();
            tasks.push(active.task);
        }
        for task in tasks {
            if let Err(error) = task.await {
                tracing::error!(%error, "recording task panicked");
            }
        }
    }

    async fn run_session(
        self,
        room: MonitorRoom,
        live_session_id: Uuid,
        cancellation: CancellationToken,
    ) {
        let started_at = Utc::now();
        if let Err(error) = self
            .repository
            .interrupt_running_runs(
                live_session_id,
                started_at,
                "previous recorder attempt was not closed cleanly",
            )
            .await
        {
            tracing::warn!(%error, %live_session_id, "failed to mark stale recording runs");
        }

        let mut run = RecordingRun::start(room.id, live_session_id, started_at);
        if let Err(error) = self.repository.insert_run(&run).await {
            tracing::error!(%error, %live_session_id, "failed to record recording run");
            return;
        }

        let stream_url = match self.streams.resolve_stream_url(&room).await {
            Ok(Some(url)) => url,
            Ok(None) => {
                self.finish_run(
                    &mut run,
                    false,
                    None,
                    Some("live stream URL is unavailable".to_string()),
                )
                .await;
                return;
            }
            Err(error) => {
                self.finish_run(
                    &mut run,
                    false,
                    None,
                    Some(format!("live stream URL resolution failed: {error}")),
                )
                .await;
                return;
            }
        };

        let sink = Arc::new(PersistentSegmentSink {
            repository: self.repository.clone(),
            storage: self.storage.clone(),
            bucket: self.bucket.clone(),
            run_id: run.id,
            upload_attempts: self.upload_attempts,
        });
        let plan = RecorderPlan {
            run_id: run.id,
            room_id: room.id,
            live_session_id,
            stream_url,
            segment_seconds: self.segment_seconds,
        };
        let exit = self.recorder.record(plan, cancellation, sink).await;
        match exit {
            Ok(exit) => {
                self.finish_run(&mut run, exit.success, exit.exit_code, exit.failure)
                    .await;
            }
            Err(error) => {
                self.finish_run(&mut run, false, None, Some(error.to_string()))
                    .await;
            }
        }
    }

    async fn finish_run(
        &self,
        run: &mut RecordingRun,
        success: bool,
        exit_code: Option<i32>,
        failure: Option<String>,
    ) {
        run.finish(
            if success {
                RecordingRunStatus::Completed
            } else {
                RecordingRunStatus::Failed
            },
            Utc::now(),
            exit_code,
            failure.filter(|text| !text.is_empty()),
        );
        if let Err(error) = self.repository.update_run(run).await {
            tracing::error!(%error, run_id = %run.id, "failed to persist recording outcome");
        }
    }
}

struct PersistentSegmentSink {
    repository: Arc<dyn RecordingRepository>,
    storage: Arc<dyn RecordingStorage>,
    bucket: String,
    run_id: Uuid,
    upload_attempts: u32,
}

impl PersistentSegmentSink {
    async fn store(&self, finalized: FinalizedSegment) -> Result<(), RecordingError> {
        let object_key = format!(
            "recordings/{}/{}/{}/{:06}.ts",
            finalized.room_id, finalized.live_session_id, finalized.run_id, finalized.sequence
        );
        let mut segment = RecordingSegment::pending(
            self.run_id,
            finalized.sequence,
            object_key.clone(),
            self.bucket.clone(),
            "video/mp2t".to_string(),
            finalized.started_at,
            finalized.ended_at,
        );
        self.repository.insert_segment(&segment).await?;

        let bytes = match tokio::fs::read(&finalized.path).await {
            Ok(bytes) => bytes,
            Err(error) => {
                self.mark_failed(&mut segment, format!("local segment read failed: {error}"))
                    .await;
                return Err(error.into());
            }
        };
        segment.byte_size = Some(bytes.len() as u64);
        segment.sha256 = Some(hex_sha256(&bytes));
        let attempts = self.upload_attempts.max(1);
        for attempt in 1..=attempts {
            segment.attempts = attempt;
            match self.storage.put_bytes(&object_key, bytes.clone()).await {
                Ok(()) => {
                    segment.status = RecordingSegmentStatus::Ready;
                    segment.failure = None;
                    segment.uploaded_at = Some(Utc::now());
                    self.repository.update_segment(&segment).await?;
                    if let Err(error) = tokio::fs::remove_file(&finalized.path).await {
                        tracing::warn!(%error, path = %finalized.path.display(), "failed to clean finalized segment");
                    }
                    return Ok(());
                }
                Err(error) if attempt < attempts => {
                    tracing::warn!(%error, object_key = %object_key, attempt, "recording segment upload failed; retrying");
                    tokio::time::sleep(Duration::from_millis(100 * 2_u64.pow(attempt - 1))).await;
                }
                Err(error) => {
                    self.mark_failed(
                        &mut segment,
                        format!("object storage upload failed after {attempts} attempts: {error}"),
                    )
                    .await;
                    return Err(RecordingError::Storage(error));
                }
            }
        }
        Ok(())
    }

    async fn mark_failed(&self, segment: &mut RecordingSegment, failure: String) {
        segment.status = RecordingSegmentStatus::Failed;
        segment.failure = Some(failure);
        if let Err(error) = self.repository.update_segment(segment).await {
            tracing::error!(%error, segment_id = %segment.id, "failed to persist segment failure");
        }
    }
}

#[async_trait]
impl SegmentSink for PersistentSegmentSink {
    async fn finalize(&self, segment: FinalizedSegment) -> Result<(), RecordingError> {
        self.store(segment).await
    }
}

fn hex_sha256(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut output = String::with_capacity(digest.len() * 2);
    for byte in digest {
        use std::fmt::Write as _;
        let _ = write!(&mut output, "{byte:02x}");
    }
    output
}

#[cfg(test)]
mod tests {
    use super::*;
    use insight_domain::platform::Platform;
    use insight_domain::ports::{LiveStatusProbeError, RecordingStorageError, RepositoryError};
    use insight_domain::room::NewMonitorRoom;
    use std::sync::Mutex;

    #[derive(Default)]
    struct FakeRepository {
        runs: Mutex<Vec<RecordingRun>>,
        segments: Mutex<Vec<RecordingSegment>>,
    }

    #[async_trait]
    impl RecordingRepository for FakeRepository {
        async fn insert_run(&self, run: &RecordingRun) -> Result<(), RepositoryError> {
            self.runs.lock().unwrap().push(run.clone());
            Ok(())
        }

        async fn update_run(&self, run: &RecordingRun) -> Result<(), RepositoryError> {
            let mut runs = self.runs.lock().unwrap();
            let Some(stored) = runs.iter_mut().find(|item| item.id == run.id) else {
                return Err(RepositoryError::InvalidData("run missing".to_string()));
            };
            *stored = run.clone();
            Ok(())
        }

        async fn interrupt_running_runs(
            &self,
            _: Uuid,
            _: DateTime<Utc>,
            _: &str,
        ) -> Result<u64, RepositoryError> {
            Ok(0)
        }

        async fn insert_segment(&self, segment: &RecordingSegment) -> Result<(), RepositoryError> {
            self.segments.lock().unwrap().push(segment.clone());
            Ok(())
        }

        async fn update_segment(&self, segment: &RecordingSegment) -> Result<(), RepositoryError> {
            let mut segments = self.segments.lock().unwrap();
            let Some(stored) = segments.iter_mut().find(|item| item.id == segment.id) else {
                return Err(RepositoryError::InvalidData("segment missing".to_string()));
            };
            *stored = segment.clone();
            Ok(())
        }
    }

    #[derive(Default)]
    struct FakeStorage {
        objects: Mutex<Vec<String>>,
    }

    #[async_trait]
    impl RecordingStorage for FakeStorage {
        async fn put_bytes(
            &self,
            object_key: &str,
            _: Vec<u8>,
        ) -> Result<(), RecordingStorageError> {
            self.objects.lock().unwrap().push(object_key.to_string());
            Ok(())
        }
    }

    struct FakeStreams;

    #[async_trait]
    impl LiveStreamProvider for FakeStreams {
        async fn resolve_stream_url(
            &self,
            _: &MonitorRoom,
        ) -> Result<Option<String>, LiveStatusProbeError> {
            Ok(Some("https://media.example.invalid/live.flv".to_string()))
        }
    }

    struct FakeRecorder {
        file: PathBuf,
    }

    #[async_trait]
    impl LiveRecorder for FakeRecorder {
        async fn record(
            &self,
            plan: RecorderPlan,
            cancellation: CancellationToken,
            sink: Arc<dyn SegmentSink>,
        ) -> Result<RecordingExit, RecordingError> {
            tokio::fs::write(&self.file, b"abc").await?;
            let started_at = Utc::now();
            sink.finalize(FinalizedSegment {
                run_id: plan.run_id,
                room_id: plan.room_id,
                live_session_id: plan.live_session_id,
                sequence: 0,
                path: self.file.clone(),
                started_at,
                ended_at: started_at + chrono::Duration::seconds(1),
            })
            .await?;
            cancellation.cancelled().await;
            Ok(RecordingExit {
                success: true,
                exit_code: Some(0),
                failure: None,
            })
        }
    }

    #[tokio::test]
    async fn records_finalized_segment_then_completes_on_stop() {
        let root = std::env::temp_dir().join(format!("insight-recording-{}", Uuid::now_v7()));
        tokio::fs::create_dir_all(&root).await.unwrap();
        let file = root.join("segment.ts");
        let repository = Arc::new(FakeRepository::default());
        let storage = Arc::new(FakeStorage::default());
        let service = RecordingService::new(
            repository.clone(),
            storage.clone(),
            Arc::new(FakeRecorder { file: file.clone() }),
            Arc::new(FakeStreams),
            "test".to_string(),
            60,
            2,
        );
        let room =
            MonitorRoom::create(NewMonitorRoom::new(Platform::Douyin, "123", 30), Utc::now())
                .unwrap();
        let session_id = Uuid::now_v7();

        service.ensure_recording(&room, session_id).await;
        for _ in 0..100 {
            if !storage.objects.lock().unwrap().is_empty() {
                break;
            }
            tokio::task::yield_now().await;
        }
        assert_eq!(storage.objects.lock().unwrap().len(), 1);
        service.stop_recording(session_id).await;

        {
            let runs = repository.runs.lock().unwrap();
            assert_eq!(runs.len(), 1);
            assert_eq!(runs[0].status, RecordingRunStatus::Completed);
        }
        {
            let segments = repository.segments.lock().unwrap();
            assert_eq!(segments.len(), 1);
            assert_eq!(segments[0].status, RecordingSegmentStatus::Ready);
            assert_eq!(segments[0].byte_size, Some(3));
            assert_eq!(
                segments[0].sha256.as_deref(),
                Some("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad")
            );
            assert!(segments[0].object_key.starts_with("recordings/"));
        }
        let _ = tokio::fs::remove_dir_all(root).await;
    }
}
