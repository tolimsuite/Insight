//! Shared ffmpeg-next initialization and RGB video decoding helpers.

use std::sync::OnceLock;

use ffmpeg_next as ffmpeg;
use ffmpeg_next::format::Pixel;
use ffmpeg_next::software::scaling::context::Context as ScalingContext;
use ffmpeg_next::software::scaling::flag::Flags as ScalingFlags;
use ffmpeg_next::util::frame::video::Video;

/// Initialize FFmpeg once, suppress library logs (they can include stream URLs), enable network I/O.
pub(crate) fn init_ffmpeg() -> Result<(), String> {
    static INITIALIZED: OnceLock<Result<(), String>> = OnceLock::new();
    INITIALIZED
        .get_or_init(|| {
            ffmpeg::log::set_level(ffmpeg::log::Level::Fatal);
            ffmpeg::init().map_err(|error| format!("initialize ffmpeg: {error}"))?;
            ffmpeg::format::network::init();
            Ok(())
        })
        .clone()
}

pub(crate) fn error_text(context: &str, error: ffmpeg::Error) -> String {
    format!("{context}: {error}")
}

pub(crate) fn is_again(error: &ffmpeg::Error) -> bool {
    matches!(
        error,
        ffmpeg::Error::Other { errno }
            if std::io::Error::from_raw_os_error(*errno).kind() == std::io::ErrorKind::WouldBlock
    )
}

pub(crate) fn timestamp_seconds(value: Option<i64>, time_base: ffmpeg::Rational) -> Option<f64> {
    let value = value?;
    let denominator = f64::from(time_base.denominator());
    if denominator == 0.0 {
        return None;
    }
    Some(value as f64 * f64::from(time_base.numerator()) / denominator)
}

/// One decoded video frame converted to packed RGB8 bytes.
pub(crate) struct RgbFrame {
    /// Best-effort presentation timestamp in stream time base units.
    pub timestamp: Option<i64>,
    /// Presentation timestamp in stream time base units.
    pub pts: Option<i64>,
    /// Frame width in pixels.
    pub width: u32,
    /// Frame height in pixels.
    pub height: u32,
    /// Packed RGB8 pixels, `width * height * 3` bytes.
    pub rgb: Vec<u8>,
}

/// Decode a video stream and convert each frame to RGB24 using libswscale.
pub(crate) struct RgbVideoDecoder {
    decoder: ffmpeg::decoder::Video,
    scaler: ScalingContext,
    width: u32,
    height: u32,
    output: Video,
}

impl RgbVideoDecoder {
    pub(crate) fn new(parameters: ffmpeg::codec::Parameters) -> Result<Self, String> {
        let decoder = ffmpeg::codec::context::Context::from_parameters(parameters)
            .map_err(|error| error_text("create video decoder context", error))?
            .decoder()
            .video()
            .map_err(|error| error_text("open video decoder", error))?;
        let width = decoder.width();
        let height = decoder.height();
        if width == 0 || height == 0 {
            return Err("video decoder reported empty dimensions".to_string());
        }
        let scaler = ScalingContext::get(
            decoder.format(),
            width,
            height,
            Pixel::RGB24,
            width,
            height,
            ScalingFlags::BILINEAR,
        )
        .map_err(|error| error_text("create RGB scaler", error))?;
        Ok(Self {
            decoder,
            scaler,
            width,
            height,
            output: Video::empty(),
        })
    }

    pub(crate) fn send_packet(&mut self, packet: &ffmpeg::Packet) -> Result<(), String> {
        self.decoder
            .send_packet(packet)
            .map_err(|error| error_text("submit video packet", error))
    }

    pub(crate) fn send_eof(&mut self) -> Result<(), String> {
        self.decoder
            .send_eof()
            .map_err(|error| error_text("flush video decoder", error))
    }

    /// Receive one decoded frame, or `None` when more input is needed or the decoder ended.
    pub(crate) fn receive_frame(&mut self) -> Result<Option<RgbFrame>, String> {
        let mut decoded = Video::empty();
        match self.decoder.receive_frame(&mut decoded) {
            Ok(()) => {
                self.scaler
                    .run(&decoded, &mut self.output)
                    .map_err(|error| error_text("convert video frame to RGB", error))?;
                let width = self.width;
                let height = self.height;
                let stride = self.output.stride(0);
                let line_bytes = usize::try_from(width)
                    .ok()
                    .and_then(|width| width.checked_mul(3))
                    .ok_or_else(|| "decoded frame width is out of range".to_string())?;
                let data = self.output.data(0);
                let mut rgb = Vec::with_capacity(line_bytes.saturating_mul(height as usize));
                for row in 0..height as usize {
                    let start = row.saturating_mul(stride);
                    let end = start
                        .checked_add(line_bytes)
                        .ok_or_else(|| "decoded frame stride overflow".to_string())?;
                    let line = data
                        .get(start..end)
                        .ok_or_else(|| "decoded RGB frame is shorter than expected".to_string())?;
                    rgb.extend_from_slice(line);
                }
                Ok(Some(RgbFrame {
                    timestamp: decoded.timestamp(),
                    pts: decoded.pts(),
                    width,
                    height,
                    rgb,
                }))
            }
            Err(ffmpeg::Error::Eof) => Ok(None),
            Err(error) if is_again(&error) => Ok(None),
            Err(error) => Err(error_text("receive decoded video frame", error)),
        }
    }
}
