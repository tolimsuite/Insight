//! Path placeholder expansion, filename sanitization, and template helpers.

use std::borrow::Cow;
use std::path::Path;

use chrono::{DateTime, Datelike, Timelike, Utc};

use insight_domain::workflow::TaskMetadata;

const MAX_SANITIZED_LENGTH: usize = 180;

/// Replace `{name}` placeholders in a single pass; values are never rescanned.
pub(crate) fn fill_tokens<'a>(
    template: &str,
    resolve: impl Fn(&str) -> Option<Cow<'a, str>>,
) -> String {
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(open) = rest.find('{') {
        out.push_str(&rest[..open]);
        let after_open = &rest[open + 1..];
        match after_open.find('}').and_then(|close| {
            let name = &after_open[..close];
            Some((close, resolve(name)?))
        }) {
            Some((close, replacement)) => {
                out.push_str(&replacement);
                rest = &after_open[close + 1..];
            }
            None => {
                out.push('{');
                rest = after_open;
            }
        }
    }
    out.push_str(rest);
    out
}

/// Expand `%Y`, `%m`, `%d`, `%H`, `%M`, `%S`, `%t` and `%%` time tokens in UTC.
pub(crate) fn expand_time_tokens(template: &str, reference: DateTime<Utc>) -> String {
    let mut out = String::with_capacity(template.len());
    let mut chars = template.chars().peekable();
    while let Some(character) = chars.next() {
        if character != '%' {
            out.push(character);
            continue;
        }
        match chars.peek().copied() {
            Some('%') => {
                chars.next();
                out.push('%');
            }
            Some('Y') => {
                chars.next();
                out.push_str(&format!("{:04}", reference.year()));
            }
            Some('m') => {
                chars.next();
                out.push_str(&format!("{:02}", reference.month()));
            }
            Some('d') => {
                chars.next();
                out.push_str(&format!("{:02}", reference.day()));
            }
            Some('H') => {
                chars.next();
                out.push_str(&format!("{:02}", reference.hour()));
            }
            Some('M') => {
                chars.next();
                out.push_str(&format!("{:02}", reference.minute()));
            }
            Some('S') => {
                chars.next();
                out.push_str(&format!("{:02}", reference.second()));
            }
            Some('t') => {
                chars.next();
                out.push_str(&reference.timestamp().to_string());
            }
            Some(other) => {
                chars.next();
                out.push('%');
                out.push(other);
            }
            None => out.push('%'),
        }
    }
    out
}

/// Remove path separators and characters unsafe in a filename component.
pub(crate) fn sanitize_filename_component(value: &str) -> String {
    let mut sanitized = String::with_capacity(value.len());
    for character in value.chars() {
        if character.is_control()
            || matches!(
                character,
                '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|'
            )
        {
            sanitized.push('_');
        } else {
            sanitized.push(character);
        }
    }
    let trimmed = sanitized.trim().trim_matches('.').trim();
    let mut result: String = trimmed.chars().take(MAX_SANITIZED_LENGTH).collect();
    if result.is_empty() {
        result.push('_');
    }
    result
}

fn sanitized<'a>(value: Option<&'a str>, fallback: &'a str) -> Cow<'a, str> {
    match value.filter(|value| !value.trim().is_empty()) {
        Some(value) => Cow::Owned(sanitize_filename_component(value)),
        None => Cow::Borrowed(fallback),
    }
}

/// Expand placeholders for a file-system path, sanitizing inserted values and
/// expanding time tokens with `reference`.
pub(crate) fn expand_path_placeholders(
    template: &str,
    metadata: &TaskMetadata,
    reference: DateTime<Utc>,
) -> String {
    let expanded_time = expand_time_tokens(template, reference);
    let streamer_id = metadata.streamer_id.as_deref().unwrap_or("");
    let streamer_fallback = if streamer_id.is_empty() {
        "_"
    } else {
        streamer_id
    };
    let streamer = sanitized(metadata.streamer_name.as_deref(), streamer_fallback);
    let title = sanitized(metadata.session_title.as_deref(), "");
    let platform = sanitized(metadata.platform.as_deref(), "");
    let streamer_id_safe = sanitize_filename_component(streamer_id);
    let session_id_safe = sanitize_filename_component(metadata.session_id.as_deref().unwrap_or(""));
    fill_tokens(&expanded_time, |name| match name {
        "streamer" => Some(streamer.clone()),
        "title" => Some(title.clone()),
        "platform" => Some(platform.clone()),
        "streamer_id" => Some(Cow::Owned(streamer_id_safe.clone())),
        "session_id" => Some(Cow::Owned(session_id_safe.clone())),
        _ => None,
    })
}

