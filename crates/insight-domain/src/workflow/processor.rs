//! Processor kinds and typed configuration for post-processing steps.

use std::collections::BTreeMap;

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::Value;

use super::routing::{FileKind, FileRouting, OutputMode};

/// Post-processing operation executed by one workflow step.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProcessorKind {
    #[default]
    Remux,
    #[serde(alias = "concat", alias = "join")]
    Merge,
    Thumbnail,
    AudioExtract,
    #[serde(alias = "compression", alias = "compress")]
    Archive,
    Metadata,
    #[serde(alias = "danmaku_factory", alias = "danmu_to_ass")]
    DanmakuToAss,
    #[serde(alias = "burn_ass", alias = "burn_subtitles")]
    AssBurnin,
    CopyMove,
    Strm,
    Delete,
    #[serde(alias = "command")]
    Execute,
}

impl ProcessorKind {
    /// Stable value stored in PostgreSQL and the API.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Remux => "remux",
            Self::Merge => "merge",
            Self::Thumbnail => "thumbnail",
            Self::AudioExtract => "audio_extract",
            Self::Archive => "archive",
            Self::Metadata => "metadata",
            Self::DanmakuToAss => "danmaku_to_ass",
            Self::AssBurnin => "ass_burnin",
            Self::CopyMove => "copy_move",
            Self::Strm => "strm",
            Self::Delete => "delete",
            Self::Execute => "execute",
        }
    }

    /// Parse a wire name, including compatibility aliases.
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "remux" | "transcode" => Some(Self::Remux),
            "merge" | "concat" | "join" => Some(Self::Merge),
            "thumbnail" => Some(Self::Thumbnail),
            "audio_extract" | "extract_audio" => Some(Self::AudioExtract),
            "archive" | "compression" | "compress" => Some(Self::Archive),
            "metadata" => Some(Self::Metadata),
            "danmaku_to_ass" | "danmaku_factory" | "danmu_to_ass" | "danmu" => {
                Some(Self::DanmakuToAss)
            }
            "ass_burnin" | "burn_ass" | "burn_subtitles" => Some(Self::AssBurnin),
            "copy_move" | "copymove" => Some(Self::CopyMove),
            "strm" => Some(Self::Strm),
            "delete" | "cleanup" => Some(Self::Delete),
            "execute" | "command" => Some(Self::Execute),
            _ => None,
        }
    }

    /// File routing contract for a step with `config`.
    pub fn routing(self, config: &Value) -> FileRouting {
        match self {
            Self::Remux => FileRouting {
                accepted_kinds: vec![FileKind::Video, FileKind::Audio],
                passthrough_unsupported: true,
                output_mode: OutputMode::ProducedOnly,
                consumes_inputs: false,
                runs_without_inputs: false,
            },
            Self::Merge => {
                let parsed: MergeConfig = decode_step_config(config).unwrap_or_default();
                FileRouting {
                    accepted_kinds: vec![FileKind::Video],
                    passthrough_unsupported: true,
                    output_mode: if parsed.passthrough_non_video {
                        OutputMode::ProducedAndInputs
                    } else {
                        OutputMode::ProducedOnly
                    },
                    consumes_inputs: false,
                    runs_without_inputs: false,
                }
            }
            Self::Thumbnail => FileRouting {
                accepted_kinds: vec![FileKind::Video],
                passthrough_unsupported: true,
                output_mode: OutputMode::ProducedOnly,
                consumes_inputs: false,
                runs_without_inputs: false,
            },
            Self::AudioExtract => FileRouting {
                accepted_kinds: vec![FileKind::Video, FileKind::Audio],
                passthrough_unsupported: true,
                output_mode: OutputMode::ProducedOnly,
                consumes_inputs: false,
                runs_without_inputs: false,
            },
            Self::Archive => FileRouting {
                accepted_kinds: Vec::new(),
                passthrough_unsupported: false,
                output_mode: OutputMode::ProducedOnly,
                consumes_inputs: false,
                runs_without_inputs: false,
            },
            Self::Metadata => FileRouting {
                accepted_kinds: vec![FileKind::Video, FileKind::Audio],
                passthrough_unsupported: true,
                output_mode: OutputMode::ProducedOnly,
                consumes_inputs: false,
                runs_without_inputs: false,
            },
            Self::DanmakuToAss => {
                let parsed: DanmakuToAssConfig = decode_step_config(config).unwrap_or_default();
                FileRouting {
                    accepted_kinds: vec![FileKind::Chat],
                    passthrough_unsupported: true,
                    output_mode: if parsed.passthrough_inputs {
                        OutputMode::ProducedAndInputs
                    } else {
                        OutputMode::ProducedOnly
                    },
                    consumes_inputs: false,
                    runs_without_inputs: false,
                }
            }
            Self::AssBurnin => {
                let parsed: AssBurninConfig = decode_step_config(config).unwrap_or_default();
                FileRouting {
                    accepted_kinds: vec![FileKind::Video],
                    passthrough_unsupported: true,
                    output_mode: if parsed.passthrough_inputs {
                        OutputMode::ProducedAndInputs
                    } else {
                        OutputMode::ProducedOnly
                    },
                    consumes_inputs: false,
                    runs_without_inputs: false,
                }
            }
            Self::CopyMove => {
                let parsed: CopyMoveConfig = decode_step_config(config).unwrap_or_default();
                FileRouting {
                    accepted_kinds: Vec::new(),
                    passthrough_unsupported: false,
                    output_mode: OutputMode::Relocated,
                    consumes_inputs: parsed.operation == CopyMoveOperation::Move,
                    runs_without_inputs: false,
                }
            }
            Self::Strm => FileRouting {
                accepted_kinds: vec![FileKind::Video, FileKind::Audio],
                passthrough_unsupported: true,
                output_mode: OutputMode::Passthrough,
                consumes_inputs: false,
                runs_without_inputs: false,
            },
            Self::Delete => FileRouting {
                accepted_kinds: Vec::new(),
                passthrough_unsupported: false,
                output_mode: OutputMode::None,
                consumes_inputs: true,
                runs_without_inputs: false,
            },
            Self::Execute => {
                let config = decode_execute_config(config).unwrap_or_default();
                FileRouting {
                    accepted_kinds: config.input_kinds.clone().unwrap_or_default(),
                    passthrough_unsupported: true,
                    output_mode: if config
                        .scan_output_dir
                        .as_deref()
                        .is_some_and(|dir| !dir.trim().is_empty())
                    {
                        OutputMode::ProducedOnly
                    } else {
                        OutputMode::Passthrough
                    },
                    consumes_inputs: false,
                    runs_without_inputs: config.input_kinds.as_ref().is_none_or(Vec::is_empty),
                }
            }
        }
    }

    /// Validate that `config` decodes into the processor's configuration type.
    pub fn validate_config(self, config: &Value) -> Result<(), String> {
        match self {
            Self::Remux => decode_and_validate::<RemuxConfig>(config, RemuxConfig::validate),
            Self::Merge => decode_and_validate::<MergeConfig>(config, |_| Ok(())),
            Self::Thumbnail => {
                decode_and_validate::<ThumbnailConfig>(config, ThumbnailConfig::validate)
            }
            Self::AudioExtract => {
                decode_and_validate::<AudioExtractConfig>(config, AudioExtractConfig::validate)
            }
            Self::Archive => decode_and_validate::<ArchiveConfig>(config, ArchiveConfig::validate),
            Self::Metadata => decode_and_validate::<MetadataConfig>(config, |_| Ok(())),
            Self::DanmakuToAss => {
                decode_and_validate::<DanmakuToAssConfig>(config, DanmakuToAssConfig::validate)
            }
            Self::AssBurnin => {
                decode_and_validate::<AssBurninConfig>(config, AssBurninConfig::validate)
            }
            Self::CopyMove => decode_and_validate::<CopyMoveConfig>(config, |_| Ok(())),
            Self::Strm => decode_and_validate::<StrmConfig>(config, |_| Ok(())),
            Self::Delete => decode_and_validate::<DeleteConfig>(config, |_| Ok(())),
            Self::Execute => {
                let parsed = decode_execute_config(config).map_err(|error| error.to_string())?;
                parsed.validate()
            }
        }
    }
}

