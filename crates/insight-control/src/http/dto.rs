//! Transport request and response types.

use serde::Serialize;

/// Response body for the health endpoint.
#[derive(Debug, Serialize)]
pub struct HealthResponse {
    /// Liveness indicator; `ok` means the HTTP process is accepting requests.
    pub status: &'static str,
}
