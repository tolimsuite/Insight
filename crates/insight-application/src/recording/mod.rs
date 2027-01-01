//! Orchestration for FFmpeg recording runs and segment uploads.

use std::collections::HashMap;
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use insight_domain::engine::{EngineConfig, EngineKind, EngineQuery, EngineSelectionConfig};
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

use crate::engine::EngineConfigService;
use crate::storage_settings::StorageRegistry;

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
    /// Resolved engine configuration for this recording session.
    pub engine_config: Option<EngineConfig>,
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
            .field(
                "engine_config_kind",
                &self.engine_config.as_ref().map(|config| config.kind),
            )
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

impl FinalizedSegment {
    /// Lowercase filename extension of the finalized segment (defaults to `ts`).
    pub fn extension(&self) -> String {
        self.path
            .extension()
            .and_then(|value| value.to_str())
            .map(|value| value.trim_start_matches('.').to_ascii_lowercase())
            .filter(|value| !value.is_empty() && value.chars().all(|ch| ch.is_ascii_alphanumeric()))
            .unwrap_or_else(|| "ts".to_string())
    }

    /// MIME type matching the finalized segment extension.
    pub fn content_type(&self) -> &'static str {
        content_type_for_extension(&self.extension())
    }
}

/// MIME type for a finalized media segment extension.
pub fn content_type_for_extension(extension: &str) -> &'static str {
    match extension
        .trim_start_matches('.')
        .to_ascii_lowercase()
        .as_str()
    {
        "flv" => "video/x-flv",
        "ts" => "video/mp2t",
        "mp4" => "video/mp4",
        "m4s" => "video/iso.segment",
        "m4a" => "audio/mp4",
        "aac" => "audio/aac",
        "mkv" => "video/x-matroska",
        "webm" => "video/webm",
        _ => "application/octet-stream",
    }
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

/// Local spool directory used by one recording run.
pub fn spool_run_dir(spool_root: &Path, run_id: Uuid) -> PathBuf {
    spool_root.join(run_id.to_string())
}

/// Deterministic spool path of a finalized MPEG-TS segment.
pub fn spool_segment_path(spool_root: &Path, run_id: Uuid, sequence: u32) -> PathBuf {
    spool_segment_path_with_extension(spool_root, run_id, sequence, "ts")
}

/// Deterministic spool path of a finalized segment with an explicit extension.
pub fn spool_segment_path_with_extension(
    spool_root: &Path,
    run_id: Uuid,
    sequence: u32,
    extension: &str,
) -> PathBuf {
    let extension = extension.trim_start_matches('.');
    let extension =
        if !extension.is_empty() && extension.chars().all(|ch| ch.is_ascii_alphanumeric()) {
            extension.to_ascii_lowercase()
        } else {
            "ts".to_string()
        };
    spool_run_dir(spool_root, run_id).join(format!("{run_id}_{sequence:06}.{extension}"))
}

/// Registry and scope-based selector for recording engine adapters.
#[derive(Clone)]
pub struct RecordingEngineRegistry {
    default_engine: EngineKind,
    default_recorder: Arc<dyn LiveRecorder>,
    recorders: HashMap<EngineKind, Arc<dyn LiveRecorder>>,
    selection: EngineSelectionConfig,
}

impl RecordingEngineRegistry {
    /// Create a registry whose fallback recorder is used when no scoped engine
    /// override or specific recorder is available.
    pub fn new(default_engine: EngineKind, default_recorder: Arc<dyn LiveRecorder>) -> Self {
        let mut recorders = HashMap::new();
        recorders.insert(default_engine, Arc::clone(&default_recorder));
        Self {
            default_engine,
            default_recorder,
            recorders,
            selection: EngineSelectionConfig::default(),
        }
    }

    /// Register a recorder for a specific engine kind.
    pub fn with_recorder(mut self, kind: EngineKind, recorder: Arc<dyn LiveRecorder>) -> Self {
        self.recorders.insert(kind, recorder);
        self
    }

    /// Attach layered engine selection (room/platform/template/global).
    pub fn with_selection(mut self, selection: EngineSelectionConfig) -> Self {
        self.selection = selection;
        self
    }

