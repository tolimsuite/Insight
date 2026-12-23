//! Shared state for the HTTP transport.

use std::sync::Arc;

use insight_application::danmaku::DanmakuHub;
use insight_application::query::MonitoringQueryService;
use insight_application::targets::RoomService;

use crate::auth::AuthState;

/// State wired into the HTTP handlers.
#[derive(Clone)]
pub struct AppState {
    /// Room management use cases.
    pub rooms: Arc<RoomService>,
    /// Monitoring read-side use cases.
    pub monitoring: Arc<MonitoringQueryService>,
    /// BrainID OIDC state.
    pub auth: Arc<AuthState>,
    /// In-process fan-out for live danmaku WebSocket subscribers.
    pub danmaku_hub: Arc<DanmakuHub>,
}
