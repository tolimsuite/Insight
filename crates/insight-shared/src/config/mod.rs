//! Application configuration loaded from files and environment variables.

use std::fmt;
use std::net::SocketAddr;
use std::path::PathBuf;

use serde::Deserialize;

use crate::crypto::CredentialCipherError;

/// Top-level application settings.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// HTTP server settings.
    pub http: HttpSettings,
    /// PostgreSQL settings.
    pub database: DatabaseSettings,
    /// BrainID OIDC settings.
    pub oidc: OidcSettings,
    /// BrainID Open API employee directory settings.
    pub brainid: BrainIdSettings,
    /// Server-side session settings.
    pub session: SessionSettings,
    /// Live monitoring scheduler settings.
    pub monitoring: MonitoringSettings,
    /// Douyin platform adapter settings.
    pub douyin: DouyinSettings,
    /// Recording process and segment storage settings.
    pub recording: RecordingSettings,
    /// Selected object-storage provider and provider-specific connection settings.
    pub storage: StorageSettings,
    /// Protection for credentials saved through the admin console.
    pub credentials: CredentialSettings,
    /// Offline video-analysis model, sampling, and privacy settings.
    pub analytics: AnalyticsSettings,
    /// Optional real-time host-live sampling rules and webhook settings.
    pub realtime: RealtimeSettings,
    /// Optional Redis endpoint and distributed scheduler lease timings.
    pub redis: RedisSettings,
    /// RabbitMQ connection settings used by the outbox relay and worker.
    pub messaging: MessagingSettings,
    /// Worker delivery, retry, and inbox lease timings.
    pub worker: WorkerSettings,
    /// Endpoint agent ingestion and device management settings.
    pub endpoint: EndpointSettings,
}

/// HTTP server settings.
#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct HttpSettings {
    /// Local address the HTTP server binds to.
    pub bind: SocketAddr,
}

impl Default for HttpSettings {
    fn default() -> Self {
        Self {
            bind: SocketAddr::from(([127, 0, 0, 1], 8080)),
        }
    }
}

/// PostgreSQL connection settings.
#[derive(Clone, Deserialize)]
#[serde(default)]
pub struct DatabaseSettings {
    /// PostgreSQL connection URL.
    pub url: String,
    /// Maximum number of pooled connections.
    pub max_connections: u32,
}

impl Default for DatabaseSettings {
    fn default() -> Self {
        Self {
            url: String::new(),
            max_connections: 10,
        }
    }
}

impl fmt::Debug for DatabaseSettings {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("DatabaseSettings")
            .field("url", &"<redacted>")
            .field("max_connections", &self.max_connections)
            .finish()
    }
}

/// BrainID OpenID Connect settings.
#[derive(Clone, Deserialize, Default)]
#[serde(default)]
pub struct OidcSettings {
    /// BrainID issuer URL for the one Insight application.
    pub issuer_url: String,
    /// OAuth client identifier of the Insight BrainID application.
    pub client_id: String,
    /// OAuth client secret of the Insight BrainID application.
    pub client_secret: String,
    /// Callback URL registered for the user-facing sign-in flow.
    pub user_redirect_uri: String,
    /// Callback URL registered for the admin sign-in flow.
    pub admin_redirect_uri: String,
    /// Post-logout URL registered for the user-facing app.
    pub user_post_logout_redirect_uri: String,
    /// Post-logout URL registered for the admin console.
    pub admin_post_logout_redirect_uri: String,
    /// Additional scopes requested after the mandatory `openid` scope.
    ///
    /// BrainID's `profile` claims currently include an `updated_at` string that openidconnect
    /// rejects, so this defaults to empty. The `user_type` claim is emitted without `profile`.
    pub scopes: Vec<String>,
}

impl fmt::Debug for OidcSettings {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("OidcSettings")
            .field("issuer_url", &self.issuer_url)
            .field("client_id", &self.client_id)
            .field("client_secret", &"<redacted>")
            .field("user_redirect_uri", &self.user_redirect_uri)
            .field("admin_redirect_uri", &self.admin_redirect_uri)
            .field(
                "user_post_logout_redirect_uri",
                &self.user_post_logout_redirect_uri,
            )
            .field(
                "admin_post_logout_redirect_uri",
                &self.admin_post_logout_redirect_uri,
            )
            .field("scopes", &self.scopes)
            .finish()
    }
}

/// BrainID Open API employee directory settings.
#[derive(Clone, Deserialize)]
#[serde(default)]
pub struct BrainIdSettings {
    /// Open API origin (`scheme://host[:port]`); empty derives it from the OIDC issuer origin.
    pub openapi_base_url: String,
    /// Open API client identifier; empty falls back to `oidc.client_id`.
    pub client_id: String,
    /// Open API client secret; empty falls back to `oidc.client_secret`.
    pub client_secret: String,
    /// Per-request HTTP timeout in seconds.
    pub timeout_secs: u64,
    /// Whether administrator accounts are included in directory listings.
    pub include_administrators: bool,
}

impl Default for BrainIdSettings {
    fn default() -> Self {
        Self {
            openapi_base_url: String::new(),
            client_id: String::new(),
            client_secret: String::new(),
            timeout_secs: 10,
            include_administrators: true,
        }
    }
}

impl fmt::Debug for BrainIdSettings {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("BrainIdSettings")
            .field("openapi_base_url", &self.openapi_base_url)
            .field("client_id", &self.client_id)
            .field("client_secret", &"<redacted>")
            .field("timeout_secs", &self.timeout_secs)
            .field("include_administrators", &self.include_administrators)
            .finish()
    }
}

/// Effective BrainID directory settings after applying OIDC fallbacks.
#[derive(Clone, PartialEq, Eq)]
pub struct ResolvedBrainIdSettings {
    /// Normalized `scheme://host[:port]` Open API origin, or empty when unavailable.
    pub openapi_base_url: String,
    /// Effective Open API client identifier.
    pub client_id: String,
    /// Effective Open API client secret.
    pub client_secret: String,
    /// Per-request HTTP timeout in seconds.
    pub timeout_secs: u64,
    /// Whether administrator accounts are included in directory listings.
    pub include_administrators: bool,
}

impl fmt::Debug for ResolvedBrainIdSettings {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ResolvedBrainIdSettings")
            .field("openapi_base_url", &self.openapi_base_url)
            .field("client_id", &self.client_id)
            .field("client_secret", &"<redacted>")
            .field("timeout_secs", &self.timeout_secs)
            .field("include_administrators", &self.include_administrators)
            .finish()
    }
}

impl ResolvedBrainIdSettings {
    /// Whether the directory origin and credentials are all present.
    pub fn is_configured(&self) -> bool {
        !self.openapi_base_url.is_empty()
            && !self.client_id.is_empty()
            && !self.client_secret.is_empty()
    }
}

