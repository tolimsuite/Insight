//! Notification events, channels, delivery records, and formatting helpers.
//!
//! This module is pure domain logic: it contains no I/O, database, or network
//! concerns. Channel configuration types redact secrets from `Debug` output so
//! they can be logged and persisted without accidental leakage.

use std::fmt;

use chrono::{DateTime, Utc};
use serde::de::{self, Visitor};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::{Value, json};
use uuid::Uuid;

pub mod formatting;

pub use formatting::{
    MAX_BODY_CHARS, MAX_MESSAGE_CHARS, MAX_TITLE_CHARS, RenderedField, RenderedNotification,
    build_dingtalk_action_card, build_dingtalk_markdown, build_dingtalk_payload, build_feishu_card,
    build_webhook_payload, render, render_html, render_plain, render_rich,
};

/// Priority level on a 0-10 compatibility scale.
///
/// The canonical values are `Low = 2`, `Normal = 5`, `High = 8`, and
/// `Critical = 10`. Deserialization accepts an integer in `0..=10` or the
/// legacy string labels `low`, `normal`, `high`, and `critical`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub enum NotificationPriority {
    /// Informational events.
    Low,
    /// Standard events.
    #[default]
    Normal,
    /// Important events that need attention.
    High,
    /// Urgent events.
    Critical,
}

impl NotificationPriority {
    /// Canonical integer value on the 0-10 scale.
    pub const fn as_int(self) -> u8 {
        match self {
            Self::Low => 2,
            Self::Normal => 5,
            Self::High => 8,
            Self::Critical => 10,
        }
    }

    /// Parse a 0-10 integer into its priority band.
    ///
    /// Returns `None` for values greater than 10.
    pub const fn from_int(value: u8) -> Option<Self> {
        match value {
            0..=3 => Some(Self::Low),
            4..=6 => Some(Self::Normal),
            7..=9 => Some(Self::High),
            10 => Some(Self::Critical),
            _ => None,
        }
    }

    /// Stable lowercase label accepted by the compatibility API.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Low => "low",
            Self::Normal => "normal",
            Self::High => "high",
            Self::Critical => "critical",
        }
    }

    /// Parse a legacy string priority label.
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "low" => Some(Self::Low),
            "normal" => Some(Self::Normal),
            "high" => Some(Self::High),
            "critical" => Some(Self::Critical),
            _ => None,
        }
    }
}

impl fmt::Display for NotificationPriority {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

impl Serialize for NotificationPriority {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_u8(self.as_int())
    }
}

impl<'de> Deserialize<'de> for NotificationPriority {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct PriorityVisitor;

        impl Visitor<'_> for PriorityVisitor {
            type Value = NotificationPriority;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("an integer in 0..=10 or low/normal/high/critical")
            }

            fn visit_u64<E: de::Error>(self, value: u64) -> Result<Self::Value, E> {
                let value = u8::try_from(value).map_err(|_| {
                    de::Error::invalid_value(de::Unexpected::Unsigned(value), &self)
                })?;
                NotificationPriority::from_int(value).ok_or_else(|| {
                    de::Error::invalid_value(de::Unexpected::Unsigned(u64::from(value)), &self)
                })
            }

            fn visit_i64<E: de::Error>(self, value: i64) -> Result<Self::Value, E> {
                let value = u8::try_from(value)
                    .map_err(|_| de::Error::invalid_value(de::Unexpected::Signed(value), &self))?;
                NotificationPriority::from_int(value).ok_or_else(|| {
                    de::Error::invalid_value(de::Unexpected::Signed(i64::from(value)), &self)
                })
            }

            fn visit_str<E: de::Error>(self, value: &str) -> Result<Self::Value, E> {
                NotificationPriority::parse(value)
                    .ok_or_else(|| de::Error::invalid_value(de::Unexpected::Str(value), &self))
            }
        }

        deserializer.deserialize_any(PriorityVisitor)
    }
}

/// Message language supported by the notification formatter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum NotificationLanguage {
    /// English.
    #[default]
    #[serde(rename = "en")]
    En,
    /// Simplified Chinese.
    #[serde(rename = "zh-CN")]
    ZhCn,
}

