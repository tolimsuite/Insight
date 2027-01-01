//! Output naming templates with safe path rendering.

use std::collections::BTreeMap;
use std::fmt;

use chrono::{DateTime, Datelike, Timelike, Utc};
use serde::{Deserialize, Serialize};
use thiserror::Error;
use uuid::Uuid;

use super::config::{EngineKind, Protocol};

/// Default output path template using platform, streamer, title and UTC time tokens.
pub const DEFAULT_OUTPUT_TEMPLATE: &str =
    "{platform}/{streamer}/{title}_{year}{month}{day}_{hour}{minute}{second}";

const DEFAULT_SEGMENT_MAX_CHARS: usize = 120;

/// Errors raised while validating or rendering an output naming template.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum TemplateError {
    /// The template is empty or only whitespace.
    #[error("output template must not be empty")]
    EmptyTemplate,
    /// The template starts with a path root.
    #[error("output template must be a relative path")]
    AbsolutePath,
    /// A path segment tries to traverse to a parent directory.
    #[error("output template must not contain parent directory traversal")]
    ParentTraversal,
    /// A path segment is empty.
    #[error("output template contains an empty path segment")]
    EmptySegment,
    /// A path contains a character that is not allowed in a template or rendered path.
    #[error("output template contains an invalid character")]
    InvalidCharacter,
    /// A `{` token was not closed.
    #[error("output template has an unterminated token")]
    UnterminatedToken,
    /// A `{}` token has no name.
    #[error("output template has an empty token")]
    EmptyToken,
    /// A token name is not recognized.
    #[error("unknown output template token `{0}`")]
    UnknownToken(String),
}

/// Fine-grained template rendering options.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct OutputTemplateSettings {
    /// Relative output path template. May contain `/` separators.
    pub template: String,
    /// Replace unsafe filename characters in token values.
    pub sanitize: bool,
    /// Maximum characters kept from one token value in a path segment.
    pub max_segment_chars: usize,
}

impl Default for OutputTemplateSettings {
    fn default() -> Self {
        Self {
            template: DEFAULT_OUTPUT_TEMPLATE.to_string(),
            sanitize: true,
            max_segment_chars: DEFAULT_SEGMENT_MAX_CHARS,
        }
    }
}

impl OutputTemplateSettings {
    /// Validate the template syntax and setting bounds.
    pub fn validate(&self) -> Result<(), TemplateError> {
        if !(8..=255).contains(&self.max_segment_chars) {
            return Err(TemplateError::InvalidCharacter);
        }
        validate_output_template(&self.template)
    }

    /// Render this configured template for a context.
    pub fn render(&self, context: &OutputTemplateContext) -> Result<String, TemplateError> {
        render_output_template_with_options(
            &self.template,
            context,
            self.sanitize,
            self.max_segment_chars,
        )
    }
}

/// Values available to output template tokens.
#[derive(Debug, Clone)]
pub struct OutputTemplateContext {
    /// Reference time for all chrono tokens (UTC).
    pub timestamp: DateTime<Utc>,
    /// Streamer or host name.
    pub streamer: String,
    /// Stream or recording title.
    pub title: String,
    /// Platform identifier, e.g. `douyin`.
    pub platform: String,
    /// Optional monitored room identifier.
    pub room_id: Option<Uuid>,
    /// Optional naming template identifier.
    pub template: Option<String>,
    /// Selected download/recording engine.
    pub engine: Option<EngineKind>,
    /// Resolved stream protocol.
    pub protocol: Option<Protocol>,
    /// Output container extension without a leading dot.
    pub extension: Option<String>,
    /// Zero-based segment or file sequence.
    pub sequence: Option<u32>,
    /// Source URL used to derive the `filename` / `%u` token.
    pub url: Option<String>,
    /// Extra custom token values keyed by lowercase token name.
    pub extra: BTreeMap<String, String>,
}

impl Default for OutputTemplateContext {
    fn default() -> Self {
        Self {
            timestamp: Utc::now(),
            streamer: "unknown".to_string(),
            title: "untitled".to_string(),
            platform: "unknown".to_string(),
            room_id: None,
            template: None,
            engine: None,
            protocol: None,
            extension: None,
            sequence: None,
            url: None,
            extra: BTreeMap::new(),
        }
    }
}

