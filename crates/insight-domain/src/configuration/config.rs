//! Four-level configuration hierarchy and effective configuration resolution.

use std::collections::BTreeMap;
use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use uuid::Uuid;

use super::ConfigurationError;
use super::account::AccountSelectionPolicy;
use super::concurrency::{ConcurrencyPatch, ConcurrencySettings};
use super::engine::{FfmpegSettings, MesioSettings, RecordingEngine};
use super::proxy::ProxyRoute;

/// Smallest accepted polling interval in seconds.
pub const MIN_POLL_INTERVAL_SECS: u32 = 1;
/// Largest accepted polling interval in seconds.
pub const MAX_POLL_INTERVAL_SECS: u32 = 86_400;
/// Default polling interval in seconds.
pub const DEFAULT_POLL_INTERVAL_SECS: u32 = 60;
/// Largest accepted segment duration in seconds (7 days); zero means unlimited.
pub const MAX_SEGMENT_DURATION_SECS: u32 = 7 * 24 * 60 * 60;
/// Default maximum segment size (8 GiB).
pub const DEFAULT_MAX_SEGMENT_SIZE_BYTES: u64 = 8 * 1024 * 1024 * 1024;
/// Default minimum segment size (1 MiB).
pub const DEFAULT_MIN_SEGMENT_SIZE_BYTES: u64 = 1024 * 1024;
/// Largest accepted segment size (1 TiB).
pub const MAX_SEGMENT_SIZE_BYTES: u64 = 1024 * 1024 * 1024 * 1024;
const MAX_OUTPUT_DIRECTORY_CHARS: usize = 2048;

/// Recording container format.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OutputFormat {
    /// FLV container.
    #[default]
    Flv,
    /// MP4 container.
    Mp4,
    /// MPEG-TS container.
    Ts,
}

impl OutputFormat {
    /// Stable lowercase identifier.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Flv => "flv",
            Self::Mp4 => "mp4",
            Self::Ts => "ts",
        }
    }
}

impl fmt::Display for OutputFormat {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

impl FromStr for OutputFormat {
    type Err = ConfigurationError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value.trim().to_ascii_lowercase().as_str() {
            "flv" => Ok(Self::Flv),
            "mp4" => Ok(Self::Mp4),
            "ts" => Ok(Self::Ts),
            other => Err(ConfigurationError::field(
                "output_format",
                format!("unsupported output format `{other}`"),
            )),
        }
    }
}

/// Output format for recorded danmaku.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DanmakuOutputFormat {
    /// JSON lines.
    #[default]
    Json,
    /// XML document.
    Xml,
    /// ASS subtitle.
    Ass,
}

impl DanmakuOutputFormat {
    /// Stable lowercase identifier.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Json => "json",
            Self::Xml => "xml",
            Self::Ass => "ass",
        }
    }
}

impl fmt::Display for DanmakuOutputFormat {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

impl FromStr for DanmakuOutputFormat {
    type Err = ConfigurationError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value.trim().to_ascii_lowercase().as_str() {
            "json" => Ok(Self::Json),
            "xml" => Ok(Self::Xml),
            "ass" => Ok(Self::Ass),
            other => Err(ConfigurationError::field(
                "danmaku_output",
                format!("unsupported danmaku output format `{other}`"),
            )),
        }
    }
}