impl NotificationLanguage {
    /// Stable language tag used in payloads and storage.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::En => "en",
            Self::ZhCn => "zh-CN",
        }
    }

    /// Parse a language tag, accepting common case variants.
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "en" | "en-us" | "en_us" => Some(Self::En),
            "zh-cn" | "zh_cn" | "zh-hans" | "zh" => Some(Self::ZhCn),
            _ => None,
        }
    }
}

impl fmt::Display for NotificationLanguage {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// Language setting for a channel, optionally following the server default.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum ChannelLanguage {
    /// Follow the server default language.
    #[default]
    #[serde(rename = "auto")]
    Auto,
    /// English.
    #[serde(rename = "en")]
    En,
    /// Simplified Chinese.
    #[serde(rename = "zh-CN")]
    ZhCn,
}

impl ChannelLanguage {
    /// Stable value stored in PostgreSQL.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::En => "en",
            Self::ZhCn => "zh-CN",
        }
    }

    /// Parse a stored channel language value.
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "auto" => Some(Self::Auto),
            "en" | "en-us" | "en_us" => Some(Self::En),
            "zh-cn" | "zh_cn" | "zh-hans" | "zh" => Some(Self::ZhCn),
            _ => None,
        }
    }

    /// Resolve the concrete message language for this channel.
    pub const fn resolve(self, server_default: NotificationLanguage) -> NotificationLanguage {
        match self {
            Self::Auto => server_default,
            Self::En => NotificationLanguage::En,
            Self::ZhCn => NotificationLanguage::ZhCn,
        }
    }
}

/// Event kind delivered to notification channels.
///
/// Known variants cover the core live-monitoring lifecycle. `Custom` keeps the
/// event model extensible for future subsystems without losing the stable
/// string representation used by subscriptions and storage.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum NotificationEventKind {
    /// A monitored room went live.
    LiveStarted,
    /// A monitored room went offline.
    LiveEnded,
    /// Recording started for a live session.
    RecordingStarted,
    /// A recording segment was finalized.
    RecordingSegmentCompleted,
    /// Recording failed or was interrupted unexpectedly.
    RecordingError,
    /// Offline post-processing started.
    PostprocessStarted,
    /// Offline post-processing completed.
    PostprocessCompleted,
    /// Offline post-processing failed.
    PostprocessFailed,
    /// A system health problem was detected.
    SystemHealth,
    /// The service started.
    SystemStartup,
    /// The service is shutting down.
    SystemShutdown,
    /// The danmaku connection was lost.
    DanmakuDisconnected,
    /// The danmaku connection recovered.
    DanmakuRecovered,
    /// Detection or analytics sampling failed.
    DetectionError,
    /// Detection or analytics sampling recovered.
    DetectionRecovered,
    /// A channel test notification.
    Test,
    /// An event kind supplied by a future subsystem.
    Custom(String),
}

impl NotificationEventKind {
    /// Stable event code stored in PostgreSQL and used in subscriptions.
    pub fn as_str(&self) -> &str {
        match self {
            Self::LiveStarted => "live_started",
            Self::LiveEnded => "live_ended",
            Self::RecordingStarted => "recording_started",
            Self::RecordingSegmentCompleted => "recording_segment_completed",
            Self::RecordingError => "recording_error",
            Self::PostprocessStarted => "postprocess_started",
            Self::PostprocessCompleted => "postprocess_completed",
            Self::PostprocessFailed => "postprocess_failed",
            Self::SystemHealth => "system_health",
            Self::SystemStartup => "system_startup",
            Self::SystemShutdown => "system_shutdown",
            Self::DanmakuDisconnected => "danmaku_disconnected",
            Self::DanmakuRecovered => "danmaku_recovered",
            Self::DetectionError => "detection_error",
            Self::DetectionRecovered => "detection_recovered",
            Self::Test => "test",
            Self::Custom(code) => code.as_str(),
        }
    }

    /// Parse a stable event code; unknown values become [`Self::Custom`].
    pub fn parse(value: &str) -> Self {
        match value.trim() {
            "live_started" => Self::LiveStarted,
            "live_ended" => Self::LiveEnded,
            "recording_started" => Self::RecordingStarted,
            "recording_segment_completed" => Self::RecordingSegmentCompleted,
            "recording_error" => Self::RecordingError,
            "postprocess_started" => Self::PostprocessStarted,
            "postprocess_completed" => Self::PostprocessCompleted,
            "postprocess_failed" => Self::PostprocessFailed,
            "system_health" => Self::SystemHealth,
            "system_startup" => Self::SystemStartup,
            "system_shutdown" => Self::SystemShutdown,
            "danmaku_disconnected" => Self::DanmakuDisconnected,
            "danmaku_recovered" => Self::DanmakuRecovered,
            "detection_error" => Self::DetectionError,
            "detection_recovered" => Self::DetectionRecovered,
            "test" => Self::Test,
            other => Self::Custom(other.to_string()),
        }
    }

