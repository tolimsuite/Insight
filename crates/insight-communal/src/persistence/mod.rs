//! Database persistence adapters.

mod outbox;
mod postgres;

pub use outbox::PostgresOutboxRepository;
pub use postgres::{
    PostgresAnalyticsRepository, PostgresDanmakuRepository, PostgresMonitoringRepository,
    PostgresRecordingRepository, PostgresRoomRepository,
};
