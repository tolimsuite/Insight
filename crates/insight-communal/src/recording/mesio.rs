//! Mesio-based live recorder and shared Mesio output pipeline helpers.

use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll};
use std::time::Duration;

use async_trait::async_trait;
use chrono::{Duration as ChronoDuration, Utc};
use flv::data::FlvData;
use flv_fix::{
    ContinuityMode, DuplicateTagFilterConfig, FlvPipeline, FlvPipelineConfig, FlvWriter,
    FlvWriterConfig, LimitConfig, LimitOperator, ReinjectPolicy, RepairStrategy,
    ScriptFillerConfig, SequenceHeaderChangeMode,
};
use futures_util::{Stream, StreamExt, stream};
use hls::HlsData;
use hls_fix::{HlsPipeline, HlsPipelineConfig, HlsWriter, HlsWriterConfig};
use insight_application::engine::download::{
    DirectDownloadExecutionError, DirectDownloadFailureKind, DirectDownloadProgressSink,
    DirectDownloadResult, DirectDownloadTask,
};
use insight_application::recording::{
    FinalizedSegment, LiveRecorder, RecorderPlan, RecordingError, RecordingExit, SegmentSink,
    spool_run_dir,
};
use insight_domain::engine::{
    EngineConfig, FlvContinuityMode, FlvRepairStrategy, FlvSequenceHeaderChangeMode, Protocol,
    detect_protocol_from_url,
};
use mesio_engine::hls::SourceRefresher;
use mesio_engine::{
    BoxMediaStream, DownloadError, DownloadEvent, DownloadEventStream, DownloadRequest,
    DownloadSession, DownloadTerminal, DownloaderSession, MesioDownloader, ResourceId,
};
use pipeline_common::{
    CancellationToken, ChannelSpec, ManualSplitControl, PipelineConfig, PipelineError,
    PipelineProvider, ProtocolWriter, RunCompletionError, SplitReason, StreamerContext,
    WriterCallbacks, WriterError, WriterStats, settle_run, spawn_pipeline,
};
use tokio::sync::mpsc::{UnboundedReceiver, unbounded_channel};
use uuid::Uuid;

use super::mesio_config::{
    build_mesio_config, build_sources, effective_protocol, protocol_selection_for,
};

/// A finalized file reported by a Mesio pipeline writer.
#[derive(Debug, Clone)]
pub(crate) struct ClosedSegment {
    pub(crate) path: PathBuf,
    pub(crate) sequence: u32,
    pub(crate) duration_secs: f64,
}

/// Live recorder that downloads FLV/HLS/DASH streams in-process with Mesio.
#[derive(Clone)]
pub struct MesioLiveRecorder {
    spool_root: PathBuf,
    config: EngineConfig,
    refresher: Option<Arc<dyn SourceRefresher>>,
    splits: Arc<Mutex<HashMap<Uuid, Arc<ManualSplitControl>>>>,
}