impl BrainIdSettings {
    /// Resolve effective directory settings from explicit values and OIDC fallbacks.
    pub fn resolve(&self, oidc: &OidcSettings) -> ResolvedBrainIdSettings {
        let configured_origin = self.openapi_base_url.trim();
        let openapi_base_url = if configured_origin.is_empty() {
            http_origin_from_url(&oidc.issuer_url).unwrap_or_default()
        } else {
            normalize_http_origin(configured_origin).unwrap_or_default()
        };
        let client_id = effective_value(&self.client_id, &oidc.client_id);
        let client_secret = effective_value(&self.client_secret, &oidc.client_secret);
        ResolvedBrainIdSettings {
            openapi_base_url,
            client_id,
            client_secret,
            timeout_secs: self.timeout_secs,
            include_administrators: self.include_administrators,
        }
    }
}

fn effective_value(value: &str, fallback: &str) -> String {
    let value = value.trim();
    if value.is_empty() {
        fallback.trim().to_string()
    } else {
        value.to_string()
    }
}

/// Normalize an explicit HTTP(S) origin with an optional trailing slash.
pub fn normalize_http_origin(value: &str) -> Option<String> {
    let trimmed = value.trim();
    let (scheme, rest) = trimmed.split_once("://")?;
    let scheme = scheme.to_ascii_lowercase();
    if scheme != "http" && scheme != "https" {
        return None;
    }
    let authority = rest.strip_suffix('/').unwrap_or(rest);
    if authority.is_empty()
        || authority.contains(['/', '?', '#', '@'])
        || authority.chars().any(char::is_whitespace)
    {
        return None;
    }
    validate_origin_authority(authority)?;
    Some(format!("{scheme}://{authority}"))
}

/// Extract the HTTP(S) origin (`scheme://host[:port]`) from an absolute URL.
pub fn http_origin_from_url(value: &str) -> Option<String> {
    let trimmed = value.trim();
    let (scheme, rest) = trimmed.split_once("://")?;
    let scheme = scheme.to_ascii_lowercase();
    if scheme != "http" && scheme != "https" {
        return None;
    }
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    if authority.is_empty() || authority.contains('@') || authority.chars().any(char::is_whitespace)
    {
        return None;
    }
    validate_origin_authority(authority)?;
    Some(format!("{scheme}://{authority}"))
}

fn validate_origin_authority(authority: &str) -> Option<()> {
    if authority
        .chars()
        .any(|character| character.is_whitespace() || character.is_control())
    {
        return None;
    }
    let (host, port) = if let Some(rest) = authority.strip_prefix('[') {
        let end = rest.find(']')?;
        let host = &rest[..end];
        if host.is_empty() {
            return None;
        }
        let tail = &rest[end + 1..];
        if tail.is_empty() {
            (host, None)
        } else {
            (host, Some(tail.strip_prefix(':')?))
        }
    } else if let Some((host, port)) = authority.rsplit_once(':') {
        (host, Some(port))
    } else {
        (authority, None)
    };
    if host.is_empty() {
        return None;
    }
    if let Some(port) = port
        && (port.is_empty() || port.parse::<u16>().ok().filter(|port| *port != 0).is_none())
    {
        return None;
    }
    Some(())
}

/// Server-side session settings.
#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct SessionSettings {
    /// Name of the session cookie.
    pub cookie_name: String,
    /// Whether the session cookie carries the Secure attribute.
    pub cookie_secure: bool,
    /// SameSite attribute of the session cookie.
    pub cookie_same_site: SameSiteSetting,
    /// Shared parent cookie domain; empty keeps cookies host-only.
    pub cookie_domain: String,
    /// Inactivity timeout in seconds.
    pub idle_timeout_secs: u64,
}

impl Default for SessionSettings {
    fn default() -> Self {
        Self {
            cookie_name: "insight_session".to_string(),
            cookie_secure: true,
            cookie_same_site: SameSiteSetting::Lax,
            cookie_domain: String::new(),
            idle_timeout_secs: 28_800,
        }
    }
}

/// Supported SameSite cookie policies.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SameSiteSetting {
    /// Strict same-site policy.
    Strict,
    /// Lax same-site policy.
    Lax,
    /// No same-site restriction.
    None,
}

/// Live monitoring scheduler settings.
#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct MonitoringSettings {
    /// How often the scheduler checks which rooms are due.
    pub scan_interval_secs: u64,
    /// Maximum number of concurrent room probes.
    pub max_concurrent_polls: usize,
}

impl Default for MonitoringSettings {
    fn default() -> Self {
        Self {
            scan_interval_secs: 1,
            max_concurrent_polls: 16,
        }
    }
}

/// Douyin live-status adapter settings.
#[derive(Clone, Deserialize)]
#[serde(default)]
pub struct DouyinSettings {
    /// Base URL of the Douyin live website.
    pub base_url: String,
    /// Optional Cookie header value for requests to Douyin.
    pub cookie: Option<String>,
    /// Maximum request rate for this platform per second.
    pub requests_per_second: u32,
    /// Per-request timeout in seconds.
    pub request_timeout_secs: u64,
}

impl Default for DouyinSettings {
    fn default() -> Self {
        Self {
            base_url: "https://live.douyin.com".to_string(),
            cookie: None,
            requests_per_second: 1,
            request_timeout_secs: 15,
        }
    }
}

impl fmt::Debug for DouyinSettings {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("DouyinSettings")
            .field("base_url", &self.base_url)
            .field("cookie", &self.cookie.as_ref().map(|_| "<redacted>"))
            .field("requests_per_second", &self.requests_per_second)
            .field("request_timeout_secs", &self.request_timeout_secs)
            .finish()
    }
}

/// Recording process and segment upload settings.
#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct RecordingSettings {
    /// Whether live sessions should be recorded through the embedded FFmpeg libraries.
    pub enabled: bool,
    /// Local directory for active recording files.
    pub spool_dir: PathBuf,
    /// Duration of each recorded segment in seconds.
    pub segment_seconds: u32,
    /// Number of upload attempts for each finalized segment.
    pub upload_attempts: u32,
    /// Days to retain finalized ready segments; zero keeps them forever.
    pub retention_days: u32,
    /// Interval between leader retention cleanup scans in seconds.
    pub retention_scan_interval_secs: u64,
}

impl Default for RecordingSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            spool_dir: PathBuf::from("data/recording-spool"),
            segment_seconds: 60,
            upload_attempts: 3,
            retention_days: 0,
            retention_scan_interval_secs: 3_600,
        }
    }
}

