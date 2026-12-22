//! Shared state for the HTTP transport.

use std::sync::Arc;

use insight_application::targets::RoomService;

use crate::auth::AuthState;

/// State wired into the HTTP handlers.
#[derive(Clone)]
pub struct AppState {
    /// Room management use cases.
    pub rooms: Arc<RoomService>,
    /// BrainID OIDC state.
    pub auth: Arc<AuthState>,
}
