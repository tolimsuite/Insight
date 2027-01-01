//! Bilibili-compatible danmaku XML parsing, rendering, and segment merging.

use std::collections::BTreeMap;

use chrono::{DateTime, TimeDelta, Utc};
use serde_json::{Map, Number, Value};
use thiserror::Error;
use uuid::Uuid;

use super::{DanmakuKind, DanmakuMessage};

const DEFAULT_MODE: i32 = 1;
const DEFAULT_FONTSIZE: i32 = 25;
const DEFAULT_COLOR: u32 = 0x00FF_FFFF;

/// Errors returned while parsing or merging danmaku XML.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum DanmakuXmlError {
    /// The XML document is structurally malformed.
    #[error("malformed danmaku XML: {detail}")]
    Malformed { detail: String },
    /// A parsed XML event violates domain validation rules.
    #[error("invalid danmaku XML event: {detail}")]
    InvalidRecord { detail: String },
    /// A timestamp cannot be represented by the application clock range.
    #[error("danmaku timestamp is out of range")]
    TimeOverflow,
}

/// One XML segment and the offset at which it begins in the merged timeline.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DanmakuXmlSegment {
    /// Bilibili-compatible XML document text.
    pub xml: String,
    /// Timeline offset in milliseconds applied to every event.
    pub offset_ms: i64,
}

impl DanmakuXmlSegment {
    /// Construct a segment with a millisecond timeline offset.
    pub fn new(xml: impl Into<String>, offset_ms: i64) -> Self {
        Self {
            xml: xml.into(),
            offset_ms,
        }
    }
}

/// Return whether `ch` is allowed in a well-formed XML 1.0 document.
pub fn is_valid_xml_char(ch: char) -> bool {
    matches!(
        ch,
        '\t' | '\n'
            | '\r'
            | '\u{20}'..='\u{D7FF}'
            | '\u{E000}'..='\u{FFFD}'
            | '\u{10000}'..='\u{10FFFF}'
    )
}

/// Remove characters not permitted in XML 1.0.
pub fn filter_invalid_xml_chars(value: &str) -> String {
    if value.chars().all(is_valid_xml_char) {
        return value.to_owned();
    }
    value.chars().filter(|&ch| is_valid_xml_char(ch)).collect()
}

/// Escape text content for XML, filtering characters invalid in XML 1.0.
pub fn escape_xml_text(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    push_escaped(&mut out, value);
    out
}

/// Escape an XML attribute value, filtering characters invalid in XML 1.0.
pub fn escape_xml_attr(value: &str) -> String {
    escape_xml_text(value)
}

fn push_escaped(out: &mut String, value: &str) {
    for ch in value.chars() {
        if !is_valid_xml_char(ch) {
            continue;
        }
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(ch),
        }
    }
}

/// Render stored messages as a Bilibili-compatible XML document.
///
/// Times are expressed in seconds relative to `origin` and sorted chronologically.
pub fn render_bilibili_xml(messages: &[DanmakuMessage], origin: DateTime<Utc>) -> String {
    let mut sorted: Vec<&DanmakuMessage> = messages.iter().collect();
    sorted.sort_by(|a, b| a.received_at.cmp(&b.received_at).then(a.id.cmp(&b.id)));
    let records: Vec<XmlRecord> = sorted
        .into_iter()
        .map(|message| {
            let time_ms = message
                .received_at
                .signed_duration_since(origin)
                .num_milliseconds()
                .max(0);
            XmlRecord {
                time_ms,
                kind: message.kind,
                content: message.content.clone(),
                username: message.username.clone(),
                sender_id: message.sender_id.clone(),
                gift_name: message.gift_name.clone(),
                gift_count: message.gift_count,
                price_milli_yuan: message.price_milli_yuan,
                guard_level: message.guard_level,
                raw_extras: message.raw_extras.clone(),
                unix_timestamp_ms: Some(message.received_at.timestamp_millis()),
            }
        })
        .collect();
    render_xml_records(&records)
}

/// Parse a Bilibili-compatible XML document into validated domain messages.
///
/// Event timestamps are interpreted as milliseconds relative to `origin`.
pub fn parse_bilibili_xml(
    xml: &str,
    room_id: Uuid,
    live_session_id: Option<Uuid>,
    origin: DateTime<Utc>,
) -> Result<Vec<DanmakuMessage>, DanmakuXmlError> {
    let records = parse_xml_records(xml)?;
    let mut messages = Vec::with_capacity(records.len());
    for record in records {
        let delta =
            TimeDelta::try_milliseconds(record.time_ms).ok_or(DanmakuXmlError::TimeOverflow)?;
        let received_at = origin
            .checked_add_signed(delta)
            .ok_or(DanmakuXmlError::TimeOverflow)?;
        let message = DanmakuMessage::new_event(
            room_id,
            live_session_id,
            None,
            record.username,
            record.content,
            received_at,
            record.kind,
        )
        .map_err(|error| DanmakuXmlError::InvalidRecord {
            detail: error.to_string(),
        })?
        .with_sender_id(record.sender_id)
        .map_err(|error| DanmakuXmlError::InvalidRecord {
            detail: error.to_string(),
        })?
        .with_gift(record.gift_name, record.gift_count, record.price_milli_yuan)
        .map_err(|error| DanmakuXmlError::InvalidRecord {
            detail: error.to_string(),
        })?
        .with_guard_level(record.guard_level)
        .map_err(|error| DanmakuXmlError::InvalidRecord {
            detail: error.to_string(),
        })?
        .with_raw_extras(record.raw_extras);
        messages.push(message);
    }
    Ok(messages)
}

