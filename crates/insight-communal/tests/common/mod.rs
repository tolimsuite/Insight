//! Shared media fixture helpers for ffmpeg-next integration tests. No external ffmpeg binary is used.

use std::path::Path;

use ffmpeg_next as ffmpeg;
use ffmpeg_next::codec::{self, Id};
use ffmpeg_next::format::{self, Pixel};
use ffmpeg_next::software::scaling::context::Context as ScalingContext;
use ffmpeg_next::software::scaling::flag::Flags;
use ffmpeg_next::util::frame::video::Video;
use ffmpeg_next::{Packet, Rational, encoder, picture};

fn message(context: &str, error: ffmpeg::Error) -> String {
    format!("{context}: {error}")
}

/// Encode a short MPEG-2 video into an MPEG-TS fixture using only ffmpeg-next.
///
/// When `image` is set, each frame is the image scaled to the requested dimensions;
/// otherwise a simple moving-colour pattern is generated.
pub fn generate_mpegts_fixture(
    path: &Path,
    width: u32,
    height: u32,
    fps: u32,
    duration_secs: u32,
    image: Option<&Path>,
) -> Result<(), String> {
    assert!(fps > 0 && duration_secs > 0 && width > 0 && height > 0);
    ffmpeg::init().map_err(|error| message("initialize ffmpeg", error))?;
    let source = match image {
        Some(path) => Some(
            image::open(path)
                .map_err(|error| format!("open fixture image: {error}"))?
                .resize_exact(width, height, image::imageops::FilterType::Triangle)
                .to_rgb8(),
        ),
        None => None,
    };
    let codec_for_stream = encoder::find(Id::MPEG2VIDEO).ok_or("mpeg2video encoder not found")?;
    let mut output =
        format::output_as(path, "mpegts").map_err(|error| message("open fixture muxer", error))?;
    let codec_for_context = encoder::find(Id::MPEG2VIDEO).ok_or("mpeg2video encoder not found")?;
    let mut context = codec::context::Context::new_with_codec(codec_for_context)
        .encoder()
        .video()
        .map_err(|error| message("create fixture encoder", error))?;
    context.set_width(width);
    context.set_height(height);
    context.set_format(Pixel::YUV420P);
    context.set_frame_rate(Some(Rational(fps as i32, 1)));
    context.set_time_base(Rational(1, fps as i32));
    context.set_gop(fps);
    context.set_max_b_frames(0);
    context.set_bit_rate(600_000);
    let mut video_encoder = context
        .open()
        .map_err(|error| message("open fixture encoder", error))?;
    let stream_index = {
        let mut stream = output
            .add_stream(codec_for_stream)
            .map_err(|error| message("add fixture stream", error))?;
        stream.set_parameters(&video_encoder);
        stream.index()
    };
    output
        .write_header()
        .map_err(|error| message("write fixture header", error))?;
    let output_time_base = output
        .stream(stream_index)
        .ok_or("fixture stream missing after header")?
        .time_base();
    let mut scaler = ScalingContext::get(
        Pixel::RGB24,
        width,
        height,
        Pixel::YUV420P,
        width,
        height,
        Flags::BILINEAR,
    )
    .map_err(|error| message("create fixture scaler", error))?;
    let mut packet = Packet::empty();
    for frame_index in 0..fps.saturating_mul(duration_secs) {
        let mut rgb = Video::new(Pixel::RGB24, width, height);
        {
            let stride = rgb.stride(0);
            let data = rgb.data_mut(0);
            for y in 0..height as usize {
                let row_start = y * stride;
                let row = &mut data[row_start..row_start + width as usize * 3];
                match &source {
                    Some(image) => {
                        let source_start = y * width as usize * 3;
                        row.copy_from_slice(
                            &image.as_raw()[source_start..source_start + row.len()],
                        );
                    }
                    None => {
                        for x in 0..width as usize {
                            let highlight = x >= (frame_index as usize * 5) % (width as usize - 24)
                                && x < (frame_index as usize * 5) % (width as usize - 24) + 24
                                && y >= height as usize / 3
                                && y < height as usize * 2 / 3;
                            let pixel = if highlight {
                                [230, 230, 230]
                            } else {
                                [20, 40, 80]
                            };
                            row[x * 3..x * 3 + 3].copy_from_slice(&pixel);
                        }
                    }
                }
            }
        }
        let mut yuv = Video::new(Pixel::YUV420P, width, height);
        scaler
            .run(&rgb, &mut yuv)
            .map_err(|error| message("convert fixture frame", error))?;
        yuv.set_pts(Some(i64::from(frame_index)));
        yuv.set_kind(picture::Type::None);
        video_encoder
            .send_frame(&yuv)
            .map_err(|error| message("encode fixture frame", error))?;
        drain_encoded_packets(
            &mut video_encoder,
            &mut output,
            &mut packet,
            stream_index,
            fps,
            output_time_base,
        )?;
    }
    video_encoder
        .send_eof()
        .map_err(|error| message("flush fixture encoder", error))?;
    drain_encoded_packets(
        &mut video_encoder,
        &mut output,
        &mut packet,
        stream_index,
        fps,
        output_time_base,
    )?;
    output
        .write_trailer()
        .map_err(|error| message("finish fixture muxer", error))?;
    Ok(())
}

fn drain_encoded_packets(
    video_encoder: &mut encoder::Video,
    output: &mut format::context::Output,
    packet: &mut Packet,
    stream_index: usize,
    fps: u32,
    output_time_base: Rational,
) -> Result<(), String> {
    while video_encoder.receive_packet(packet).is_ok() {
        packet.set_stream(stream_index);
        packet.rescale_ts(Rational(1, fps as i32), output_time_base);
        packet.set_position(-1);
        packet
            .write_interleaved(output)
            .map_err(|error| message("write fixture packet", error))?;
    }
    Ok(())
}
