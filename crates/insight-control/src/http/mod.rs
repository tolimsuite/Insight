//! HTTP transport layer.
//!
//! DTOs, handlers, routing, error mapping and WebSocket entry points live below this module.

pub mod dto;
mod endpoint_handlers;
mod error;
mod extract;
pub mod handlers;
mod middleware;
pub mod router;
pub mod state;
pub mod ws;