    /// Default category used when an event does not override it.
    pub fn default_category(&self) -> NotificationCategory {
        match self {
            Self::LiveStarted | Self::LiveEnded => NotificationCategory::Live,
            Self::RecordingStarted | Self::RecordingSegmentCompleted | Self::RecordingError => {
                NotificationCategory::Recording
            }
            Self::PostprocessStarted | Self::PostprocessCompleted | Self::PostprocessFailed => {
                NotificationCategory::Postprocess
            }
            Self::SystemHealth | Self::SystemStartup | Self::SystemShutdown | Self::Test => {
                NotificationCategory::System
            }
            Self::DanmakuDisconnected | Self::DanmakuRecovered => NotificationCategory::Danmaku,
            Self::DetectionError | Self::DetectionRecovered => NotificationCategory::Detection,
            Self::Custom(code) => NotificationCategory::Custom(code.clone()),
        }
    }
}

impl fmt::Display for NotificationEventKind {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

impl Serialize for NotificationEventKind {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.as_str())
    }
}

impl<'de> Deserialize<'de> for NotificationEventKind {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = String::deserialize(deserializer)?;
        Ok(Self::parse(&value))
    }
}

/// Broad event category used for channel routing and subscriptions.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum NotificationCategory {
    /// Live status transitions.
    Live,
    /// Recording lifecycle and errors.
    Recording,
    /// Offline post-processing jobs.
    Postprocess,
    /// System health and lifecycle.
    System,
    /// Danmaku collection status.
    Danmaku,
    /// Detection and analytics status.
    Detection,
    /// A custom category.
    Custom(String),
}

impl NotificationCategory {
    /// Stable category code.
    pub fn as_str(&self) -> &str {
        match self {
            Self::Live => "live",
            Self::Recording => "recording",
            Self::Postprocess => "postprocess",
            Self::System => "system",
            Self::Danmaku => "danmaku",
            Self::Detection => "detection",
            Self::Custom(value) => value.as_str(),
        }
    }

    /// Parse a category code; unknown values become [`Self::Custom`].
    pub fn parse(value: &str) -> Self {
        match value.trim() {
            "live" => Self::Live,
            "recording" => Self::Recording,
            "postprocess" => Self::Postprocess,
            "system" => Self::System,
            "danmaku" => Self::Danmaku,
            "detection" => Self::Detection,
            other => Self::Custom(other.to_string()),
        }
    }

    /// Every built-in category, useful for subscribing a channel to all events.
    pub fn builtin_categories() -> Vec<Self> {
        vec![
            Self::Live,
            Self::Recording,
            Self::Postprocess,
            Self::System,
            Self::Danmaku,
            Self::Detection,
        ]
    }
}

impl fmt::Display for NotificationCategory {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

impl Serialize for NotificationCategory {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        serializer.serialize_str(self.as_str())
    }
}

impl<'de> Deserialize<'de> for NotificationCategory {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let value = String::deserialize(deserializer)?;
        Ok(Self::parse(&value))
    }
}

/// One notification event recorded in the notification log.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NotificationEvent {
    /// Unique event identifier.
    pub id: Uuid,
    /// Event kind driving subscriptions and preferred formatting.
    pub kind: NotificationEventKind,
    /// Severity on the 0-10 compatibility scale.
    pub priority: NotificationPriority,
    /// Routing category; defaults to the kind's category.
    pub category: NotificationCategory,
    /// Short event title.
    pub title: String,
    /// Human-readable event body.
    pub body: String,
    /// Language the event was created in; channel rendering may override it.
    pub language: NotificationLanguage,
    /// When the event occurred.
    pub occurred_at: DateTime<Utc>,
    /// Structured payload attached to the event.
    pub data: Value,
}