/// Merge multiple XML segments into one document after applying each segment's offset.
pub fn merge_bilibili_xml_segments(
    segments: &[DanmakuXmlSegment],
) -> Result<String, DanmakuXmlError> {
    if segments.is_empty() {
        return Err(DanmakuXmlError::Malformed {
            detail: "at least one XML segment is required".to_string(),
        });
    }
    let mut records = Vec::new();
    for segment in segments {
        let mut parsed = parse_xml_records(&segment.xml)?;
        for record in &mut parsed {
            record.time_ms = record.time_ms.saturating_add(segment.offset_ms).max(0);
        }
        records.extend(parsed);
    }
    records.sort_by_key(|record| record.time_ms);
    Ok(render_xml_records(&records))
}

#[derive(Debug, Clone)]
struct XmlRecord {
    time_ms: i64,
    kind: DanmakuKind,
    content: String,
    username: Option<String>,
    sender_id: Option<String>,
    gift_name: Option<String>,
    gift_count: Option<u32>,
    price_milli_yuan: Option<i64>,
    guard_level: Option<u32>,
    raw_extras: Option<Value>,
    unix_timestamp_ms: Option<i64>,
}

struct PendingElement {
    tag: String,
    attrs: BTreeMap<String, String>,
    text: String,
}

fn parse_xml_records(xml: &str) -> Result<Vec<XmlRecord>, DanmakuXmlError> {
    let input = xml.strip_prefix('\u{FEFF}').unwrap_or(xml);
    let bytes = input.as_bytes();
    let mut records = Vec::new();
    let mut current: Option<PendingElement> = None;
    let mut position = 0usize;

    while position < bytes.len() {
        let Some(relative) = input[position..].find('<') else {
            let text = &input[position..];
            if let Some(element) = current.as_mut() {
                append_text(&mut element.text, text, true)?;
            }
            break;
        };
        let tag_start = position + relative;
        if let Some(element) = current.as_mut() {
            append_text(&mut element.text, &input[position..tag_start], true)?;
        }
        if tag_start + 1 >= bytes.len() {
            return Err(DanmakuXmlError::Malformed {
                detail: "unterminated XML tag".to_string(),
            });
        }
        let rest = &input[tag_start..];
        if let Some(comment) = rest.strip_prefix("<!--") {
            let Some(end) = comment.find("-->") else {
                return Err(DanmakuXmlError::Malformed {
                    detail: "unterminated XML comment".to_string(),
                });
            };
            position = tag_start + 4 + end + 3;
            continue;
        }
        if let Some(cdata) = rest.strip_prefix("<![CDATA[") {
            let Some(end) = cdata.find("]]>") else {
                return Err(DanmakuXmlError::Malformed {
                    detail: "unterminated CDATA section".to_string(),
                });
            };
            if let Some(element) = current.as_mut() {
                append_text(&mut element.text, &cdata[..end], false)?;
            }
            position = tag_start + 9 + end + 3;
            continue;
        }
        if let Some(instruction) = rest.strip_prefix("<?") {
            let Some(end) = instruction.find("?>") else {
                return Err(DanmakuXmlError::Malformed {
                    detail: "unterminated processing instruction".to_string(),
                });
            };
            position = tag_start + 2 + end + 2;
            continue;
        }
        if rest.starts_with("<!") {
            let Some(end) = rest.find('>') else {
                return Err(DanmakuXmlError::Malformed {
                    detail: "unterminated XML declaration".to_string(),
                });
            };
            position = tag_start + end + 1;
            continue;
        }
        if rest.starts_with("</") {
            let Some(end) = rest.find('>') else {
                return Err(DanmakuXmlError::Malformed {
                    detail: "unterminated closing tag".to_string(),
                });
            };
            let name = input[tag_start + 2..tag_start + end].trim();
            if let Some(element) = current.take() {
                if element.tag == name {
                    if let Some(record) = record_from_element(element)? {
                        records.push(record);
                    }
                } else {
                    current = Some(element);
                }
            }
            position = tag_start + end + 1;
            continue;
        }
        let Some(tag_end) = find_tag_end(rest) else {
            return Err(DanmakuXmlError::Malformed {
                detail: "unterminated start tag".to_string(),
            });
        };
        let raw_tag = &rest[1..tag_end];
        let (tag, attrs, self_closing) = parse_start_tag(raw_tag)?;
        position = tag_start + tag_end + 1;
        let is_target = matches!(tag.as_str(), "d" | "sc" | "gift" | "guard" | "enter");
        if !is_target {
            continue;
        }
        if current.is_some() {
            return Err(DanmakuXmlError::Malformed {
                detail: format!("nested danmaku element <{tag}>"),
            });
        }
        let element = PendingElement {
            tag,
            attrs,
            text: String::new(),
        };
        if self_closing {
            if let Some(record) = record_from_element(element)? {
                records.push(record);
            }
        } else {
            current = Some(element);
        }
    }

    if let Some(element) = current
        && let Some(record) = record_from_element(element)?
    {
        records.push(record);
    }
    Ok(records)
}

