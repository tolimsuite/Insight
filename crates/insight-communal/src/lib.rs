//! Infrastructure adapters for Insight.
//!
//! Each submodule implements a domain port against an external system.

pub mod analytics;
pub mod cache;
pub mod messaging;
pub mod notify;
pub mod persistence;
pub mod platform;
pub mod recording;
