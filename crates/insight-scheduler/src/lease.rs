//! Leader-elected scheduling built on a renewable distributed lease.

use std::future::Future;
use std::sync::Arc;
use std::time::Duration;

use insight_application::coordination::LeaderLease;
use tokio_util::sync::CancellationToken;

/// Run `run_work` only while this instance holds the leader lease.
///
/// The work closure is invoked again after every reacquisition. Cancellation or a lost
/// lease cancels the current work token, waits for it to stop, then releases the Redis token
/// compare-and-delete so another instance can take over quickly.
pub async fn run_leader_elected<F, Fut>(
    lease: Arc<dyn LeaderLease>,
    retry_interval: Duration,
    renew_interval: Duration,
    cancellation: CancellationToken,
    mut run_work: F,
) where
    F: FnMut(CancellationToken) -> Fut,
    Fut: Future<Output = ()> + Send,
{
    loop {
        if cancellation.is_cancelled() {
            break;
        }
        match lease.try_acquire().await {
            Ok(true) => {}
            Ok(false) => {
                tokio::select! {
                    _ = cancellation.cancelled() => break,
                    _ = tokio::time::sleep(retry_interval) => {}
                }
                continue;
            }
            Err(error) => {
                tracing::warn!(%error, "failed to acquire leader lease");
                tokio::select! {
                    _ = cancellation.cancelled() => break,
                    _ = tokio::time::sleep(retry_interval) => {}
                }
                continue;
            }
        }
        tracing::info!("leader lease acquired");
        let work_token = cancellation.child_token();
        let mut work = Box::pin(run_work(work_token.clone()));
        let mut renewal =
            tokio::time::interval_at(tokio::time::Instant::now() + renew_interval, renew_interval);
        renewal.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        let cancelled_while_working;
        loop {
            tokio::select! {
                _ = &mut work => {
                    cancelled_while_working = false;
                    break;
                }
                _ = cancellation.cancelled() => {
                    work_token.cancel();
                    let _ = (&mut work).await;
                    cancelled_while_working = true;
                    break;
                }
                _ = renewal.tick() => {
                    match lease.renew().await {
                        Ok(true) => {}
                        Ok(false) => {
                            tracing::warn!("leader lease was lost; stopping leader work");
                            work_token.cancel();
                            let _ = (&mut work).await;
                            cancelled_while_working = false;
                            break;
                        }
                        Err(error) => {
                            tracing::warn!(%error, "failed to renew leader lease; stopping leader work");
                            work_token.cancel();
                            let _ = (&mut work).await;
                            cancelled_while_working = false;
                            break;
                        }
                    }
                }
            }
        }
        if let Err(error) = lease.release().await {
            tracing::warn!(%error, "failed to release leader lease");
        }
        tracing::info!("leader lease released");
        if cancelled_while_working {
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

    use async_trait::async_trait;
    use insight_application::coordination::CoordinationError;

    use super::*;

    #[derive(Default)]
    struct FakeLeaderLease {
        held: AtomicBool,
        acquisitions: AtomicUsize,
        renewals: AtomicUsize,
        releases: AtomicUsize,
    }

    #[async_trait]
    impl LeaderLease for FakeLeaderLease {
        async fn try_acquire(&self) -> Result<bool, CoordinationError> {
            if self
                .held
                .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
                .is_ok()
            {
                self.acquisitions.fetch_add(1, Ordering::SeqCst);
                Ok(true)
            } else {
                Ok(false)
            }
        }

        async fn renew(&self) -> Result<bool, CoordinationError> {
            self.renewals.fetch_add(1, Ordering::SeqCst);
            Ok(self.held.load(Ordering::SeqCst))
        }

        async fn release(&self) -> Result<(), CoordinationError> {
            self.held.store(false, Ordering::SeqCst);
            self.releases.fetch_add(1, Ordering::SeqCst);
            Ok(())
        }
    }

    #[tokio::test(start_paused = true)]
    async fn work_runs_under_lease_renews_and_stops_on_cancellation() {
        let lease = Arc::new(FakeLeaderLease::default());
        let cancellation = CancellationToken::new();
        let active = Arc::new(AtomicUsize::new(0));
        let active_clone = active.clone();
        let task = tokio::spawn(run_leader_elected(
            lease.clone(),
            Duration::from_millis(10),
            Duration::from_millis(50),
            cancellation.child_token(),
            move |token| {
                let active = active_clone.clone();
                async move {
                    active.fetch_add(1, Ordering::SeqCst);
                    token.cancelled().await;
                    active.fetch_sub(1, Ordering::SeqCst);
                }
            },
        ));
        for _ in 0..20 {
            tokio::task::yield_now().await;
        }
        assert_eq!(lease.acquisitions.load(Ordering::SeqCst), 1);
        assert_eq!(active.load(Ordering::SeqCst), 1);
        tokio::time::sleep(Duration::from_millis(130)).await;
        for _ in 0..20 {
            tokio::task::yield_now().await;
        }
        assert!(lease.renewals.load(Ordering::SeqCst) >= 2);
        assert_eq!(active.load(Ordering::SeqCst), 1);
        cancellation.cancel();
        task.await.unwrap();
        assert_eq!(active.load(Ordering::SeqCst), 0);
        assert_eq!(lease.releases.load(Ordering::SeqCst), 1);
        assert!(!lease.held.load(Ordering::SeqCst));
    }
}
