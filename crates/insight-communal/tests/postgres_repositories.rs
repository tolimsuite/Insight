//! PostgreSQL integration tests for the persistence adapters.

use chrono::{DateTime, Utc};
use insight_communal::persistence::{PostgresMonitoringRepository, PostgresRoomRepository};
use insight_domain::platform::Platform;
use insight_domain::ports::{MonitoringRepository, RepositoryError, RoomRepository};
use insight_domain::room::{MonitorRoom, NewMonitorRoom};
use insight_domain::session::{LiveSession, LiveStatus};
use insight_domain::snapshot::RoomSnapshot;
use sqlx::PgPool;
use sqlx::postgres::PgPoolOptions;
use uuid::Uuid;

async fn test_pool() -> PgPool {
    let url = std::env::var("INSIGHT_TEST_DATABASE_URL")
        .expect("INSIGHT_TEST_DATABASE_URL must point to a migrated PostgreSQL database");
    PgPoolOptions::new()
        .max_connections(4)
        .connect(&url)
        .await
        .expect("test PostgreSQL database is reachable")
}

fn now(seconds: i64) -> DateTime<Utc> {
    DateTime::from_timestamp(seconds, 0).expect("valid timestamp")
}

#[ignore = "requires INSIGHT_TEST_DATABASE_URL with Liquibase migrations applied"]
#[tokio::test]
async fn rooms_round_trip_through_postgres() {
    let pool = test_pool().await;
    let repository = PostgresRoomRepository::new(pool);
    let platform_room_id = format!("test-{}", Uuid::now_v7());
    let room = MonitorRoom::create(
        NewMonitorRoom::new(Platform::Douyin, &platform_room_id, 30)
            .with_display_name("Room A")
            .with_room_url("https://live.douyin.com/123"),
        now(1_790_000_000),
    )
    .expect("room input is valid");

    repository.insert(&room).await.expect("insert succeeds");
    assert_eq!(
        repository.find_by_id(room.id).await.expect("find succeeds"),
        Some(room.clone())
    );
    assert!(
        repository
            .list(100, 0)
            .await
            .expect("list succeeds")
            .iter()
            .any(|listed| listed.id == room.id)
    );
    assert!(
        repository
            .list_enabled()
            .await
            .expect("enabled listing succeeds")
            .iter()
            .any(|listed| listed.id == room.id)
    );

    let duplicate = MonitorRoom::create(
        NewMonitorRoom::new(Platform::Douyin, &platform_room_id, 30),
        now(1_790_000_000),
    )
    .expect("duplicate input is valid");
    assert!(matches!(
        repository
            .insert(&duplicate)
            .await
            .expect_err("duplicate is rejected"),
        RepositoryError::AlreadyExists
    ));

    let mut changed = room.clone();
    changed.enabled = false;
    changed.display_name = Some("Updated".to_string());
    changed.updated_at = now(1_790_000_060);
    assert!(repository.update(&changed).await.expect("update succeeds"));
    assert_eq!(
        repository.find_by_id(room.id).await.expect("find succeeds"),
        Some(changed)
    );
    assert!(
        repository
            .list_enabled()
            .await
            .expect("enabled listing succeeds")
            .iter()
            .all(|listed| listed.id != room.id)
    );

    assert!(repository.delete(room.id).await.expect("delete succeeds"));
    assert_eq!(repository.find_by_id(room.id).await.unwrap(), None);
}

#[ignore = "requires INSIGHT_TEST_DATABASE_URL with Liquibase migrations applied"]
#[tokio::test]
async fn monitoring_round_trip_through_postgres() {
    let pool = test_pool().await;
    let room_repository = PostgresRoomRepository::new(pool.clone());
    let monitoring = PostgresMonitoringRepository::new(pool);
    let platform_room_id = format!("test-{}", Uuid::now_v7());
    let room = MonitorRoom::create(
        NewMonitorRoom::new(Platform::Douyin, &platform_room_id, 30),
        now(1_790_000_000),
    )
    .expect("room is valid");
    room_repository
        .insert(&room)
        .await
        .expect("room insert succeeds");

    let mut session = LiveSession::start(room.id, now(1_790_000_010));
    monitoring
        .insert_session(&session)
        .await
        .expect("session insert succeeds");
    assert_eq!(
        monitoring
            .find_open_session(room.id)
            .await
            .expect("open session lookup succeeds"),
        Some(session.clone())
    );

    let competing = LiveSession::start(room.id, now(1_790_000_011));
    assert!(matches!(
        monitoring
            .insert_session(&competing)
            .await
            .expect_err("one open session is allowed"),
        RepositoryError::LiveSessionAlreadyOpen
    ));

    session.touch(now(1_790_000_020)).expect("touch succeeds");
    monitoring
        .update_session(&session)
        .await
        .expect("session update succeeds");
    let stored = monitoring
        .find_open_session(room.id)
        .await
        .expect("session lookup succeeds")
        .expect("session is open");
    assert_eq!(stored.last_seen_live_at, now(1_790_000_020));

    let snapshot = RoomSnapshot::new(
        room.id,
        Some(&stored),
        now(1_790_000_020),
        LiveStatus::Live,
        Some(17),
    )
    .expect("snapshot is valid");
    monitoring
        .insert_snapshot(&snapshot)
        .await
        .expect("snapshot insert succeeds");

    session.end(now(1_790_000_030)).expect("session ends");
    monitoring
        .update_session(&session)
        .await
        .expect("session close succeeds");
    assert_eq!(
        monitoring
            .find_open_session(room.id)
            .await
            .expect("session lookup succeeds"),
        None
    );

    room_repository
        .delete(room.id)
        .await
        .expect("room delete cascades");
}
