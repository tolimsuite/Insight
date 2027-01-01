//! HTTP transport layer.
//!
//! DTOs, handlers, routing, error mapping and WebSocket entry points live below this module.

mod configuration_handlers;
mod danmaku_handlers;
pub mod dto;
mod endpoint_handlers;
mod engine_handlers;
mod error;
mod extract;
pub mod handlers;
mod middleware;
mod notification_handlers;
pub mod router;
pub mod state;
mod workflow_handlers;
pub mod ws;
