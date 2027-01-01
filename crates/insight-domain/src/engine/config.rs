//! Recording and direct-download engine configuration.

use std::collections::BTreeMap;
use std::fmt;
use std::str::FromStr;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use thiserror::Error;
use uuid::Uuid;

use crate::error::DomainError;
use crate::ports::RepositoryError;

use super::template::{OutputTemplateContext, OutputTemplateSettings, TemplateError};

/// Download/recording engine implementation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum EngineKind {
    /// In-process Rust media downloader with FLV/HLS/DASH support.
    #[default]
    Mesio,
    /// Embedded FFmpeg/libavformat stream-copy engine.
    Ffmpeg,
}

impl EngineKind {
    /// Stable identifier stored in PostgreSQL and exposed through APIs.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Mesio => "mesio",
            Self::Ffmpeg => "ffmpeg",
        }
    }

    /// Preferred engine for a protocol when no explicit selection is made.
    pub const fn preferred_for(_protocol: Protocol) -> Self {
        Self::Mesio
    }
}

impl fmt::Display for EngineKind {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

impl FromStr for EngineKind {
    type Err = DomainError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value.trim().to_ascii_lowercase().as_str() {
            "mesio" => Ok(Self::Mesio),
            "ffmpeg" | "ffmpeg-next" => Ok(Self::Ffmpeg),
            _ => Err(DomainError::InvalidFormat {
                field: "engine",
                reason: "expected `mesio` or `ffmpeg`",
            }),
        }
    }
}

/// Streaming protocol selection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Protocol {
    /// Detect the protocol from the URL, response headers and magic bytes.
    #[default]
    Auto,
    /// HTTP Live Streaming playlist (`.m3u8` / `.m3u`).
    Hls,
    /// HTTP-FLV stream.
    Flv,
    /// MPEG-DASH manifest (`.mpd`).
    Dash,
}

/// Alias used by some call sites for clarity.
pub type StreamProtocol = Protocol;

impl Protocol {
    /// Stable identifier stored in PostgreSQL and exposed through APIs.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Hls => "hls",
            Self::Flv => "flv",
            Self::Dash => "dash",
        }
    }

    /// Whether this is an explicit (non-auto) protocol selection.
    pub const fn is_explicit(self) -> bool {
        !matches!(self, Self::Auto)
    }

    /// Default output file extension for this protocol.
    pub const fn default_extension(self) -> &'static str {
        match self {
            Self::Auto | Self::Hls => "ts",
            Self::Flv => "flv",
            Self::Dash => "m4s",
        }
    }

    /// MIME type associated with this protocol's default container.
    pub const fn content_type(self) -> &'static str {
        match self {
            Self::Auto | Self::Hls => "video/mp2t",
            Self::Flv => "video/x-flv",
            Self::Dash => "video/mp4",
        }
    }

    /// Whether Mesio can download this protocol.
    pub const fn supports_mesio(self) -> bool {
        matches!(self, Self::Auto | Self::Hls | Self::Flv | Self::Dash)
    }

    /// Whether the FFmpeg engine can download this protocol.
    pub const fn supports_ffmpeg(self) -> bool {
        matches!(self, Self::Auto | Self::Hls | Self::Flv | Self::Dash)
    }
}

impl fmt::Display for Protocol {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

impl FromStr for Protocol {
    type Err = DomainError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value.trim().to_ascii_lowercase().as_str() {
            "auto" => Ok(Self::Auto),
            "hls" | "m3u8" => Ok(Self::Hls),
            "flv" => Ok(Self::Flv),
            "dash" | "mpd" => Ok(Self::Dash),
            _ => Err(DomainError::InvalidFormat {
                field: "protocol",
                reason: "expected `auto`, `hls`, `flv` or `dash`",
            }),
        }
    }
}

/// Errors raised while validating engine configuration.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum EngineConfigError {
    /// One configuration field is invalid.
    #[error("invalid engine configuration for `{field}`: {reason}")]
    InvalidField {
        /// Field path.
        field: String,
        /// Human-readable reason without secret material.
        reason: String,
    },
    /// Output template validation failed.
    #[error(transparent)]
    Template(#[from] TemplateError),
}

impl EngineConfigError {
    fn field(field: &str, reason: impl Into<String>) -> Self {
        Self::InvalidField {
            field: field.to_string(),
            reason: reason.into(),
        }
    }
}

/// HTTP version preference for media downloads.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum HttpVersionPreference {
    /// Negotiate automatically.
    #[default]
    Auto,
    /// HTTP/1.1 only.
    Http1Only,
    /// HTTP/2 only.
    Http2Only,
}

/// Custom HTTP request settings shared by engines and probes.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct HttpRequestSettings {
    /// Extra request headers.
    pub headers: BTreeMap<String, String>,
    /// Optional Cookie header value.
    pub cookies: Option<String>,
    /// Explicit proxy URL (`http://`, `https://`, `socks5://`).
    pub proxy: Option<String>,
    /// Use environment/system proxy when no explicit proxy is set.
    pub use_system_proxy: bool,
    /// Optional User-Agent override.
    pub user_agent: Option<String>,
    /// Overall request timeout in seconds; zero disables.
    pub timeout_secs: u64,
    /// TCP connection timeout in seconds.
    pub connect_timeout_secs: u64,
    /// Per-read timeout in seconds.
    pub read_timeout_secs: u64,
    /// Whether redirects are followed.
    pub follow_redirects: bool,
    /// HTTP version preference.
    pub http_version: HttpVersionPreference,
    /// Extra query parameters appended by the download engine.
    pub params: Vec<(String, String)>,
    /// Resolve hostnames to IPv4 only.
    pub force_ipv4: bool,
    /// Resolve hostnames to IPv6 only.
    pub force_ipv6: bool,
}

impl Default for HttpRequestSettings {
    fn default() -> Self {
        Self {
            headers: BTreeMap::new(),
            cookies: None,
            proxy: None,
            use_system_proxy: true,
            user_agent: None,
            timeout_secs: 0,
            connect_timeout_secs: 30,
            read_timeout_secs: 30,
            follow_redirects: true,
            http_version: HttpVersionPreference::Auto,
            params: Vec::new(),
            force_ipv4: false,
            force_ipv6: false,
        }
    }
}

