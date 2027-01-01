//! Direct download request, job, progress model and repository port.

use std::collections::BTreeMap;
use std::fmt;
use std::str::FromStr;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::ports::RepositoryError;

use super::config::{
    EngineConfig, EngineConfigError, EngineKind, Protocol, is_valid_header_name,
    is_valid_header_value,
};
use super::template::validate_output_template;

/// Lifecycle status of a direct download job.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum DirectDownloadStatus {
    /// Queued and waiting for a worker.
    #[default]
    Queued,
    /// Probing the URL/content to resolve protocol and availability.
    Probing,
    /// Downloading media into the output path.
    Running,
    /// Completed successfully.
    Completed,
    /// Failed with a stored error code.
    Failed,
    /// Cancelled by the caller.
    Cancelled,
}

impl DirectDownloadStatus {
    /// Stable identifier stored in PostgreSQL.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Queued => "queued",
            Self::Probing => "probing",
            Self::Running => "running",
            Self::Completed => "completed",
            Self::Failed => "failed",
            Self::Cancelled => "cancelled",
        }
    }

    /// Whether the job is in a terminal state.
    pub const fn is_terminal(self) -> bool {
        matches!(self, Self::Completed | Self::Failed | Self::Cancelled)
    }

    /// Whether the job is ready to be claimed.
    pub const fn is_queued(self) -> bool {
        matches!(self, Self::Queued)
    }
}

impl fmt::Display for DirectDownloadStatus {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

impl FromStr for DirectDownloadStatus {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value.trim().to_ascii_lowercase().as_str() {
            "queued" | "pending" => Ok(Self::Queued),
            "probing" => Ok(Self::Probing),
            "running" => Ok(Self::Running),
            "completed" => Ok(Self::Completed),
            "failed" => Ok(Self::Failed),
            "cancelled" | "canceled" => Ok(Self::Cancelled),
            other => Err(format!("unknown direct download status: {other}")),
        }
    }
}

/// Progress snapshot of a direct download job.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DirectDownloadProgress {
    /// Bytes downloaded so far.
    pub bytes_downloaded: u64,
    /// Total bytes expected when known (e.g. Content-Length / VOD).
    pub total_bytes: Option<u64>,
    /// Completed media segments/items.
    pub segments_completed: u64,
    /// Expected media segments when known.
    pub segments_total: Option<u64>,
    /// Current throughput estimate in bytes per second, when known.
    pub bytes_per_second: Option<u64>,
}

impl DirectDownloadProgress {
    /// Fraction complete in `0.0..=1.0` when the total size is known.
    pub fn fraction(&self) -> Option<f64> {
        let total = self.total_bytes?;
        if total == 0 {
            return Some(1.0);
        }
        Some((self.bytes_downloaded as f64 / total as f64).clamp(0.0, 1.0))
    }

    /// Percentage complete when the total size is known.
    pub fn percent(&self) -> Option<f64> {
        self.fraction().map(|fraction| fraction * 100.0)
    }

    /// Merge a newer snapshot without allowing counters to go backwards unless
    /// the newer snapshot explicitly has a higher value.
    pub fn merge(&mut self, newer: &Self) {
        self.bytes_downloaded = self.bytes_downloaded.max(newer.bytes_downloaded);
        if let Some(total) = newer.total_bytes {
            self.total_bytes = Some(self.total_bytes.map_or(total, |old| old.max(total)));
        }
        self.segments_completed = self.segments_completed.max(newer.segments_completed);
        if let Some(total) = newer.segments_total {
            self.segments_total = Some(self.segments_total.map_or(total, |old| old.max(total)));
        }
        if let Some(speed) = newer.bytes_per_second {
            self.bytes_per_second = Some(speed);
        }
    }

    /// Update byte counters from a download event.
    pub fn record_bytes(&mut self, downloaded: u64, total: Option<u64>) {
        self.bytes_downloaded = self.bytes_downloaded.max(downloaded);
        if let Some(total) = total {
            self.total_bytes = Some(total);
        }
    }
}

