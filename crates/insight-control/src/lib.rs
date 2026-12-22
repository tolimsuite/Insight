//! HTTP and WebSocket interface layer for Insight.
//!
//! Request parsing, response mapping and transport concerns live here.
//! Business rules belong in `insight-application`.

pub mod auth;
pub mod http;