impl OutputTemplateContext {
    /// Create a context with the common naming fields and a fixed timestamp.
    pub fn new(
        streamer: impl Into<String>,
        title: impl Into<String>,
        platform: impl Into<String>,
        timestamp: DateTime<Utc>,
    ) -> Self {
        Self {
            timestamp,
            streamer: streamer.into(),
            title: title.into(),
            platform: platform.into(),
            ..Self::default()
        }
    }

    /// Set the source URL.
    pub fn with_url(mut self, url: impl Into<String>) -> Self {
        self.url = Some(url.into());
        self
    }

    /// Set the output container extension.
    pub fn with_extension(mut self, extension: impl Into<String>) -> Self {
        self.extension = Some(extension.into());
        self
    }

    /// Set the sequence number.
    pub fn with_sequence(mut self, sequence: u32) -> Self {
        self.sequence = Some(sequence);
        self
    }

    /// Set the selected engine.
    pub fn with_engine(mut self, engine: EngineKind) -> Self {
        self.engine = Some(engine);
        self
    }

    /// Set the resolved protocol.
    pub fn with_protocol(mut self, protocol: Protocol) -> Self {
        self.protocol = Some(protocol);
        self
    }
}

/// Render a template with default sanitization and limits.
pub fn render_output_template(
    template: &str,
    context: &OutputTemplateContext,
) -> Result<String, TemplateError> {
    render_output_template_with_options(template, context, true, DEFAULT_SEGMENT_MAX_CHARS)
}

/// Render a template with explicit sanitization and segment length options.
pub fn render_output_template_with_options(
    template: &str,
    context: &OutputTemplateContext,
    sanitize: bool,
    max_segment_chars: usize,
) -> Result<String, TemplateError> {
    validate_output_template(template)?;
    let max_chars = max_segment_chars.clamp(8, 255);
    let mut rendered = String::with_capacity(template.len() * 2);
    let chars: Vec<char> = template.chars().collect();
    let mut index = 0;
    while index < chars.len() {
        match chars[index] {
            '{' => {
                if index + 1 < chars.len() && chars[index + 1] == '{' {
                    rendered.push('{');
                    index += 2;
                    continue;
                }
                let mut end = index + 1;
                while end < chars.len() && chars[end] != '}' {
                    end += 1;
                }
                if end >= chars.len() {
                    return Err(TemplateError::UnterminatedToken);
                }
                let name: String = chars[index + 1..end].iter().collect();
                let value = token_value(name.trim(), context, sanitize, max_chars)
                    .ok_or_else(|| TemplateError::UnknownToken(name.trim().to_string()))?;
                rendered.push_str(&value);
                index = end + 1;
            }
            '}' => {
                if index + 1 < chars.len() && chars[index + 1] == '}' {
                    rendered.push('}');
                    index += 2;
                    continue;
                }
                return Err(TemplateError::InvalidCharacter);
            }
            '%' => {
                if index + 1 >= chars.len() {
                    rendered.push('%');
                    index += 1;
                    continue;
                }
                if chars[index + 1] == '%' {
                    rendered.push('%');
                    index += 2;
                    continue;
                }
                let rest: String = chars[index + 1..].iter().collect();
                if let Some((consumed, value)) =
                    render_percent_token(&rest, context, sanitize, max_chars)
                {
                    rendered.push_str(&value);
                    index += 1 + consumed;
                } else {
                    rendered.push('%');
                    index += 1;
                }
            }
            other => {
                rendered.push(other);
                index += 1;
            }
        }
    }
    validate_rendered_path(&rendered)?;
    Ok(rendered)
}

/// Resolve a rendered relative template below `output_root`.
pub fn render_output_path(
    output_root: &std::path::Path,
    template: &str,
    context: &OutputTemplateContext,
) -> Result<std::path::PathBuf, TemplateError> {
    let relative = render_output_template(template, context)?;
    Ok(output_root.join(relative))
}