impl fmt::Debug for HttpRequestSettings {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let headers: BTreeMap<&str, &str> = self
            .headers
            .iter()
            .map(|(name, value)| {
                (
                    name.as_str(),
                    if is_sensitive_header_name(name) {
                        "<redacted>"
                    } else {
                        value.as_str()
                    },
                )
            })
            .collect();
        formatter
            .debug_struct("HttpRequestSettings")
            .field("headers", &headers)
            .field("cookies", &self.cookies.as_ref().map(|_| "<redacted>"))
            .field("proxy", &self.proxy.as_ref().map(|_| "<redacted>"))
            .field("use_system_proxy", &self.use_system_proxy)
            .field("user_agent", &self.user_agent)
            .field("timeout_secs", &self.timeout_secs)
            .field("connect_timeout_secs", &self.connect_timeout_secs)
            .field("read_timeout_secs", &self.read_timeout_secs)
            .field("follow_redirects", &self.follow_redirects)
            .field("http_version", &self.http_version)
            .field("parameter_count", &self.params.len())
            .field("force_ipv4", &self.force_ipv4)
            .field("force_ipv6", &self.force_ipv6)
            .finish()
    }
}

impl HttpRequestSettings {
    /// Validate headers, cookies, proxy and timeouts.
    pub fn validate(&self) -> Result<(), EngineConfigError> {
        for (name, value) in &self.headers {
            if !is_valid_header_name(name) {
                return Err(EngineConfigError::field(
                    "http.headers",
                    format!("invalid HTTP header name `{name}`"),
                ));
            }
            if !is_valid_header_value(value) {
                return Err(EngineConfigError::field(
                    "http.headers",
                    format!("invalid HTTP header value for `{name}`"),
                ));
            }
        }
        if let Some(cookies) = &self.cookies
            && !is_valid_header_value(cookies)
        {
            return Err(EngineConfigError::field(
                "http.cookies",
                "cookie value contains control characters",
            ));
        }
        if let Some(proxy) = &self.proxy {
            let proxy = proxy.trim();
            if proxy.is_empty()
                || proxy
                    .chars()
                    .any(|ch| ch.is_control() || ch.is_whitespace())
            {
                return Err(EngineConfigError::field(
                    "http.proxy",
                    "proxy URL must be non-empty without whitespace or control characters",
                ));
            }
        }
        if let Some(user_agent) = &self.user_agent
            && (user_agent.trim().is_empty() || !is_valid_header_value(user_agent))
        {
            return Err(EngineConfigError::field(
                "http.user_agent",
                "user agent must be non-empty without control characters",
            ));
        }
        if self.connect_timeout_secs == 0 {
            return Err(EngineConfigError::field(
                "http.connect_timeout_secs",
                "must be positive",
            ));
        }
        if self.read_timeout_secs == 0 {
            return Err(EngineConfigError::field(
                "http.read_timeout_secs",
                "must be positive",
            ));
        }
        if self.force_ipv4 && self.force_ipv6 {
            return Err(EngineConfigError::field(
                "http",
                "force_ipv4 and force_ipv6 are mutually exclusive",
            ));
        }
        for (key, value) in &self.params {
            if key.trim().is_empty()
                || key
                    .chars()
                    .any(|ch| ch.is_control() || matches!(ch, '&' | '=' | '?'))
                || value.chars().any(|ch| ch.is_control())
            {
                return Err(EngineConfigError::field(
                    "http.params",
                    "query parameter names and values must not contain control characters",
                ));
            }
        }
        Ok(())
    }
}

/// Whether a header name is safe to send and store.
pub fn is_valid_header_name(name: &str) -> bool {
    !name.is_empty()
        && name.bytes().all(|byte| {
            byte.is_ascii_alphanumeric()
                || matches!(
                    byte,
                    b'!' | b'#'
                        | b'$'
                        | b'%'
                        | b'&'
                        | b'\''
                        | b'*'
                        | b'+'
                        | b'-'
                        | b'.'
                        | b'^'
                        | b'_'
                        | b'`'
                        | b'|'
                        | b'~'
                )
        })
}

/// Whether a header value is free of CR/LF/NUL/control characters.
pub fn is_valid_header_value(value: &str) -> bool {
    !value
        .chars()
        .any(|ch| ch == '\r' || ch == '\n' || ch == '\0' || ch.is_control())
}

/// Whether a header name commonly carries credentials and should be redacted.
pub fn is_sensitive_header_name(name: &str) -> bool {
    let lower = name.trim().to_ascii_lowercase();
    matches!(
        lower.as_str(),
        "authorization" | "proxy-authorization" | "cookie" | "set-cookie"
    ) || lower.contains("token")
        || lower.contains("secret")
        || lower.contains("key")
        || lower.contains("auth")
}

/// DRM/CENC key provider configuration.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum DrmKeyProviderConfig {
    /// DRM decryption is disabled; protected streams are refused.
    #[default]
    Disabled,
    /// Resolve keys from static `KID:KEY` / `KEY` specifications or a key file.
    Static {
        /// Key specs; secret material.
        #[serde(default)]
        key_specs: Vec<String>,
        /// Optional key file path; secret material.
        #[serde(default)]
        key_file: Option<String>,
    },
    /// Resolve keys from an HTTP key service.
    Http {
        /// Base URL; `{kid}` is replaced with the lowercase hex KID when present.
        url: String,
        /// Extra request headers, e.g. authorization.
        #[serde(default)]
        headers: BTreeMap<String, String>,
        /// Per-request timeout in seconds.
        #[serde(default = "default_drm_http_timeout")]
        timeout_secs: u64,
    },
}

fn default_drm_http_timeout() -> u64 {
    10
}

impl fmt::Debug for DrmKeyProviderConfig {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Disabled => formatter.write_str("Disabled"),
            Self::Static {
                key_specs,
                key_file,
            } => formatter
                .debug_struct("Static")
                .field("key_count", &key_specs.len())
                .field("has_key_file", &key_file.is_some())
                .finish(),
            Self::Http {
                url,
                headers,
                timeout_secs,
            } => formatter
                .debug_struct("Http")
                .field("url", url)
                .field("header_count", &headers.len())
                .field("timeout_secs", timeout_secs)
                .finish(),
        }
    }
}

impl DrmKeyProviderConfig {
    /// Whether a key provider is configured.
    pub const fn is_enabled(&self) -> bool {
        !matches!(self, Self::Disabled)
    }

