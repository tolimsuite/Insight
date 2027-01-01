//! Configuration hierarchy, templates, schedules, proxies, accounts, concurrency, and engine settings.

pub mod account;
pub mod concurrency;
pub mod config;
pub mod engine;
pub mod proxy;
pub mod schedule;
pub mod template;

mod error;
mod platform_serde;

pub use account::{
    AccountInput, AccountPoolPolicy, AccountPurpose, AccountSelectionPolicy, AccountUsage,
    PlatformAccount,
};
pub use concurrency::{
    ConcurrencyPatch, ConcurrencySettings, RateLimitPolicy, RateLimitSettings,
    clamp_retry_after_secs, parse_retry_after_header, parse_retry_after_seconds,
    retry_after_or_default,
};
pub use config::{
    ConfigPatch, DanmakuOutputFormat, EffectiveConfig, OutputFormat, json_merge_patch,
};
pub use engine::{FfmpegSettings, MesioSettings, RecordingEngine};
pub use error::ConfigurationError;
pub use proxy::{ProxyInput, ProxyRoute, ProxyScheme, SavedProxy};
pub use schedule::{
    RecordingSchedule, RecordingScheduleInput, Weekday, WeeklyWindow, parse_local_time,
};
pub use template::{
    ConfigTemplate, ConfigTemplateInput, GlobalConfig, PlatformConfigOverride, RoomConfigOverride,
};
