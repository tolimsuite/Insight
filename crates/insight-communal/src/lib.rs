//! Infrastructure adapters for Insight.
//!
//! Each submodule implements a domain port against an external system.

pub mod analytics;
pub mod cache;
pub mod directory;
pub(crate) mod media;
pub mod messaging;
pub mod notify;
pub mod persistence;
pub mod platform;
pub mod recording;
pub mod startup;
pub mod workflow;
