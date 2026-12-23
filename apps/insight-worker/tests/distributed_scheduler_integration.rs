//! Ignored integration test for two scheduler replicas coordinated by a real Redis leader lease.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use insight_application::coordination::LeaderLease;
use insight_communal::cache::RedisLeaderLease;
use insight_scheduler::lease::run_leader_elected;
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

async fn wait_until(mut predicate: impl FnMut() -> bool) {
    tokio::time::timeout(Duration::from_secs(8), async {
        loop {
            if predicate() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .expect("condition becomes true before timeout");
}

#[ignore = "requires INSIGHT_TEST_REDIS_URL pointing to a disposable Redis database"]
#[tokio::test]
async fn only_one_scheduler_replica_works_and_the_standby_takes_over_after_shutdown() {
    let url = std::env::var("INSIGHT_TEST_REDIS_URL").expect("Redis test URL is set");
    let key = format!(
        "insight:test:leader-runner:{}::{}",
        Uuid::now_v7(),
        std::process::id()
    );
    let lease_a: Arc<dyn LeaderLease> = Arc::new(
        RedisLeaderLease::connect(&url, &key, Duration::from_millis(600))
            .await
            .unwrap(),
    );
    let lease_b: Arc<dyn LeaderLease> = Arc::new(
        RedisLeaderLease::connect(&url, &key, Duration::from_millis(600))
            .await
            .unwrap(),
    );
    let active_a = Arc::new(AtomicUsize::new(0));
    let active_b = Arc::new(AtomicUsize::new(0));
    let cancellation_a = CancellationToken::new();
    let cancellation_b = CancellationToken::new();
    let task_a = tokio::spawn(run_leader_elected(
        lease_a,
        Duration::from_millis(40),
        Duration::from_millis(200),
        cancellation_a.child_token(),
        {
            let active = active_a.clone();
            move |stop| {
                let active = active.clone();
                async move {
                    active.fetch_add(1, Ordering::SeqCst);
                    stop.cancelled().await;
                    active.fetch_sub(1, Ordering::SeqCst);
                }
            }
        },
    ));
    wait_until(|| active_a.load(Ordering::SeqCst) == 1).await;

    let task_b = tokio::spawn(run_leader_elected(
        lease_b,
        Duration::from_millis(40),
        Duration::from_millis(200),
        cancellation_b.child_token(),
        {
            let active = active_b.clone();
            move |stop| {
                let active = active.clone();
                async move {
                    active.fetch_add(1, Ordering::SeqCst);
                    stop.cancelled().await;
                    active.fetch_sub(1, Ordering::SeqCst);
                }
            }
        },
    ));
    tokio::time::sleep(Duration::from_millis(700)).await;
    assert_eq!(active_a.load(Ordering::SeqCst), 1);
    assert_eq!(active_b.load(Ordering::SeqCst), 0);

    cancellation_a.cancel();
    wait_until(|| active_b.load(Ordering::SeqCst) == 1).await;
    assert_eq!(active_a.load(Ordering::SeqCst), 0);
    task_a.await.unwrap();

    cancellation_b.cancel();
    task_b.await.unwrap();
    assert_eq!(active_b.load(Ordering::SeqCst), 0);
    let lease_check = RedisLeaderLease::connect(&url, &key, Duration::from_millis(600))
        .await
        .unwrap();
    assert!(lease_check.try_acquire().await.unwrap());
    lease_check.release().await.unwrap();
}
