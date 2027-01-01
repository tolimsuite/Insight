//! Danmaku XML to ASS subtitle conversion backed by `danmaku-lib`.

use std::path::Path;
use std::time::Duration;

use insight_application::workflow::{ProcessContext, ProcessError};
use insight_domain::workflow::{DanmakuResolutionMode, DanmakuToAssConfig, FileKind};

use super::ffmpeg::probe_video_resolution;
use super::paths::sibling_output;
use super::redact::Redactor;

/// Build a validated `danmaku` configuration for a canvas size.
pub(crate) fn build_danmaku_config(
    config: &DanmakuToAssConfig,
    width: u32,
    height: u32,
) -> Result<danmaku_lib::Config, ProcessError> {
    let mut built = danmaku_lib::Config::default();
    built.canvas.resolution = danmaku_lib::Resolution::new(width, height);
    if let Some(value) = config.display_area {
        built.canvas.display_area = value;
    }
    if let Some(value) = config.scroll_area {
        built.canvas.scroll_area = value;
    }
    if let Some(value) = config.top_margin {
        built.canvas.top_margin = value;
    }
    if let Some(value) = config.bottom_margin {
        built.canvas.bottom_margin = value;
    }
    if let Some(value) = config
        .font_name
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty())
    {
        built.typography.font_name = value.to_owned();
    }
    if let Some(value) = config.font_size {
        built.typography.font_size = value;
    }
    if let Some(value) = config.bold {
        built.typography.bold = value;
    }
    if let Some(value) = config.opacity {
        built.typography.opacity = value;
    }
    if let Some(value) = config.outline {
        built.typography.outline = value;
    }
    if let Some(value) = config.shadow {
        built.typography.shadow = value;
    }
    if let Some(value) = config.scroll_time {
        built.scroll.scroll_time = positive_duration(value, "scroll_time")?;
    }
    if let Some(value) = config.fix_time {
        built.scroll.fix_time = positive_duration(value, "fix_time")?;
    }
    if let Some(value) = config
        .scroll_speed
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty())
    {
        built.scroll.speed_mode = value.parse().map_err(|error: danmaku_lib::Error| {
            ProcessError::InvalidConfig(format!("scroll_speed: {error}"))
        })?;
    }
    if let Some(value) = config.density {
        built.scroll.density = danmaku_lib::DensityMode::from_legacy_int(value)
            .map_err(|error| ProcessError::InvalidConfig(format!("density: {error}")))?;
    }
    if let Some(value) = config.line_spacing {
        built.scroll.line_spacing = value;
    }
    if let Some(value) = config.show_usernames {
        built.scroll.show_usernames = value;
    }
    if let Some(value) = config
        .width_mode
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty())
    {
        built.scroll.width_mode = value.parse().map_err(|error: danmaku_lib::Error| {
            ProcessError::InvalidConfig(format!("width_mode: {error}"))
        })?;
    }
    if let Some(value) = config.show_msgbox {
        built.msgbox.enabled = value;
    }
    if let Some(value) = config.msgbox_font_size {
        built.msgbox.font_size = value;
    }
    if let Some(value) = config.msgbox_duration {
        built.msgbox.duration_override = Some(positive_duration(value, "msgbox_duration")?);
    }
    if let Some(value) = config.gift_min_price {
        built.msgbox.gift_min_price = value;
    }
    if let Some(value) = config.save_blocked {
        built.output.save_blocked = value;
    }
    let mut block_rules = danmaku_lib::BlockRules::empty();
    for mode in &config.block_modes {
        let parsed: danmaku_lib::BlockRules = mode
            .parse()
            .map_err(|error: danmaku_lib::Error| ProcessError::InvalidConfig(error.to_string()))?;
        block_rules |= parsed;
    }
    built.filter.block_rules = block_rules;
    let mut stat_flags = danmaku_lib::StatFlags::empty();
    for mode in &config.stat_modes {
        let parsed: danmaku_lib::StatFlags = mode
            .parse()
            .map_err(|error: danmaku_lib::Error| ProcessError::InvalidConfig(error.to_string()))?;
        stat_flags |= parsed;
    }
    built.output.stat_mode = stat_flags;
    built
        .validate()
        .map_err(|error| ProcessError::InvalidConfig(format!("danmaku config: {error}")))?;
    Ok(built)
}