/// Approved object-storage backends. `S3` is also used for Qiniu Cloud Kodo's S3-compatible endpoint.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StorageProvider {
    /// Local filesystem used for development and single-host deployments.
    #[default]
    Filesystem,
    /// Alibaba Cloud Object Storage Service via OpenDAL's OSS service.
    Oss,
    /// Tencent Cloud Object Storage via OpenDAL's COS service.
    Cos,
    /// Any S3-compatible endpoint, including Qiniu Cloud Kodo.
    S3,
}

impl StorageProvider {
    /// Stable value stored in PostgreSQL and exposed through settings APIs.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Filesystem => "filesystem",
            Self::Oss => "oss",
            Self::Cos => "cos",
            Self::S3 => "s3",
        }
    }

    /// Parse a persisted provider name; unknown values fail closed.
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "filesystem" => Some(Self::Filesystem),
            "oss" => Some(Self::Oss),
            "cos" => Some(Self::Cos),
            "s3" => Some(Self::S3),
            _ => None,
        }
    }
}

/// Object-storage provider selection and credentials.
#[derive(Clone, Deserialize)]
#[serde(default)]
pub struct StorageSettings {
    /// Selected object-storage backend.
    pub provider: StorageProvider,
    /// Bucket name, or a logical bucket label for the filesystem provider.
    pub bucket: String,
    /// Root directory used only by the filesystem provider.
    pub root: PathBuf,
    /// Provider endpoint URL used by OSS, COS, or an S3-compatible service such as Qiniu Kodo.
    pub endpoint: String,
    /// Signing region required by S3-compatible providers. OSS/COS endpoints already encode their region.
    pub region: String,
    /// Provider access key identifier.
    pub access_key_id: String,
    /// Provider secret access key; never log or serialize it in debug output.
    pub secret_access_key: String,
}

impl Default for StorageSettings {
    fn default() -> Self {
        Self {
            provider: StorageProvider::Filesystem,
            bucket: "local".to_string(),
            root: PathBuf::from("data/recordings"),
            endpoint: String::new(),
            region: String::new(),
            access_key_id: String::new(),
            secret_access_key: String::new(),
        }
    }
}

/// Master key for credentials persisted by administrator-managed settings.
#[derive(Clone, Deserialize, Default)]
#[serde(default)]
pub struct CredentialSettings {
    /// 64-character hexadecimal 256-bit AEAD key; empty keeps persisted settings disabled.
    pub master_key: String,
}

impl CredentialSettings {
    /// Parse the configured master key, returning `None` when settings writes are disabled.
    pub fn cipher(&self) -> Result<Option<crate::crypto::CredentialCipher>, CredentialCipherError> {
        if self.master_key.trim().is_empty() {
            return Ok(None);
        }
        crate::crypto::CredentialCipher::from_hex(&self.master_key).map(Some)
    }
}

impl fmt::Debug for CredentialSettings {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("CredentialSettings")
            .field("master_key", &"<redacted>")
            .finish()
    }
}

impl fmt::Debug for StorageSettings {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("StorageSettings")
            .field("provider", &self.provider)
            .field("bucket", &self.bucket)
            .field("root", &self.root)
            .field("endpoint", &self.endpoint)
            .field("region", &self.region)
            .field("access_key_id", &"<redacted>")
            .field("secret_access_key", &"<redacted>")
            .finish()
    }
}

impl StorageSettings {
    /// Validate storage fields and return the caller-facing reason without a config wrapper.
    pub fn validate(&self) -> Result<(), String> {
        validate_storage_settings(self).map_err(|error| match error {
            SettingsError::Invalid(message) => message,
            other => other.to_string(),
        })
    }
}

/// Optional Redis endpoint and distributed scheduler lease timings.
#[derive(Clone, Deserialize)]
#[serde(default)]
pub struct RedisSettings {
    /// Redis URL; empty disables distributed coordination and runs the scheduler in-process.
    pub url: String,
    /// Leader lease TTL in milliseconds.
    pub lease_ttl_ms: u64,
    /// Leader lease renewal interval in milliseconds.
    pub lease_renew_ms: u64,
    /// Retry interval for acquiring an unheld leader lease.
    pub lease_retry_ms: u64,
}

impl Default for RedisSettings {
    fn default() -> Self {
        Self {
            url: String::new(),
            lease_ttl_ms: 30_000,
            lease_renew_ms: 10_000,
            lease_retry_ms: 2_000,
        }
    }
}

impl fmt::Debug for RedisSettings {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("RedisSettings")
            .field("url", &"<redacted>")
            .field("lease_ttl_ms", &self.lease_ttl_ms)
            .field("lease_renew_ms", &self.lease_renew_ms)
            .field("lease_retry_ms", &self.lease_retry_ms)
            .finish()
    }
}

/// RabbitMQ connection settings used by the outbox relay and worker.
#[derive(Clone, Deserialize, Default)]
#[serde(default)]
pub struct MessagingSettings {
    /// AMQP URL; empty means messaging is not configured.
    pub url: String,
}

impl fmt::Debug for MessagingSettings {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("MessagingSettings")
            .field("url", &"<redacted>")
            .finish()
    }
}

/// Worker delivery, retry, and inbox lease timings.
#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct WorkerSettings {
    /// How often the outbox relay looks for publishable rows.
    pub outbox_poll_interval_ms: u64,
    /// Maximum outbox rows claimed per relay pass.
    pub outbox_batch_size: u32,
    /// How long a relay instance owns claimed outbox rows before another may retry.
    pub outbox_claim_ttl_ms: u64,
    /// RabbitMQ prefetch count for the analytics queue consumer.
    pub consumer_prefetch: u16,
    /// Maximum attempts before a failed delivery is sent to the dead-letter queue.
    pub max_deliveries: u32,
    /// Base retry delay for failed deliveries in milliseconds.
    pub retry_base_delay_ms: u64,
    /// Maximum retry delay for failed deliveries in milliseconds.
    pub retry_max_delay_ms: u64,
    /// Lease duration for an in-progress inbox claim, in seconds.
    pub inbox_claim_ttl_secs: u64,
}

impl Default for WorkerSettings {
    fn default() -> Self {
        Self {
            outbox_poll_interval_ms: 500,
            outbox_batch_size: 50,
            outbox_claim_ttl_ms: 30_000,
            consumer_prefetch: 16,
            max_deliveries: 5,
            retry_base_delay_ms: 5_000,
            retry_max_delay_ms: 300_000,
            inbox_claim_ttl_secs: 600,
        }
    }
}

/// Endpoint agent enrollment, screenshot, and online-state settings.
#[derive(Clone, Deserialize)]
#[serde(default)]
pub struct EndpointSettings {
    /// Shared enrollment token required by `POST /agent/register`; empty disables registration.
    pub enrollment_token: String,
    /// Maximum decoded screenshot size in bytes.
    pub max_screenshot_bytes: usize,
    /// Seconds since the last heartbeat before a device is considered offline.
    pub offline_after_secs: u64,
}