fn decode_and_validate<T>(
    config: &Value,
    validate: impl FnOnce(&T) -> Result<(), String>,
) -> Result<(), String>
where
    T: serde::de::DeserializeOwned + Default,
{
    let parsed: T = decode_step_config(config).map_err(|error| error.to_string())?;
    validate(&parsed)
}

/// Decode a step configuration value; a null value uses the type default.
pub fn decode_step_config<T>(value: &Value) -> Result<T, serde_json::Error>
where
    T: serde::de::DeserializeOwned + Default,
{
    match value {
        Value::Null => Ok(T::default()),
        other => serde_json::from_value(other.clone()),
    }
}

/// Decode an execute configuration from an object or a raw shell command string.
pub fn decode_execute_config(value: &Value) -> Result<ExecuteConfig, serde_json::Error> {
    match value {
        Value::Null => Ok(ExecuteConfig::default()),
        Value::String(command) => Ok(ExecuteConfig::shell(command.clone())),
        other => serde_json::from_value(other.clone()),
    }
}

/// Hardware acceleration family used for encoding and decoding.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HardwareAcceleration {
    #[default]
    Cpu,
    #[serde(alias = "cuda")]
    Nvenc,
    Qsv,
    Vaapi,
    VideoToolbox,
    Amf,
    Vulkan,
}

impl HardwareAcceleration {
    /// Canonical wire name.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Cpu => "cpu",
            Self::Nvenc => "nvenc",
            Self::Qsv => "qsv",
            Self::Vaapi => "vaapi",
            Self::VideoToolbox => "videotoolbox",
            Self::Amf => "amf",
            Self::Vulkan => "vulkan",
        }
    }

    /// Parse a hardware acceleration name.
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "" | "cpu" | "none" | "software" => Some(Self::Cpu),
            "nvenc" | "cuda" | "nvidia" => Some(Self::Nvenc),
            "qsv" => Some(Self::Qsv),
            "vaapi" => Some(Self::Vaapi),
            "videotoolbox" | "videotool_box" | "vt" => Some(Self::VideoToolbox),
            "amf" | "d3d11va" => Some(Self::Amf),
            "vulkan" => Some(Self::Vulkan),
            _ => None,
        }
    }

    /// FFmpeg decode acceleration name, or `None` for software encoding.
    pub const fn ffmpeg_hwaccel(self) -> Option<&'static str> {
        match self {
            Self::Cpu => None,
            Self::Nvenc => Some("cuda"),
            Self::Qsv => Some("qsv"),
            Self::Vaapi => Some("vaapi"),
            Self::VideoToolbox => Some("videotoolbox"),
            Self::Amf => Some("amf"),
            Self::Vulkan => Some("vulkan"),
        }
    }
}

