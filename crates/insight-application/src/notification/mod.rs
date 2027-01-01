//! Notification dispatch, retry, and circuit-breaker use cases.

mod circuit;
mod retry;
mod service;

pub use circuit::{CircuitBreaker, CircuitState};
pub use retry::RetryPolicy;
pub use service::{
    ChannelSender, DispatchSummary, EnqueueOutcome, NotificationDispatchConfig, NotificationError,
    NotificationRepository, NotificationService,
};

#[cfg(test)]
mod tests;