/// Input accepted to enqueue a direct FLV/HLS/DASH download.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct DirectDownloadRequest {
    /// Primary HTTP(S) media URL.
    pub url: String,
    /// Explicit protocol or `Auto` to sniff.
    pub protocol: Protocol,
    /// Optional explicit engine; otherwise resolved from configuration.
    pub engine: Option<EngineKind>,
    /// Optional inline engine configuration overriding the service default.
    pub engine_config: Option<EngineConfig>,
    /// Optional alternate CDN URLs for failover.
    pub alternate_urls: Vec<String>,
    /// Optional fallback URL returned when the primary URL expires.
    pub refresh_url: Option<String>,
    /// Streamer name used by output templates.
    pub streamer: Option<String>,
    /// Stream title used by output templates.
    pub title: Option<String>,
    /// Platform label used by output templates.
    pub platform: Option<String>,
    /// Naming template identifier used by engine selection and templates.
    pub template: Option<String>,
    /// Inline output path template override.
    pub output_template: Option<String>,
    /// Extra request headers (override engine config headers).
    pub headers: BTreeMap<String, String>,
    /// Cookie header override.
    pub cookies: Option<String>,
    /// Explicit proxy URL override.
    pub proxy: Option<String>,
    /// Raw mode override.
    pub raw_mode: Option<bool>,
    /// Split settings override.
    pub split: Option<super::config::SplitSettings>,
    /// Known URL expiry time.
    pub expires_at: Option<DateTime<Utc>>,
    /// Maximum retry attempts after a retryable failure (0 means one attempt).
    pub max_retries: u32,
    /// Arbitrary template metadata.
    pub metadata: BTreeMap<String, String>,
}

impl Default for DirectDownloadRequest {
    fn default() -> Self {
        Self {
            url: String::new(),
            protocol: Protocol::Auto,
            engine: None,
            engine_config: None,
            alternate_urls: Vec::new(),
            refresh_url: None,
            streamer: None,
            title: None,
            platform: None,
            template: None,
            output_template: None,
            headers: BTreeMap::new(),
            cookies: None,
            proxy: None,
            raw_mode: None,
            split: None,
            expires_at: None,
            max_retries: 2,
            metadata: BTreeMap::new(),
        }
    }
}

impl DirectDownloadRequest {
    /// Create a request for an HTTP(S) URL with all defaults.
    pub fn new(url: impl Into<String>) -> Self {
        Self {
            url: url.into(),
            ..Self::default()
        }
    }

    /// Validate URL shape, headers, template and inline engine configuration.
    pub fn validate(&self) -> Result<(), EngineConfigError> {
        validate_http_url("url", &self.url)?;
        for url in &self.alternate_urls {
            validate_http_url("alternate_urls", url)?;
        }
        if let Some(url) = &self.refresh_url
            && !url.trim().is_empty()
        {
            validate_http_url("refresh_url", url)?;
        }
        for (name, value) in &self.headers {
            if !is_valid_header_name(name) || !is_valid_header_value(value) {
                return Err(EngineConfigError::InvalidField {
                    field: "headers".to_string(),
                    reason: format!("invalid HTTP header `{name}`"),
                });
            }
        }
        if let Some(cookies) = &self.cookies
            && !is_valid_header_value(cookies)
        {
            return Err(EngineConfigError::InvalidField {
                field: "cookies".to_string(),
                reason: "cookie value contains control characters".to_string(),
            });
        }
        if let Some(proxy) = &self.proxy {
            let proxy = proxy.trim();
            if proxy.is_empty()
                || proxy
                    .chars()
                    .any(|ch| ch.is_control() || ch.is_whitespace())
            {
                return Err(EngineConfigError::InvalidField {
                    field: "proxy".to_string(),
                    reason: "proxy URL must be non-empty without whitespace".to_string(),
                });
            }
        }
        if let Some(template) = &self.output_template {
            validate_output_template(template)?;
        }
        if let Some(config) = &self.engine_config {
            config.validate()?;
        }
        for key in self.metadata.keys() {
            if key.trim().is_empty() || key.chars().any(|ch| ch.is_control()) {
                return Err(EngineConfigError::InvalidField {
                    field: "metadata".to_string(),
                    reason: "metadata keys must be non-empty".to_string(),
                });
            }
        }
        if self.max_retries > 100 {
            return Err(EngineConfigError::InvalidField {
                field: "max_retries".to_string(),
                reason: "must be at most 100".to_string(),
            });
        }
        Ok(())
    }
}