/// Encoder family inferred from an FFmpeg video encoder name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EncoderFamily {
    Copy,
    SoftwareCrf,
    SvtAv1,
    Nvenc,
    Qsv,
    Vaapi,
    VideoToolbox,
    Amf,
    Vulkan,
    Other,
}

impl EncoderFamily {
    /// Classify an FFmpeg encoder name.
    pub fn from_ffmpeg_name(codec: &str) -> Self {
        let lower = codec.trim().to_ascii_lowercase();
        match lower.as_str() {
            "copy" => Self::Copy,
            "libsvtav1" => Self::SvtAv1,
            "libx264" | "libx264rgb" | "libx265" | "libvpx-vp9" | "libaom-av1" => Self::SoftwareCrf,
            name if name.ends_with("_nvenc") => Self::Nvenc,
            name if name.ends_with("_qsv") => Self::Qsv,
            name if name.ends_with("_vaapi") => Self::Vaapi,
            name if name.ends_with("_videotoolbox") => Self::VideoToolbox,
            name if name.ends_with("_amf") => Self::Amf,
            name if name.ends_with("_vulkan") => Self::Vulkan,
            _ => Self::Other,
        }
    }
}

/// Video encoder selection.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum VideoCodec {
    #[default]
    Copy,
    H264,
    H265,
    Vp9,
    Av1,
    SvtAv1,
    H264Nvenc,
    HevcNvenc,
    Av1Nvenc,
    H264Qsv,
    HevcQsv,
    Av1Qsv,
    Vp9Qsv,
    H264Vaapi,
    HevcVaapi,
    Av1Vaapi,
    Vp9Vaapi,
    H264Videotoolbox,
    HevcVideotoolbox,
    H264Amf,
    HevcAmf,
    Av1Amf,
    H264Vulkan,
    HevcVulkan,
    Av1Vulkan,
    Custom(String),
}

impl VideoCodec {
    /// Parse a wire name or custom FFmpeg encoder.
    pub fn from_wire_str(raw: &str) -> Self {
        let trimmed = raw.trim();
        match trimmed.to_ascii_lowercase().as_str() {
            "copy" => Self::Copy,
            "h264" | "libx264" => Self::H264,
            "h265" | "hevc" | "libx265" => Self::H265,
            "vp9" | "libvpx-vp9" => Self::Vp9,
            "av1" | "libaom-av1" => Self::Av1,
            "libsvtav1" | "svtav1" | "svt_av1" | "svt-av1" => Self::SvtAv1,
            "h264nvenc" | "h264_nvenc" => Self::H264Nvenc,
            "hevcnvenc" | "hevc_nvenc" | "h265nvenc" | "h265_nvenc" => Self::HevcNvenc,
            "av1nvenc" | "av1_nvenc" => Self::Av1Nvenc,
            "h264_qsv" | "h264qsv" => Self::H264Qsv,
            "hevc_qsv" | "hevcqsv" | "h265_qsv" | "h265qsv" => Self::HevcQsv,
            "av1_qsv" | "av1qsv" => Self::Av1Qsv,
            "vp9_qsv" | "vp9qsv" => Self::Vp9Qsv,
            "h264_vaapi" | "h264vaapi" => Self::H264Vaapi,
            "hevc_vaapi" | "hevcvaapi" | "h265_vaapi" | "h265vaapi" => Self::HevcVaapi,
            "av1_vaapi" | "av1vaapi" => Self::Av1Vaapi,
            "vp9_vaapi" | "vp9vaapi" => Self::Vp9Vaapi,
            "h264_videotoolbox" | "h264videotoolbox" => Self::H264Videotoolbox,
            "hevc_videotoolbox" | "hevcvideotoolbox" | "h265_videotoolbox" | "h265videotoolbox" => {
                Self::HevcVideotoolbox
            }
            "h264_amf" | "h264amf" => Self::H264Amf,
            "hevc_amf" | "hevcamf" | "h265_amf" | "h265amf" => Self::HevcAmf,
            "av1_amf" | "av1amf" => Self::Av1Amf,
            "h264_vulkan" | "h264vulkan" => Self::H264Vulkan,
            "hevc_vulkan" | "hevcvulkan" | "h265_vulkan" | "h265vulkan" => Self::HevcVulkan,
            "av1_vulkan" | "av1vulkan" => Self::Av1Vulkan,
            _ => Self::Custom(trimmed.to_owned()),
        }
    }

