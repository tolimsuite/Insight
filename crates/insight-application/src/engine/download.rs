//! Direct download probing, engine selection, queueing and execution service.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use insight_domain::engine::{
    DirectDownloadJob, DirectDownloadProgress, DirectDownloadRepository, DirectDownloadRequest,
    DirectDownloadStatus, EngineConfig, EngineConfigError, EngineKind, EngineQuery, IoFailureClass,
    OutputTemplateContext, Protocol, TemplateError, classify_io_error,
};
use insight_domain::ports::RepositoryError;
use thiserror::Error;
use tokio::sync::Mutex as AsyncMutex;
use tokio::time::MissedTickBehavior;
use tokio_util::sync::CancellationToken;
use url::Url;
use uuid::Uuid;

use super::config_service::EngineConfigService;
use super::disk::{DiskGateError, DiskWriteGate};

/// Errors returned by direct download probing.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum DirectDownloadProbeError {
    /// The server refused the URL (HTTP 401/403); a refresh may recover it.
    #[error("download URL was refused with HTTP {0}")]
    UrlRefused(u16),
    /// The server reported the URL expired (HTTP 410); a refresh may recover it.
    #[error("download URL expired with HTTP {0}")]
    UrlExpired(u16),
    /// The probe received an unexpected HTTP error status.
    #[error("probe request failed with HTTP {0}")]
    HttpStatus(u16),
    /// The network request failed before a usable response.
    #[error("probe network request failed: {0}")]
    Network(String),
    /// Probe configuration was invalid.
    #[error("probe configuration is invalid: {0}")]
    Configuration(String),
    /// No protocol could be detected from URL, headers or content.
    #[error("could not detect a supported FLV, HLS or DASH protocol")]
    UnknownProtocol,
}

impl DirectDownloadProbeError {
    /// Whether a fresh URL could resolve this failure.
    pub fn is_url_refusal(&self) -> bool {
        matches!(self, Self::UrlRefused(_) | Self::UrlExpired(_))
    }

    /// Whether retrying the same probe may succeed.
    pub fn is_retryable(&self) -> bool {
        matches!(self, Self::Network(_) | Self::HttpStatus(500..=599))
    }

    /// Stable error code for persistence.
    pub fn error_code(&self) -> &'static str {
        match self {
            Self::UrlRefused(_) => "URL_REFUSED",
            Self::UrlExpired(_) => "URL_EXPIRED",
            Self::HttpStatus(_) => "PROBE_HTTP_ERROR",
            Self::Network(_) => "PROBE_NETWORK_ERROR",
            Self::Configuration(_) => "PROBE_CONFIGURATION_ERROR",
            Self::UnknownProtocol => "PROTOCOL_DETECTION_FAILED",
        }
    }
}

/// Effective request used by the HTTP probe adapter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DirectDownloadProbeRequest {
    /// URL to probe.
    pub url: String,
    /// Explicit protocol selection; `Auto` sniffs response content.
    pub protocol: Protocol,
    /// Request headers.
    pub headers: BTreeMap<String, String>,
    /// Optional Cookie header.
    pub cookies: Option<String>,
    /// Explicit proxy URL.
    pub proxy: Option<String>,
    /// Whether system proxy is allowed when no explicit proxy is set.
    pub use_system_proxy: bool,
    /// Optional User-Agent.
    pub user_agent: Option<String>,
    /// Overall timeout in seconds.
    pub timeout_secs: u64,
    /// Connection timeout in seconds.
    pub connect_timeout_secs: u64,
    /// Read timeout in seconds.
    pub read_timeout_secs: u64,
    /// Whether redirects are followed.
    pub follow_redirects: bool,
}

/// Result of probing a direct download URL.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DirectDownloadProbeResult {
    /// Detected or explicit protocol.
    pub protocol: Protocol,
    /// Final URL after redirects.
    pub final_url: String,
    /// Response Content-Type header when present.
    pub content_type: Option<String>,
    /// Content length when present.
    pub content_length: Option<u64>,
    /// Title hint parsed from the response or URL when available.
    pub title: Option<String>,
}

/// Port implemented by HTTP probe adapters.
#[async_trait]
pub trait DirectDownloadProbe: Send + Sync {
    /// Probe a URL and report protocol/content metadata.
    async fn probe(
        &self,
        request: &DirectDownloadProbeRequest,
    ) -> Result<DirectDownloadProbeResult, DirectDownloadProbeError>;
}

/// Why a URL is being refreshed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UrlRefreshReason {
    /// The URL reached its known expiry time.
    Expired,
    /// The server refused the URL (expired signature, missing token, etc.).
    Refused,
}

/// A refreshed download URL and optional new expiry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RefreshedDownloadUrl {
    /// Replacement URL.
    pub url: String,
    /// New expiry when known.
    pub expires_at: Option<DateTime<Utc>>,
}

/// Port implemented by URL refresh callbacks/providers.
#[async_trait]
pub trait DirectUrlRefresher: Send + Sync {
    /// Return a fresh URL for `current_url`.
    async fn refresh(
        &self,
        current_url: &str,
        reason: UrlRefreshReason,
    ) -> Result<RefreshedDownloadUrl, String>;
}

/// Fully resolved task handed to a download engine executor.
#[derive(Debug, Clone)]
pub struct DirectDownloadTask {
    /// Job identifier.
    pub job_id: Uuid,
    /// Effective URL to download.
    pub url: String,
    /// Resolved protocol.
    pub protocol: Protocol,
    /// Selected engine.
    pub engine: EngineKind,
    /// Effective engine configuration (request overrides already applied).
    pub config: EngineConfig,
    /// Absolute configured output root.
    pub output_root: PathBuf,
    /// Relative output path stem without extension (may contain directories).
    pub relative_stem: String,
    /// Preferred output extension hint without a leading dot.
    pub extension: String,
    /// Cancellation token.
    pub cancel: CancellationToken,
}

/// Result of one successful engine execution.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DirectDownloadResult {
    /// Files created, in order.
    pub output_paths: Vec<PathBuf>,
    /// Total bytes written.
    pub bytes_written: u64,
    /// Number of segments/files completed.
    pub segments: u64,
}

impl DirectDownloadResult {
    /// Primary output path when one file was produced.
    pub fn primary_path(&self) -> Option<&Path> {
        self.output_paths.first().map(PathBuf::as_path)
    }
}

/// Stable failure category from an engine executor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DirectDownloadFailureKind {
    /// Cancelled by the caller.
    Cancelled,
    /// URL expired and no refresh succeeded.
    UrlExpired,
    /// URL refused and no refresh succeeded.
    UrlRefused,
    /// Disk is full.
    DiskFull,
    /// Output permission denied.
    PermissionDenied,
    /// Output filesystem is read-only.
    ReadOnlyFilesystem,
    /// Output path/parent not found.
    NotFound,
    /// Network failure.
    Network,
    /// Protocol/stream error.
    Protocol,
    /// Configuration error.
    Configuration,
    /// Requested engine is unavailable.
    EngineUnavailable,
    /// Other I/O failure.
    Io,
    /// Other failure.
    Other,
}

