//! FFmpeg/FFprobe command builders, hardware acceleration planning, and probes.

use std::path::Path;
use std::time::Duration;

use chrono::{DateTime, Utc};

use insight_application::workflow::{ProcessContext, ProcessError};
use insight_domain::workflow::{
    AssBurninConfig, AudioExtractConfig, EncoderFamily, HardwareAcceleration, MergeConfig,
    MetadataConfig, RemuxConfig, TaskMetadata, ThumbnailConfig, TimeAnchor,
};

use super::paths::{expand_path_placeholders_for_file, expand_text_placeholders, sibling_output};
use super::process::{CommandOutput, FfmpegProgress, RunOptions, StreamLogging, run_command};
use super::redact::Redactor;

/// Default Linux DRI render node for VA-API when no device is configured.
pub(crate) const DEFAULT_VAAPI_DEVICE: &str = "/dev/dri/renderD128";

fn push_pair(args: &mut Vec<String>, flag: &str, value: impl Into<String>) {
    args.push(flag.to_owned());
    args.push(value.into());
}

fn has_option(options: &[String], flag: &str) -> bool {
    options.iter().any(|option| option == flag)
}

fn push_if_absent(
    args: &mut Vec<String>,
    options: &[String],
    flag: &str,
    value: impl Into<String>,
) {
    if !has_option(options, flag) {
        push_pair(args, flag, value);
    }
}

pub(crate) fn non_empty_trimmed(value: Option<&str>) -> Option<&str> {
    value.map(str::trim).filter(|value| !value.is_empty())
}

/// Normalize a user-facing container extension to FFmpeg's muxer name.
pub(crate) fn normalize_format(format: &str) -> String {
    let clean = format.trim().trim_start_matches('.').to_ascii_lowercase();
    match clean.as_str() {
        "mkv" => "matroska".to_owned(),
        "ts" | "m2ts" | "mts" => "mpegts".to_owned(),
        "ogg" | "ogv" => "ogg".to_owned(),
        "wmv" | "asf" => "asf".to_owned(),
        other => other.to_owned(),
    }
}

fn push_decode_hwaccel(
    args: &mut Vec<String>,
    input_options: &[String],
    hwaccel: Option<&str>,
    output_format: Option<&str>,
    device: Option<&str>,
) {
    let Some(hwaccel) = hwaccel else {
        return;
    };
    push_if_absent(args, input_options, "-hwaccel", hwaccel);
    if let Some(device) = device {
        push_if_absent(args, input_options, "-hwaccel_device", device);
    }
    if let Some(format) = output_format {
        push_if_absent(args, input_options, "-hwaccel_output_format", format);
    }
}

fn codec_uses_x26x_presets(codec: &str) -> bool {
    matches!(
        codec.to_ascii_lowercase().as_str(),
        "libx264" | "libx264rgb" | "libx265"
    )
}

fn codec_uses_vaapi_qp(codec: &str) -> bool {
    matches!(
        codec.to_ascii_lowercase().as_str(),
        "h264_vaapi" | "hevc_vaapi"
    )
}

fn codec_needs_zero_bitrate_for_crf(codec: &str) -> bool {
    matches!(
        codec.to_ascii_lowercase().as_str(),
        "libvpx-vp9" | "libaom-av1"
    )
}

/// Hardware input initialization and filter-chain plan for one FFmpeg call.
#[derive(Debug, Clone, Default)]
pub(crate) struct HwPipelinePlan {
    pub input_args: Vec<String>,
    gpu_scale_filter: Option<&'static str>,
    post_cpu_upload_filter: Option<&'static str>,
}

impl HwPipelinePlan {
    /// Compose the `-vf` filtergraph from CPU filters and optional scaling.
    pub(crate) fn compose_video_filter(
        &self,
        cpu_filters: Vec<String>,
        resolution: Option<&str>,
    ) -> Option<String> {
        let scale_expr = non_empty_trimmed(resolution).map(|resolution| {
            let filter = self.gpu_scale_filter.unwrap_or("scale");
            format!("{filter}={}", resolution.replace('x', ":"))
        });
        let mut parts = Vec::with_capacity(cpu_filters.len() + 2);
        if let Some(upload) = self.post_cpu_upload_filter {
            let user_handles_upload = cpu_filters.iter().any(|filter| filter.contains("hwupload"));
            parts.extend(cpu_filters);
            if !user_handles_upload {
                parts.push(upload.to_owned());
            }
            if let Some(scale) = scale_expr {
                parts.push(scale);
            }
        } else {
            if let Some(scale) = scale_expr {
                parts.push(scale);
            }
            parts.extend(cpu_filters);
        }
        (!parts.is_empty()).then(|| parts.join(","))
    }
}

/// Plan hardware acceleration input flags and filter integration.
pub(crate) fn plan_hw_pipeline(
    ffmpeg_codec: &str,
    hwaccel: HardwareAcceleration,
    hwaccel_device: Option<&str>,
    has_resolution: bool,
    has_cpu_filters: bool,
    input_options: &[String],
) -> HwPipelinePlan {
    let family = EncoderFamily::from_ffmpeg_name(ffmpeg_codec);
    let hwaccel = hwaccel.ffmpeg_hwaccel();
    let device = non_empty_trimmed(hwaccel_device);
    let mut input_args = Vec::new();
    let mut gpu_scale_filter = None;
    let mut post_cpu_upload_filter = None;
    let hw_is = |expected: &str| hwaccel.is_some_and(|value| value.eq_ignore_ascii_case(expected));

    match family {
        EncoderFamily::Copy => {}
        EncoderFamily::Vaapi => {
            if !has_option(input_options, "-vaapi_device")
                && !has_option(input_options, "-init_hw_device")
            {
                push_pair(
                    &mut input_args,
                    "-vaapi_device",
                    device.unwrap_or(DEFAULT_VAAPI_DEVICE),
                );
            }
            push_decode_hwaccel(
                &mut input_args,
                input_options,
                hwaccel,
                (hw_is("vaapi") && !has_cpu_filters).then_some("vaapi"),
                None,
            );
            post_cpu_upload_filter = Some("format=nv12|vaapi,hwupload");
            if has_resolution {
                gpu_scale_filter = Some("scale_vaapi");
            }
        }
        EncoderFamily::Vulkan => {
            if !has_option(input_options, "-init_hw_device") {
                let init_spec = match device {
                    Some(device) => format!("vulkan=vk:{device}"),
                    None => "vulkan=vk".to_owned(),
                };
                push_pair(&mut input_args, "-init_hw_device", init_spec);
                push_if_absent(&mut input_args, input_options, "-filter_hw_device", "vk");
            }
            push_decode_hwaccel(
                &mut input_args,
                input_options,
                hwaccel,
                (hw_is("vulkan") && !has_cpu_filters).then_some("vulkan"),
                None,
            );
            post_cpu_upload_filter = Some("format=nv12|vulkan,hwupload");
            if has_resolution {
                gpu_scale_filter = Some("scale_vulkan");
            }
        }
        EncoderFamily::Qsv => {
            if let Some(device) = device
                && !has_option(input_options, "-qsv_device")
                && !has_option(input_options, "-init_hw_device")
            {
                push_pair(&mut input_args, "-qsv_device", device);
            }
            let output_format =
                hw_is("qsv").then_some(if has_cpu_filters { "nv12" } else { "qsv" });
            push_decode_hwaccel(&mut input_args, input_options, hwaccel, output_format, None);
            if hw_is("qsv") && has_resolution && !has_cpu_filters {
                gpu_scale_filter = Some("scale_qsv");
            }
        }
        EncoderFamily::Nvenc => {
            let pure_gpu_scale = hw_is("cuda") && has_resolution && !has_cpu_filters;
            push_decode_hwaccel(
                &mut input_args,
                input_options,
                hwaccel,
                pure_gpu_scale.then_some("cuda"),
                device,
            );
            if pure_gpu_scale {
                gpu_scale_filter = Some("scale_cuda");
            }
        }
        EncoderFamily::Amf => {
            let pure_amf_scale = hw_is("amf") && has_resolution && !has_cpu_filters;
            push_decode_hwaccel(
                &mut input_args,
                input_options,
                hwaccel,
                pure_amf_scale.then_some("amf"),
                device,
            );
            if pure_amf_scale {
                gpu_scale_filter = Some("vpp_amf");
            }
        }
        _ => {
            let output_format = hw_is("qsv").then_some("nv12");
            push_decode_hwaccel(
                &mut input_args,
                input_options,
                hwaccel,
                output_format,
                device,
            );
        }
    }

    HwPipelinePlan {
        input_args,
        gpu_scale_filter,
        post_cpu_upload_filter,
    }
}