/// Validate template syntax before rendering.
pub fn validate_output_template(template: &str) -> Result<(), TemplateError> {
    if template.trim().is_empty() {
        return Err(TemplateError::EmptyTemplate);
    }
    if template.starts_with('/') || template.starts_with('\\') {
        return Err(TemplateError::AbsolutePath);
    }
    if template
        .chars()
        .any(|ch| ch == '\0' || ch.is_control() || ch == '\\')
    {
        return Err(TemplateError::InvalidCharacter);
    }
    let mut literal_segment = String::new();
    let chars: Vec<char> = template.chars().collect();
    let mut index = 0;
    while index < chars.len() {
        match chars[index] {
            '{' => {
                if index + 1 < chars.len() && chars[index + 1] == '{' {
                    literal_segment.push('{');
                    index += 2;
                    continue;
                }
                let mut end = index + 1;
                while end < chars.len() && chars[end] != '}' {
                    end += 1;
                }
                if end >= chars.len() {
                    return Err(TemplateError::UnterminatedToken);
                }
                let name: String = chars[index + 1..end].iter().collect();
                let name = name.trim();
                if name.is_empty() {
                    return Err(TemplateError::EmptyToken);
                }
                if !known_token_names().contains(&name) {
                    return Err(TemplateError::UnknownToken(name.to_string()));
                }
                // Tokens always render a non-empty sanitized segment value.
                literal_segment.push('x');
                index = end + 1;
            }
            '}' => {
                if index + 1 < chars.len() && chars[index + 1] == '}' {
                    literal_segment.push('}');
                    index += 2;
                    continue;
                }
                return Err(TemplateError::InvalidCharacter);
            }
            '/' => {
                validate_literal_segment(&literal_segment)?;
                literal_segment.clear();
                index += 1;
            }
            other => {
                literal_segment.push(other);
                index += 1;
            }
        }
    }
    validate_literal_segment(&literal_segment)?;
    Ok(())
}

fn validate_literal_segment(segment: &str) -> Result<(), TemplateError> {
    if segment.is_empty() {
        return Err(TemplateError::EmptySegment);
    }
    if segment == "." || segment == ".." {
        return Err(TemplateError::ParentTraversal);
    }
    Ok(())
}

fn validate_rendered_path(path: &str) -> Result<(), TemplateError> {
    if path.trim().is_empty() {
        return Err(TemplateError::EmptyTemplate);
    }
    if path.starts_with('/') || path.starts_with('\\') {
        return Err(TemplateError::AbsolutePath);
    }
    if path
        .chars()
        .any(|ch| ch == '\0' || ch.is_control() || ch == '\\')
    {
        return Err(TemplateError::InvalidCharacter);
    }
    for segment in path.split('/') {
        if segment.is_empty() {
            return Err(TemplateError::EmptySegment);
        }
        if segment == "." || segment == ".." {
            return Err(TemplateError::ParentTraversal);
        }
    }
    Ok(())
}

fn known_token_names() -> &'static [&'static str] {
    &[
        "streamer",
        "title",
        "platform",
        "room_id",
        "template",
        "engine",
        "protocol",
        "ext",
        "extension",
        "sequence",
        "index",
        "filename",
        "url_filename",
        "year",
        "month",
        "day",
        "hour",
        "minute",
        "second",
        "timestamp",
        "unix_timestamp",
        "date",
        "time",
        "datetime",
    ]
}

fn token_value(
    name: &str,
    context: &OutputTemplateContext,
    sanitize: bool,
    max_chars: usize,
) -> Option<String> {
    if let Some(value) = context.extra.get(name) {
        return Some(clean_value(value, sanitize, max_chars));
    }
    let timestamp = context.timestamp;
    let value = match name {
        "streamer" => context.streamer.clone(),
        "title" => context.title.clone(),
        "platform" => context.platform.clone(),
        "room_id" => context.room_id.map(|id| id.to_string()).unwrap_or_default(),
        "template" => context.template.clone().unwrap_or_default(),
        "engine" => context
            .engine
            .map(|engine| engine.as_str().to_string())
            .unwrap_or_default(),
        "protocol" => context
            .protocol
            .map(|protocol| protocol.as_str().to_string())
            .unwrap_or_default(),
        "ext" | "extension" => context
            .extension
            .as_deref()
            .map(|ext| ext.trim_start_matches('.').to_string())
            .unwrap_or_default(),
        "sequence" | "index" => format!("{:03}", context.sequence.unwrap_or(0)),
        "filename" | "url_filename" => context
            .url
            .as_deref()
            .and_then(url_filename_stem)
            .unwrap_or_else(|| "stream".to_string()),
        "year" => format!("{:04}", timestamp.year()),
        "month" => format!("{:02}", timestamp.month()),
        "day" => format!("{:02}", timestamp.day()),
        "hour" => format!("{:02}", timestamp.hour()),
        "minute" => format!("{:02}", timestamp.minute()),
        "second" => format!("{:02}", timestamp.second()),
        "timestamp" | "unix_timestamp" => timestamp.timestamp().to_string(),
        "date" => format!(
            "{:04}{:02}{:02}",
            timestamp.year(),
            timestamp.month(),
            timestamp.day()
        ),
        "time" => format!(
            "{:02}{:02}{:02}",
            timestamp.hour(),
            timestamp.minute(),
            timestamp.second()
        ),
        "datetime" => format!(
            "{:04}{:02}{:02}_{:02}{:02}{:02}",
            timestamp.year(),
            timestamp.month(),
            timestamp.day(),
            timestamp.hour(),
            timestamp.minute(),
            timestamp.second()
        ),
        _ => return None,
    };
    Some(clean_value(&value, sanitize, max_chars))
}

