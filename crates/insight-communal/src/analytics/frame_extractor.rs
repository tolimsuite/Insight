//! FFmpeg-based frame sampling for finalized recording segments.

use std::path::PathBuf;
use std::time::Duration;

use async_trait::async_trait;
use insight_application::analytics::{AnalyticsError, FrameExtractor, SampledFrame};
use insight_domain::recording::RecordingSegment;
use tokio::process::Command;
use uuid::Uuid;

const FFMPEG_EXTRACTION_TIMEOUT: Duration = Duration::from_secs(300);

/// Extract JPEG frames from a finalized MPEG-TS segment using an external FFmpeg process.
#[derive(Debug, Clone)]
pub struct FfmpegFrameExtractor {
    ffmpeg_path: PathBuf,
    spool_root: PathBuf,
}

impl FfmpegFrameExtractor {
    /// Create an extractor that writes temporary frames below `spool_root`.
    pub fn new(ffmpeg_path: PathBuf, spool_root: PathBuf) -> Self {
        Self {
            ffmpeg_path,
            spool_root,
        }
    }
}

#[async_trait]
impl FrameExtractor for FfmpegFrameExtractor {
    async fn extract(
        &self,
        segment: &RecordingSegment,
        segment_bytes: &[u8],
        interval_secs: u32,
        max_frames: u32,
    ) -> Result<Vec<SampledFrame>, AnalyticsError> {
        if segment_bytes.is_empty() {
            return Err(AnalyticsError::FrameExtraction(
                "recording segment content is empty".to_string(),
            ));
        }
        if interval_secs == 0 || max_frames == 0 {
            return Err(AnalyticsError::FrameExtraction(
                "frame interval and max frame count must be positive".to_string(),
            ));
        }
        let work_dir = self.spool_root.join(format!("analysis-{}", Uuid::now_v7()));
        tokio::fs::create_dir_all(&work_dir)
            .await
            .map_err(|error| AnalyticsError::FrameExtraction(error.to_string()))?;
        let result = match tokio::time::timeout(
            FFMPEG_EXTRACTION_TIMEOUT,
            self.extract_inner(&work_dir, segment, segment_bytes, interval_secs, max_frames),
        )
        .await
        {
            Ok(result) => result,
            Err(_) => Err(AnalyticsError::FrameExtraction(
                "ffmpeg frame extraction timed out".to_string(),
            )),
        };
        let _ = tokio::fs::remove_dir_all(&work_dir).await;
        result
    }
}

impl FfmpegFrameExtractor {
    async fn extract_inner(
        &self,
        work_dir: &std::path::Path,
        segment: &RecordingSegment,
        segment_bytes: &[u8],
        interval_secs: u32,
        max_frames: u32,
    ) -> Result<Vec<SampledFrame>, AnalyticsError> {
        let input = work_dir.join("segment.ts");
        tokio::fs::write(&input, segment_bytes)
            .await
            .map_err(|error| AnalyticsError::FrameExtraction(error.to_string()))?;
        let output = work_dir.join("frame_%06d.jpg");
        let filter = format!("fps=1/{interval_secs}");
        let frames_arg = max_frames.to_string();
        let process = Command::new(&self.ffmpeg_path)
            .arg("-hide_banner")
            .arg("-loglevel")
            .arg("error")
            .arg("-y")
            .arg("-i")
            .arg(&input)
            .arg("-vf")
            .arg(&filter)
            .arg("-frames:v")
            .arg(&frames_arg)
            .arg("-q:v")
            .arg("2")
            .arg(&output)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::piped())
            .kill_on_drop(true)
            .output()
            .await
            .map_err(|error| AnalyticsError::FrameExtraction(format!("start ffmpeg: {error}")))?;
        if !process.status.success() {
            let stderr = String::from_utf8_lossy(&process.stderr);
            let stderr = stderr.trim();
            let detail: String = stderr.chars().take(400).collect();
            return Err(AnalyticsError::FrameExtraction(format!(
                "ffmpeg exited with {}{}",
                process.status,
                if detail.is_empty() {
                    String::new()
                } else {
                    format!(": {detail}")
                }
            )));
        }
        let mut paths = Vec::new();
        let mut entries = tokio::fs::read_dir(work_dir)
            .await
            .map_err(|error| AnalyticsError::FrameExtraction(error.to_string()))?;
        while let Some(entry) = entries
            .next_entry()
            .await
            .map_err(|error| AnalyticsError::FrameExtraction(error.to_string()))?
        {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if name.starts_with("frame_") && name.ends_with(".jpg") {
                paths.push(entry.path());
            }
        }
        paths.sort();
        paths.truncate(max_frames as usize);
        if paths.is_empty() {
            return Err(AnalyticsError::FrameExtraction(
                "ffmpeg produced no frames".to_string(),
            ));
        }
        let mut frames = Vec::with_capacity(paths.len());
        for (index, path) in paths.into_iter().enumerate() {
            let bytes = tokio::fs::read(&path)
                .await
                .map_err(|error| AnalyticsError::FrameExtraction(error.to_string()))?;
            let image = tokio::task::spawn_blocking(move || {
                image::load_from_memory(&bytes).map(|image| image.to_rgb8())
            })
            .await
            .map_err(|error| AnalyticsError::FrameExtraction(format!("decode worker: {error}")))?
            .map_err(|error| AnalyticsError::FrameExtraction(format!("decode frame: {error}")))?;
            let index = index as u32;
            let timestamp = segment.started_at
                + chrono::Duration::seconds(i64::from(index.saturating_mul(interval_secs)));
            frames.push(SampledFrame {
                index,
                timestamp,
                width: image.width(),
                height: image.height(),
                rgb: image.into_raw(),
            });
        }
        Ok(frames)
    }
}