    /// Validate provider configuration without logging key material.
    pub fn validate(&self) -> Result<(), EngineConfigError> {
        match self {
            Self::Disabled => Ok(()),
            Self::Static {
                key_specs,
                key_file,
            } => {
                let has_file = key_file
                    .as_deref()
                    .is_some_and(|path| !path.trim().is_empty());
                if key_specs.is_empty() && !has_file {
                    return Err(EngineConfigError::field(
                        "drm",
                        "static key provider requires key_specs or key_file",
                    ));
                }
                for spec in key_specs {
                    let spec = spec.trim();
                    if spec.is_empty() || spec.chars().any(|ch| ch.is_control()) {
                        return Err(EngineConfigError::field(
                            "drm.key_specs",
                            "key specification is empty or contains control characters",
                        ));
                    }
                    let valid_shape = match spec.split_once(':') {
                        Some((kid, key)) => {
                            let kid = kid.trim();
                            let key = key.trim();
                            (kid == "*" || is_hex_key_id(kid)) && is_hex_key(key, 32)
                        }
                        None => is_hex_key(spec, 32),
                    };
                    if !valid_shape {
                        return Err(EngineConfigError::field(
                            "drm.key_specs",
                            "key specification must be KID:KEY, *:KEY, or a 32-hex KEY",
                        ));
                    }
                }
                if let Some(path) = key_file
                    && path.trim().is_empty()
                {
                    return Err(EngineConfigError::field(
                        "drm.key_file",
                        "key file path must not be empty",
                    ));
                }
                Ok(())
            }
            Self::Http {
                url,
                headers,
                timeout_secs,
            } => {
                let trimmed = url.trim();
                if !(trimmed.starts_with("http://") || trimmed.starts_with("https://"))
                    || trimmed
                        .chars()
                        .any(|ch| ch.is_control() || ch.is_whitespace())
                {
                    return Err(EngineConfigError::field(
                        "drm.url",
                        "key service URL must be an http(s) URL without whitespace",
                    ));
                }
                if *timeout_secs == 0 {
                    return Err(EngineConfigError::field(
                        "drm.timeout_secs",
                        "must be positive",
                    ));
                }
                for (name, value) in headers {
                    if !is_valid_header_name(name) || !is_valid_header_value(value) {
                        return Err(EngineConfigError::field(
                            "drm.headers",
                            "invalid HTTP header for DRM key service",
                        ));
                    }
                }
                Ok(())
            }
        }
    }
}

fn is_hex_key_id(value: &str) -> bool {
    let stripped = value
        .strip_prefix("0x")
        .or_else(|| value.strip_prefix("0X"))
        .unwrap_or(value);
    let digits: String = stripped.chars().filter(|ch| *ch != '-').collect();
    is_hex_key(&digits, 32)
}

fn is_hex_key(value: &str, digits: usize) -> bool {
    value.len() == digits && value.chars().all(|ch| ch.is_ascii_hexdigit())
}

/// FLV fix pipeline settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct FlvFixSettings {
    /// Filter duplicate FLV media tags.
    pub duplicate_tag_filtering: bool,
    /// Duplicate filter retention window in tags.
    pub duplicate_window_tags: usize,
    /// Duplicate filter retention window in payload bytes.
    pub duplicate_window_bytes: usize,
    /// Minimum backwards timestamp jump that starts replay-offset matching.
    pub replay_backjump_threshold_ms: u32,
    /// Enable heuristic replay offset matching after a clock reset.
    pub replay_offset_matching: bool,
    /// Drop repeated sequence headers with identical codec configuration.
    pub drop_duplicate_sequence_headers: bool,
    /// Timestamp repair strategy.
    pub repair_strategy: FlvRepairStrategy,
    /// Sequence header change detection mode.
    pub sequence_header_change_mode: FlvSequenceHeaderChangeMode,
    /// Timeline continuity across splits.
    pub continuity_mode: FlvContinuityMode,
    /// Inject a keyframe index into FLV metadata.
    pub keyframe_index: bool,
}

impl Default for FlvFixSettings {
    fn default() -> Self {
        Self {
            duplicate_tag_filtering: true,
            duplicate_window_tags: 8 * 1024,
            duplicate_window_bytes: 16 * 1024 * 1024,
            replay_backjump_threshold_ms: 2_000,
            replay_offset_matching: false,
            drop_duplicate_sequence_headers: false,
            repair_strategy: FlvRepairStrategy::Relaxed,
            sequence_header_change_mode: FlvSequenceHeaderChangeMode::Crc32,
            continuity_mode: FlvContinuityMode::Reset,
            keyframe_index: true,
        }
    }
}

/// FLV timestamp repair strategy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum FlvRepairStrategy {
    /// Fix severe timestamp issues only.
    #[default]
    Relaxed,
    /// Enforce strict frame interval corrections.
    Strict,
}

/// FLV sequence-header change detection mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum FlvSequenceHeaderChangeMode {
    /// Compare the full payload checksum.
    #[default]
    Crc32,
    /// Compare the semantic codec configuration.
    SemanticSignature,
}

/// FLV timeline continuity mode across splits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum FlvContinuityMode {
    /// Keep a continuous timeline across segments.
    Continuous,
    /// Reset timestamps after each split.
    #[default]
    Reset,
}

/// HLS/DASH fix pipeline settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct HlsFixSettings {
    /// Defragment fragmented MP4 items.
    pub defragment: bool,
    /// Split output at HLS discontinuities.
    pub split_segments: bool,
    /// Apply size and duration segment limits in the pipeline.
    pub segment_limiter: bool,
}

impl Default for HlsFixSettings {
    fn default() -> Self {
        Self {
            defragment: true,
            split_segments: true,
            segment_limiter: true,
        }
    }
}

/// MP4 repair/validation settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Mp4FixSettings {
    /// Validate fragmented MP4 media against its init segment.
    pub validate_fragments: bool,
    /// Attempt to recover a truncated final fragment.
    pub recover_truncated: bool,
}

impl Default for Mp4FixSettings {
    fn default() -> Self {
        Self {
            validate_fragments: true,
            recover_truncated: false,
        }
    }
}

/// Repair/fix pipeline flags across containers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct FixSettings {
    /// Master switch for fix pipelines; raw mode also disables fixes.
    pub enabled: bool,
    /// FLV repair settings.
    pub flv: FlvFixSettings,
    /// HLS/DASH repair settings.
    pub hls: HlsFixSettings,
    /// MP4 settings.
    pub mp4: Mp4FixSettings,
}

impl Default for FixSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            flv: FlvFixSettings::default(),
            hls: HlsFixSettings::default(),
            mp4: Mp4FixSettings::default(),
        }
    }
}

impl FixSettings {
    /// Validate fix ranges.
    pub fn validate(&self) -> Result<(), EngineConfigError> {
        if self.flv.duplicate_tag_filtering
            && (self.flv.duplicate_window_tags == 0 || self.flv.duplicate_window_bytes == 0)
        {
            return Err(EngineConfigError::field(
                "fix.flv.duplicate_window",
                "duplicate filter windows must be positive when enabled",
            ));
        }
        if self.flv.replay_offset_matching && self.flv.replay_backjump_threshold_ms == 0 {
            return Err(EngineConfigError::field(
                "fix.flv.replay_backjump_threshold_ms",
                "must be positive when offset matching is enabled",
            ));
        }
        Ok(())
    }
}