/// Partial configuration for one layer of the hierarchy. Unset fields inherit.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ConfigPatch {
    /// Whether recording is enabled.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub recording_enabled: Option<bool>,
    /// Recording engine selection.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub download_engine: Option<RecordingEngine>,
    /// Output container format.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub output_format: Option<OutputFormat>,
    /// Maximum segment duration in seconds; zero means unlimited.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_segment_duration_secs: Option<u32>,
    /// Maximum segment size in bytes; zero means unlimited.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_segment_size_bytes: Option<u64>,
    /// Minimum retained segment size in bytes.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min_segment_size_bytes: Option<u64>,
    /// Output directory for recordings.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub output_directory: Option<String>,
    /// Whether danmaku collection is enabled.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub record_danmaku: Option<bool>,
    /// Danmaku output format.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub danmaku_output: Option<DanmakuOutputFormat>,
    /// Polling interval in seconds.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub poll_interval_secs: Option<u32>,
    /// Concurrency overrides.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub concurrency: Option<ConcurrencyPatch>,
    /// Optional recording schedule assignment.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub schedule_id: Option<Uuid>,
    /// Proxy route; `Inherit` leaves the lower layer's route in effect.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub proxy_route: Option<ProxyRoute>,
    /// Account selection policy; `Inherit` leaves the lower layer's policy in effect.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub account_selection: Option<AccountSelectionPolicy>,
    /// Whether outbound notifications are enabled.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notifications_enabled: Option<bool>,
    /// Engine-specific override object merged with JSON Merge Patch semantics.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub engine_overrides: Option<Value>,
    /// Platform-specific options merged key by key; null values do not override lower layers.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub platform_options: Option<BTreeMap<String, Value>>,
    /// Forward-compatible unknown fields, preserved and overridden by key.
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

impl ConfigPatch {
    /// Validate every explicitly set field.
    pub fn validate(&self) -> Result<(), ConfigurationError> {
        if let Some(poll_interval_secs) = self.poll_interval_secs
            && !(MIN_POLL_INTERVAL_SECS..=MAX_POLL_INTERVAL_SECS).contains(&poll_interval_secs)
        {
            return Err(ConfigurationError::field(
                "poll_interval_secs",
                format!(
                    "polling interval must be between {MIN_POLL_INTERVAL_SECS} and {MAX_POLL_INTERVAL_SECS} seconds"
                ),
            ));
        }
        if let Some(duration) = self.max_segment_duration_secs
            && duration > MAX_SEGMENT_DURATION_SECS
        {
            return Err(ConfigurationError::field(
                "max_segment_duration_secs",
                format!("segment duration must be at most {MAX_SEGMENT_DURATION_SECS} seconds"),
            ));
        }
        if let Some(size) = self.max_segment_size_bytes
            && size > MAX_SEGMENT_SIZE_BYTES
        {
            return Err(ConfigurationError::field(
                "max_segment_size_bytes",
                format!("segment size must be at most {MAX_SEGMENT_SIZE_BYTES} bytes"),
            ));
        }
        if let Some(size) = self.min_segment_size_bytes
            && size > MAX_SEGMENT_SIZE_BYTES
        {
            return Err(ConfigurationError::field(
                "min_segment_size_bytes",
                format!("segment size must be at most {MAX_SEGMENT_SIZE_BYTES} bytes"),
            ));
        }
        if let (Some(minimum), Some(maximum)) =
            (self.min_segment_size_bytes, self.max_segment_size_bytes)
            && maximum != 0
            && minimum > maximum
        {
            return Err(ConfigurationError::field(
                "min_segment_size_bytes",
                "minimum segment size must not exceed maximum segment size",
            ));
        }
        if let Some(directory) = &self.output_directory {
            let trimmed = directory.trim();
            if trimmed.is_empty() {
                return Err(ConfigurationError::field(
                    "output_directory",
                    "output directory must not be empty",
                ));
            }
            if directory.chars().count() > MAX_OUTPUT_DIRECTORY_CHARS {
                return Err(ConfigurationError::field(
                    "output_directory",
                    format!(
                        "output directory must be at most {MAX_OUTPUT_DIRECTORY_CHARS} characters"
                    ),
                ));
            }
            if directory.chars().any(char::is_control) {
                return Err(ConfigurationError::field(
                    "output_directory",
                    "output directory must not contain control characters",
                ));
            }
        }
        if let Some(concurrency) = &self.concurrency {
            concurrency.validate()?;
        }
        if let Some(schedule_id) = self.schedule_id
            && schedule_id == Uuid::nil()
        {
            return Err(ConfigurationError::field(
                "schedule_id",
                "schedule id must not be nil",
            ));
        }
        if let Some(proxy_route) = &self.proxy_route {
            proxy_route.validate()?;
        }
        if let Some(account_selection) = &self.account_selection {
            account_selection.validate()?;
        }
        if let Some(engine_overrides) = &self.engine_overrides
            && !engine_overrides.is_object()
        {
            return Err(ConfigurationError::field(
                "engine_overrides",
                "engine overrides must be a JSON object",
            ));
        }
        validate_keyed_options("platform_options", self.platform_options.as_ref())?;
        validate_extra_options(&self.extra)?;
        Ok(())
    }

