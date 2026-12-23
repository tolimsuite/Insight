//! ffmpeg-next based frame sampling for finalized recording segments.

use std::path::{Path, PathBuf};
use std::time::Duration;

use async_trait::async_trait;
use ffmpeg_next as ffmpeg;
use insight_application::analytics::{AnalyticsError, FrameExtractor, SampledFrame};
use insight_domain::recording::RecordingSegment;
use uuid::Uuid;

use crate::media::{RgbVideoDecoder, error_text, init_ffmpeg, timestamp_seconds};

const FFMPEG_EXTRACTION_TIMEOUT: Duration = Duration::from_secs(300);

/// Extract frames from a finalized MPEG-TS segment through the embedded FFmpeg libraries.
#[derive(Debug, Clone)]
pub struct FfmpegFrameExtractor {
    spool_root: PathBuf,
}

impl FfmpegFrameExtractor {
    /// Create an extractor that writes temporary segment files below `spool_root`.
    pub fn new(spool_root: PathBuf) -> Self {
        Self { spool_root }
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
        let input = work_dir.join("segment.ts");
        let result = match tokio::fs::write(&input, segment_bytes).await {
            Ok(()) => {
                let segment = segment.clone();
                match tokio::time::timeout(
                    FFMPEG_EXTRACTION_TIMEOUT,
                    tokio::task::spawn_blocking(move || {
                        decode_sampled_frames(&input, &segment, interval_secs, max_frames)
                    }),
                )
                .await
                {
                    Ok(joined) => match joined {
                        Ok(result) => result.map_err(AnalyticsError::FrameExtraction),
                        Err(error) => Err(AnalyticsError::FrameExtraction(format!(
                            "frame decoding worker failed: {error}"
                        ))),
                    },
                    Err(_) => Err(AnalyticsError::FrameExtraction(
                        "frame extraction timed out".to_string(),
                    )),
                }
            }
            Err(error) => Err(AnalyticsError::FrameExtraction(error.to_string())),
        };
        let _ = tokio::fs::remove_dir_all(&work_dir).await;
        result
    }
}

struct SampleClock {
    interval_secs: f64,
    origin: Option<f64>,
    next_due: f64,
}

impl SampleClock {
    fn new(interval_secs: u32) -> Self {
        Self {
            interval_secs: f64::from(interval_secs),
            origin: None,
            next_due: 0.0,
        }
    }

    fn is_due(&mut self, frame_time: Option<f64>) -> Option<f64> {
        let origin = *self.origin.get_or_insert_with(|| frame_time.unwrap_or(0.0));
        let relative = frame_time.map_or(self.next_due, |time| (time - origin).max(0.0));
        if relative + 1e-6 >= self.next_due {
            self.next_due = relative + self.interval_secs;
            Some(relative)
        } else {
            None
        }
    }
}

fn decode_sampled_frames(
    input_path: &Path,
    segment: &RecordingSegment,
    interval_secs: u32,
    max_frames: u32,
) -> Result<Vec<SampledFrame>, String> {
    init_ffmpeg()?;
    let mut input = ffmpeg::format::input(input_path)
        .map_err(|error| error_text("open recording segment for analysis", error))?;
    let (video_index, time_base, parameters) = {
        let stream = input
            .streams()
            .best(ffmpeg::media::Type::Video)
            .ok_or_else(|| "recording segment has no video stream".to_string())?;
        (stream.index(), stream.time_base(), stream.parameters())
    };
    let mut decoder = RgbVideoDecoder::new(parameters)?;
    let mut clock = SampleClock::new(interval_secs);
    let mut frames = Vec::new();
    let max_frames = max_frames as usize;
    let mut packet = ffmpeg::Packet::empty();
    loop {
        match packet.read(&mut input) {
            Ok(()) => {
                if packet.stream() == video_index {
                    decoder.send_packet(&packet)?;
                    if drain_frames(
                        &mut decoder,
                        time_base,
                        segment,
                        &mut clock,
                        max_frames,
                        &mut frames,
                    )? {
                        break;
                    }
                }
            }
            Err(ffmpeg::Error::Eof) => break,
            Err(error) => return Err(error_text("read recording segment", error)),
        }
    }
    if frames.len() < max_frames {
        decoder.send_eof()?;
        let _ = drain_frames(
            &mut decoder,
            time_base,
            segment,
            &mut clock,
            max_frames,
            &mut frames,
        )?;
    }
    if frames.is_empty() {
        return Err("video decoder produced no frames".to_string());
    }
    Ok(frames)
}

fn drain_frames(
    decoder: &mut RgbVideoDecoder,
    time_base: ffmpeg::Rational,
    segment: &RecordingSegment,
    clock: &mut SampleClock,
    max_frames: usize,
    frames: &mut Vec<SampledFrame>,
) -> Result<bool, String> {
    while let Some(frame) = decoder.receive_frame()? {
        let time = timestamp_seconds(frame.timestamp.or(frame.pts), time_base);
        let Some(relative) = clock.is_due(time) else {
            continue;
        };
        let index = u32::try_from(frames.len()).unwrap_or(u32::MAX);
        let timestamp = segment.started_at
            + chrono::Duration::milliseconds((relative * 1_000.0).round() as i64);
        frames.push(SampledFrame {
            index,
            timestamp,
            width: frame.width,
            height: frame.height,
            rgb: frame.rgb,
        });
        if frames.len() >= max_frames {
            return Ok(true);
        }
    }
    Ok(false)
}
