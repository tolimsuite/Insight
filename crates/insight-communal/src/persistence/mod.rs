//! Database persistence adapters.

mod brainid_sessions;
mod configuration;
mod endpoint;
mod engine;
mod notification;
mod outbox;
mod postgres;
mod storage_settings;
mod workflow;

pub use brainid_sessions::PostgresBrainIdSessionLinkRepository;
pub use configuration::PostgresConfigurationRepository;
pub use endpoint::PostgresEndpointRepository;
pub use engine::{PostgresDirectDownloadRepository, PostgresEngineConfigRepository};
pub use notification::PostgresNotificationRepository;
pub use outbox::PostgresOutboxRepository;
pub use postgres::{
    PostgresAnalyticsRepository, PostgresDanmakuRepository, PostgresMonitoringRepository,
    PostgresRecordingRepository, PostgresRoomRepository,
};
pub use storage_settings::PostgresStorageSettingsRepository;
pub use workflow::PostgresWorkflowRepository;
