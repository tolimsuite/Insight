//! Database persistence adapters.

mod postgres;

pub use postgres::{
    PostgresAnalyticsRepository, PostgresDanmakuRepository, PostgresMonitoringRepository,
    PostgresRecordingRepository, PostgresRoomRepository,
};
