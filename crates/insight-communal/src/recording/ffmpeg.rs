//! ffmpeg-next based continuous recording into local MPEG-TS segments.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use async_trait::async_trait;
use chrono::Utc;
use ffmpeg_next as ffmpeg;
use ffmpeg_next::codec::Parameters;
use ffmpeg_next::format::context::Output;
use ffmpeg_next::media::Type;
use insight_application::recording::{
    FinalizedSegment, LiveRecorder, RecorderPlan, RecordingError, RecordingExit, SegmentSink,
    spool_run_dir,
};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

use crate::media::{error_text, init_ffmpeg, timestamp_seconds};

/// Recorder that demuxes a live stream and stream-copies it into MPEG-TS files via ffmpeg-next.
#[derive(Clone)]
pub struct FfmpegLiveRecorder {
    spool_root: PathBuf,
}

impl FfmpegLiveRecorder {
    /// Create a recorder that writes segmented MPEG-TS files below `spool_root`.
    pub fn new(spool_root: PathBuf) -> Self {
        Self { spool_root }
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
        let (sender, mut receiver) = mpsc::unbounded_channel::<FinalizedSegment>();
        let stop = Arc::new(AtomicBool::new(false));
        let worker_stop = Arc::clone(&stop);
        let worker_dir = run_dir.clone();
        let worker = tokio::task::spawn_blocking(move || {
            blocking_record(plan, worker_dir, worker_stop, sender)
        });
        let watcher = {
            let stop = Arc::clone(&stop);
            let cancellation = cancellation.clone();
            tokio::spawn(async move {
                cancellation.cancelled().await;
                stop.store(true, Ordering::Relaxed);
            })
        };
        while let Some(segment) = receiver.recv().await {
            if let Err(error) = sink.finalize(segment).await {
                tracing::warn!(%error, "finalized recording segment was not stored");
            }
        }
        watcher.abort();
        let exit = worker.await.map_err(|error| {
            RecordingError::Backend(format!("recording worker failed: {error}"))
        })?;
        let _ = tokio::fs::remove_dir(&run_dir).await;
        Ok(exit)
    }
}

struct StreamSpec {
    input_index: usize,
    time_base: ffmpeg::Rational,
    parameters: Parameters,
}

struct SegmentWriter {
    context: Output,
    output_time_bases: Vec<ffmpeg::Rational>,
    path: PathBuf,
    sequence: u32,
    started_at: chrono::DateTime<Utc>,
    packets_written: u64,
}

impl SegmentWriter {
    fn new(path: PathBuf, sequence: u32, specs: &[StreamSpec]) -> Result<Self, String> {
        let mut context = ffmpeg::format::output_as(&path, "mpegts")
            .map_err(|error| error_text("open MPEG-TS segment muxer", error))?;
        for spec in specs {
            let mut stream = context
                .add_stream(ffmpeg::encoder::find(ffmpeg::codec::Id::None))
                .map_err(|error| error_text("add MPEG-TS output stream", error))?;
            stream.set_parameters(spec.parameters.clone());
        }
        context
            .write_header()
            .map_err(|error| error_text("write MPEG-TS segment header", error))?;
        let output_time_bases = (0..specs.len())
            .map(|index| {
                context
                    .stream(index)
                    .map(|stream| stream.time_base())
                    .unwrap_or(ffmpeg::Rational(0, 1))
            })
            .collect();
        Ok(Self {
            context,
            output_time_bases,
            path,
            sequence,
            started_at: Utc::now(),
            packets_written: 0,
        })
    }

    fn write_packet(
        &mut self,
        packet: &mut ffmpeg::Packet,
        specs: &[StreamSpec],
        stream_map: &[Option<usize>],
        input_index: usize,
    ) -> Result<(), String> {
        let spec_index = stream_map
            .get(input_index)
            .copied()
            .flatten()
            .ok_or_else(|| "packet references an unmapped stream".to_string())?;
        let output_index = spec_index;
        packet.rescale_ts(
            specs[spec_index].time_base,
            self.output_time_bases[spec_index],
        );
        packet.set_position(-1);
        packet.set_stream(output_index);
        packet
            .write_interleaved(&mut self.context)
            .map_err(|error| error_text("write MPEG-TS packet", error))?;
        self.packets_written = self.packets_written.saturating_add(1);
        Ok(())
    }
}

fn finish_segment(
    writer: SegmentWriter,
    plan: &RecorderPlan,
    sender: &mpsc::UnboundedSender<FinalizedSegment>,
) -> Result<(), String> {
    let SegmentWriter {
        mut context,
        path,
        sequence,
        started_at,
        packets_written,
        ..
    } = writer;
    context
        .write_trailer()
        .map_err(|error| error_text("finalize MPEG-TS segment", error))?;
    if packets_written == 0 {
        let _ = std::fs::remove_file(&path);
        return Ok(());
    }
    let now = Utc::now();
    let ended_at = if now > started_at {
        now
    } else {
        started_at + chrono::Duration::milliseconds(1)
    };
    sender
        .send(FinalizedSegment {
            run_id: plan.run_id,
            room_id: plan.room_id,
            live_session_id: plan.live_session_id,
            sequence,
            path,
            started_at,
            ended_at,
        })
        .map_err(|_| "recording segment receiver closed".to_string())?;
    Ok(())
}