fn find_tag_end(rest: &str) -> Option<usize> {
    let mut quote = 0u8;
    for (index, byte) in rest.bytes().enumerate() {
        match byte {
            b'"' | b'\'' if quote == 0 => quote = byte,
            b'"' | b'\'' if quote == byte => quote = 0,
            b'>' if quote == 0 => return Some(index),
            _ => {}
        }
    }
    None
}

fn parse_start_tag(raw: &str) -> Result<(String, BTreeMap<String, String>, bool), DanmakuXmlError> {
    let trimmed = raw.trim();
    let self_closing = trimmed.ends_with('/');
    let content = if self_closing {
        trimmed[..trimmed.len() - 1].trim_end()
    } else {
        trimmed
    };
    let bytes = content.as_bytes();
    let mut position = 0usize;
    while position < bytes.len() && bytes[position].is_ascii_whitespace() {
        position += 1;
    }
    let name_start = position;
    while position < bytes.len()
        && !bytes[position].is_ascii_whitespace()
        && bytes[position] != b'/'
    {
        position += 1;
    }
    if name_start == position {
        return Err(DanmakuXmlError::Malformed {
            detail: "missing XML element name".to_string(),
        });
    }
    let name = content[name_start..position].to_string();
    let mut attrs = BTreeMap::new();
    while position < bytes.len() {
        while position < bytes.len() && bytes[position].is_ascii_whitespace() {
            position += 1;
        }
        if position >= bytes.len() {
            break;
        }
        let key_start = position;
        while position < bytes.len()
            && !bytes[position].is_ascii_whitespace()
            && bytes[position] != b'='
        {
            position += 1;
        }
        if key_start == position {
            return Err(DanmakuXmlError::Malformed {
                detail: format!("invalid attribute on <{name}>"),
            });
        }
        let key = content[key_start..position].to_string();
        while position < bytes.len() && bytes[position].is_ascii_whitespace() {
            position += 1;
        }
        let mut value = String::new();
        if position < bytes.len() && bytes[position] == b'=' {
            position += 1;
            while position < bytes.len() && bytes[position].is_ascii_whitespace() {
                position += 1;
            }
            if position >= bytes.len() {
                return Err(DanmakuXmlError::Malformed {
                    detail: format!("missing value for attribute '{key}'"),
                });
            }
            let quote = bytes[position];
            if quote == b'"' || quote == b'\'' {
                position += 1;
                let value_start = position;
                while position < bytes.len() && bytes[position] != quote {
                    position += 1;
                }
                if position >= bytes.len() {
                    return Err(DanmakuXmlError::Malformed {
                        detail: format!("unterminated attribute '{key}'"),
                    });
                }
                value = decode_xml_entities(&content[value_start..position])?;
                position += 1;
            } else {
                let value_start = position;
                while position < bytes.len() && !bytes[position].is_ascii_whitespace() {
                    position += 1;
                }
                value = decode_xml_entities(&content[value_start..position])?;
            }
        }
        attrs.insert(key, filter_invalid_xml_chars(&value));
    }
    Ok((name, attrs, self_closing))
}

fn append_text(
    target: &mut String,
    raw: &str,
    decode_entities: bool,
) -> Result<(), DanmakuXmlError> {
    if decode_entities {
        let decoded = decode_xml_entities(raw)?;
        target.push_str(&filter_invalid_xml_chars(&decoded));
    } else {
        target.push_str(&filter_invalid_xml_chars(raw));
    }
    Ok(())
}