/// Append quality flags for the selected encoder family.
pub(crate) fn append_quality_args(
    args: &mut Vec<String>,
    ffmpeg_codec: &str,
    quality: u8,
    has_video_bitrate: bool,
) {
    let family = EncoderFamily::from_ffmpeg_name(ffmpeg_codec);
    let q = quality.to_string();
    match family {
        EncoderFamily::Copy | EncoderFamily::Other => {}
        EncoderFamily::SoftwareCrf => {
            push_pair(args, "-crf", q);
            if !has_video_bitrate && codec_needs_zero_bitrate_for_crf(ffmpeg_codec) {
                push_pair(args, "-b:v", "0");
            }
        }
        EncoderFamily::SvtAv1 => push_pair(args, "-crf", q),
        EncoderFamily::Nvenc => {
            push_pair(args, "-rc", "vbr");
            push_pair(args, "-cq", q);
            if !has_video_bitrate {
                push_pair(args, "-b:v", "0");
            }
        }
        EncoderFamily::Qsv => push_pair(args, "-global_quality", q),
        EncoderFamily::Vaapi => {
            if has_video_bitrate {
                push_pair(args, "-rc_mode", "QVBR");
                push_pair(args, "-global_quality", q);
            } else if codec_uses_vaapi_qp(ffmpeg_codec) {
                push_pair(args, "-qp", q);
            } else {
                push_pair(args, "-rc_mode", "CQP");
                push_pair(args, "-global_quality", q);
            }
        }
        EncoderFamily::VideoToolbox => {
            if !has_video_bitrate {
                push_pair(args, "-q:v", quality.clamp(1, 100).to_string());
            }
        }
        EncoderFamily::Amf => {
            let is_av1 = ffmpeg_codec.eq_ignore_ascii_case("av1_amf");
            if has_video_bitrate {
                let qvbr = if is_av1 && quality > 51 {
                    ((u16::from(quality) * 51) / 255) as u8
                } else {
                    quality.min(51)
                };
                push_pair(args, "-rc", "qvbr");
                push_pair(args, "-qvbr_quality_level", qvbr.to_string());
            } else {
                let qp = if is_av1 { quality } else { quality.min(51) }.to_string();
                push_pair(args, "-rc", "cqp");
                push_pair(args, "-qp_i", qp.clone());
                push_pair(args, "-qp_p", qp);
            }
        }
        EncoderFamily::Vulkan => {
            if !has_video_bitrate {
                push_pair(args, "-rc_mode", "cqp");
                push_pair(args, "-qp", q);
            }
        }
    }
}

fn resolve_nvenc_preset(lower: &str) -> Option<(&'static str, Option<&'static str>)> {
    match lower {
        "fast" => Some(("fast", None)),
        "medium" => Some(("medium", None)),
        "slow" => Some(("slow", None)),
        "p1" => Some(("p1", None)),
        "p2" => Some(("p2", None)),
        "p3" => Some(("p3", None)),
        "p4" => Some(("p4", None)),
        "p5" => Some(("p5", None)),
        "p6" => Some(("p6", None)),
        "p7" => Some(("p7", None)),
        "hp" => Some(("p1", None)),
        "hq" => Some(("p7", Some("hq"))),
        "bd" => Some(("p5", Some("hq"))),
        "ll" => Some(("p4", Some("ll"))),
        "llhq" => Some(("p6", Some("ll"))),
        "llhp" => Some(("p1", Some("ull"))),
        "lossless" => Some(("p4", Some("lossless"))),
        "losslesshp" => Some(("p1", Some("lossless"))),
        _ => None,
    }
}

fn resolve_amf_quality<'a>(codec: &str, lower: &'a str) -> Option<&'a str> {
    match lower {
        "speed" | "balanced" | "quality" => Some(lower),
        "high_quality" => Some(if codec.eq_ignore_ascii_case("av1_amf") {
            "high_quality"
        } else {
            "quality"
        }),
        _ => None,
    }
}

fn is_valid_preset_for_family(family: EncoderFamily, codec: &str, lower: &str) -> bool {
    match family {
        EncoderFamily::SoftwareCrf => {
            codec_uses_x26x_presets(codec)
                && matches!(
                    lower,
                    "ultrafast"
                        | "superfast"
                        | "veryfast"
                        | "faster"
                        | "fast"
                        | "medium"
                        | "slow"
                        | "slower"
                        | "veryslow"
                        | "placebo"
                )
        }
        EncoderFamily::SvtAv1 => lower.parse::<u8>().is_ok_and(|value| value <= 13),
        EncoderFamily::Nvenc => resolve_nvenc_preset(lower).is_some(),
        EncoderFamily::Qsv => matches!(
            lower,
            "veryfast" | "faster" | "fast" | "medium" | "slow" | "slower" | "veryslow"
        ),
        EncoderFamily::Amf => resolve_amf_quality(codec, lower).is_some(),
        EncoderFamily::Copy
        | EncoderFamily::Vaapi
        | EncoderFamily::VideoToolbox
        | EncoderFamily::Vulkan
        | EncoderFamily::Other => false,
    }
}

