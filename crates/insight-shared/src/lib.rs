//! Shared building blocks used across Insight crates.
//!
//! Keep this crate free of domain rules. It may be depended on by every crate.

pub mod config;
pub mod crypto;
pub mod error;
pub mod id;
pub mod telemetry;
pub mod time;
