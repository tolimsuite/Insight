//! Ignored smoke tests for the real FFmpeg and ONNX Runtime analytics adapters.
//!
//! Set the environment variables described by each test. These tests never run in the
//! default unit-test suite and never download models.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use chrono::{DateTime, Utc};
use insight_application::analytics::{
    FrameExtractor, SampledFrame, VideoAnalysisOptions, VideoAnalysisService, VisionEngine,
};
use insight_application::targets::{PageRequest, RoomService};
use insight_communal::analytics::{FfmpegFrameExtractor, OrtVisionEngine};
use insight_communal::persistence::{
    PostgresAnalyticsRepository, PostgresMonitoringRepository, PostgresRecordingRepository,
    PostgresRoomRepository,
};
use insight_communal::recording::OpenDalRecordingStorage;
use insight_domain::analytics::{AnalysisStatus, DetectionKind};
use insight_domain::platform::Platform;
use insight_domain::ports::{
    AnalysisRepository, HostFaceRepository, MonitoringRepository, RecordingRepository,
    RecordingStorage,
};
use insight_domain::recording::{RecordingRun, RecordingSegment, RecordingSegmentStatus};
use insight_domain::room::NewMonitorRoom;
use insight_domain::session::LiveSession;
use insight_shared::config::AnalyticsSettings;
use sha2::{Digest, Sha256};
use sqlx::postgres::PgPoolOptions;
use tokio::process::Command;
use uuid::Uuid;

fn model_path(variable: &str) -> PathBuf {
    let value = std::env::var(variable)
        .unwrap_or_else(|_| panic!("{variable} must point to a local ONNX model artifact"));
    let path = PathBuf::from(value);
    assert!(path.is_file(), "{variable} does not name a file");
    path
}