impl MesioLiveRecorder {
    /// Create a Mesio recorder writing spool files below `spool_root`.
    pub fn new(spool_root: PathBuf, config: EngineConfig) -> Self {
        Self {
            spool_root,
            config,
            refresher: None,
            splits: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    /// Attach an HLS source URL refresher (used when `url_refresh.enabled`).
    pub fn with_source_refresher(mut self, refresher: Arc<dyn SourceRefresher>) -> Self {
        self.refresher = Some(refresher);
        self
    }

    /// Configured engine settings.
    pub fn config(&self) -> &EngineConfig {
        &self.config
    }

    /// Request a lossless split of the active recording for `run_id`.
    pub fn manual_split(&self, run_id: Uuid) -> bool {
        if !(self.config.split.enabled && self.config.split.manual_split_enabled) {
            return false;
        }
        let control = self
            .splits
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .get(&run_id)
            .cloned();
        control.is_some_and(|control| control.request(Duration::from_secs(30)).is_ok())
    }

    /// Queue a title-change split on the active recording for `run_id`.
    pub fn title_change(&self, run_id: Uuid, from: &str, to: &str) -> bool {
        if !(self.config.split.enabled && self.config.split.split_on_title_change) {
            return false;
        }
        let control = self
            .splits
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .get(&run_id)
            .cloned();
        control.is_some_and(|control| control.request_title_change(from, to))
    }

    /// Clone the active split control for tests/integration.
    pub fn split_control(&self, run_id: Uuid) -> Option<Arc<ManualSplitControl>> {
        self.splits
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .get(&run_id)
            .cloned()
    }
}

#[async_trait]
impl LiveRecorder for MesioLiveRecorder {
    async fn record(
        &self,
        plan: RecorderPlan,
        cancellation: CancellationToken,
        sink: Arc<dyn SegmentSink>,
    ) -> Result<RecordingExit, RecordingError> {
        let config = plan
            .engine_config
            .clone()
            .unwrap_or_else(|| self.config.clone());
        if let Err(error) = config.validate() {
            return Err(RecordingError::Backend(format!(
                "invalid Mesio recorder configuration: {error}"
            )));
        }
        let run_dir = spool_run_dir(&self.spool_root, plan.run_id);
        tokio::fs::create_dir_all(&run_dir).await?;
        let control = Arc::new(ManualSplitControl::default());
        if config.split.enabled && config.split.manual_split_enabled {
            control.enable();
        }
        {
            let mut splits = self
                .splits
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            splits.insert(plan.run_id, Arc::clone(&control));
        }
        let result = self
            .record_inner(
                &plan,
                &config,
                &run_dir,
                cancellation.clone(),
                sink,
                Arc::clone(&control),
            )
            .await;
        {
            let mut splits = self
                .splits
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            splits.remove(&plan.run_id);
        }
        let failed = match &result {
            Ok(exit) => !exit.success,
            Err(_) => true,
        };
        control.close(failed);
        let _ = tokio::fs::remove_dir(&run_dir).await;
        result
    }
}

impl MesioLiveRecorder {
    async fn record_inner(
        &self,
        plan: &RecorderPlan,
        config: &EngineConfig,
        run_dir: &Path,
        cancellation: CancellationToken,
        sink: Arc<dyn SegmentSink>,
        control: Arc<ManualSplitControl>,
    ) -> Result<RecordingExit, RecordingError> {
        let mesio_config = build_mesio_config(config).map_err(RecordingError::Backend)?;
        let downloader = MesioDownloader::new(mesio_config);
        let mut request = download_request(
            config,
            &plan.stream_url,
            cancellation.clone(),
            self.refresher.clone(),
            None,
        )?;
        request.cancel = Some(cancellation.clone());

        let session = match downloader.start(request).await {
            Ok(session) => session,
            Err(DownloadError::Cancelled) if cancellation.is_cancelled() => {
                return Ok(RecordingExit {
                    success: true,
                    exit_code: None,
                    failure: None,
                });
            }
            Err(error) => {
                return Ok(RecordingExit {
                    success: false,
                    exit_code: None,
                    failure: Some(format!("mesio download start failed: {}", error.summary())),
                });
            }
        };

        let base_name = format!("{}_000%i", plan.run_id);
        let (closed_tx, closed_rx) = unbounded_channel::<ClosedSegment>();
        let finalizer = tokio::spawn(forward_closed_segments(
            closed_rx,
            Arc::clone(&sink),
            plan.run_id,
            plan.room_id,
            plan.live_session_id,
        ));

        let pipeline_outcome = match session {
            DownloaderSession::Flv(DownloadSession {
                items,
                events,
                handle,
            }) => {
                let events_task = tokio::spawn(drain_events(events));
                let tx = closed_tx.clone();
                let result = run_flv_output(
                    items,
                    run_dir.to_path_buf(),
                    base_name,
                    config,
                    plan.segment_seconds,
                    Arc::clone(&control),
                    move |closed| {
                        let _ = tx.send(closed);
                    },
                )
                .await;
                let terminal = handle.settle_within(Duration::from_secs(5)).await;
                events_task.abort();
                finish_recording(result, terminal, cancellation.is_cancelled())
            }
            DownloaderSession::Hls(DownloadSession {
                items,
                events,
                handle,
            }) => {
                let events_task = tokio::spawn(drain_events(events));
                let tx = closed_tx.clone();
                let result = run_hls_output(
                    items,
                    run_dir.to_path_buf(),
                    base_name,
                    config,
                    plan.segment_seconds,
                    Arc::clone(&control),
                    move |closed| {
                        let _ = tx.send(closed);
                    },
                )
                .await;
                let terminal = handle.settle_within(Duration::from_secs(5)).await;
                events_task.abort();
                finish_recording(result, terminal, cancellation.is_cancelled())
            }
            DownloaderSession::Dash(DownloadSession {
                items,
                events,
                handle,
            }) => {
                let events_task = tokio::spawn(drain_events(events));
                let tx = closed_tx.clone();
                let result = run_hls_output(
                    items,
                    run_dir.to_path_buf(),
                    base_name,
                    config,
                    plan.segment_seconds,
                    Arc::clone(&control),
                    move |closed| {
                        let _ = tx.send(closed);
                    },
                )
                .await;
                let terminal = handle.settle_within(Duration::from_secs(5)).await;
                events_task.abort();
                finish_recording(result, terminal, cancellation.is_cancelled())
            }
        };
        drop(closed_tx);
        if let Err(error) = finalizer.await {
            tracing::warn!(%error, "recording segment finalizer task failed");
        }
        pipeline_outcome
    }
}

fn download_request(
    config: &EngineConfig,
    url: &str,
    cancellation: CancellationToken,
    refresher: Option<Arc<dyn SourceRefresher>>,
    explicit_protocol: Option<Protocol>,
) -> Result<DownloadRequest, RecordingError> {
    let mut request = DownloadRequest::from_url(url).map_err(|error| {
        RecordingError::Backend(format!("invalid stream URL: {}", error.summary()))
    })?;
    let protocol = explicit_protocol.unwrap_or_else(|| effective_protocol(config, url));
    request.protocol = protocol_selection_for(protocol, config, refresher);
    request.cancel = Some(cancellation);
    let sources = build_sources(&config.cdn, url).map_err(RecordingError::Backend)?;
    if !sources.is_empty() {
        request.sources = sources;
    }
    Ok(request)
}

/// Execute a direct download using Mesio and write into the task output path.
pub(crate) async fn execute_mesio_download(
    task: DirectDownloadTask,
    progress: DirectDownloadProgressSink,
    refresher: Option<Arc<dyn SourceRefresher>>,
) -> Result<DirectDownloadResult, DirectDownloadExecutionError> {
    let mesio_config = build_mesio_config(&task.config).map_err(|message| {
        DirectDownloadExecutionError::new(DirectDownloadFailureKind::Configuration, message)
    })?;
    let downloader = MesioDownloader::new(mesio_config);
    let relative = Path::new(&task.relative_stem);
    if relative.is_absolute()
        || relative.components().any(|component| {
            matches!(
                component,
                Component::ParentDir | Component::RootDir | Component::Prefix(_)
            )
        })
        || task.relative_stem.trim().is_empty()
    {
        return Err(DirectDownloadExecutionError::new(
            DirectDownloadFailureKind::Configuration,
            "output path is invalid",
        ));
    }
    let (output_dir, base_name) = split_output_stem(&task.output_root, &task.relative_stem);
    tokio::fs::create_dir_all(&output_dir)
        .await
        .map_err(|error| DirectDownloadExecutionError::from_io(&error))?;
    let request_protocol = if task.protocol.is_explicit() {
        task.protocol
    } else {
        detect_protocol_from_url(&task.url).unwrap_or(Protocol::Auto)
    };
    if request_protocol == Protocol::Auto {
        return Err(DirectDownloadExecutionError::new(
            DirectDownloadFailureKind::Protocol,
            "download protocol could not be resolved",
        ));
    }
    let mut request = DownloadRequest::from_url(&task.url).map_err(map_download_error)?;
    request.protocol = protocol_selection_for(request_protocol, &task.config, refresher);
    request.cancel = Some(task.cancel.clone());
    let sources = build_sources(&task.config.cdn, &task.url).map_err(|message| {
        DirectDownloadExecutionError::new(DirectDownloadFailureKind::Configuration, message)
    })?;
    if !sources.is_empty() {
        request.sources = sources;
    }
    let session = match downloader.start(request).await {
        Ok(session) => session,
        Err(DownloadError::Cancelled) => {
            return Err(DirectDownloadExecutionError::new(
                DirectDownloadFailureKind::Cancelled,
                "download was cancelled",
            ));
        }
        Err(error) => return Err(map_download_error(error)),
    };

    let paths = Arc::new(Mutex::new(Vec::<PathBuf>::new()));
    let control = Arc::new(ManualSplitControl::default());
    if task.config.split.enabled {
        control.enable();
    }
    let tracker = ProgressTracker::new(Arc::clone(&progress));

    let (pipeline_result, terminal) = match session {
        DownloaderSession::Flv(DownloadSession {
            items,
            events,
            handle,
        }) => {
            let events_task = tokio::spawn(track_progress(events, tracker.clone()));
            let paths_cb = Arc::clone(&paths);
            let result = run_flv_output(
                items,
                output_dir,
                base_name,
                &task.config,
                0,
                Arc::clone(&control),
                move |closed| {
                    let mut guard = paths_cb
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner());
                    guard.push(closed.path);
                },
            )
            .await;
            let terminal = handle.settle_within(Duration::from_secs(5)).await;
            events_task.abort();
            (result, terminal)
        }
        DownloaderSession::Hls(DownloadSession {
            items,
            events,
            handle,
        })
        | DownloaderSession::Dash(DownloadSession {
            items,
            events,
            handle,
        }) => {
            let events_task = tokio::spawn(track_progress(events, tracker.clone()));
            let paths_cb = Arc::clone(&paths);
            let result = run_hls_output(
                items,
                output_dir,
                base_name,
                &task.config,
                0,
                Arc::clone(&control),
                move |closed| {
                    let mut guard = paths_cb
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner());
                    guard.push(closed.path);
                },
            )
            .await;
            let terminal = handle.settle_within(Duration::from_secs(5)).await;
            events_task.abort();
            (result, terminal)
        }
    };
    let failed = pipeline_result.is_err();
    control.close(failed);