fn validate_http_url(field: &str, value: &str) -> Result<(), EngineConfigError> {
    let trimmed = value.trim();
    if !(trimmed.starts_with("http://") || trimmed.starts_with("https://"))
        || trimmed
            .chars()
            .any(|ch| ch.is_control() || ch.is_whitespace())
        || trimmed.len() <= "https://".len()
    {
        return Err(EngineConfigError::InvalidField {
            field: field.to_string(),
            reason: "must be a non-empty http(s) URL without whitespace".to_string(),
        });
    }
    Ok(())
}

/// Persisted direct download job.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DirectDownloadJob {
    /// Job identifier.
    pub id: Uuid,
    /// Original request.
    pub request: DirectDownloadRequest,
    /// Current lifecycle status.
    pub status: DirectDownloadStatus,
    /// Resolved protocol after probing.
    pub resolved_protocol: Option<Protocol>,
    /// Selected engine.
    pub engine: Option<EngineKind>,
    /// Latest progress snapshot.
    pub progress: DirectDownloadProgress,
    /// Primary output path relative to the output root when available.
    pub output_path: Option<String>,
    /// Number of execution attempts made.
    pub attempts: u32,
    /// Stable error code on failure.
    pub error_code: Option<String>,
    /// Short failure description without secrets.
    pub error: Option<String>,
    /// Creation time.
    pub created_at: DateTime<Utc>,
    /// When probing/execution started.
    pub started_at: Option<DateTime<Utc>>,
    /// When the job reached a terminal status.
    pub finished_at: Option<DateTime<Utc>>,
    /// Last mutation time.
    pub updated_at: DateTime<Utc>,
}

impl DirectDownloadJob {
    /// Create a queued job for a request.
    pub fn new(request: DirectDownloadRequest, now: DateTime<Utc>) -> Self {
        Self {
            id: Uuid::now_v7(),
            request,
            status: DirectDownloadStatus::Queued,
            resolved_protocol: None,
            engine: None,
            progress: DirectDownloadProgress::default(),
            output_path: None,
            attempts: 0,
            error_code: None,
            error: None,
            created_at: now,
            started_at: None,
            finished_at: None,
            updated_at: now,
        }
    }

    /// Whether the job no longer accepts state transitions.
    pub const fn is_terminal(&self) -> bool {
        self.status.is_terminal()
    }

    /// Transition to probing.
    pub fn mark_probing(&mut self, now: DateTime<Utc>) {
        if !self.is_terminal() {
            self.status = DirectDownloadStatus::Probing;
            self.started_at = Some(self.started_at.unwrap_or(now));
            self.updated_at = now;
        }
    }

    /// Transition to running.
    pub fn mark_running(&mut self, now: DateTime<Utc>, protocol: Protocol, engine: EngineKind) {
        if !self.is_terminal() {
            self.status = DirectDownloadStatus::Running;
            self.resolved_protocol = Some(protocol);
            self.engine = Some(engine);
            self.attempts = self.attempts.saturating_add(1);
            self.started_at = Some(self.started_at.unwrap_or(now));
            self.updated_at = now;
            self.error = None;
            self.error_code = None;
        }
    }

