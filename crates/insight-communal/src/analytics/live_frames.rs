//! FFmpeg-backed frame sampling for live streams.

use std::path::PathBuf;
use std::process::Stdio;

use async_trait::async_trait;
use chrono::Utc;
use insight_application::analytics::{
    AnalyticsError, LiveFrameSource, LiveFrameSourceFactory, SampledFrame,
};
use tokio::io::AsyncReadExt;
use tokio::process::{Child, ChildStdout, Command};

const MAX_JPEG_BUFFER_BYTES: usize = 16 * 1024 * 1024;

/// Starts live FFmpeg processes that emit sampled MJPEG frames over stdout.
#[derive(Debug, Clone)]
pub struct FfmpegLiveFrameSampler {
    ffmpeg_path: PathBuf,
}

impl FfmpegLiveFrameSampler {
    /// Create a sampler using the configured FFmpeg executable.
    pub fn new(ffmpeg_path: PathBuf) -> Self {
        Self { ffmpeg_path }
    }
}

#[async_trait]
impl LiveFrameSourceFactory for FfmpegLiveFrameSampler {
    async fn open(
        &self,
        stream_url: &str,
        interval_secs: u32,
    ) -> Result<Box<dyn LiveFrameSource>, AnalyticsError> {
        if interval_secs == 0 {
            return Err(AnalyticsError::FrameExtraction(
                "live sampling interval must be positive".to_string(),
            ));
        }
        let filter = format!("fps=1/{interval_secs}");
        let mut child = Command::new(&self.ffmpeg_path)
            .args(["-hide_banner", "-loglevel", "error", "-nostdin", "-i"])
            .arg(stream_url)
            .arg("-an")
            .arg("-vf")
            .arg(&filter)
            .args([
                "-f",
                "image2pipe",
                "-vcodec",
                "mjpeg",
                "-q:v",
                "2",
                "pipe:1",
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true)
            .spawn()
            .map_err(|error| {
                AnalyticsError::FrameExtraction(format!("start live FFmpeg sampler: {error}"))
            })?;
        let stdout = child.stdout.take().ok_or_else(|| {
            AnalyticsError::FrameExtraction("live FFmpeg stdout is unavailable".to_string())
        })?;
        Ok(Box::new(FfmpegLiveFrameSource {
            _child: child,
            stdout,
            buffer: Vec::with_capacity(256 * 1024),
            next_index: 0,
        }))
    }
}

struct FfmpegLiveFrameSource {
    _child: Child,
    stdout: ChildStdout,
    buffer: Vec<u8>,
    next_index: u32,
}

#[async_trait]
impl LiveFrameSource for FfmpegLiveFrameSource {
    async fn next_frame(&mut self) -> Result<Option<SampledFrame>, AnalyticsError> {
        loop {
            if let Some(jpeg) = take_jpeg_frame(&mut self.buffer) {
                let index = self.next_index;
                self.next_index = self.next_index.saturating_add(1);
                let timestamp = Utc::now();
                let decoded = tokio::task::spawn_blocking(move || {
                    image::load_from_memory(&jpeg).map(|image| image.to_rgb8())
                })
                .await
                .map_err(|error| {
                    AnalyticsError::FrameExtraction(format!("live decode worker: {error}"))
                })?
                .map_err(|error| {
                    AnalyticsError::FrameExtraction(format!("decode live frame: {error}"))
                })?;
                return Ok(Some(SampledFrame {
                    index,
                    timestamp,
                    width: decoded.width(),
                    height: decoded.height(),
                    rgb: decoded.into_raw(),
                }));
            }
            let mut chunk = [0_u8; 8192];
            let read = self.stdout.read(&mut chunk).await.map_err(|error| {
                AnalyticsError::FrameExtraction(format!("read live FFmpeg output: {error}"))
            })?;
            if read == 0 {
                return Ok(None);
            }
            self.buffer.extend_from_slice(&chunk[..read]);
            if self.buffer.len() > MAX_JPEG_BUFFER_BYTES {
                return Err(AnalyticsError::FrameExtraction(
                    "live frame buffer exceeded its bound".to_string(),
                ));
            }
        }
    }
}

fn take_jpeg_frame(buffer: &mut Vec<u8>) -> Option<Vec<u8>> {
    let start = buffer
        .windows(2)
        .position(|window| window == [0xFF, 0xD8])?;
    if start > 0 {
        buffer.drain(..start);
    }
    let end = buffer[2..]
        .windows(2)
        .position(|window| window == [0xFF, 0xD9])?;
    let frame_end = 2 + end + 2;
    let frame = buffer[..frame_end].to_vec();
    buffer.drain(..frame_end);
    Some(frame)
}

#[cfg(test)]
mod tests {
    use super::take_jpeg_frame;

    #[test]
    fn extracts_concatenated_jpeg_frames_and_discards_garbage() {
        let mut buffer = b"garbage\xFF\xD8one\xFF\xD9\xFF\xD8two\xFF\xD9tail".to_vec();
        assert_eq!(
            take_jpeg_frame(&mut buffer).unwrap(),
            b"\xFF\xD8one\xFF\xD9"
        );
        assert_eq!(
            take_jpeg_frame(&mut buffer).unwrap(),
            b"\xFF\xD8two\xFF\xD9"
        );
        assert_eq!(buffer, b"tail");
        assert!(take_jpeg_frame(&mut buffer).is_none());
    }
}
