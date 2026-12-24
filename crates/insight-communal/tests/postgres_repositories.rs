//! PostgreSQL integration tests for the persistence adapters.

use chrono::{DateTime, Utc};
use insight_application::alerts::HostLiveRepository;
use insight_communal::persistence::{
    PostgresAnalyticsRepository, PostgresDanmakuRepository, PostgresMonitoringRepository,
    PostgresRecordingRepository, PostgresRoomRepository,
};
use insight_domain::alert::{HostLiveAlert, HostLiveAlertKind};
use insight_domain::analytics::{
    AnalysisDetection, DetectionKind, HostFaceProfile, NormalizedBox, VideoAnalysis,
};
use insight_domain::danmaku::DanmakuMessage;
use insight_domain::platform::Platform;
use insight_domain::ports::{
    AnalysisRepository, DanmakuReadRepository, DanmakuRepository, HostFaceRepository,
    MonitoringReadRepository, MonitoringRepository, RecordingReadRepository, RecordingRepository,
    RepositoryError, RoomRepository,
};
use insight_domain::recording::{
    RecordingRun, RecordingRunStatus, RecordingSegment, RecordingSegmentStatus,
};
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
    let monitoring = PostgresMonitoringRepository::new(pool.clone());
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
    assert_eq!(
        monitoring
            .latest_snapshot(room.id)
            .await
            .expect("latest snapshot succeeds"),
        Some(snapshot.clone())
    );
    assert_eq!(
        monitoring
            .list_snapshots(room.id, 10, 0)
            .await
            .expect("snapshot history succeeds"),
        vec![snapshot.clone()]
    );
    assert_eq!(
        monitoring
            .count_snapshots(room.id)
            .await
            .expect("snapshot count succeeds"),
        1
    );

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
    assert_eq!(
        monitoring
            .count_sessions(room.id)
            .await
            .expect("session count succeeds"),
        1
    );
    assert_eq!(
        monitoring
            .list_sessions(room.id, 10, 0)
            .await
            .expect("session history succeeds")
            .len(),
        1
    );

    room_repository
        .delete(room.id)
        .await
        .expect("room delete cascades");
}

#[ignore = "requires INSIGHT_TEST_DATABASE_URL with Liquibase migrations applied"]
#[tokio::test]
async fn viewer_heat_aggregates_live_snapshots_and_host_transitions() {
    let pool = test_pool().await;
    let room_repository = PostgresRoomRepository::new(pool.clone());
    let monitoring = PostgresMonitoringRepository::new(pool.clone());
    let analytics = PostgresAnalyticsRepository::new(pool.clone());
    let platform_room_id = format!("test-heat-{}", Uuid::now_v7());
    let room = MonitorRoom::create(
        NewMonitorRoom::new(Platform::Douyin, &platform_room_id, 30),
        now(1_790_000_000),
    )
    .expect("room is valid");
    room_repository
        .insert(&room)
        .await
        .expect("room insert succeeds");
    let from = now(1_790_000_040);
    let to = now(1_790_000_040 + 180);
    let session = LiveSession::start(room.id, now(1_790_000_010));
    monitoring
        .insert_session(&session)
        .await
        .expect("session insert succeeds");

    for (offset, status, viewers) in [
        (10, LiveStatus::Live, Some(20)),
        (40, LiveStatus::Live, Some(40)),
        (70, LiveStatus::Live, Some(30)),
        (80, LiveStatus::Offline, Some(99)),
        (90, LiveStatus::Live, None),
        (130, LiveStatus::Live, Some(15)),
    ] {
        let snapshot = RoomSnapshot::new(
            room.id,
            Some(&session),
            now(1_790_000_040 + offset),
            status,
            viewers,
        )
        .expect("snapshot is valid");
        monitoring
            .insert_snapshot(&snapshot)
            .await
            .expect("snapshot insert succeeds");
    }
    for (kind, occurred_at, faces) in [
        (HostLiveAlertKind::HostLiveStarted, now(1_790_000_010), 1),
        (HostLiveAlertKind::HostLiveEnded, now(1_790_000_090), 0),
        (HostLiveAlertKind::HostLiveStarted, now(1_790_000_140), 1),
    ] {
        let alert = HostLiveAlert::new(
            room.id,
            session.id,
            kind,
            occurred_at,
            "test transition".to_string(),
            0,
            faces,
            None,
        );
        analytics
            .insert_alert(&alert)
            .await
            .expect("alert insert succeeds");
    }

    let heat = monitoring
        .viewer_heat(room.id, from, to)
        .await
        .expect("viewer heat succeeds");
    assert_eq!(heat.buckets.len(), 3);
    assert_eq!(heat.buckets[0].started_at, from);
    assert_eq!(heat.buckets[0].max_viewers, 40);
    assert_eq!(heat.buckets[0].sample_count, 2);
    assert!((heat.buckets[0].average_viewers - 30.0).abs() < 1e-9);
    assert_eq!(heat.buckets[1].max_viewers, 30);
    assert_eq!(heat.buckets[1].sample_count, 1);
    assert_eq!(heat.buckets[2].max_viewers, 15);
    assert_eq!(heat.host_intervals.len(), 2);
    assert_eq!(heat.host_intervals[0].started_at, from);
    assert_eq!(heat.host_intervals[0].ended_at, Some(now(1_790_000_090)));
    assert_eq!(heat.host_intervals[1].started_at, now(1_790_000_140));
    assert_eq!(heat.host_intervals[1].ended_at, None);

    room_repository
        .delete(room.id)
        .await
        .expect("room delete cascades");
}