impl NotificationEvent {
    /// Create a new event with a fresh identifier and kind-derived category.
    pub fn new(
        kind: NotificationEventKind,
        priority: NotificationPriority,
        title: impl Into<String>,
        body: impl Into<String>,
        language: NotificationLanguage,
        occurred_at: DateTime<Utc>,
    ) -> Self {
        let category = kind.default_category();
        Self {
            id: Uuid::now_v7(),
            kind,
            priority,
            category,
            title: title.into(),
            body: body.into(),
            language,
            occurred_at,
            data: json!({}),
        }
    }

    /// Replace the event identifier.
    pub fn with_id(mut self, id: Uuid) -> Self {
        self.id = id;
        self
    }

    /// Replace the event category.
    pub fn with_category(mut self, category: NotificationCategory) -> Self {
        self.category = category;
        self
    }

    /// Replace the structured data payload.
    pub fn with_data(mut self, data: Value) -> Self {
        self.data = data;
        self
    }

    /// Build the standard Normal-priority channel test event.
    pub fn test(language: NotificationLanguage, occurred_at: DateTime<Utc>) -> Self {
        let (title, body) = match language {
            NotificationLanguage::En => (
                "Test notification",
                "This is a test notification from Insight. Channel delivery works.",
            ),
            NotificationLanguage::ZhCn => (
                "测试通知",
                "这是一条来自 Insight 的测试通知，渠道投递正常工作。",
            ),
        };
        Self::new(
            NotificationEventKind::Test,
            NotificationPriority::Normal,
            title,
            body,
            language,
            occurred_at,
        )
        .with_data(json!({ "test": true }))
    }
}

/// Proxy route used by HTTP notification channels.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ProxyConfig {
    /// Follow process/system proxy environment variables.
    #[default]
    Inherit,
    /// Connect directly without any proxy.
    Direct,
    /// Use an explicit proxy URL.
    Explicit {
        /// Proxy URL (may contain credentials; redacted in `Debug`).
        url: String,
    },
}

impl fmt::Debug for ProxyConfig {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Inherit => formatter.write_str("Inherit"),
            Self::Direct => formatter.write_str("Direct"),
            Self::Explicit { .. } => formatter
                .debug_struct("Explicit")
                .field("url", &"<redacted>")
                .finish(),
        }
    }
}

/// Custom header sent with a generic webhook request.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WebhookHeader {
    /// Header name.
    pub name: String,
    /// Header value; redacted in `Debug`.
    pub value: String,
}

impl fmt::Debug for WebhookHeader {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("WebhookHeader")
            .field("name", &self.name)
            .field("value", &"<redacted>")
            .finish()
    }
}

/// Authentication mode for a generic webhook.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum WebhookAuth {
    /// `Authorization: Bearer <token>`.
    Bearer {
        /// Bearer token.
        token: String,
    },
    /// HTTP Basic authentication.
    Basic {
        /// Basic username.
        username: String,
        /// Basic password.
        password: String,
    },
    /// Arbitrary authentication header.
    Header {
        /// Header name.
        name: String,
        /// Header value.
        value: String,
    },
}

impl fmt::Debug for WebhookAuth {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Bearer { .. } => formatter
                .debug_struct("Bearer")
                .field("token", &"<redacted>")
                .finish(),
            Self::Basic { .. } => formatter
                .debug_struct("Basic")
                .field("username", &"<redacted>")
                .field("password", &"<redacted>")
                .finish(),
            Self::Header { name, .. } => formatter
                .debug_struct("Header")
                .field("name", name)
                .field("value", &"<redacted>")
                .finish(),
        }
    }
}

fn default_http_timeout_secs() -> u64 {
    30
}

fn default_webhook_method() -> String {
    "POST".to_string()
}

/// Generic webhook channel configuration.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct WebhookConfig {
    /// Destination URL; redacted in `Debug`.
    pub url: String,
    /// HTTP method, default `POST`.
    pub method: String,
    /// Extra headers.
    pub headers: Vec<WebhookHeader>,
    /// Optional authentication.
    pub auth: Option<WebhookAuth>,
    /// Request timeout in seconds.
    pub timeout_secs: u64,
    /// Proxy route.
    pub proxy: ProxyConfig,
}

impl Default for WebhookConfig {
    fn default() -> Self {
        Self {
            url: String::new(),
            method: default_webhook_method(),
            headers: Vec::new(),
            auth: None,
            timeout_secs: default_http_timeout_secs(),
            proxy: ProxyConfig::Inherit,
        }
    }
}

