//! Danmaku XML to ASS subtitle conversion backed by `danmaku-lib`.

use std::time::Duration;

use chrono::{DateTime, Utc};
use danmaku_lib::{
    BlockRules, Config, Converter, DensityMode, InputFormat, OutputFormat, Resolution,
    ScrollSpeedMode,
};
use insight_domain::danmaku::{DanmakuMessage, render_bilibili_xml};
use thiserror::Error;

/// Errors returned while configuring or running ASS conversion.
#[derive(Debug, Error)]
pub enum DanmakuAssError {
    /// One or more conversion parameters are invalid.
    #[error("invalid danmaku ASS configuration: {0}")]
    InvalidConfig(String),
    /// The underlying danmaku converter failed.
    #[error("danmaku conversion failed: {0}")]
    Conversion(#[from] danmaku_lib::Error),
}

/// Scrolling speed policy for ASS output.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DanmakuScrollSpeedMode {
    /// Bilibili-style length-aware scrolling duration.
    #[default]
    BilibiliSmooth,
    /// Constant survival time regardless of text length.
    ConstantDuration,
}

impl From<DanmakuScrollSpeedMode> for ScrollSpeedMode {
    fn from(value: DanmakuScrollSpeedMode) -> Self {
        match value {
            DanmakuScrollSpeedMode::BilibiliSmooth => Self::BilibiliSmooth,
            DanmakuScrollSpeedMode::ConstantDuration => Self::ConstantDuration,
        }
    }
}

/// Canvas resolution selection policy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DanmakuResolutionMode {
    /// Match the source aspect ratio with the short edge at the fallback baseline.
    #[default]
    MatchAspect,
    /// Use the exact source video dimensions.
    MatchVideo,
    /// Use the configured fallback dimensions unchanged.
    Fixed,
}

impl DanmakuResolutionMode {
    /// Stable lowercase identifier.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::MatchAspect => "match_aspect",
            Self::MatchVideo => "match_video",
            Self::Fixed => "fixed",
        }
    }
}

/// Resolved ASS canvas dimensions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct DanmakuCanvasResolution {
    /// Canvas width in pixels.
    pub width: u32,
    /// Canvas height in pixels.
    pub height: u32,
}

impl DanmakuCanvasResolution {
    /// Construct a canvas resolution.
    pub const fn new(width: u32, height: u32) -> Self {
        Self { width, height }
    }
}

impl From<DanmakuCanvasResolution> for (u32, u32) {
    fn from(value: DanmakuCanvasResolution) -> Self {
        (value.width, value.height)
    }
}

/// Resolve a canvas size from source video dimensions and fallback width/height.
pub fn resolve_canvas_resolution(
    mode: DanmakuResolutionMode,
    source_width: u32,
    source_height: u32,
    fallback_width: Option<u32>,
    fallback_height: Option<u32>,
) -> Result<DanmakuCanvasResolution, DanmakuAssError> {
    if source_width == 0 || source_height == 0 {
        return Err(DanmakuAssError::InvalidConfig(format!(
            "source dimensions must be >= 1, got {source_width}x{source_height}"
        )));
    }
    let max_dim = danmaku_lib::MAX_CANVAS_DIM;
    let default = Resolution::default();
    let resolved = match mode {
        DanmakuResolutionMode::Fixed => Resolution::new(
            fallback_width.unwrap_or(default.width).clamp(1, max_dim),
            fallback_height.unwrap_or(default.height).clamp(1, max_dim),
        ),
        DanmakuResolutionMode::MatchVideo => Resolution::new(
            source_width.clamp(1, max_dim),
            source_height.clamp(1, max_dim),
        ),
        DanmakuResolutionMode::MatchAspect => {
            let baseline_short = match (fallback_width, fallback_height) {
                (Some(width), Some(height)) => width.min(height),
                (None, Some(height)) => height,
                (Some(width), None) => width.min(default.height),
                (None, None) => default.height,
            }
            .clamp(1, max_dim);
            if source_width >= source_height {
                let height = baseline_short;
                let scaled_width = (f64::from(height) * f64::from(source_width)
                    / f64::from(source_height))
                .round();
                if scaled_width > f64::from(max_dim) {
                    let clamped_height = (f64::from(max_dim) * f64::from(source_height)
                        / f64::from(source_width))
                    .round()
                    .clamp(1.0, f64::from(max_dim)) as u32;
                    Resolution::new(max_dim, clamped_height)
                } else {
                    Resolution::new(scaled_width.clamp(1.0, f64::from(max_dim)) as u32, height)
                }
            } else {
                let width = baseline_short;
                let scaled_height =
                    (f64::from(width) * f64::from(source_height) / f64::from(source_width)).round();
                if scaled_height > f64::from(max_dim) {
                    let clamped_width = (f64::from(max_dim) * f64::from(source_width)
                        / f64::from(source_height))
                    .round()
                    .clamp(1.0, f64::from(max_dim)) as u32;
                    Resolution::new(clamped_width, max_dim)
                } else {
                    Resolution::new(width, scaled_height.clamp(1.0, f64::from(max_dim)) as u32)
                }
            }
        }
    };
    Ok(DanmakuCanvasResolution::new(
        resolved.width,
        resolved.height,
    ))
}