fn positive_duration(seconds: f64, name: &str) -> Result<Duration, ProcessError> {
    if !seconds.is_finite() || seconds <= 0.0 {
        return Err(ProcessError::InvalidConfig(format!(
            "{name} must be > 0.0, got {seconds}"
        )));
    }
    Duration::try_from_secs_f64(seconds)
        .map_err(|_| ProcessError::InvalidConfig(format!("{name} is out of range: {seconds}")))
}

fn matches_video_stem(video_path: &str, xml_path: &str) -> bool {
    if FileKind::of_path(video_path) != FileKind::Video {
        return false;
    }
    let xml_stem = Path::new(xml_path)
        .file_stem()
        .map(|value| value.to_string_lossy().into_owned())
        .unwrap_or_default();
    let video_stem = Path::new(video_path)
        .file_stem()
        .map(|value| value.to_string_lossy().into_owned())
        .unwrap_or_default();
    video_stem == xml_stem
        || video_stem.starts_with(&format!("{xml_stem}_"))
        || video_stem.starts_with(&format!("{xml_stem}."))
}

/// Resolve the ASS canvas size for an XML input.
pub(crate) async fn resolve_canvas(
    config: &DanmakuToAssConfig,
    xml_input: &str,
    all_inputs: &[String],
    ffprobe_path: &str,
    context: &ProcessContext,
    redactor: &Redactor,
    max_output_bytes: usize,
) -> (u32, u32) {
    let fallback = (config.width.unwrap_or(1920), config.height.unwrap_or(1080));
    match config.effective_resolution_mode() {
        DanmakuResolutionMode::Fixed => fallback,
        mode => {
            let paired_video = all_inputs
                .iter()
                .find(|path| matches_video_stem(path, xml_input));
            let Some(video) = paired_video else {
                context.debug(format!(
                    "No paired video found for {xml_input}; using fallback canvas {}x{}",
                    fallback.0, fallback.1
                ));
                return fallback;
            };
            let Some((width, height)) =
                probe_video_resolution(ffprobe_path, video, context, redactor, max_output_bytes)
                    .await
            else {
                context.warn(format!(
                    "Could not probe resolution of {video}; using fallback canvas {}x{}",
                    fallback.0, fallback.1
                ));
                return fallback;
            };
            match mode {
                DanmakuResolutionMode::MatchVideo => (width, height),
                DanmakuResolutionMode::MatchAspect => {
                    if width >= height {
                        (1920, 1080)
                    } else {
                        (1080, 1920)
                    }
                }
                DanmakuResolutionMode::Fixed => fallback,
            }
        }
    }
}

/// Convert one danmaku XML file into an ASS file.
pub(crate) async fn convert_one(
    config: &DanmakuToAssConfig,
    canvas: (u32, u32),
    input: &str,
    output: &str,
    overwrite: bool,
    context: &ProcessContext,
) -> Result<(), ProcessError> {
    if context.is_cancelled() {
        return Err(ProcessError::Cancelled);
    }
    let danmaku_config = build_danmaku_config(config, canvas.0, canvas.1)?;
    let input_owned = input.to_owned();
    let output_owned = output.to_owned();
    let converted = tokio::task::spawn_blocking(move || {
        let converter = danmaku_lib::Converter::new(danmaku_config)
            .map_err(|error| ProcessError::InvalidConfig(format!("danmaku config: {error}")))?;
        let options = danmaku_lib::WriteOptions {
            overwrite,
            ..danmaku_lib::WriteOptions::default()
        };
        converter
            .convert_files(
                &[danmaku_lib::InputFile::new(&input_owned)],
                &output_owned,
                options,
            )
            .map_err(|error| {
                ProcessError::Failed(format!(
                    "danmaku conversion failed for {input_owned}: {error}"
                ))
            })
    })
    .await
    .map_err(|error| ProcessError::Failed(format!("danmaku conversion task failed: {error}")))??;
    context.info(format!(
        "Converted {} -> {} ({} active, {} msgbox, {} emitted)",
        input,
        output,
        converted.stats.active_danmaku,
        converted.stats.msgbox_rendered,
        converted.stats.emitted_records
    ));
    Ok(())
}