fn render_percent_token(
    rest: &str,
    context: &OutputTemplateContext,
    sanitize: bool,
    max_chars: usize,
) -> Option<(usize, String)> {
    // Word tokens first, longest names first so e.g. `%unix_timestamp` wins.
    const WORDS: &[&str] = &[
        "unix_timestamp",
        "streamer",
        "filename",
        "extension",
        "protocol",
        "platform",
        "sequence",
        "datetime",
        "template",
        "timestamp",
        "engine",
        "second",
        "minute",
        "title",
        "month",
        "hour",
        "year",
        "date",
        "time",
        "day",
        "ext",
    ];
    for word in WORDS {
        if let Some(after) = rest.strip_prefix(word) {
            let boundary = after
                .chars()
                .next()
                .is_none_or(|ch| !ch.is_ascii_alphanumeric() && ch != '_');
            if boundary {
                let value = token_value(word, context, sanitize, max_chars)?;
                return Some((word.len(), value));
            }
        }
    }
    let ch = rest.chars().next()?;
    let (context_name, consumed) = match ch {
        'Y' => ("year", 1),
        'm' => ("month", 1),
        'd' => ("day", 1),
        'H' => ("hour", 1),
        'M' => ("minute", 1),
        'S' => ("second", 1),
        'i' => ("sequence", 1),
        'u' => ("filename", 1),
        't' => ("timestamp", 1),
        'e' => ("ext", 1),
        _ => return None,
    };
    let value = token_value(context_name, context, sanitize, max_chars)?;
    Some((consumed, value))
}

/// Sanitize one token value for use as a path segment.
pub fn sanitize_path_segment(value: &str, max_chars: usize) -> String {
    let max_chars = max_chars.clamp(1, 255);
    let mut output = String::with_capacity(value.len().min(max_chars * 4));
    let mut count = 0usize;
    let mut last_was_underscore = false;
    for ch in value.trim().chars() {
        if count >= max_chars {
            break;
        }
        let mapped = if ch.is_control()
            || ch.is_whitespace()
            || matches!(ch, '/' | '\\' | '<' | '>' | ':' | '"' | '|' | '?' | '*')
        {
            '_'
        } else {
            ch
        };
        if mapped == '_' {
            if last_was_underscore {
                continue;
            }
            last_was_underscore = true;
        } else {
            last_was_underscore = false;
        }
        output.push(mapped);
        count += 1;
    }
    let trimmed = output.trim_matches(['.', ' ', '_']);
    if trimmed.is_empty()
        || trimmed == "."
        || trimmed == ".."
        || trimmed.chars().all(|ch| ch == '.')
    {
        "_".to_string()
    } else {
        trimmed.to_string()
    }
}

fn clean_value(value: &str, sanitize: bool, max_chars: usize) -> String {
    if sanitize {
        return sanitize_path_segment(value, max_chars);
    }
    let value = value.trim();
    if value.is_empty() || value == "." || value == ".." {
        "_".to_string()
    } else {
        value.to_string()
    }
}