impl DirectDownloadFailureKind {
    /// Map an I/O failure class to a direct download failure kind.
    pub const fn from_io_class(class: IoFailureClass) -> Self {
        match class {
            IoFailureClass::DiskFull => Self::DiskFull,
            IoFailureClass::PermissionDenied => Self::PermissionDenied,
            IoFailureClass::ReadOnlyFilesystem => Self::ReadOnlyFilesystem,
            IoFailureClass::NotFound => Self::NotFound,
            IoFailureClass::Other => Self::Io,
        }
    }

    /// Stable error code stored on failed jobs.
    pub const fn error_code(self) -> &'static str {
        match self {
            Self::Cancelled => "CANCELLED",
            Self::UrlExpired => "URL_EXPIRED",
            Self::UrlRefused => "URL_REFUSED",
            Self::DiskFull => "DISK_FULL",
            Self::PermissionDenied => "OUTPUT_PERMISSION_DENIED",
            Self::ReadOnlyFilesystem => "OUTPUT_READ_ONLY",
            Self::NotFound => "OUTPUT_NOT_FOUND",
            Self::Network => "DOWNLOAD_NETWORK_ERROR",
            Self::Protocol => "DOWNLOAD_PROTOCOL_ERROR",
            Self::Configuration => "DOWNLOAD_CONFIGURATION_ERROR",
            Self::EngineUnavailable => "DOWNLOAD_ENGINE_UNAVAILABLE",
            Self::Io => "OUTPUT_IO_ERROR",
            Self::Other => "DOWNLOAD_FAILED",
        }
    }

    /// Whether the same request may succeed if retried.
    pub const fn default_retryable(self) -> bool {
        matches!(
            self,
            Self::Network | Self::Io | Self::Other | Self::Protocol
        )
    }
}

/// Error returned by a download engine executor.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[error("{message}")]
pub struct DirectDownloadExecutionError {
    /// Stable failure category.
    pub kind: DirectDownloadFailureKind,
    /// Short description without secrets or signed URLs.
    pub message: String,
    /// Whether the service may retry the task.
    pub retryable: bool,
}

impl DirectDownloadExecutionError {
    /// Construct an error from a category and message.
    pub fn new(kind: DirectDownloadFailureKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
            retryable: kind.default_retryable(),
        }
    }

    /// Override retryability.
    pub fn with_retryable(mut self, retryable: bool) -> Self {
        self.retryable = retryable;
        self
    }

    /// Build an error from an I/O failure.
    pub fn from_io(error: &std::io::Error) -> Self {
        let class = classify_io_error(error);
        Self {
            kind: DirectDownloadFailureKind::from_io_class(class),
            message: error.to_string(),
            retryable: matches!(class, IoFailureClass::Other),
        }
    }
}

/// Progress callback passed to an executor.
pub type DirectDownloadProgressSink = Arc<dyn Fn(DirectDownloadProgress) + Send + Sync>;

/// Port implemented by concrete download engine executors.
#[async_trait]
pub trait DirectDownloadExecutor: Send + Sync {
    /// Whether this executor can execute downloads for `engine`.
    fn supports(&self, engine: EngineKind) -> bool;

    /// Download a task into its configured output path and report progress.
    async fn execute(
        &self,
        task: DirectDownloadTask,
        progress: DirectDownloadProgressSink,
    ) -> Result<DirectDownloadResult, DirectDownloadExecutionError>;
}

/// Choose an engine given the requested/configured values and available executors.
pub fn select_engine_kind(
    requested: Option<EngineKind>,
    configured: EngineKind,
    protocol: Protocol,
    supports: impl Fn(EngineKind) -> bool,
) -> Option<EngineKind> {
    let protocol_supported = |engine: EngineKind| match engine {
        EngineKind::Mesio => protocol.supports_mesio(),
        EngineKind::Ffmpeg => protocol.supports_ffmpeg(),
    };
    let usable = |engine: EngineKind| supports(engine) && protocol_supported(engine);
    if let Some(requested) = requested {
        return usable(requested).then_some(requested);
    }
    if usable(configured) {
        return Some(configured);
    }
    let preferred = EngineKind::preferred_for(protocol);
    if usable(preferred) {
        return Some(preferred);
    }
    [EngineKind::Mesio, EngineKind::Ffmpeg]
        .into_iter()
        .find(|engine| usable(*engine))
}

/// Service configuration.
#[derive(Debug, Clone)]
pub struct DirectDownloadServiceConfig {
    /// Output root directory; all generated paths are relative to it.
    pub output_root: PathBuf,
    /// Default engine configuration when a request has none inline.
    pub default_engine: EngineConfig,
    /// How often in-flight progress is persisted while downloading.
    pub progress_persist_interval: Duration,
    /// Base retry backoff.
    pub retry_backoff: Duration,
    /// Retry backoff cap.
    pub max_retry_backoff: Duration,
}

impl DirectDownloadServiceConfig {
    /// Create a config with default progress/retry timings.
    pub fn new(output_root: impl Into<PathBuf>, default_engine: EngineConfig) -> Self {
        Self {
            output_root: output_root.into(),
            default_engine,
            progress_persist_interval: Duration::from_millis(500),
            retry_backoff: Duration::from_millis(250),
            max_retry_backoff: Duration::from_secs(10),
        }
    }
}