fn sha256_file(path: &Path) -> String {
    let bytes = std::fs::read(path).expect("model artifact is readable");
    let digest = Sha256::digest(bytes);
    digest.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn image_path(directory: &Path, name: &str) -> PathBuf {
    let path = directory.join(name);
    assert!(path.is_file(), "missing test image {}", path.display());
    path
}

fn sampled_frame(path: &Path) -> SampledFrame {
    let image = image::open(path)
        .unwrap_or_else(|error| panic!("open {}: {error}", path.display()))
        .to_rgb8();
    SampledFrame {
        index: 0,
        timestamp: DateTime::from_timestamp(1_790_000_000, 0).expect("valid timestamp"),
        width: image.width(),
        height: image.height(),
        rgb: image.into_raw(),
    }
}

fn cosine_similarity(left: &[f32], right: &[f32]) -> f32 {
    let dot: f32 = left.iter().zip(right).map(|(a, b)| a * b).sum();
    let left_norm = left.iter().map(|value| value * value).sum::<f32>().sqrt();
    let right_norm = right.iter().map(|value| value * value).sum::<f32>().sqrt();
    dot / (left_norm * right_norm)
}

fn valid_bounds(bounds: &insight_domain::analytics::NormalizedBox) -> bool {
    bounds.x1 >= 0.0
        && bounds.y1 >= 0.0
        && bounds.x2 <= 1.0
        && bounds.y2 <= 1.0
        && bounds.x1 < bounds.x2
        && bounds.y1 < bounds.y2
}

fn analytics_settings() -> AnalyticsSettings {
    let mut settings = AnalyticsSettings {
        enabled: true,
        ..AnalyticsSettings::default()
    };
    settings.person_model.path = model_path("INSIGHT_TEST_PERSON_MODEL");
    settings.person_model.sha256 = sha256_file(&settings.person_model.path);
    settings.face_model.path = model_path("INSIGHT_TEST_FACE_MODEL");
    settings.face_model.sha256 = sha256_file(&settings.face_model.path);
    settings.face_embedding_model.path = model_path("INSIGHT_TEST_EMBEDDING_MODEL");
    settings.face_embedding_model.sha256 = sha256_file(&settings.face_embedding_model.path);
    settings
}

#[ignore = "requires local pinned ONNX models and the INSIGHT_TEST_VISION_IMAGE_DIR sample images"]
#[test]
fn real_onnx_models_detect_people_faces_and_match_the_host_reference() {
    let images = PathBuf::from(
        std::env::var("INSIGHT_TEST_VISION_IMAGE_DIR").expect("sample image directory is set"),
    );
    let settings = analytics_settings();
    let engine = OrtVisionEngine::from_settings(&settings).expect("real ORT sessions load");

    let reference = engine
        .embed_reference_face(&std::fs::read(image_path(&images, "obama.jpg")).unwrap())
        .expect("reference inference succeeds")
        .expect("reference image contains a face");
    let same_person = engine
        .embed_reference_face(&std::fs::read(image_path(&images, "obama2.jpg")).unwrap())
        .expect("same-person inference succeeds")
        .expect("same-person image contains a face");
    let other_person = engine
        .embed_reference_face(&std::fs::read(image_path(&images, "biden.jpg")).unwrap())
        .expect("other-person inference succeeds")
        .expect("other-person image contains a face");
    let same_score = cosine_similarity(&reference.embedding, &same_person.embedding);
    let other_score = cosine_similarity(&reference.embedding, &other_person.embedding);
    eprintln!("reference embedding scores: same={same_score:.3} other={other_score:.3}");
    assert!(reference.embedding.len() == 128 && same_person.embedding.len() == 128);
    assert!(same_score > 0.55, "same-person score was {same_score}");
    assert!(other_score < 0.35, "other-person score was {other_score}");
    assert!(same_score > other_score + 0.35);

    let bus = sampled_frame(&image_path(&images, "bus.jpg"));
    let analysis = engine
        .analyze_frame(&bus)
        .expect("full frame inference succeeds");
    eprintln!(
        "full frame: {} persons, {} faces",
        analysis.persons.len(),
        analysis.faces.len()
    );
    assert!(
        !analysis.persons.is_empty(),
        "expected at least one person in bus.jpg"
    );
    assert!(
        !analysis.faces.is_empty(),
        "expected at least one face in bus.jpg"
    );
    assert!(analysis.persons.iter().all(|item| {
        valid_bounds(&item.bounds) && item.confidence >= 0.5 && item.confidence <= 1.0
    }));
    assert!(analysis.faces.iter().all(|item| {
        valid_bounds(&item.bounds)
            && item.confidence >= 0.5
            && item.confidence <= 1.0
            && item.embedding.len() == 128
            && item.embedding.iter().all(|value| value.is_finite())
    }));
}

#[ignore = "requires INSIGHT_TEST_FFMPEG_PATH pointing to a real FFmpeg executable"]
#[tokio::test]
async fn real_ffmpeg_samples_configured_frames_from_a_generated_mpegts_segment() {
    let ffmpeg =
        PathBuf::from(std::env::var("INSIGHT_TEST_FFMPEG_PATH").expect("FFmpeg path is set"));
    let workdir = std::env::temp_dir().join(format!("insight-ffmpeg-smoke-{}", Uuid::now_v7()));
    tokio::fs::create_dir_all(&workdir).await.unwrap();
    let segment_path = workdir.join("fixture.ts");
    let status = Command::new(&ffmpeg)
        .args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
            "testsrc=size=320x240:rate=10",
            "-t",
            "4",
            "-pix_fmt",
            "yuv420p",
            "-c:v",
            "mpeg2video",
            "-f",
            "mpegts",
        ])
        .arg(&segment_path)
        .status()
        .await
        .expect("real FFmpeg starts");
    assert!(status.success(), "FFmpeg fixture generation failed");
    let bytes = tokio::fs::read(&segment_path).await.unwrap();
    let started_at = DateTime::from_timestamp(1_790_000_000, 0).unwrap();
    let segment = RecordingSegment::pending(
        Uuid::now_v7(),
        0,
        "test/ffmpeg-smoke.ts".to_string(),
        "local".to_string(),
        "video/mp2t".to_string(),
        started_at,
        started_at + chrono::Duration::seconds(4),
    );
    let extractor = FfmpegFrameExtractor::new(ffmpeg, workdir.join("frame-spool"));
    let frames = extractor
        .extract(&segment, &bytes, 1, 3)
        .await
        .expect("real FFmpeg frame extraction succeeds");
    assert_eq!(frames.len(), 3);
    assert!(frames.iter().all(|frame| {
        frame.width == 320 && frame.height == 240 && frame.rgb.len() == 320 * 240 * 3
    }));
    assert!(
        frames
            .iter()
            .any(|frame| frame.rgb.iter().any(|byte| *byte != 0))
    );
    assert_eq!(frames[0].timestamp, started_at);
    assert_eq!(
        frames[1].timestamp,
        started_at + chrono::Duration::seconds(1)
    );
    assert_eq!(
        frames[2].timestamp,
        started_at + chrono::Duration::seconds(2)
    );
    let _ = tokio::fs::remove_dir_all(&workdir).await;
}