impl Default for EndpointSettings {
    fn default() -> Self {
        Self {
            enrollment_token: String::new(),
            max_screenshot_bytes: 2_097_152,
            offline_after_secs: 60,
        }
    }
}

impl fmt::Debug for EndpointSettings {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("EndpointSettings")
            .field("enrollment_token", &"<redacted>")
            .field("max_screenshot_bytes", &self.max_screenshot_bytes)
            .field("offline_after_secs", &self.offline_after_secs)
            .finish()
    }
}

/// Identity and local artifact information for one pinned ONNX model.
#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct ModelSettings {
    /// Model name persisted with detections.
    pub name: String,
    /// Model version persisted with detections.
    pub version: String,
    /// Local path to the pinned ONNX artifact.
    pub path: PathBuf,
    /// Expected lowercase or uppercase SHA-256 of the artifact.
    pub sha256: String,
}

impl Default for ModelSettings {
    fn default() -> Self {
        Self {
            name: String::new(),
            version: String::new(),
            path: PathBuf::new(),
            sha256: String::new(),
        }
    }
}

/// Offline video-analysis model, sampling, and threshold settings.
#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct AnalyticsSettings {
    /// Whether offline segment analysis and host face enrollment are enabled.
    pub enabled: bool,
    /// Temporary directory for extracted frame files.
    pub spool_dir: PathBuf,
    /// Sampling interval in seconds.
    pub frame_interval_secs: u32,
    /// Maximum number of frames sampled per segment.
    pub max_frames_per_segment: u32,
    /// Minimum person-detector confidence.
    pub person_confidence_threshold: f32,
    /// Minimum face-detector confidence.
    pub face_confidence_threshold: f32,
    /// Minimum cosine similarity for declaring a host face match.
    pub face_similarity_threshold: f32,
    /// Pinned YOLOX-family person detector.
    pub person_model: ModelSettings,
    /// Pinned SCRFD-family face detector.
    pub face_model: ModelSettings,
    /// Pinned ArcFace-family face embedding model.
    pub face_embedding_model: ModelSettings,
}

impl Default for AnalyticsSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            spool_dir: PathBuf::from("data/analytics-spool"),
            frame_interval_secs: 10,
            max_frames_per_segment: 12,
            person_confidence_threshold: 0.5,
            face_confidence_threshold: 0.5,
            face_similarity_threshold: 0.45,
            person_model: ModelSettings {
                name: "yolox-nano".to_string(),
                version: "coco-416".to_string(),
                ..ModelSettings::default()
            },
            face_model: ModelSettings {
                name: "scrfd-2.5g-bnkps".to_string(),
                version: "640".to_string(),
                ..ModelSettings::default()
            },
            face_embedding_model: ModelSettings {
                name: "mobile-facenet".to_string(),
                version: "qaihub-0.70.0".to_string(),
                ..ModelSettings::default()
            },
        }
    }
}

/// Real-time host-live sampling, confirmation, and webhook settings.
#[derive(Clone, Deserialize)]
#[serde(default)]
pub struct RealtimeSettings {
    /// Seconds between sampled frames per live room.
    pub sample_interval_secs: u32,
    /// Consecutive host-matched samples required to report host present.
    pub present_confirmations: u32,
    /// Consecutive misses required to report host absent.
    pub absent_confirmations: u32,
    /// Maximum webhook attempts per alert.
    pub notification_max_attempts: u32,
    /// Seconds between due webhook dispatch scans.
    pub notification_scan_interval_secs: u64,
    /// Optional generic JSON webhook URL; empty records alerts without delivery.
    pub webhook_url: String,
    /// Webhook request timeout in seconds.
    pub webhook_timeout_secs: u64,
}

impl Default for RealtimeSettings {
    fn default() -> Self {
        Self {
            sample_interval_secs: 5,
            present_confirmations: 2,
            absent_confirmations: 2,
            notification_max_attempts: 6,
            notification_scan_interval_secs: 5,
            webhook_url: String::new(),
            webhook_timeout_secs: 5,
        }
    }
}

impl fmt::Debug for RealtimeSettings {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("RealtimeSettings")
            .field("sample_interval_secs", &self.sample_interval_secs)
            .field("present_confirmations", &self.present_confirmations)
            .field("absent_confirmations", &self.absent_confirmations)
            .field("notification_max_attempts", &self.notification_max_attempts)
            .field(
                "notification_scan_interval_secs",
                &self.notification_scan_interval_secs,
            )
            .field(
                "webhook_url",
                &if self.webhook_url.is_empty() {
                    "<unset>"
                } else {
                    "<redacted>"
                },
            )
            .field("webhook_timeout_secs", &self.webhook_timeout_secs)
            .finish()
    }
}

/// Errors returned while loading application settings.
#[derive(Debug, thiserror::Error)]
pub enum SettingsError {
    /// The layered configuration could not be built or deserialized.
    #[error("failed to load settings: {0}")]
    Config(#[from] config::ConfigError),
    /// A required setting is missing or invalid.
    #[error("invalid setting: {0}")]
    Invalid(String),
}

impl Settings {
    /// Load settings from `config/default.toml` and `INSIGHT_*` environment variables.
    pub fn load() -> Result<Self, SettingsError> {
        let _ = dotenvy::dotenv();
        let config = config::Config::builder()
            .add_source(config::File::with_name("config/default").required(false))
            .add_source(
                config::Environment::with_prefix("INSIGHT")
                    .prefix_separator("_")
                    .separator("__"),
            )
            .build()?;

        Ok(config.try_deserialize()?)
    }