    /// Stable wire name.
    pub fn wire_name(&self) -> &str {
        match self {
            Self::Copy => "copy",
            Self::H264 => "h264",
            Self::H265 => "h265",
            Self::Vp9 => "vp9",
            Self::Av1 => "av1",
            Self::SvtAv1 => "libsvtav1",
            Self::H264Nvenc => "h264nvenc",
            Self::HevcNvenc => "hevcnvenc",
            Self::Av1Nvenc => "av1nvenc",
            Self::H264Qsv => "h264_qsv",
            Self::HevcQsv => "hevc_qsv",
            Self::Av1Qsv => "av1_qsv",
            Self::Vp9Qsv => "vp9_qsv",
            Self::H264Vaapi => "h264_vaapi",
            Self::HevcVaapi => "hevc_vaapi",
            Self::Av1Vaapi => "av1_vaapi",
            Self::Vp9Vaapi => "vp9_vaapi",
            Self::H264Videotoolbox => "h264_videotoolbox",
            Self::HevcVideotoolbox => "hevc_videotoolbox",
            Self::H264Amf => "h264_amf",
            Self::HevcAmf => "hevc_amf",
            Self::Av1Amf => "av1_amf",
            Self::H264Vulkan => "h264_vulkan",
            Self::HevcVulkan => "hevc_vulkan",
            Self::Av1Vulkan => "av1_vulkan",
            Self::Custom(codec) => codec,
        }
    }

    /// FFmpeg encoder name.
    pub fn ffmpeg_name(&self) -> &str {
        match self {
            Self::H264 => "libx264",
            Self::H265 => "libx265",
            Self::Vp9 => "libvpx-vp9",
            Self::Av1 => "libaom-av1",
            Self::H264Nvenc => "h264_nvenc",
            Self::HevcNvenc => "hevc_nvenc",
            Self::Av1Nvenc => "av1_nvenc",
            other => other.wire_name(),
        }
    }

    /// Whether video is stream-copied without re-encoding.
    pub fn is_copy(&self) -> bool {
        matches!(self, Self::Copy)
    }

    /// Encoder family for hardware pipeline planning.
    pub fn encoder_family(&self) -> EncoderFamily {
        EncoderFamily::from_ffmpeg_name(self.ffmpeg_name())
    }
}

impl Serialize for VideoCodec {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        serializer.serialize_str(self.wire_name())
    }
}

impl<'de> Deserialize<'de> for VideoCodec {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let raw = String::deserialize(deserializer)?;
        Ok(Self::from_wire_str(&raw))
    }
}

/// Audio encoder selection.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AudioCodec {
    #[default]
    Copy,
    Aac,
    Mp3,
    Opus,
    Flac,
    None,
    Custom(String),
}

impl AudioCodec {
    /// FFmpeg encoder name; `None` disables audio.
    pub fn ffmpeg_name(&self) -> Option<&str> {
        match self {
            Self::Copy => Some("copy"),
            Self::Aac => Some("aac"),
            Self::Mp3 => Some("libmp3lame"),
            Self::Opus => Some("libopus"),
            Self::Flac => Some("flac"),
            Self::None => None,
            Self::Custom(codec) if codec.trim().eq_ignore_ascii_case("copy") => Some("copy"),
            Self::Custom(codec) => Some(codec),
        }
    }

    /// Whether audio is re-encoded so filters can apply.
    pub fn encodes(&self) -> bool {
        !matches!(self.ffmpeg_name(), None | Some("copy"))
    }
}

/// Video encoder speed/quality preset.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum EncoderPreset {
    Ultrafast,
    Superfast,
    Veryfast,
    Faster,
    Fast,
    #[default]
    Medium,
    Slow,
    Slower,
    Veryslow,
    P1,
    P2,
    P3,
    P4,
    P5,
    P6,
    P7,
    Ll,
    Hq,
    Hp,
    Bd,
    Llhq,
    Llhp,
    Lossless,
    Losslesshp,
    Speed,
    Balanced,
    Quality,
    HighQuality,
    Custom(String),
}

impl EncoderPreset {
    /// Parse a presets wire name.
    pub fn from_wire_str(raw: &str) -> Self {
        let trimmed = raw.trim();
        match trimmed.to_ascii_lowercase().as_str() {
            "ultrafast" => Self::Ultrafast,
            "superfast" => Self::Superfast,
            "veryfast" => Self::Veryfast,
            "faster" => Self::Faster,
            "fast" => Self::Fast,
            "medium" => Self::Medium,
            "slow" => Self::Slow,
            "slower" => Self::Slower,
            "veryslow" => Self::Veryslow,
            "p1" => Self::P1,
            "p2" => Self::P2,
            "p3" => Self::P3,
            "p4" => Self::P4,
            "p5" => Self::P5,
            "p6" => Self::P6,
            "p7" => Self::P7,
            "ll" => Self::Ll,
            "hq" => Self::Hq,
            "hp" => Self::Hp,
            "bd" => Self::Bd,
            "llhq" => Self::Llhq,
            "llhp" => Self::Llhp,
            "lossless" => Self::Lossless,
            "losslesshp" => Self::Losslesshp,
            "speed" => Self::Speed,
            "balanced" => Self::Balanced,
            "quality" => Self::Quality,
            "high_quality" | "highquality" => Self::HighQuality,
            _ => Self::Custom(trimmed.to_owned()),
        }
    }