    /// Store a progress snapshot.
    pub fn set_progress(&mut self, progress: DirectDownloadProgress, now: DateTime<Utc>) {
        if !self.is_terminal() {
            self.progress.merge(&progress);
            self.updated_at = now;
        }
    }

    /// Mark the job completed with its output path.
    pub fn complete(
        &mut self,
        now: DateTime<Utc>,
        output_path: Option<String>,
        progress: DirectDownloadProgress,
    ) {
        if !self.is_terminal() {
            self.status = DirectDownloadStatus::Completed;
            self.output_path = output_path;
            self.progress.merge(&progress);
            self.progress.bytes_per_second = None;
            self.error_code = None;
            self.error = None;
            self.finished_at = Some(now);
            self.updated_at = now;
        }
    }

    /// Mark the job failed.
    pub fn fail(
        &mut self,
        now: DateTime<Utc>,
        code: impl Into<String>,
        message: impl Into<String>,
    ) {
        if !self.is_terminal() {
            self.status = DirectDownloadStatus::Failed;
            self.error_code = Some(code.into());
            self.error = Some(message.into());
            self.progress.bytes_per_second = None;
            self.finished_at = Some(now);
            self.updated_at = now;
        }
    }

    /// Mark the job cancelled.
    pub fn cancel(&mut self, now: DateTime<Utc>) {
        if !self.is_terminal() {
            self.status = DirectDownloadStatus::Cancelled;
            self.error_code = Some("CANCELLED".to_string());
            self.error = Some("download was cancelled".to_string());
            self.progress.bytes_per_second = None;
            self.finished_at = Some(now);
            self.updated_at = now;
        }
    }

    /// Reset a failed/cancelled job back to the queue for another attempt.
    pub fn requeue(&mut self, now: DateTime<Utc>) {
        if self.is_terminal() {
            self.status = DirectDownloadStatus::Queued;
            self.progress = DirectDownloadProgress::default();
            self.output_path = None;
            self.error_code = None;
            self.error = None;
            self.started_at = None;
            self.finished_at = None;
            self.updated_at = now;
        }
    }
}

/// Persistence port for direct download jobs.
#[async_trait]
pub trait DirectDownloadRepository: Send + Sync {
    /// Insert a newly queued job.
    async fn insert(&self, job: &DirectDownloadJob) -> Result<(), RepositoryError>;
    /// Update mutable job fields; returns whether a row changed.
    async fn update(&self, job: &DirectDownloadJob) -> Result<bool, RepositoryError>;
    /// Find a job by identifier.
    async fn find(&self, id: Uuid) -> Result<Option<DirectDownloadJob>, RepositoryError>;
    /// List jobs newest first.
    async fn list(
        &self,
        limit: u32,
        offset: u64,
    ) -> Result<Vec<DirectDownloadJob>, RepositoryError>;
    /// List queued jobs oldest first for worker processing.
    async fn list_queued(&self, limit: u32) -> Result<Vec<DirectDownloadJob>, RepositoryError>;
    /// Count all jobs.
    async fn count(&self) -> Result<u64, RepositoryError>;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn now() -> DateTime<Utc> {
        DateTime::parse_from_rfc3339("2026-12-31T12:00:00Z")
            .unwrap()
            .with_timezone(&Utc)
    }

    #[test]
    fn status_roundtrips_and_terminal_states() {
        for status in [
            DirectDownloadStatus::Queued,
            DirectDownloadStatus::Probing,
            DirectDownloadStatus::Running,
            DirectDownloadStatus::Completed,
            DirectDownloadStatus::Failed,
            DirectDownloadStatus::Cancelled,
        ] {
            assert_eq!(
                status.as_str().parse::<DirectDownloadStatus>().unwrap(),
                status
            );
        }
        assert!(!DirectDownloadStatus::Running.is_terminal());
        assert!(DirectDownloadStatus::Completed.is_terminal());
        assert_eq!(
            "pending".parse::<DirectDownloadStatus>().unwrap(),
            DirectDownloadStatus::Queued
        );
        assert!("nope".parse::<DirectDownloadStatus>().is_err());
    }