    /// Validate settings that would otherwise fail later at startup.
    pub fn validate(&self) -> Result<(), SettingsError> {
        if self.database.url.trim().is_empty() {
            return Err(SettingsError::Invalid(
                "database.url must be configured".to_string(),
            ));
        }
        if self.database.max_connections == 0 {
            return Err(SettingsError::Invalid(
                "database.max_connections must be greater than zero".to_string(),
            ));
        }
        validate_oidc_settings(&self.oidc)?;
        validate_brainid_settings(&self.brainid)?;
        self.credentials.cipher().map_err(|_| {
            SettingsError::Invalid(
                "credentials.master_key must be 64 hexadecimal characters".to_string(),
            )
        })?;
        if self.session.cookie_name.trim().is_empty() {
            return Err(SettingsError::Invalid(
                "session.cookie_name must not be empty".to_string(),
            ));
        }
        let cookie_domain = self.session.cookie_domain.trim();
        if !cookie_domain.is_empty() {
            if cookie_domain
                .chars()
                .any(|character| character.is_whitespace() || matches!(character, '/' | ':' | ';'))
            {
                return Err(SettingsError::Invalid(
                    "session.cookie_domain must be a bare domain name without a scheme or port"
                        .to_string(),
                ));
            }
            if !cookie_domain.contains('.') {
                return Err(SettingsError::Invalid(
                    "session.cookie_domain must be a dotted parent domain; browsers reject Domain=localhost"
                        .to_string(),
                ));
            }
        }
        if self.session.idle_timeout_secs == 0 {
            return Err(SettingsError::Invalid(
                "session.idle_timeout_secs must be greater than zero".to_string(),
            ));
        }
        if self.monitoring.scan_interval_secs == 0 {
            return Err(SettingsError::Invalid(
                "monitoring.scan_interval_secs must be greater than zero".to_string(),
            ));
        }
        if self.monitoring.max_concurrent_polls == 0 {
            return Err(SettingsError::Invalid(
                "monitoring.max_concurrent_polls must be greater than zero".to_string(),
            ));
        }
        if self.douyin.requests_per_second == 0 {
            return Err(SettingsError::Invalid(
                "douyin.requests_per_second must be greater than zero".to_string(),
            ));
        }
        if self.douyin.request_timeout_secs == 0 {
            return Err(SettingsError::Invalid(
                "douyin.request_timeout_secs must be greater than zero".to_string(),
            ));
        }
        if self.recording.spool_dir.as_os_str().is_empty() {
            return Err(SettingsError::Invalid(
                "recording.spool_dir must not be empty".to_string(),
            ));
        }
        if !(1..=3_600).contains(&self.recording.segment_seconds) {
            return Err(SettingsError::Invalid(
                "recording.segment_seconds must be between 1 and 3600".to_string(),
            ));
        }
        if !(1..=10).contains(&self.recording.upload_attempts) {
            return Err(SettingsError::Invalid(
                "recording.upload_attempts must be between 1 and 10".to_string(),
            ));
        }
        if self.recording.retention_scan_interval_secs == 0 {
            return Err(SettingsError::Invalid(
                "recording.retention_scan_interval_secs must be greater than zero".to_string(),
            ));
        }
        if self.analytics.enabled {
            validate_analytics_settings(&self.analytics)?;
        }
        validate_realtime_settings(&self.realtime)?;
        validate_storage_settings(&self.storage)?;
        validate_redis_settings(&self.redis)?;
        validate_messaging_settings(&self.messaging)?;
        validate_worker_settings(&self.worker)?;
        validate_endpoint_settings(&self.endpoint)?;
        Ok(())
    }
}

fn validate_endpoint_settings(settings: &EndpointSettings) -> Result<(), SettingsError> {
    if !(65_536..=16_777_216).contains(&settings.max_screenshot_bytes) {
        return Err(SettingsError::Invalid(
            "endpoint.max_screenshot_bytes must be between 65536 and 16777216".to_string(),
        ));
    }
    if !(10..=3_600).contains(&settings.offline_after_secs) {
        return Err(SettingsError::Invalid(
            "endpoint.offline_after_secs must be between 10 and 3600".to_string(),
        ));
    }
    Ok(())
}

fn validate_realtime_settings(settings: &RealtimeSettings) -> Result<(), SettingsError> {
    // Realtime face-box detection is mandatory and uses the bundled OpenCV YuNet model.
    // It needs no user-supplied model artifacts, hashes, or analytics enablement.
    if !(1..=3_600).contains(&settings.sample_interval_secs) {
        return Err(SettingsError::Invalid(
            "realtime.sample_interval_secs must be between 1 and 3600".to_string(),
        ));
    }
    if !(1..=100).contains(&settings.present_confirmations)
        || !(1..=100).contains(&settings.absent_confirmations)
    {
        return Err(SettingsError::Invalid(
            "realtime confirmation counts must be between 1 and 100".to_string(),
        ));
    }
    if !(1..=20).contains(&settings.notification_max_attempts) {
        return Err(SettingsError::Invalid(
            "realtime.notification_max_attempts must be between 1 and 20".to_string(),
        ));
    }
    if settings.notification_scan_interval_secs == 0 || settings.webhook_timeout_secs == 0 {
        return Err(SettingsError::Invalid(
            "realtime notification timings must be greater than zero".to_string(),
        ));
    }
    if !settings.webhook_url.trim().is_empty()
        && !settings.webhook_url.starts_with("http://")
        && !settings.webhook_url.starts_with("https://")
    {
        return Err(SettingsError::Invalid(
            "realtime.webhook_url must use http:// or https://".to_string(),
        ));
    }
    Ok(())
}

/// Validate provider-specific object-storage settings at configuration or request boundaries.
pub fn validate_storage_settings(settings: &StorageSettings) -> Result<(), SettingsError> {
    if settings.bucket.trim().is_empty() {
        return Err(SettingsError::Invalid(
            "storage.bucket must not be empty".to_string(),
        ));
    }
    if settings.bucket.chars().count() > 128 {
        return Err(SettingsError::Invalid(
            "storage.bucket must be at most 128 characters".to_string(),
        ));
    }
    if settings.region.chars().count() > 128 {
        return Err(SettingsError::Invalid(
            "storage.region must be at most 128 characters".to_string(),
        ));
    }
    match settings.provider {
        StorageProvider::Filesystem => {
            if settings.root.as_os_str().is_empty() {
                return Err(SettingsError::Invalid(
                    "storage.root must not be empty for the filesystem provider".to_string(),
                ));
            }
        }
        StorageProvider::Oss | StorageProvider::Cos | StorageProvider::S3 => {
            if settings.endpoint.trim().is_empty() {
                return Err(SettingsError::Invalid(
                    "storage.endpoint must be configured for a remote object-storage provider"
                        .to_string(),
                ));
            }
            if settings.access_key_id.trim().is_empty() {
                return Err(SettingsError::Invalid(
                    "storage.access_key_id must be configured for a remote object-storage provider"
                        .to_string(),
                ));
            }
            if settings.secret_access_key.trim().is_empty() {
                return Err(SettingsError::Invalid(
                    "storage.secret_access_key must be configured for a remote object-storage provider".to_string(),
                ));
            }
            if settings.provider == StorageProvider::S3 && settings.region.trim().is_empty() {
                return Err(SettingsError::Invalid(
                    "storage.region must be configured for the s3 provider".to_string(),
                ));
            }
        }
    }
    Ok(())
}

fn validate_redis_settings(settings: &RedisSettings) -> Result<(), SettingsError> {
    if settings.url.trim().is_empty() {
        return Ok(());
    }
    if !settings.url.starts_with("redis://") && !settings.url.starts_with("rediss://") {
        return Err(SettingsError::Invalid(
            "redis.url must use redis:// or rediss://".to_string(),
        ));
    }
    if settings.lease_ttl_ms == 0 || settings.lease_renew_ms == 0 || settings.lease_retry_ms == 0 {
        return Err(SettingsError::Invalid(
            "redis lease timings must be greater than zero".to_string(),
        ));
    }
    if settings.lease_renew_ms >= settings.lease_ttl_ms {
        return Err(SettingsError::Invalid(
            "redis.lease_renew_ms must be less than redis.lease_ttl_ms".to_string(),
        ));
    }
    Ok(())
}

fn validate_messaging_settings(settings: &MessagingSettings) -> Result<(), SettingsError> {
    if settings.url.trim().is_empty() {
        return Ok(());
    }
    if !settings.url.starts_with("amqp://") && !settings.url.starts_with("amqps://") {
        return Err(SettingsError::Invalid(
            "messaging.url must use amqp:// or amqps://".to_string(),
        ));
    }
    Ok(())
}

fn validate_worker_settings(settings: &WorkerSettings) -> Result<(), SettingsError> {
    if settings.outbox_poll_interval_ms == 0
        || settings.outbox_batch_size == 0
        || settings.outbox_claim_ttl_ms == 0
        || settings.consumer_prefetch == 0
        || settings.max_deliveries == 0
        || settings.retry_base_delay_ms == 0
        || settings.retry_max_delay_ms == 0
        || settings.inbox_claim_ttl_secs == 0
    {
        return Err(SettingsError::Invalid(
            "worker timings, batch size, prefetch, and delivery limits must be greater than zero"
                .to_string(),
        ));
    }
    if settings.retry_max_delay_ms < settings.retry_base_delay_ms {
        return Err(SettingsError::Invalid(
            "worker.retry_max_delay_ms must be greater than or equal to worker.retry_base_delay_ms"
                .to_string(),
        ));
    }
    Ok(())
}

fn validate_analytics_settings(settings: &AnalyticsSettings) -> Result<(), SettingsError> {
    if settings.spool_dir.as_os_str().is_empty() {
        return Err(SettingsError::Invalid(
            "analytics.spool_dir must not be empty".to_string(),
        ));
    }
    if !(1..=3_600).contains(&settings.frame_interval_secs) {
        return Err(SettingsError::Invalid(
            "analytics.frame_interval_secs must be between 1 and 3600".to_string(),
        ));
    }
    if !(1..=100).contains(&settings.max_frames_per_segment) {
        return Err(SettingsError::Invalid(
            "analytics.max_frames_per_segment must be between 1 and 100".to_string(),
        ));
    }
    for (name, threshold) in [
        (
            "analytics.person_confidence_threshold",
            settings.person_confidence_threshold,
        ),
        (
            "analytics.face_confidence_threshold",
            settings.face_confidence_threshold,
        ),
        (
            "analytics.face_similarity_threshold",
            settings.face_similarity_threshold,
        ),
    ] {
        if !threshold.is_finite() || !(0.0..=1.0).contains(&threshold) {
            return Err(SettingsError::Invalid(format!(
                "{name} must be between 0 and 1"
            )));
        }
    }
    for (prefix, model) in [
        ("analytics.person_model", &settings.person_model),
        ("analytics.face_model", &settings.face_model),
        (
            "analytics.face_embedding_model",
            &settings.face_embedding_model,
        ),
    ] {
        validate_model_settings(prefix, model)?;
    }
    Ok(())
}

fn validate_model_settings(prefix: &str, model: &ModelSettings) -> Result<(), SettingsError> {
    if model.name.trim().is_empty() || model.version.trim().is_empty() {
        return Err(SettingsError::Invalid(format!(
            "{prefix}.name and {prefix}.version must be configured"
        )));
    }
    if model.path.as_os_str().is_empty() {
        return Err(SettingsError::Invalid(format!(
            "{prefix}.path must be configured"
        )));
    }
    if model.sha256.len() != 64 || !model.sha256.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err(SettingsError::Invalid(format!(
            "{prefix}.sha256 must be a 64-character hex digest"
        )));
    }
    Ok(())
}

