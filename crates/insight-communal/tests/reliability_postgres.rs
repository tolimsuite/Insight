//! Ignored PostgreSQL integration tests for the transactional outbox and consumer inbox.

use chrono::{DateTime, Utc};
use insight_application::events::{
    EventEnvelope, InboxClaim, InboxRepository, OutboxRepository, RECORDING_SEGMENT_READY_EVENT,
    RECORDING_SEGMENT_READY_SCHEMA_VERSION, RecordingSegmentReadyPayload, segment_ready_dedup_key,
};
use insight_application::operations::EventOperationsRepository;
use insight_communal::persistence::{
    PostgresMonitoringRepository, PostgresOutboxRepository, PostgresRecordingRepository,
    PostgresRoomRepository,
};
use insight_domain::platform::Platform;
use insight_domain::ports::{MonitoringRepository, RecordingRepository, RoomRepository};
use insight_domain::recording::{RecordingRun, RecordingSegment, RecordingSegmentStatus};
use insight_domain::room::{MonitorRoom, NewMonitorRoom};
use insight_domain::session::LiveSession;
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
async fn segment_ready_update_writes_one_transactional_outbox_event() {
    let pool = test_pool().await;
    let rooms = PostgresRoomRepository::new(pool.clone());
    let room = MonitorRoom::create(
        NewMonitorRoom::new(
            Platform::Douyin,
            format!("reliability-{}", Uuid::now_v7()),
            30,
        ),
        now(1_800_000_000),
    )
    .unwrap();
    rooms.insert(&room).await.unwrap();
    let monitoring = PostgresMonitoringRepository::new(pool.clone());
    let session = LiveSession::start(room.id, now(1_800_000_010));
    monitoring.insert_session(&session).await.unwrap();
    let recordings = PostgresRecordingRepository::new(pool.clone());
    let run = RecordingRun::start(room.id, session.id, now(1_800_000_010));
    recordings.insert_run(&run).await.unwrap();
    let segment = RecordingSegment::pending(
        run.id,
        0,
        format!("recordings/{}/{}/0.ts", room.id, session.id),
        "local".to_string(),
        "video/mp2t".to_string(),
        now(1_800_000_010),
        now(1_800_000_020),
    );
    recordings.insert_segment(&segment).await.unwrap();
    let mut ready = segment.clone();
    ready.status = RecordingSegmentStatus::Ready;
    ready.byte_size = Some(1234);
    ready.sha256 = Some("d".repeat(64));
    ready.attempts = 1;
    ready.uploaded_at = Some(now(1_800_000_025));
    recordings.update_segment(&ready).await.unwrap();

    let dedup_key = segment_ready_dedup_key(segment.id);
    let rows = sqlx::query_as::<_, (String, String, i32, String)>(
        "SELECT event_type, payload, schema_version, dedup_key FROM insight_outbox WHERE dedup_key = $1",
    )
    .bind(&dedup_key)
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].0, RECORDING_SEGMENT_READY_EVENT);
    assert_eq!(rows[0].2, i32::from(RECORDING_SEGMENT_READY_SCHEMA_VERSION));
    assert_eq!(rows[0].3, dedup_key);
    let envelope: EventEnvelope = serde_json::from_str(&rows[0].1).unwrap();
    assert_eq!(envelope.event_type, RECORDING_SEGMENT_READY_EVENT);
    let payload: RecordingSegmentReadyPayload = envelope.decode_payload().unwrap();
    assert_eq!(payload.room_id, room.id);
    assert_eq!(payload.live_session_id, session.id);
    assert_eq!(payload.recording_run_id, run.id);
    assert_eq!(payload.segment_id, segment.id);
    assert_eq!(payload.bucket, "local");
    assert_eq!(payload.object_key, segment.object_key);
    assert_eq!(payload.byte_size, 1234);
    assert_eq!(payload.uploaded_at, now(1_800_000_025));
    let message_id = envelope.message_id;

    recordings.update_segment(&ready).await.unwrap();
    let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM insight_outbox WHERE dedup_key = $1")
        .bind(&dedup_key)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(count, 1);
    let stored_message_id: Uuid =
        sqlx::query_scalar("SELECT message_id FROM insight_outbox WHERE dedup_key = $1")
            .bind(&dedup_key)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(stored_message_id, message_id);

    sqlx::query("DELETE FROM insight_outbox WHERE dedup_key = $1")
        .bind(&dedup_key)
        .execute(&pool)
        .await
        .unwrap();
    rooms.delete(room.id).await.unwrap();
}