fn decode_xml_entities(value: &str) -> Result<String, DanmakuXmlError> {
    let mut out = String::with_capacity(value.len());
    let mut rest = value;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        let after = &rest[amp + 1..];
        let Some(semicolon) = after.find(';') else {
            out.push('&');
            rest = after;
            continue;
        };
        let entity = &after[..semicolon];
        if let Some(decoded) = decode_entity(entity)? {
            if !decoded.is_empty() {
                out.push_str(&decoded);
            }
        } else {
            out.push('&');
            out.push_str(entity);
            out.push(';');
        }
        rest = &after[semicolon + 1..];
    }
    out.push_str(rest);
    Ok(out)
}

fn decode_entity(entity: &str) -> Result<Option<String>, DanmakuXmlError> {
    match entity {
        "amp" => Ok(Some("&".to_string())),
        "lt" => Ok(Some("<".to_string())),
        "gt" => Ok(Some(">".to_string())),
        "quot" => Ok(Some("\"".to_string())),
        "apos" => Ok(Some("'".to_string())),
        _ if entity.starts_with("#x") || entity.starts_with("#X") => {
            let value =
                u32::from_str_radix(&entity[2..], 16).map_err(|_| DanmakuXmlError::Malformed {
                    detail: format!("invalid character reference '&{entity};'"),
                })?;
            let ch = char::from_u32(value).ok_or_else(|| DanmakuXmlError::Malformed {
                detail: format!("invalid character reference '&{entity};'"),
            })?;
            Ok(Some(if is_valid_xml_char(ch) {
                ch.to_string()
            } else {
                String::new()
            }))
        }
        _ if entity.starts_with('#') => {
            let value = entity[1..]
                .parse::<u32>()
                .map_err(|_| DanmakuXmlError::Malformed {
                    detail: format!("invalid character reference '&{entity};'"),
                })?;
            let ch = char::from_u32(value).ok_or_else(|| DanmakuXmlError::Malformed {
                detail: format!("invalid character reference '&{entity};'"),
            })?;
            Ok(Some(if is_valid_xml_char(ch) {
                ch.to_string()
            } else {
                String::new()
            }))
        }
        _ => Ok(None),
    }
}