/// Append encoder preset flags when the encoder family supports them.
pub(crate) fn append_preset_args(args: &mut Vec<String>, ffmpeg_codec: &str, preset: &str) {
    let trimmed = preset.trim();
    if trimmed.is_empty() {
        return;
    }
    let family = EncoderFamily::from_ffmpeg_name(ffmpeg_codec);
    let lower = trimmed.to_ascii_lowercase();
    if family == EncoderFamily::Nvenc {
        if let Some((mapped, tune)) = resolve_nvenc_preset(&lower) {
            push_pair(args, "-preset", mapped);
            if let Some(tune) = tune {
                push_pair(args, "-tune", tune);
            }
        }
        return;
    }
    if family == EncoderFamily::Amf {
        if let Some(quality) = resolve_amf_quality(ffmpeg_codec, &lower) {
            push_pair(args, "-quality", quality);
        }
        return;
    }
    if !is_valid_preset_for_family(family, ffmpeg_codec, &lower) {
        return;
    }
    push_pair(args, "-preset", lower);
}

fn overwrite_flag(overwrite: bool) -> &'static str {
    if overwrite { "-y" } else { "-n" }
}

fn shared_input_progress_prefix(args: &mut Vec<String>, overwrite: bool) {
    args.push(overwrite_flag(overwrite).to_owned());
    args.extend([
        "-hide_banner".to_owned(),
        "-nostats".to_owned(),
        "-loglevel".to_owned(),
        "info".to_owned(),
        "-progress".to_owned(),
        "pipe:1".to_owned(),
    ]);
}

/// Build FFmpeg arguments for remux/transcode.
pub(crate) fn build_remux_args(
    config: &RemuxConfig,
    input: &str,
    output: &str,
    metadata: &TaskMetadata,
    job_created: DateTime<Utc>,
) -> Vec<String> {
    let mut args = Vec::with_capacity(40);
    shared_input_progress_prefix(&mut args, config.overwrite);
    let ffmpeg_vcodec = config.video_codec.ffmpeg_name();
    let is_video_copy = config.video_codec.is_copy();
    let resolution = (!is_video_copy)
        .then(|| non_empty_trimmed(config.resolution.as_deref()))
        .flatten();
    let video_filter = non_empty_trimmed(config.video_filter.as_deref());
    let has_cpu_filters = config.fps.is_some() || video_filter.is_some();
    let hw_plan = plan_hw_pipeline(
        ffmpeg_vcodec,
        config.hwaccel,
        config.hwaccel_device.as_deref(),
        resolution.is_some(),
        has_cpu_filters,
        &config.input_options,
    );
    args.extend(hw_plan.input_args.iter().cloned());
    args.extend(config.input_options.iter().cloned());
    if let Some(start) = config.start_time {
        push_pair(&mut args, "-ss", format!("{start:.3}"));
    }
    push_pair(&mut args, "-i", input);
    if let Some(duration) = config.duration {
        push_pair(&mut args, "-t", format!("{duration:.3}"));
    } else if let Some(end) = config.end_time {
        push_pair(&mut args, "-to", format!("{end:.3}"));
    }
    for map in &config.map_streams {
        push_pair(&mut args, "-map", map.clone());
    }
    push_pair(&mut args, "-c:v", ffmpeg_vcodec);
    match config.audio_codec.ffmpeg_name() {
        Some(name) => push_pair(&mut args, "-c:a", name),
        None => args.push("-an".to_owned()),
    }
    let video_bitrate = non_empty_trimmed(config.video_bitrate.as_deref());
    if let Some(bitrate) = video_bitrate {
        push_pair(&mut args, "-b:v", bitrate);
    }
    if let Some(bitrate) = non_empty_trimmed(config.audio_bitrate.as_deref()) {
        push_pair(&mut args, "-b:a", bitrate);
    }
    if let Some(crf) = config.crf {
        append_quality_args(&mut args, ffmpeg_vcodec, crf, video_bitrate.is_some());
    }
    if let Some(preset) = &config.preset {
        append_preset_args(&mut args, ffmpeg_vcodec, preset.as_str());
    }
    if !is_video_copy {
        let mut cpu_filters = Vec::new();
        if let Some(fps) = config.fps {
            cpu_filters.push(format!("fps={fps}"));
        }
        if let Some(filter) = video_filter {
            cpu_filters.push(filter.to_owned());
        }
        if let Some(filter_graph) = hw_plan.compose_video_filter(cpu_filters, resolution) {
            push_pair(&mut args, "-vf", filter_graph);
        }
    }
    if config.audio_codec.encodes()
        && let Some(filter) = non_empty_trimmed(config.audio_filter.as_deref())
    {
        push_pair(&mut args, "-af", filter);
    }
    let mut metadata_tags = config.metadata.clone();
    if config.include_recording_metadata {
        let reference = metadata.reference_time(TimeAnchor::SessionStart, job_created);
        let artist = metadata
            .streamer_name
            .as_deref()
            .filter(|value| !value.is_empty())
            .or(metadata.streamer_id.as_deref())
            .filter(|value| !value.is_empty());
        let title = metadata
            .session_title
            .as_deref()
            .filter(|value| !value.is_empty());
        let date = reference.format("%Y-%m-%d").to_string();
        for (key, value) in [
            ("artist", artist.map(str::to_owned)),
            ("title", title.map(str::to_owned)),
            ("date", Some(date)),
        ] {
            if let Some(value) = value
                && !metadata_tags
                    .keys()
                    .any(|existing| existing.eq_ignore_ascii_case(key))
            {
                metadata_tags.insert(key.to_owned(), value);
            }
        }
    }
    for (key, value) in metadata_tags {
        push_pair(&mut args, "-metadata", format!("{key}={value}"));
    }
    if let Some(format) = config
        .format
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        push_pair(&mut args, "-f", normalize_format(format));
    }
    let output_extension = Path::new(output)
        .extension()
        .map(|value| value.to_string_lossy().to_ascii_lowercase());
    let output_format = config
        .format
        .as_deref()
        .map(|value| value.trim().trim_start_matches('.').to_ascii_lowercase())
        .or(output_extension);
    if config.faststart && matches!(output_format.as_deref(), Some("mp4" | "mov" | "m4v")) {
        push_pair(&mut args, "-movflags", "+faststart");
    }
    args.extend(config.output_options.iter().cloned());
    args.push(output.to_owned());
    args
}

