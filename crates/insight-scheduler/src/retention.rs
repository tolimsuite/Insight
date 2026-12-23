//! Leader-scoped periodic retention cleanup loop.

use std::sync::Arc;
use std::time::Duration;

use chrono::Utc;
use insight_application::retention::RetentionService;
use tokio_util::sync::CancellationToken;

/// Run retention cleanup immediately and then at each configured interval until cancelled.
pub async fn run_retention_cleanup(
    service: Arc<RetentionService>,
    scan_interval: Duration,
    cancellation: CancellationToken,
) {
    tracing::info!("recording retention cleanup started");
    let mut interval = tokio::time::interval(scan_interval);
    interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        tokio::select! {
            _ = cancellation.cancelled() => break,
            _ = interval.tick() => {
                match service.run_once(Utc::now()).await {
                    Ok(report) if report.attempted > 0 => tracing::info!(
                        attempted = report.attempted,
                        deleted = report.deleted,
                        failed = report.failed,
                        "recording retention cleanup pass completed"
                    ),
                    Ok(_) => {}
                    Err(error) => tracing::warn!(%error, "recording retention cleanup pass failed"),
                }
            }
        }
    }
    tracing::info!("recording retention cleanup stopped");
}
