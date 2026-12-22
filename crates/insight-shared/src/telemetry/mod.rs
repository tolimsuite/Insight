//! Tracing initialization shared by Insight binaries.

use tracing_subscriber::EnvFilter;

/// Initialize the process-wide tracing subscriber from `RUST_LOG`.
pub fn init() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    tracing_subscriber::fmt().with_env_filter(filter).try_init()
}