fn record_from_element(element: PendingElement) -> Result<Option<XmlRecord>, DanmakuXmlError> {
    let username = non_empty_attr(&element.attrs, "user");
    let sender_id = non_empty_attr(&element.attrs, "uid");
    let content = element.text.trim_matches('\0').trim().to_string();
    let mut extras = unknown_attrs(&element.attrs, &["p", "user", "uid"]);
    match element.tag.as_str() {
        "d" => {
            let Some(p) = element.attrs.get("p") else {
                return Ok(None);
            };
            let fields: Vec<&str> = p.split(',').collect();
            let Some(time_ms) = fields.first().and_then(|field| parse_seconds_ms(field)) else {
                return Ok(None);
            };
            let mode = fields
                .get(1)
                .and_then(|field| parse_i32(field))
                .map(|value| value.saturating_abs())
                .unwrap_or(DEFAULT_MODE);
            let fontsize = fields
                .get(2)
                .and_then(|field| parse_i32(field))
                .unwrap_or(DEFAULT_FONTSIZE);
            let color = fields
                .get(3)
                .and_then(|field| parse_u32(field))
                .map(|value| value & 0x00FF_FFFF)
                .unwrap_or(DEFAULT_COLOR);
            let timestamp_ms = fields
                .get(4)
                .and_then(|field| field.trim().parse::<i64>().ok());
            let p_sender = fields
                .get(6)
                .map(|value| value.trim())
                .filter(|value| !value.is_empty() && *value != "0")
                .map(str::to_string);
            if mode != DEFAULT_MODE {
                extras.insert("mode".to_string(), Value::Number(Number::from(mode)));
            }
            if fontsize != DEFAULT_FONTSIZE {
                extras.insert(
                    "fontsize".to_string(),
                    Value::Number(Number::from(fontsize)),
                );
            }
            if color != DEFAULT_COLOR {
                extras.insert("color".to_string(), Value::Number(Number::from(color)));
            }
            Ok(Some(XmlRecord {
                time_ms,
                kind: DanmakuKind::Chat,
                content,
                username,
                sender_id: sender_id.or(p_sender),
                gift_name: None,
                gift_count: None,
                price_milli_yuan: None,
                guard_level: None,
                raw_extras: finish_extras(extras),
                unix_timestamp_ms: timestamp_ms,
            }))
        }
        "sc" => {
            let Some(time_ms) = element
                .attrs
                .get("ts")
                .and_then(|value| parse_seconds_ms(value))
            else {
                return Ok(None);
            };
            let price_milli_yuan = element
                .attrs
                .get("price")
                .and_then(|value| parse_f64(value))
                .map(|yuan| (yuan * 1000.0).round().max(0.0) as i64);
            if let Some(duration) = element
                .attrs
                .get("time")
                .or_else(|| element.attrs.get("duration"))
                .and_then(|value| parse_f64(value))
                .filter(|value| *value > 0.0)
            {
                extras.insert("duration_secs".to_string(), json_f64(duration));
            }
            Ok(Some(XmlRecord {
                time_ms,
                kind: DanmakuKind::SuperChat,
                content,
                username,
                sender_id,
                gift_name: None,
                gift_count: None,
                price_milli_yuan,
                guard_level: None,
                raw_extras: finish_extras(extras),
                unix_timestamp_ms: element
                    .attrs
                    .get("timestamp")
                    .and_then(|value| value.trim().parse::<i64>().ok()),
            }))
        }
        "gift" => {
            let Some(time_ms) = element
                .attrs
                .get("ts")
                .and_then(|value| parse_seconds_ms(value))
            else {
                return Ok(None);
            };
            let gift_name = non_empty_attr(&element.attrs, "giftname");
            let gift_count = element
                .attrs
                .get("giftcount")
                .or_else(|| element.attrs.get("count"))
                .and_then(|value| parse_u32(value))
                .unwrap_or(1)
                .max(1);
            let price_milli_yuan = element
                .attrs
                .get("price")
                .and_then(|value| parse_f64(value))
                .map(|value| value.round().max(0.0) as i64);
            if let Some(duration) = element
                .attrs
                .get("time")
                .or_else(|| element.attrs.get("duration"))
                .and_then(|value| parse_f64(value))
                .filter(|value| *value > 0.0)
            {
                extras.insert("duration_secs".to_string(), json_f64(duration));
            }
            Ok(Some(XmlRecord {
                time_ms,
                kind: DanmakuKind::Gift,
                content,
                username,
                sender_id,
                gift_name,
                gift_count: Some(gift_count),
                price_milli_yuan,
                guard_level: None,
                raw_extras: finish_extras(extras),
                unix_timestamp_ms: element
                    .attrs
                    .get("timestamp")
                    .and_then(|value| value.trim().parse::<i64>().ok()),
            }))
        }
        "guard" => {
            let Some(time_ms) = element
                .attrs
                .get("ts")
                .and_then(|value| parse_seconds_ms(value))
            else {
                return Ok(None);
            };
            let gift_name = non_empty_attr(&element.attrs, "giftname");
            let gift_count = element
                .attrs
                .get("count")
                .or_else(|| element.attrs.get("giftcount"))
                .and_then(|value| parse_u32(value))
                .unwrap_or(1)
                .max(1);
            let guard_level = element
                .attrs
                .get("level")
                .and_then(|value| parse_u32(value))
                .filter(|value| *value > 0);
            let price_milli_yuan = element
                .attrs
                .get("price")
                .and_then(|value| parse_f64(value))
                .map(|value| value.round().max(0.0) as i64);
            if let Some(duration) = element
                .attrs
                .get("time")
                .or_else(|| element.attrs.get("duration"))
                .and_then(|value| parse_f64(value))
                .filter(|value| *value > 0.0)
            {
                extras.insert("duration_secs".to_string(), json_f64(duration));
            }
            Ok(Some(XmlRecord {
                time_ms,
                kind: DanmakuKind::Guard,
                content,
                username,
                sender_id,
                gift_name,
                gift_count: Some(gift_count),
                price_milli_yuan,
                guard_level,
                raw_extras: finish_extras(extras),
                unix_timestamp_ms: element
                    .attrs
                    .get("timestamp")
                    .and_then(|value| value.trim().parse::<i64>().ok()),
            }))
        }
        "enter" => {
            let Some(time_ms) = element
                .attrs
                .get("ts")
                .and_then(|value| parse_seconds_ms(value))
            else {
                return Ok(None);
            };
            Ok(Some(XmlRecord {
                time_ms,
                kind: DanmakuKind::Enter,
                content,
                username,
                sender_id,
                gift_name: None,
                gift_count: None,
                price_milli_yuan: None,
                guard_level: None,
                raw_extras: finish_extras(extras),
                unix_timestamp_ms: element
                    .attrs
                    .get("timestamp")
                    .and_then(|value| value.trim().parse::<i64>().ok()),
            }))
        }
        _ => Ok(None),
    }
}

fn non_empty_attr(attrs: &BTreeMap<String, String>, key: &str) -> Option<String> {
    attrs
        .get(key)
        .map(|value| value.trim_matches('\0').trim())
        .filter(|value| !value.is_empty())
        .map(str::to_string)
}

fn unknown_attrs(attrs: &BTreeMap<String, String>, known: &[&str]) -> Map<String, Value> {
    let mut extras = Map::new();
    for (key, value) in attrs {
        if !known.contains(&key.as_str()) {
            extras.insert(key.clone(), Value::String(value.clone()));
        }
    }
    extras
}

fn finish_extras(mut extras: Map<String, Value>) -> Option<Value> {
    if extras.is_empty() {
        return None;
    }
    extras.remove("raw_extras");
    Some(Value::Object(extras))
}