    /// Resolve the engine kind and recorder for a room.
    pub fn resolve_recorder(&self, room: &MonitorRoom) -> (EngineKind, Arc<dyn LiveRecorder>) {
        let config: EngineConfig = self.selection.resolve(&EngineQuery {
            platform: Some(room.platform.as_str().to_string()),
            room_id: Some(room.id),
            template: None,
            direct_download: false,
        });
        self.recorder_for_kind(config.kind)
    }

    /// Select the recorder registered for `kind`, falling back to the default
    /// recorder when the requested engine is not registered.
    pub fn recorder_for_kind(&self, kind: EngineKind) -> (EngineKind, Arc<dyn LiveRecorder>) {
        if let Some(recorder) = self.recorders.get(&kind) {
            return (kind, Arc::clone(recorder));
        }
        tracing::warn!(
            requested_engine = %kind,
            fallback_engine = %self.default_engine,
            "selected recording engine has no registered recorder; using fallback"
        );
        (self.default_engine, Arc::clone(&self.default_recorder))
    }
}

/// Supervises one background recorder task per live session.
#[derive(Clone)]
pub struct RecordingService {
    repository: Arc<dyn RecordingRepository>,
    storage: Arc<StorageRegistry>,
    recorder: Arc<dyn LiveRecorder>,
    streams: Arc<dyn LiveStreamProvider>,
    segment_seconds: u32,
    upload_attempts: u32,
    engine_registry: Option<Arc<RecordingEngineRegistry>>,
    engine_config_service: Option<Arc<EngineConfigService>>,
    active: Arc<Mutex<HashMap<Uuid, ActiveRecording>>>,
}

