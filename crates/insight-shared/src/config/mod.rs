//! Application configuration loaded from files and environment variables.

use std::fmt;
use std::net::SocketAddr;
use std::path::PathBuf;

use serde::Deserialize;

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
    /// Server-side session settings.
    pub session: SessionSettings,
    /// Live monitoring scheduler settings.
    pub monitoring: MonitoringSettings,
    /// Douyin platform adapter settings.
    pub douyin: DouyinSettings,
    /// Recording process and segment storage settings.
    pub recording: RecordingSettings,
    /// Offline video-analysis model, sampling, and privacy settings.
    pub analytics: AnalyticsSettings,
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
#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct OidcSettings {
    /// BrainID issuer URL used for OpenID Connect discovery.
    pub issuer_url: String,
    /// OIDC client used by the user-facing sign-in flow.
    pub user: OidcClientSettings,
    /// OIDC client used by the admin sign-in flow.
    pub admin: OidcClientSettings,
    /// Additional scopes requested after the mandatory `openid` scope.
    pub scopes: Vec<String>,
}

impl Default for OidcSettings {
    fn default() -> Self {
        Self {
            issuer_url: String::new(),
            user: OidcClientSettings::default(),
            admin: OidcClientSettings::default(),
            scopes: vec!["profile".to_string()],
        }
    }
}

/// One registered OIDC client.
#[derive(Clone, Deserialize, Default)]
#[serde(default)]
pub struct OidcClientSettings {
    /// OAuth client identifier.
    pub client_id: String,
    /// OAuth client secret.
    pub client_secret: String,
    /// Absolute callback URL registered for this client.
    pub redirect_uri: String,
}

impl fmt::Debug for OidcClientSettings {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("OidcClientSettings")
            .field("client_id", &self.client_id)
            .field("client_secret", &"<redacted>")
            .field("redirect_uri", &self.redirect_uri)
            .finish()
    }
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
    /// Inactivity timeout in seconds.
    pub idle_timeout_secs: u64,
}

impl Default for SessionSettings {
    fn default() -> Self {
        Self {
            cookie_name: "insight_session".to_string(),
            cookie_secure: true,
            cookie_same_site: SameSiteSetting::Lax,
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
    /// Whether live sessions should be handed to FFmpeg.
    pub enabled: bool,
    /// FFmpeg executable name or absolute path.
    pub ffmpeg_path: String,
    /// Local directory for active recording files.
    pub spool_dir: PathBuf,
    /// Root directory of the local object-storage backend.
    pub storage_root: PathBuf,
    /// Logical bucket name stored with segment metadata.
    pub bucket: String,
    /// Duration of each recorded segment in seconds.
    pub segment_seconds: u32,
    /// Number of upload attempts for each finalized segment.
    pub upload_attempts: u32,
}

impl Default for RecordingSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            ffmpeg_path: "ffmpeg".to_string(),
            spool_dir: PathBuf::from("data/recording-spool"),
            storage_root: PathBuf::from("data/recordings"),
            bucket: "local".to_string(),
            segment_seconds: 60,
            upload_attempts: 3,
        }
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
    /// FFmpeg executable used only to sample frames from finalized segments.
    pub ffmpeg_path: String,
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
            ffmpeg_path: "ffmpeg".to_string(),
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
        if self.oidc.issuer_url.trim().is_empty() {
            return Err(SettingsError::Invalid(
                "oidc.issuer_url must be configured".to_string(),
            ));
        }
        validate_oidc_client("oidc.user", &self.oidc.user)?;
        validate_oidc_client("oidc.admin", &self.oidc.admin)?;
        if self.session.cookie_name.trim().is_empty() {
            return Err(SettingsError::Invalid(
                "session.cookie_name must not be empty".to_string(),
            ));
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
        if self.recording.ffmpeg_path.trim().is_empty() {
            return Err(SettingsError::Invalid(
                "recording.ffmpeg_path must not be empty".to_string(),
            ));
        }
        if self.recording.spool_dir.as_os_str().is_empty() {
            return Err(SettingsError::Invalid(
                "recording.spool_dir must not be empty".to_string(),
            ));
        }
        if self.recording.storage_root.as_os_str().is_empty() {
            return Err(SettingsError::Invalid(
                "recording.storage_root must not be empty".to_string(),
            ));
        }
        if self.recording.bucket.trim().is_empty() {
            return Err(SettingsError::Invalid(
                "recording.bucket must not be empty".to_string(),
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
        if self.analytics.enabled {
            validate_analytics_settings(&self.analytics)?;
        }
        Ok(())
    }
}

fn validate_analytics_settings(settings: &AnalyticsSettings) -> Result<(), SettingsError> {
    if settings.ffmpeg_path.trim().is_empty() {
        return Err(SettingsError::Invalid(
            "analytics.ffmpeg_path must not be empty".to_string(),
        ));
    }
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
    }
    Ok(())
}

fn validate_oidc_client(prefix: &str, client: &OidcClientSettings) -> Result<(), SettingsError> {
    for (field, value) in [
        ("client_id", client.client_id.as_str()),
        ("client_secret", client.client_secret.as_str()),
        ("redirect_uri", client.redirect_uri.as_str()),
    ] {
        if value.trim().is_empty() {
            return Err(SettingsError::Invalid(format!(
                "{prefix}.{field} must be configured"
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
        settings.oidc.user.client_secret = "client-secret".to_string();
        settings.douyin.cookie = Some("session-cookie".to_string());

        let debug = format!("{settings:?}");

        assert!(!debug.contains("password"));
        assert!(!debug.contains("client-secret"));
        assert!(!debug.contains("session-cookie"));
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
}