fn segment_path(run_dir: &std::path::Path, run_id: uuid::Uuid, sequence: u32) -> PathBuf {
    run_dir.join(format!("{run_id}_{sequence:06}.ts"))
}

fn blocking_record(
    plan: RecorderPlan,
    run_dir: PathBuf,
    stop: Arc<AtomicBool>,
    sender: mpsc::UnboundedSender<FinalizedSegment>,
) -> RecordingExit {
    match blocking_record_inner(&plan, &run_dir, &stop, &sender) {
        Ok(()) => RecordingExit {
            success: true,
            exit_code: None,
            failure: None,
        },
        Err(message) => RecordingExit {
            success: false,
            exit_code: None,
            failure: Some(message),
        },
    }
}

fn blocking_record_inner(
    plan: &RecorderPlan,
    run_dir: &std::path::Path,
    stop: &Arc<AtomicBool>,
    sender: &mpsc::UnboundedSender<FinalizedSegment>,
) -> Result<(), String> {
    init_ffmpeg()?;
    let interrupt_flag = Arc::clone(stop);
    let mut input = match ffmpeg::format::input_with_interrupt(&plan.stream_url, move || {
        interrupt_flag.load(Ordering::Relaxed)
    }) {
        Ok(input) => input,
        Err(_) if stop.load(Ordering::Relaxed) => return Ok(()),
        Err(error) => return Err(error_text("open live stream for recording", error)),
    };
    let mut stream_map: Vec<Option<usize>> = vec![None; input.nb_streams() as usize];
    let mut specs = Vec::<StreamSpec>::new();
    for (index, stream) in input.streams().enumerate() {
        let medium = stream.parameters().medium();
        if medium != Type::Audio && medium != Type::Video {
            continue;
        }
        let output_index = specs.len();
        stream_map[index] = Some(output_index);
        specs.push(StreamSpec {
            input_index: index,
            time_base: stream.time_base(),
            parameters: stream.parameters(),
        });
    }
    if specs.is_empty() {
        return Err("live stream has no audio or video streams".to_string());
    }
    let video_input_index = specs
        .iter()
        .find(|spec| spec.parameters.medium() == Type::Video)
        .map(|spec| spec.input_index);
    let segment_seconds = f64::from(plan.segment_seconds.max(1));
    let mut writer: Option<SegmentWriter> = None;
    let mut sequence: u32 = 0;
    let mut origin: Option<f64> = None;
    let mut terminal_error: Option<String> = None;
    let mut packet = ffmpeg::Packet::empty();
    loop {
        if stop.load(Ordering::Relaxed) {
            break;
        }
        match packet.read(&mut input) {
            Ok(()) => {}
            Err(ffmpeg::Error::Eof) => break,
            Err(ffmpeg::Error::Exit) => {
                if !stop.load(Ordering::Relaxed) {
                    terminal_error = Some("FFmpeg input was interrupted".to_string());
                }
                break;
            }
            Err(error) => {
                if !stop.load(Ordering::Relaxed) {
                    terminal_error = Some(error_text("read live stream for recording", error));
                }
                break;
            }
        }
        let input_index = packet.stream();
        let Some(spec_index) = stream_map.get(input_index).copied().flatten() else {
            continue;
        };
        let packet_time = timestamp_seconds(
            packet.pts().or_else(|| packet.dts()),
            specs[spec_index].time_base,
        );
        if writer.is_none() {
            match SegmentWriter::new(
                segment_path(run_dir, plan.run_id, sequence),
                sequence,
                &specs,
            ) {
                Ok(new_writer) => {
                    writer = Some(new_writer);
                    origin = packet_time;
                }
                Err(error) => {
                    terminal_error = Some(error);
                    break;
                }
            }
        }
        let rotate = {
            let current = writer.as_ref().expect("writer exists");
            let duration_reached = current.packets_written > 0
                && packet_time
                    .zip(origin)
                    .is_some_and(|(time, origin)| time - origin >= segment_seconds);
            if video_input_index.is_some() {
                duration_reached && video_input_index == Some(input_index) && packet.is_key()
            } else {
                duration_reached
            }
        };
        if rotate {
            let previous = writer.take().expect("writer exists");
            if let Err(error) = finish_segment(previous, plan, sender) {
                terminal_error = Some(error);
                break;
            }
            sequence = sequence.saturating_add(1);
            match SegmentWriter::new(
                segment_path(run_dir, plan.run_id, sequence),
                sequence,
                &specs,
            ) {
                Ok(new_writer) => {
                    writer = Some(new_writer);
                    origin = packet_time;
                }
                Err(error) => {
                    terminal_error = Some(error);
                    break;
                }
            }
        }
        let current = writer.as_mut().expect("writer exists");
        if let Err(error) = current.write_packet(&mut packet, &specs, &stream_map, input_index) {
            terminal_error = Some(error);
            break;
        }
        if origin.is_none() {
            origin = packet_time;
        }
    }
    if let Some(writer) = writer.take()
        && let Err(error) = finish_segment(writer, plan, sender)
        && terminal_error.is_none()
    {
        terminal_error = Some(error);
    }
    match terminal_error {
        Some(error) => Err(error),
        None => Ok(()),
    }
}
