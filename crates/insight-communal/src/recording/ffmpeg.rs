//! FFmpeg subprocess adapter for continuous segmented recording.

use std::path::{Path, PathBuf};

use async_trait::async_trait;
use chrono::{Duration as ChronoDuration, Utc};
use insight_application::recording::{
    FinalizedSegment, LiveRecorder, RecorderPlan, RecordingError, RecordingExit, SegmentSink,
    spool_run_dir,
};
use std::sync::Arc;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, Command};
use tokio_util::sync::CancellationToken;

/// FFmpeg recorder that writes MPEG-TS segments to local spool files.
#[derive(Clone)]
pub struct FfmpegLiveRecorder {
    ffmpeg_path: PathBuf,
    spool_root: PathBuf,
}

impl FfmpegLiveRecorder {
    /// Create a recorder using the named FFmpeg executable and spool directory.
    pub fn new(ffmpeg_path: PathBuf, spool_root: PathBuf) -> Self {
        Self {
            ffmpeg_path,
            spool_root,
        }
    }
}

#[async_trait]
impl LiveRecorder for FfmpegLiveRecorder {
    async fn record(
        &self,
        plan: RecorderPlan,
        cancellation: CancellationToken,
        sink: Arc<dyn SegmentSink>,
    ) -> Result<RecordingExit, RecordingError> {
        let run_dir = spool_run_dir(&self.spool_root, plan.run_id);
        tokio::fs::create_dir_all(&run_dir).await?;
        let pattern = run_dir.join(format!("{}_%06d.ts", plan.run_id));
        let started_at = Utc::now();
        let mut child = spawn_ffmpeg(&self.ffmpeg_path, &plan, &pattern).await?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| RecordingError::Backend("ffmpeg stdout is unavailable".to_string()))?;
        let stderr = child
            .stderr
            .take()
            .ok_or_else(|| RecordingError::Backend("ffmpeg stderr is unavailable".to_string()))?;
        let mut stdin = child.stdin.take();
        let mut lines = BufReader::new(stdout).lines();
        let stderr_drain = tokio::spawn(drain_stderr(stderr));
        let mut sequence = 0_u32;
        let mut stop_sent = false;

        loop {
            tokio::select! {
                line = lines.next_line() => {
                    match line {
                        Ok(Some(line)) => {
                            let Some(finalized) = parse_segment_line(
                                &line,
                                &plan,
                                sequence,
                                started_at,
                                &run_dir,
                            ) else {
                                continue;
                            };
                            sequence = sequence.saturating_add(1);
                            if let Err(error) = sink.finalize(finalized).await {
                                tracing::warn!(%error, run_id = %plan.run_id, "finalized recording segment was not stored");
                            }
                        }
                        Ok(None) => break,
                        Err(error) => {
                            let _ = child.kill().await;
                            let _ = stderr_drain.await;
                            return Err(RecordingError::Backend(format!(
                                "failed to read ffmpeg segment list: {error}"
                            )));
                        }
                    }
                }
                _ = cancellation.cancelled(), if !stop_sent => {
                    stop_sent = true;
                    if let Some(input) = stdin.as_mut() {
                        let _ = input.write_all(b"q\n").await;
                        let _ = input.flush().await;
                    } else {
                        let _ = child.start_kill();
                    }
                }
            }
        }

        let status = child.wait().await.map_err(|error| {
            RecordingError::Backend(format!("failed to wait for ffmpeg: {error}"))
        })?;
        let _ = stderr_drain.await;
        let _ = tokio::fs::remove_dir(&run_dir).await;
        Ok(RecordingExit {
            success: status.success(),
            exit_code: status.code(),
            failure: if status.success() {
                None
            } else {
                Some("ffmpeg exited unsuccessfully".to_string())
            },
        })
    }
}

async fn spawn_ffmpeg(
    executable: &Path,
    plan: &RecorderPlan,
    pattern: &Path,
) -> Result<Child, RecordingError> {
    let segment_seconds = plan.segment_seconds.to_string();
    Command::new(executable)
        .arg("-hide_banner")
        .arg("-loglevel")
        .arg("error")
        .arg("-y")
        .arg("-i")
        .arg(&plan.stream_url)
        .args(["-map", "0", "-c", "copy"])
        .args(["-f", "segment", "-segment_time", &segment_seconds])
        .args(["-reset_timestamps", "1"])
        .args(["-segment_format", "mpegts"])
        .args(["-segment_list", "pipe:1", "-segment_list_type", "csv"])
        .arg(pattern)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .map_err(|error| RecordingError::Backend(format!("failed to start ffmpeg: {error}")))
}

async fn drain_stderr(stderr: tokio::process::ChildStderr) {
    let mut lines = BufReader::new(stderr).lines();
    while matches!(lines.next_line().await, Ok(Some(_))) {}
}

fn parse_segment_line(
    line: &str,
    plan: &RecorderPlan,
    sequence: u32,
    started_at: chrono::DateTime<Utc>,
    run_dir: &Path,
) -> Option<FinalizedSegment> {
    let mut fields = line.rsplitn(3, ',');
    let ended_at = fields.next()?.trim().parse::<f64>().ok()?;
    let started_seconds = fields.next()?.trim().parse::<f64>().ok()?;
    let path = fields.next()?.trim().trim_matches('"').to_string();
    if path.is_empty() || !started_seconds.is_finite() || !ended_at.is_finite() {
        return None;
    }
    let start_offset = ChronoDuration::milliseconds((started_seconds.max(0.0) * 1_000.0) as i64);
    let end_offset =
        ChronoDuration::milliseconds((ended_at.max(started_seconds).max(0.0) * 1_000.0) as i64);
    let reported = PathBuf::from(path);
    let path = if reported.is_absolute() {
        reported
    } else {
        run_dir.join(reported)
    };
    Some(FinalizedSegment {
        run_id: plan.run_id,
        room_id: plan.room_id,
        live_session_id: plan.live_session_id,
        sequence,
        path,
        started_at: started_at + start_offset,
        ended_at: started_at + end_offset,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plan() -> RecorderPlan {
        RecorderPlan {
            run_id: uuid::Uuid::now_v7(),
            room_id: uuid::Uuid::now_v7(),
            live_session_id: uuid::Uuid::now_v7(),
            stream_url: "https://example.invalid/live.flv".to_string(),
            segment_seconds: 60,
        }
    }

    #[test]
    fn parses_finalized_segment_list_rows() {
        let plan = plan();
        let started_at = chrono::DateTime::from_timestamp(1_790_000_000, 0).unwrap();
        let segment = parse_segment_line(
            "/tmp/out_000001.ts,10.5,20.25",
            &plan,
            1,
            started_at,
            Path::new("/tmp"),
        )
        .unwrap();
        assert_eq!(segment.sequence, 1);
        assert_eq!(segment.path, PathBuf::from("/tmp/out_000001.ts"));
        assert_eq!(
            segment.started_at,
            started_at + ChronoDuration::milliseconds(10_500)
        );
        assert_eq!(
            segment.ended_at,
            started_at + ChronoDuration::milliseconds(20_250)
        );
    }

    #[test]
    fn ignores_non_segment_output() {
        let plan = plan();
        assert!(parse_segment_line("not csv", &plan, 0, Utc::now(), Path::new("/tmp")).is_none());
    }
}
