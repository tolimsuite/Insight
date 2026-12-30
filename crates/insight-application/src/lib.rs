//! Application use cases for Insight.
//!
//! This crate orchestrates domain objects and port traits. It must not depend
//! on transport or concrete infrastructure crates.

pub mod alerts;
pub mod analytics;
pub mod coordination;
pub mod danmaku;
pub mod endpoint;
pub mod events;
pub mod live_stream;
pub mod monitoring;
pub mod operations;
pub mod query;
pub mod recording;
pub mod retention;
pub mod storage_settings;
pub mod targets;
pub mod worker;