    /// Overlay `higher` onto this patch using hierarchy inheritance rules.
    pub fn overlay(&mut self, higher: &ConfigPatch) {
        if let Some(value) = higher.recording_enabled {
            self.recording_enabled = Some(value);
        }
        if let Some(value) = higher.download_engine {
            self.download_engine = Some(value);
        }
        if let Some(value) = higher.output_format {
            self.output_format = Some(value);
        }
        if let Some(value) = higher.max_segment_duration_secs {
            self.max_segment_duration_secs = Some(value);
        }
        if let Some(value) = higher.max_segment_size_bytes {
            self.max_segment_size_bytes = Some(value);
        }
        if let Some(value) = higher.min_segment_size_bytes {
            self.min_segment_size_bytes = Some(value);
        }
        if let Some(value) = &higher.output_directory {
            self.output_directory = Some(value.clone());
        }
        if let Some(value) = higher.record_danmaku {
            self.record_danmaku = Some(value);
        }
        if let Some(value) = higher.danmaku_output {
            self.danmaku_output = Some(value);
        }
        if let Some(value) = higher.poll_interval_secs {
            self.poll_interval_secs = Some(value);
        }
        if let Some(value) = &higher.concurrency {
            self.concurrency
                .get_or_insert_with(ConcurrencyPatch::default)
                .overlay(value);
        }
        if let Some(value) = higher.schedule_id {
            self.schedule_id = Some(value);
        }
        if let Some(value) = &higher.proxy_route
            && !value.is_inherit()
        {
            self.proxy_route = Some(value.clone());
        }
        if let Some(value) = &higher.account_selection
            && !value.is_inherit()
        {
            self.account_selection = Some(value.clone());
        }
        if let Some(value) = higher.notifications_enabled {
            self.notifications_enabled = Some(value);
        }
        if let Some(value) = &higher.engine_overrides {
            let target = self
                .engine_overrides
                .get_or_insert_with(|| Value::Object(Map::new()));
            json_merge_patch(target, value);
        }
        into_platform_options(&mut self.platform_options, higher.platform_options.as_ref());
        for (key, value) in &higher.extra {
            if value.is_null() {
                self.extra.remove(key);
            } else {
                self.extra.insert(key.clone(), value.clone());
            }
        }
    }

    /// Return a new patch with `higher` applied over this one.
    pub fn merged_with(&self, higher: &ConfigPatch) -> ConfigPatch {
        let mut merged = self.clone();
        merged.overlay(higher);
        merged
    }
}

/// Add higher-layer platform options, ignoring null values that mean "inherit".
fn into_platform_options(
    target: &mut Option<BTreeMap<String, Value>>,
    higher: Option<&BTreeMap<String, Value>>,
) {
    let Some(higher) = higher else {
        return;
    };
    let target = target.get_or_insert_with(BTreeMap::new);
    for (key, value) in higher {
        if !value.is_null() {
            target.insert(key.clone(), value.clone());
        }
    }
}