#[ignore = "requires INSIGHT_TEST_DATABASE_URL with Liquibase migrations applied"]
#[tokio::test]
async fn outbox_claim_lease_reschedule_and_inbox_dedup_round_trip() {
    let pool = test_pool().await;
    let repository = PostgresOutboxRepository::new(pool.clone());
    let base = now(1_800_000_000);
    let row_id = Uuid::now_v7();
    let message_id = Uuid::now_v7();
    let dedup_key = format!("test-outbox-{row_id}");
    sqlx::query(
        "INSERT INTO insight_outbox (id, message_id, dedup_key, event_type, schema_version, payload, occurred_at) VALUES ($1, $2, $3, 'test.event', 1, '{}', $4)",
    )
    .bind(row_id)
    .bind(message_id)
    .bind(&dedup_key)
    .bind(base)
    .execute(&pool)
    .await
    .unwrap();

    let claimed = repository
        .claim_outbox("test-relay-a", base, 30_000, 10_000)
        .await
        .unwrap();
    let entry = claimed
        .iter()
        .find(|entry| entry.id == row_id)
        .expect("due outbox row is claimed");
    assert_eq!(entry.message_id, message_id);
    assert_eq!(entry.attempts, 1);
    let claimed_again = repository
        .claim_outbox("test-relay-b", base, 30_000, 10_000)
        .await
        .unwrap();
    assert!(claimed_again.iter().all(|entry| entry.id != row_id));

    let after_lease = base + chrono::Duration::seconds(31);
    let reclaimed = repository
        .claim_outbox("test-relay-b", after_lease, 30_000, 10_000)
        .await
        .unwrap();
    let entry = reclaimed
        .iter()
        .find(|entry| entry.id == row_id)
        .expect("expired outbox claim is reclaimable");
    assert_eq!(entry.attempts, 2);

    let reschedule_at = base + chrono::Duration::seconds(100);
    repository
        .reschedule_outbox(row_id, reschedule_at, "simulated broker outage")
        .await
        .unwrap();
    let before_reschedule = repository
        .claim_outbox(
            "test-relay-c",
            base + chrono::Duration::seconds(60),
            30_000,
            10_000,
        )
        .await
        .unwrap();
    assert!(before_reschedule.iter().all(|entry| entry.id != row_id));
    let due_again = repository
        .claim_outbox("test-relay-c", reschedule_at, 30_000, 10_000)
        .await
        .unwrap();
    let entry = due_again
        .iter()
        .find(|entry| entry.id == row_id)
        .expect("rescheduled row becomes due at its new time");
    assert_eq!(entry.attempts, 3);
    repository
        .mark_outbox_published(row_id, reschedule_at)
        .await
        .unwrap();
    let after_publish = repository
        .claim_outbox(
            "test-relay-d",
            base + chrono::Duration::seconds(3600),
            30_000,
            10_000,
        )
        .await
        .unwrap();
    assert!(after_publish.iter().all(|entry| entry.id != row_id));
    let published_at: Option<DateTime<Utc>> =
        sqlx::query_scalar("SELECT published_at FROM insight_outbox WHERE id = $1")
            .bind(row_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(published_at, Some(reschedule_at));

    let consumer = format!("test-consumer-{message_id}");
    assert_eq!(
        repository
            .claim_message(&consumer, message_id, base, 30)
            .await
            .unwrap(),
        InboxClaim::Claimed
    );
    assert_eq!(
        repository
            .claim_message(&consumer, message_id, base, 30)
            .await
            .unwrap(),
        InboxClaim::InProgress,
        "an unexpired unfinished claim is not a completed duplicate"
    );
    assert_eq!(
        repository
            .claim_message(
                &consumer,
                message_id,
                base + chrono::Duration::seconds(31),
                30
            )
            .await
            .unwrap(),
        InboxClaim::Claimed,
        "an expired in-progress claim is reclaimable"
    );
    repository
        .release_message(&consumer, message_id)
        .await
        .unwrap();
    assert_eq!(
        repository
            .claim_message(
                &consumer,
                message_id,
                base + chrono::Duration::seconds(32),
                30
            )
            .await
            .unwrap(),
        InboxClaim::Claimed
    );
    repository
        .complete_message(&consumer, message_id)
        .await
        .unwrap();
    assert_eq!(
        repository
            .claim_message(
                &consumer,
                message_id,
                base + chrono::Duration::seconds(3600),
                30
            )
            .await
            .unwrap(),
        InboxClaim::AlreadyCompleted
    );
    let release_message_id = Uuid::now_v7();
    assert_eq!(
        repository
            .claim_message(&consumer, release_message_id, base, 30)
            .await
            .unwrap(),
        InboxClaim::Claimed
    );
    repository
        .release_message(&consumer, release_message_id)
        .await
        .unwrap();
    assert_eq!(
        repository
            .claim_message(&consumer, release_message_id, base, 30)
            .await
            .unwrap(),
        InboxClaim::Claimed
    );

    sqlx::query("DELETE FROM insight_consumer_inbox WHERE consumer_name = $1")
        .bind(&consumer)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("DELETE FROM insight_outbox WHERE id = $1")
        .bind(row_id)
        .execute(&pool)
        .await
        .unwrap();
}

#[ignore = "requires INSIGHT_TEST_DATABASE_URL with Liquibase migrations applied"]
#[tokio::test]
async fn event_operations_queries_report_outbox_backlog_and_inbox_state() {
    let pool = test_pool().await;
    let repository = PostgresOutboxRepository::new(pool.clone());
    let base = now(1_900_000_000);
    let prefix = format!("ops-test-{}", Uuid::now_v7());
    let before = repository.outbox_stats(base).await.unwrap();
    let before_total = repository.count_outbox().await.unwrap();
    let before_inbox = repository.inbox_stats().await.unwrap();
    let before_inbox_total = repository.count_inbox().await.unwrap();

    let ids: Vec<Uuid> = (0..4).map(|_| Uuid::now_v7()).collect();
    let states = [
        (
            -1_i64,
            1_i32,
            None::<&str>,
            None::<DateTime<Utc>>,
            None::<&str>,
            None::<DateTime<Utc>>,
        ),
        (600, 2, None, None, Some("waiting for backoff"), None),
        (
            -1,
            3,
            Some("relay-test"),
            Some(base + chrono::Duration::seconds(600)),
            None,
            None,
        ),
        (
            -2,
            1,
            None,
            None,
            None,
            Some(base - chrono::Duration::seconds(1)),
        ),
    ];
    for (
        index,
        (available_offset, attempts, claimed_by, claimed_until, last_error, published_at),
    ) in states.into_iter().enumerate()
    {
        sqlx::query(
            "INSERT INTO insight_outbox (id, message_id, dedup_key, event_type, schema_version, payload, occurred_at, available_at, attempts, claimed_by, claimed_until, last_error, published_at, created_at) VALUES ($1, $2, $3, 'test.event', 1, '{}', $4, $5, $6, $7, $8, $9, $10, $11)",
        )
        .bind(ids[index])
        .bind(Uuid::now_v7())
        .bind(format!("{prefix}-{index}"))
        .bind(base)
        .bind(base + chrono::Duration::seconds(available_offset))
        .bind(attempts)
        .bind(claimed_by)
        .bind(claimed_until)
        .bind(last_error)
        .bind(published_at)
        .bind(base + chrono::Duration::seconds(index as i64))
        .execute(&pool)
        .await
        .unwrap();
    }

    let stats = repository.outbox_stats(base).await.unwrap();
    assert_eq!(stats.pending, before.pending + 1);
    assert_eq!(stats.scheduled, before.scheduled + 1);
    assert_eq!(stats.claimed, before.claimed + 1);
    assert_eq!(stats.published, before.published + 1);
    assert_eq!(repository.count_outbox().await.unwrap(), before_total + 4);

    let listed = repository.list_outbox(1000, 0).await.unwrap();
    let by_id = |id: Uuid| listed.iter().find(|row| row.id == id).unwrap();
    let pending = by_id(ids[0]);
    assert_eq!(pending.attempts, 1);
    assert!(pending.claimed_by.is_none());
    assert!(pending.published_at.is_none());
    assert_eq!(pending.available_at, base - chrono::Duration::seconds(1));
    let scheduled = by_id(ids[1]);
    assert_eq!(scheduled.attempts, 2);
    assert_eq!(scheduled.last_error.as_deref(), Some("waiting for backoff"));
    assert_eq!(
        scheduled.available_at,
        base + chrono::Duration::seconds(600)
    );
    let claimed = by_id(ids[2]);
    assert_eq!(claimed.claimed_by.as_deref(), Some("relay-test"));
    assert_eq!(
        claimed.claimed_until,
        Some(base + chrono::Duration::seconds(600))
    );
    let published = by_id(ids[3]);
    assert_eq!(
        published.published_at,
        Some(base - chrono::Duration::seconds(1))
    );
    assert_eq!(
        repository.list_outbox(2, 1).await.unwrap(),
        listed.iter().skip(1).take(2).cloned().collect::<Vec<_>>()
    );

    let consumer = format!("ops-test-{prefix}");
    let claimed_message = Uuid::now_v7();
    let completed_message = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO insight_consumer_inbox (consumer_name, message_id, claimed_at, completed_at) VALUES ($1, $2, $3, NULL), ($1, $4, $5, $6)",
    )
    .bind(&consumer)
    .bind(claimed_message)
    .bind(base)
    .bind(completed_message)
    .bind(base - chrono::Duration::seconds(5))
    .bind(base)
    .execute(&pool)
    .await
    .unwrap();
    let inbox_stats = repository.inbox_stats().await.unwrap();
    assert_eq!(inbox_stats.in_progress, before_inbox.in_progress + 1);
    assert_eq!(inbox_stats.completed, before_inbox.completed + 1);
    assert_eq!(
        repository.count_inbox().await.unwrap(),
        before_inbox_total + 2
    );
    let inbox = repository.list_inbox(1000, 0).await.unwrap();
    let ours: Vec<_> = inbox
        .iter()
        .filter(|record| record.consumer_name == consumer)
        .collect();
    assert_eq!(ours.len(), 2);
    assert_eq!(ours[0].message_id, claimed_message);
    assert!(ours[0].completed_at.is_none());
    assert_eq!(ours[1].message_id, completed_message);
    assert_eq!(ours[1].completed_at, Some(base));
    assert_eq!(
        repository.list_inbox(1, 1).await.unwrap(),
        inbox.iter().skip(1).take(1).cloned().collect::<Vec<_>>()
    );

    sqlx::query("DELETE FROM insight_outbox WHERE dedup_key LIKE $1")
        .bind(format!("{prefix}-%"))
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("DELETE FROM insight_consumer_inbox WHERE consumer_name = $1")
        .bind(&consumer)
        .execute(&pool)
        .await
        .unwrap();
}