/// Configurable parameters for ASS danmaku conversion.
#[derive(Debug, Clone, PartialEq)]
pub struct DanmakuAssOptions {
    /// Canvas width in pixels.
    pub width: u32,
    /// Canvas height in pixels.
    pub height: u32,
    /// Font family name written to the ASS stylesheet.
    pub font_name: String,
    /// Baseline font pixel size.
    pub font_size: u32,
    /// Text opacity in `1..=255`.
    pub opacity: u8,
    /// Scrolling traversal duration in seconds.
    pub scroll_time_secs: f64,
    /// Fixed top/bottom danmaku duration in seconds.
    pub fix_time_secs: f64,
    /// Scrolling velocity curve.
    pub scroll_speed: DanmakuScrollSpeedMode,
    /// Legacy density mode: `-1` no overlap, `0` unlimited, `> 0` max active.
    pub density: i32,
    /// Fraction of canvas height used by normal danmaku.
    pub display_area: f64,
    /// Fraction of canvas height used by scrolling danmaku.
    pub scroll_area: f64,
    /// Prefix normal danmaku with sender names.
    pub show_usernames: bool,
    /// Render gift/SuperChat/guard message cards.
    pub show_msgbox: bool,
    /// Minimum gift/SuperChat/guard value in yuan when message boxes are enabled.
    pub gift_min_price: f64,
    /// Block right-to-left scrolling danmaku.
    pub block_r2l: bool,
    /// Block left-to-right scrolling danmaku.
    pub block_l2r: bool,
    /// Block top-fixed danmaku.
    pub block_top: bool,
    /// Block bottom-fixed danmaku.
    pub block_bottom: bool,
    /// Block Mode-7 special danmaku.
    pub block_special: bool,
    /// Block non-white colored normal danmaku.
    pub block_color: bool,
    /// Block duplicate active normal danmaku.
    pub block_repeat: bool,
    /// Blacklist rules (UID, username, keyword, or regex depending on `blacklist_regex`).
    pub blacklist_rules: Vec<String>,
    /// Interpret blacklist rules as regular expressions.
    pub blacklist_regex: bool,
    /// Emit blocked danmaku as ASS comment lines.
    pub save_blocked: bool,
    /// Prepend a UTF-8 BOM to ASS bytes.
    pub write_utf8_bom: bool,
}

impl Default for DanmakuAssOptions {
    fn default() -> Self {
        Self {
            width: 1920,
            height: 1080,
            font_name: "Microsoft YaHei".to_string(),
            font_size: 38,
            opacity: 180,
            scroll_time_secs: 12.0,
            fix_time_secs: 5.0,
            scroll_speed: DanmakuScrollSpeedMode::BilibiliSmooth,
            density: 0,
            display_area: 1.0,
            scroll_area: 1.0,
            show_usernames: false,
            show_msgbox: true,
            gift_min_price: 0.0,
            block_r2l: false,
            block_l2r: false,
            block_top: false,
            block_bottom: false,
            block_special: false,
            block_color: false,
            block_repeat: false,
            blacklist_rules: Vec::new(),
            blacklist_regex: false,
            save_blocked: true,
            write_utf8_bom: false,
        }
    }
}