    /// Stable wire string.
    pub fn as_str(&self) -> &str {
        match self {
            Self::Ultrafast => "ultrafast",
            Self::Superfast => "superfast",
            Self::Veryfast => "veryfast",
            Self::Faster => "faster",
            Self::Fast => "fast",
            Self::Medium => "medium",
            Self::Slow => "slow",
            Self::Slower => "slower",
            Self::Veryslow => "veryslow",
            Self::P1 => "p1",
            Self::P2 => "p2",
            Self::P3 => "p3",
            Self::P4 => "p4",
            Self::P5 => "p5",
            Self::P6 => "p6",
            Self::P7 => "p7",
            Self::Ll => "ll",
            Self::Hq => "hq",
            Self::Hp => "hp",
            Self::Bd => "bd",
            Self::Llhq => "llhq",
            Self::Llhp => "llhp",
            Self::Lossless => "lossless",
            Self::Losslesshp => "losslesshp",
            Self::Speed => "speed",
            Self::Balanced => "balanced",
            Self::Quality => "quality",
            Self::HighQuality => "high_quality",
            Self::Custom(value) => value,
        }
    }
}

impl Serialize for EncoderPreset {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        serializer.serialize_str(self.as_str())
    }
}

impl<'de> Deserialize<'de> for EncoderPreset {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let raw = String::deserialize(deserializer)?;
        Ok(Self::from_wire_str(&raw))
    }
}

/// Timestamp source for time placeholders in destination templates.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TimeAnchor {
    #[default]
    JobCreated,
    SessionStart,
}

/// Audio output format for audio extraction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AudioFormat {
    Mp3,
    Aac,
    Flac,
    Opus,
}

impl AudioFormat {
    /// FFmpeg audio encoder.
    pub const fn codec_arg(self) -> &'static str {
        match self {
            Self::Mp3 => "libmp3lame",
            Self::Aac => "aac",
            Self::Flac => "flac",
            Self::Opus => "libopus",
        }
    }

    /// Default output extension.
    pub const fn extension(self) -> &'static str {
        match self {
            Self::Mp3 => "mp3",
            Self::Aac => "m4a",
            Self::Flac => "flac",
            Self::Opus => "opus",
        }
    }
}

/// Archive container format.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ArchiveFormat {
    #[default]
    Zip,
    #[serde(alias = "tar.gz", alias = "targz")]
    TarGz,
}

impl ArchiveFormat {
    /// Default output extension.
    pub const fn extension(self) -> &'static str {
        match self {
            Self::Zip => "zip",
            Self::TarGz => "tar.gz",
        }
    }
}

/// Copy or move operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CopyMoveOperation {
    #[default]
    Copy,
    Move,
}

/// How a video is matched with an ASS subtitle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AssMatchStrategy {
    #[default]
    Manifest,
    Stem,
}

/// Canvas resolution selection for danmaku to ASS conversion.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DanmakuResolutionMode {
    MatchAspect,
    MatchVideo,
    Fixed,
}

/// Configuration for remux/transcode.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RemuxConfig {
    pub video_codec: VideoCodec,
    pub audio_codec: AudioCodec,
    pub format: Option<String>,
    pub output_path: Option<String>,
    pub video_bitrate: Option<String>,
    pub audio_bitrate: Option<String>,
    pub crf: Option<u8>,
    pub preset: Option<EncoderPreset>,
    pub resolution: Option<String>,
    pub fps: Option<f32>,
    pub start_time: Option<f64>,
    pub duration: Option<f64>,
    pub end_time: Option<f64>,
    pub video_filter: Option<String>,
    pub audio_filter: Option<String>,
    pub hwaccel: HardwareAcceleration,
    pub hwaccel_device: Option<String>,
    pub input_options: Vec<String>,
    pub output_options: Vec<String>,
    pub faststart: bool,
    pub overwrite: bool,
    pub map_streams: Vec<String>,
    pub metadata: BTreeMap<String, String>,
    pub include_recording_metadata: bool,
    pub remove_input_on_success: bool,
}

impl Default for RemuxConfig {
    fn default() -> Self {
        Self {
            video_codec: VideoCodec::Copy,
            audio_codec: AudioCodec::Copy,
            format: None,
            output_path: None,
            video_bitrate: None,
            audio_bitrate: None,
            crf: None,
            preset: None,
            resolution: None,
            fps: None,
            start_time: None,
            duration: None,
            end_time: None,
            video_filter: None,
            audio_filter: None,
            hwaccel: HardwareAcceleration::Cpu,
            hwaccel_device: None,
            input_options: Vec::new(),
            output_options: Vec::new(),
            faststart: true,
            overwrite: true,
            map_streams: Vec::new(),
            metadata: BTreeMap::new(),
            include_recording_metadata: false,
            remove_input_on_success: false,
        }
    }
}

impl RemuxConfig {
    /// Validate value ranges.
    pub fn validate(&self) -> Result<(), String> {
        if let Some(fps) = self.fps
            && (!fps.is_finite() || fps <= 0.0)
        {
            return Err("fps must be a positive finite number".into());
        }
        if let Some(start) = self.start_time
            && (!start.is_finite() || start < 0.0)
        {
            return Err("start_time must be a non-negative finite number".into());
        }
        if let Some(duration) = self.duration
            && (!duration.is_finite() || duration <= 0.0)
        {
            return Err("duration must be a positive finite number".into());
        }
        if let Some(end) = self.end_time
            && (!end.is_finite() || end <= 0.0)
        {
            return Err("end_time must be a positive finite number".into());
        }
        if let (Some(start), Some(end)) = (self.start_time, self.end_time)
            && end <= start
        {
            return Err("end_time must be greater than start_time".into());
        }
        if let Some(resolution) = self.resolution.as_deref().map(str::trim)
            && !resolution.is_empty()
            && !valid_resolution(resolution)
        {
            return Err(format!(
                "resolution `{resolution}` must use WIDTHxHEIGHT with positive numbers"
            ));
        }
        Ok(())
    }
}