#[ignore = "requires INSIGHT_TEST_DATABASE_URL with Liquibase migrations applied"]
#[tokio::test]
async fn recording_and_danmaku_round_trip_through_postgres() {
    let pool = test_pool().await;
    let rooms = PostgresRoomRepository::new(pool.clone());
    let monitoring = PostgresMonitoringRepository::new(pool.clone());
    let room = MonitorRoom::create(
        NewMonitorRoom::new(Platform::Douyin, format!("test-{}", Uuid::now_v7()), 30),
        now(1_790_000_000),
    )
    .unwrap();
    rooms.insert(&room).await.unwrap();
    let session = LiveSession::start(room.id, now(1_790_000_010));
    monitoring.insert_session(&session).await.unwrap();

    let recordings = PostgresRecordingRepository::new(pool.clone());
    let mut first_run = RecordingRun::start(room.id, session.id, now(1_790_000_010));
    recordings.insert_run(&first_run).await.unwrap();
    first_run.finish(
        RecordingRunStatus::Failed,
        now(1_790_000_020),
        Some(1),
        Some("test failure".to_string()),
    );
    recordings.update_run(&first_run).await.unwrap();
    let known_runs = recordings.list_runs(room.id, 10, 0).await.unwrap();
    assert_eq!(known_runs, vec![first_run.clone()]);
    assert_eq!(recordings.count_runs(room.id).await.unwrap(), 1);
    assert_eq!(
        recordings.find_run(room.id, first_run.id).await.unwrap(),
        Some(first_run.clone())
    );
    assert!(
        recordings
            .find_run(Uuid::now_v7(), first_run.id)
            .await
            .unwrap()
            .is_none()
    );

    let second_run = RecordingRun::start(room.id, session.id, now(1_790_000_030));
    recordings.insert_run(&second_run).await.unwrap();
    assert_eq!(
        recordings
            .interrupt_running_runs(session.id, now(1_790_000_040), "restart")
            .await
            .unwrap(),
        1
    );
    let run_status: String =
        sqlx::query_scalar("SELECT status FROM insight_recording_run WHERE id = $1")
            .bind(second_run.id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(run_status, "interrupted");
    let ordered_runs = recordings.list_runs(room.id, 10, 0).await.unwrap();
    assert_eq!(ordered_runs.len(), 2);
    assert_eq!(ordered_runs[0].id, second_run.id);
    assert_eq!(ordered_runs[1].id, first_run.id);
    assert_eq!(recordings.count_runs(room.id).await.unwrap(), 2);

    let segment = RecordingSegment::pending(
        second_run.id,
        0,
        format!("recordings/{}/0.ts", second_run.id),
        "test".to_string(),
        "video/mp2t".to_string(),
        now(1_790_000_030),
        now(1_790_000_040),
    );
    recordings.insert_segment(&segment).await.unwrap();
    assert!(
        recordings
            .list_recoverable_segments()
            .await
            .unwrap()
            .iter()
            .any(|item| item.id == segment.id)
    );
    let mut ready = segment.clone();
    ready.status = RecordingSegmentStatus::Ready;
    ready.byte_size = Some(123);
    ready.sha256 = Some("a".repeat(64));
    ready.attempts = 2;
    ready.uploaded_at = Some(now(1_790_000_050));
    recordings.update_segment(&ready).await.unwrap();
    let stored: (String, Option<i64>, i32) = sqlx::query_as(
        "SELECT status, byte_size, attempts FROM insight_recording_segment WHERE id = $1",
    )
    .bind(segment.id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(stored, ("ready".to_string(), Some(123), 2));
    assert!(
        recordings
            .list_recoverable_segments()
            .await
            .unwrap()
            .iter()
            .all(|item| item.id != segment.id)
    );
    assert_eq!(
        recordings
            .list_segments(second_run.id, 10, 0)
            .await
            .unwrap(),
        vec![ready.clone()]
    );
    assert_eq!(recordings.count_segments(second_run.id).await.unwrap(), 1);
    assert_eq!(
        recordings.find_segment(room.id, segment.id).await.unwrap(),
        Some(ready.clone())
    );
    assert!(
        recordings
            .find_segment(Uuid::now_v7(), segment.id)
            .await
            .unwrap()
            .is_none()
    );

    let danmaku = PostgresDanmakuRepository::new(pool.clone());
    let message = DanmakuMessage::new(
        room.id,
        Some(session.id),
        Some("message-1".to_string()),
        Some("tester".to_string()),
        "hello".to_string(),
        now(1_790_000_045),
    )
    .unwrap();
    danmaku.insert(&message).await.unwrap();
    danmaku.insert(&message).await.unwrap();
    let count: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM insight_danmaku_message WHERE room_id = $1")
            .bind(room.id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(count, 1);
    assert_eq!(
        danmaku.list_messages(room.id, None, 10, 0).await.unwrap(),
        vec![message.clone()]
    );
    assert_eq!(danmaku.count_messages(room.id, None).await.unwrap(), 1);
    assert_eq!(
        danmaku
            .list_messages(room.id, Some(session.id), 10, 0)
            .await
            .unwrap(),
        vec![message.clone()]
    );
    assert_eq!(
        danmaku
            .count_messages(room.id, Some(Uuid::now_v7()))
            .await
            .unwrap(),
        0
    );
    let newer = DanmakuMessage::new(
        room.id,
        Some(session.id),
        Some("message-2".to_string()),
        Some("tester".to_string()),
        "newer".to_string(),
        now(1_790_000_050),
    )
    .unwrap();
    danmaku.insert(&newer).await.unwrap();
    assert_eq!(
        danmaku.list_messages(room.id, None, 1, 0).await.unwrap(),
        vec![newer.clone()]
    );
    assert_eq!(
        danmaku.list_messages(room.id, None, 1, 1).await.unwrap(),
        vec![message.clone()]
    );
    assert_eq!(danmaku.count_messages(room.id, None).await.unwrap(), 2);
    assert_eq!(
        danmaku
            .list_messages(room.id, Some(Uuid::now_v7()), 10, 0)
            .await
            .unwrap(),
        Vec::new()
    );

    rooms.delete(room.id).await.unwrap();
    let count: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM insight_recording_run WHERE room_id = $1")
            .bind(room.id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(count, 0);
}

#[ignore = "requires INSIGHT_TEST_DATABASE_URL with Liquibase migrations applied"]
#[tokio::test]
async fn analytics_round_trip_through_postgres() {
    let pool = test_pool().await;
    let rooms = PostgresRoomRepository::new(pool.clone());
    let monitoring = PostgresMonitoringRepository::new(pool.clone());
    let room = MonitorRoom::create(
        NewMonitorRoom::new(Platform::Douyin, format!("test-{}", Uuid::now_v7()), 30),
        now(1_790_000_000),
    )
    .unwrap();
    rooms.insert(&room).await.unwrap();
    let session = LiveSession::start(room.id, now(1_790_000_010));
    monitoring.insert_session(&session).await.unwrap();
    let recordings = PostgresRecordingRepository::new(pool.clone());
    let run = RecordingRun::start(room.id, session.id, now(1_790_000_010));
    recordings.insert_run(&run).await.unwrap();
    let segment = RecordingSegment::pending(
        run.id,
        0,
        format!("recordings/{}/0.ts", run.id),
        "test".to_string(),
        "video/mp2t".to_string(),
        now(1_790_000_010),
        now(1_790_000_020),
    );
    recordings.insert_segment(&segment).await.unwrap();
    let mut ready = segment.clone();
    ready.status = RecordingSegmentStatus::Ready;
    ready.byte_size = Some(42);
    ready.sha256 = Some("b".repeat(64));
    ready.uploaded_at = Some(now(1_790_000_025));
    recordings.update_segment(&ready).await.unwrap();

    let analytics = PostgresAnalyticsRepository::new(pool.clone());
    let mut analysis =
        VideoAnalysis::start(room.id, session.id, segment.id, 10, now(1_790_000_030));
    analytics.insert_analysis(&analysis).await.unwrap();
    assert_eq!(
        analytics.find_analysis(room.id, analysis.id).await.unwrap(),
        Some(analysis.clone())
    );
    assert!(
        analytics
            .find_analysis(Uuid::now_v7(), analysis.id)
            .await
            .unwrap()
            .is_none()
    );

    let person = AnalysisDetection {
        id: Uuid::now_v7(),
        analysis_id: analysis.id,
        frame_index: 0,
        frame_timestamp: now(1_790_000_030),
        kind: DetectionKind::Person,
        bounds: NormalizedBox {
            x1: 0.1,
            y1: 0.2,
            x2: 0.5,
            y2: 0.9,
        },
        confidence: 0.9,
        model_name: "yolox-nano".to_string(),
        model_version: "coco-416".to_string(),
        similarity: None,
        matched: None,
    };
    let face = AnalysisDetection {
        id: Uuid::now_v7(),
        analysis_id: analysis.id,
        frame_index: 0,
        frame_timestamp: now(1_790_000_030),
        kind: DetectionKind::Face,
        bounds: NormalizedBox {
            x1: 0.2,
            y1: 0.1,
            x2: 0.4,
            y2: 0.4,
        },
        confidence: 0.8,
        model_name: "scrfd-2.5g-bnkps".to_string(),
        model_version: "640".to_string(),
        similarity: Some(0.72),
        matched: Some(true),
    };
    analytics
        .insert_detections(&[person.clone(), face.clone()])
        .await
        .unwrap();
    analysis.complete(1, 1, 1, 1, now(1_790_000_040));
    analytics.update_analysis(&analysis).await.unwrap();
    assert_eq!(
        analytics.list_analyses(room.id, 10, 0).await.unwrap(),
        vec![analysis.clone()]
    );
    assert_eq!(analytics.count_analyses(room.id).await.unwrap(), 1);
    assert_eq!(
        analytics.find_analysis(room.id, analysis.id).await.unwrap(),
        Some(analysis.clone())
    );
    assert_eq!(
        analytics.list_detections(analysis.id).await.unwrap(),
        vec![face.clone(), person.clone()]
    );

    let mut profile = HostFaceProfile {
        room_id: room.id,
        model_name: "mobile-facenet".to_string(),
        model_version: "qaihub-0.70.0".to_string(),
        embedding: vec![0.25, -0.5, 0.75],
        image_sha256: "c".repeat(64),
        updated_at: now(1_790_000_050),
    };
    analytics.upsert(&profile).await.unwrap();
    assert_eq!(analytics.get(room.id).await.unwrap(), Some(profile.clone()));
    profile.embedding = vec![-0.125, 0.5, 0.75];
    profile.updated_at = now(1_790_000_060);
    analytics.upsert(&profile).await.unwrap();
    assert_eq!(analytics.get(room.id).await.unwrap(), Some(profile.clone()));
    assert!(analytics.delete(room.id).await.unwrap());
    assert_eq!(analytics.get(room.id).await.unwrap(), None);
    assert!(!analytics.delete(room.id).await.unwrap());
    analytics.upsert(&profile).await.unwrap();

    rooms.delete(room.id).await.unwrap();
    assert!(
        analytics
            .find_analysis(room.id, analysis.id)
            .await
            .unwrap()
            .is_none()
    );
    assert!(
        analytics
            .list_detections(analysis.id)
            .await
            .unwrap()
            .is_empty()
    );
    assert_eq!(analytics.get(room.id).await.unwrap(), None);
}