fn validate_keyed_options(
    field: &'static str,
    options: Option<&BTreeMap<String, Value>>,
) -> Result<(), ConfigurationError> {
    if let Some(options) = options
        && options.keys().any(|key| key.trim().is_empty())
    {
        return Err(ConfigurationError::field(
            field,
            "option keys must not be empty",
        ));
    }
    Ok(())
}

fn validate_extra_options(extra: &BTreeMap<String, Value>) -> Result<(), ConfigurationError> {
    if extra.keys().any(|key| key.trim().is_empty()) {
        return Err(ConfigurationError::field(
            "extra",
            "extra configuration keys must not be empty",
        ));
    }
    Ok(())
}

/// Apply RFC 7396 JSON Merge Patch semantics to `target`.
pub fn json_merge_patch(target: &mut Value, patch: &Value) {
    match patch {
        Value::Object(patch_object) => {
            if !target.is_object() {
                *target = Value::Object(Map::new());
            }
            let target_object = target
                .as_object_mut()
                .expect("target was just ensured to be an object");
            for (key, value) in patch_object {
                if value.is_null() {
                    target_object.remove(key);
                } else {
                    let entry = target_object.entry(key.clone()).or_insert(Value::Null);
                    json_merge_patch(entry, value);
                }
            }
        }
        _ => *target = patch.clone(),
    }
}

/// Fully resolved configuration after merging global, platform, template, and room layers.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EffectiveConfig {
    /// Whether recording is enabled.
    pub recording_enabled: bool,
    /// Selected recording engine.
    pub download_engine: RecordingEngine,
    /// Selected output container format.
    pub output_format: OutputFormat,
    /// Maximum segment duration in seconds; zero means unlimited.
    pub max_segment_duration_secs: u32,
    /// Maximum segment size in bytes; zero means unlimited.
    pub max_segment_size_bytes: u64,
    /// Minimum retained segment size in bytes.
    pub min_segment_size_bytes: u64,
    /// Output directory for recordings.
    pub output_directory: Option<String>,
    /// Whether danmaku collection is enabled.
    pub record_danmaku: bool,
    /// Danmaku output format.
    pub danmaku_output: DanmakuOutputFormat,
    /// Polling interval in seconds.
    pub poll_interval_secs: u32,
    /// Resolved concurrency settings.
    pub concurrency: ConcurrencySettings,
    /// Assigned template identifier, when a room selects a template.
    pub template_id: Option<Uuid>,
    /// Assigned recording schedule identifier.
    pub schedule_id: Option<Uuid>,
    /// Resolved proxy route (never `Inherit`).
    pub proxy_route: ProxyRoute,
    /// Resolved account selection policy (never `Inherit`).
    pub account_selection: AccountSelectionPolicy,
    /// Whether notifications are enabled.
    pub notifications_enabled: bool,
    /// Merged engine override object.
    pub engine_overrides: Value,
    /// Merged platform options.
    pub platform_options: BTreeMap<String, Value>,
    /// Merged unknown configuration keys.
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

impl Default for EffectiveConfig {
    fn default() -> Self {
        Self::from_merged(ConfigPatch::default(), None)
    }
}

impl EffectiveConfig {
    /// Resolve layers in precedence order: global < platform < template < room.
    pub fn resolve(
        global: &ConfigPatch,
        platform: Option<&ConfigPatch>,
        template: Option<&ConfigPatch>,
        room: Option<&ConfigPatch>,
    ) -> Result<Self, ConfigurationError> {
        Self::resolve_for_room(global, platform, template, room, None)
    }

    /// Resolve layers and record the template assigned to the room.
    pub fn resolve_for_room(
        global: &ConfigPatch,
        platform: Option<&ConfigPatch>,
        template: Option<&ConfigPatch>,
        room: Option<&ConfigPatch>,
        template_id: Option<Uuid>,
    ) -> Result<Self, ConfigurationError> {
        global.validate()?;
        if let Some(layer) = platform {
            layer.validate()?;
        }
        if let Some(layer) = template {
            layer.validate()?;
        }
        if let Some(layer) = room {
            layer.validate()?;
        }

        let mut merged = global.clone();
        if let Some(layer) = platform {
            merged.overlay(layer);
        }
        if let Some(layer) = template {
            merged.overlay(layer);
        }
        if let Some(layer) = room {
            merged.overlay(layer);
        }
        merged.validate()?;
        Ok(Self::from_merged(merged, template_id))
    }