impl WebhookConfig {
    /// Create a POST webhook configuration with defaults.
    pub fn new(url: impl Into<String>) -> Self {
        Self {
            url: url.into(),
            ..Self::default()
        }
    }
}

impl fmt::Debug for WebhookConfig {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let headers: Vec<_> = self
            .headers
            .iter()
            .map(|header| (header.name.as_str(), "<redacted>"))
            .collect();
        formatter
            .debug_struct("WebhookConfig")
            .field("url", &"<redacted>")
            .field("method", &self.method)
            .field("headers", &headers)
            .field("auth", &self.auth)
            .field("timeout_secs", &self.timeout_secs)
            .field("proxy", &self.proxy)
            .finish()
    }
}

/// TLS mode for SMTP email delivery.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum EmailTlsMode {
    /// Plain SMTP without TLS.
    #[serde(rename = "none")]
    None,
    /// Upgrade the connection with STARTTLS.
    #[default]
    #[serde(rename = "starttls")]
    StartTls,
    /// Implicit TLS (typically port 465).
    #[serde(rename = "tls")]
    Tls,
}

impl EmailTlsMode {
    /// Stable configuration value.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::StartTls => "starttls",
            Self::Tls => "tls",
        }
    }

    /// Parse a stored TLS mode value.
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "none" | "plain" => Some(Self::None),
            "starttls" | "start_tls" => Some(Self::StartTls),
            "tls" | "ssl" | "implicit" => Some(Self::Tls),
            _ => None,
        }
    }
}

/// SMTP email channel configuration.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct EmailConfig {
    /// SMTP host.
    pub host: String,
    /// SMTP port.
    pub port: u16,
    /// Optional SMTP username.
    pub username: Option<String>,
    /// Optional SMTP password; redacted in `Debug`.
    pub password: Option<String>,
    /// Sender mailbox address.
    pub from: String,
    /// Recipient mailbox addresses.
    pub to: Vec<String>,
    /// TLS mode.
    pub tls: EmailTlsMode,
    /// SMTP timeout in seconds.
    pub timeout_secs: u64,
}

impl Default for EmailConfig {
    fn default() -> Self {
        Self {
            host: String::new(),
            port: 587,
            username: None,
            password: None,
            from: String::new(),
            to: Vec::new(),
            tls: EmailTlsMode::StartTls,
            timeout_secs: default_http_timeout_secs(),
        }
    }
}

impl EmailConfig {
    /// Create an email configuration with the given endpoint and addresses.
    pub fn new(
        host: impl Into<String>,
        port: u16,
        from: impl Into<String>,
        to: Vec<String>,
    ) -> Self {
        Self {
            host: host.into(),
            port,
            from: from.into(),
            to,
            ..Self::default()
        }
    }
}

impl fmt::Debug for EmailConfig {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("EmailConfig")
            .field("host", &self.host)
            .field("port", &self.port)
            .field("username", &self.username.as_ref().map(|_| "<redacted>"))
            .field("password", &self.password.as_ref().map(|_| "<redacted>"))
            .field("from", &"<redacted>")
            .field("recipient_count", &self.to.len())
            .field("tls", &self.tls)
            .field("timeout_secs", &self.timeout_secs)
            .finish()
    }
}

/// Feishu custom-bot webhook configuration.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct FeishuConfig {
    /// Feishu webhook URL; redacted in `Debug`.
    pub webhook_url: String,
    /// Optional signing secret; redacted in `Debug`.
    pub secret: Option<String>,
    /// Request timeout in seconds.
    pub timeout_secs: u64,
    /// Proxy route.
    pub proxy: ProxyConfig,
}

impl Default for FeishuConfig {
    fn default() -> Self {
        Self {
            webhook_url: String::new(),
            secret: None,
            timeout_secs: default_http_timeout_secs(),
            proxy: ProxyConfig::Inherit,
        }
    }
}

impl FeishuConfig {
    /// Create a Feishu webhook configuration with defaults.
    pub fn new(webhook_url: impl Into<String>) -> Self {
        Self {
            webhook_url: webhook_url.into(),
            ..Self::default()
        }
    }
}