/// Mesio engine settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct MesioSettings {
    /// Pipeline channel capacity.
    pub channel_size: usize,
    /// FLV download buffer size in bytes.
    pub flv_buffer_size_bytes: usize,
    /// FLV stall watchdog timeout; `None` or zero disables it.
    pub flv_media_stall_timeout_secs: Option<u64>,
    /// HLS concurrent segment downloads.
    pub hls_concurrency: u32,
    /// HLS initial playlist timeout in seconds.
    pub hls_playlist_fetch_timeout_secs: u64,
    /// Minimum HLS playlist refresh interval in seconds.
    pub hls_playlist_refresh_interval_secs: u64,
    /// Consecutive failed HLS playlist refresh retries.
    pub hls_playlist_retries: u32,
    /// HLS segment download timeout in seconds.
    pub hls_segment_timeout_secs: u64,
    /// HLS segment retry attempts.
    pub hls_segment_retries: u32,
    /// Total retry budget for one HLS segment; zero/None removes the cap.
    pub hls_segment_retry_deadline_secs: Option<u64>,
    /// HLS live stall watchdog timeout; None disables.
    pub hls_max_stall_secs: Option<u64>,
    /// DASH concurrent segment downloads per track.
    pub dash_concurrency: u32,
    /// DASH manifest fetch timeout in seconds.
    pub dash_manifest_timeout_secs: u64,
    /// Minimum DASH manifest refresh interval in seconds.
    pub dash_min_refresh_interval_secs: u64,
    /// Consecutive failed DASH manifest refresh retries.
    pub dash_manifest_retries: u32,
    /// DASH segment download timeout in seconds.
    pub dash_segment_timeout_secs: u64,
    /// DASH segment retry attempts.
    pub dash_segment_retries: u32,
    /// Include the video track in DASH recordings.
    pub dash_include_video: bool,
    /// Include separate audio tracks in DASH recordings.
    pub dash_include_audio: bool,
    /// Preferred DASH audio language tag.
    pub dash_audio_language: Option<String>,
    /// Base delay between segment retries in milliseconds.
    pub retry_delay_base_ms: u64,
    /// Cap on retry backoff in milliseconds.
    pub max_retry_delay_ms: u64,
}

impl Default for MesioSettings {
    fn default() -> Self {
        Self {
            channel_size: 64,
            flv_buffer_size_bytes: 64 * 1024,
            flv_media_stall_timeout_secs: Some(90),
            hls_concurrency: 3,
            hls_playlist_fetch_timeout_secs: 15,
            hls_playlist_refresh_interval_secs: 1,
            hls_playlist_retries: 5,
            hls_segment_timeout_secs: 10,
            hls_segment_retries: 3,
            hls_segment_retry_deadline_secs: Some(45),
            hls_max_stall_secs: Some(60),
            dash_concurrency: 5,
            dash_manifest_timeout_secs: 15,
            dash_min_refresh_interval_secs: 1,
            dash_manifest_retries: 5,
            dash_segment_timeout_secs: 10,
            dash_segment_retries: 3,
            dash_include_video: true,
            dash_include_audio: true,
            dash_audio_language: None,
            retry_delay_base_ms: 500,
            max_retry_delay_ms: 10_000,
        }
    }
}

impl MesioSettings {
    /// Validate ranges and timeouts.
    pub fn validate(&self) -> Result<(), EngineConfigError> {
        if self.channel_size == 0 {
            return Err(EngineConfigError::field(
                "mesio.channel_size",
                "must be positive",
            ));
        }
        if self.flv_buffer_size_bytes == 0 {
            return Err(EngineConfigError::field(
                "mesio.flv_buffer_size_bytes",
                "must be positive",
            ));
        }
        if self.flv_media_stall_timeout_secs == Some(0) {
            return Err(EngineConfigError::field(
                "mesio.flv_media_stall_timeout_secs",
                "must be positive or omitted",
            ));
        }
        if self.hls_concurrency == 0 || self.dash_concurrency == 0 {
            return Err(EngineConfigError::field(
                "mesio.concurrency",
                "download concurrency must be positive",
            ));
        }
        if self.hls_playlist_fetch_timeout_secs == 0
            || self.hls_playlist_refresh_interval_secs == 0
            || self.hls_segment_timeout_secs == 0
            || self.hls_max_stall_secs == Some(0)
            || self.hls_segment_retry_deadline_secs == Some(0)
        {
            return Err(EngineConfigError::field(
                "mesio.hls",
                "HLS timeouts and refresh intervals must be positive",
            ));
        }
        if self.dash_manifest_timeout_secs == 0
            || self.dash_min_refresh_interval_secs == 0
            || self.dash_segment_timeout_secs == 0
        {
            return Err(EngineConfigError::field(
                "mesio.dash",
                "DASH timeouts and refresh intervals must be positive",
            ));
        }
        if !self.dash_include_video && !self.dash_include_audio {
            return Err(EngineConfigError::field(
                "mesio.dash",
                "at least one DASH track must be included",
            ));
        }
        if let Some(language) = &self.dash_audio_language
            && (language.is_empty()
                || !language.split('-').all(|part| {
                    (1..=8).contains(&part.len()) && part.chars().all(|c| c.is_ascii_alphanumeric())
                }))
        {
            return Err(EngineConfigError::field(
                "mesio.dash_audio_language",
                "must be a language tag such as `en` or `pt-BR`",
            ));
        }
        if self.max_retry_delay_ms < self.retry_delay_base_ms {
            return Err(EngineConfigError::field(
                "mesio.max_retry_delay_ms",
                "must not be smaller than retry_delay_base_ms",
            ));
        }
        Ok(())
    }
}

/// Embedded FFmpeg engine settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct FfmpegSettings {
    /// Extra input demuxer options passed as key/value pairs.
    pub input_options: BTreeMap<String, String>,
    /// Additional input arguments (validated, no NUL/CR/LF).
    pub extra_input_args: Vec<String>,
    /// Probe size in bytes.
    pub probe_size_bytes: u64,
    /// Analysis duration in microseconds.
    pub analyze_duration_us: u64,
    /// Reconnect on network drops.
    pub reconnect: bool,
    /// Reconnect base delay in seconds.
    pub reconnect_delay_secs: u64,
    /// Maximum reconnect attempts.
    pub max_reconnect_retries: u32,
    /// Socket read/write timeout in seconds.
    pub rw_timeout_secs: u64,
    /// Maximum muxing queue size in packets.
    pub max_muxing_queue_size: u32,
}

impl Default for FfmpegSettings {
    fn default() -> Self {
        Self {
            input_options: BTreeMap::new(),
            extra_input_args: Vec::new(),
            probe_size_bytes: 5 * 1024 * 1024,
            analyze_duration_us: 5_000_000,
            reconnect: true,
            reconnect_delay_secs: 2,
            max_reconnect_retries: 5,
            rw_timeout_secs: 30,
            max_muxing_queue_size: 4096,
        }
    }
}