    fn from_merged(patch: ConfigPatch, template_id: Option<Uuid>) -> Self {
        let proxy_route = match patch.proxy_route.unwrap_or(ProxyRoute::Direct) {
            ProxyRoute::Inherit => ProxyRoute::Direct,
            route => route,
        };
        let account_selection = match patch
            .account_selection
            .unwrap_or(AccountSelectionPolicy::None)
        {
            AccountSelectionPolicy::Inherit => AccountSelectionPolicy::None,
            selection => selection,
        };
        let concurrency = patch
            .concurrency
            .as_ref()
            .map(ConcurrencyPatch::resolve)
            .unwrap_or_default();
        Self {
            recording_enabled: patch.recording_enabled.unwrap_or(true),
            download_engine: patch.download_engine.unwrap_or(RecordingEngine::Mesio),
            output_format: patch.output_format.unwrap_or(OutputFormat::Flv),
            max_segment_duration_secs: patch.max_segment_duration_secs.unwrap_or(0),
            max_segment_size_bytes: patch
                .max_segment_size_bytes
                .unwrap_or(DEFAULT_MAX_SEGMENT_SIZE_BYTES),
            min_segment_size_bytes: patch
                .min_segment_size_bytes
                .unwrap_or(DEFAULT_MIN_SEGMENT_SIZE_BYTES),
            output_directory: patch.output_directory,
            record_danmaku: patch.record_danmaku.unwrap_or(false),
            danmaku_output: patch.danmaku_output.unwrap_or(DanmakuOutputFormat::Json),
            poll_interval_secs: patch
                .poll_interval_secs
                .unwrap_or(DEFAULT_POLL_INTERVAL_SECS),
            concurrency,
            template_id,
            schedule_id: patch.schedule_id,
            proxy_route,
            account_selection,
            notifications_enabled: patch.notifications_enabled.unwrap_or(true),
            engine_overrides: patch
                .engine_overrides
                .unwrap_or_else(|| Value::Object(Map::new())),
            platform_options: patch.platform_options.unwrap_or_default(),
            extra: patch.extra,
        }
    }

    /// Parse resolved Mesio engine settings from the merged engine overrides.
    pub fn mesio_settings(&self) -> Result<MesioSettings, ConfigurationError> {
        let value = self.engine_overrides.get("mesio").unwrap_or(&Value::Null);
        MesioSettings::from_overrides(value)
    }