#[ignore = "requires INSIGHT_TEST_DATABASE_URL, pinned ONNX models, FFmpeg, and sample images"]
#[tokio::test]
async fn full_offline_pipeline_uses_postgres_storage_ffmpeg_models_and_admin_queries() {
    let ffmpeg =
        PathBuf::from(std::env::var("INSIGHT_TEST_FFMPEG_PATH").expect("FFmpeg path is set"));
    let images = PathBuf::from(
        std::env::var("INSIGHT_TEST_VISION_IMAGE_DIR").expect("sample image directory is set"),
    );
    let settings = analytics_settings();
    let database_url = std::env::var("INSIGHT_TEST_DATABASE_URL")
        .expect("migrated PostgreSQL test database URL is set");
    let pool = PgPoolOptions::new()
        .max_connections(4)
        .connect(&database_url)
        .await
        .expect("test PostgreSQL database is reachable");
    let workdir =
        std::env::temp_dir().join(format!("insight-analytics-pipeline-{}", Uuid::now_v7()));
    tokio::fs::create_dir_all(&workdir).await.unwrap();
    let fixture = workdir.join("host-obama.ts");
    let status = Command::new(&ffmpeg)
        .args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-y",
            "-loop",
            "1",
            "-i",
        ])
        .arg(image_path(&images, "obama2.jpg"))
        .args([
            "-t",
            "4",
            "-r",
            "5",
            "-vf",
            "scale=640:-2",
            "-pix_fmt",
            "yuv420p",
            "-c:v",
            "mpeg2video",
            "-f",
            "mpegts",
        ])
        .arg(&fixture)
        .status()
        .await
        .expect("real FFmpeg starts");
    assert!(status.success(), "FFmpeg host fixture generation failed");
    let bytes = tokio::fs::read(&fixture).await.unwrap();

    let started_at = DateTime::from_timestamp(1_790_000_000, 0).unwrap();
    let room_service = Arc::new(RoomService::new(Arc::new(PostgresRoomRepository::new(
        pool.clone(),
    ))));
    let room = room_service
        .create_room(
            NewMonitorRoom::new(
                Platform::Douyin,
                format!("analytics-{}", Uuid::now_v7()),
                30,
            ),
            Utc::now(),
        )
        .await
        .expect("test room is created");
    let monitoring = PostgresMonitoringRepository::new(pool.clone());
    let session = LiveSession::start(room.id, started_at);
    monitoring
        .insert_session(&session)
        .await
        .expect("live session is inserted");
    let recording_store = Arc::new(PostgresRecordingRepository::new(pool.clone()));
    let run = RecordingRun::start(room.id, session.id, started_at);
    recording_store
        .insert_run(&run)
        .await
        .expect("recording run is inserted");
    let object_key = format!("analytics-test/{}.ts", Uuid::now_v7());
    let object_root = workdir.join("objects");
    tokio::fs::create_dir_all(&object_root).await.unwrap();
    let storage = Arc::new(
        OpenDalRecordingStorage::filesystem(&object_root).expect("filesystem object store opens"),
    );
    storage
        .put_bytes(&object_key, bytes.clone())
        .await
        .expect("segment bytes are stored");
    let digest = Sha256::digest(&bytes);
    let mut segment = RecordingSegment::pending(
        run.id,
        0,
        object_key,
        "local".to_string(),
        "video/mp2t".to_string(),
        started_at,
        started_at + chrono::Duration::seconds(4),
    );
    segment.status = RecordingSegmentStatus::Ready;
    segment.byte_size = Some(bytes.len() as u64);
    segment.sha256 = Some(digest.iter().map(|byte| format!("{byte:02x}")).collect());
    segment.attempts = 1;
    segment.uploaded_at = Some(started_at + chrono::Duration::seconds(5));
    recording_store
        .insert_segment(&segment)
        .await
        .expect("ready segment row is inserted");

    let analytics_store = Arc::new(PostgresAnalyticsRepository::new(pool.clone()));
    let analyses: Arc<dyn AnalysisRepository> = analytics_store.clone();
    let host_faces: Arc<dyn HostFaceRepository> = analytics_store;
    let frames = Arc::new(FfmpegFrameExtractor::new(ffmpeg, workdir.join("frames")));
    let vision = Arc::new(
        OrtVisionEngine::from_settings(&settings).expect("real ONNX Runtime sessions load"),
    );
    let options = VideoAnalysisOptions {
        frame_interval_secs: 1,
        max_frames_per_segment: 3,
        face_similarity_threshold: settings.face_similarity_threshold,
    };
    let service = VideoAnalysisService::new(
        room_service.clone(),
        recording_store.clone(),
        storage,
        analyses,
        host_faces,
        frames,
        vision,
        options,
    );
    let reference_bytes = std::fs::read(image_path(&images, "obama.jpg")).unwrap();
    let profile = service
        .enroll_host_face(room.id, &reference_bytes)
        .await
        .expect("real host reference enrollment succeeds");
    assert_eq!(profile.dimensions, 128);

    let detail = service
        .analyze_segment(room.id, segment.id)
        .await
        .expect("real offline analysis succeeds");
    eprintln!(
        "real pipeline: frames={} persons={} faces={} matched={}",
        detail.analysis.sampled_frames,
        detail.analysis.person_detections,
        detail.analysis.face_detections,
        detail.analysis.matched_faces
    );
    assert_eq!(detail.analysis.status, AnalysisStatus::Completed);
    assert_eq!(detail.analysis.room_id, room.id);
    assert_eq!(detail.analysis.live_session_id, session.id);
    assert_eq!(detail.analysis.segment_id, segment.id);
    assert!((1..=3).contains(&detail.analysis.sampled_frames));
    let face_detections: Vec<_> = detail
        .detections
        .iter()
        .filter(|detection| detection.kind == DetectionKind::Face)
        .collect();
    let person_detections: Vec<_> = detail
        .detections
        .iter()
        .filter(|detection| detection.kind == DetectionKind::Person)
        .collect();
    assert_eq!(
        face_detections.len() as u32,
        detail.analysis.face_detections
    );
    assert_eq!(
        person_detections.len() as u32,
        detail.analysis.person_detections
    );
    assert!(
        !face_detections.is_empty(),
        "expected faces in the generated host video"
    );
    let matched: Vec<_> = face_detections
        .iter()
        .filter(|detection| detection.matched == Some(true))
        .collect();
    assert!(!matched.is_empty(), "expected at least one host face match");
    for face in &matched {
        assert_eq!(face.model_name, settings.face_model.name);
        assert_eq!(face.model_version, settings.face_model.version);
        assert!(
            face.similarity.expect("matched face has similarity")
                >= settings.face_similarity_threshold
        );
        assert!(valid_bounds(&face.bounds));
    }
    for person in &person_detections {
        assert_eq!(person.model_name, settings.person_model.name);
        assert_eq!(person.model_version, settings.person_model.version);
        assert!(valid_bounds(&person.bounds));
        assert!(person.similarity.is_none() && person.matched.is_none());
    }

    let page = service
        .list_analyses(room.id, PageRequest::new(1, 10).expect("valid page"))
        .await
        .expect("analysis list query succeeds");
    assert_eq!(page.total, 1);
    assert_eq!(page.items[0].id, detail.analysis.id);
    let stored = service
        .get_analysis(room.id, detail.analysis.id)
        .await
        .expect("analysis detail query succeeds");
    assert_eq!(stored.analysis.id, detail.analysis.id);
    assert_eq!(stored.analysis.room_id, detail.analysis.room_id);
    assert_eq!(
        stored.analysis.live_session_id,
        detail.analysis.live_session_id
    );
    assert_eq!(stored.analysis.segment_id, detail.analysis.segment_id);
    assert_eq!(stored.analysis.status, detail.analysis.status);
    assert_eq!(
        stored.analysis.frame_interval_secs,
        detail.analysis.frame_interval_secs
    );
    assert_eq!(
        stored.analysis.sampled_frames,
        detail.analysis.sampled_frames
    );
    assert_eq!(
        stored.analysis.person_detections,
        detail.analysis.person_detections
    );
    assert_eq!(
        stored.analysis.face_detections,
        detail.analysis.face_detections
    );
    assert_eq!(stored.analysis.matched_faces, detail.analysis.matched_faces);
    assert_eq!(stored.analysis.failure, detail.analysis.failure);
    // PostgreSQL timestamps have microsecond precision while the in-memory run keeps nanoseconds.
    assert_eq!(
        stored.analysis.started_at.timestamp_micros(),
        detail.analysis.started_at.timestamp_micros()
    );
    assert_eq!(
        stored
            .analysis
            .completed_at
            .map(|value| value.timestamp_micros()),
        detail
            .analysis
            .completed_at
            .map(|value| value.timestamp_micros())
    );
    assert_eq!(stored.detections.len(), detail.detections.len());
    assert!(
        stored
            .detections
            .iter()
            .any(|detection| detection.kind == DetectionKind::Face
                && detection.matched == Some(true))
    );
    let stored_profile = service
        .get_host_face(room.id)
        .await
        .expect("host face metadata query succeeds")
        .expect("host face is enrolled");
    assert_eq!(stored_profile.dimensions, 128);

    room_service
        .delete_room(room.id)
        .await
        .expect("test room cleanup succeeds");
    let _ = tokio::fs::remove_dir_all(&workdir).await;
}