impl FfmpegSettings {
    /// Validate FFmpeg options and argument safety.
    pub fn validate(&self) -> Result<(), EngineConfigError> {
        if self.probe_size_bytes == 0 {
            return Err(EngineConfigError::field(
                "ffmpeg.probe_size_bytes",
                "must be positive",
            ));
        }
        if self.analyze_duration_us == 0 {
            return Err(EngineConfigError::field(
                "ffmpeg.analyze_duration_us",
                "must be positive",
            ));
        }
        if self.reconnect && self.reconnect_delay_secs == 0 {
            return Err(EngineConfigError::field(
                "ffmpeg.reconnect_delay_secs",
                "must be positive when reconnect is enabled",
            ));
        }
        if self.rw_timeout_secs == 0 {
            return Err(EngineConfigError::field(
                "ffmpeg.rw_timeout_secs",
                "must be positive",
            ));
        }
        if self.max_muxing_queue_size == 0 {
            return Err(EngineConfigError::field(
                "ffmpeg.max_muxing_queue_size",
                "must be positive",
            ));
        }
        for (key, value) in &self.input_options {
            if key.trim().is_empty()
                || key.chars().any(|ch| ch.is_control() || ch == '=')
                || value.chars().any(|ch| ch.is_control())
            {
                return Err(EngineConfigError::field(
                    "ffmpeg.input_options",
                    "options must not contain control characters",
                ));
            }
        }
        for arg in &self.extra_input_args {
            if arg.chars().any(|ch| ch == '\0' || ch == '\r' || ch == '\n') {
                return Err(EngineConfigError::field(
                    "ffmpeg.extra_input_args",
                    "arguments must not contain NUL or line breaks",
                ));
            }
        }
        Ok(())
    }
}

/// CDN source ranking, comparison and failover settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct CdnSettings {
    /// Preferred CDN hosts or host suffixes, in priority order.
    pub preferred_hosts: Vec<String>,
    /// Hosts/URLs that must never be selected.
    pub blacklisted_hosts: Vec<String>,
    /// Compare candidate sources (probe latency/health) before selecting.
    pub compare_sources: bool,
    /// Per-candidate comparison timeout in seconds.
    pub comparison_timeout_secs: u64,
    /// Bytes sampled from each candidate during comparison.
    pub comparison_sample_bytes: u64,
    /// Fail over to the next source when the active source fails.
    pub failover_enabled: bool,
    /// Additional candidate source URLs supplied by configuration.
    pub candidate_urls: Vec<String>,
    /// Maximum candidate sources considered; zero means unlimited.
    pub max_sources: u32,
}

impl Default for CdnSettings {
    fn default() -> Self {
        Self {
            preferred_hosts: Vec::new(),
            blacklisted_hosts: Vec::new(),
            compare_sources: false,
            comparison_timeout_secs: 5,
            comparison_sample_bytes: 256 * 1024,
            failover_enabled: true,
            candidate_urls: Vec::new(),
            max_sources: 16,
        }
    }
}

impl CdnSettings {
    /// Validate CDN settings.
    pub fn validate(&self) -> Result<(), EngineConfigError> {
        for rule in self
            .preferred_hosts
            .iter()
            .chain(self.blacklisted_hosts.iter())
        {
            if rule.trim().is_empty()
                || rule.chars().any(|ch| ch.is_control() || ch.is_whitespace())
            {
                return Err(EngineConfigError::field(
                    "cdn.hosts",
                    "host rules must be non-empty without whitespace",
                ));
            }
        }
        if self.compare_sources
            && (self.comparison_timeout_secs == 0 || self.comparison_sample_bytes == 0)
        {
            return Err(EngineConfigError::field(
                "cdn.comparison",
                "comparison timeout and sample size must be positive",
            ));
        }
        for url in &self.candidate_urls {
            let trimmed = url.trim();
            if !(trimmed.starts_with("http://") || trimmed.starts_with("https://"))
                || trimmed
                    .chars()
                    .any(|ch| ch.is_control() || ch.is_whitespace())
            {
                return Err(EngineConfigError::field(
                    "cdn.candidate_urls",
                    "candidate URLs must be http(s) URLs",
                ));
            }
        }
        Ok(())
    }

    /// Whether `url` matches any blacklist rule.
    pub fn is_blacklisted(&self, url: &str) -> bool {
        self.blacklisted_hosts
            .iter()
            .any(|rule| url_matches_host_rule(url, rule))
    }

    /// Whether `url` matches a preferred prefix and its priority index.
    pub fn preferred_rank(&self, url: &str) -> Option<usize> {
        self.preferred_hosts
            .iter()
            .position(|rule| url_matches_host_rule(url, rule))
    }

    /// Filter blacklisted sources, remove duplicates and order preferred hosts first.
    pub fn order_sources(&self, urls: &[String]) -> Vec<String> {
        let mut seen = Vec::new();
        let mut eligible = Vec::new();
        for url in urls {
            let trimmed = url.trim();
            if trimmed.is_empty() || self.is_blacklisted(trimmed) {
                continue;
            }
            if seen.iter().any(|existing| existing == trimmed) {
                continue;
            }
            seen.push(trimmed.to_string());
            eligible.push(trimmed.to_string());
        }
        eligible.sort_by_key(|url| {
            (
                self.preferred_rank(url).unwrap_or(usize::MAX),
                // Stable fallback order preserved by index lookup.
                seen.iter()
                    .position(|item| item == url)
                    .unwrap_or(usize::MAX),
            )
        });
        if self.max_sources > 0 {
            eligible.truncate(self.max_sources as usize);
        }
        eligible
    }
}

fn url_host(url: &str) -> Option<&str> {
    let after_scheme = url.split_once("://").map_or(url, |(_, rest)| rest);
    let authority = after_scheme
        .split(['/', '?', '#'])
        .next()
        .unwrap_or(after_scheme);
    let host_port = authority.rsplit('@').next().unwrap_or(authority);
    if host_port.starts_with('[') {
        return host_port
            .split_once(']')
            .map(|(host, _)| &host[1..])
            .filter(|host| !host.is_empty());
    }
    host_port.split(':').next().filter(|host| !host.is_empty())
}

fn url_matches_host_rule(url: &str, rule: &str) -> bool {
    let rule = rule.trim();
    if rule.is_empty() {
        return false;
    }
    if rule.contains("://") {
        return url
            .to_ascii_lowercase()
            .starts_with(&rule.to_ascii_lowercase());
    }
    if rule.contains('/') {
        return url
            .to_ascii_lowercase()
            .contains(&rule.to_ascii_lowercase());
    }
    let Some(host) = url_host(url) else {
        return false;
    };
    let host = host.to_ascii_lowercase();
    let rule = rule.to_ascii_lowercase();
    let normalized = rule
        .strip_prefix("*.")
        .or_else(|| rule.strip_prefix('.'))
        .unwrap_or(&rule);
    if let Some(rest) = rule.strip_prefix("*.") {
        return host == normalized || host.ends_with(&format!(".{rest}"));
    }
    if rule.starts_with('.') {
        return host.ends_with(&normalized) && host.len() > normalized.len();
    }
    host == normalized || host.ends_with(&format!(".{normalized}"))
}

