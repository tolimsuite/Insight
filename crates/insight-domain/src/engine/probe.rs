//! Protocol detection from URLs, response headers and content prefixes.

use thiserror::Error;

use super::config::Protocol;

/// Inputs used to detect a direct download's protocol.
#[derive(Debug, Clone, Copy, Default)]
pub struct ProtocolProbeInput<'a> {
    /// Explicitly selected protocol; non-`Auto` wins without sniffing.
    pub explicit: Protocol,
    /// Original request URL.
    pub url: &'a str,
    /// Final URL after redirects, when available.
    pub final_url: Option<&'a str>,
    /// Response `Content-Type` header value, when available.
    pub content_type: Option<&'a str>,
    /// Leading response bytes for magic sniffing.
    pub content_prefix: &'a [u8],
}

/// Errors returned when protocol detection cannot identify a stream type.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ProtocolDetectionError {
    /// None of the hints matched a supported protocol.
    #[error("could not detect a supported FLV, HLS or DASH protocol from the URL or response")]
    Unknown,
}

/// Detect a protocol from an explicit selection, magic bytes, content type and URL.
///
/// Precedence is explicit protocol, content magic, content type, then URL hints.
pub fn detect_protocol(input: &ProtocolProbeInput<'_>) -> Result<Protocol, ProtocolDetectionError> {
    if input.explicit.is_explicit() {
        return Ok(input.explicit);
    }
    if let Some(protocol) = detect_protocol_from_magic(input.content_prefix) {
        return Ok(protocol);
    }
    if let Some(content_type) = input.content_type
        && let Some(protocol) = detect_protocol_from_content_type(content_type)
    {
        return Ok(protocol);
    }
    if let Some(url) = input.final_url
        && let Some(protocol) = detect_protocol_from_url(url)
    {
        return Ok(protocol);
    }
    if let Some(protocol) = detect_protocol_from_url(input.url) {
        return Ok(protocol);
    }
    Err(ProtocolDetectionError::Unknown)
}

/// Detect a protocol from a URL's path, query or scheme.
pub fn detect_protocol_from_url(url: &str) -> Option<Protocol> {
    let trimmed = url.trim();
    let lower = trimmed.to_ascii_lowercase();
    let without_fragment = lower.split('#').next().unwrap_or(&lower);
    let (before_query, query) = match without_fragment.split_once('?') {
        Some((path, query)) => (path, Some(query)),
        None => (without_fragment, None),
    };
    let after_scheme = before_query
        .split_once("://")
        .map_or(before_query, |(_, rest)| rest);
    let path_offset = after_scheme.find('/').unwrap_or(after_scheme.len());
    let path = &after_scheme[path_offset..];

    // MPD is checked first because manifest/CDN paths often contain
    // "playlist" or "manifest" text.
    if path.ends_with(".mpd") || path.ends_with(".mpd/") {
        return Some(Protocol::Dash);
    }
    if path.ends_with(".m3u8")
        || path.ends_with(".m3u")
        || path.ends_with(".m3u8/")
        || path.contains("playlist")
    {
        return Some(Protocol::Hls);
    }
    if path.ends_with(".flv") || path.ends_with(".xs") || path.ends_with(".flv/") {
        return Some(Protocol::Flv);
    }
    if let Some(query) = query {
        if query.contains("playlist") || query.contains("manifest") || query.contains("hls") {
            return Some(Protocol::Hls);
        }
        if query.contains("dash") || query.contains(".mpd") || query.contains("mpd") {
            return Some(Protocol::Dash);
        }
        if query.contains("flv") {
            return Some(Protocol::Flv);
        }
    }
    if lower.starts_with("rtmp://") || lower.starts_with("rtmps://") || lower.starts_with("rtsp://")
    {
        return Some(Protocol::Flv);
    }
    None
}

/// Detect a protocol from a `Content-Type` header value.
pub fn detect_protocol_from_content_type(value: &str) -> Option<Protocol> {
    let media_type = value
        .split(';')
        .next()
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase();
    match media_type.as_str() {
        "video/x-flv" | "video/flv" | "application/x-flv" | "application/flv" => {
            Some(Protocol::Flv)
        }
        "application/vnd.apple.mpegurl"
        | "application/x-mpegurl"
        | "application/mpegurl"
        | "audio/mpegurl"
        | "audio/x-mpegurl"
        | "video/mpegurl"
        | "application/vnd.apple.mpegurl;charset=utf-8" => Some(Protocol::Hls),
        "application/dash+xml" | "video/dash+xml" => Some(Protocol::Dash),
        "video/mp2t" => Some(Protocol::Hls),
        _ => None,
    }
}

