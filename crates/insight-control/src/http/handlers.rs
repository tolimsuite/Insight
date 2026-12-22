//! Request handlers that call application use cases.

use axum::Json;

use crate::http::dto::HealthResponse;

/// Report that the HTTP process is alive.
pub async fn health() -> Json<HealthResponse> {
    Json(HealthResponse { status: "ok" })
}