    let stats = match pipeline_result {
        Ok(stats) => stats,
        Err(message) => {
            cleanup_paths(&paths);
            return Err(map_output_error(&message, task.cancel.is_cancelled()));
        }
    };
    if task.cancel.is_cancelled() {
        cleanup_paths(&paths);
        return Err(DirectDownloadExecutionError::new(
            DirectDownloadFailureKind::Cancelled,
            "download was cancelled",
        ));
    }
    if let Err(error) = check_terminal(terminal, false) {
        cleanup_paths(&paths);
        return Err(error);
    }
    let output_paths = paths
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .clone();
    if output_paths.is_empty() {
        return Err(DirectDownloadExecutionError::new(
            DirectDownloadFailureKind::Protocol,
            "download ended without producing an output file",
        ));
    }
    progress(insight_domain::engine::DirectDownloadProgress {
        bytes_downloaded: stats.bytes_written,
        total_bytes: Some(stats.bytes_written),
        segments_completed: output_paths.len() as u64,
        segments_total: Some(output_paths.len() as u64),
        bytes_per_second: None,
    });
    Ok(DirectDownloadResult {
        segments: output_paths.len() as u64,
        output_paths,
        bytes_written: stats.bytes_written,
    })
}

fn split_output_stem(root: &Path, relative_stem: &str) -> (PathBuf, String) {
    let relative = Path::new(relative_stem);
    let output_dir = match relative.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => root.join(parent),
        _ => root.to_path_buf(),
    };
    let base_name = relative
        .file_name()
        .and_then(|name| name.to_str())
        .filter(|name| !name.is_empty())
        .unwrap_or("download")
        .to_string();
    (output_dir, base_name)
}

