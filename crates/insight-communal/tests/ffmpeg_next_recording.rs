mod common;

use std::net::TcpListener;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use insight_application::recording::{
    FinalizedSegment, LiveRecorder, RecorderPlan, RecordingError, SegmentSink,
};
use insight_communal::recording::FfmpegLiveRecorder;
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use common::generate_mpegts_fixture;

#[derive(Default)]
struct CollectingSink {
    segments: Mutex<Vec<FinalizedSegment>>,
}

#[async_trait]
impl SegmentSink for CollectingSink {
    async fn finalize(&self, segment: FinalizedSegment) -> Result<(), RecordingError> {
        self.segments.lock().expect("sink lock").push(segment);
        Ok(())
    }
}

#[tokio::test]
async fn ffmpeg_next_records_and_rotates_generated_mpegts_without_external_ffmpeg() {
    let root = std::env::temp_dir().join(format!("insight-recording-next-{}", Uuid::now_v7()));
    let spool = root.join("spool");
    std::fs::create_dir_all(&root).expect("test temp directory");
    let input = root.join("input.ts");
    generate_mpegts_fixture(&input, 320, 240, 10, 6, None).expect("generate input fixture");
    let recorder = FfmpegLiveRecorder::new(spool);
    let run_id = Uuid::now_v7();
    let sink = Arc::new(CollectingSink::default());
    let exit = recorder
        .record(
            RecorderPlan {
                run_id,
                room_id: Uuid::now_v7(),
                live_session_id: Uuid::now_v7(),
                stream_url: input.to_string_lossy().into_owned(),
                segment_seconds: 2,
                engine_config: None,
            },
            CancellationToken::new(),
            sink.clone(),
        )
        .await
        .expect("embedded FFmpeg recording finishes");
    assert!(exit.success, "recording failed: {:?}", exit.failure);
    let segments = sink.segments.lock().expect("sink lock").clone();
    assert!(
        segments.len() >= 2,
        "expected keyframe-aligned rotation into multiple segments, got {}",
        segments.len()
    );
    for (expected_sequence, segment) in segments.iter().enumerate() {
        assert_eq!(segment.run_id, run_id);
        assert_eq!(segment.sequence as usize, expected_sequence);
        assert!(segment.ended_at > segment.started_at);
        assert_eq!(
            segment.path.file_name().and_then(|name| name.to_str()),
            Some(format!("{run_id}_{expected_sequence:06}.ts").as_str()),
            "segment path follows the deterministic spool naming"
        );
        let bytes = std::fs::read(&segment.path).expect("segment file exists after finalize");
        assert!(!bytes.is_empty());
        assert_eq!(bytes.len() % 188, 0, "MPEG-TS packets are 188 bytes");
        assert_eq!(bytes[0], 0x47, "MPEG-TS sync byte");
    }
    let _ = std::fs::remove_dir_all(&root);
}
#[tokio::test]
async fn ffmpeg_next_recording_cancellation_interrupts_blocked_http_input() {
    let root = std::env::temp_dir().join(format!("insight-recording-cancel-{}", Uuid::now_v7()));
    let spool = root.join("spool");
    std::fs::create_dir_all(&root).expect("test temp directory");
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind hanging media server");
    let address = listener.local_addr().expect("hanging media server address");
    let (connected_tx, connected_rx) = tokio::sync::oneshot::channel();
    let (release_tx, release_rx) = std::sync::mpsc::channel::<()>();
    let server = std::thread::spawn(move || {
        let Ok((_stream, _)) = listener.accept() else {
            return;
        };
        let _ = connected_tx.send(());
        let _ = release_rx.recv_timeout(Duration::from_secs(5));
    });
    let recorder = FfmpegLiveRecorder::new(spool);
    let sink = Arc::new(CollectingSink::default());
    let cancellation = CancellationToken::new();
    let task_cancellation = cancellation.clone();
    let task_sink = sink.clone();
    let record_task = tokio::spawn(async move {
        recorder
            .record(
                RecorderPlan {
                    run_id: Uuid::now_v7(),
                    room_id: Uuid::now_v7(),
                    live_session_id: Uuid::now_v7(),
                    stream_url: format!("http://{address}/hanging.ts"),
                    segment_seconds: 2,
                    engine_config: None,
                },
                task_cancellation,
                task_sink,
            )
            .await
    });
    tokio::time::timeout(Duration::from_secs(3), connected_rx)
        .await
        .expect("recorder connected to the media server")
        .expect("media server signalled the connection");
    cancellation.cancel();
    let exit = tokio::time::timeout(Duration::from_secs(3), record_task)
        .await
        .expect("cancelled recording task stops promptly")
        .expect("recording task did not panic")
        .expect("recording task result");
    assert!(
        exit.success,
        "cancellation is a clean exit: {:?}",
        exit.failure
    );
    assert!(sink.segments.lock().expect("sink lock").is_empty());
    let _ = release_tx.send(());
    let _ = server.join();
    let _ = std::fs::remove_dir_all(&root);
}