fn valid_resolution(raw: &str) -> bool {
    let Some((width, height)) = raw.split_once('x').or_else(|| raw.split_once('X')) else {
        return false;
    };
    width.trim().parse::<u32>().is_ok_and(|value| value > 0)
        && height.trim().parse::<u32>().is_ok_and(|value| value > 0)
}

/// Configuration for lossless segment merge.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MergeConfig {
    pub format: Option<String>,
    pub output_path: Option<String>,
    pub faststart: bool,
    pub overwrite: bool,
    pub remove_input_on_success: bool,
    pub passthrough_non_video: bool,
    pub extra_args: Vec<String>,
}

impl Default for MergeConfig {
    fn default() -> Self {
        Self {
            format: None,
            output_path: None,
            faststart: true,
            overwrite: true,
            remove_input_on_success: false,
            passthrough_non_video: true,
            extra_args: Vec::new(),
        }
    }
}

/// Configuration for thumbnail extraction.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ThumbnailConfig {
    pub timestamp_secs: f64,
    pub width: u32,
    pub quality: u32,
    pub preserve_resolution: bool,
    pub filename_suffix: Option<String>,
    pub overwrite: bool,
}

impl Default for ThumbnailConfig {
    fn default() -> Self {
        Self {
            timestamp_secs: 10.0,
            width: 320,
            quality: 2,
            preserve_resolution: false,
            filename_suffix: None,
            overwrite: true,
        }
    }
}

impl ThumbnailConfig {
    /// Validate value ranges.
    pub fn validate(&self) -> Result<(), String> {
        if !self.timestamp_secs.is_finite() || self.timestamp_secs < 0.0 {
            return Err("timestamp_secs must be a non-negative finite number".into());
        }
        if !self.preserve_resolution && self.width == 0 {
            return Err("width must be positive".into());
        }
        if !(1..=31).contains(&self.quality) {
            return Err("quality must be in 1..=31".into());
        }
        Ok(())
    }
}

/// Configuration for audio extraction.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AudioExtractConfig {
    pub format: Option<AudioFormat>,
    pub bitrate: Option<String>,
    pub sample_rate: Option<u32>,
    pub channels: Option<u8>,
    pub output_path: Option<String>,
    pub overwrite: bool,
}

impl Default for AudioExtractConfig {
    fn default() -> Self {
        Self {
            format: None,
            bitrate: None,
            sample_rate: None,
            channels: None,
            output_path: None,
            overwrite: true,
        }
    }
}

impl AudioExtractConfig {
    /// Validate value ranges.
    pub fn validate(&self) -> Result<(), String> {
        if let Some(rate) = self.sample_rate
            && !(8_000..=192_000).contains(&rate)
        {
            return Err("sample_rate must be in 8000..=192000".into());
        }
        if let Some(channels) = self.channels
            && !(1..=8).contains(&channels)
        {
            return Err("channels must be in 1..=8".into());
        }
        Ok(())
    }
}

/// Configuration for ZIP or tar.gz archive creation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ArchiveConfig {
    pub format: ArchiveFormat,
    pub compression_level: u8,
    pub output_path: Option<String>,
    pub overwrite: bool,
    pub preserve_paths: bool,
}

impl Default for ArchiveConfig {
    fn default() -> Self {
        Self {
            format: ArchiveFormat::Zip,
            compression_level: 6,
            output_path: None,
            overwrite: true,
            preserve_paths: false,
        }
    }
}

impl ArchiveConfig {
    /// Validate value ranges.
    pub fn validate(&self) -> Result<(), String> {
        if self.compression_level > 9 {
            return Err(format!(
                "compression_level {} is outside 0..=9",
                self.compression_level
            ));
        }
        Ok(())
    }
}

/// Configuration for metadata embedding.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MetadataConfig {
    pub artist: Option<String>,
    pub title: Option<String>,
    pub date: Option<String>,
    pub album: Option<String>,
    pub comment: Option<String>,
    pub custom: BTreeMap<String, String>,
    pub output_path: Option<String>,
    pub overwrite: bool,
    pub remove_input_on_success: bool,
}

impl Default for MetadataConfig {
    fn default() -> Self {
        Self {
            artist: None,
            title: None,
            date: None,
            album: None,
            comment: None,
            custom: BTreeMap::new(),
            output_path: None,
            overwrite: true,
            remove_input_on_success: false,
        }
    }
}