/// URL refresh settings for expiring signed stream URLs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct UrlRefreshSettings {
    /// Enable proactive and reactive URL refresh.
    pub enabled: bool,
    /// Refresh lead time before a known expiry, in seconds.
    pub lead_secs: u64,
    /// Delay between refresh attempts and minimum swap interval.
    pub retry_interval_secs: u64,
    /// Maximum refresh attempts for one URL.
    pub max_attempts: u32,
}

impl Default for UrlRefreshSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            lead_secs: 600,
            retry_interval_secs: 60,
            max_attempts: 3,
        }
    }
}

impl UrlRefreshSettings {
    /// Validate refresh settings.
    pub fn validate(&self) -> Result<(), EngineConfigError> {
        if self.enabled
            && (self.lead_secs == 0 || self.retry_interval_secs == 0 || self.max_attempts == 0)
        {
            return Err(EngineConfigError::field(
                "url_refresh",
                "lead, retry interval and max attempts must be positive when enabled",
            ));
        }
        Ok(())
    }
}

/// Segment/file split settings for lossless and manual splitting.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SplitSettings {
    /// Enable automatic splitting and manual/title-change boundaries.
    pub enabled: bool,
    /// Maximum output file size in bytes; zero disables the size limit.
    pub max_file_size_bytes: u64,
    /// Maximum output duration in seconds; None uses the recording plan duration.
    pub max_duration_secs: Option<u64>,
    /// Split only at lossless keyframe/fragment boundaries.
    pub lossless: bool,
    /// Split at a safe boundary after a stream title change.
    pub split_on_title_change: bool,
    /// Allow manual split requests while recording.
    pub manual_split_enabled: bool,
}

impl Default for SplitSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            max_file_size_bytes: 0,
            max_duration_secs: None,
            lossless: true,
            split_on_title_change: true,
            manual_split_enabled: true,
        }
    }
}

impl SplitSettings {
    /// Validate split settings.
    pub fn validate(&self) -> Result<(), EngineConfigError> {
        if self.max_duration_secs == Some(0) {
            return Err(EngineConfigError::field(
                "split.max_duration_secs",
                "must be positive or omitted",
            ));
        }
        if !self.enabled && (self.split_on_title_change || self.manual_split_enabled) {
            // Flags are ignored when splitting is disabled; not an error.
        }
        Ok(())
    }
}

/// Complete engine configuration for one recording or direct download.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct EngineConfig {
    /// Selected engine implementation.
    pub kind: EngineKind,
    /// Protocol selection; `Auto` detects from URL/response.
    pub protocol: Protocol,
    /// Mesio-specific settings.
    pub mesio: MesioSettings,
    /// FFmpeg-specific settings.
    pub ffmpeg: FfmpegSettings,
    /// Repair/fix pipeline settings.
    pub fix: FixSettings,
    /// Raw mode downloads media without applying fix/repair pipelines.
    pub raw_mode: bool,
    /// DRM/CENC key provider settings.
    pub drm: DrmKeyProviderConfig,
    /// CDN preference/blacklist/comparison/failover settings.
    pub cdn: CdnSettings,
    /// Expiring URL refresh settings.
    pub url_refresh: UrlRefreshSettings,
    /// Segment split settings.
    pub split: SplitSettings,
    /// Output naming template settings.
    pub output: OutputTemplateSettings,
    /// Shared HTTP request settings.
    pub http: HttpRequestSettings,
}

impl Default for EngineConfig {
    fn default() -> Self {
        Self {
            kind: EngineKind::Mesio,
            protocol: Protocol::Auto,
            mesio: MesioSettings::default(),
            ffmpeg: FfmpegSettings::default(),
            fix: FixSettings::default(),
            raw_mode: false,
            drm: DrmKeyProviderConfig::default(),
            cdn: CdnSettings::default(),
            url_refresh: UrlRefreshSettings::default(),
            split: SplitSettings::default(),
            output: OutputTemplateSettings::default(),
            http: HttpRequestSettings::default(),
        }
    }
}

impl EngineConfig {
    /// Validate every section of the engine configuration.
    pub fn validate(&self) -> Result<(), EngineConfigError> {
        self.mesio.validate()?;
        self.ffmpeg.validate()?;
        self.fix.validate()?;
        self.drm.validate()?;
        self.cdn.validate()?;
        self.url_refresh.validate()?;
        self.split.validate()?;
        self.http.validate()?;
        self.output
            .validate()
            .map_err(EngineConfigError::Template)?;
        let protocol_supported = match self.kind {
            EngineKind::Mesio => self.protocol.supports_mesio(),
            EngineKind::Ffmpeg => self.protocol.supports_ffmpeg(),
        };
        if !protocol_supported {
            return Err(EngineConfigError::field(
                "protocol",
                "protocol is not supported by the selected engine",
            ));
        }
        Ok(())
    }

    /// Whether fix pipelines are active (disabled by raw mode).
    pub const fn effective_fix_enabled(&self) -> bool {
        self.fix.enabled && !self.raw_mode
    }

    /// Render the configured output template.
    pub fn render_output(&self, context: &OutputTemplateContext) -> Result<String, TemplateError> {
        self.output.render(context)
    }
}

/// Scope of a persisted engine configuration profile.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum EngineScope {
    /// Global default override.
    Global,
    /// Direct download specific default.
    DirectDownload,
    /// Platform-specific override, e.g. `douyin`.
    Platform(String),
    /// Room-specific override.
    Room(Uuid),
    /// Naming template-specific override.
    Template(String),
}

impl EngineScope {
    /// Database scope kind key.
    pub fn scope_kind(&self) -> &'static str {
        match self {
            Self::Global => "global",
            Self::DirectDownload => "direct_download",
            Self::Platform(_) => "platform",
            Self::Room(_) => "room",
            Self::Template(_) => "template",
        }
    }

    /// Database scope reference value (empty for global/direct download).
    pub fn scope_ref(&self) -> String {
        match self {
            Self::Global | Self::DirectDownload => String::new(),
            Self::Platform(value) | Self::Template(value) => value.clone(),
            Self::Room(id) => id.to_string(),
        }
    }

    /// Rebuild a scope from database columns.
    pub fn from_parts(kind: &str, reference: &str) -> Result<Self, String> {
        match kind {
            "global" => Ok(Self::Global),
            "direct_download" => Ok(Self::DirectDownload),
            "platform" => {
                if reference.trim().is_empty() {
                    Err("platform scope requires a reference".to_string())
                } else {
                    Ok(Self::Platform(reference.to_string()))
                }
            }
            "template" => {
                if reference.trim().is_empty() {
                    Err("template scope requires a reference".to_string())
                } else {
                    Ok(Self::Template(reference.to_string()))
                }
            }
            "room" => Uuid::parse_str(reference)
                .map(Self::Room)
                .map_err(|_| "room scope reference is not a UUID".to_string()),
            other => Err(format!("unknown engine scope kind: {other}")),
        }
    }
}