fn parse_f64(value: &str) -> Option<f64> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return None;
    }
    let parsed = trimmed.parse::<f64>().ok()?;
    parsed.is_finite().then_some(parsed)
}

fn parse_i32(value: &str) -> Option<i32> {
    value.trim().parse::<i32>().ok()
}

fn parse_u32(value: &str) -> Option<u32> {
    value
        .trim()
        .parse::<u64>()
        .ok()
        .and_then(|value| u32::try_from(value).ok())
}

fn parse_seconds_ms(value: &str) -> Option<i64> {
    let seconds = parse_f64(value)?;
    if seconds < 0.0 {
        return Some(0);
    }
    let millis = (seconds * 1000.0).round();
    if millis >= i64::MAX as f64 {
        return None;
    }
    Some(millis as i64)
}

fn json_f64(value: f64) -> Value {
    Number::from_f64(value)
        .map(Value::Number)
        .unwrap_or(Value::Null)
}

fn render_xml_records(records: &[XmlRecord]) -> String {
    let mut out = String::with_capacity(records.len().saturating_mul(96) + 128);
    out.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<i>\n");
    out.push_str("  <!-- Insight danmaku -->\n");
    for (index, record) in records.iter().enumerate() {
        render_record(&mut out, record, index + 1);
    }
    out.push_str("</i>\n");
    out
}

fn render_record(out: &mut String, record: &XmlRecord, row: usize) {
    match record.kind {
        DanmakuKind::Chat => {
            let extras = record.raw_extras.as_ref().and_then(Value::as_object);
            let mode = extras
                .and_then(|map| map.get("mode"))
                .and_then(Value::as_i64)
                .unwrap_or(i64::from(DEFAULT_MODE));
            let fontsize = extras
                .and_then(|map| map.get("fontsize"))
                .and_then(Value::as_i64)
                .unwrap_or(i64::from(DEFAULT_FONTSIZE));
            let color = extras
                .and_then(|map| map.get("color"))
                .and_then(Value::as_u64)
                .unwrap_or(u64::from(DEFAULT_COLOR));
            let timestamp_ms = record.unix_timestamp_ms.unwrap_or(0);
            let sender = record.sender_id.as_deref().unwrap_or("0");
            let sender = sender.replace(',', "_");
            out.push_str("  <d p=\"");
            out.push_str(&format_seconds_fixed(record.time_ms));
            out.push(',');
            push_display_value(out, &mode);
            out.push(',');
            push_display_value(out, &fontsize);
            out.push(',');
            push_display_value(out, &color);
            out.push(',');
            push_display_value(out, &timestamp_ms);
            out.push_str(",0,");
            push_escaped(out, &sender);
            out.push(',');
            push_display_value(out, &row);
            out.push('"');
            push_user_attrs(out, record);
            out.push('>');
            push_escaped(out, &record.content);
            out.push_str("</d>\n");
        }
        DanmakuKind::SuperChat => {
            out.push_str("  <sc ts=\"");
            out.push_str(&format_seconds_trimmed(record.time_ms));
            out.push('"');
            push_user_attrs(out, record);
            out.push_str(" price=\"");
            out.push_str(&format_milli_yuan(record.price_milli_yuan.unwrap_or(0)));
            out.push('"');
            if let Some(duration) = extras_duration(record) {
                out.push_str(" time=\"");
                out.push_str(&format_seconds_float_trimmed(duration));
                out.push('"');
            }
            if let Some(timestamp) = record.unix_timestamp_ms {
                out.push_str(" timestamp=\"");
                push_display_value(out, &timestamp);
                out.push('"');
            }
            out.push('>');
            push_escaped(out, &record.content);
            out.push_str("</sc>\n");
        }
        DanmakuKind::Gift => {
            out.push_str("  <gift ts=\"");
            out.push_str(&format_seconds_trimmed(record.time_ms));
            out.push('"');
            push_user_attrs(out, record);
            if let Some(name) = &record.gift_name {
                out.push_str(" giftname=\"");
                push_escaped(out, name);
                out.push('"');
            }
            out.push_str(" giftcount=\"");
            push_display_value(out, &record.gift_count.unwrap_or(1));
            out.push_str("\" price=\"");
            push_display_value(out, &record.price_milli_yuan.unwrap_or(0));
            out.push('"');
            if let Some(duration) = extras_duration(record) {
                out.push_str(" time=\"");
                out.push_str(&format_seconds_float_trimmed(duration));
                out.push('"');
            }
            if record.content.is_empty() {
                out.push_str("/>\n");
            } else {
                out.push('>');
                push_escaped(out, &record.content);
                out.push_str("</gift>\n");
            }
        }
        DanmakuKind::Guard => {
            out.push_str("  <guard ts=\"");
            out.push_str(&format_seconds_trimmed(record.time_ms));
            out.push('"');
            push_user_attrs(out, record);
            if let Some(level) = record.guard_level {
                out.push_str(" level=\"");
                push_display_value(out, &level);
                out.push('"');
            }
            out.push_str(" count=\"");
            push_display_value(out, &record.gift_count.unwrap_or(1));
            out.push('"');
            if let Some(name) = &record.gift_name {
                out.push_str(" giftname=\"");
                push_escaped(out, name);
                out.push('"');
            }
            if let Some(price) = record.price_milli_yuan {
                out.push_str(" price=\"");
                push_display_value(out, &price);
                out.push('"');
            }
            if let Some(duration) = extras_duration(record) {
                out.push_str(" time=\"");
                out.push_str(&format_seconds_float_trimmed(duration));
                out.push('"');
            }
            if record.content.is_empty() {
                out.push_str("/>\n");
            } else {
                out.push('>');
                push_escaped(out, &record.content);
                out.push_str("</guard>\n");
            }
        }
        DanmakuKind::Enter => {
            out.push_str("  <enter ts=\"");
            out.push_str(&format_seconds_trimmed(record.time_ms));
            out.push('"');
            push_user_attrs(out, record);
            if record.content.is_empty() {
                out.push_str("/>\n");
            } else {
                out.push('>');
                push_escaped(out, &record.content);
                out.push_str("</enter>\n");
            }
        }
    }
}