/// Configuration for converting danmaku XML into ASS subtitles.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DanmakuToAssConfig {
    pub resolution_mode: Option<DanmakuResolutionMode>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub display_area: Option<f64>,
    pub scroll_area: Option<f64>,
    pub scroll_time: Option<f64>,
    pub fix_time: Option<f64>,
    pub scroll_speed: Option<String>,
    pub density: Option<i32>,
    pub line_spacing: Option<i32>,
    pub top_margin: Option<i32>,
    pub bottom_margin: Option<i32>,
    pub width_mode: Option<String>,
    pub font_name: Option<String>,
    pub font_size: Option<u32>,
    pub bold: Option<bool>,
    pub opacity: Option<u8>,
    pub outline: Option<f64>,
    pub shadow: Option<f64>,
    pub show_usernames: Option<bool>,
    pub show_msgbox: Option<bool>,
    pub msgbox_font_size: Option<u32>,
    pub msgbox_duration: Option<f64>,
    pub gift_min_price: Option<f64>,
    pub save_blocked: Option<bool>,
    pub block_modes: Vec<String>,
    pub stat_modes: Vec<String>,
    pub overwrite: bool,
    pub passthrough_inputs: bool,
    pub delete_source_xml_on_success: bool,
}

impl Default for DanmakuToAssConfig {
    fn default() -> Self {
        Self {
            resolution_mode: None,
            width: None,
            height: None,
            display_area: None,
            scroll_area: None,
            scroll_time: None,
            fix_time: None,
            scroll_speed: None,
            density: None,
            line_spacing: None,
            top_margin: None,
            bottom_margin: None,
            width_mode: None,
            font_name: None,
            font_size: None,
            bold: None,
            opacity: None,
            outline: None,
            shadow: None,
            show_usernames: None,
            show_msgbox: None,
            msgbox_font_size: None,
            msgbox_duration: None,
            gift_min_price: None,
            save_blocked: None,
            block_modes: Vec::new(),
            stat_modes: Vec::new(),
            overwrite: true,
            passthrough_inputs: true,
            delete_source_xml_on_success: false,
        }
    }
}

impl DanmakuToAssConfig {
    /// Effective canvas mode after applying defaults.
    pub fn effective_resolution_mode(&self) -> DanmakuResolutionMode {
        self.resolution_mode.unwrap_or({
            if self.width.is_some() || self.height.is_some() {
                DanmakuResolutionMode::Fixed
            } else {
                DanmakuResolutionMode::MatchAspect
            }
        })
    }

    /// Validate value ranges.
    pub fn validate(&self) -> Result<(), String> {
        for (name, value) in [("width", self.width), ("height", self.height)] {
            if let Some(value) = value
                && !(1..=16_384).contains(&value)
            {
                return Err(format!("{name} must be in 1..=16384"));
            }
        }
        if let Some(font_size) = self.font_size
            && !(1..=4096).contains(&font_size)
        {
            return Err("font_size must be in 1..=4096".into());
        }
        if let Some(opacity) = self.opacity
            && opacity == 0
        {
            return Err("opacity must be in 1..=255".into());
        }
        for (name, value) in [
            ("display_area", self.display_area),
            ("scroll_area", self.scroll_area),
        ] {
            if let Some(value) = value
                && (!value.is_finite() || value <= 0.0 || value > 1.0)
            {
                return Err(format!("{name} must be in (0.0, 1.0]"));
            }
        }
        for (name, value) in [
            ("scroll_time", self.scroll_time),
            ("fix_time", self.fix_time),
            ("msgbox_duration", self.msgbox_duration),
        ] {
            if let Some(value) = value
                && (!value.is_finite() || value <= 0.0)
            {
                return Err(format!("{name} must be a positive finite number"));
            }
        }
        if let Some(density) = self.density
            && density < -1
        {
            return Err("density must be >= -1".into());
        }
        for (name, value) in [("outline", self.outline), ("shadow", self.shadow)] {
            if let Some(value) = value
                && (!value.is_finite() || !(0.0..=4.0).contains(&value))
            {
                return Err(format!("{name} must be in 0.0..=4.0"));
            }
        }
        Ok(())
    }
}

/// Configuration for burning ASS subtitles into video.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AssBurninConfig {
    pub match_strategy: AssMatchStrategy,
    pub require_ass: bool,
    pub passthrough_inputs: bool,
    pub exclude_ass_from_passthrough: bool,
    pub output_extension: Option<String>,
    pub video_codec: VideoCodec,
    pub audio_codec: AudioCodec,
    pub video_bitrate: Option<String>,
    pub crf: u8,
    pub preset: EncoderPreset,
    pub hwaccel: HardwareAcceleration,
    pub hwaccel_device: Option<String>,
    pub output_options: Vec<String>,
    pub overwrite: bool,
    pub fonts_dir: Option<String>,
    pub delete_source_videos_on_success: bool,
    pub delete_source_ass_on_success: bool,
}

impl Default for AssBurninConfig {
    fn default() -> Self {
        Self {
            match_strategy: AssMatchStrategy::Manifest,
            require_ass: true,
            passthrough_inputs: true,
            exclude_ass_from_passthrough: false,
            output_extension: None,
            video_codec: VideoCodec::H264,
            audio_codec: AudioCodec::Copy,
            video_bitrate: None,
            crf: 23,
            preset: EncoderPreset::Veryfast,
            hwaccel: HardwareAcceleration::Cpu,
            hwaccel_device: None,
            output_options: Vec::new(),
            overwrite: true,
            fonts_dir: None,
            delete_source_videos_on_success: false,
            delete_source_ass_on_success: false,
        }
    }
}

impl AssBurninConfig {
    /// Validate value ranges.
    pub fn validate(&self) -> Result<(), String> {
        if self.video_codec.is_copy() {
            return Err("ass burn-in requires a video encoder, not stream copy".into());
        }
        Ok(())
    }
}

