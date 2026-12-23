//! Application-owned adapter traits for distributed coordination.

use async_trait::async_trait;

/// Error returned when an ephemeral coordination backend is unavailable.
#[derive(Debug, thiserror::Error)]
#[error("coordination backend failed: {0}")]
pub struct CoordinationError(pub String);

/// Renewable leader lease implemented by Redis or an in-memory test double.
#[async_trait]
pub trait LeaderLease: Send + Sync {
    /// Try to acquire leadership without waiting.
    async fn try_acquire(&self) -> Result<bool, CoordinationError>;

    /// Renew the lease only when this instance's unique token still owns it.
    async fn renew(&self) -> Result<bool, CoordinationError>;

    /// Release the lease only when this instance's unique token still owns it.
    async fn release(&self) -> Result<(), CoordinationError>;
}
