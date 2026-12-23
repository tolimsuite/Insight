//! Database persistence adapters.

mod postgres;

pub use postgres::{
    PostgresDanmakuRepository, PostgresMonitoringRepository, PostgresRecordingRepository,
    PostgresRoomRepository,
};