    #[test]
    fn progress_computes_fraction_and_merges() {
        let mut progress = DirectDownloadProgress {
            bytes_downloaded: 50,
            total_bytes: Some(200),
            segments_completed: 1,
            segments_total: Some(4),
            bytes_per_second: Some(10),
        };
        assert_eq!(progress.fraction(), Some(0.25));
        assert_eq!(progress.percent(), Some(25.0));
        progress.merge(&DirectDownloadProgress {
            bytes_downloaded: 25,
            total_bytes: Some(100),
            segments_completed: 2,
            segments_total: None,
            bytes_per_second: Some(20),
        });
        assert_eq!(progress.bytes_downloaded, 50);
        assert_eq!(progress.total_bytes, Some(200));
        assert_eq!(progress.segments_completed, 2);
        assert_eq!(progress.segments_total, Some(4));
        assert_eq!(progress.bytes_per_second, Some(20));

        let unknown = DirectDownloadProgress::default();
        assert_eq!(unknown.fraction(), None);
        assert_eq!(unknown.percent(), None);
    }

    #[test]
    fn job_lifecycle_transitions() {
        let mut job = DirectDownloadJob::new(
            DirectDownloadRequest::new("https://cdn.example/live/stream.flv"),
            now(),
        );
        assert_eq!(job.status, DirectDownloadStatus::Queued);
        job.mark_probing(now());
        assert_eq!(job.status, DirectDownloadStatus::Probing);
        job.mark_running(now(), Protocol::Flv, EngineKind::Mesio);
        assert_eq!(job.status, DirectDownloadStatus::Running);
        assert_eq!(job.attempts, 1);
        job.set_progress(
            DirectDownloadProgress {
                bytes_downloaded: 100,
                total_bytes: Some(1000),
                ..DirectDownloadProgress::default()
            },
            now(),
        );
        job.complete(
            now(),
            Some("douyin/streamer/title.flv".into()),
            DirectDownloadProgress {
                bytes_downloaded: 1000,
                total_bytes: Some(1000),
                ..DirectDownloadProgress::default()
            },
        );
        assert_eq!(job.status, DirectDownloadStatus::Completed);
        assert_eq!(job.progress.bytes_downloaded, 1000);
        assert_eq!(
            job.output_path.as_deref(),
            Some("douyin/streamer/title.flv")
        );
        assert!(job.finished_at.is_some());

        // Terminal jobs ignore later transitions until requeued.
        job.fail(now(), "IO", "boom");
        assert_eq!(job.status, DirectDownloadStatus::Completed);
        job.requeue(now());
        assert_eq!(job.status, DirectDownloadStatus::Queued);
        assert_eq!(job.progress, DirectDownloadProgress::default());
        assert!(job.error.is_none());
        job.mark_running(now(), Protocol::Flv, EngineKind::Mesio);
        job.cancel(now());
        assert_eq!(job.status, DirectDownloadStatus::Cancelled);
        assert_eq!(job.error_code.as_deref(), Some("CANCELLED"));
    }

    #[test]
    fn request_validation_rejects_bad_inputs() {
        let mut request = DirectDownloadRequest::new("https://cdn.example/live.m3u8");
        assert!(request.validate().is_ok());
        request.url = "file:///etc/passwd".into();
        assert!(request.validate().is_err());
        request.url = "https://cdn.example/live.m3u8".into();
        request
            .headers
            .insert("X-Test".into(), "line\r\nbreak".into());
        assert!(request.validate().is_err());
        request.headers.clear();
        request.output_template = Some("../escape".into());
        assert!(request.validate().is_err());
        request.output_template = None;
        request.max_retries = 101;
        assert!(request.validate().is_err());
    }
}