/// Configuration for local copy/move.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CopyMoveConfig {
    pub operation: CopyMoveOperation,
    pub destination: Option<String>,
    pub time_anchor: TimeAnchor,
    pub create_dirs: bool,
    pub verify_integrity: bool,
    pub overwrite: bool,
    pub exclude_patterns: Vec<String>,
}

impl Default for CopyMoveConfig {
    fn default() -> Self {
        Self {
            operation: CopyMoveOperation::Copy,
            destination: None,
            time_anchor: TimeAnchor::JobCreated,
            create_dirs: true,
            verify_integrity: true,
            overwrite: false,
            exclude_patterns: Vec::new(),
        }
    }
}

/// Configuration for `.strm` link generation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct StrmConfig {
    pub destination: Option<String>,
    pub content: Option<String>,
    pub time_anchor: TimeAnchor,
    pub copy_companions: bool,
}

impl Default for StrmConfig {
    fn default() -> Self {
        Self {
            destination: None,
            content: None,
            time_anchor: TimeAnchor::SessionStart,
            copy_companions: false,
        }
    }
}

/// Configuration for deleting step inputs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DeleteConfig {
    pub max_retries: u32,
    pub retry_delay_ms: u64,
    pub include_paired_outputs: bool,
}

impl Default for DeleteConfig {
    fn default() -> Self {
        Self {
            max_retries: 3,
            retry_delay_ms: 100,
            include_paired_outputs: false,
        }
    }
}

/// Configuration for running a shell command or a program with literal arguments.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ExecuteConfig {
    pub command: Option<String>,
    pub program: Option<String>,
    pub args: Option<Vec<String>>,
    pub scan_output_dir: Option<String>,
    pub scan_extension: Option<String>,
    pub input_kinds: Option<Vec<FileKind>>,
    pub timeout_secs: Option<u64>,
}

impl ExecuteConfig {
    /// A shell command configuration.
    pub fn shell(command: String) -> Self {
        Self {
            command: Some(command),
            ..Self::default()
        }
    }

    /// Validate that exactly one execution mode is configured.
    pub fn validate(&self) -> Result<(), String> {
        match (&self.command, &self.program, &self.args) {
            (Some(command), None, None) if !command.trim().is_empty() => Ok(()),
            (None, Some(program), _) if !program.trim().is_empty() => Ok(()),
            (Some(_), Some(_), _) => {
                Err("execute config must set either command or program, not both".into())
            }
            (Some(_), None, Some(_)) => Err("execute config cannot use args with command".into()),
            _ => Err("execute config requires a non-empty command or program".into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn video_codecs_round_trip_as_wire_names() {
        for codec in [
            VideoCodec::Copy,
            VideoCodec::H264,
            VideoCodec::HevcNvenc,
            VideoCodec::Av1Vulkan,
            VideoCodec::Custom("h264_v4l2m2m".into()),
        ] {
            let encoded = serde_json::to_value(&codec).unwrap();
            let decoded: VideoCodec = serde_json::from_value(encoded).unwrap();
            assert_eq!(decoded, codec);
        }
        assert_eq!(VideoCodec::from_wire_str("libx265"), VideoCodec::H265);
        assert_eq!(VideoCodec::H265.ffmpeg_name(), "libx265");
    }

    #[test]
    fn hardware_acceleration_parses_aliases() {
        assert_eq!(
            HardwareAcceleration::parse("cuda"),
            Some(HardwareAcceleration::Nvenc)
        );
        assert_eq!(HardwareAcceleration::Nvenc.ffmpeg_hwaccel(), Some("cuda"));
        assert_eq!(HardwareAcceleration::Cpu.ffmpeg_hwaccel(), None);
        assert_eq!(
            serde_json::from_str::<HardwareAcceleration>("\"cuda\"").unwrap(),
            HardwareAcceleration::Nvenc
        );
    }

    #[test]
    fn archive_rejects_out_of_range_compression_level() {
        let config = ArchiveConfig {
            compression_level: 10,
            ..ArchiveConfig::default()
        };
        assert!(config.validate().is_err());
        assert!(ArchiveConfig::default().validate().is_ok());
    }

    #[test]
    fn execute_requires_exactly_one_mode() {
        assert!(ExecuteConfig::default().validate().is_err());
        assert!(ExecuteConfig::shell("echo hi".into()).validate().is_ok());
        let both = ExecuteConfig {
            command: Some("echo hi".into()),
            program: Some("echo".into()),
            ..ExecuteConfig::default()
        };
        assert!(both.validate().is_err());
    }

    #[test]
    fn routing_reflects_configured_passthrough() {
        let passthrough = ProcessorKind::DanmakuToAss.routing(&serde_json::json!({}));
        assert_eq!(passthrough.output_mode, OutputMode::ProducedAndInputs);
        let isolated = ProcessorKind::DanmakuToAss
            .routing(&serde_json::json!({ "passthrough_inputs": false }));
        assert_eq!(isolated.output_mode, OutputMode::ProducedOnly);

        let delete = ProcessorKind::Delete.routing(&Value::Null);
        assert_eq!(delete.output_mode, OutputMode::None);
        assert!(delete.consumes_inputs);
    }
}
