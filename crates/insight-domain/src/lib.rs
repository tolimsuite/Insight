//! Core domain model for Insight.
//!
//! This crate is pure: it must not depend on persistence, HTTP, WebSocket,
//! runtime or other infrastructure crates.

pub mod alert;
pub mod analytics;
pub mod configuration;
pub mod danmaku;
pub mod endpoint;
pub mod engine;
pub mod error;
pub mod event;
pub mod notification;
pub mod platform;
pub mod ports;
pub mod recording;
pub mod room;
pub mod session;
pub mod snapshot;
pub mod workflow;