/// Determine the output path for a remux/transcode input.
pub(crate) fn remux_output_path(
    config: &RemuxConfig,
    input: &str,
    metadata: &TaskMetadata,
    job_created: DateTime<Utc>,
) -> Result<String, ProcessError> {
    if let Some(template) = non_empty_trimmed(config.output_path.as_deref()) {
        let reference = metadata.reference_time(TimeAnchor::SessionStart, job_created);
        let expanded = expand_path_placeholders_for_file(template, metadata, reference, input);
        if expanded == input {
            return Err(ProcessError::InvalidConfig(
                "remux output path must differ from the input path".into(),
            ));
        }
        return Ok(expanded);
    }
    let input_extension = Path::new(input)
        .extension()
        .map(|value| value.to_string_lossy().into_owned())
        .unwrap_or_else(|| "mp4".to_owned());
    let target_extension = config
        .format
        .as_deref()
        .map(|value| value.trim().trim_start_matches('.').to_ascii_lowercase())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| input_extension.clone());
    let candidate = if target_extension == input_extension.to_ascii_lowercase() {
        sibling_output(input, "_remux", &target_extension)
    } else {
        sibling_output(input, "", &target_extension)
    };
    if candidate == input {
        Ok(sibling_output(input, "_remux", &target_extension))
    } else {
        Ok(candidate)
    }
}

/// Format one concat-demuxer manifest line.
pub(crate) fn concat_list_line(path: &str) -> Result<String, ProcessError> {
    if path.contains(['\n', '\r']) {
        return Err(ProcessError::InvalidConfig(format!(
            "cannot merge path containing a newline: {path:?}"
        )));
    }
    let cleaned = super::paths::strip_windows_verbatim(path);
    let escaped = cleaned.replace('\'', "'\\''");
    Ok(format!("file '{escaped}'\n"))
}

/// Build an FFmpeg concat manifest.
pub(crate) fn build_concat_manifest(paths: &[String]) -> Result<String, ProcessError> {
    let mut manifest = String::new();
    for path in paths {
        manifest.push_str(&concat_list_line(path)?);
    }
    Ok(manifest)
}

/// Build FFmpeg arguments for lossless merge via the concat demuxer.
pub(crate) fn build_merge_args(
    config: &MergeConfig,
    list_path: &str,
    output: &str,
    output_extension: &str,
) -> Vec<String> {
    let mut args = Vec::with_capacity(24);
    shared_input_progress_prefix(&mut args, config.overwrite);
    args.extend([
        "-f".to_owned(),
        "concat".to_owned(),
        "-safe".to_owned(),
        "0".to_owned(),
        "-i".to_owned(),
        list_path.to_owned(),
        "-c".to_owned(),
        "copy".to_owned(),
    ]);
    let extension = output_extension
        .trim_start_matches('.')
        .to_ascii_lowercase();
    if config.faststart && matches!(extension.as_str(), "mp4" | "mov" | "m4v") {
        push_pair(&mut args, "-movflags", "+faststart");
    }
    if let Some(format) = non_empty_trimmed(config.format.as_deref()) {
        push_pair(&mut args, "-f", normalize_format(format));
    }
    args.extend(config.extra_args.iter().cloned());
    args.push(output.to_owned());
    args
}

/// Determine the output path for a merged video.
pub(crate) fn merge_output_path(
    config: &MergeConfig,
    videos: &[String],
    metadata: &TaskMetadata,
    job_created: DateTime<Utc>,
) -> Result<String, ProcessError> {
    let first = videos
        .first()
        .ok_or_else(|| ProcessError::MissingInput("merge requires at least one video".into()))?;
    let configured_extension = non_empty_trimmed(config.format.as_deref())
        .map(|format| format.trim_start_matches('.').to_ascii_lowercase());
    let source_extension = Path::new(first)
        .extension()
        .map(|value| value.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_else(|| "mp4".to_owned());
    let extension = configured_extension.unwrap_or(source_extension);
    let candidate = if let Some(template) = non_empty_trimmed(config.output_path.as_deref()) {
        let reference = metadata.reference_time(TimeAnchor::SessionStart, job_created);
        expand_path_placeholders_for_file(template, metadata, reference, first)
    } else {
        sibling_output(first, "_merged", &extension)
    };
    if videos.iter().any(|video| video == &candidate) {
        if non_empty_trimmed(config.output_path.as_deref()).is_some() {
            return Err(ProcessError::InvalidConfig(
                "merge output_path must differ from every source video".into(),
            ));
        }
        return Ok(sibling_output(first, "_merged_2", &extension));
    }
    Ok(candidate)
}

/// Build FFmpeg arguments for one thumbnail extraction attempt.
pub(crate) fn build_thumbnail_args(
    config: &ThumbnailConfig,
    input: &str,
    output: &str,
    seek_secs: f64,
) -> Vec<String> {
    let mut args = vec![
        overwrite_flag(config.overwrite).to_owned(),
        "-hide_banner".to_owned(),
        "-nostats".to_owned(),
        "-loglevel".to_owned(),
        "warning".to_owned(),
        "-ss".to_owned(),
        format!("{seek_secs:.2}"),
        "-i".to_owned(),
        input.to_owned(),
        "-vframes".to_owned(),
        "1".to_owned(),
    ];
    if config.preserve_resolution {
        push_pair(&mut args, "-vf", "pad=ceil(iw/2)*2:ceil(ih/2)*2");
    } else {
        push_pair(&mut args, "-vf", format!("scale={}:-2", config.width));
    }
    args.extend([
        "-q:v".to_owned(),
        config.quality.to_string(),
        "-update".to_owned(),
        "1".to_owned(),
        output.to_owned(),
    ]);
    args
}

/// Determine the thumbnail output path for a video.
pub(crate) fn thumbnail_output_path(config: &ThumbnailConfig, input: &str) -> String {
    let ending = match non_empty_trimmed(config.filename_suffix.as_deref()) {
        Some(suffix) => format!("{}.jpg", super::paths::sanitize_filename_component(suffix)),
        None => ".jpg".to_owned(),
    };
    let path = Path::new(input);
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty());
    let stem = path
        .file_stem()
        .map(|value| value.to_string_lossy().into_owned())
        .unwrap_or_else(|| "output".to_owned());
    let name = format!("{stem}{ending}");
    match parent {
        Some(parent) => parent.join(name).to_string_lossy().into_owned(),
        None => name,
    }
}

fn audio_extension_for_codec(codec: &str) -> &'static str {
    match codec.trim().to_ascii_lowercase().as_str() {
        "aac" => "m4a",
        "mp3" => "mp3",
        "flac" => "flac",
        "opus" => "opus",
        "vorbis" => "ogg",
        _ => "mka",
    }
}