    /// Parse resolved FFmpeg engine settings from the merged engine overrides.
    pub fn ffmpeg_settings(&self) -> Result<FfmpegSettings, ConfigurationError> {
        let value = self.engine_overrides.get("ffmpeg").unwrap_or(&Value::Null);
        FfmpegSettings::from_overrides(value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::configuration::account::{AccountPoolPolicy, AccountPurpose};
    use serde_json::json;

    fn fixed_route(id: Uuid) -> ProxyRoute {
        ProxyRoute::Saved(id)
    }

    #[test]
    fn defaults_are_applied_when_no_layer_sets_a_field() {
        let effective = EffectiveConfig::default();
        assert!(effective.recording_enabled);
        assert_eq!(effective.download_engine, RecordingEngine::Mesio);
        assert_eq!(effective.output_format, OutputFormat::Flv);
        assert_eq!(effective.max_segment_duration_secs, 0);
        assert_eq!(
            effective.max_segment_size_bytes,
            DEFAULT_MAX_SEGMENT_SIZE_BYTES
        );
        assert_eq!(
            effective.min_segment_size_bytes,
            DEFAULT_MIN_SEGMENT_SIZE_BYTES
        );
        assert_eq!(effective.poll_interval_secs, DEFAULT_POLL_INTERVAL_SECS);
        assert!(!effective.record_danmaku);
        assert_eq!(effective.danmaku_output, DanmakuOutputFormat::Json);
        assert_eq!(effective.proxy_route, ProxyRoute::Direct);
        assert_eq!(effective.account_selection, AccountSelectionPolicy::None);
        assert!(effective.notifications_enabled);
        assert_eq!(effective.concurrency, ConcurrencySettings::default());
    }

    #[test]
    fn merges_global_platform_template_and_room_in_precedence_order() {
        let global = ConfigPatch {
            recording_enabled: Some(true),
            download_engine: Some(RecordingEngine::Ffmpeg),
            output_format: Some(OutputFormat::Flv),
            poll_interval_secs: Some(30),
            record_danmaku: Some(false),
            notifications_enabled: Some(true),
            max_segment_duration_secs: Some(3600),
            engine_overrides: Some(json!({
                "mesio": {"fix_flv": false, "buffer_size": 131072},
                "ffmpeg": {"timeout_secs": 20}
            })),
            platform_options: Some(BTreeMap::from([
                ("priority".to_string(), json!(1)),
                ("fallback".to_string(), json!("a")),
            ])),
            extra: BTreeMap::from([("custom".to_string(), json!("global"))]),
            ..ConfigPatch::default()
        };
        let proxy_id = Uuid::now_v7();
        let platform = ConfigPatch {
            poll_interval_secs: Some(20),
            proxy_route: Some(ProxyRoute::Direct),
            account_selection: Some(AccountSelectionPolicy::fixed(
                Uuid::now_v7(),
                Some(AccountPurpose::ALL),
            )),
            concurrency: Some(ConcurrencyPatch {
                max_concurrent_downloads: Some(8),
                max_concurrent_postprocessors: None,
                platform_limits: Some(BTreeMap::from([("douyin".to_string(), 4)])),
            }),
            engine_overrides: Some(json!({"mesio": {"fix_hls": false}})),
            platform_options: Some(BTreeMap::from([
                ("priority".to_string(), json!(2)),
                ("fallback".to_string(), Value::Null),
            ])),
            ..ConfigPatch::default()
        };
        let template = ConfigPatch {
            output_format: Some(OutputFormat::Mp4),
            download_engine: Some(RecordingEngine::Mesio),
            record_danmaku: Some(true),
            danmaku_output: Some(DanmakuOutputFormat::Xml),
            poll_interval_secs: Some(15),
            proxy_route: Some(fixed_route(proxy_id)),
            account_selection: Some(AccountSelectionPolicy::Inherit),
            engine_overrides: Some(json!({
                "mesio": {"buffer_size": 262144, "fix_flv": null},
                "new_engine": {"enabled": true}
            })),
            extra: BTreeMap::from([
                ("custom".to_string(), json!("template")),
                ("another".to_string(), json!(42)),
            ]),
            ..ConfigPatch::default()
        };
        let room = ConfigPatch {
            poll_interval_secs: Some(5),
            notifications_enabled: Some(false),
            proxy_route: Some(ProxyRoute::Inherit),
            concurrency: Some(ConcurrencyPatch {
                max_concurrent_downloads: None,
                max_concurrent_postprocessors: Some(3),
                platform_limits: Some(BTreeMap::from([("douyin".to_string(), 2)])),
            }),
            ..ConfigPatch::default()
        };

        let effective =
            EffectiveConfig::resolve(&global, Some(&platform), Some(&template), Some(&room))
                .unwrap();
        assert_eq!(effective.poll_interval_secs, 5);
        assert_eq!(effective.download_engine, RecordingEngine::Mesio);
        assert_eq!(effective.output_format, OutputFormat::Mp4);
        assert!(effective.record_danmaku);
        assert_eq!(effective.danmaku_output, DanmakuOutputFormat::Xml);
        assert!(!effective.notifications_enabled);
        assert_eq!(effective.max_segment_duration_secs, 3600);
        assert_eq!(effective.proxy_route, ProxyRoute::Saved(proxy_id));
        assert!(matches!(
            effective.account_selection,
            AccountSelectionPolicy::Fixed { .. }
        ));
        assert_eq!(effective.concurrency.max_concurrent_downloads, 8);
        assert_eq!(effective.concurrency.max_concurrent_postprocessors, 3);
        assert_eq!(
            effective.concurrency.platform_limits.get("douyin"),
            Some(&2)
        );
        assert_eq!(
            effective.engine_overrides,
            json!({
                "mesio": {
                    "fix_hls": false,
                    "buffer_size": 262144
                },
                "ffmpeg": {"timeout_secs": 20},
                "new_engine": {"enabled": true}
            })
        );
        assert_eq!(effective.platform_options.get("priority"), Some(&json!(2)));
        assert_eq!(
            effective.platform_options.get("fallback"),
            Some(&json!("a"))
        );
        assert_eq!(effective.extra.get("custom"), Some(&json!("template")));
        assert_eq!(effective.extra.get("another"), Some(&json!(42)));
    }

    #[test]
    fn inherit_routes_and_account_selection_fall_through_to_lower_layers() {
        let global = ConfigPatch {
            proxy_route: Some(ProxyRoute::Direct),
            account_selection: Some(AccountSelectionPolicy::None),
            ..ConfigPatch::default()
        };
        let platform = ConfigPatch {
            proxy_route: Some(ProxyRoute::System),
            account_selection: Some(AccountSelectionPolicy::fixed(Uuid::now_v7(), None)),
            ..ConfigPatch::default()
        };
        let room = ConfigPatch {
            proxy_route: Some(ProxyRoute::Inherit),
            account_selection: Some(AccountSelectionPolicy::Inherit),
            ..ConfigPatch::default()
        };
        let effective = EffectiveConfig::resolve(
            &global,
            Some(&platform),
            Some(&ConfigPatch::default()),
            Some(&room),
        )
        .unwrap();
        assert_eq!(effective.proxy_route, ProxyRoute::System);
        assert!(matches!(
            effective.account_selection,
            AccountSelectionPolicy::Fixed { .. }
        ));

        // An explicit room plain "no account" stops inheritance.
        let room_none = ConfigPatch {
            account_selection: Some(AccountSelectionPolicy::None),
            ..ConfigPatch::default()
        };
        let effective =
            EffectiveConfig::resolve(&global, Some(&platform), None, Some(&room_none)).unwrap();
        assert_eq!(effective.account_selection, AccountSelectionPolicy::None);
    }

    #[test]
    fn pool_policy_replaces_inherited_pool_instead_of_merging() {
        let global = ConfigPatch {
            account_selection: Some(AccountSelectionPolicy::pool(
                vec![Uuid::now_v7(), Uuid::now_v7()],
                AccountPoolPolicy::PreferOrdered,
                true,
                2,
                false,
                None,
            )),
            ..ConfigPatch::default()
        };
        let room_id = Uuid::now_v7();
        let room = ConfigPatch {
            account_selection: Some(AccountSelectionPolicy::pool(
                vec![room_id],
                AccountPoolPolicy::RoundRobin,
                false,
                1,
                true,
                None,
            )),
            ..ConfigPatch::default()
        };
        let effective = EffectiveConfig::resolve(&global, None, None, Some(&room)).unwrap();
        match effective.account_selection {
            AccountSelectionPolicy::Pool {
                account_ids,
                policy,
                failover,
                max_attempts,
                anonymous_fallback,
                ..
            } => {
                assert_eq!(account_ids, vec![room_id]);
                assert_eq!(policy, AccountPoolPolicy::RoundRobin);
                assert!(!failover);
                assert_eq!(max_attempts, 1);
                assert!(anonymous_fallback);
            }
            other => panic!("unexpected selection: {other:?}"),
        }
    }

    #[test]
    fn validation_rejects_invalid_values_and_layers() {
        let invalid_poll = ConfigPatch {
            poll_interval_secs: Some(0),
            ..ConfigPatch::default()
        };
        assert!(invalid_poll.validate().is_err());
        assert!(EffectiveConfig::resolve(&invalid_poll, None, None, None).is_err());

        let invalid_min_max = ConfigPatch {
            min_segment_size_bytes: Some(100),
            max_segment_size_bytes: Some(50),
            ..ConfigPatch::default()
        };
        assert!(invalid_min_max.validate().is_err());

        let invalid_engine = ConfigPatch {
            engine_overrides: Some(json!(["not", "an", "object"])),
            ..ConfigPatch::default()
        };
        assert!(invalid_engine.validate().is_err());

        let invalid_route = ConfigPatch {
            proxy_route: Some(ProxyRoute::Saved(Uuid::nil())),
            ..ConfigPatch::default()
        };
        assert!(invalid_route.validate().is_err());

        let invalid_selection = ConfigPatch {
            account_selection: Some(AccountSelectionPolicy::Pool {
                account_ids: vec![Uuid::now_v7(), Uuid::now_v7()],
                policy: AccountPoolPolicy::Fixed,
                failover: false,
                max_attempts: 1,
                anonymous_fallback: false,
                purpose: None,
            }),
            ..ConfigPatch::default()
        };
        assert!(invalid_selection.validate().is_err());

        // A bad lower layer is rejected even if a higher layer overrides the field.
        let bad_global = ConfigPatch {
            poll_interval_secs: Some(0),
            ..ConfigPatch::default()
        };
        let good_room = ConfigPatch {
            poll_interval_secs: Some(10),
            ..ConfigPatch::default()
        };
        assert!(EffectiveConfig::resolve(&bad_global, None, None, Some(&good_room)).is_err());
    }

    #[test]
    fn engine_overrides_and_platform_options_merge_as_documented() {
        let mut base = ConfigPatch {
            engine_overrides: Some(
                json!({"mesio": {"fix_flv": false, "nested": {"a": 1, "b": 2}}}),
            ),
            platform_options: Some(BTreeMap::from([("k".to_string(), json!("keep"))])),
            ..ConfigPatch::default()
        };
        let higher = ConfigPatch {
            engine_overrides: Some(
                json!({"mesio": {"fix_flv": null, "nested": {"b": null, "c": 3}}}),
            ),
            platform_options: Some(BTreeMap::from([
                ("k".to_string(), Value::Null),
                ("new".to_string(), json!(1)),
            ])),
            ..ConfigPatch::default()
        };
        base.overlay(&higher);
        assert_eq!(
            base.engine_overrides,
            Some(json!({"mesio": {"nested": {"a": 1, "c": 3}}}))
        );
        assert_eq!(
            base.platform_options,
            Some(BTreeMap::from([
                ("k".to_string(), json!("keep")),
                ("new".to_string(), json!(1)),
            ]))
        );
    }

    #[test]
    fn parses_engine_settings_from_effective_config() {
        let patch = ConfigPatch {
            engine_overrides: Some(json!({
                "mesio": {"fix_flv": false, "buffer_size": 131072},
                "ffmpeg": {"timeout_secs": 45}
            })),
            ..ConfigPatch::default()
        };
        let effective = EffectiveConfig::resolve(&patch, None, None, None).unwrap();
        let mesio = effective.mesio_settings().unwrap();
        assert!(!mesio.fix_flv);
        assert_eq!(mesio.buffer_size, 131072);
        let ffmpeg = effective.ffmpeg_settings().unwrap();
        assert_eq!(ffmpeg.timeout_secs, 45);
    }
}