/// Expand path placeholders plus `{filename}`, `{stem}`, and `{ext}` for `input`.
pub(crate) fn expand_path_placeholders_for_file(
    template: &str,
    metadata: &TaskMetadata,
    reference: DateTime<Utc>,
    input: &str,
) -> String {
    let expanded_time = expand_time_tokens(template, reference);
    let streamer_id = metadata.streamer_id.as_deref().unwrap_or("");
    let streamer_fallback = if streamer_id.is_empty() {
        "_"
    } else {
        streamer_id
    };
    let streamer = sanitized(metadata.streamer_name.as_deref(), streamer_fallback);
    let title = sanitized(metadata.session_title.as_deref(), "");
    let platform = sanitized(metadata.platform.as_deref(), "");
    let streamer_id_safe = sanitize_filename_component(streamer_id);
    let session_id_safe = sanitize_filename_component(metadata.session_id.as_deref().unwrap_or(""));
    let (filename, stem, extension) = path_parts(Path::new(input));
    let filename = sanitize_filename_component(&filename);
    let stem = sanitize_filename_component(&stem);
    let extension = sanitize_filename_component(&extension);
    fill_tokens(&expanded_time, |name| match name {
        "streamer" => Some(streamer.clone()),
        "title" => Some(title.clone()),
        "platform" => Some(platform.clone()),
        "streamer_id" => Some(Cow::Owned(streamer_id_safe.clone())),
        "session_id" => Some(Cow::Owned(session_id_safe.clone())),
        "filename" => Some(Cow::Owned(filename.clone())),
        "stem" => Some(Cow::Owned(stem.clone())),
        "ext" => Some(Cow::Owned(extension.clone())),
        _ => None,
    })
}

/// Expand placeholders for text tags (metadata values, link content) without
/// sanitizing inserted values. Time tokens use `reference`.
pub(crate) fn expand_text_placeholders(
    template: &str,
    metadata: &TaskMetadata,
    reference: DateTime<Utc>,
) -> String {
    let expanded_time = expand_time_tokens(template, reference);
    let streamer_id = metadata.streamer_id.as_deref().unwrap_or("");
    let streamer = metadata
        .streamer_name
        .as_deref()
        .filter(|value| !value.is_empty())
        .unwrap_or(streamer_id);
    let title = metadata.session_title.as_deref().unwrap_or("");
    let platform = metadata.platform.as_deref().unwrap_or("");
    fill_tokens(&expanded_time, |name| match name {
        "streamer" => Some(Cow::Borrowed(streamer)),
        "title" => Some(Cow::Borrowed(title)),
        "platform" => Some(Cow::Borrowed(platform)),
        "streamer_id" => Some(Cow::Borrowed(streamer_id)),
        "session_id" => Some(Cow::Borrowed(metadata.session_id.as_deref().unwrap_or(""))),
        _ => None,
    })
}

/// Whether a link template starts with `http://` or `https://`.
pub(crate) fn is_http_link(template: &str) -> bool {
    ["http://", "https://"].iter().any(|scheme| {
        template
            .get(..scheme.len())
            .is_some_and(|start| start.eq_ignore_ascii_case(scheme))
    })
}

/// Percent-encode every byte outside the RFC 3986 unreserved set.
pub(crate) fn percent_encode_value(value: &str) -> String {
    let mut encoded = String::with_capacity(value.len());
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            encoded.push(char::from(byte));
        } else {
            encoded.push_str(&format!("%{byte:02X}"));
        }
    }
    encoded
}

/// File name, stem, and extension of `path`.
pub(crate) fn path_parts(path: &Path) -> (String, String, String) {
    let filename = path
        .file_name()
        .map(|value| value.to_string_lossy().into_owned())
        .unwrap_or_default();
    let stem = path
        .file_stem()
        .map(|value| value.to_string_lossy().into_owned())
        .unwrap_or_default();
    let extension = path
        .extension()
        .map(|value| value.to_string_lossy().into_owned())
        .unwrap_or_default();
    (filename, stem, extension)
}