fn push_user_attrs(out: &mut String, record: &XmlRecord) {
    if let Some(username) = &record.username {
        out.push_str(" user=\"");
        push_escaped(out, username);
        out.push('"');
    }
    if let Some(sender_id) = &record.sender_id {
        out.push_str(" uid=\"");
        push_escaped(out, sender_id);
        out.push('"');
    }
}

fn extras_duration(record: &XmlRecord) -> Option<f64> {
    record
        .raw_extras
        .as_ref()
        .and_then(Value::as_object)
        .and_then(|map| map.get("duration_secs"))
        .and_then(Value::as_f64)
        .filter(|value| value.is_finite() && *value > 0.0)
}

fn push_display_value<T: std::fmt::Display>(out: &mut String, value: &T) {
    use std::fmt::Write as _;
    let _ = write!(out, "{value}");
}

fn format_seconds_fixed(time_ms: i64) -> String {
    let millis = time_ms.max(0);
    format!("{}.{:03}", millis / 1000, millis % 1000)
}

fn format_seconds_trimmed(time_ms: i64) -> String {
    let millis = time_ms.max(0);
    let seconds = millis / 1000;
    let remainder = millis % 1000;
    if remainder == 0 {
        return seconds.to_string();
    }
    let mut fraction = format!("{remainder:03}");
    while fraction.ends_with('0') {
        fraction.pop();
    }
    format!("{seconds}.{fraction}")
}

fn format_seconds_float_trimmed(seconds: f64) -> String {
    let millis = (seconds.max(0.0) * 1000.0).round() as i64;
    format_seconds_trimmed(millis)
}

