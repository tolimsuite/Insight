//! Database persistence adapters.

mod postgres;

pub use postgres::{PostgresMonitoringRepository, PostgresRoomRepository};