/// Sibling path `<stem><suffix>.<extension>` next to `input`.
pub(crate) fn sibling_output(input: &str, suffix: &str, extension: &str) -> String {
    let path = Path::new(input);
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty());
    let stem = path
        .file_stem()
        .map(|value| value.to_string_lossy().into_owned())
        .unwrap_or_else(|| "output".to_owned());
    let file_name = format!("{stem}{suffix}.{extension}");
    match parent {
        Some(parent) => parent.join(file_name).to_string_lossy().into_owned(),
        None => file_name,
    }
}

/// Sibling path `<filename><suffix>.<extension>` next to `input`.
pub(crate) fn sibling_with_file_stem(input: &str, suffix: &str, extension: &str) -> String {
    let path = Path::new(input);
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty());
    let filename = path
        .file_name()
        .map(|value| value.to_string_lossy().into_owned())
        .unwrap_or_else(|| "output".to_owned());
    let file_name = format!("{filename}{suffix}.{extension}");
    match parent {
        Some(parent) => parent.join(file_name).to_string_lossy().into_owned(),
        None => file_name,
    }
}

/// Lexically normalized absolute path used for concat manifests.
pub(crate) fn absolute_path(path: &str) -> String {
    match std::path::absolute(Path::new(path)) {
        Ok(absolute) => absolute.to_string_lossy().into_owned(),
        Err(_) => path.to_owned(),
    }
}

/// Strip a Windows verbatim prefix before writing paths into concat lists.
pub(crate) fn strip_windows_verbatim(path: &str) -> &str {
    if cfg!(windows) {
        path.strip_prefix(r"\\?\")
            .filter(|rest| !rest.starts_with(r"UNC\"))
            .unwrap_or(path)
    } else {
        path
    }
}

/// Path extension in lower case without the leading dot.
pub(crate) fn lower_extension(path: &str) -> String {
    Path::new(path)
        .extension()
        .map(|value| value.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn metadata() -> TaskMetadata {
        TaskMetadata {
            streamer_id: Some("room-1".into()),
            streamer_name: Some("主播 A".into()),
            session_id: Some("session-1".into()),
            session_title: Some("Q: 50%".into()),
            platform: Some("douyin".into()),
            ..TaskMetadata::default()
        }
    }

    fn fixed_time() -> DateTime<Utc> {
        DateTime::parse_from_rfc3339("2026-02-03T04:05:06Z")
            .unwrap()
            .with_timezone(&Utc)
    }

    #[test]
    fn path_placeholders_expand_time_and_sanitize_names() {
        let expanded = expand_path_placeholders(
            "/rec/{streamer}/{title}/%Y-%m-%d_%H%M%S_{filename}",
            &metadata(),
            fixed_time(),
        );
        assert_eq!(expanded, "/rec/主播 A/Q_ 50%/2026-02-03_040506_{filename}");
    }

    #[test]
    fn text_placeholders_keep_brace_like_values_literal() {
        let metadata = TaskMetadata {
            streamer_name: Some("{title}".into()),
            session_title: Some("50% %Y".into()),
            ..TaskMetadata::default()
        };
        let expanded = expand_text_placeholders("{streamer} {title} %Y", &metadata, fixed_time());
        assert_eq!(expanded, "{title} 50% %Y 2026");
    }

    #[test]
    fn time_tokens_preserve_unknown_and_escaped_percent() {
        assert_eq!(
            expand_time_tokens("%%Y %Q %t", fixed_time()),
            "%Y %Q 1770091506"
        );
    }

    #[test]
    fn url_values_are_percent_encoded() {
        assert_eq!(
            percent_encode_value("a b#c?d/中"),
            "a%20b%23c%3Fd%2F%E4%B8%AD"
        );
        assert!(is_http_link("HTTPS://example.com/{filename}"));
    }

    #[test]
    fn filename_component_cannot_escape_directory() {
        let sanitized = sanitize_filename_component("../a/b\\c");
        assert!(!sanitized.contains(['/', '\\']));
        assert_eq!(sanitized, "_a_b_c");
        assert_eq!(sanitize_filename_component("..."), "_");
    }

    #[test]
    fn sibling_outputs_keep_parent_directory() {
        assert_eq!(
            sibling_output("/rec/part.flv", "_remux", "mp4"),
            "/rec/part_remux.mp4"
        );
        assert_eq!(
            sibling_output("part.flv", "_thumb", "jpg"),
            "part_thumb.jpg"
        );
        assert_eq!(
            sibling_with_file_stem("/rec/part.xml", "", "zip"),
            "/rec/part.xml.zip"
        );
    }
}