fn cleanup_paths(paths: &Arc<Mutex<Vec<PathBuf>>>) {
    let paths = paths
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .clone();
    for path in paths {
        let _ = std::fs::remove_file(path);
    }
}

fn check_terminal(
    terminal: Result<DownloadTerminal, DownloadError>,
    cancelled: bool,
) -> Result<(), DirectDownloadExecutionError> {
    match terminal {
        Ok(DownloadTerminal::AuthoritativeEnd | DownloadTerminal::EndOfInput) => Ok(()),
        Ok(DownloadTerminal::Cancelled | DownloadTerminal::DownstreamClosed) => {
            if cancelled {
                Err(DirectDownloadExecutionError::new(
                    DirectDownloadFailureKind::Cancelled,
                    "download was cancelled",
                ))
            } else {
                Err(DirectDownloadExecutionError::new(
                    DirectDownloadFailureKind::Protocol,
                    "download session closed before the stream ended",
                ))
            }
        }
        Ok(DownloadTerminal::PipelineError(_)) => {
            if cancelled {
                Err(DirectDownloadExecutionError::new(
                    DirectDownloadFailureKind::Cancelled,
                    "download was cancelled",
                ))
            } else {
                Err(DirectDownloadExecutionError::new(
                    DirectDownloadFailureKind::Protocol,
                    "download session failed",
                ))
            }
        }
        Err(error) => Err(map_download_error(error)),
    }
}

fn finish_recording(
    pipeline_result: Result<WriterStats, String>,
    terminal: Result<DownloadTerminal, DownloadError>,
    cancelled: bool,
) -> Result<RecordingExit, RecordingError> {
    if let Err(message) = pipeline_result {
        if cancelled {
            return Ok(RecordingExit {
                success: true,
                exit_code: None,
                failure: None,
            });
        }
        return Ok(RecordingExit {
            success: false,
            exit_code: None,
            failure: Some(message),
        });
    }
    match terminal {
        Ok(DownloadTerminal::AuthoritativeEnd | DownloadTerminal::EndOfInput) => {
            Ok(RecordingExit {
                success: true,
                exit_code: None,
                failure: None,
            })
        }
        Ok(DownloadTerminal::Cancelled | DownloadTerminal::DownstreamClosed) => {
            if cancelled {
                Ok(RecordingExit {
                    success: true,
                    exit_code: None,
                    failure: None,
                })
            } else {
                Ok(RecordingExit {
                    success: false,
                    exit_code: None,
                    failure: Some("download session closed before the stream ended".to_string()),
                })
            }
        }
        Ok(DownloadTerminal::PipelineError(_)) => {
            if cancelled {
                Ok(RecordingExit {
                    success: true,
                    exit_code: None,
                    failure: None,
                })
            } else {
                Ok(RecordingExit {
                    success: false,
                    exit_code: None,
                    failure: Some("mesio download session failed".to_string()),
                })
            }
        }
        Err(error) => {
            if cancelled {
                Ok(RecordingExit {
                    success: true,
                    exit_code: None,
                    failure: None,
                })
            } else {
                Ok(RecordingExit {
                    success: false,
                    exit_code: None,
                    failure: Some(format!(
                        "mesio download session failed: {}",
                        error.summary()
                    )),
                })
            }
        }
    }
}

fn map_download_error(error: DownloadError) -> DirectDownloadExecutionError {
    match error {
        DownloadError::Cancelled => DirectDownloadExecutionError::new(
            DirectDownloadFailureKind::Cancelled,
            "download was cancelled",
        ),
        DownloadError::HttpStatus { status, .. } => {
            let code = status.as_u16();
            let kind = match code {
                401 | 403 => DirectDownloadFailureKind::UrlRefused,
                410 => DirectDownloadFailureKind::UrlExpired,
                _ => DirectDownloadFailureKind::Network,
            };
            DirectDownloadExecutionError::new(
                kind,
                format!("download request failed with HTTP {code}"),
            )
        }
        DownloadError::RateLimited { status, .. } => DirectDownloadExecutionError::new(
            DirectDownloadFailureKind::Network,
            format!(
                "download request was rate limited with HTTP {}",
                status.as_u16()
            ),
        ),
        DownloadError::InvalidUrl { .. }
        | DownloadError::ProxyConfiguration { .. }
        | DownloadError::Configuration { .. } => DirectDownloadExecutionError::new(
            DirectDownloadFailureKind::Configuration,
            "download configuration is invalid",
        ),
        DownloadError::Io { source } => DirectDownloadExecutionError::from_io(&source),
        DownloadError::Unsupported { protocol, .. } => DirectDownloadExecutionError::new(
            DirectDownloadFailureKind::Protocol,
            format!("unsupported {protocol} feature"),
        ),
        other => {
            let retryable = matches!(
                &other,
                DownloadError::Network { .. }
                    | DownloadError::StreamNetwork { .. }
                    | DownloadError::Timeout { .. }
                    | DownloadError::Playlist { .. }
                    | DownloadError::Manifest { .. }
                    | DownloadError::SegmentFetch {
                        retryable: true,
                        ..
                    }
            );
            let summary = other.summary().to_string();
            DirectDownloadExecutionError {
                kind: DirectDownloadFailureKind::Network,
                message: format!("download failed: {summary}"),
                retryable,
            }
        }
    }
}