impl DanmakuAssOptions {
    /// Resolve the canvas size for source video dimensions using this configuration's
    /// `width`/`height` as fallbacks.
    pub fn resolve_for_video(
        &self,
        mode: DanmakuResolutionMode,
        source_width: u32,
        source_height: u32,
    ) -> Result<DanmakuCanvasResolution, DanmakuAssError> {
        resolve_canvas_resolution(
            mode,
            source_width,
            source_height,
            Some(self.width),
            Some(self.height),
        )
    }

    /// Build a validated `danmaku_lib::Config`.
    pub fn to_config(&self) -> Result<Config, DanmakuAssError> {
        let scroll_time = duration_from_secs("scroll_time_secs", self.scroll_time_secs)?;
        let fix_time = duration_from_secs("fix_time_secs", self.fix_time_secs)?;
        let density = DensityMode::from_legacy_int(self.density)?;
        let mut block_rules = BlockRules::empty();
        if self.block_r2l {
            block_rules |= BlockRules::R2L;
        }
        if self.block_l2r {
            block_rules |= BlockRules::L2R;
        }
        if self.block_top {
            block_rules |= BlockRules::TOP;
        }
        if self.block_bottom {
            block_rules |= BlockRules::BOTTOM;
        }
        if self.block_special {
            block_rules |= BlockRules::SPECIAL;
        }
        if self.block_color {
            block_rules |= BlockRules::COLOR;
        }
        if self.block_repeat {
            block_rules |= BlockRules::REPEAT;
        }
        let width = self.width;
        let height = self.height;
        let display_area = self.display_area;
        let scroll_area = self.scroll_area;
        let font_name = self.font_name.clone();
        let font_size = self.font_size;
        let opacity = self.opacity;
        let scroll_speed = self.scroll_speed.into();
        let show_usernames = self.show_usernames;
        let show_msgbox = self.show_msgbox;
        let gift_min_price = self.gift_min_price;
        let blacklist_rules = self.blacklist_rules.clone();
        let blacklist_regex = self.blacklist_regex;
        let save_blocked = self.save_blocked;
        let write_utf8_bom = self.write_utf8_bom;
        let config = Config::builder()
            .canvas(|canvas| {
                canvas.resolution = Resolution::new(width, height);
                canvas.display_area = display_area;
                canvas.scroll_area = scroll_area;
            })
            .typography(|typography| {
                typography.font_name = font_name;
                typography.font_size = font_size;
                typography.opacity = opacity;
            })
            .scroll(|scroll| {
                scroll.scroll_time = scroll_time;
                scroll.fix_time = fix_time;
                scroll.speed_mode = scroll_speed;
                scroll.density = density;
                scroll.show_usernames = show_usernames;
            })
            .msgbox(|msgbox| {
                msgbox.enabled = show_msgbox;
                msgbox.gift_min_price = gift_min_price;
            })
            .filter(|filter| {
                filter.block_rules = block_rules;
                filter.blacklist_rules = blacklist_rules;
                filter.blacklist_regex = blacklist_regex;
            })
            .output(|output| {
                output.save_blocked = save_blocked;
                output.write_utf8_bom = write_utf8_bom;
            })
            .build()?;
        Ok(config)
    }
}

/// Convert Bilibili-compatible XML to an ASS subtitle string.
pub fn convert_xml_to_ass(
    xml: &str,
    options: &DanmakuAssOptions,
) -> Result<String, DanmakuAssError> {
    let config = options.to_config()?;
    let converter = Converter::new(config)?;
    Ok(converter.convert_to_string(xml.as_bytes(), InputFormat::Xml, OutputFormat::Ass)?)
}

