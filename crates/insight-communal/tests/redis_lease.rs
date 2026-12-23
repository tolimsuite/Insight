//! Ignored integration tests for the Redis leader lease.

use std::time::Duration;

use insight_application::coordination::LeaderLease;
use insight_communal::cache::RedisLeaderLease;
use uuid::Uuid;

#[ignore = "requires INSIGHT_TEST_REDIS_URL pointing to a disposable Redis database"]
#[tokio::test]
async fn redis_leader_lease_is_exclusive_renewable_owner_checked_and_expires() {
    let url = std::env::var("INSIGHT_TEST_REDIS_URL").expect("Redis test URL is set");
    let key = format!("insight:test:leader:{}::{}", Uuid::now_v7(), process_id());
    let ttl = Duration::from_millis(500);
    let first = RedisLeaderLease::connect(&url, &key, ttl).await.unwrap();
    let second = RedisLeaderLease::connect(&url, &key, ttl).await.unwrap();

    assert!(
        first.try_acquire().await.unwrap(),
        "first instance acquires"
    );
    assert!(
        !second.try_acquire().await.unwrap(),
        "second instance is fenced out"
    );
    assert!(first.renew().await.unwrap(), "owner can renew");
    assert!(!second.renew().await.unwrap(), "non-owner cannot renew");
    second.release().await.unwrap();
    assert!(
        first.renew().await.unwrap(),
        "non-owner release must not delete the owner's key"
    );
    first.release().await.unwrap();
    assert!(
        second.try_acquire().await.unwrap(),
        "lease is acquirable after owner release"
    );
    assert!(second.renew().await.unwrap());
    // Simulate an abrupt owner death: no release, so the finite TTL must expire.
    drop(second);
    tokio::time::sleep(Duration::from_millis(650)).await;
    assert!(
        first.try_acquire().await.unwrap(),
        "expired lease can be acquired after owner loss"
    );
    first.release().await.unwrap();
}

fn process_id() -> u32 {
    std::process::id()
}