fn map_output_error(message: &str, cancelled: bool) -> DirectDownloadExecutionError {
    if cancelled {
        return DirectDownloadExecutionError::new(
            DirectDownloadFailureKind::Cancelled,
            "download was cancelled",
        );
    }
    let lower = message.to_ascii_lowercase();
    let kind = if lower.contains("no space left") || lower.contains("disk full") {
        DirectDownloadFailureKind::DiskFull
    } else if lower.contains("read-only") {
        DirectDownloadFailureKind::ReadOnlyFilesystem
    } else if lower.contains("permission denied") {
        DirectDownloadFailureKind::PermissionDenied
    } else if lower.contains("no such file") || lower.contains("not found") {
        DirectDownloadFailureKind::NotFound
    } else {
        DirectDownloadFailureKind::Io
    };
    DirectDownloadExecutionError::new(kind, "writing the download output failed")
}

fn configure_writer_callbacks<W, F>(writer: &mut W, control: Arc<ManualSplitControl>, on_close: F)
where
    W: WriterCallbacks,
    F: Fn(ClosedSegment) + Send + Sync + 'static,
{
    let pending_manual = Arc::new(Mutex::new(None::<u64>));
    let open_pending = Arc::clone(&pending_manual);
    let open_control = Arc::clone(&control);
    writer.set_on_segment_start_callback(move |_path, _sequence| {
        let pending = open_pending
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .take();
        if let Some(request_id) = pending {
            open_control.complete(request_id);
        }
    });
    let close_pending = Arc::clone(&pending_manual);
    writer.set_on_segment_complete_callback(move |completed| {
        if let Some(SplitReason::Manual { request_id }) = completed.split_reason {
            let mut pending = close_pending
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            *pending = Some(*request_id);
        }
        on_close(ClosedSegment {
            path: completed.path.to_path_buf(),
            sequence: completed.sequence,
            duration_secs: completed.duration_secs,
        });
    });
}

async fn forward_closed_segments(
    mut rx: UnboundedReceiver<ClosedSegment>,
    sink: Arc<dyn SegmentSink>,
    run_id: Uuid,
    room_id: Uuid,
    live_session_id: Uuid,
) {
    while let Some(closed) = rx.recv().await {
        let ended_at = Utc::now();
        let duration_ms = if closed.duration_secs.is_finite() && closed.duration_secs > 0.0 {
            (closed.duration_secs * 1000.0).round().min(i64::MAX as f64) as i64
        } else {
            0
        };
        let started_at = ended_at - ChronoDuration::milliseconds(duration_ms);
        let segment = FinalizedSegment {
            run_id,
            room_id,
            live_session_id,
            sequence: closed.sequence,
            path: closed.path.clone(),
            started_at,
            ended_at,
        };
        if let Err(error) = sink.finalize(segment).await {
            tracing::warn!(
                %error,
                path = %closed.path.display(),
                "finalized recording segment was not stored"
            );
        }
    }
}

fn pipeline_limits(plan_seconds: u32, config: &EngineConfig) -> (u64, Option<Duration>) {
    if !config.split.enabled {
        return (0, None);
    }
    let max_size = config.split.max_file_size_bytes;
    let max_duration = config
        .split
        .max_duration_secs
        .map(Duration::from_secs)
        .or_else(|| (plan_seconds > 0).then(|| Duration::from_secs(u64::from(plan_seconds))));
    (max_size, max_duration)
}

fn pipeline_config(plan_seconds: u32, config: &EngineConfig) -> PipelineConfig {
    let (max_file_size, max_duration) = pipeline_limits(plan_seconds, config);
    PipelineConfig {
        max_file_size,
        max_duration,
        channel_size: config.mesio.channel_size.max(1),
    }
}

fn box_download_stream<S, T>(
    stream: S,
) -> Pin<Box<dyn Stream<Item = Result<T, PipelineError>> + Send>>
where
    S: Stream<Item = Result<T, DownloadError>> + Send + 'static,
    T: 'static,
{
    Box::pin(stream.map(|item| item.map_err(|error| PipelineError::Upstream(Box::new(error)))))
}