pub(crate) fn default_ass_output(input: &str) -> String {
    sibling_output(input, "", "ass")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config() -> DanmakuToAssConfig {
        DanmakuToAssConfig::default()
    }

    #[test]
    fn builds_danmaku_config_with_canvas_and_styles() {
        let domain = DanmakuToAssConfig {
            font_name: Some("Noto Sans CJK".into()),
            font_size: Some(40),
            bold: Some(true),
            opacity: Some(200),
            outline: Some(1.5),
            shadow: Some(0.0),
            scroll_time: Some(10.0),
            fix_time: Some(4.0),
            density: Some(-1),
            block_modes: vec!["R2L".into(), "REPEAT".into()],
            stat_modes: vec!["table".into()],
            ..DanmakuToAssConfig::default()
        };
        let built = build_danmaku_config(&domain, 1080, 1920).unwrap();
        assert_eq!(
            built.canvas.resolution,
            danmaku_lib::Resolution::new(1080, 1920)
        );
        assert_eq!(built.typography.font_name, "Noto Sans CJK");
        assert_eq!(built.typography.font_size, 40);
        assert!(built.typography.bold);
        assert_eq!(built.typography.opacity, 200);
        assert_eq!(built.scroll.scroll_time, Duration::from_secs(10));
        assert_eq!(built.scroll.density, danmaku_lib::DensityMode::NoOverlap);
        assert!(
            built
                .filter
                .block_rules
                .contains(danmaku_lib::BlockRules::REPEAT)
        );
        assert!(
            built
                .output
                .stat_mode
                .contains(danmaku_lib::StatFlags::TABLE)
        );
    }

    #[test]
    fn invalid_density_and_block_modes_are_rejected() {
        let bad_density = DanmakuToAssConfig {
            density: Some(-2),
            ..config()
        };
        assert!(build_danmaku_config(&bad_density, 1920, 1080).is_err());
        let bad_mode = DanmakuToAssConfig {
            block_modes: vec!["bogus".into()],
            ..config()
        };
        assert!(build_danmaku_config(&bad_mode, 1920, 1080).is_err());
    }

    #[test]
    fn default_resolution_mode_is_fixed_when_dimensions_are_set() {
        let fixed = DanmakuToAssConfig {
            width: Some(1280),
            height: Some(720),
            ..DanmakuToAssConfig::default()
        };
        assert_eq!(
            fixed.effective_resolution_mode(),
            DanmakuResolutionMode::Fixed
        );
        assert_eq!(
            config().effective_resolution_mode(),
            DanmakuResolutionMode::MatchAspect
        );
    }

    #[test]
    fn video_stems_match_rendered_variants() {
        assert!(matches_video_stem("/rec/part.flv", "/rec/part.xml"));
        assert!(matches_video_stem("/rec/part_remux.mp4", "/rec/part.xml"));
        assert!(!matches_video_stem("/rec/other.flv", "/rec/part.xml"));
        assert!(!matches_video_stem("/rec/part.xml", "/rec/part.xml"));
    }

    #[test]
    fn ass_output_path_replaces_xml_extension() {
        assert_eq!(default_ass_output("/rec/part.xml"), "/rec/part.ass");
    }
}