/// Convert Bilibili-compatible XML to ASS subtitle bytes.
pub fn convert_xml_to_ass_bytes(
    xml: &str,
    options: &DanmakuAssOptions,
) -> Result<Vec<u8>, DanmakuAssError> {
    let config = options.to_config()?;
    let converter = Converter::new(config)?;
    Ok(converter.convert_to_vec(xml.as_bytes(), InputFormat::Xml, OutputFormat::Ass)?)
}

/// Convert stored messages to an ASS subtitle string relative to `origin`.
pub fn convert_messages_to_ass(
    messages: &[DanmakuMessage],
    origin: DateTime<Utc>,
    options: &DanmakuAssOptions,
) -> Result<String, DanmakuAssError> {
    let xml = render_bilibili_xml(messages, origin);
    convert_xml_to_ass(&xml, options)
}

fn duration_from_secs(field: &str, seconds: f64) -> Result<Duration, DanmakuAssError> {
    if !seconds.is_finite() || seconds <= 0.0 {
        return Err(DanmakuAssError::InvalidConfig(format!(
            "{field} must be a finite positive number, got {seconds}"
        )));
    }
    Duration::try_from_secs_f64(seconds).map_err(|error| {
        DanmakuAssError::InvalidConfig(format!("{field} is out of range: {error}"))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_canvas_dimensions_for_aspect_video_and_fixed_modes() {
        assert_eq!(
            resolve_canvas_resolution(DanmakuResolutionMode::MatchAspect, 1280, 720, None, None)
                .unwrap(),
            DanmakuCanvasResolution::new(1920, 1080)
        );
        assert_eq!(
            resolve_canvas_resolution(
                DanmakuResolutionMode::MatchAspect,
                720,
                1280,
                Some(1080),
                Some(1920)
            )
            .unwrap(),
            DanmakuCanvasResolution::new(1080, 1920)
        );
        assert_eq!(
            resolve_canvas_resolution(DanmakuResolutionMode::MatchVideo, 1280, 720, None, None)
                .unwrap(),
            DanmakuCanvasResolution::new(1280, 720)
        );
        assert_eq!(
            resolve_canvas_resolution(
                DanmakuResolutionMode::Fixed,
                1280,
                720,
                Some(640),
                Some(360)
            )
            .unwrap(),
            DanmakuCanvasResolution::new(640, 360)
        );
        assert!(matches!(
            resolve_canvas_resolution(DanmakuResolutionMode::MatchAspect, 0, 720, None, None),
            Err(DanmakuAssError::InvalidConfig(_))
        ));
    }

    #[test]
    fn converts_tiny_xml_to_ass_with_custom_options() {
        let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<i>
  <d p="1.000,1,25,16777215,1700000001000,0,a1,1" user="Alice">hello {world}</d>
  <sc ts="2.000" user="Bob" price="30" time="10">super chat</sc>
</i>"#;
        let mut options = DanmakuAssOptions {
            width: 1280,
            height: 720,
            font_name: "Arial".to_string(),
            font_size: 32,
            opacity: 200,
            scroll_time_secs: 8.0,
            density: -1,
            block_color: true,
            blacklist_rules: vec!["spam".to_string()],
            ..Default::default()
        };
        let ass = convert_xml_to_ass(xml, &options).unwrap();
        assert!(ass.contains("[Script Info]"));
        assert!(ass.contains("PlayResX: 1280"));
        assert!(ass.contains("PlayResY: 720"));
        assert!(ass.contains("[V4+ Styles]"));
        assert!(ass.contains("[Events]"));
        assert!(ass.contains("Arial"));
        assert!(ass.contains("hello"));
        assert!(ass.contains(r"super\hchat") || ass.contains("super chat"));
        let bytes = convert_xml_to_ass_bytes(xml, &options).unwrap();
        assert_eq!(bytes, ass.as_bytes());

        options.opacity = 0;
        assert!(matches!(
            convert_xml_to_ass(xml, &options),
            Err(DanmakuAssError::Conversion(_))
        ));
        options.opacity = 180;
        options.density = -2;
        assert!(matches!(
            convert_xml_to_ass(xml, &options),
            Err(DanmakuAssError::Conversion(_))
        ));
    }
}