/// Extract the filename stem from a URL without external URL parsing.
pub fn url_filename_stem(url: &str) -> Option<String> {
    let without_fragment = url.split('#').next().unwrap_or_default();
    let without_query = without_fragment
        .split('?')
        .next()
        .unwrap_or(without_fragment);
    let file_name = without_query
        .trim_end_matches('/')
        .rsplit('/')
        .next()
        .filter(|value| !value.is_empty())
        .unwrap_or("stream");
    let stem = match file_name.rfind('.') {
        Some(index) if index > 0 => &file_name[..index],
        _ => file_name,
    };
    let stem = if stem.is_empty() { "stream" } else { stem };
    let mut limited: String = stem.chars().take(80).collect();
    if limited.is_empty() {
        limited = "stream".to_string();
    }
    Some(limited)
}

impl fmt::Display for OutputTemplateSettings {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.template)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixed_context() -> OutputTemplateContext {
        let timestamp = DateTime::parse_from_rfc3339("2026-12-31T23:59:58Z")
            .unwrap()
            .with_timezone(&Utc);
        OutputTemplateContext::new("alice", "Friday Stream", "douyin", timestamp)
            .with_url("https://cdn.example/live/stream-123.flv?token=secret")
            .with_extension("flv")
            .with_sequence(7)
            .with_engine(EngineKind::Mesio)
            .with_protocol(Protocol::Flv)
    }

    #[test]
    fn renders_named_and_chrono_tokens() {
        let context = fixed_context();
        let rendered = render_output_template(
            "{platform}/{streamer}/{title}_{year}{month}{day}_{hour}{minute}{second}_{sequence}_{ext}_{engine}_{protocol}_{filename}",
            &context,
        )
        .unwrap();
        assert_eq!(
            rendered,
            "douyin/alice/Friday_Stream_20261231_235958_007_flv_mesio_flv_stream-123"
        );
    }

    #[test]
    fn renders_percent_tokens_like_mesio() {
        let context = fixed_context();
        let rendered =
            render_output_template("%platform/%streamer/%u%Y%m%d_%H%M%S_p%i.%e", &context).unwrap();
        assert_eq!(rendered, "douyin/alice/stream-12320261231_235958_p007.flv");
    }

    #[test]
    fn sanitizes_unsafe_values_and_rejects_traversal() {
        let mut context = fixed_context();
        context.streamer = "../evil/name".to_string();
        context.title = "a:b*c?".to_string();
        let rendered = render_output_template("{streamer}/{title}", &context).unwrap();
        assert!(!rendered.contains(".."));
        assert_eq!(rendered, "evil_name/a_b_c");
        assert_eq!(
            validate_output_template("../escape/{title}"),
            Err(TemplateError::ParentTraversal)
        );
        assert_eq!(
            validate_output_template("/absolute/{title}"),
            Err(TemplateError::AbsolutePath)
        );
        assert_eq!(
            validate_output_template("{unknown}"),
            Err(TemplateError::UnknownToken("unknown".to_string()))
        );
        assert_eq!(
            validate_output_template("{title"),
            Err(TemplateError::UnterminatedToken)
        );
        assert_eq!(
            render_output_template("{{literal}}/{title}", &context).unwrap(),
            "{literal}/a_b_c"
        );
    }

    #[test]
    fn rejects_empty_and_renders_paths_below_root() {
        let context = fixed_context();
        assert_eq!(
            validate_output_template("   "),
            Err(TemplateError::EmptyTemplate)
        );
        assert_eq!(
            validate_output_template("a//b"),
            Err(TemplateError::EmptySegment)
        );
        let path = render_output_path(
            std::path::Path::new("/data/downloads"),
            "{platform}/{title}.{ext}",
            &context,
        )
        .unwrap();
        assert_eq!(
            path,
            std::path::PathBuf::from("/data/downloads/douyin/Friday_Stream.flv")
        );
    }

    #[test]
    fn sanitize_segment_preserves_unicode_and_limits_length() {
        assert_eq!(sanitize_path_segment("  hello/世界  ", 40), "hello_世界");
        assert_eq!(sanitize_path_segment("..", 40), "_");
        assert_eq!(sanitize_path_segment("", 40), "_");
        let long = "a".repeat(200);
        assert_eq!(sanitize_path_segment(&long, 20).chars().count(), 20);
    }
}