/// Persisted engine configuration profile.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EngineConfigRecord {
    /// Profile identifier.
    pub id: Uuid,
    /// Human-readable name.
    pub name: String,
    /// Scope this profile applies to.
    pub scope: EngineScope,
    /// Validated engine configuration.
    pub config: EngineConfig,
    /// Creation time.
    pub created_at: DateTime<Utc>,
    /// Last update time.
    pub updated_at: DateTime<Utc>,
}

impl EngineConfigRecord {
    /// Create a new profile with a generated identifier.
    pub fn new(
        name: impl Into<String>,
        scope: EngineScope,
        config: EngineConfig,
        now: DateTime<Utc>,
    ) -> Self {
        Self {
            id: Uuid::now_v7(),
            name: name.into(),
            scope,
            config,
            created_at: now,
            updated_at: now,
        }
    }
}

/// Persistence port for engine configuration profiles.
#[async_trait]
pub trait EngineConfigRepository: Send + Sync {
    /// Insert a new profile; a duplicate scope returns `AlreadyExists`.
    async fn insert(&self, record: &EngineConfigRecord) -> Result<(), RepositoryError>;
    /// Update an existing profile; returns whether a row changed.
    async fn update(&self, record: &EngineConfigRecord) -> Result<bool, RepositoryError>;
    /// Delete a profile; returns whether a row existed.
    async fn delete(&self, id: Uuid) -> Result<bool, RepositoryError>;
    /// Find a profile by identifier.
    async fn find(&self, id: Uuid) -> Result<Option<EngineConfigRecord>, RepositoryError>;
    /// Find the profile for an exact scope.
    async fn find_by_scope(
        &self,
        scope: &EngineScope,
    ) -> Result<Option<EngineConfigRecord>, RepositoryError>;
    /// List profiles newest first.
    async fn list(
        &self,
        limit: u32,
        offset: u64,
    ) -> Result<Vec<EngineConfigRecord>, RepositoryError>;
}

/// Query used to resolve the effective engine configuration for an operation.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EngineQuery {
    /// Platform identifier.
    pub platform: Option<String>,
    /// Room identifier.
    pub room_id: Option<Uuid>,
    /// Naming template identifier.
    pub template: Option<String>,
    /// Whether this is a direct download operation.
    pub direct_download: bool,
}

/// Layered engine selection mapping scopes to configurations.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct EngineSelectionConfig {
    /// Fallback configuration when no scope matches.
    pub default: EngineConfig,
    /// Global override.
    pub global: Option<EngineConfig>,
    /// Direct-download override.
    pub direct_download: Option<EngineConfig>,
    /// Platform overrides keyed by platform identifier.
    pub platforms: BTreeMap<String, EngineConfig>,
    /// Room overrides keyed by room identifier.
    pub rooms: BTreeMap<Uuid, EngineConfig>,
    /// Template overrides keyed by template identifier.
    pub templates: BTreeMap<String, EngineConfig>,
}

impl EngineSelectionConfig {
    /// Validate every configuration layer.
    pub fn validate(&self) -> Result<(), EngineConfigError> {
        self.default.validate()?;
        for (name, config) in [
            ("global", self.global.as_ref()),
            ("direct_download", self.direct_download.as_ref()),
        ] {
            if let Some(config) = config {
                config
                    .validate()
                    .map_err(|error| prefix_error(name, error))?;
            }
        }
        for (key, config) in &self.platforms {
            config
                .validate()
                .map_err(|error| prefix_error(&format!("platforms.{key}"), error))?;
        }
        for (key, config) in &self.rooms {
            config
                .validate()
                .map_err(|error| prefix_error(&format!("rooms.{key}"), error))?;
        }
        for (key, config) in &self.templates {
            config
                .validate()
                .map_err(|error| prefix_error(&format!("templates.{key}"), error))?;
        }
        Ok(())
    }

    /// Resolve the most specific matching engine configuration.
    ///
    /// Precedence: room > template > platform > direct download > global > default.
    pub fn resolve(&self, query: &EngineQuery) -> EngineConfig {
        if let Some(room_id) = query.room_id
            && let Some(config) = self.rooms.get(&room_id)
        {
            return config.clone();
        }
        if let Some(template) = query.template.as_deref()
            && let Some(config) = self.templates.get(template)
        {
            return config.clone();
        }
        if let Some(platform) = query.platform.as_deref()
            && let Some(config) = self.platforms.get(platform)
        {
            return config.clone();
        }
        if query.direct_download
            && let Some(config) = &self.direct_download
        {
            return config.clone();
        }
        if let Some(config) = &self.global {
            return config.clone();
        }
        self.default.clone()
    }
}