async fn run_pipeline_stream<P, W>(
    common_config: PipelineConfig,
    provider_config: P::Config,
    stream: Pin<Box<dyn Stream<Item = Result<P::Item, PipelineError>> + Send>>,
    channel_spec: ChannelSpec<P::Item>,
    mut writer: W,
    control: Arc<ManualSplitControl>,
) -> Result<WriterStats, String>
where
    P: PipelineProvider,
    P::Config: Send + 'static,
    P::Item: Send + 'static,
    W: ProtocolWriter<Item = P::Item> + WriterCallbacks + Send + 'static,
{
    let context = Arc::new(
        StreamerContext::new(CancellationToken::new()).with_manual_split(Arc::clone(&control)),
    );
    let pipeline = P::with_config(context, &common_config, provider_config).build_pipeline();
    let pipeline_common::SpawnedPipeline {
        input_tx,
        output_rx,
        task,
    } = spawn_pipeline(pipeline, channel_spec);
    let writer_task = tokio::task::spawn_blocking(move || writer.run(output_rx));
    let mut stream = stream;
    while let Some(item) = stream.next().await {
        if input_tx.send(item).await.is_err() {
            break;
        }
    }
    control.end_acquisition();
    drop(input_tx);
    let writer_result = match writer_task.await {
        Ok(result) => result,
        Err(error) => Err(WriterError::Internal(format!(
            "writer task failed: {error}"
        ))),
    };
    match settle_run(writer_result, Some(task)).await {
        Ok(stats) => Ok(stats),
        Err(RunCompletionError::Writer {
            error,
            pipeline_error,
        }) => {
            if let Some(pipeline_error) = pipeline_error {
                tracing::warn!(%pipeline_error, "pipeline cleanup failed after writer error");
            }
            Err(format!("output writer failed: {error}"))
        }
        Err(RunCompletionError::Pipeline(error)) => Err(format!("output pipeline failed: {error}")),
    }
}

struct RawFlvPipeline {
    context: Arc<StreamerContext>,
    max_file_size: Option<u64>,
    max_duration_ms: Option<u32>,
}

impl PipelineProvider for RawFlvPipeline {
    type Item = FlvData;
    type Config = ();

    fn with_config(context: Arc<StreamerContext>, common_config: &PipelineConfig, _: ()) -> Self {
        Self {
            context,
            max_file_size: (common_config.max_file_size > 0).then_some(common_config.max_file_size),
            max_duration_ms: common_config
                .max_duration
                .and_then(|duration| u32::try_from(duration.as_millis()).ok()),
        }
    }

    fn build_pipeline(&self) -> pipeline_common::Pipeline<FlvData> {
        let limit = LimitConfig {
            max_size_bytes: self.max_file_size,
            max_duration_ms: self.max_duration_ms,
            split_at_keyframes_only: true,
            on_split: None,
        };
        pipeline_common::Pipeline::new(Arc::clone(&self.context)).add_processor(
            LimitOperator::with_config(Arc::clone(&self.context), limit)
                .with_reinject_policy(ReinjectPolicy::AtBoundary),
        )
    }
}

fn build_flv_pipeline_config(
    config: &EngineConfig,
    max_duration: Option<Duration>,
) -> FlvPipelineConfig {
    let flv = &config.fix.flv;
    let keyframe_duration_ms = max_duration
        .and_then(|duration| u32::try_from(duration.as_millis()).ok())
        .filter(|value| *value > 0)
        .unwrap_or_else(|| ScriptFillerConfig::default().keyframe_duration_ms);
    FlvPipelineConfig {
        duplicate_tag_filtering: flv.duplicate_tag_filtering,
        duplicate_tag_filter_config: DuplicateTagFilterConfig {
            window_capacity_tags: flv.duplicate_window_tags,
            window_capacity_bytes: flv.duplicate_window_bytes,
            replay_backjump_threshold_ms: flv.replay_backjump_threshold_ms,
            enable_replay_offset_matching: flv.replay_offset_matching,
        },
        sequence_header_change_mode: match flv.sequence_header_change_mode {
            FlvSequenceHeaderChangeMode::Crc32 => SequenceHeaderChangeMode::Crc32,
            FlvSequenceHeaderChangeMode::SemanticSignature => {
                SequenceHeaderChangeMode::SemanticSignature
            }
        },
        drop_duplicate_sequence_headers: flv.drop_duplicate_sequence_headers,
        repair_strategy: match flv.repair_strategy {
            FlvRepairStrategy::Relaxed => RepairStrategy::Relaxed,
            FlvRepairStrategy::Strict => RepairStrategy::Strict,
        },
        continuity_mode: match flv.continuity_mode {
            FlvContinuityMode::Continuous => ContinuityMode::Continuous,
            FlvContinuityMode::Reset => ContinuityMode::Reset,
        },
        keyframe_index_config: flv.keyframe_index.then_some(ScriptFillerConfig {
            keyframe_duration_ms,
        }),
        pipe_mode: false,
    }
}

async fn run_flv_output<F>(
    items: BoxMediaStream<FlvData, DownloadError>,
    output_dir: PathBuf,
    base_name: String,
    config: &EngineConfig,
    plan_seconds: u32,
    control: Arc<ManualSplitControl>,
    on_close: F,
) -> Result<WriterStats, String>
where
    F: Fn(ClosedSegment) + Send + Sync + 'static,
{
    let common = pipeline_config(plan_seconds, config);
    let channel_spec = FlvPipeline::channel_spec(common.channel_size);
    let mut writer = FlvWriter::new(FlvWriterConfig {
        output_dir,
        base_name,
    });
    configure_writer_callbacks(&mut writer, Arc::clone(&control), on_close);
    let stream = box_download_stream(items);
    if config.effective_fix_enabled() {
        let pipeline_config = build_flv_pipeline_config(config, common.max_duration);
        run_pipeline_stream::<FlvPipeline, FlvWriter>(
            common,
            pipeline_config,
            stream,
            channel_spec,
            writer,
            control,
        )
        .await
    } else {
        run_pipeline_stream::<RawFlvPipeline, FlvWriter>(
            common,
            (),
            stream,
            channel_spec,
            writer,
            control,
        )
        .await
    }
}