fn validate_brainid_settings(settings: &BrainIdSettings) -> Result<(), SettingsError> {
    let origin = settings.openapi_base_url.trim();
    if !origin.is_empty() && normalize_http_origin(origin).is_none() {
        return Err(SettingsError::Invalid(
            "brainid.openapi_base_url must be an http:// or https:// origin without a path, query, or fragment"
                .to_string(),
        ));
    }
    if !(1..=60).contains(&settings.timeout_secs) {
        return Err(SettingsError::Invalid(
            "brainid.timeout_secs must be between 1 and 60".to_string(),
        ));
    }
    Ok(())
}

fn validate_oidc_settings(settings: &OidcSettings) -> Result<(), SettingsError> {
    for (field, value) in [
        ("issuer_url", settings.issuer_url.as_str()),
        ("client_id", settings.client_id.as_str()),
        ("client_secret", settings.client_secret.as_str()),
        ("user_redirect_uri", settings.user_redirect_uri.as_str()),
        ("admin_redirect_uri", settings.admin_redirect_uri.as_str()),
        (
            "user_post_logout_redirect_uri",
            settings.user_post_logout_redirect_uri.as_str(),
        ),
        (
            "admin_post_logout_redirect_uri",
            settings.admin_post_logout_redirect_uri.as_str(),
        ),
    ] {
        if value.trim().is_empty() {
            return Err(SettingsError::Invalid(format!(
                "oidc.{field} must be configured"
            )));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_settings_bind_to_localhost() {
        let settings = Settings::default();
        assert_eq!(settings.http.bind.to_string(), "127.0.0.1:8080");
        assert_eq!(settings.recording.retention_days, 0);
        assert_eq!(settings.recording.retention_scan_interval_secs, 3_600);
        assert!(settings.oidc.scopes.is_empty());
        assert!(settings.session.cookie_domain.is_empty());
        assert_eq!(settings.realtime.sample_interval_secs, 5);
        assert_eq!(settings.realtime.present_confirmations, 2);
        assert_eq!(settings.realtime.absent_confirmations, 2);
        assert!(settings.endpoint.enrollment_token.is_empty());
        assert_eq!(settings.endpoint.max_screenshot_bytes, 2_097_152);
        assert_eq!(settings.endpoint.offline_after_secs, 60);
        assert!(settings.brainid.openapi_base_url.is_empty());
        assert!(settings.brainid.client_id.is_empty());
        assert!(settings.brainid.client_secret.is_empty());
        assert_eq!(settings.brainid.timeout_secs, 10);
        assert!(settings.brainid.include_administrators);
    }

    #[test]
    fn brainid_validation_and_resolution_cover_fallbacks() {
        let mut brainid = BrainIdSettings::default();
        assert!(validate_brainid_settings(&brainid).is_ok());
        brainid.openapi_base_url = "http://openapi.localhost:8080/".to_string();
        assert!(validate_brainid_settings(&brainid).is_ok());
        for invalid in [
            "openapi.localhost:8080",
            "ftp://openapi.localhost:8080",
            "http://openapi.localhost:8080/path",
            "http://openapi.localhost:8080?x=1",
            "http://user@openapi.localhost:8080",
            "http://openapi.localhost:0",
        ] {
            brainid.openapi_base_url = invalid.to_string();
            assert!(validate_brainid_settings(&brainid).is_err(), "{invalid}");
        }
        brainid.openapi_base_url = "http://openapi.localhost:8080".to_string();
        brainid.timeout_secs = 0;
        assert!(validate_brainid_settings(&brainid).is_err());
        brainid.timeout_secs = 61;
        assert!(validate_brainid_settings(&brainid).is_err());
        brainid.timeout_secs = 10;

        let oidc = OidcSettings {
            issuer_url: "http://brainid.localhost:8080/connect/insight".to_string(),
            client_id: "oidc-client".to_string(),
            client_secret: "oidc-secret".to_string(),
            ..OidcSettings::default()
        };
        let resolved = BrainIdSettings::default().resolve(&oidc);
        assert_eq!(resolved.openapi_base_url, "http://brainid.localhost:8080");
        assert_eq!(resolved.client_id, "oidc-client");
        assert_eq!(resolved.client_secret, "oidc-secret");
        assert!(resolved.is_configured());
        assert!(!format!("{resolved:?}").contains("oidc-secret"));

        let explicit = BrainIdSettings {
            openapi_base_url: "https://openapi.example.test/".to_string(),
            client_id: "directory-client".to_string(),
            client_secret: "directory-secret".to_string(),
            timeout_secs: 15,
            include_administrators: false,
        };
        let resolved = explicit.resolve(&oidc);
        assert_eq!(resolved.openapi_base_url, "https://openapi.example.test");
        assert_eq!(resolved.client_id, "directory-client");
        assert_eq!(resolved.client_secret, "directory-secret");
        assert_eq!(resolved.timeout_secs, 15);
        assert!(!resolved.include_administrators);

        let missing = BrainIdSettings::default().resolve(&OidcSettings::default());
        assert!(!missing.is_configured());
        assert!(missing.openapi_base_url.is_empty());
        assert!(normalize_http_origin("https://example.test/").is_some());
        assert!(normalize_http_origin("https://example.test/a").is_none());
    }

    #[test]
    fn settings_deserialize_from_config() -> Result<(), config::ConfigError> {
        let config = config::Config::builder()
            .set_override("http.bind", "0.0.0.0:9000")?
            .build()?;

        let settings: Settings = config.try_deserialize()?;
        assert_eq!(settings.http.bind.to_string(), "0.0.0.0:9000");
        Ok(())
    }

    #[test]
    fn debug_redacts_secrets() {
        let mut settings = Settings::default();
        settings.database.url = "postgres://user:password@localhost/insight".to_string();
        settings.oidc.client_secret = "client-secret".to_string();
        settings.credentials.master_key = "credential-secret".to_string();
        settings.douyin.cookie = Some("session-cookie".to_string());
        settings.storage.access_key_id = "storage-access-id".to_string();
        settings.storage.secret_access_key = "storage-secret".to_string();
        settings.redis.url = "redis://:redis-secret@localhost/0".to_string();
        settings.messaging.url = "amqp://user:rabbit-secret@localhost/%2f".to_string();
        settings.endpoint.enrollment_token = "endpoint-enrollment-secret".to_string();
        settings.brainid.client_secret = "brainid-client-secret".to_string();

        let debug = format!("{settings:?}");

        assert!(!debug.contains("password"));
        assert!(!debug.contains("client-secret"));
        assert!(!debug.contains("credential-secret"));
        assert!(!debug.contains("session-cookie"));
        assert!(!debug.contains("storage-access-id"));
        assert!(!debug.contains("storage-secret"));
        assert!(!debug.contains("redis-secret"));
        assert!(!debug.contains("rabbit-secret"));
        assert!(!debug.contains("endpoint-enrollment-secret"));
        assert!(!debug.contains("brainid-client-secret"));
    }

    #[test]
    fn endpoint_validation_accepts_empty_token_and_bounded_limits() {
        let mut settings = EndpointSettings::default();
        assert!(validate_endpoint_settings(&settings).is_ok());
        settings.max_screenshot_bytes = 65_535;
        assert!(validate_endpoint_settings(&settings).is_err());
        settings.max_screenshot_bytes = 16_777_217;
        assert!(validate_endpoint_settings(&settings).is_err());
        settings.max_screenshot_bytes = 2_097_152;
        settings.offline_after_secs = 9;
        assert!(validate_endpoint_settings(&settings).is_err());
        settings.offline_after_secs = 3_601;
        assert!(validate_endpoint_settings(&settings).is_err());
        settings.offline_after_secs = 10;
        settings.enrollment_token = "configure-token".to_string();
        assert!(validate_endpoint_settings(&settings).is_ok());
        assert!(!format!("{settings:?}").contains("configure-token"));
    }

    #[test]
    fn realtime_validation_needs_no_model_config_and_limits_confirmation_settings() {
        let mut settings = RealtimeSettings::default();
        // Realtime face-box detection is mandatory and uses bundled OpenCV YuNet detection;
        // it must not require any analytics model config, hash, or analytics.enabled.
        let analytics = AnalyticsSettings::default();
        assert!(!analytics.enabled);
        assert!(analytics.face_model.path.as_os_str().is_empty());
        assert!(validate_realtime_settings(&settings).is_ok());
        settings.sample_interval_secs = 0;
        assert!(validate_realtime_settings(&settings).is_err());
        settings.sample_interval_secs = 5;
        settings.present_confirmations = 0;
        assert!(validate_realtime_settings(&settings).is_err());
        settings.present_confirmations = 2;
        settings.notification_max_attempts = 21;
        assert!(validate_realtime_settings(&settings).is_err());
        settings.notification_max_attempts = 6;
        settings.webhook_url = "ftp://example.invalid/hook".to_string();
        assert!(validate_realtime_settings(&settings).is_err());
        settings.webhook_url = "https://example.invalid/hook?token=webhook-secret".to_string();
        assert!(validate_realtime_settings(&settings).is_ok());
        let debug = format!("{settings:?}");
        assert!(!debug.contains("webhook-secret"));
        assert!(debug.contains("<redacted>"));
    }

    #[test]
    fn validation_rejects_unconfigured_oidc() {
        let settings = Settings {
            database: DatabaseSettings {
                url: "postgres://localhost/insight".to_string(),
                ..DatabaseSettings::default()
            },
            ..Settings::default()
        };

        assert!(matches!(
            settings.validate(),
            Err(SettingsError::Invalid(_))
        ));
    }

    #[test]
    fn single_oidc_application_requires_one_client_and_two_redirect_uris() {
        let mut settings = OidcSettings {
            issuer_url: "https://brainid.example/oidc".to_string(),
            client_id: "insight".to_string(),
            client_secret: "secret".to_string(),
            user_redirect_uri: "http://localhost:4200/auth/callback/user".to_string(),
            admin_redirect_uri: "http://localhost:4300/auth/callback/admin".to_string(),
            user_post_logout_redirect_uri: "http://localhost:4200/".to_string(),
            admin_post_logout_redirect_uri: "http://localhost:4300/".to_string(),
            ..OidcSettings::default()
        };
        assert!(validate_oidc_settings(&settings).is_ok());
        settings.admin_redirect_uri.clear();
        assert!(validate_oidc_settings(&settings).is_err());
        settings.admin_redirect_uri = "http://localhost:4300/auth/callback/admin".to_string();
        settings.client_id.clear();
        assert!(validate_oidc_settings(&settings).is_err());
    }

    #[test]
    fn oidc_application_requires_registered_logout_redirects() {
        let mut settings = OidcSettings {
            issuer_url: "https://brainid.example/oidc".to_string(),
            client_id: "insight".to_string(),
            client_secret: "secret".to_string(),
            user_redirect_uri: "https://visual.example/auth/callback/user".to_string(),
            admin_redirect_uri: "https://mgt.example/auth/callback/admin".to_string(),
            user_post_logout_redirect_uri: "https://visual.example/".to_string(),
            admin_post_logout_redirect_uri: "https://mgt.example/".to_string(),
            ..OidcSettings::default()
        };
        assert!(validate_oidc_settings(&settings).is_ok());
        settings.user_post_logout_redirect_uri.clear();
        assert!(validate_oidc_settings(&settings).is_err());
    }

    #[test]
    fn session_cookie_domain_rejects_urls_but_accepts_shared_hosts() {
        let mut settings = Settings {
            database: DatabaseSettings {
                url: "postgres://localhost/insight".to_string(),
                ..DatabaseSettings::default()
            },
            oidc: OidcSettings {
                issuer_url: "https://brainid.example/oidc".to_string(),
                client_id: "insight".to_string(),
                client_secret: "secret".to_string(),
                user_redirect_uri: "https://visual.example/auth/callback/user".to_string(),
                admin_redirect_uri: "https://mgt.example/auth/callback/admin".to_string(),
                user_post_logout_redirect_uri: "https://visual.example/".to_string(),
                admin_post_logout_redirect_uri: "https://mgt.example/".to_string(),
                ..OidcSettings::default()
            },
            ..Settings::default()
        };
        settings.session.cookie_domain = "insight.localhost".to_string();
        assert!(settings.validate().is_ok());
        settings.session.cookie_domain = "localhost".to_string();
        assert!(settings.validate().is_err());
        settings.session.cookie_domain = "https://example".to_string();
        assert!(settings.validate().is_err());
    }

    #[test]
    fn credential_key_is_optional_but_must_be_hex_when_configured() {
        let mut settings = CredentialSettings::default();
        assert!(settings.cipher().unwrap().is_none());
        settings.master_key = "not-a-key".to_string();
        assert!(settings.cipher().is_err());
        settings.master_key = "ab".repeat(32);
        assert!(settings.cipher().unwrap().is_some());
        assert!(format!("{settings:?}").contains("<redacted>"));
    }

    #[test]
    fn analytics_validation_requires_pinned_artifacts_when_enabled() {
        let mut settings = AnalyticsSettings {
            enabled: true,
            ..AnalyticsSettings::default()
        };
        settings.person_model.path = PathBuf::from("/tmp/person.onnx");
        settings.person_model.sha256 = "a".repeat(64);
        settings.face_model.path = PathBuf::from("/tmp/face.onnx");
        settings.face_model.sha256 = "b".repeat(64);
        settings.face_embedding_model.path = PathBuf::from("/tmp/embedding.onnx");
        settings.face_embedding_model.sha256 = "c".repeat(64);
        assert!(validate_analytics_settings(&settings).is_ok());

        settings.person_model.sha256 = "not-a-digest".to_string();
        let error = validate_analytics_settings(&settings).unwrap_err();
        assert!(error.to_string().contains("person_model.sha256"));

        settings.person_model.sha256 = "a".repeat(64);
        settings.face_similarity_threshold = 1.5;
        let error = validate_analytics_settings(&settings).unwrap_err();
        assert!(error.to_string().contains("face_similarity_threshold"));

        settings.face_similarity_threshold = 0.45;
        settings.frame_interval_secs = 0;
        assert!(validate_analytics_settings(&settings).is_err());
    }

    #[test]
    fn remote_storage_requires_endpoint_credentials_and_s3_region() {
        let mut settings = StorageSettings {
            provider: StorageProvider::Oss,
            endpoint: "https://oss-cn-hangzhou.aliyuncs.com".to_string(),
            access_key_id: "id".to_string(),
            secret_access_key: "secret".to_string(),
            ..StorageSettings::default()
        };
        assert!(validate_storage_settings(&settings).is_ok());
        settings.secret_access_key.clear();
        assert!(validate_storage_settings(&settings).is_err());
        settings.secret_access_key = "secret".to_string();
        settings.provider = StorageProvider::S3;
        assert!(validate_storage_settings(&settings).is_err());
        settings.region = "us-east-1".to_string();
        assert!(validate_storage_settings(&settings).is_ok());
    }

    #[test]
    fn coordination_and_worker_validation_catches_unsafe_timings() {
        let mut redis = RedisSettings {
            url: "redis://localhost:6379/0".to_string(),
            ..RedisSettings::default()
        };
        assert!(validate_redis_settings(&redis).is_ok());
        redis.lease_renew_ms = redis.lease_ttl_ms;
        assert!(validate_redis_settings(&redis).is_err());
        redis.url = "http://localhost:6379".to_string();
        assert!(validate_redis_settings(&redis).is_err());

        let mut worker = WorkerSettings::default();
        assert!(validate_worker_settings(&worker).is_ok());
        worker.retry_max_delay_ms = worker.retry_base_delay_ms - 1;
        assert!(validate_worker_settings(&worker).is_err());
        worker.retry_max_delay_ms = worker.retry_base_delay_ms;
        worker.max_deliveries = 0;
        assert!(validate_worker_settings(&worker).is_err());

        let messaging = MessagingSettings {
            url: "amqp://localhost/%2f".to_string(),
        };
        assert!(validate_messaging_settings(&messaging).is_ok());
        assert!(validate_messaging_settings(&MessagingSettings::default()).is_ok());
        assert!(
            validate_messaging_settings(&MessagingSettings {
                url: "http://localhost".to_string(),
            })
            .is_err()
        );
    }
}
