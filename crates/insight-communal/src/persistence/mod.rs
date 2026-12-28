//! Database persistence adapters.

mod brainid_sessions;
mod outbox;
mod postgres;
mod storage_settings;

pub use brainid_sessions::PostgresBrainIdSessionLinkRepository;
pub use outbox::PostgresOutboxRepository;
pub use postgres::{
    PostgresAnalyticsRepository, PostgresDanmakuRepository, PostgresMonitoringRepository,
    PostgresRecordingRepository, PostgresRoomRepository,
};
pub use storage_settings::PostgresStorageSettingsRepository;