impl fmt::Debug for FeishuConfig {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("FeishuConfig")
            .field("webhook_url", &"<redacted>")
            .field("secret", &self.secret.as_ref().map(|_| "<redacted>"))
            .field("timeout_secs", &self.timeout_secs)
            .field("proxy", &self.proxy)
            .finish()
    }
}

/// DingTalk robot message format.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum DingTalkFormat {
    /// Markdown message body.
    #[default]
    #[serde(rename = "markdown")]
    Markdown,
    /// Action card with optional single button.
    #[serde(rename = "actionCard")]
    ActionCard,
}

impl DingTalkFormat {
    /// Stable configuration value.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Markdown => "markdown",
            Self::ActionCard => "action_card",
        }
    }
}

/// DingTalk custom-robot webhook configuration.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct DingTalkConfig {
    /// DingTalk webhook URL; redacted in `Debug`.
    pub webhook_url: String,
    /// Optional HMAC signing secret; redacted in `Debug`.
    pub secret: Option<String>,
    /// Message format.
    pub format: DingTalkFormat,
    /// Optional security keyword required by DingTalk robots.
    pub keyword: Option<String>,
    /// Request timeout in seconds.
    pub timeout_secs: u64,
    /// Proxy route.
    pub proxy: ProxyConfig,
}

impl Default for DingTalkConfig {
    fn default() -> Self {
        Self {
            webhook_url: String::new(),
            secret: None,
            format: DingTalkFormat::Markdown,
            keyword: None,
            timeout_secs: default_http_timeout_secs(),
            proxy: ProxyConfig::Inherit,
        }
    }
}

impl DingTalkConfig {
    /// Create a DingTalk webhook configuration with defaults.
    pub fn new(webhook_url: impl Into<String>) -> Self {
        Self {
            webhook_url: webhook_url.into(),
            ..Self::default()
        }
    }
}

impl fmt::Debug for DingTalkConfig {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("DingTalkConfig")
            .field("webhook_url", &"<redacted>")
            .field("secret", &self.secret.as_ref().map(|_| "<redacted>"))
            .field("format", &self.format)
            .field("keyword", &self.keyword)
            .field("timeout_secs", &self.timeout_secs)
            .field("proxy", &self.proxy)
            .finish()
    }
}

/// Channel kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NotificationChannelKind {
    /// Generic JSON webhook.
    Webhook,
    /// SMTP email.
    Email,
    /// Feishu interactive card webhook.
    Feishu,
    /// DingTalk robot webhook.
    DingTalk,
}

impl NotificationChannelKind {
    /// Stable value stored in PostgreSQL.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Webhook => "webhook",
            Self::Email => "email",
            Self::Feishu => "feishu",
            Self::DingTalk => "dingtalk",
        }
    }

    /// Parse a stored channel kind value.
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "webhook" => Some(Self::Webhook),
            "email" => Some(Self::Email),
            "feishu" => Some(Self::Feishu),
            "dingtalk" => Some(Self::DingTalk),
            _ => None,
        }
    }
}

/// Channel-kind-specific configuration.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum NotificationChannelConfig {
    /// Generic webhook configuration.
    Webhook(WebhookConfig),
    /// SMTP email configuration.
    Email(EmailConfig),
    /// Feishu webhook configuration.
    Feishu(FeishuConfig),
    /// DingTalk webhook configuration.
    #[serde(rename = "dingtalk")]
    DingTalk(DingTalkConfig),
}

impl NotificationChannelConfig {
    /// Channel kind represented by this configuration.
    pub const fn kind(&self) -> NotificationChannelKind {
        match self {
            Self::Webhook(_) => NotificationChannelKind::Webhook,
            Self::Email(_) => NotificationChannelKind::Email,
            Self::Feishu(_) => NotificationChannelKind::Feishu,
            Self::DingTalk(_) => NotificationChannelKind::DingTalk,
        }
    }
}

impl fmt::Debug for NotificationChannelConfig {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Webhook(config) => formatter.debug_tuple("Webhook").field(config).finish(),
            Self::Email(config) => formatter.debug_tuple("Email").field(config).finish(),
            Self::Feishu(config) => formatter.debug_tuple("Feishu").field(config).finish(),
            Self::DingTalk(config) => formatter.debug_tuple("DingTalk").field(config).finish(),
        }
    }
}

