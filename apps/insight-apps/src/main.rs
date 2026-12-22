//! Insight main entry point.

use anyhow::Context;
use insight_control::http::router::router;
use insight_shared::config::Settings;
use insight_shared::telemetry;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let settings = Settings::load().context("load settings")?;
    telemetry::init().map_err(|error| anyhow::anyhow!("initialize telemetry: {error}"))?;

    let listener = tokio::net::TcpListener::bind(settings.http.bind)
        .await
        .with_context(|| format!("bind HTTP listener on {}", settings.http.bind))?;
    let address = listener
        .local_addr()
        .context("read HTTP listener address")?;
    tracing::info!(%address, "insight-apps listening");

    axum::serve(listener, router())
        .await
        .context("serve HTTP API")?;
    Ok(())
}
