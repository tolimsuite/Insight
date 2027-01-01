//! Recording engine selection and engine-specific settings.

use std::collections::BTreeMap;
use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::ConfigurationError;

/// Smallest accepted Mesio read-buffer size (64 KiB).
pub const MIN_MESIO_BUFFER_SIZE: usize = 64 * 1024;
/// Largest accepted Mesio read-buffer size (64 MiB).
pub const MAX_MESIO_BUFFER_SIZE: usize = 64 * 1024 * 1024;
/// Largest accepted engine timeout.
pub const MAX_ENGINE_TIMEOUT_SECS: u32 = 3600;

/// Recording engine selected for a room.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RecordingEngine {
    /// Embedded Mesio FLV/HLS downloader.
    #[default]
    Mesio,
    /// Embedded FFmpeg recorder.
    Ffmpeg,
}

impl RecordingEngine {
    /// Stable lowercase identifier.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Mesio => "mesio",
            Self::Ffmpeg => "ffmpeg",
        }
    }
}

impl fmt::Display for RecordingEngine {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

impl FromStr for RecordingEngine {
    type Err = ConfigurationError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value.trim().to_ascii_lowercase().as_str() {
            "mesio" => Ok(Self::Mesio),
            "ffmpeg" => Ok(Self::Ffmpeg),
            other => Err(ConfigurationError::field(
                "download_engine",
                format!("unsupported recording engine `{other}`"),
            )),
        }
    }
}

fn default_mesio_buffer_size() -> usize {
    MIN_MESIO_BUFFER_SIZE
}

fn default_true() -> bool {
    true
}

fn default_ffmpeg_timeout() -> u32 {
    30
}

fn default_ffmpeg_graceful_stop() -> u32 {
    60
}

/// Structured Mesio engine settings.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MesioSettings {
    /// Initial FLV read-buffer capacity in bytes.
    pub buffer_size: usize,
    /// Enable FLV fixing.
    pub fix_flv: bool,
    /// Enable HLS fixing.
    pub fix_hls: bool,
    /// Enable DASH fixing.
    pub fix_dash: bool,
    /// Forward-compatible engine-specific options that are not modelled yet.
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

impl Default for MesioSettings {
    fn default() -> Self {
        Self {
            buffer_size: default_mesio_buffer_size(),
            fix_flv: default_true(),
            fix_hls: default_true(),
            fix_dash: default_true(),
            extra: BTreeMap::new(),
        }
    }
}

impl MesioSettings {
    /// Validate Mesio settings.
    pub fn validate(&self) -> Result<(), ConfigurationError> {
        if !(MIN_MESIO_BUFFER_SIZE..=MAX_MESIO_BUFFER_SIZE).contains(&self.buffer_size) {
            return Err(ConfigurationError::field(
                "mesio.buffer_size",
                format!(
                    "buffer size must be between {MIN_MESIO_BUFFER_SIZE} and {MAX_MESIO_BUFFER_SIZE} bytes"
                ),
            ));
        }
        if self.extra.keys().any(|key| key.trim().is_empty()) {
            return Err(ConfigurationError::field(
                "mesio.extra",
                "extra option keys must not be empty",
            ));
        }
        Ok(())
    }

    /// Parse a Mesio settings object from a merged override value.
    pub fn from_overrides(value: &Value) -> Result<Self, ConfigurationError> {
        if value.is_null() {
            return Ok(Self::default());
        }
        if !value.is_object() {
            return Err(ConfigurationError::field(
                "engine_overrides.mesio",
                "engine override must be an object",
            ));
        }
        let settings: Self = serde_json::from_value(value.clone()).map_err(|error| {
            ConfigurationError::field(
                "engine_overrides.mesio",
                format!("invalid Mesio engine override: {error}"),
            )
        })?;
        settings.validate()?;
        Ok(settings)
    }
}

/// Structured FFmpeg engine settings.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FfmpegSettings {
    /// Optional external binary path; `None` uses the embedded recorder.
    pub binary_path: Option<String>,
    /// Additional input arguments passed before the input URL.
    pub input_args: Vec<String>,
    /// Additional output arguments passed before the output target.
    pub output_args: Vec<String>,
    /// Connection timeout in seconds.
    pub timeout_secs: u32,
    /// Graceful stop timeout in seconds before the process is killed.
    pub graceful_stop_timeout_secs: u32,
    /// Optional HTTP user agent.
    pub user_agent: Option<String>,
    /// Forward-compatible engine-specific options that are not modelled yet.
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

