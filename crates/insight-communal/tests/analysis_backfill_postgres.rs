//! Ignored PostgreSQL integration test for analysis backfill candidates and time-range states.

use chrono::{DateTime, Utc};
use insight_communal::persistence::{
    PostgresAnalyticsRepository, PostgresMonitoringRepository, PostgresRecordingRepository,
    PostgresRoomRepository,
};
use insight_domain::analytics::{AnalysisStatus, VideoAnalysis};
use insight_domain::platform::Platform;
use insight_domain::ports::{
    AnalysisRepository, MonitoringRepository, RecordingRepository, RoomRepository,
};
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

fn segment(run_id: Uuid, sequence: u32, start: DateTime<Utc>) -> RecordingSegment {
    let mut segment = RecordingSegment::pending(
        run_id,
        sequence,
        format!("recordings/{run_id}/analysis-backfill-{sequence}.ts"),
        "local".to_string(),
        "video/mp2t".to_string(),
        start,
        start + chrono::Duration::seconds(3),
    );
    segment.status = RecordingSegmentStatus::Ready;
    segment.byte_size = Some(7);
    segment.sha256 = Some("a".repeat(64));
    segment.attempts = 1;
    segment.uploaded_at = Some(start + chrono::Duration::seconds(4));
    segment
}

#[ignore = "requires INSIGHT_TEST_DATABASE_URL with Liquibase migrations applied"]
#[tokio::test]
async fn analysis_states_and_backfill_candidates_respect_latest_status_and_range() {
    let pool = test_pool().await;
    let from = DateTime::from_timestamp(1_900_000_000, 0).unwrap();
    let to = from + chrono::Duration::seconds(7_200);
    let room_repo = PostgresRoomRepository::new(pool.clone());
    let room = MonitorRoom::create(
        NewMonitorRoom::new(
            Platform::Douyin,
            format!("analysis-backfill-{}", Uuid::now_v7()),
            30,
        ),
        from - chrono::Duration::days(1),
    )
    .unwrap();
    room_repo.insert(&room).await.unwrap();
    let monitoring = PostgresMonitoringRepository::new(pool.clone());
    let session = LiveSession::start(room.id, from - chrono::Duration::days(1));
    monitoring.insert_session(&session).await.unwrap();
    let recording_repo = PostgresRecordingRepository::new(pool.clone());
    let analytics = PostgresAnalyticsRepository::new(pool.clone());
    let run = RecordingRun::start(room.id, session.id, from);
    recording_repo.insert_run(&run).await.unwrap();

    let mut ready_segments = Vec::new();
    for (sequence, offset) in [10_i64, 20, 30, 40, 50].into_iter().enumerate() {
        let item = segment(
            run.id,
            sequence as u32,
            from + chrono::Duration::seconds(offset),
        );
        recording_repo.insert_segment(&item).await.unwrap();
        ready_segments.push(item);
    }
    let outside = segment(run.id, 5, to);
    recording_repo.insert_segment(&outside).await.unwrap();
    let mut pending = segment(run.id, 6, from + chrono::Duration::seconds(60));
    pending.status = RecordingSegmentStatus::Pending;
    recording_repo.insert_segment(&pending).await.unwrap();

    let mut completed_host =
        VideoAnalysis::start(room.id, session.id, ready_segments[0].id, 10, from);
    completed_host.complete(3, 3, 3, 1, from + chrono::Duration::seconds(5));
    let mut completed_no_host =
        VideoAnalysis::start(room.id, session.id, ready_segments[1].id, 10, from);
    completed_no_host.complete(2, 2, 2, 0, from + chrono::Duration::seconds(5));
    let mut failed = VideoAnalysis::start(room.id, session.id, ready_segments[2].id, 10, from);
    failed.fail(
        from + chrono::Duration::seconds(5),
        "simulated failure".to_string(),
    );
    let running = VideoAnalysis::start(room.id, session.id, ready_segments[4].id, 10, from);
    for analysis in [&completed_host, &completed_no_host, &failed, &running] {
        analytics.insert_analysis(analysis).await.unwrap();
    }
    analytics.update_analysis(&completed_host).await.unwrap();
    analytics.update_analysis(&completed_no_host).await.unwrap();
    analytics.update_analysis(&failed).await.unwrap();

    let states = analytics
        .list_analysis_segment_states(room.id, from, to)
        .await
        .unwrap();
    assert_eq!(
        states.len(),
        5,
        "outside and non-ready segments are excluded"
    );
    assert_eq!(
        states
            .iter()
            .map(|state| state.segment_id)
            .collect::<Vec<_>>(),
        ready_segments
            .iter()
            .map(|segment| segment.id)
            .collect::<Vec<_>>(),
    );
    assert_eq!(states[0].latest_status, Some(AnalysisStatus::Completed));
    assert_eq!(states[0].latest_matched_faces, 1);
    assert_eq!(states[1].latest_status, Some(AnalysisStatus::Completed));
    assert_eq!(states[1].latest_matched_faces, 0);
    assert_eq!(states[2].latest_status, Some(AnalysisStatus::Failed));
    assert_eq!(states[3].latest_status, None);
    assert_eq!(states[4].latest_status, Some(AnalysisStatus::Running));

    let without_retry = analytics
        .list_backfill_candidates(room.id, from, to, false, 100)
        .await
        .unwrap();
    assert_eq!(without_retry.len(), 1);
    assert_eq!(without_retry[0].segment_id, ready_segments[3].id);
    assert_eq!(without_retry[0].latest_status, None);
    let with_retry = analytics
        .list_backfill_candidates(room.id, from, to, true, 100)
        .await
        .unwrap();
    assert_eq!(
        with_retry
            .iter()
            .map(|state| state.segment_id)
            .collect::<Vec<_>>(),
        vec![ready_segments[2].id, ready_segments[3].id],
    );
    assert_eq!(with_retry[0].latest_status, Some(AnalysisStatus::Failed));
    let limited = analytics
        .list_backfill_candidates(room.id, from, to, true, 1)
        .await
        .unwrap();
    assert_eq!(limited.len(), 1);
    assert_eq!(limited[0].segment_id, ready_segments[2].id);
    let empty = analytics
        .list_backfill_candidates(room.id, from, to, true, 0)
        .await
        .unwrap();
    assert!(empty.is_empty());

    room_repo.delete(room.id).await.unwrap();
}