fn prefix_error(prefix: &str, error: EngineConfigError) -> EngineConfigError {
    match error {
        EngineConfigError::InvalidField { field, reason } => EngineConfigError::InvalidField {
            field: format!("{prefix}.{field}"),
            reason,
        },
        EngineConfigError::Template(error) => EngineConfigError::Template(error),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn engine_and_protocol_parse_roundtrip() {
        for engine in [EngineKind::Mesio, EngineKind::Ffmpeg] {
            assert_eq!(engine.as_str().parse::<EngineKind>().unwrap(), engine);
        }
        for protocol in [Protocol::Auto, Protocol::Hls, Protocol::Flv, Protocol::Dash] {
            assert_eq!(protocol.as_str().parse::<Protocol>().unwrap(), protocol);
        }
        assert!("ffmpeg-next".parse::<EngineKind>().is_ok());
        assert!("m3u8".parse::<Protocol>().is_ok());
        assert!("invalid".parse::<EngineKind>().is_err());
        assert!("invalid".parse::<Protocol>().is_err());
    }

    #[test]
    fn default_config_validates_and_effective_fix_respects_raw_mode() {
        let mut config = EngineConfig::default();
        assert!(config.validate().is_ok());
        assert!(config.effective_fix_enabled());
        config.raw_mode = true;
        assert!(!config.effective_fix_enabled());
    }

    #[test]
    fn config_validation_rejects_bad_values() {
        let mut config = EngineConfig::default();
        config.mesio.hls_concurrency = 0;
        assert!(config.validate().is_err());

        let mut config = EngineConfig::default();
        config.http.headers.insert("Bad Header".into(), "x".into());
        assert!(config.validate().is_err());

        let mut config = EngineConfig::default();
        config
            .http
            .headers
            .insert("X-Test".into(), "bad\r\nvalue".into());
        assert!(config.validate().is_err());

        let mut config = EngineConfig::default();
        config.http.force_ipv4 = true;
        config.http.force_ipv6 = true;
        assert!(config.validate().is_err());

        let config = EngineConfig {
            drm: DrmKeyProviderConfig::Static {
                key_specs: vec!["not-a-key".into()],
                key_file: None,
            },
            ..EngineConfig::default()
        };
        assert!(config.validate().is_err());

        let config = EngineConfig {
            split: SplitSettings {
                max_duration_secs: Some(0),
                ..SplitSettings::default()
            },
            ..EngineConfig::default()
        };
        assert!(config.validate().is_err());

        let mut config = EngineConfig::default();
        config.output.template = "../{title}".into();
        assert!(config.validate().is_err());
    }

    #[test]
    fn drm_config_is_valid_and_debug_redacts_secrets() {
        let kid = "00112233445566778899aabbccddeeff";
        let key = "ffeeddccbbaa99887766554433221100";
        let drm = DrmKeyProviderConfig::Static {
            key_specs: vec![format!("{kid}:{key}")],
            key_file: None,
        };
        assert!(drm.validate().is_ok());
        let rendered = format!("{drm:?}");
        assert!(!rendered.contains(key));
        assert!(rendered.contains("key_count"));

        let http = DrmKeyProviderConfig::Http {
            url: "https://keys.example/kid/{kid}".into(),
            headers: BTreeMap::from([("Authorization".into(), "Bearer secret".into())]),
            timeout_secs: 5,
        };
        assert!(http.validate().is_ok());
        let rendered = format!("{http:?}");
        assert!(!rendered.contains("secret"));

        let mut settings = HttpRequestSettings::default();
        settings
            .headers
            .insert("Authorization".into(), "Bearer secret".into());
        settings.cookies = Some("session=secret".into());
        let rendered = format!("{settings:?}");
        assert!(!rendered.contains("secret"));
    }

    #[test]
    fn cdn_settings_filter_order_and_blacklist_sources() {
        let cdn = CdnSettings {
            preferred_hosts: vec!["preferred.example".into(), "*.cdn.example".into()],
            blacklisted_hosts: vec!["bad.example".into(), "*.blocked.example".into()],
            max_sources: 3,
            ..CdnSettings::default()
        };
        let sources = vec![
            "https://other.example/live.m3u8".to_string(),
            "https://bad.example/live.m3u8".to_string(),
            "https://preferred.example/live.m3u8".to_string(),
            "https://a.cdn.example/live.m3u8".to_string(),
            "https://other.example/live.m3u8".to_string(),
            "https://x.blocked.example/live.m3u8".to_string(),
        ];
        let ordered = cdn.order_sources(&sources);
        assert_eq!(
            ordered,
            vec![
                "https://preferred.example/live.m3u8",
                "https://a.cdn.example/live.m3u8",
                "https://other.example/live.m3u8"
            ]
        );
        assert!(cdn.is_blacklisted("https://bad.example/x"));
        assert!(cdn.is_blacklisted("https://x.blocked.example/x"));
        assert!(!cdn.is_blacklisted("https://notbad.example/x"));
    }

    #[test]
    fn engine_selection_resolves_scope_precedence() {
        let mut selection = EngineSelectionConfig::default();
        let room_id = Uuid::now_v7();
        let room = EngineConfig {
            kind: EngineKind::Ffmpeg,
            ..EngineConfig::default()
        };
        selection.rooms.insert(room_id, room);
        let template = EngineConfig {
            raw_mode: true,
            ..EngineConfig::default()
        };
        selection.templates.insert("short".into(), template);
        let platform = EngineConfig {
            protocol: Protocol::Hls,
            ..EngineConfig::default()
        };
        selection.platforms.insert("douyin".into(), platform);
        let direct = EngineConfig {
            protocol: Protocol::Dash,
            ..EngineConfig::default()
        };
        selection.direct_download = Some(direct);

        let resolved = selection.resolve(&EngineQuery {
            platform: Some("douyin".into()),
            room_id: Some(room_id),
            template: Some("short".into()),
            direct_download: true,
        });
        assert_eq!(resolved.kind, EngineKind::Ffmpeg);

        let resolved = selection.resolve(&EngineQuery {
            platform: Some("douyin".into()),
            template: Some("short".into()),
            ..EngineQuery::default()
        });
        assert!(resolved.raw_mode);

        let resolved = selection.resolve(&EngineQuery {
            platform: Some("douyin".into()),
            direct_download: true,
            ..EngineQuery::default()
        });
        assert_eq!(resolved.protocol, Protocol::Hls);

        let resolved = selection.resolve(&EngineQuery {
            direct_download: true,
            ..EngineQuery::default()
        });
        assert_eq!(resolved.protocol, Protocol::Dash);

        let resolved = selection.resolve(&EngineQuery::default());
        assert_eq!(resolved.kind, EngineKind::Mesio);
        assert!(selection.validate().is_ok());
    }

    #[test]
    fn engine_scope_roundtrips_database_parts() {
        let room = Uuid::now_v7();
        for scope in [
            EngineScope::Global,
            EngineScope::DirectDownload,
            EngineScope::Platform("douyin".into()),
            EngineScope::Room(room),
            EngineScope::Template("short".into()),
        ] {
            let parsed = EngineScope::from_parts(scope.scope_kind(), &scope.scope_ref()).unwrap();
            assert_eq!(parsed, scope);
        }
        assert!(EngineScope::from_parts("room", "not-a-uuid").is_err());
        assert!(EngineScope::from_parts("unknown", "").is_err());
    }

    #[test]
    fn url_refresh_and_split_validation() {
        let refresh = UrlRefreshSettings::default();
        assert!(refresh.validate().is_ok());
        let refresh = UrlRefreshSettings {
            enabled: true,
            ..UrlRefreshSettings::default()
        };
        assert!(refresh.validate().is_ok());
        let refresh = UrlRefreshSettings {
            enabled: true,
            max_attempts: 0,
            ..UrlRefreshSettings::default()
        };
        assert!(refresh.validate().is_err());

        let split = SplitSettings {
            max_duration_secs: Some(0),
            ..SplitSettings::default()
        };
        assert!(split.validate().is_err());
        let split = SplitSettings {
            max_duration_secs: Some(60),
            max_file_size_bytes: 1024,
            ..SplitSettings::default()
        };
        assert!(split.validate().is_ok());
    }
}