impl Default for FfmpegSettings {
    fn default() -> Self {
        Self {
            binary_path: None,
            input_args: Vec::new(),
            output_args: Vec::new(),
            timeout_secs: default_ffmpeg_timeout(),
            graceful_stop_timeout_secs: default_ffmpeg_graceful_stop(),
            user_agent: None,
            extra: BTreeMap::new(),
        }
    }
}

impl FfmpegSettings {
    /// Validate FFmpeg settings.
    pub fn validate(&self) -> Result<(), ConfigurationError> {
        if self.timeout_secs == 0 || self.timeout_secs > MAX_ENGINE_TIMEOUT_SECS {
            return Err(ConfigurationError::field(
                "ffmpeg.timeout_secs",
                format!("timeout must be between 1 and {MAX_ENGINE_TIMEOUT_SECS} seconds"),
            ));
        }
        if self.graceful_stop_timeout_secs == 0
            || self.graceful_stop_timeout_secs > MAX_ENGINE_TIMEOUT_SECS
        {
            return Err(ConfigurationError::field(
                "ffmpeg.graceful_stop_timeout_secs",
                format!(
                    "graceful stop timeout must be between 1 and {MAX_ENGINE_TIMEOUT_SECS} seconds"
                ),
            ));
        }
        if self
            .binary_path
            .as_deref()
            .is_some_and(|path| path.trim().is_empty())
        {
            return Err(ConfigurationError::field(
                "ffmpeg.binary_path",
                "binary path must not be empty",
            ));
        }
        if self
            .user_agent
            .as_deref()
            .is_some_and(|agent| agent.trim().is_empty())
        {
            return Err(ConfigurationError::field(
                "ffmpeg.user_agent",
                "user agent must not be empty",
            ));
        }
        if self.extra.keys().any(|key| key.trim().is_empty()) {
            return Err(ConfigurationError::field(
                "ffmpeg.extra",
                "extra option keys must not be empty",
            ));
        }
        Ok(())
    }

    /// Parse an FFmpeg settings object from a merged override value.
    pub fn from_overrides(value: &Value) -> Result<Self, ConfigurationError> {
        if value.is_null() {
            return Ok(Self::default());
        }
        if !value.is_object() {
            return Err(ConfigurationError::field(
                "engine_overrides.ffmpeg",
                "engine override must be an object",
            ));
        }
        let settings: Self = serde_json::from_value(value.clone()).map_err(|error| {
            ConfigurationError::field(
                "engine_overrides.ffmpeg",
                format!("invalid FFmpeg engine override: {error}"),
            )
        })?;
        settings.validate()?;
        Ok(settings)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn engine_round_trips_through_text() {
        assert_eq!(
            "mesio".parse::<RecordingEngine>().unwrap(),
            RecordingEngine::Mesio
        );
        assert_eq!(
            "FFMPEG".parse::<RecordingEngine>().unwrap(),
            RecordingEngine::Ffmpeg
        );
        assert!("streamlink".parse::<RecordingEngine>().is_err());
    }

    #[test]
    fn parses_overrides_and_keeps_unknown_fields() {
        let mesio =
            MesioSettings::from_overrides(&json!({"fix_hls": false, "custom": {"a": 1}})).unwrap();
        assert!(!mesio.fix_hls);
        assert_eq!(mesio.extra.get("custom"), Some(&json!({"a": 1})));

        let ffmpeg = FfmpegSettings::from_overrides(
            &json!({"timeout_secs": 45, "output_args": ["-c copy"]}),
        )
        .unwrap();
        assert_eq!(ffmpeg.timeout_secs, 45);
        assert_eq!(ffmpeg.output_args, vec!["-c copy"]);
    }

    #[test]
    fn rejects_invalid_engine_overrides() {
        assert!(MesioSettings::from_overrides(&json!([])).is_err());
        assert!(MesioSettings::from_overrides(&json!({"buffer_size": 10})).is_err());
        assert!(FfmpegSettings::from_overrides(&json!({"timeout_secs": 0})).is_err());
    }
}