impl RecordingService {
    /// Create a recording service with explicit storage and segment settings.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        repository: Arc<dyn RecordingRepository>,
        storage: Arc<StorageRegistry>,
        recorder: Arc<dyn LiveRecorder>,
        streams: Arc<dyn LiveStreamProvider>,
        segment_seconds: u32,
        upload_attempts: u32,
    ) -> Self {
        Self {
            repository,
            storage,
            recorder,
            streams,
            segment_seconds,
            upload_attempts,
            engine_registry: None,
            engine_config_service: None,
            active: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    /// Attach engine selection and multiple recorder adapters.
    pub fn with_engine_registry(mut self, registry: Arc<RecordingEngineRegistry>) -> Self {
        self.engine_registry = Some(registry);
        self
    }

    /// Attach persisted engine configuration profiles resolved at recording start.
    pub fn with_engine_config_service(mut self, service: Arc<EngineConfigService>) -> Self {
        self.engine_config_service = Some(service);
        self
    }

    /// Create a service with an engine registry in one call.
    #[allow(clippy::too_many_arguments)]
    pub fn new_with_engine_registry(
        repository: Arc<dyn RecordingRepository>,
        storage: Arc<StorageRegistry>,
        streams: Arc<dyn LiveStreamProvider>,
        segment_seconds: u32,
        upload_attempts: u32,
        registry: Arc<RecordingEngineRegistry>,
    ) -> Self {
        let fallback = Arc::clone(&registry.default_recorder);
        Self::new(
            repository,
            storage,
            fallback,
            streams,
            segment_seconds,
            upload_attempts,
        )
        .with_engine_registry(registry)
    }

    /// Select the recorder for a room, honoring any attached engine registry.
    fn recorder_for_room(&self, room: &MonitorRoom) -> Arc<dyn LiveRecorder> {
        match &self.engine_registry {
            Some(registry) => {
                let (kind, recorder) = registry.resolve_recorder(room);
                tracing::debug!(engine = %kind, room_id = %room.id, "selected recording engine");
                recorder
            }
            None => Arc::clone(&self.recorder),
        }
    }

    async fn resolve_session_engine(
        &self,
        room: &MonitorRoom,
    ) -> (Arc<dyn LiveRecorder>, Option<EngineConfig>) {
        let Some(service) = &self.engine_config_service else {
            return (self.recorder_for_room(room), None);
        };
        let query = EngineQuery {
            platform: Some(room.platform.as_str().to_string()),
            room_id: Some(room.id),
            template: None,
            direct_download: false,
        };
        match service.resolve(&query).await {
            Ok(config) => {
                let recorder = match &self.engine_registry {
                    Some(registry) => {
                        let (kind, recorder) = registry.recorder_for_kind(config.kind);
                        tracing::debug!(
                            engine = %kind,
                            room_id = %room.id,
                            "selected recording engine from persisted configuration"
                        );
                        recorder
                    }
                    None => Arc::clone(&self.recorder),
                };
                (recorder, Some(config))
            }
            Err(error) => {
                tracing::warn!(
                    %error,
                    room_id = %room.id,
                    "failed to resolve persisted recording engine configuration; using fallback"
                );
                (self.recorder_for_room(room), None)
            }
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
            run_id: run.id,
            upload_attempts: self.upload_attempts,
        });
        let (recorder, engine_config) = self.resolve_session_engine(&room).await;
        let plan = RecorderPlan {
            run_id: run.id,
            room_id: room.id,
            live_session_id,
            stream_url,
            segment_seconds: self.segment_seconds,
            engine_config,
        };
        let exit = recorder.record(plan, cancellation, sink).await;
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
    storage: Arc<StorageRegistry>,
    run_id: Uuid,
    upload_attempts: u32,
}

impl PersistentSegmentSink {
    async fn store(&self, finalized: FinalizedSegment) -> Result<(), RecordingError> {
        let target = self.storage.current().await?;
        let extension = finalized.extension();
        let object_key = format!(
            "recordings/{}/{}/{}/{:06}.{}",
            finalized.room_id,
            finalized.live_session_id,
            finalized.run_id,
            finalized.sequence,
            extension
        );
        let mut segment = RecordingSegment::pending(
            self.run_id,
            finalized.sequence,
            object_key.clone(),
            target.bucket,
            finalized.content_type().to_string(),
            finalized.started_at,
            finalized.ended_at,
        );
        segment.storage_profile_id = target.profile_id;
        self.repository.insert_segment(&segment).await?;
        upload_segment_file(
            &self.repository,
            &target.storage,
            segment,
            &finalized.path,
            self.upload_attempts,
        )
        .await?;
        Ok(())
    }
}

/// Upload one pending or failed segment with bounded per-call retries and backoff.
pub(crate) async fn upload_segment_file(
    repository: &Arc<dyn RecordingRepository>,
    storage: &Arc<dyn RecordingStorage>,
    mut segment: RecordingSegment,
    path: &Path,
    upload_attempts: u32,
) -> Result<RecordingSegment, RecordingError> {
    let object_key = segment.object_key.clone();
    let bytes = match tokio::fs::read(path).await {
        Ok(bytes) => bytes,
        Err(error) => {
            mark_segment_failed(
                repository,
                &mut segment,
                format!("local segment read failed: {error}"),
            )
            .await;
            return Err(error.into());
        }
    };
    segment.byte_size = Some(bytes.len() as u64);
    segment.sha256 = Some(hex_sha256(&bytes));
    let attempts = upload_attempts.max(1);
    for attempt in 0..attempts {
        segment.attempts = segment.attempts.saturating_add(1);
        match storage.put_bytes(&object_key, bytes.clone()).await {
            Ok(()) => {
                segment.status = RecordingSegmentStatus::Ready;
                segment.failure = None;
                segment.uploaded_at = Some(Utc::now());
                repository.update_segment(&segment).await?;
                if let Err(error) = tokio::fs::remove_file(path).await {
                    tracing::warn!(%error, path = %path.display(), "failed to clean finalized segment");
                }
                return Ok(segment);
            }
            Err(error) if attempt + 1 < attempts => {
                tracing::warn!(%error, object_key = %object_key, attempt = attempt + 1, "recording segment upload failed; retrying");
                let backoff =
                    Duration::from_millis(100_u64.saturating_mul(1_u64 << attempt.min(10)));
                tokio::time::sleep(backoff).await;
            }
            Err(error) => {
                mark_segment_failed(
                    repository,
                    &mut segment,
                    format!("object storage upload failed after {attempts} attempts: {error}"),
                )
                .await;
                return Err(RecordingError::Storage(error));
            }
        }
    }
    Err(RecordingError::Backend(
        "recording segment upload attempts exhausted".to_string(),
    ))
}

async fn mark_segment_failed(
    repository: &Arc<dyn RecordingRepository>,
    segment: &mut RecordingSegment,
    failure: String,
) {
    segment.status = RecordingSegmentStatus::Failed;
    segment.failure = Some(failure);
    if let Err(error) = repository.update_segment(segment).await {
        tracing::error!(%error, segment_id = %segment.id, "failed to persist segment failure");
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
    use insight_domain::engine::{EngineConfigRecord, EngineConfigRepository, EngineScope};
    use insight_domain::platform::Platform;
    use insight_domain::ports::{
        LiveStatusProbeError, RecordingReadRepository, RecordingStorageError, RepositoryError,
        RoomRepository,
    };
    use insight_domain::room::{MonitorRoom, NewMonitorRoom};
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicBool, Ordering};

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
        fail: AtomicBool,
    }

    #[async_trait]
    impl RecordingStorage for FakeStorage {
        async fn put_bytes(
            &self,
            object_key: &str,
            _: Vec<u8>,
        ) -> Result<(), RecordingStorageError> {
            if self.fail.load(Ordering::SeqCst) {
                return Err(RecordingStorageError::Unavailable(Box::new(
                    std::io::Error::other("simulated storage failure"),
                )));
            }
            self.objects.lock().unwrap().push(object_key.to_string());
            Ok(())
        }

        async fn get_bytes(&self, _: &str) -> Result<Option<Vec<u8>>, RecordingStorageError> {
            Ok(None)
        }

        async fn delete_bytes(&self, object_key: &str) -> Result<(), RecordingStorageError> {
            if self.fail.load(Ordering::SeqCst) {
                return Err(RecordingStorageError::Unavailable(Box::new(
                    std::io::Error::other("simulated storage failure"),
                )));
            }
            self.objects
                .lock()
                .unwrap()
                .retain(|stored| stored != object_key);
            Ok(())
        }
    }

    #[async_trait]
    impl RecordingReadRepository for FakeRepository {
        async fn list_runs(
            &self,
            room_id: Uuid,
            _: u32,
            _: u64,
        ) -> Result<Vec<RecordingRun>, RepositoryError> {
            Ok(self
                .runs
                .lock()
                .unwrap()
                .iter()
                .filter(|run| run.room_id == room_id)
                .cloned()
                .collect())
        }

        async fn count_runs(&self, room_id: Uuid) -> Result<u64, RepositoryError> {
            Ok(self
                .runs
                .lock()
                .unwrap()
                .iter()
                .filter(|run| run.room_id == room_id)
                .count() as u64)
        }

        async fn find_run(
            &self,
            room_id: Uuid,
            run_id: Uuid,
        ) -> Result<Option<RecordingRun>, RepositoryError> {
            Ok(self
                .runs
                .lock()
                .unwrap()
                .iter()
                .find(|run| run.room_id == room_id && run.id == run_id)
                .cloned())
        }

        async fn list_segments(
            &self,
            run_id: Uuid,
            _: u32,
            _: u64,
        ) -> Result<Vec<RecordingSegment>, RepositoryError> {
            Ok(self
                .segments
                .lock()
                .unwrap()
                .iter()
                .filter(|segment| segment.run_id == run_id)
                .cloned()
                .collect())
        }

        async fn count_segments(&self, run_id: Uuid) -> Result<u64, RepositoryError> {
            Ok(self
                .segments
                .lock()
                .unwrap()
                .iter()
                .filter(|segment| segment.run_id == run_id)
                .count() as u64)
        }

        async fn find_segment(
            &self,
            room_id: Uuid,
            segment_id: Uuid,
        ) -> Result<Option<RecordingSegment>, RepositoryError> {
            let runs = self.runs.lock().unwrap();
            let Some(segment) = self
                .segments
                .lock()
                .unwrap()
                .iter()
                .find(|segment| segment.id == segment_id)
                .cloned()
            else {
                return Ok(None);
            };
            Ok(runs
                .iter()
                .any(|run| run.id == segment.run_id && run.room_id == room_id)
                .then_some(segment))
        }

        async fn list_recoverable_segments(
            &self,
        ) -> Result<Vec<RecordingSegment>, RepositoryError> {
            Ok(self
                .segments
                .lock()
                .unwrap()
                .iter()
                .filter(|segment| segment.status != RecordingSegmentStatus::Ready)
                .cloned()
                .collect())
        }
    }

    struct UnusedRooms;

    #[async_trait]
    impl RoomRepository for UnusedRooms {
        async fn insert(&self, _: &MonitorRoom) -> Result<(), RepositoryError> {
            unreachable!()
        }
        async fn find_by_id(&self, _: Uuid) -> Result<Option<MonitorRoom>, RepositoryError> {
            unreachable!()
        }
        async fn list(&self, _: u32, _: u64) -> Result<Vec<MonitorRoom>, RepositoryError> {
            unreachable!()
        }
        async fn list_enabled(&self) -> Result<Vec<MonitorRoom>, RepositoryError> {
            unreachable!()
        }
        async fn count(&self) -> Result<u64, RepositoryError> {
            unreachable!()
        }
        async fn update(&self, _: &MonitorRoom) -> Result<bool, RepositoryError> {
            unreachable!()
        }
        async fn delete(&self, _: Uuid) -> Result<bool, RepositoryError> {
            unreachable!()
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
        let registry = Arc::new(StorageRegistry::fixed(storage.clone(), "test"));
        let service = RecordingService::new(
            repository.clone(),
            registry,
            Arc::new(FakeRecorder { file: file.clone() }),
            Arc::new(FakeStreams),
            60,
            2,
        );
        let room =
            MonitorRoom::create(NewMonitorRoom::new(Platform::Douyin, "123", 30), Utc::now())
                .unwrap();
        let session_id = Uuid::now_v7();

        service.ensure_recording(&room, session_id).await;
        for _ in 0..2_000 {
            if !storage.objects.lock().unwrap().is_empty() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(1)).await;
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

    #[tokio::test]
    async fn recovery_uploads_ready_files_and_retains_a_failed_spool_file() {
        let root = std::env::temp_dir().join(format!("insight-recovery-{}", Uuid::now_v7()));
        let repository = Arc::new(FakeRepository::default());
        let storage = Arc::new(FakeStorage::default());
        let registry = Arc::new(StorageRegistry::fixed(storage.clone(), "test"));
        let started_at = Utc::now();
        let run = RecordingRun::start(Uuid::now_v7(), Uuid::now_v7(), started_at);
        repository.runs.lock().unwrap().push(run.clone());
        let make_segment = |sequence: u32| {
            RecordingSegment::pending(
                run.id,
                sequence,
                format!("recordings/test/{:06}.ts", sequence),
                "test".to_string(),
                "video/mp2t".to_string(),
                started_at,
                started_at + chrono::Duration::seconds(1),
            )
        };
        let pending = make_segment(0);
        let mut failed = make_segment(1);
        failed.status = RecordingSegmentStatus::Failed;
        failed.attempts = 2;
        failed.failure = Some("upload failed".to_string());
        let missing = make_segment(2);
        {
            let mut segments = repository.segments.lock().unwrap();
            segments.extend([pending.clone(), failed.clone(), missing.clone()]);
        }
        for (sequence, bytes) in [(0, b"pending".as_slice()), (1, b"failed".as_slice())] {
            let path = spool_segment_path(&root, run.id, sequence);
            tokio::fs::create_dir_all(path.parent().unwrap())
                .await
                .unwrap();
            tokio::fs::write(path, bytes).await.unwrap();
        }
        let rooms = Arc::new(crate::targets::RoomService::new(Arc::new(UnusedRooms)));
        let service = crate::query::RecordingQueryService::new(
            rooms,
            repository.clone(),
            repository.clone(),
            registry,
            root.clone(),
            1,
        );

        let report = service.recover_pending_segments().await.unwrap();
        assert_eq!(report.attempted, 3);
        assert_eq!(report.recovered, 2);
        assert_eq!(report.failed, 1);
        assert_eq!(storage.objects.lock().unwrap().len(), 2);
        {
            let segments = repository.segments.lock().unwrap();
            let by_id = |id: Uuid| segments.iter().find(|item| item.id == id).unwrap();
            assert_eq!(by_id(pending.id).status, RecordingSegmentStatus::Ready);
            assert_eq!(by_id(pending.id).byte_size, Some(7));
            assert_eq!(by_id(failed.id).status, RecordingSegmentStatus::Ready);
            assert_eq!(by_id(failed.id).attempts, 3);
            assert_eq!(by_id(missing.id).status, RecordingSegmentStatus::Failed);
        }
        assert!(!spool_segment_path(&root, run.id, 0).exists());
        assert!(!spool_segment_path(&root, run.id, 1).exists());
        repository
            .segments
            .lock()
            .unwrap()
            .retain(|segment| segment.id != missing.id);

        storage.fail.store(true, Ordering::SeqCst);
        let mut retry = make_segment(3);
        retry.id = Uuid::now_v7();
        retry.status = RecordingSegmentStatus::Failed;
        retry.attempts = 1;
        let path = spool_segment_path(&root, run.id, 3);
        tokio::fs::write(&path, b"still failing").await.unwrap();
        repository.segments.lock().unwrap().push(retry.clone());
        let report = service.recover_pending_segments().await.unwrap();
        assert_eq!(report.attempted, 1);
        assert_eq!(report.recovered, 0);
        assert_eq!(report.failed, 1);
        assert!(path.exists());
        let stored = repository
            .segments
            .lock()
            .unwrap()
            .iter()
            .find(|segment| segment.id == retry.id)
            .unwrap()
            .clone();
        assert_eq!(stored.status, RecordingSegmentStatus::Failed);
        assert_eq!(stored.attempts, 2);
        assert_eq!(storage.objects.lock().unwrap().len(), 2);
        let _ = tokio::fs::remove_dir_all(root).await;
    }

    struct StubRecorder;

    #[async_trait]
    impl LiveRecorder for StubRecorder {
        async fn record(
            &self,
            _plan: RecorderPlan,
            _cancellation: CancellationToken,
            _sink: Arc<dyn SegmentSink>,
        ) -> Result<RecordingExit, RecordingError> {
            Ok(RecordingExit {
                success: true,
                exit_code: Some(0),
                failure: None,
            })
        }
    }

    #[test]
    fn finalized_segment_helpers_and_spool_paths_support_extensions() {
        let run_id = Uuid::now_v7();
        let root = Path::new("/tmp/spool");
        assert_eq!(
            spool_segment_path_with_extension(root, run_id, 2, "flv"),
            spool_run_dir(root, run_id).join(format!("{run_id}_{:06}.flv", 2))
        );
        assert_eq!(
            spool_segment_path_with_extension(root, run_id, 3, ".MP4"),
            spool_run_dir(root, run_id).join(format!("{run_id}_{:06}.mp4", 3))
        );
        assert_eq!(
            spool_segment_path_with_extension(root, run_id, 4, "../bad"),
            spool_run_dir(root, run_id).join(format!("{run_id}_{:06}.ts", 4))
        );
        let now = Utc::now();
        let segment = FinalizedSegment {
            run_id,
            room_id: Uuid::now_v7(),
            live_session_id: Uuid::now_v7(),
            sequence: 0,
            path: PathBuf::from("segment.flv"),
            started_at: now,
            ended_at: now,
        };
        assert_eq!(segment.extension(), "flv");
        assert_eq!(segment.content_type(), "video/x-flv");
        let segment = FinalizedSegment {
            path: PathBuf::from("segment.m4s"),
            ..segment
        };
        assert_eq!(segment.extension(), "m4s");
        assert_eq!(segment.content_type(), "video/iso.segment");
        assert_eq!(content_type_for_extension("ts"), "video/mp2t");
        assert_eq!(
            content_type_for_extension("unknown"),
            "application/octet-stream"
        );
    }

    #[test]
    fn engine_registry_resolves_room_platform_and_fallback() {
        let room =
            MonitorRoom::create(NewMonitorRoom::new(Platform::Douyin, "123", 30), Utc::now())
                .unwrap();
        let default: Arc<dyn LiveRecorder> = Arc::new(StubRecorder);
        let ffmpeg: Arc<dyn LiveRecorder> = Arc::new(StubRecorder);
        let mut selection = EngineSelectionConfig::default();
        let room_config = EngineConfig {
            kind: EngineKind::Ffmpeg,
            ..EngineConfig::default()
        };
        selection.rooms.insert(room.id, room_config);
        let registry = RecordingEngineRegistry::new(EngineKind::Mesio, default)
            .with_recorder(EngineKind::Ffmpeg, ffmpeg)
            .with_selection(selection);
        let (kind, _) = registry.resolve_recorder(&room);
        assert_eq!(kind, EngineKind::Ffmpeg);

        let empty = RecordingEngineRegistry::new(EngineKind::Mesio, Arc::new(StubRecorder));
        let (kind, _) = empty.resolve_recorder(&room);
        assert_eq!(kind, EngineKind::Mesio);
        let (kind, _) = registry.recorder_for_kind(EngineKind::Ffmpeg);
        assert_eq!(kind, EngineKind::Ffmpeg);
        let (kind, _) = empty.recorder_for_kind(EngineKind::Ffmpeg);
        assert_eq!(kind, EngineKind::Mesio);
    }

    #[derive(Default)]
    struct CapturingRecorder {
        plans: Mutex<Vec<Option<EngineConfig>>>,
    }

    #[async_trait]
    impl LiveRecorder for CapturingRecorder {
        async fn record(
            &self,
            plan: RecorderPlan,
            _cancellation: CancellationToken,
            _sink: Arc<dyn SegmentSink>,
        ) -> Result<RecordingExit, RecordingError> {
            self.plans.lock().unwrap().push(plan.engine_config);
            Ok(RecordingExit {
                success: true,
                exit_code: Some(0),
                failure: None,
            })
        }
    }

    #[derive(Default)]
    struct FakeEngineConfigRepository {
        records: Mutex<Vec<EngineConfigRecord>>,
        fail: AtomicBool,
    }

    #[async_trait]
    impl EngineConfigRepository for FakeEngineConfigRepository {
        async fn insert(&self, record: &EngineConfigRecord) -> Result<(), RepositoryError> {
            self.records.lock().unwrap().push(record.clone());
            Ok(())
        }

        async fn update(&self, _: &EngineConfigRecord) -> Result<bool, RepositoryError> {
            Ok(false)
        }

        async fn delete(&self, _: Uuid) -> Result<bool, RepositoryError> {
            Ok(false)
        }

        async fn find(&self, _: Uuid) -> Result<Option<EngineConfigRecord>, RepositoryError> {
            Ok(None)
        }

        async fn find_by_scope(
            &self,
            _: &EngineScope,
        ) -> Result<Option<EngineConfigRecord>, RepositoryError> {
            Ok(None)
        }

        async fn list(&self, _: u32, _: u64) -> Result<Vec<EngineConfigRecord>, RepositoryError> {
            if self.fail.load(Ordering::SeqCst) {
                return Err(RepositoryError::Unavailable(Box::new(
                    std::io::Error::other("simulated engine config failure"),
                )));
            }
            Ok(self.records.lock().unwrap().clone())
        }
    }

    fn capturing_service(
        engine_repository: Arc<FakeEngineConfigRepository>,
        selection: EngineSelectionConfig,
    ) -> (
        RecordingService,
        Arc<CapturingRecorder>,
        Arc<CapturingRecorder>,
    ) {
        let repository = Arc::new(FakeRepository::default());
        let storage = Arc::new(FakeStorage::default());
        let registry_storage = Arc::new(StorageRegistry::fixed(storage, "test"));
        let mesio = Arc::new(CapturingRecorder::default());
        let ffmpeg = Arc::new(CapturingRecorder::default());
        let default_recorder: Arc<dyn LiveRecorder> = mesio.clone();
        let ffmpeg_recorder: Arc<dyn LiveRecorder> = ffmpeg.clone();
        let registry = Arc::new(
            RecordingEngineRegistry::new(EngineKind::Mesio, default_recorder)
                .with_recorder(EngineKind::Ffmpeg, ffmpeg_recorder)
                .with_selection(selection),
        );
        let service = RecordingService::new(
            repository,
            registry_storage,
            Arc::new(StubRecorder),
            Arc::new(FakeStreams),
            60,
            2,
        )
        .with_engine_registry(registry)
        .with_engine_config_service(Arc::new(EngineConfigService::new(engine_repository)));
        (service, mesio, ffmpeg)
    }

    #[tokio::test]
    async fn persisted_engine_config_selects_recorder_and_passes_config_to_plan() {
        let room =
            MonitorRoom::create(NewMonitorRoom::new(Platform::Douyin, "789", 30), Utc::now())
                .unwrap();
        let mut config = EngineConfig {
            kind: EngineKind::Ffmpeg,
            raw_mode: true,
            ..EngineConfig::default()
        };
        config.split.max_file_size_bytes = 777;
        let engine_repository = Arc::new(FakeEngineConfigRepository::default());
        engine_repository
            .records
            .lock()
            .unwrap()
            .push(EngineConfigRecord::new(
                "room",
                EngineScope::Room(room.id),
                config.clone(),
                Utc::now(),
            ));
        let (service, mesio, ffmpeg) =
            capturing_service(engine_repository, EngineSelectionConfig::default());
        service
            .run_session(room, Uuid::now_v7(), CancellationToken::new())
            .await;
        assert!(mesio.plans.lock().unwrap().is_empty());
        let plans = ffmpeg.plans.lock().unwrap();
        assert_eq!(plans.len(), 1);
        let resolved = plans[0].as_ref().expect("config passed to recorder");
        assert_eq!(resolved.kind, EngineKind::Ffmpeg);
        assert!(resolved.raw_mode);
        assert_eq!(resolved.split.max_file_size_bytes, 777);
    }

    #[tokio::test]
    async fn engine_config_resolution_failure_falls_back_to_registry_selection() {
        let room =
            MonitorRoom::create(NewMonitorRoom::new(Platform::Douyin, "790", 30), Utc::now())
                .unwrap();
        let engine_repository = Arc::new(FakeEngineConfigRepository::default());
        engine_repository.fail.store(true, Ordering::SeqCst);
        let mut selection = EngineSelectionConfig::default();
        selection.rooms.insert(
            room.id,
            EngineConfig {
                kind: EngineKind::Ffmpeg,
                ..EngineConfig::default()
            },
        );
        let (service, mesio, ffmpeg) = capturing_service(engine_repository, selection);
        service
            .run_session(room, Uuid::now_v7(), CancellationToken::new())
            .await;
        assert!(mesio.plans.lock().unwrap().is_empty());
        let plans = ffmpeg.plans.lock().unwrap();
        assert_eq!(plans.len(), 1);
        assert!(plans[0].is_none());
    }

    #[tokio::test]
    async fn flv_segment_uses_extension_content_type_and_object_key() {
        struct FlvRecorder {
            file: PathBuf,
        }
        #[async_trait]
        impl LiveRecorder for FlvRecorder {
            async fn record(
                &self,
                plan: RecorderPlan,
                cancellation: CancellationToken,
                sink: Arc<dyn SegmentSink>,
            ) -> Result<RecordingExit, RecordingError> {
                tokio::fs::write(&self.file, b"flv").await?;
                let now = Utc::now();
                sink.finalize(FinalizedSegment {
                    run_id: plan.run_id,
                    room_id: plan.room_id,
                    live_session_id: plan.live_session_id,
                    sequence: 0,
                    path: self.file.clone(),
                    started_at: now,
                    ended_at: now + chrono::Duration::seconds(1),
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
        let root = std::env::temp_dir().join(format!("insight-recording-flv-{}", Uuid::now_v7()));
        tokio::fs::create_dir_all(&root).await.unwrap();
        let file = root.join("segment.flv");
        let repository = Arc::new(FakeRepository::default());
        let storage = Arc::new(FakeStorage::default());
        let registry = Arc::new(StorageRegistry::fixed(storage.clone(), "test"));
        let service = RecordingService::new(
            repository.clone(),
            registry,
            Arc::new(FlvRecorder { file }),
            Arc::new(FakeStreams),
            60,
            2,
        );
        let room =
            MonitorRoom::create(NewMonitorRoom::new(Platform::Douyin, "456", 30), Utc::now())
                .unwrap();
        let session_id = Uuid::now_v7();
        service.ensure_recording(&room, session_id).await;
        for _ in 0..2_000 {
            if !storage.objects.lock().unwrap().is_empty() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
        service.stop_recording(session_id).await;
        {
            let segments = repository.segments.lock().unwrap();
            assert_eq!(segments.len(), 1);
            assert!(segments[0].object_key.ends_with(".flv"));
            assert_eq!(segments[0].content_type, "video/x-flv");
        }
        let _ = tokio::fs::remove_dir_all(root).await;
    }
}