/// Event subscriptions for one channel.
///
/// A channel receives an event when its kind is listed or its category is
/// listed. An empty subscription receives no regular events; channel tests
/// bypass subscriptions explicitly.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NotificationSubscriptions {
    /// Explicitly subscribed event kinds.
    #[serde(default)]
    pub event_kinds: Vec<NotificationEventKind>,
    /// Explicitly subscribed categories.
    #[serde(default)]
    pub categories: Vec<NotificationCategory>,
}

impl NotificationSubscriptions {
    /// Create a subscription from explicit kinds and categories.
    pub fn new(
        event_kinds: Vec<NotificationEventKind>,
        categories: Vec<NotificationCategory>,
    ) -> Self {
        Self {
            event_kinds,
            categories,
        }
    }

    /// Subscribe to every built-in event category.
    pub fn all_categories() -> Self {
        Self {
            event_kinds: Vec::new(),
            categories: NotificationCategory::builtin_categories(),
        }
    }

    /// Whether this subscription accepts the given event kind and category.
    pub fn matches(&self, kind: &NotificationEventKind, category: &NotificationCategory) -> bool {
        self.event_kinds.contains(kind) || self.categories.contains(category)
    }

    /// Whether this subscription accepts an event.
    pub fn accepts(&self, event: &NotificationEvent) -> bool {
        self.matches(&event.kind, &event.category)
    }
}

/// One configured notification channel.
#[derive(Debug, Clone, PartialEq)]
pub struct NotificationChannel {
    /// Channel identifier.
    pub id: Uuid,
    /// Human-readable channel name.
    pub name: String,
    /// Channel kind, derived from the configuration.
    pub kind: NotificationChannelKind,
    /// Whether regular deliveries are enabled.
    pub enabled: bool,
    /// Minimum event priority delivered by this channel.
    pub min_priority: NotificationPriority,
    /// Rendering language preference.
    pub language: ChannelLanguage,
    /// Kind-specific configuration with redacted `Debug`.
    pub config: NotificationChannelConfig,
    /// Event-kind and category subscriptions.
    pub subscriptions: NotificationSubscriptions,
    /// Creation timestamp.
    pub created_at: DateTime<Utc>,
    /// Last update timestamp.
    pub updated_at: DateTime<Utc>,
}

impl NotificationChannel {
    /// Create a new channel with default policy and empty subscriptions.
    pub fn new(
        name: impl Into<String>,
        config: NotificationChannelConfig,
        now: DateTime<Utc>,
    ) -> Self {
        Self {
            id: Uuid::now_v7(),
            name: name.into(),
            kind: config.kind(),
            enabled: true,
            min_priority: NotificationPriority::Normal,
            language: ChannelLanguage::Auto,
            config,
            subscriptions: NotificationSubscriptions::default(),
            created_at: now,
            updated_at: now,
        }
    }

    /// Replace the channel identifier.
    pub fn with_id(mut self, id: Uuid) -> Self {
        self.id = id;
        self
    }

    /// Set the enabled flag.
    pub fn with_enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// Set the minimum priority.
    pub fn with_min_priority(mut self, min_priority: NotificationPriority) -> Self {
        self.min_priority = min_priority;
        self
    }

    /// Set the channel language.
    pub fn with_language(mut self, language: ChannelLanguage) -> Self {
        self.language = language;
        self
    }

    /// Set the channel subscriptions.
    pub fn with_subscriptions(mut self, subscriptions: NotificationSubscriptions) -> Self {
        self.subscriptions = subscriptions;
        self
    }

    /// Resolve the message language for this channel.
    pub const fn resolved_language(
        &self,
        server_default: NotificationLanguage,
    ) -> NotificationLanguage {
        self.language.resolve(server_default)
    }
}

/// Lifecycle status of one event delivery to one channel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeliveryStatus {
    /// Waiting for the first attempt or a scheduled retry.
    Pending,
    /// Delivered successfully.
    Delivered,
    /// Permanently failed after exhausting retries.
    Failed,
    /// Dropped without delivery (disabled/missing channel or no target).
    Dropped,
}

impl DeliveryStatus {
    /// Stable value stored in PostgreSQL.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Delivered => "delivered",
            Self::Failed => "failed",
            Self::Dropped => "dropped",
        }
    }

    /// Parse a stored delivery status.
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim() {
            "pending" => Some(Self::Pending),
            "delivered" => Some(Self::Delivered),
            "failed" => Some(Self::Failed),
            "dropped" => Some(Self::Dropped),
            _ => None,
        }
    }
}