/// Detect a protocol from leading content bytes.
pub fn detect_protocol_from_magic(prefix: &[u8]) -> Option<Protocol> {
    let trimmed = strip_bom_and_whitespace(prefix);
    if trimmed.starts_with(b"FLV") {
        return Some(Protocol::Flv);
    }
    if trimmed.starts_with(b"#EXTM3U") || trimmed.starts_with(b"#EXTINF") {
        return Some(Protocol::Hls);
    }
    let sample_len = trimmed.len().min(4096);
    let head = &trimmed[..sample_len];
    if contains_ascii_case_insensitive(head, b"<MPD")
        || contains_ascii_case_insensitive(head, b"<mpd")
        || contains_ascii_case_insensitive(head, b":MPD")
    {
        return Some(Protocol::Dash);
    }
    // A gzip-compressed FLV or segment should not be misdetected; leave
    // compressed payloads to Content-Type/URL hints.
    None
}

fn strip_bom_and_whitespace(mut bytes: &[u8]) -> &[u8] {
    if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
        bytes = &bytes[3..];
    }
    while let Some((first, rest)) = bytes.split_first() {
        if first.is_ascii_whitespace() {
            bytes = rest;
        } else {
            break;
        }
    }
    bytes
}

fn contains_ascii_case_insensitive(haystack: &[u8], needle: &[u8]) -> bool {
    if needle.is_empty() || haystack.len() < needle.len() {
        return false;
    }
    haystack.windows(needle.len()).any(|window| {
        window
            .iter()
            .zip(needle.iter())
            .all(|(left, right)| left.eq_ignore_ascii_case(right))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_protocols_from_url_extensions_and_queries() {
        assert_eq!(
            detect_protocol_from_url("https://cdn.example/live/abc.flv?sign=1"),
            Some(Protocol::Flv)
        );
        assert_eq!(
            detect_protocol_from_url("https://cdn.example/live/master.m3u8?token=x"),
            Some(Protocol::Hls)
        );
        assert_eq!(
            detect_protocol_from_url("https://cdn.example/vod/manifest.mpd?token=x"),
            Some(Protocol::Dash)
        );
        assert_eq!(
            detect_protocol_from_url("https://cdn.example/live/stream?manifest=1"),
            Some(Protocol::Hls)
        );
        assert_eq!(
            detect_protocol_from_url("https://cdn.example/live/dash?format=mpd"),
            Some(Protocol::Dash)
        );
        assert_eq!(
            detect_protocol_from_url("rtmp://live.example/app/key"),
            Some(Protocol::Flv)
        );
        assert_eq!(
            detect_protocol_from_url("https://cdn.example/live/stream"),
            None
        );
    }

    #[test]
    fn detects_protocols_from_content_type() {
        assert_eq!(
            detect_protocol_from_content_type("video/x-flv; charset=utf-8"),
            Some(Protocol::Flv)
        );
        assert_eq!(
            detect_protocol_from_content_type("application/vnd.apple.mpegurl"),
            Some(Protocol::Hls)
        );
        assert_eq!(
            detect_protocol_from_content_type("application/dash+xml"),
            Some(Protocol::Dash)
        );
        assert_eq!(detect_protocol_from_content_type("text/html"), None);
    }

    #[test]
    fn detects_protocols_from_magic_bytes() {
        assert_eq!(
            detect_protocol_from_magic(b"FLV\x01\x05"),
            Some(Protocol::Flv)
        );
        assert_eq!(
            detect_protocol_from_magic(b"\xef\xbb\xbf  #EXTM3U\n#EXT-X-VERSION:3"),
            Some(Protocol::Hls)
        );
        assert_eq!(
            detect_protocol_from_magic(b"<?xml version=\"1.0\"?><MPD xmlns=\"urn:mpeg:dash\">"),
            Some(Protocol::Dash)
        );
        assert_eq!(detect_protocol_from_magic(b"<html>nope</html>"), None);
    }

    #[test]
    fn explicit_protocol_overrides_sniffing_and_magic_beats_url() {
        let explicit = ProtocolProbeInput {
            explicit: Protocol::Dash,
            url: "https://cdn.example/live/video.flv",
            content_prefix: b"FLV\x01",
            ..ProtocolProbeInput::default()
        };
        assert_eq!(detect_protocol(&explicit), Ok(Protocol::Dash));

        let sniffed = ProtocolProbeInput {
            explicit: Protocol::Auto,
            url: "https://cdn.example/unknown",
            content_type: Some("application/vnd.apple.mpegurl"),
            content_prefix: b"#EXTM3U\n",
            ..ProtocolProbeInput::default()
        };
        assert_eq!(detect_protocol(&sniffed), Ok(Protocol::Hls));

        let by_type = ProtocolProbeInput {
            explicit: Protocol::Auto,
            url: "https://cdn.example/unknown",
            content_type: Some("application/dash+xml"),
            content_prefix: b"",
            ..ProtocolProbeInput::default()
        };
        assert_eq!(detect_protocol(&by_type), Ok(Protocol::Dash));

        let unknown = ProtocolProbeInput {
            explicit: Protocol::Auto,
            url: "https://cdn.example/unknown",
            content_type: Some("text/html"),
            content_prefix: b"<html>",
            ..ProtocolProbeInput::default()
        };
        assert_eq!(
            detect_protocol(&unknown),
            Err(ProtocolDetectionError::Unknown)
        );
    }
}