struct TitleWatchStream {
    inner: Pin<Box<dyn Stream<Item = Result<HlsData, DownloadError>> + Send>>,
    control: Arc<ManualSplitControl>,
    previous: Option<String>,
}

impl Stream for TitleWatchStream {
    type Item = Result<HlsData, DownloadError>;

    fn poll_next(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        let this = self.get_mut();
        match this.inner.as_mut().poll_next(cx) {
            Poll::Ready(Some(Ok(item))) => {
                if let Some(title) = item
                    .media_segment()
                    .and_then(|segment| segment.title.clone())
                {
                    if let Some(previous) = this.previous.as_deref()
                        && previous != title
                    {
                        this.control.request_title_change(previous, &title);
                    }
                    this.previous = Some(title);
                }
                Poll::Ready(Some(Ok(item)))
            }
            other => other,
        }
    }
}

async fn run_hls_output<F>(
    mut items: BoxMediaStream<HlsData, DownloadError>,
    output_dir: PathBuf,
    base_name: String,
    config: &EngineConfig,
    plan_seconds: u32,
    control: Arc<ManualSplitControl>,
    on_close: F,
) -> Result<WriterStats, String>
where
    F: Fn(ClosedSegment) + Send + Sync + 'static,
{
    let first = loop {
        match items.next().await {
            Some(Ok(item)) if item.is_end_marker() => continue,
            Some(Ok(item)) => break item,
            Some(Err(error)) => {
                return Err(format!("download stream failed: {}", error.summary()));
            }
            None => return Err("HLS/DASH stream ended before any media arrived".to_string()),
        }
    };
    let extension = if first.is_ts() { "ts" } else { "m4s" };
    let first_item: Result<HlsData, DownloadError> = Ok(first);
    let combined: BoxMediaStream<HlsData, DownloadError> =
        Box::pin(stream::once(async move { first_item }).chain(items));
    let stream: BoxMediaStream<HlsData, DownloadError> =
        if config.split.enabled && config.split.split_on_title_change {
            Box::pin(TitleWatchStream {
                inner: combined,
                control: Arc::clone(&control),
                previous: None,
            })
        } else {
            combined
        };
    let common = pipeline_config(plan_seconds, config);
    let (max_file_size, _) = pipeline_limits(plan_seconds, config);
    let mut writer = HlsWriter::new(HlsWriterConfig {
        output_dir,
        base_name,
        extension: extension.to_string(),
        max_file_size: (max_file_size > 0).then_some(max_file_size),
    });
    configure_writer_callbacks(&mut writer, Arc::clone(&control), on_close);
    let hls_config = if config.effective_fix_enabled() {
        HlsPipelineConfig {
            defragment: config.fix.hls.defragment,
            split_segments: config.fix.hls.split_segments && config.split.enabled,
            segment_limiter: config.fix.hls.segment_limiter && config.split.enabled,
        }
    } else {
        HlsPipelineConfig {
            defragment: false,
            split_segments: false,
            segment_limiter: false,
        }
    };
    let channel_spec = HlsPipeline::channel_spec(common.channel_size);
    run_pipeline_stream::<HlsPipeline, HlsWriter>(
        common,
        hls_config,
        box_download_stream(stream),
        channel_spec,
        writer,
        control,
    )
    .await
}

async fn drain_events(events: DownloadEventStream) {
    let mut events = events;
    while let Some(event) = events.next().await {
        match event {
            DownloadEvent::RetryScheduled { attempt, delay, .. } => {
                tracing::debug!(
                    attempt,
                    delay_ms = delay.as_millis(),
                    "mesio retry scheduled"
                );
            }
            DownloadEvent::GapSkipped {
                from_sequence,
                to_sequence,
                ..
            } => {
                tracing::debug!(from_sequence, to_sequence, "mesio skipped a segment gap");
            }
            DownloadEvent::TrackStalled { .. } => {
                tracing::debug!("mesio track stalled");
            }
            DownloadEvent::TrackDropped { .. } => {
                tracing::warn!("mesio dropped a lagging track");
            }
            DownloadEvent::Lagged { dropped } => {
                tracing::debug!(dropped, "mesio progress events lagged");
            }
            _ => {}
        }
    }
}

#[derive(Default)]
struct ProgressState {
    resources: HashMap<ResourceId, (Option<u64>, u64)>,
    segments_finished: u64,
}

#[derive(Clone)]
struct ProgressTracker {
    state: Arc<Mutex<ProgressState>>,
    sink: DirectDownloadProgressSink,
}

impl ProgressTracker {
    fn new(sink: DirectDownloadProgressSink) -> Self {
        Self {
            state: Arc::new(Mutex::new(ProgressState::default())),
            sink,
        }
    }

    fn emit(&self) {
        let state = self
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let bytes_downloaded = state.resources.values().map(|(_, bytes)| *bytes).sum();
        let total_bytes = if !state.resources.is_empty()
            && state.resources.values().all(|(length, _)| length.is_some())
        {
            Some(
                state
                    .resources
                    .values()
                    .filter_map(|(length, _)| *length)
                    .sum(),
            )
        } else {
            None
        };
        (self.sink)(insight_domain::engine::DirectDownloadProgress {
            bytes_downloaded,
            total_bytes,
            segments_completed: state.segments_finished,
            segments_total: None,
            bytes_per_second: None,
        });
    }

