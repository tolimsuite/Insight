//! Ignored PostgreSQL integration test for real-time host-live state and alert delivery.

use chrono::DateTime;
use insight_application::alerts::HostLiveRepository;
use insight_communal::persistence::{PostgresAnalyticsRepository, PostgresRoomRepository};
use insight_domain::alert::{HostLiveAlert, HostLiveAlertKind, HostLiveState, HostPresenceState};
use insight_domain::platform::Platform;
use insight_domain::ports::RoomRepository;
use insight_domain::room::{MonitorRoom, NewMonitorRoom};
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

#[ignore = "requires INSIGHT_TEST_DATABASE_URL with Liquibase migrations applied"]
#[tokio::test]
async fn host_live_state_alerts_due_selection_and_delivery_updates_round_trip() {
    let pool = test_pool().await;
    let rooms = PostgresRoomRepository::new(pool.clone());
    let now = DateTime::from_timestamp(1_900_100_000, 0).unwrap();
    let room = MonitorRoom::create(
        NewMonitorRoom::new(
            Platform::Douyin,
            format!("host-live-{}", Uuid::now_v7()),
            30,
        ),
        now - chrono::Duration::days(1),
    )
    .unwrap();
    rooms.insert(&room).await.unwrap();
    let session_id: Uuid = sqlx::query_scalar(
        "INSERT INTO insight_live_session (id, room_id, started_at, last_seen_live_at) VALUES ($1, $2, $3, $3) RETURNING id",
    )
    .bind(Uuid::now_v7())
    .bind(room.id)
    .bind(now - chrono::Duration::minutes(5))
    .fetch_one(&pool)
    .await
    .unwrap();
    let repository = PostgresAnalyticsRepository::new(pool.clone());

    let mut state = HostLiveState::initial(room.id, session_id, now);
    repository.save_state(&state).await.unwrap();
    let loaded = repository.load_state(room.id).await.unwrap().unwrap();
    assert_eq!(loaded.room_id, room.id);
    assert_eq!(loaded.live_session_id, session_id);
    assert_eq!(loaded.state, HostPresenceState::Unknown);
    assert_eq!(loaded.consecutive_present, 0);

    state.state = HostPresenceState::HostPresent;
    state.consecutive_present = 2;
    state.last_sample_at = Some(now);
    state.last_person_detections = Some(2);
    state.last_matched_faces = Some(1);
    state.changed_at = Some(now);
    state.updated_at = now;
    repository.save_state(&state).await.unwrap();
    let loaded = repository.load_state(room.id).await.unwrap().unwrap();
    assert_eq!(loaded.state, HostPresenceState::HostPresent);
    assert_eq!(loaded.last_matched_faces, Some(1));
    assert_eq!(loaded.changed_at, Some(now));

    let started = HostLiveAlert::new(
        room.id,
        session_id,
        HostLiveAlertKind::HostLiveStarted,
        now,
        "face box detected".to_string(),
        2,
        1,
        Some(now),
    );
    repository.insert_alert(&started).await.unwrap();
    let ended = HostLiveAlert::new(
        room.id,
        session_id,
        HostLiveAlertKind::HostLiveEnded,
        now + chrono::Duration::seconds(20),
        "no face box detected".to_string(),
        1,
        0,
        None,
    );
    repository.insert_alert(&ended).await.unwrap();

    let due = repository.list_due_alerts(now, 3, 20).await.unwrap();
    assert_eq!(due.len(), 1);
    assert_eq!(due[0].id, started.id);
    assert_eq!(due[0].notification_attempts, 0);

    let mut retry = due[0].clone();
    retry.notification_attempts = 1;
    retry.last_notification_error = Some("webhook returned HTTP 503".to_string());
    retry.next_notification_at = Some(now + chrono::Duration::seconds(5));
    repository.update_alert_delivery(&retry).await.unwrap();
    assert!(
        repository
            .list_due_alerts(now, 3, 20)
            .await
            .unwrap()
            .is_empty()
    );
    let due_later = repository
        .list_due_alerts(now + chrono::Duration::seconds(5), 3, 20)
        .await
        .unwrap();
    assert_eq!(due_later.len(), 1);
    assert_eq!(due_later[0].id, started.id);
    assert_eq!(due_later[0].notification_attempts, 1);
    assert_eq!(
        due_later[0].last_notification_error.as_deref(),
        Some("webhook returned HTTP 503")
    );

    retry.notification_attempts = 2;
    retry.notified_at = Some(now + chrono::Duration::seconds(5));
    retry.next_notification_at = None;
    retry.last_notification_error = None;
    repository.update_alert_delivery(&retry).await.unwrap();
    assert!(
        repository
            .list_due_alerts(now + chrono::Duration::seconds(10), 3, 20)
            .await
            .unwrap()
            .is_empty()
    );

    let alerts = repository.list_alerts(room.id, 10, 0).await.unwrap();
    assert_eq!(alerts.len(), 2);
    assert_eq!(alerts[0].id, ended.id);
    assert_eq!(alerts[0].kind, HostLiveAlertKind::HostLiveEnded);
    assert_eq!(alerts[1].id, started.id);
    assert_eq!(
        alerts[1].notified_at,
        Some(now + chrono::Duration::seconds(5))
    );
    assert_eq!(alerts[1].notification_attempts, 2);
    assert_eq!(repository.count_alerts(room.id).await.unwrap(), 2);

    rooms.delete(room.id).await.unwrap();
}
