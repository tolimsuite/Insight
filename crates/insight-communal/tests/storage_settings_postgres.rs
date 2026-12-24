//! Ignored integration test for atomic storage-profile switching against PostgreSQL.

use std::sync::Arc;

use chrono::Utc;
use insight_application::storage_settings::StorageSettingsRepository;
use insight_communal::persistence::{
    PostgresMonitoringRepository, PostgresRecordingRepository, PostgresRoomRepository,
    PostgresStorageSettingsRepository,
};
use insight_domain::platform::Platform;
use insight_domain::ports::{MonitoringRepository, RecordingRepository, RoomRepository};
use insight_domain::recording::{RecordingRun, RecordingSegment};
use insight_domain::room::{MonitorRoom, NewMonitorRoom};
use insight_domain::session::LiveSession;
use insight_shared::config::{StorageProvider, StorageSettings};
use insight_shared::crypto::CredentialCipher;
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

#[ignore = "requires INSIGHT_TEST_DATABASE_URL with Liquibase 0.9.0 migrations applied"]
#[tokio::test]
async fn first_storage_save_binds_legacy_segments_to_the_environment_profile() {
    let pool = test_pool().await;
    let previous_active: Option<Uuid> =
        sqlx::query_scalar("SELECT active_profile_id FROM insight_storage_settings WHERE id = 1")
            .fetch_one(&pool)
            .await
            .expect("storage settings singleton exists");

    let room_store = Arc::new(PostgresRoomRepository::new(pool.clone()));
    let room = MonitorRoom::create(
        NewMonitorRoom::new(
            Platform::Douyin,
            format!("storage-settings-{}", Uuid::now_v7()),
            30,
        ),
        Utc::now(),
    )
    .expect("room is valid");
    room_store.insert(&room).await.expect("room insert");
    let session = LiveSession::start(room.id, Utc::now());
    PostgresMonitoringRepository::new(pool.clone())
        .insert_session(&session)
        .await
        .expect("session insert");
    let recording = Arc::new(PostgresRecordingRepository::new(pool.clone()));
    let run = RecordingRun::start(room.id, session.id, Utc::now());
    recording.insert_run(&run).await.expect("run insert");
    let segment = RecordingSegment::pending(
        run.id,
        0,
        format!("storage-settings/{}.ts", Uuid::now_v7()),
        "legacy-bucket".to_string(),
        "video/mp2t".to_string(),
        Utc::now(),
        Utc::now(),
    );
    recording
        .insert_segment(&segment)
        .await
        .expect("segment insert");
    assert_eq!(segment.storage_profile_id, None);

    sqlx::query("UPDATE insight_storage_settings SET active_profile_id = NULL WHERE id = 1")
        .execute(&pool)
        .await
        .expect("active profile is cleared for the test");

    let cipher =
        Arc::new(CredentialCipher::from_hex(&"22".repeat(32)).expect("test cipher key is valid"));
    let repository = PostgresStorageSettingsRepository::new(pool.clone(), Some(cipher));
    let legacy = StorageSettings {
        provider: StorageProvider::Filesystem,
        bucket: "legacy-bucket".to_string(),
        root: "/tmp/insight-legacy-recordings".into(),
        ..StorageSettings::default()
    };
    let mut replacement = StorageSettings {
        provider: StorageProvider::S3,
        bucket: "new-bucket".to_string(),
        endpoint: "https://s3.example".to_string(),
        region: "us-east-1".to_string(),
        access_key_id: "new-access".to_string(),
        secret_access_key: "new-secret".to_string(),
        ..StorageSettings::default()
    };
    let profile = repository
        .save_active(&replacement, &legacy)
        .await
        .expect("first save succeeds");
    assert_eq!(profile.settings.bucket, "new-bucket");
    assert_eq!(
        repository.active_profile().await.unwrap().unwrap().id,
        profile.id
    );

    let legacy_id: Option<Uuid> = sqlx::query_scalar(
        "SELECT storage_profile_id FROM insight_recording_segment WHERE id = $1",
    )
    .bind(segment.id)
    .fetch_one(&pool)
    .await
    .unwrap();
    let legacy_id = legacy_id.expect("legacy segment is bound to the environment profile");
    assert_ne!(legacy_id, profile.id);
    let legacy_profile = repository
        .find_profile(legacy_id)
        .await
        .unwrap()
        .expect("legacy profile exists");
    assert_eq!(
        legacy_profile.settings.provider,
        StorageProvider::Filesystem
    );
    assert_eq!(legacy_profile.settings.bucket, "legacy-bucket");
    let sealed: Vec<u8> = sqlx::query_scalar(
        "SELECT encrypted_credentials FROM insight_storage_profiles WHERE id = $1",
    )
    .bind(profile.id)
    .fetch_one(&pool)
    .await
    .unwrap();
    let sealed_text = String::from_utf8_lossy(&sealed);
    assert!(!sealed_text.contains("new-access"));
    assert!(!sealed_text.contains("new-secret"));

    let after_active_segment = RecordingSegment::pending(
        run.id,
        1,
        format!("storage-settings/{}.ts", Uuid::now_v7()),
        "legacy-bucket".to_string(),
        "video/mp2t".to_string(),
        Utc::now(),
        Utc::now(),
    );
    recording
        .insert_segment(&after_active_segment)
        .await
        .unwrap();
    replacement.bucket = "newer-bucket".to_string();
    repository.save_active(&replacement, &legacy).await.unwrap();
    let still_unbound: Option<Uuid> = sqlx::query_scalar(
        "SELECT storage_profile_id FROM insight_recording_segment WHERE id = $1",
    )
    .bind(after_active_segment.id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(still_unbound, None);

    sqlx::query("UPDATE insight_storage_settings SET active_profile_id = $1 WHERE id = 1")
        .bind(previous_active)
        .execute(&pool)
        .await
        .unwrap();
    room_store.delete(room.id).await.unwrap();
}