/// Errors returned by the direct download service.
#[derive(Debug, Error)]
pub enum DirectDownloadError {
    /// The request or its effective configuration failed validation.
    #[error("invalid direct download request: {0}")]
    Validation(#[from] EngineConfigError),
    /// Output template rendering failed.
    #[error(transparent)]
    Template(#[from] TemplateError),
    /// Output path or write gate failed.
    #[error(transparent)]
    Disk(#[from] DiskGateError),
    /// Persistence failed.
    #[error(transparent)]
    Repository(#[from] RepositoryError),
    /// Job identifier was not found.
    #[error("direct download job was not found")]
    NotFound,
    /// Request URL is invalid.
    #[error("invalid direct download URL: {0}")]
    InvalidUrl(String),
    /// No executor supports the selected engine for the resolved protocol.
    #[error("no download executor supports engine `{0}` for protocol `{1}`")]
    EngineUnavailable(EngineKind, Protocol),
}

/// Queued, probe-driven direct download service.
#[derive(Clone)]
pub struct DirectDownloadService {
    repository: Arc<dyn DirectDownloadRepository>,
    probe: Arc<dyn DirectDownloadProbe>,
    executor: Arc<dyn DirectDownloadExecutor>,
    refresher: Option<Arc<dyn DirectUrlRefresher>>,
    gate: DiskWriteGate,
    config: DirectDownloadServiceConfig,
    engine_config_service: Option<Arc<EngineConfigService>>,
    active: Arc<AsyncMutex<HashMap<Uuid, CancellationToken>>>,
}

impl DirectDownloadService {
    /// Create the service.
    pub fn new(
        repository: Arc<dyn DirectDownloadRepository>,
        probe: Arc<dyn DirectDownloadProbe>,
        executor: Arc<dyn DirectDownloadExecutor>,
        config: DirectDownloadServiceConfig,
    ) -> Self {
        let gate = DiskWriteGate::new(config.output_root.clone());
        Self {
            repository,
            probe,
            executor,
            refresher: None,
            gate,
            config,
            engine_config_service: None,
            active: Arc::new(AsyncMutex::new(HashMap::new())),
        }
    }

    /// Attach persisted engine configuration profiles resolved per request.
    pub fn with_engine_config_service(mut self, service: Arc<EngineConfigService>) -> Self {
        self.engine_config_service = Some(service);
        self
    }

    /// Attach a URL refresher used when signed URLs expire or are refused.
    pub fn with_refresher(mut self, refresher: Arc<dyn DirectUrlRefresher>) -> Self {
        self.refresher = Some(refresher);
        self
    }

    /// Use a custom disk write gate rooted at the same output directory.
    pub fn with_gate(mut self, gate: DiskWriteGate) -> Self {
        self.config.output_root = gate.root().to_path_buf();
        self.gate = gate;
        self
    }

    /// Configured output root.
    pub fn output_root(&self) -> &Path {
        self.gate.root()
    }

    /// Run the startup output-root write probe.
    pub fn probe_output_root(&self) -> Result<(), DiskGateError> {
        self.gate.probe_writable()
    }

    /// Validate and persist a new queued job.
    pub async fn enqueue(
        &self,
        request: DirectDownloadRequest,
    ) -> Result<DirectDownloadJob, DirectDownloadError> {
        request
            .validate()
            .map_err(DirectDownloadError::Validation)?;
        let parsed = Url::parse(request.url.trim())
            .map_err(|error| DirectDownloadError::InvalidUrl(error.to_string()))?;
        if !matches!(parsed.scheme(), "http" | "https") || parsed.host_str().is_none() {
            return Err(DirectDownloadError::InvalidUrl(
                "only http(s) URLs with a host are supported".to_string(),
            ));
        }
        let effective = self.effective_config(&request).await?;
        effective.validate()?;
        let job = DirectDownloadJob::new(request, Utc::now());
        self.repository.insert(&job).await?;
        Ok(job)
    }

    /// Fetch a job by identifier.
    pub async fn get(&self, id: Uuid) -> Result<Option<DirectDownloadJob>, DirectDownloadError> {
        Ok(self.repository.find(id).await?)
    }

    /// List jobs newest first.
    pub async fn list(
        &self,
        limit: u32,
        offset: u64,
    ) -> Result<Vec<DirectDownloadJob>, DirectDownloadError> {
        Ok(self.repository.list(limit, offset).await?)
    }

    /// Cancel a queued or active job.
    pub async fn cancel(&self, id: Uuid) -> Result<DirectDownloadJob, DirectDownloadError> {
        let mut job = self
            .repository
            .find(id)
            .await?
            .ok_or(DirectDownloadError::NotFound)?;
        if job.status.is_terminal() {
            return Ok(job);
        }
        if let Some(token) = self.active.lock().await.get(&id) {
            token.cancel();
        }
        job.cancel(Utc::now());
        self.repository.update(&job).await?;
        Ok(job)
    }

    /// Reset a completed/failed/cancelled job to queued so it can run again.
    pub async fn retry_job(&self, id: Uuid) -> Result<DirectDownloadJob, DirectDownloadError> {
        let mut job = self
            .repository
            .find(id)
            .await?
            .ok_or(DirectDownloadError::NotFound)?;
        if job.status.is_terminal() {
            job.requeue(Utc::now());
            self.repository.update(&job).await?;
        }
        Ok(job)
    }

    /// Claim and run the oldest queued job, if any.
    pub async fn process_next(&self) -> Result<Option<DirectDownloadJob>, DirectDownloadError> {
        let queued = self.repository.list_queued(1).await?;
        let Some(job) = queued.into_iter().next() else {
            return Ok(None);
        };
        Ok(Some(self.run_job(job.id).await?))
    }

    /// Probe, select an engine and execute a queued job to completion.
    ///
    /// Operational download failures are stored on the returned job; errors
    /// are returned only for invalid requests or persistence failures.
    pub async fn run_job(&self, id: Uuid) -> Result<DirectDownloadJob, DirectDownloadError> {
        let mut job = self
            .repository
            .find(id)
            .await?
            .ok_or(DirectDownloadError::NotFound)?;
        if job.status.is_terminal() {
            return Ok(job);
        }
        if job.status != DirectDownloadStatus::Queued {
            // A stale running/probing row can be resumed explicitly; start from
            // probing below unless it is currently owned by this process.
            if self.active.lock().await.contains_key(&id) {
                return Ok(job);
            }
        }
        let config = self.effective_config(&job.request).await?;
        config.validate()?;
        let explicit_protocol = if job.request.protocol.is_explicit() {
            job.request.protocol
        } else {
            config.protocol
        };

        let now = Utc::now();
        job.mark_probing(now);
        self.repository.update(&job).await?;

        // Probe, CDN failover and URL refresh loop.
        let mut refresh_attempts = 0u32;
        let mut current_url = job.request.url.trim().to_string();
        let mut expires_at = job.request.expires_at;
        let mut candidate_urls = vec![current_url.clone()];
        for alternate in &job.request.alternate_urls {
            let alternate = alternate.trim();
            if !alternate.is_empty() && !candidate_urls.iter().any(|url| url == alternate) {
                candidate_urls.push(alternate.to_string());
            }
        }
        for candidate in &config.cdn.candidate_urls {
            let candidate = candidate.trim();
            if !candidate.is_empty() && !candidate_urls.iter().any(|url| url == candidate) {
                candidate_urls.push(candidate.to_string());
            }
        }
        let probe_candidates = config.cdn.order_sources(&candidate_urls);
        if probe_candidates.is_empty() {
            job.fail(
                Utc::now(),
                "NO_AVAILABLE_SOURCE",
                "no allowed download source remains after CDN filtering",
            );
            self.repository.update(&job).await?;
            return Ok(job);
        }
        let mut next_candidate_index = 0usize;
        if let Some(first) = probe_candidates.first()
            && first != &current_url
        {
            current_url = first.clone();
            job.request.url = current_url.clone();
            expires_at = None;
            job.updated_at = Utc::now();
            self.repository.update(&job).await?;
        }
        if probe_candidates
            .first()
            .is_some_and(|first| first == &current_url)
        {
            next_candidate_index = 1;
        }
        let probe_result = loop {
            if expires_at.is_some_and(|expires| expires <= Utc::now()) {
                let refreshed = self
                    .refresh_job_url(
                        &mut job,
                        &mut current_url,
                        &mut expires_at,
                        UrlRefreshReason::Expired,
                        &mut refresh_attempts,
                        &config,
                    )
                    .await?;
                if refreshed {
                    self.repository.update(&job).await?;
                    continue;
                }
                if let Some(next) =
                    next_probe_candidate(&probe_candidates, &mut next_candidate_index, &current_url)
                {
                    current_url = next.clone();
                    job.request.url = next;
                    expires_at = None;
                    job.updated_at = Utc::now();
                    self.repository.update(&job).await?;
                    continue;
                }
                job.fail(
                    Utc::now(),
                    "URL_EXPIRED",
                    "download URL expired and could not be refreshed",
                );
                self.repository.update(&job).await?;
                return Ok(job);
            }
            let probe_request = self.probe_request(&current_url, explicit_protocol, &config);
            match self.probe.probe(&probe_request).await {
                Ok(result) => break result,
                Err(error) if error.is_url_refusal() => {
                    let reason = if matches!(error, DirectDownloadProbeError::UrlExpired(_)) {
                        UrlRefreshReason::Expired
                    } else {
                        UrlRefreshReason::Refused
                    };
                    if matches!(error, DirectDownloadProbeError::UrlExpired(_)) {
                        expires_at = Some(Utc::now());
                    }
                    let refreshed = self
                        .refresh_job_url(
                            &mut job,
                            &mut current_url,
                            &mut expires_at,
                            reason,
                            &mut refresh_attempts,
                            &config,
                        )
                        .await?;
                    if refreshed {
                        self.repository.update(&job).await?;
                        continue;
                    }
                    if let Some(next) = next_probe_candidate(
                        &probe_candidates,
                        &mut next_candidate_index,
                        &current_url,
                    ) {
                        current_url = next.clone();
                        job.request.url = next;
                        expires_at = None;
                        job.updated_at = Utc::now();
                        self.repository.update(&job).await?;
                        continue;
                    }
                    job.fail(Utc::now(), error.error_code(), error.to_string());
                    self.repository.update(&job).await?;
                    return Ok(job);
                }
                Err(error) => {
                    if let Some(next) = next_probe_candidate(
                        &probe_candidates,
                        &mut next_candidate_index,
                        &current_url,
                    ) {
                        current_url = next.clone();
                        job.request.url = next;
                        expires_at = None;
                        job.updated_at = Utc::now();
                        self.repository.update(&job).await?;
                        continue;
                    }
                    job.fail(Utc::now(), error.error_code(), error.to_string());
                    self.repository.update(&job).await?;
                    return Ok(job);
                }
            }
        };

        let resolved_protocol = if explicit_protocol.is_explicit() {
            explicit_protocol
        } else {
            probe_result.protocol
        };
        if !resolved_protocol.is_explicit() {
            job.fail(
                Utc::now(),
                "PROTOCOL_DETECTION_FAILED",
                "could not detect a supported FLV, HLS or DASH protocol",
            );
            self.repository.update(&job).await?;
            return Ok(job);
        }
        let engine = select_engine_kind(
            job.request.engine,
            config.kind,
            resolved_protocol,
            |engine| self.executor.supports(engine),
        );
        let Some(engine) = engine else {
            let unavailable = job.request.engine.unwrap_or(config.kind);
            job.resolved_protocol = Some(resolved_protocol);
            job.fail(
                Utc::now(),
                "DOWNLOAD_ENGINE_UNAVAILABLE",
                format!(
                    "no executor supports engine `{unavailable}` for protocol `{resolved_protocol}`"
                ),
            );
            self.repository.update(&job).await?;
            return Ok(job);
        };

        let extension = resolved_protocol.default_extension().to_string();
        let mut context = OutputTemplateContext {
            timestamp: Utc::now(),
            streamer: job
                .request
                .streamer
                .clone()
                .filter(|value| !value.trim().is_empty())
                .unwrap_or_else(|| "unknown".to_string()),
            title: job
                .request
                .title
                .clone()
                .filter(|value| !value.trim().is_empty())
                .unwrap_or_else(|| "untitled".to_string()),
            platform: job
                .request
                .platform
                .clone()
                .filter(|value| !value.trim().is_empty())
                .unwrap_or_else(|| "direct".to_string()),
            room_id: None,
            template: job.request.template.clone(),
            engine: Some(engine),
            protocol: Some(resolved_protocol),
            extension: Some(extension.clone()),
            sequence: Some(0),
            url: Some(probe_result.final_url.clone()),
            extra: job.request.metadata.clone(),
        };
        if context.title == "untitled"
            && let Some(title) = &probe_result.title
        {
            context.title = title.clone();
        }
        let rendered = match config.output.render(&context) {
            Ok(rendered) => rendered,
            Err(error) => {
                job.fail(Utc::now(), "OUTPUT_TEMPLATE_INVALID", error.to_string());
                self.repository.update(&job).await?;
                return Ok(job);
            }
        };
        let stem =
            strip_extension_case_insensitive(&rendered, &extension).unwrap_or(rendered.clone());
        let predicted_relative = format!("{stem}.{extension}");
        if let Err(error) = self.gate.prepare_output_path(&predicted_relative) {
            let now = Utc::now();
            job.fail(now, error.code(), error.to_string());
            self.repository.update(&job).await?;
            return Ok(job);
        }

        let now = Utc::now();
        job.resolved_protocol = Some(resolved_protocol);
        job.engine = Some(engine);
        job.mark_running(now, resolved_protocol, engine);
        self.repository.update(&job).await?;

        let cancel = CancellationToken::new();
        self.active.lock().await.insert(job.id, cancel.clone());
        let outcome = self
            .execute_attempts(
                &mut job,
                &config,
                engine,
                resolved_protocol,
                &stem,
                &extension,
                &mut current_url,
                &mut expires_at,
                &mut refresh_attempts,
                &cancel,
            )
            .await;
        self.active.lock().await.remove(&job.id);
        outcome?;
        self.repository.update(&job).await?;
        Ok(job)
    }

    #[allow(clippy::too_many_arguments)]
    async fn execute_attempts(
        &self,
        job: &mut DirectDownloadJob,
        config: &EngineConfig,
        engine: EngineKind,
        protocol: Protocol,
        stem: &str,
        extension: &str,
        current_url: &mut String,
        expires_at: &mut Option<DateTime<Utc>>,
        refresh_attempts: &mut u32,
        cancel: &CancellationToken,
    ) -> Result<(), DirectDownloadError> {
        let max_attempts = job.request.max_retries.saturating_add(1);
        let mut attempts_done = 0u32;
        loop {
            if cancel.is_cancelled() {
                job.cancel(Utc::now());
                return Ok(());
            }
            if attempts_done > 0 {
                job.attempts = job.attempts.saturating_add(1);
            }
            let task = DirectDownloadTask {
                job_id: job.id,
                url: current_url.clone(),
                protocol,
                engine,
                config: config.clone(),
                output_root: self.gate.root().to_path_buf(),
                relative_stem: stem.to_string(),
                extension: extension.to_string(),
                cancel: cancel.clone(),
            };
            let progress_state = Arc::new(Mutex::new(job.progress.clone()));
            let sink_state = Arc::clone(&progress_state);
            let progress_sink: DirectDownloadProgressSink = Arc::new(move |progress| {
                let mut guard = sink_state
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                guard.merge(&progress);
            });
            let mut future = Box::pin(self.executor.execute(task, progress_sink));
            let mut interval = tokio::time::interval(
                self.config
                    .progress_persist_interval
                    .max(Duration::from_millis(10)),
            );
            interval.set_missed_tick_behavior(MissedTickBehavior::Skip);
            let execution = loop {
                tokio::select! {
                    biased;
                    result = &mut future => break result,
                    _ = interval.tick() => {
                        let snapshot = progress_state
                            .lock()
                            .unwrap_or_else(|poisoned| poisoned.into_inner())
                            .clone();
                        job.set_progress(snapshot, Utc::now());
                        self.repository.update(job).await?;
                    }
                }
            };
            let snapshot = progress_state
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .clone();
            job.set_progress(snapshot.clone(), Utc::now());
            match execution {
                Ok(result) => {
                    let primary = result
                        .primary_path()
                        .map(|path| self.relative_display(path));
                    let mut final_progress = snapshot;
                    final_progress.bytes_downloaded =
                        final_progress.bytes_downloaded.max(result.bytes_written);
                    final_progress.segments_completed =
                        final_progress.segments_completed.max(result.segments);
                    job.complete(Utc::now(), primary, final_progress);
                    return Ok(());
                }
                Err(error) => {
                    attempts_done += 1;
                    if cancel.is_cancelled() || error.kind == DirectDownloadFailureKind::Cancelled {
                        job.cancel(Utc::now());
                        return Ok(());
                    }
                    if matches!(
                        error.kind,
                        DirectDownloadFailureKind::UrlExpired
                            | DirectDownloadFailureKind::UrlRefused
                    ) {
                        let reason = if error.kind == DirectDownloadFailureKind::UrlExpired {
                            UrlRefreshReason::Expired
                        } else {
                            UrlRefreshReason::Refused
                        };
                        let refreshed = self
                            .refresh_job_url(
                                job,
                                current_url,
                                expires_at,
                                reason,
                                refresh_attempts,
                                config,
                            )
                            .await?;
                        if refreshed {
                            attempts_done = 0;
                            self.repository.update(job).await?;
                            continue;
                        }
                        job.fail(Utc::now(), error.kind.error_code(), error.message);
                        return Ok(());
                    }
                    if error.retryable && attempts_done < max_attempts {
                        let backoff = self.retry_backoff(attempts_done);
                        self.repository.update(job).await?;
                        tokio::select! {
                            _ = cancel.cancelled() => {
                                job.cancel(Utc::now());
                                return Ok(());
                            }
                            _ = tokio::time::sleep(backoff) => {}
                        }
                        continue;
                    }
                    job.fail(Utc::now(), error.kind.error_code(), error.message);
                    return Ok(());
                }
            }
        }
    }

    fn retry_backoff(&self, attempt: u32) -> Duration {
        let shift = attempt.saturating_sub(1).min(8);
        let multiplier = 1u32 << shift;
        self.config
            .retry_backoff
            .saturating_mul(multiplier)
            .min(self.config.max_retry_backoff)
    }

    fn relative_display(&self, path: &Path) -> String {
        path.strip_prefix(self.gate.root())
            .unwrap_or(path)
            .to_string_lossy()
            .replace('\\', "/")
    }

    async fn effective_config(
        &self,
        request: &DirectDownloadRequest,
    ) -> Result<EngineConfig, DirectDownloadError> {
        let mut config = if let Some(inline) = request.engine_config.clone() {
            inline
        } else if let Some(service) = &self.engine_config_service {
            let query = EngineQuery {
                platform: request.platform.clone(),
                template: request.template.clone(),
                direct_download: true,
                room_id: None,
            };
            match service.resolve(&query).await {
                Ok(resolved) => resolved,
                Err(error) => {
                    tracing::warn!(
                        %error,
                        "failed to resolve persisted engine configuration for direct download; using default"
                    );
                    self.config.default_engine.clone()
                }
            }
        } else {
            self.config.default_engine.clone()
        };
        if request.protocol.is_explicit() {
            config.protocol = request.protocol;
        }
        if let Some(engine) = request.engine {
            config.kind = engine;
        }
        for (name, value) in &request.headers {
            config.http.headers.insert(name.clone(), value.clone());
        }
        if request.cookies.is_some() {
            config.http.cookies = request.cookies.clone();
        }
        if let Some(proxy) = &request.proxy {
            config.http.proxy = Some(proxy.clone());
        }
        if let Some(raw_mode) = request.raw_mode {
            config.raw_mode = raw_mode;
        }
        if let Some(split) = &request.split {
            config.split = split.clone();
        }
        if let Some(template) = &request.output_template {
            config.output.template = template.clone();
        }
        for alternate in &request.alternate_urls {
            let alternate = alternate.trim();
            if !alternate.is_empty()
                && !config.cdn.candidate_urls.iter().any(|url| url == alternate)
            {
                config.cdn.candidate_urls.push(alternate.to_string());
            }
        }
        config.validate()?;
        Ok(config)
    }

    fn probe_request(
        &self,
        url: &str,
        explicit_protocol: Protocol,
        config: &EngineConfig,
    ) -> DirectDownloadProbeRequest {
        let timeout_secs = if config.http.timeout_secs > 0 {
            config.http.timeout_secs
        } else {
            config
                .http
                .connect_timeout_secs
                .max(config.http.read_timeout_secs)
                .max(1)
        };
        DirectDownloadProbeRequest {
            url: url.to_string(),
            protocol: explicit_protocol,
            headers: config.http.headers.clone(),
            cookies: config.http.cookies.clone(),
            proxy: config.http.proxy.clone(),
            use_system_proxy: config.http.use_system_proxy,
            user_agent: config.http.user_agent.clone(),
            timeout_secs,
            connect_timeout_secs: config.http.connect_timeout_secs,
            read_timeout_secs: config.http.read_timeout_secs,
            follow_redirects: config.http.follow_redirects,
        }
    }

    #[allow(clippy::too_many_arguments)]
    async fn refresh_job_url(
        &self,
        job: &mut DirectDownloadJob,
        current_url: &mut String,
        expires_at: &mut Option<DateTime<Utc>>,
        reason: UrlRefreshReason,
        refresh_attempts: &mut u32,
        config: &EngineConfig,
    ) -> Result<bool, DirectDownloadError> {
        let max_refresh = if config.url_refresh.enabled || self.refresher.is_some() {
            config.url_refresh.max_attempts.max(1)
        } else {
            // A configured static refresh URL is still honored when the main
            // URL-refresh feature flag is disabled.
            u32::from(job.request.refresh_url.is_some())
        };
        if *refresh_attempts >= max_refresh {
            return Ok(false);
        }
        let refreshed = if let Some(refresher) = &self.refresher {
            refresher.refresh(current_url, reason).await.ok()
        } else {
            job.request
                .refresh_url
                .clone()
                .filter(|url| !url.trim().is_empty())
                .map(|url| RefreshedDownloadUrl {
                    url,
                    expires_at: None,
                })
        };
        let Some(refreshed) = refreshed else {
            return Ok(false);
        };
        let Ok(parsed) = Url::parse(refreshed.url.trim()) else {
            return Ok(false);
        };
        if !matches!(parsed.scheme(), "http" | "https") || parsed.host_str().is_none() {
            return Ok(false);
        }
        *refresh_attempts = refresh_attempts.saturating_add(1);
        *current_url = refreshed.url.trim().to_string();
        *expires_at = refreshed.expires_at;
        job.request.url = current_url.clone();
        job.request.expires_at = *expires_at;
        job.updated_at = Utc::now();
        Ok(true)
    }
}

fn next_probe_candidate(
    candidates: &[String],
    next_index: &mut usize,
    current_url: &str,
) -> Option<String> {
    while *next_index < candidates.len() {
        let candidate = candidates[*next_index].clone();
        *next_index += 1;
        if candidate != current_url {
            return Some(candidate);
        }
    }
    None
}

fn strip_extension_case_insensitive(path: &str, extension: &str) -> Option<String> {
    let suffix = format!(".{extension}");
    if path.len() <= suffix.len() {
        return None;
    }
    let split = path.len() - suffix.len();
    if !path.is_char_boundary(split) {
        return None;
    }
    if path[split..].eq_ignore_ascii_case(&suffix) {
        Some(path[..split].to_string())
    } else {
        None
    }
}

/// Build a `DirectDownloadRequest` with common fields filled in.
pub fn build_direct_download_request(
    url: impl Into<String>,
    streamer: impl Into<String>,
    title: impl Into<String>,
    platform: impl Into<String>,
) -> DirectDownloadRequest {
    DirectDownloadRequest {
        url: url.into(),
        streamer: Some(streamer.into()),
        title: Some(title.into()),
        platform: Some(platform.into()),
        ..DirectDownloadRequest::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use insight_domain::engine::{EngineConfigRecord, EngineConfigRepository, EngineScope};
    use insight_domain::ports::RepositoryError;

    #[derive(Default)]
    struct FakeDirectRepository {
        jobs: Mutex<Vec<DirectDownloadJob>>,
    }

    #[async_trait]
    impl DirectDownloadRepository for FakeDirectRepository {
        async fn insert(&self, job: &DirectDownloadJob) -> Result<(), RepositoryError> {
            self.jobs.lock().unwrap().push(job.clone());
            Ok(())
        }
        async fn update(&self, job: &DirectDownloadJob) -> Result<bool, RepositoryError> {
            let mut jobs = self.jobs.lock().unwrap();
            let Some(existing) = jobs.iter_mut().find(|item| item.id == job.id) else {
                return Ok(false);
            };
            *existing = job.clone();
            Ok(true)
        }
        async fn find(&self, id: Uuid) -> Result<Option<DirectDownloadJob>, RepositoryError> {
            Ok(self
                .jobs
                .lock()
                .unwrap()
                .iter()
                .find(|item| item.id == id)
                .cloned())
        }
        async fn list(
            &self,
            limit: u32,
            offset: u64,
        ) -> Result<Vec<DirectDownloadJob>, RepositoryError> {
            Ok(self
                .jobs
                .lock()
                .unwrap()
                .iter()
                .rev()
                .skip(offset as usize)
                .take(limit as usize)
                .cloned()
                .collect())
        }
        async fn list_queued(&self, limit: u32) -> Result<Vec<DirectDownloadJob>, RepositoryError> {
            Ok(self
                .jobs
                .lock()
                .unwrap()
                .iter()
                .filter(|job| job.status == DirectDownloadStatus::Queued)
                .take(limit as usize)
                .cloned()
                .collect())
        }
        async fn count(&self) -> Result<u64, RepositoryError> {
            Ok(self.jobs.lock().unwrap().len() as u64)
        }
    }

    struct FakeProbe {
        results: Mutex<Vec<Result<DirectDownloadProbeResult, DirectDownloadProbeError>>>,
        requests: Mutex<Vec<DirectDownloadProbeRequest>>,
    }

    impl FakeProbe {
        fn new(results: Vec<Result<DirectDownloadProbeResult, DirectDownloadProbeError>>) -> Self {
            Self {
                results: Mutex::new(results.into_iter().rev().collect()),
                requests: Mutex::new(Vec::new()),
            }
        }
    }

    #[async_trait]
    impl DirectDownloadProbe for FakeProbe {
        async fn probe(
            &self,
            request: &DirectDownloadProbeRequest,
        ) -> Result<DirectDownloadProbeResult, DirectDownloadProbeError> {
            self.requests.lock().unwrap().push(request.clone());
            self.results
                .lock()
                .unwrap()
                .pop()
                .unwrap_or(Err(DirectDownloadProbeError::UnknownProtocol))
        }
    }

    struct FakeRefresh {
        urls: Mutex<Vec<RefreshedDownloadUrl>>,
    }

    #[async_trait]
    impl DirectUrlRefresher for FakeRefresh {
        async fn refresh(
            &self,
            _current_url: &str,
            _reason: UrlRefreshReason,
        ) -> Result<RefreshedDownloadUrl, String> {
            self.urls
                .lock()
                .unwrap()
                .pop()
                .ok_or_else(|| "no refresh".to_string())
        }
    }

    #[derive(Default)]
    struct FakeExecutor {
        supports: Vec<EngineKind>,
        results: Mutex<Vec<Result<DirectDownloadResult, DirectDownloadExecutionError>>>,
        tasks: Mutex<Vec<DirectDownloadTask>>,
    }

    impl FakeExecutor {
        fn with_results(
            supports: Vec<EngineKind>,
            results: Vec<Result<DirectDownloadResult, DirectDownloadExecutionError>>,
        ) -> Self {
            Self {
                supports,
                results: Mutex::new(results.into_iter().rev().collect()),
                tasks: Mutex::new(Vec::new()),
            }
        }
    }

    #[async_trait]
    impl DirectDownloadExecutor for FakeExecutor {
        fn supports(&self, engine: EngineKind) -> bool {
            self.supports.contains(&engine)
        }

        async fn execute(
            &self,
            task: DirectDownloadTask,
            progress: DirectDownloadProgressSink,
        ) -> Result<DirectDownloadResult, DirectDownloadExecutionError> {
            self.tasks.lock().unwrap().push(task.clone());
            progress(DirectDownloadProgress {
                bytes_downloaded: 50,
                total_bytes: Some(100),
                segments_completed: 1,
                segments_total: Some(2),
                bytes_per_second: None,
            });
            self.results
                .lock()
                .unwrap()
                .pop()
                .unwrap_or_else(|| Ok(DirectDownloadResult::default()))
        }
    }

    fn output_root(label: &str) -> PathBuf {
        std::env::temp_dir().join(format!("insight-direct-{label}-{}", Uuid::now_v7()))
    }

    fn service_config(root: PathBuf) -> DirectDownloadServiceConfig {
        let mut config = DirectDownloadServiceConfig::new(root, EngineConfig::default());
        config.retry_backoff = Duration::from_millis(1);
        config.max_retry_backoff = Duration::from_millis(5);
        config.progress_persist_interval = Duration::from_millis(10);
        config
    }

    fn probe_flv(url: &str) -> DirectDownloadProbeResult {
        DirectDownloadProbeResult {
            protocol: Protocol::Flv,
            final_url: url.to_string(),
            content_type: Some("video/x-flv".into()),
            content_length: Some(1024),
            title: None,
        }
    }

    #[tokio::test]
    async fn enqueues_probes_selects_engine_and_writes_templated_output() {
        let root = output_root("full");
        let repository = Arc::new(FakeDirectRepository::default());
        let probe = Arc::new(FakeProbe::new(vec![Ok(probe_flv(
            "https://cdn.example/live/abc.flv",
        ))]));
        let executor = Arc::new(FakeExecutor::with_results(
            vec![EngineKind::Mesio, EngineKind::Ffmpeg],
            vec![Ok(DirectDownloadResult {
                output_paths: vec![root.join("douyin/alice/My_Stream.flv")],
                bytes_written: 100,
                segments: 1,
            })],
        ));
        let service = DirectDownloadService::new(
            repository.clone(),
            probe.clone(),
            executor.clone(),
            service_config(root.clone()),
        );
        let mut request = build_direct_download_request(
            "https://cdn.example/live/abc.flv",
            "alice",
            "My Stream",
            "douyin",
        );
        request.output_template = Some("{platform}/{streamer}/{title}.{ext}".into());
        request.headers.insert("X-Test".into(), "1".into());
        request.cookies = Some("a=b".into());
        request.proxy = Some("http://127.0.0.1:8080".into());
        request.raw_mode = Some(true);
        request.engine = Some(EngineKind::Ffmpeg);

        let job = service.enqueue(request).await.unwrap();
        assert_eq!(job.status, DirectDownloadStatus::Queued);
        let done = service.run_job(job.id).await.unwrap();
        assert_eq!(
            done.status,
            DirectDownloadStatus::Completed,
            "{:?}",
            done.error
        );
        assert_eq!(done.resolved_protocol, Some(Protocol::Flv));
        assert_eq!(done.engine, Some(EngineKind::Ffmpeg));
        assert_eq!(done.attempts, 1);
        assert_eq!(
            done.output_path.as_deref(),
            Some("douyin/alice/My_Stream.flv")
        );
        assert_eq!(done.progress.bytes_downloaded, 100);
        assert_eq!(done.progress.total_bytes, Some(100));
        assert_eq!(done.progress.fraction(), Some(1.0));

        let tasks = executor.tasks.lock().unwrap();
        assert_eq!(tasks.len(), 1);
        assert_eq!(tasks[0].engine, EngineKind::Ffmpeg);
        assert_eq!(tasks[0].relative_stem, "douyin/alice/My_Stream");
        assert_eq!(
            tasks[0]
                .config
                .http
                .headers
                .get("X-Test")
                .map(String::as_str),
            Some("1")
        );
        assert!(tasks[0].config.raw_mode);
        let probe_requests = probe.requests.lock().unwrap();
        assert_eq!(
            probe_requests[0].headers.get("X-Test").map(String::as_str),
            Some("1")
        );
        assert_eq!(
            probe_requests[0].proxy.as_deref(),
            Some("http://127.0.0.1:8080")
        );
        assert!(root.join("douyin/alice").is_dir());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[tokio::test]
    async fn refreshes_refused_url_then_retries_retryable_failure() {
        let root = output_root("refresh");
        let repository = Arc::new(FakeDirectRepository::default());
        let probe = Arc::new(FakeProbe::new(vec![
            Err(DirectDownloadProbeError::UrlRefused(403)),
            Ok(probe_flv("https://cdn.example/fresh.flv")),
        ]));
        let refresher = Arc::new(FakeRefresh {
            urls: Mutex::new(vec![RefreshedDownloadUrl {
                url: "https://cdn.example/fresh.flv".into(),
                expires_at: None,
            }]),
        });
        let executor = Arc::new(FakeExecutor::with_results(
            vec![EngineKind::Mesio],
            vec![
                Err(DirectDownloadExecutionError::new(
                    DirectDownloadFailureKind::Network,
                    "temporary network error",
                )),
                Ok(DirectDownloadResult {
                    output_paths: vec![root.join("direct/untitled.ts")],
                    bytes_written: 10,
                    segments: 1,
                }),
            ],
        ));
        let mut config = service_config(root.clone());
        config.default_engine.url_refresh.enabled = true;
        config.default_engine.url_refresh.max_attempts = 2;
        let service = DirectDownloadService::new(repository.clone(), probe, executor, config)
            .with_refresher(refresher);
        let mut request = build_direct_download_request(
            "https://cdn.example/expired.flv",
            "alice",
            "stream",
            "douyin",
        );
        request.output_template = Some("{platform}/{title}.{ext}".into());
        request.max_retries = 1;
        let job = service.enqueue(request).await.unwrap();
        let done = service.run_job(job.id).await.unwrap();
        assert_eq!(
            done.status,
            DirectDownloadStatus::Completed,
            "{:?}",
            done.error
        );
        assert_eq!(done.request.url, "https://cdn.example/fresh.flv");
        assert_eq!(done.attempts, 2);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[tokio::test]
    async fn alternates_fail_over_when_primary_probe_fails() {
        let root = output_root("alternate");
        let repository = Arc::new(FakeDirectRepository::default());
        let probe = Arc::new(FakeProbe::new(vec![
            Err(DirectDownloadProbeError::HttpStatus(404)),
            Ok(probe_flv("https://alt.example/live/abc.flv")),
        ]));
        let executor = Arc::new(FakeExecutor::with_results(
            vec![EngineKind::Mesio],
            vec![Ok(DirectDownloadResult {
                output_paths: vec![root.join("direct/stream.flv")],
                bytes_written: 10,
                segments: 1,
            })],
        ));
        let service =
            DirectDownloadService::new(repository, probe, executor, service_config(root.clone()));
        let mut request = build_direct_download_request(
            "https://primary.example/live/abc.flv",
            "alice",
            "stream",
            "douyin",
        );
        request.output_template = Some("{platform}/{title}.{ext}".into());
        request.alternate_urls = vec!["https://alt.example/live/abc.flv".into()];
        let job = service.enqueue(request).await.unwrap();
        let done = service.run_job(job.id).await.unwrap();
        assert_eq!(
            done.status,
            DirectDownloadStatus::Completed,
            "{:?}",
            done.error
        );
        assert_eq!(done.request.url, "https://alt.example/live/abc.flv");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[tokio::test]
    async fn probe_failure_and_disk_gate_failures_are_persisted() {
        let root = output_root("failure");
        let repository = Arc::new(FakeDirectRepository::default());
        let probe = Arc::new(FakeProbe::new(vec![Err(
            DirectDownloadProbeError::HttpStatus(404),
        )]));
        let executor = Arc::new(FakeExecutor::with_results(vec![EngineKind::Mesio], vec![]));
        let service = DirectDownloadService::new(
            repository.clone(),
            probe.clone(),
            executor.clone(),
            service_config(root.clone()),
        );
        let job = service
            .enqueue(build_direct_download_request(
                "https://cdn.example/live/missing.m3u8",
                "alice",
                "stream",
                "douyin",
            ))
            .await
            .unwrap();
        let failed = service.run_job(job.id).await.unwrap();
        assert_eq!(failed.status, DirectDownloadStatus::Failed);
        assert_eq!(failed.error_code.as_deref(), Some("PROBE_HTTP_ERROR"));

        // Output root exists as a regular file -> gate failure persisted on job.
        let blocked_root = output_root("blocked");
        std::fs::write(&blocked_root, b"file").unwrap();
        let repository = Arc::new(FakeDirectRepository::default());
        let probe = Arc::new(FakeProbe::new(vec![Ok(probe_flv(
            "https://cdn.example/live/abc.flv",
        ))]));
        let service = DirectDownloadService::new(
            repository,
            probe,
            Arc::new(FakeExecutor::with_results(vec![EngineKind::Mesio], vec![])),
            service_config(blocked_root.clone()),
        );
        let job = service
            .enqueue(build_direct_download_request(
                "https://cdn.example/live/abc.flv",
                "alice",
                "stream",
                "douyin",
            ))
            .await
            .unwrap();
        let failed = service.run_job(job.id).await.unwrap();
        assert_eq!(failed.status, DirectDownloadStatus::Failed);
        assert!(failed.error_code.is_some());
        let _ = std::fs::remove_file(&blocked_root);
    }

    #[tokio::test]
    async fn enqueue_validation_cancel_retry_and_engine_selection() {
        let root = output_root("misc");
        let repository = Arc::new(FakeDirectRepository::default());
        let probe = Arc::new(FakeProbe::new(vec![]));
        let executor = Arc::new(FakeExecutor::with_results(vec![EngineKind::Mesio], vec![]));
        let service =
            DirectDownloadService::new(repository, probe, executor, service_config(root.clone()));
        assert!(matches!(
            service
                .enqueue(DirectDownloadRequest::new("ftp://example.com/a.flv"))
                .await,
            Err(DirectDownloadError::InvalidUrl(_) | DirectDownloadError::Validation(_))
        ));
        let job = service
            .enqueue(build_direct_download_request(
                "https://cdn.example/live/abc.flv",
                "alice",
                "stream",
                "douyin",
            ))
            .await
            .unwrap();
        let cancelled = service.cancel(job.id).await.unwrap();
        assert_eq!(cancelled.status, DirectDownloadStatus::Cancelled);
        let retried = service.retry_job(job.id).await.unwrap();
        assert_eq!(retried.status, DirectDownloadStatus::Queued);

        assert_eq!(
            select_engine_kind(None, EngineKind::Ffmpeg, Protocol::Dash, |_| true),
            Some(EngineKind::Ffmpeg)
        );
        assert_eq!(
            select_engine_kind(
                Some(EngineKind::Ffmpeg),
                EngineKind::Mesio,
                Protocol::Flv,
                |engine| { engine == EngineKind::Mesio }
            ),
            None
        );
        assert_eq!(
            select_engine_kind(None, EngineKind::Ffmpeg, Protocol::Flv, |engine| {
                engine == EngineKind::Mesio
            }),
            Some(EngineKind::Mesio)
        );
        assert_eq!(
            select_engine_kind(None, EngineKind::Ffmpeg, Protocol::Flv, |_| false),
            None
        );
    }

    #[derive(Default)]
    struct FakeEngineConfigRepository {
        records: Mutex<Vec<EngineConfigRecord>>,
        fail: Mutex<bool>,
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
            if *self.fail.lock().unwrap() {
                return Err(RepositoryError::Unavailable(Box::new(
                    std::io::Error::other("simulated engine config failure"),
                )));
            }
            Ok(self.records.lock().unwrap().clone())
        }
    }

    #[tokio::test]
    async fn effective_config_resolves_persisted_profile_and_inline_replaces_it() {
        let root = output_root("engine-config");
        let repository = Arc::new(FakeDirectRepository::default());
        let probe = Arc::new(FakeProbe::new(vec![]));
        let executor = Arc::new(FakeExecutor::with_results(vec![EngineKind::Mesio], vec![]));
        let engine_repository = Arc::new(FakeEngineConfigRepository::default());
        let mut persisted = EngineConfig {
            kind: EngineKind::Ffmpeg,
            raw_mode: true,
            ..EngineConfig::default()
        };
        persisted.split.max_file_size_bytes = 321;
        engine_repository
            .records
            .lock()
            .unwrap()
            .push(EngineConfigRecord::new(
                "direct",
                EngineScope::DirectDownload,
                persisted.clone(),
                Utc::now(),
            ));
        let service =
            DirectDownloadService::new(repository, probe, executor, service_config(root.clone()))
                .with_engine_config_service(Arc::new(EngineConfigService::new(engine_repository)));
        let request = build_direct_download_request(
            "https://cdn.example/live/abc.flv",
            "alice",
            "stream",
            "douyin",
        );
        let effective = service.effective_config(&request).await.unwrap();
        assert_eq!(effective, persisted);

        let inline = EngineConfig {
            kind: EngineKind::Mesio,
            ..EngineConfig::default()
        };
        let mut request = request;
        request.engine_config = Some(inline.clone());
        let effective = service.effective_config(&request).await.unwrap();
        assert_eq!(effective.kind, EngineKind::Mesio);
        assert!(!effective.raw_mode);
        assert_eq!(effective.split.max_file_size_bytes, 0);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[tokio::test]
    async fn effective_config_falls_back_to_default_when_resolution_fails() {
        let root = output_root("engine-config-fallback");
        let repository = Arc::new(FakeDirectRepository::default());
        let probe = Arc::new(FakeProbe::new(vec![]));
        let executor = Arc::new(FakeExecutor::with_results(vec![EngineKind::Mesio], vec![]));
        let engine_repository = Arc::new(FakeEngineConfigRepository::default());
        *engine_repository.fail.lock().unwrap() = true;
        let default_engine = EngineConfig {
            raw_mode: true,
            split: insight_domain::engine::SplitSettings {
                max_file_size_bytes: 55,
                ..Default::default()
            },
            ..EngineConfig::default()
        };
        let mut config = DirectDownloadServiceConfig::new(root.clone(), default_engine.clone());
        config.retry_backoff = Duration::from_millis(1);
        config.max_retry_backoff = Duration::from_millis(5);
        config.progress_persist_interval = Duration::from_millis(10);
        let service = DirectDownloadService::new(repository.clone(), probe, executor, config)
            .with_engine_config_service(Arc::new(EngineConfigService::new(engine_repository)));
        let request = build_direct_download_request(
            "https://cdn.example/live/abc.flv",
            "alice",
            "stream",
            "douyin",
        );
        let effective = service.effective_config(&request).await.unwrap();
        assert_eq!(effective, default_engine);
        let job = service.enqueue(request).await.unwrap();
        assert_eq!(job.status, DirectDownloadStatus::Queued);
        assert_eq!(repository.jobs.lock().unwrap().len(), 1);
        let _ = std::fs::remove_dir_all(&root);
    }
}
