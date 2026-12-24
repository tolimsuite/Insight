//! Database persistence adapters.

mod outbox;
mod postgres;
mod storage_settings;

pub use outbox::PostgresOutboxRepository;
pub use postgres::{
    PostgresAnalyticsRepository, PostgresDanmakuRepository, PostgresMonitoringRepository,
    PostgresRecordingRepository, PostgresRoomRepository,
};
pub use storage_settings::PostgresStorageSettingsRepository;