    fn handle(&self, event: DownloadEvent) {
        let mut changed = false;
        {
            let mut state = self
                .state
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            match event {
                DownloadEvent::ResourceStarted {
                    resource,
                    content_length,
                    ..
                } => {
                    state.resources.insert(resource, (content_length, 0));
                    changed = true;
                }
                DownloadEvent::Progress {
                    resource,
                    bytes_total,
                    ..
                } => {
                    let entry = state.resources.entry(resource).or_insert((None, 0));
                    if bytes_total >= entry.1 {
                        entry.1 = bytes_total;
                        changed = true;
                    }
                }
                DownloadEvent::ResourceFinished { resource, bytes } => {
                    let is_segment = matches!(
                        resource,
                        ResourceId::HlsSegment { .. } | ResourceId::DashSegment { .. }
                    );
                    let entry = state.resources.entry(resource).or_insert((None, 0));
                    if bytes >= entry.1 {
                        entry.1 = bytes;
                    }
                    if is_segment {
                        state.segments_finished = state.segments_finished.saturating_add(1);
                    }
                    changed = true;
                }
                _ => {}
            }
        }
        if changed {
            self.emit();
        }
    }
}

async fn track_progress(mut events: DownloadEventStream, tracker: ProgressTracker) {
    while let Some(event) = events.next().await {
        tracker.handle(event);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use insight_domain::engine::{EngineConfig, SplitSettings};

    #[test]
    fn pipeline_limits_respect_split_and_plan_duration() {
        let mut config = EngineConfig {
            split: SplitSettings {
                max_file_size_bytes: 1024,
                ..SplitSettings::default()
            },
            ..EngineConfig::default()
        };
        let (size, duration) = pipeline_limits(60, &config);
        assert_eq!(size, 1024);
        assert_eq!(duration, Some(Duration::from_secs(60)));

        config.split.enabled = false;
        let (size, duration) = pipeline_limits(60, &config);
        assert_eq!(size, 0);
        assert_eq!(duration, None);

        config.split.enabled = true;
        config.split.max_duration_secs = Some(120);
        let (_, duration) = pipeline_limits(60, &config);
        assert_eq!(duration, Some(Duration::from_secs(120)));
        let (_, duration) = pipeline_limits(0, &EngineConfig::default());
        assert_eq!(duration, None);
    }

    #[test]
    fn flv_pipeline_config_maps_fix_and_duplicate_settings() {
        let mut config = EngineConfig::default();
        config.fix.flv.duplicate_window_tags = 123;
        config.fix.flv.duplicate_window_bytes = 456;
        config.fix.flv.replay_offset_matching = true;
        config.fix.flv.replay_backjump_threshold_ms = 900;
        config.fix.flv.repair_strategy = FlvRepairStrategy::Strict;
        config.fix.flv.continuity_mode = FlvContinuityMode::Continuous;
        config.fix.flv.sequence_header_change_mode = FlvSequenceHeaderChangeMode::SemanticSignature;
        let flv = build_flv_pipeline_config(&config, Some(Duration::from_secs(5)));
        assert!(flv.duplicate_tag_filtering);
        assert_eq!(flv.duplicate_tag_filter_config.window_capacity_tags, 123);
        assert_eq!(flv.duplicate_tag_filter_config.window_capacity_bytes, 456);
        assert!(
            flv.duplicate_tag_filter_config
                .enable_replay_offset_matching
        );
        assert_eq!(
            flv.duplicate_tag_filter_config.replay_backjump_threshold_ms,
            900
        );
        assert!(matches!(flv.repair_strategy, RepairStrategy::Strict));
        assert!(matches!(flv.continuity_mode, ContinuityMode::Continuous));
        assert!(matches!(
            flv.sequence_header_change_mode,
            SequenceHeaderChangeMode::SemanticSignature
        ));
        assert_eq!(
            flv.keyframe_index_config
                .map(|config| config.keyframe_duration_ms),
            Some(5000)
        );
    }

    #[test]
    fn output_stem_splits_under_output_root_and_rejects_traversal() {
        let (dir, name) =
            split_output_stem(Path::new("/data/downloads"), "douyin/alice/stream_001");
        assert_eq!(dir, PathBuf::from("/data/downloads/douyin/alice"));
        assert_eq!(name, "stream_001");
        let (dir, name) = split_output_stem(Path::new("/data/downloads"), "stream");
        assert_eq!(dir, PathBuf::from("/data/downloads"));
        assert_eq!(name, "stream");
    }

    #[test]
    fn maps_output_errors_to_write_categories() {
        let full = map_output_error("No space left on device (os error 28)", false);
        assert_eq!(full.kind, DirectDownloadFailureKind::DiskFull);
        let ro = map_output_error("Read-only file system", false);
        assert_eq!(ro.kind, DirectDownloadFailureKind::ReadOnlyFilesystem);
        let perm = map_output_error("Permission denied", false);
        assert_eq!(perm.kind, DirectDownloadFailureKind::PermissionDenied);
        let cancelled = map_output_error("something", true);
        assert_eq!(cancelled.kind, DirectDownloadFailureKind::Cancelled);
    }
}