/// Delivery attempt record for one event and channel.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeliveryAttempt {
    /// Delivery identifier.
    pub id: Uuid,
    /// Event being delivered.
    pub event_id: Uuid,
    /// Target channel.
    pub channel_id: Uuid,
    /// Current delivery status.
    pub status: DeliveryStatus,
    /// Number of actual send attempts made.
    pub attempts: u32,
    /// Safe last error summary without secrets.
    pub last_error: Option<String>,
    /// Next scheduled attempt time for pending deliveries.
    pub next_attempt_at: Option<DateTime<Utc>>,
    /// Creation timestamp.
    pub created_at: DateTime<Utc>,
    /// Last update timestamp.
    pub updated_at: DateTime<Utc>,
    /// Successful delivery timestamp.
    pub delivered_at: Option<DateTime<Utc>>,
}

impl DeliveryAttempt {
    /// Create a pending delivery attempt due immediately.
    pub fn pending(event_id: Uuid, channel_id: Uuid, now: DateTime<Utc>) -> Self {
        Self {
            id: Uuid::now_v7(),
            event_id,
            channel_id,
            status: DeliveryStatus::Pending,
            attempts: 0,
            last_error: None,
            next_attempt_at: Some(now),
            created_at: now,
            updated_at: now,
            delivered_at: None,
        }
    }
}

/// Aggregate notification counters.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NotificationStats {
    /// Events accepted into the notification log.
    pub queued: u64,
    /// Channel deliveries that succeeded.
    pub delivered: u64,
    /// Channel deliveries that failed permanently.
    pub failed: u64,
    /// Events with no matching channel plus deliveries dropped before sending.
    pub dropped: u64,
}

impl NotificationStats {
    /// Add another counter set into this one using saturating arithmetic.
    pub fn accumulate(&mut self, delta: &Self) {
        self.queued = self.queued.saturating_add(delta.queued);
        self.delivered = self.delivered.saturating_add(delta.delivered);
        self.failed = self.failed.saturating_add(delta.failed);
        self.dropped = self.dropped.saturating_add(delta.dropped);
    }

    /// Build a delta with only the queued counter set.
    pub const fn queued() -> Self {
        Self {
            queued: 1,
            delivered: 0,
            failed: 0,
            dropped: 0,
        }
    }

    /// Build a delta with only the delivered counter set.
    pub const fn delivered() -> Self {
        Self {
            queued: 0,
            delivered: 1,
            failed: 0,
            dropped: 0,
        }
    }

    /// Build a delta with only the failed counter set.
    pub const fn failed() -> Self {
        Self {
            queued: 0,
            delivered: 0,
            failed: 1,
            dropped: 0,
        }
    }

    /// Build a delta with only the dropped counter set.
    pub const fn dropped() -> Self {
        Self {
            queued: 0,
            delivered: 0,
            failed: 0,
            dropped: 1,
        }
    }
}

/// Whether an event meets a channel's minimum priority.
pub fn passes_priority_filter(
    min_priority: NotificationPriority,
    priority: NotificationPriority,
) -> bool {
    priority >= min_priority
}

/// Whether an event meets a channel's minimum priority.
pub fn event_passes_priority_filter(
    min_priority: NotificationPriority,
    event: &NotificationEvent,
) -> bool {
    passes_priority_filter(min_priority, event.priority)
}

/// Whether a subscription accepts an event kind/category pair.
pub fn passes_subscription_filter(
    subscriptions: &NotificationSubscriptions,
    event: &NotificationEvent,
) -> bool {
    subscriptions.accepts(event)
}

/// Whether an event should be delivered to a channel under its normal filters.
pub fn channel_accepts_event(channel: &NotificationChannel, event: &NotificationEvent) -> bool {
    channel.enabled
        && event_passes_priority_filter(channel.min_priority, event)
        && passes_subscription_filter(&channel.subscriptions, event)
}

/// Select channels that accept an event under their normal filters.
pub fn matching_channels<'a>(
    channels: &'a [NotificationChannel],
    event: &NotificationEvent,
) -> Vec<&'a NotificationChannel> {
    channels
        .iter()
        .filter(|channel| channel_accepts_event(channel, event))
        .collect()
}

#[cfg(test)]
mod tests;