/// Determine the audio extraction output path.
pub(crate) fn audio_extract_output_path(
    config: &AudioExtractConfig,
    input: &str,
    source_codec: Option<&str>,
    metadata: &TaskMetadata,
    job_created: DateTime<Utc>,
) -> Result<String, ProcessError> {
    if let Some(template) = non_empty_trimmed(config.output_path.as_deref()) {
        let reference = metadata.reference_time(TimeAnchor::SessionStart, job_created);
        let expanded = expand_path_placeholders_for_file(template, metadata, reference, input);
        if expanded == input {
            return Err(ProcessError::InvalidConfig(
                "audio extraction output path must differ from the input path".into(),
            ));
        }
        return Ok(expanded);
    }
    let extension = match config.format {
        Some(format) => format.extension(),
        None => match source_codec {
            Some(codec) => audio_extension_for_codec(codec),
            None => "mka",
        },
    };
    Ok(sibling_output(input, "_audio", extension))
}

/// Build FFmpeg arguments for audio extraction.
pub(crate) fn build_audio_extract_args(
    config: &AudioExtractConfig,
    input: &str,
    output: &str,
) -> Vec<String> {
    let mut args = Vec::with_capacity(24);
    shared_input_progress_prefix(&mut args, config.overwrite);
    push_pair(&mut args, "-i", input);
    args.push("-vn".to_owned());
    match config.format {
        Some(format) => {
            push_pair(&mut args, "-c:a", format.codec_arg());
            if let Some(bitrate) = non_empty_trimmed(config.bitrate.as_deref()) {
                push_pair(&mut args, "-b:a", bitrate);
            }
            if let Some(rate) = config.sample_rate {
                push_pair(&mut args, "-ar", rate.to_string());
            }
            if let Some(channels) = config.channels {
                push_pair(&mut args, "-ac", channels.to_string());
            }
        }
        None => push_pair(&mut args, "-c:a", "copy"),
    }
    args.push(output.to_owned());
    args
}

/// Build FFmpeg arguments for metadata embedding.
pub(crate) fn build_metadata_args(
    config: &MetadataConfig,
    input: &str,
    output: &str,
) -> Vec<String> {
    let mut args = Vec::with_capacity(28);
    shared_input_progress_prefix(&mut args, config.overwrite);
    push_pair(&mut args, "-i", input);
    push_pair(&mut args, "-c", "copy");
    for (name, value) in [
        ("artist", config.artist.as_deref()),
        ("title", config.title.as_deref()),
        ("date", config.date.as_deref()),
        ("album", config.album.as_deref()),
        ("comment", config.comment.as_deref()),
    ] {
        if let Some(value) = value {
            push_pair(&mut args, "-metadata", format!("{name}={value}"));
        }
    }
    for (key, value) in &config.custom {
        push_pair(&mut args, "-metadata", format!("{key}={value}"));
    }
    let extension = Path::new(output)
        .extension()
        .map(|value| value.to_string_lossy().to_ascii_lowercase());
    if matches!(extension.as_deref(), Some("mp4" | "m4a" | "m4v" | "mov")) {
        push_pair(&mut args, "-movflags", "+faststart");
    }
    args.push(output.to_owned());
    args
}

/// Expand metadata tag template values with stream text placeholders.
pub(crate) fn expand_metadata_tags(
    config: &MetadataConfig,
    metadata: &TaskMetadata,
    job_created: DateTime<Utc>,
) -> MetadataConfig {
    let reference = metadata.reference_time(TimeAnchor::SessionStart, job_created);
    MetadataConfig {
        artist: config
            .artist
            .as_ref()
            .map(|value| expand_text_placeholders(value, metadata, reference)),
        title: config
            .title
            .as_ref()
            .map(|value| expand_text_placeholders(value, metadata, reference)),
        date: config
            .date
            .as_ref()
            .map(|value| expand_text_placeholders(value, metadata, reference)),
        album: config
            .album
            .as_ref()
            .map(|value| expand_text_placeholders(value, metadata, reference)),
        comment: config
            .comment
            .as_ref()
            .map(|value| expand_text_placeholders(value, metadata, reference)),
        custom: config
            .custom
            .iter()
            .map(|(key, value)| {
                (
                    key.clone(),
                    expand_text_placeholders(value, metadata, reference),
                )
            })
            .collect(),
        output_path: config.output_path.clone(),
        overwrite: config.overwrite,
        remove_input_on_success: config.remove_input_on_success,
    }
}

/// Determine the metadata output path.
pub(crate) fn metadata_output_path(
    config: &MetadataConfig,
    input: &str,
    metadata: &TaskMetadata,
    job_created: DateTime<Utc>,
) -> Result<String, ProcessError> {
    if let Some(template) = non_empty_trimmed(config.output_path.as_deref()) {
        let reference = metadata.reference_time(TimeAnchor::SessionStart, job_created);
        let expanded = expand_path_placeholders_for_file(template, metadata, reference, input);
        if expanded == input {
            return Err(ProcessError::InvalidConfig(
                "metadata output path must differ from the input path".into(),
            ));
        }
        return Ok(expanded);
    }
    let extension = Path::new(input)
        .extension()
        .map(|value| value.to_string_lossy().into_owned())
        .unwrap_or_else(|| "mp4".to_owned());
    Ok(sibling_output(input, "_meta", &extension))
}

fn escape_filter_path(value: &str) -> String {
    let option = value.chars().fold(String::new(), |mut escaped, character| {
        if matches!(character, '\\' | '\'' | ':') || character.is_ascii_whitespace() {
            escaped.push('\\');
        }
        escaped.push(character);
        escaped
    });
    option
        .chars()
        .fold(String::new(), |mut escaped, character| {
            if matches!(character, '\\' | '\'' | '[' | ']' | ',' | ';')
                || character.is_ascii_whitespace()
            {
                escaped.push('\\');
            }
            escaped.push(character);
            escaped
        })
}

pub(crate) fn make_subtitles_filter(ass_path: &str, fonts_dir: Option<&str>) -> String {
    let filename = escape_filter_path(ass_path);
    match non_empty_trimmed(fonts_dir) {
        Some(fonts_dir) => format!(
            "subtitles=filename={}:fontsdir={}",
            filename,
            escape_filter_path(fonts_dir)
        ),
        None => format!("subtitles=filename={filename}"),
    }
}