fn format_milli_yuan(milli: i64) -> String {
    let value = milli.max(0);
    let yuan = value / 1000;
    let remainder = value % 1000;
    if remainder == 0 {
        return yuan.to_string();
    }
    let mut fraction = format!("{remainder:03}");
    while fraction.ends_with('0') {
        fraction.pop();
    }
    format!("{yuan}.{fraction}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::danmaku::DanmakuMessage;
    use chrono::TimeZone;

    fn origin() -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 1, 2, 3, 4, 5).single().unwrap()
    }

    #[test]
    fn escapes_invalid_chars_and_xml_metacharacters() {
        assert_eq!(
            escape_xml_text("a < b & \"c\" 'd' \u{0007}"),
            "a &lt; b &amp; &quot;c&quot; &apos;d&apos; "
        );
        assert!(filter_invalid_xml_chars("ok\u{0000}\u{001f}好").contains("ok好"));
        assert!(is_valid_xml_char('好'));
        assert!(!is_valid_xml_char('\u{000b}'));
    }

    #[test]
    fn renders_and_parses_all_bilibili_event_kinds() {
        let base = origin();
        let chat = DanmakuMessage::new(
            Uuid::now_v7(),
            None,
            Some("p1".to_string()),
            Some("Alice & <B>".to_string()),
            "hi \"there\" {tag}".to_string(),
            base + TimeDelta::milliseconds(1500),
        )
        .unwrap()
        .with_sender_id(Some("42".to_string()))
        .unwrap();
        let sc = DanmakuMessage::new_event(
            chat.room_id,
            None,
            None,
            Some("Carol".to_string()),
            "super <3".to_string(),
            base + TimeDelta::milliseconds(2500),
            DanmakuKind::SuperChat,
        )
        .unwrap()
        .with_gift(None, None, Some(30_500))
        .unwrap();
        let gift = DanmakuMessage::new_event(
            chat.room_id,
            None,
            None,
            Some("Dave".to_string()),
            String::new(),
            base + TimeDelta::milliseconds(3000),
            DanmakuKind::Gift,
        )
        .unwrap()
        .with_gift(Some("Rocket".to_string()), Some(2), Some(5_000))
        .unwrap();
        let guard = DanmakuMessage::new_event(
            chat.room_id,
            None,
            None,
            Some("Eve".to_string()),
            String::new(),
            base + TimeDelta::milliseconds(4000),
            DanmakuKind::Guard,
        )
        .unwrap()
        .with_gift(Some("舰长".to_string()), Some(1), Some(198_000))
        .unwrap()
        .with_guard_level(Some(3))
        .unwrap();

        let xml = render_bilibili_xml(
            &[gift.clone(), chat.clone(), guard.clone(), sc.clone()],
            base,
        );
        assert!(xml.contains("&amp;"));
        assert!(xml.contains("&lt;B&gt;"));
        assert!(xml.contains("&quot;there&quot;"));
        assert!(xml.contains("<sc ts=\"2.5\""));
        assert!(xml.contains("price=\"30.5\""));
        assert!(xml.contains("giftcount=\"2\""));

        let parsed = parse_bilibili_xml(&xml, chat.room_id, None, base).unwrap();
        assert_eq!(parsed.len(), 4);
        assert_eq!(parsed[0].kind, DanmakuKind::Chat);
        assert_eq!(parsed[0].content, chat.content);
        assert_eq!(parsed[0].username, chat.username);
        assert_eq!(parsed[0].sender_id.as_deref(), Some("42"));
        assert_eq!(parsed[0].received_at, base + TimeDelta::milliseconds(1500));
        assert_eq!(parsed[1].kind, DanmakuKind::SuperChat);
        assert_eq!(parsed[1].price_milli_yuan, Some(30_500));
        assert_eq!(parsed[2].kind, DanmakuKind::Gift);
        assert_eq!(parsed[2].gift_name.as_deref(), Some("Rocket"));
        assert_eq!(parsed[2].gift_count, Some(2));
        assert_eq!(parsed[2].price_milli_yuan, Some(5_000));
        assert_eq!(parsed[3].kind, DanmakuKind::Guard);
        assert_eq!(parsed[3].guard_level, Some(3));
        assert_eq!(parsed[3].price_milli_yuan, Some(198_000));
    }

    #[test]
    fn merges_segments_with_offsets_and_sorts_by_time() {
        let first = r#"<?xml version="1.0" encoding="UTF-8"?>
<i>
  <d p="1.500,1,25,16777215,1700000001500,0,a1,1" user="A">first</d>
  <gift ts="9" giftname="Rose" giftcount="3" price="100" user="C" uid="7"/>
</i>"#;
        let second = r#"<?xml version="1.0" encoding="UTF-8"?>
<i>
  <sc ts="0.250" user="D" uid="8" price="30" time="60">hi &amp; bye</sc>
  <d p="2.000,5,25,255,1700000012000,0,ff,4" user="E"><![CDATA[a<b]]></d>
</i>"#;
        let merged = merge_bilibili_xml_segments(&[
            DanmakuXmlSegment::new(first, 0),
            DanmakuXmlSegment::new(second, 10_000),
        ])
        .unwrap();
        let messages = parse_bilibili_xml(&merged, Uuid::now_v7(), None, origin()).unwrap();
        assert_eq!(messages.len(), 4);
        assert_eq!(messages[0].content, "first");
        assert_eq!(
            messages[0].received_at,
            origin() + TimeDelta::milliseconds(1500)
        );
        assert_eq!(messages[1].kind, DanmakuKind::Gift);
        assert_eq!(messages[1].content, "");
        assert_eq!(
            messages[1].received_at,
            origin() + TimeDelta::milliseconds(9_000)
        );
        assert_eq!(messages[2].content, "hi & bye");
        assert_eq!(
            messages[2].received_at,
            origin() + TimeDelta::milliseconds(10_250)
        );
        assert_eq!(messages[3].content, "a<b");
        assert_eq!(
            messages[3].received_at,
            origin() + TimeDelta::milliseconds(12_000)
        );
    }

    #[test]
    fn rejects_empty_segment_list_and_malformed_xml() {
        assert!(matches!(
            merge_bilibili_xml_segments(&[]),
            Err(DanmakuXmlError::Malformed { .. })
        ));
        assert!(matches!(
            parse_bilibili_xml("<i><d p=\"1,1>x</d></i>", Uuid::now_v7(), None, origin()),
            Err(DanmakuXmlError::Malformed { .. })
        ));
    }
}
