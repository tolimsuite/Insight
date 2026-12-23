//! ffmpeg-next backed frame sampling for live streams.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use chrono::Utc;
use ffmpeg_next as ffmpeg;
use insight_application::analytics::{
    AnalyticsError, LiveFrameSource, LiveFrameSourceFactory, SampledFrame,
};
use tokio::sync::mpsc;
use tokio::task::JoinHandle;

use crate::media::{RgbVideoDecoder, error_text, init_ffmpeg};

/// Starts embedded FFmpeg decoders that sample live streams on blocking threads.
#[derive(Debug, Clone, Copy, Default)]
pub struct FfmpegLiveFrameSampler;

impl FfmpegLiveFrameSampler {
    /// Create a live frame sampler using the embedded FFmpeg libraries.
    pub fn new() -> Self {
        Self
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
        let (sender, receiver) = mpsc::channel(4);
        let stop = Arc::new(AtomicBool::new(false));
        let worker_stop = Arc::clone(&stop);
        let stream_url = stream_url.to_string();
        let task = tokio::task::spawn_blocking(move || {
            run_live_decoder(&stream_url, interval_secs, worker_stop, sender);
        });
        Ok(Box::new(FfmpegLiveFrameSource {
            receiver,
            stop,
            task,
        }))
    }
}

struct FfmpegLiveFrameSource {
    receiver: mpsc::Receiver<Result<SampledFrame, String>>,
    stop: Arc<AtomicBool>,
    task: JoinHandle<()>,
}

impl Drop for FfmpegLiveFrameSource {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        self.task.abort();
    }
}

#[async_trait]
impl LiveFrameSource for FfmpegLiveFrameSource {
    async fn next_frame(&mut self) -> Result<Option<SampledFrame>, AnalyticsError> {
        match self.receiver.recv().await {
            Some(Ok(frame)) => Ok(Some(frame)),
            Some(Err(message)) => Err(AnalyticsError::FrameExtraction(message)),
            None => Ok(None),
        }
    }
}

fn send_failure(sender: &mpsc::Sender<Result<SampledFrame, String>>, message: String) {
    let _ = sender.blocking_send(Err(message));
}

fn run_live_decoder(
    stream_url: &str,
    interval_secs: u32,
    stop: Arc<AtomicBool>,
    sender: mpsc::Sender<Result<SampledFrame, String>>,
) {
    if let Err(error) = init_ffmpeg() {
        send_failure(&sender, error);
        return;
    }
    let interrupt_flag = Arc::clone(&stop);
    let mut input = match ffmpeg::format::input_with_interrupt(stream_url, move || {
        interrupt_flag.load(Ordering::Relaxed)
    }) {
        Ok(input) => input,
        Err(error) => {
            if !stop.load(Ordering::Relaxed) {
                send_failure(&sender, error_text("open live stream for sampling", error));
            }
            return;
        }
    };
    let (video_index, parameters) = {
        let Some(stream) = input.streams().best(ffmpeg::media::Type::Video) else {
            send_failure(
                &sender,
                "live stream has no video stream for sampling".to_string(),
            );
            return;
        };
        (stream.index(), stream.parameters())
    };
    let mut decoder = match RgbVideoDecoder::new(parameters) {
        Ok(decoder) => decoder,
        Err(error) => {
            send_failure(&sender, error);
            return;
        }
    };
    let interval = Duration::from_secs(u64::from(interval_secs));
    let mut next_index = 0_u32;
    let mut last_emitted: Option<Instant> = None;
    let mut packet = ffmpeg::Packet::empty();
    loop {
        if stop.load(Ordering::Relaxed) {
            break;
        }
        match packet.read(&mut input) {
            Ok(()) => {
                if packet.stream() != video_index {
                    continue;
                }
                if let Err(error) = decoder.send_packet(&packet) {
                    sent_failure_and_return(&sender, &stop, error);
                    return;
                }
            }
            Err(ffmpeg::Error::Eof) => break,
            Err(ffmpeg::Error::Exit) => break,
            Err(error) => {
                if !stop.load(Ordering::Relaxed) {
                    send_failure(&sender, error_text("read live stream for sampling", error));
                }
                return;
            }
        }
        loop {
            match decoder.receive_frame() {
                Ok(Some(frame)) => {
                    let due = last_emitted.is_none_or(|last| last.elapsed() >= interval);
                    if due {
                        let sampled = SampledFrame {
                            index: next_index,
                            timestamp: Utc::now(),
                            width: frame.width,
                            height: frame.height,
                            rgb: frame.rgb,
                        };
                        next_index = next_index.saturating_add(1);
                        if sender.blocking_send(Ok(sampled)).is_err() {
                            stop.store(true, Ordering::Relaxed);
                            return;
                        }
                        last_emitted = Some(Instant::now());
                    }
                }
                Ok(None) => break,
                Err(error) => {
                    sent_failure_and_return(&sender, &stop, error);
                    return;
                }
            }
        }
    }
    if !stop.load(Ordering::Relaxed) && next_index == 0 {
        send_failure(&sender, "live decoder produced no frames".to_string());
    }
}

fn sent_failure_and_return(
    sender: &mpsc::Sender<Result<SampledFrame, String>>,
    stop: &Arc<AtomicBool>,
    message: String,
) {
    if !stop.load(Ordering::Relaxed) {
        send_failure(sender, message);
    }
}