/// Build FFmpeg arguments for burning an ASS subtitle into a video.
pub(crate) fn build_ass_burnin_args(
    config: &AssBurninConfig,
    video: &str,
    ass: &str,
    output: &str,
) -> Vec<String> {
    let codec = config.video_codec.ffmpeg_name();
    let hw_plan = plan_hw_pipeline(
        codec,
        config.hwaccel,
        config.hwaccel_device.as_deref(),
        false,
        true,
        &[],
    );
    let subtitles = make_subtitles_filter(ass, config.fonts_dir.as_deref());
    let filter = hw_plan
        .compose_video_filter(vec![subtitles], None)
        .unwrap_or_default();
    let mut args = Vec::with_capacity(32);
    shared_input_progress_prefix(&mut args, config.overwrite);
    args.extend(hw_plan.input_args);
    push_pair(&mut args, "-i", video);
    if !filter.is_empty() {
        push_pair(&mut args, "-vf", filter);
    }
    push_pair(&mut args, "-c:v", codec);
    let video_bitrate = non_empty_trimmed(config.video_bitrate.as_deref());
    if let Some(bitrate) = video_bitrate {
        push_pair(&mut args, "-b:v", bitrate);
    }
    append_quality_args(&mut args, codec, config.crf, video_bitrate.is_some());
    append_preset_args(&mut args, codec, config.preset.as_str());
    match config.audio_codec.ffmpeg_name() {
        Some(name) => push_pair(&mut args, "-c:a", name),
        None => args.push("-an".to_owned()),
    }
    args.extend(config.output_options.iter().cloned());
    args.push(output.to_owned());
    args
}

/// Determine the ASS burn-in output path for a video.
pub(crate) fn ass_burnin_output_path(
    config: &AssBurninConfig,
    video: &str,
) -> Result<String, ProcessError> {
    let path = Path::new(video);
    let extension = non_empty_trimmed(config.output_extension.as_deref())
        .map(|value| value.trim_start_matches('.').to_ascii_lowercase())
        .or_else(|| {
            path.extension()
                .map(|value| value.to_string_lossy().to_ascii_lowercase())
        })
        .unwrap_or_else(|| "mp4".to_owned());
    let candidate = sibling_output(video, "_burnin", &extension);
    if candidate == video {
        return Ok(sibling_output(video, "_burnin2", &extension));
    }
    Ok(candidate)
}

fn ffprobe_args(args: &[&str]) -> Vec<String> {
    args.iter().map(|value| (*value).to_owned()).collect()
}

/// Probe the first video stream resolution with FFprobe.
pub(crate) async fn probe_video_resolution(
    ffprobe_path: &str,
    input: &str,
    context: &ProcessContext,
    redactor: &Redactor,
    max_output_bytes: usize,
) -> Option<(u32, u32)> {
    let args = ffprobe_args(&[
        "-v",
        "error",
        "-select_streams",
        "v:0",
        "-show_entries",
        "stream=width,height",
        "-of",
        "csv=s=x:p=0",
        input,
    ]);
    let output = run_command(
        ffprobe_path,
        &args,
        &[],
        RunOptions {
            context,
            redactor,
            max_output_bytes,
            timeout: Some(Duration::from_secs(10)),
            progress: None,
            logging: StreamLogging {
                log_stdout: false,
                stderr_level: insight_application::workflow::StepLogLevel::Debug,
                line_bytes: 512,
            },
        },
    )
    .await
    .ok()?;
    if !output.success {
        return None;
    }
    let line = output.stdout.lines().next()?.trim();
    let (width, height) = line.split_once('x')?;
    let width = width
        .trim()
        .parse::<u32>()
        .ok()
        .filter(|value| *value > 0)?;
    let height = height
        .trim()
        .parse::<u32>()
        .ok()
        .filter(|value| *value > 0)?;
    Some((width, height))
}

/// Probe media duration in seconds with FFprobe.
pub(crate) async fn probe_duration(
    ffprobe_path: &str,
    input: &str,
    context: &ProcessContext,
    redactor: &Redactor,
    max_output_bytes: usize,
) -> Option<f64> {
    let args = ffprobe_args(&[
        "-v",
        "error",
        "-show_entries",
        "format=duration",
        "-of",
        "default=nw=1:nk=1",
        input,
    ]);
    let output = run_command(
        ffprobe_path,
        &args,
        &[],
        RunOptions {
            context,
            redactor,
            max_output_bytes,
            timeout: Some(Duration::from_secs(10)),
            progress: None,
            logging: StreamLogging {
                log_stdout: false,
                stderr_level: insight_application::workflow::StepLogLevel::Debug,
                line_bytes: 512,
            },
        },
    )
    .await
    .ok()?;
    if !output.success {
        return None;
    }
    output
        .stdout
        .trim()
        .parse::<f64>()
        .ok()
        .filter(|value| value.is_finite() && *value > 0.0)
}

/// Probe the first audio stream codec name; `Ok(None)` when no audio exists.
pub(crate) async fn probe_audio_codec(
    ffprobe_path: &str,
    input: &str,
    context: &ProcessContext,
    redactor: &Redactor,
    max_output_bytes: usize,
) -> Result<Option<String>, ProcessError> {
    let args = ffprobe_args(&[
        "-v",
        "error",
        "-select_streams",
        "a:0",
        "-show_entries",
        "stream=codec_name",
        "-of",
        "default=nw=1:nk=1",
        input,
    ]);
    let output = run_command(
        ffprobe_path,
        &args,
        &[],
        RunOptions {
            context,
            redactor,
            max_output_bytes,
            timeout: Some(Duration::from_secs(10)),
            progress: None,
            logging: StreamLogging {
                log_stdout: false,
                stderr_level: insight_application::workflow::StepLogLevel::Debug,
                line_bytes: 512,
            },
        },
    )
    .await?;
    if !output.success {
        return Ok(None);
    }
    let codec = output.stdout.trim();
    Ok((!codec.is_empty()).then(|| codec.to_owned()))
}

/// Run an FFmpeg command with progress parsing and redacted bounded output.
pub(crate) async fn run_ffmpeg(
    ffmpeg_path: &str,
    args: &[String],
    context: &ProcessContext,
    redactor: &Redactor,
    max_output_bytes: usize,
    progress: Option<FfmpegProgress>,
) -> Result<CommandOutput, ProcessError> {
    run_command(
        ffmpeg_path,
        args,
        &[],
        RunOptions {
            context,
            redactor,
            max_output_bytes,
            timeout: None,
            progress,
            logging: StreamLogging::default(),
        },
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use insight_domain::workflow::{AudioFormat, EncoderPreset, ThumbnailConfig, VideoCodec};

    fn metadata() -> TaskMetadata {
        TaskMetadata {
            streamer_name: Some("Streamer".into()),
            streamer_id: Some("room-1".into()),
            session_title: Some("Title".into()),
            session_start: Some(
                DateTime::parse_from_rfc3339("2026-01-15T12:00:00Z")
                    .unwrap()
                    .with_timezone(&Utc),
            ),
            ..TaskMetadata::default()
        }
    }

    fn created() -> DateTime<Utc> {
        DateTime::parse_from_rfc3339("2026-01-16T00:00:00Z")
            .unwrap()
            .with_timezone(&Utc)
    }

    fn has_pair(args: &[String], first: &str, second: &str) -> bool {
        args.windows(2)
            .any(|window| window[0] == first && window[1] == second)
    }

    #[test]
    fn remux_stream_copy_builds_lossless_mp4_args() {
        let config = RemuxConfig {
            format: Some("mp4".into()),
            ..RemuxConfig::default()
        };
        let args = build_remux_args(&config, "/rec/a.flv", "/rec/a.mp4", &metadata(), created());
        assert_eq!(args[0], "-y");
        assert!(has_pair(&args, "-i", "/rec/a.flv"));
        assert!(has_pair(&args, "-c:v", "copy"));
        assert!(has_pair(&args, "-c:a", "copy"));
        assert!(has_pair(&args, "-f", "mp4"));
        assert!(has_pair(&args, "-movflags", "+faststart"));
        assert_eq!(args.last().map(String::as_str), Some("/rec/a.mp4"));
        assert!(!args.iter().any(|arg| arg == "-vf"));
        assert!(!args.iter().any(|arg| arg == "-crf"));
    }

    #[test]
    fn remux_only_adds_faststart_for_mp4_family() {
        let config = RemuxConfig {
            format: Some("mkv".into()),
            ..RemuxConfig::default()
        };
        let args = build_remux_args(&config, "/rec/a.flv", "/rec/a.mkv", &metadata(), created());
        assert!(!args.iter().any(|arg| arg == "+faststart"));
        assert!(has_pair(&args, "-f", "matroska"));
    }

    #[test]
    fn remux_nvenc_maps_quality_preset_and_hwaccel() {
        let config = RemuxConfig {
            video_codec: VideoCodec::H264Nvenc,
            hwaccel: HardwareAcceleration::Nvenc,
            crf: Some(23),
            preset: Some(EncoderPreset::Hq),
            resolution: Some("1280x720".into()),
            ..RemuxConfig::default()
        };
        let args = build_remux_args(&config, "/rec/a.flv", "/rec/a.mp4", &metadata(), created());
        assert!(has_pair(&args, "-hwaccel", "cuda"));
        assert!(has_pair(&args, "-hwaccel_output_format", "cuda"));
        assert!(has_pair(&args, "-c:v", "h264_nvenc"));
        assert!(has_pair(&args, "-rc", "vbr"));
        assert!(has_pair(&args, "-cq", "23"));
        assert!(has_pair(&args, "-preset", "p7"));
        assert!(has_pair(&args, "-tune", "hq"));
        assert!(has_pair(&args, "-vf", "scale_cuda=1280:720"));
    }

    #[test]
    fn remux_vaapi_uploads_frames_after_cpu_filters() {
        let config = RemuxConfig {
            video_codec: VideoCodec::H264Vaapi,
            hwaccel: HardwareAcceleration::Vaapi,
            crf: Some(24),
            fps: Some(30.0),
            resolution: Some("1920x1080".into()),
            ..RemuxConfig::default()
        };
        let args = build_remux_args(&config, "/rec/a.flv", "/rec/a.mp4", &metadata(), created());
        assert!(has_pair(&args, "-vaapi_device", DEFAULT_VAAPI_DEVICE));
        assert!(has_pair(&args, "-qp", "24"));
        assert!(args.windows(2).any(|w| {
            w[0] == "-vf" && w[1] == "fps=30,format=nv12|vaapi,hwupload,scale_vaapi=1920:1080"
        }));
    }

    #[test]
    fn remux_videotoolbox_uses_quality_and_skips_bitrate_conflict() {
        let config = RemuxConfig {
            video_codec: VideoCodec::H264Videotoolbox,
            hwaccel: HardwareAcceleration::VideoToolbox,
            crf: Some(65),
            ..RemuxConfig::default()
        };
        let args = build_remux_args(&config, "/rec/a.flv", "/rec/a.mp4", &metadata(), created());
        assert!(has_pair(&args, "-q:v", "65"));
        assert!(has_pair(&args, "-c:v", "h264_videotoolbox"));

        let with_bitrate = RemuxConfig {
            video_bitrate: Some("4M".into()),
            ..config
        };
        let args = build_remux_args(
            &with_bitrate,
            "/rec/a.flv",
            "/rec/a.mp4",
            &metadata(),
            created(),
        );
        assert!(!args.iter().any(|arg| arg == "-q:v"));
        assert!(has_pair(&args, "-b:v", "4M"));
    }

    #[test]
    fn remux_recording_metadata_fills_only_missing_tags() {
        let mut explicit = std::collections::BTreeMap::new();
        explicit.insert("artist".into(), "Custom".into());
        let config = RemuxConfig {
            include_recording_metadata: true,
            metadata: explicit,
            ..RemuxConfig::default()
        };
        let args = build_remux_args(&config, "/rec/a.flv", "/rec/a.mp4", &metadata(), created());
        assert!(has_pair(&args, "-metadata", "artist=Custom"));
        assert!(has_pair(&args, "-metadata", "title=Title"));
        assert!(has_pair(&args, "-metadata", "date=2026-01-15"));
    }

    #[test]
    fn remux_output_path_avoids_overwriting_input() {
        let config = RemuxConfig::default();
        assert_eq!(
            remux_output_path(&config, "/rec/a.flv", &metadata(), created()).unwrap(),
            "/rec/a_remux.flv"
        );
        let mp4 = RemuxConfig {
            format: Some("mp4".into()),
            ..RemuxConfig::default()
        };
        assert_eq!(
            remux_output_path(&mp4, "/rec/a.flv", &metadata(), created()).unwrap(),
            "/rec/a.mp4"
        );
        let same = RemuxConfig {
            output_path: Some("/rec/a.flv".into()),
            ..RemuxConfig::default()
        };
        assert!(remux_output_path(&same, "/rec/a.flv", &metadata(), created()).is_err());
    }

    #[test]
    fn merge_builds_concat_args_and_manifest() {
        let config = MergeConfig {
            format: Some("mp4".into()),
            ..MergeConfig::default()
        };
        let line = concat_list_line("/rec/it's a.flv").unwrap();
        assert_eq!(line, "file '/rec/it'\\''s a.flv'\n");
        assert!(concat_list_line("/rec/bad\nfile").is_err());
        let manifest = build_concat_manifest(&["/rec/a.flv".into(), "/rec/b.flv".into()]).unwrap();
        assert_eq!(manifest, "file '/rec/a.flv'\nfile '/rec/b.flv'\n");

        let args = build_merge_args(&config, "/rec/list.txt", "/rec/out.mp4", "mp4");
        assert!(has_pair(&args, "-f", "concat"));
        assert!(has_pair(&args, "-safe", "0"));
        assert!(has_pair(&args, "-i", "/rec/list.txt"));
        assert!(has_pair(&args, "-c", "copy"));
        assert!(has_pair(&args, "-movflags", "+faststart"));
        assert!(has_pair(&args, "-f", "mp4"));
    }

    #[test]
    fn merge_output_path_uses_configured_template() {
        let config = MergeConfig {
            output_path: Some("/archive/{streamer}/%Y%m%d_merged.mp4".into()),
            ..MergeConfig::default()
        };
        let path = merge_output_path(
            &config,
            &["/rec/a.flv".into(), "/rec/b.flv".into()],
            &metadata(),
            created(),
        )
        .unwrap();
        assert_eq!(path, "/archive/Streamer/20260115_merged.mp4");
        let collision = MergeConfig {
            output_path: Some("/rec/a.flv".into()),
            ..MergeConfig::default()
        };
        assert!(
            merge_output_path(
                &collision,
                &["/rec/a.flv".into(), "/rec/b.flv".into()],
                &metadata(),
                created()
            )
            .is_err()
        );
    }

    #[test]
    fn thumbnail_args_scale_or_pad_even_dimensions() {
        let config = ThumbnailConfig::default();
        let args = build_thumbnail_args(&config, "/rec/a.flv", "/rec/a.jpg", 10.0);
        assert!(has_pair(&args, "-ss", "10.00"));
        assert!(has_pair(&args, "-i", "/rec/a.flv"));
        assert!(has_pair(&args, "-vf", "scale=320:-2"));
        assert!(has_pair(&args, "-vframes", "1"));
        assert_eq!(thumbnail_output_path(&config, "/rec/a.flv"), "/rec/a.jpg");

        let native = ThumbnailConfig {
            preserve_resolution: true,
            filename_suffix: Some("_30s".into()),
            ..ThumbnailConfig::default()
        };
        let args = build_thumbnail_args(&native, "/rec/a.flv", "/rec/a_30s.jpg", 0.0);
        assert!(has_pair(&args, "-vf", "pad=ceil(iw/2)*2:ceil(ih/2)*2"));
        assert_eq!(
            thumbnail_output_path(&native, "/rec/a.flv"),
            "/rec/a_30s.jpg"
        );
    }

    #[test]
    fn audio_extract_args_choose_copy_or_format() {
        let copy = AudioExtractConfig::default();
        let args = build_audio_extract_args(&copy, "/rec/a.flv", "/rec/a.mka");
        assert!(has_pair(&args, "-c:a", "copy"));
        assert!(args.contains(&"-vn".to_owned()));

        let mp3 = AudioExtractConfig {
            format: Some(AudioFormat::Mp3),
            bitrate: Some("192k".into()),
            sample_rate: Some(44_100),
            channels: Some(2),
            ..AudioExtractConfig::default()
        };
        let args = build_audio_extract_args(&mp3, "/rec/a.flv", "/rec/a_audio.mp3");
        assert!(has_pair(&args, "-c:a", "libmp3lame"));
        assert!(has_pair(&args, "-b:a", "192k"));
        assert!(has_pair(&args, "-ar", "44100"));
        assert!(has_pair(&args, "-ac", "2"));
        assert_eq!(
            audio_extract_output_path(&mp3, "/rec/a.flv", Some("aac"), &metadata(), created())
                .unwrap(),
            "/rec/a_audio.mp3"
        );
        let copied = AudioExtractConfig::default();
        assert_eq!(
            audio_extract_output_path(&copied, "/rec/a.flv", Some("aac"), &metadata(), created())
                .unwrap(),
            "/rec/a_audio.m4a"
        );
    }

    #[test]
    fn metadata_args_include_tags_custom_fields_and_faststart() {
        let mut custom = std::collections::BTreeMap::new();
        custom.insert("genre".into(), "Gaming".into());
        let config = MetadataConfig {
            artist: Some("A".into()),
            title: Some("T".into()),
            date: Some("2026-01-15".into()),
            custom,
            ..MetadataConfig::default()
        };
        let args = build_metadata_args(&config, "/rec/a.mp4", "/rec/a_meta.mp4");
        assert!(has_pair(&args, "-c", "copy"));
        assert!(has_pair(&args, "-metadata", "artist=A"));
        assert!(has_pair(&args, "-metadata", "title=T"));
        assert!(has_pair(&args, "-metadata", "genre=Gaming"));
        assert!(has_pair(&args, "-movflags", "+faststart"));
        assert_eq!(
            metadata_output_path(
                &MetadataConfig::default(),
                "/rec/a.mkv",
                &metadata(),
                created()
            )
            .unwrap(),
            "/rec/a_meta.mkv"
        );
    }

    #[test]
    fn metadata_tags_expand_placeholders_with_session_start() {
        let config = MetadataConfig {
            artist: Some("{streamer}".into()),
            date: Some("%Y-%m-%d".into()),
            ..MetadataConfig::default()
        };
        let expanded = expand_metadata_tags(&config, &metadata(), created());
        assert_eq!(expanded.artist.as_deref(), Some("Streamer"));
        assert_eq!(expanded.date.as_deref(), Some("2026-01-15"));
    }

    #[test]
    fn ass_burnin_escapes_subtitle_paths_and_uses_encoder() {
        let config = AssBurninConfig::default();
        let args = build_ass_burnin_args(
            &config,
            "/rec/a.mp4",
            "/rec/a: it's.ass",
            "/rec/a_burnin.mp4",
        );
        assert!(has_pair(&args, "-c:v", "libx264"));
        assert!(has_pair(&args, "-c:a", "copy"));
        assert!(has_pair(&args, "-crf", "23"));
        assert!(has_pair(&args, "-preset", "veryfast"));
        let filter = args
            .windows(2)
            .find(|window| window[0] == "-vf")
            .map(|window| window[1].as_str())
            .unwrap();
        assert!(filter.starts_with("subtitles=filename="));
        assert!(filter.contains("\\:"));
        assert_eq!(
            ass_burnin_output_path(&config, "/rec/a.mp4").unwrap(),
            "/rec/a_burnin.mp4"
        );
    }

    #[test]
    fn hw_plan_vulkan_initializes_device_and_cpu_filters_upload() {
        let plan = plan_hw_pipeline(
            "hevc_vulkan",
            HardwareAcceleration::Vulkan,
            Some("1"),
            false,
            true,
            &[],
        );
        assert!(has_pair(&plan.input_args, "-init_hw_device", "vulkan=vk:1"));
        assert!(has_pair(&plan.input_args, "-filter_hw_device", "vk"));
        let filter = plan
            .compose_video_filter(vec!["subtitles=filename=a.ass".into()], None)
            .unwrap();
        assert_eq!(
            filter,
            "subtitles=filename=a.ass,format=nv12|vulkan,hwupload"
        );
    }
}
