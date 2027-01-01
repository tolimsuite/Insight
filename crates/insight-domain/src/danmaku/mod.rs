//! Live-room danmaku messages collected from platform streams.

pub mod connection;
pub mod statistics;
pub mod xml;

use std::fmt;
use std::str::FromStr;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::error::DomainError;

pub use connection::{
    DANMAKU_OUTAGE_NOTIFY_THRESHOLD, DanmakuConnectionEvent, DanmakuConnectionTracker,
};
pub use statistics::{
    DanmakuGiftSummary, DanmakuHighlight, DanmakuMinuteBucket, DanmakuStatistics,
    DanmakuStatisticsOptions, DanmakuStatsSnapshot, DanmakuWordCount, compute_danmaku_statistics,
    tokenize_danmaku_content,
};
pub use xml::{
    DanmakuXmlError, DanmakuXmlSegment, escape_xml_attr, escape_xml_text, filter_invalid_xml_chars,
    is_valid_xml_char, merge_bilibili_xml_segments, parse_bilibili_xml, render_bilibili_xml,
};

const MAX_CONTENT_CHARS: usize = 2_000;
const MAX_USERNAME_CHARS: usize = 200;
const MAX_PLATFORM_MESSAGE_ID_CHARS: usize = 128;
const MAX_SENDER_ID_CHARS: usize = 200;
const MAX_GIFT_NAME_CHARS: usize = 200;

/// Category of a live-room danmaku event.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DanmakuKind {
    /// Ordinary chat message.
    #[default]
    Chat,
    /// Paid gift notification.
    Gift,
    /// Paid highlighted SuperChat message.
    #[serde(rename = "superchat", alias = "super_chat")]
    SuperChat,
    /// Membership / guard purchase notification.
    Guard,
    /// Viewer entering the room, when reported by the platform.
    Enter,
}

impl DanmakuKind {
    /// Stable lowercase identifier used by persistence and JSON representations.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Chat => "chat",
            Self::Gift => "gift",
            Self::SuperChat => "superchat",
            Self::Guard => "guard",
            Self::Enter => "enter",
        }
    }

    /// Parse a persisted or external category identifier.
    pub fn from_wire(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "chat" | "message" | "danmaku" => Some(Self::Chat),
            "gift" => Some(Self::Gift),
            "superchat" | "super_chat" | "sc" => Some(Self::SuperChat),
            "guard" | "membership" => Some(Self::Guard),
            "enter" | "user_enter" => Some(Self::Enter),
            _ => None,
        }
    }
}

impl fmt::Display for DanmakuKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for DanmakuKind {
    type Err = DomainError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Self::from_wire(value).ok_or(DomainError::InvalidFormat {
            field: "kind",
            reason: "unknown danmaku kind",
        })
    }
}

/// One chat or paid event observed in a live room.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DanmakuMessage {
    /// Local identifier for this stored message.
    pub id: Uuid,
    /// Room whose stream produced the message.
    pub room_id: Uuid,
    /// Live session active when received, when known.
    pub live_session_id: Option<Uuid>,
    /// Platform message identifier, when provided.
    pub platform_message_id: Option<String>,
    /// Display name of the sender, when provided.
    pub username: Option<String>,
    /// Untrusted message content exactly as observed after trimming NULs.
    pub content: String,
    /// When this process received the message.
    pub received_at: DateTime<Utc>,
    /// Event category.
    #[serde(default)]
    pub kind: DanmakuKind,
    /// Platform sender identifier or stable hash, when provided.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sender_id: Option<String>,
    /// Gift or guard display name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gift_name: Option<String>,
    /// Gift item count or guard count, when applicable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gift_count: Option<u32>,
    /// Price in milli-yuan (`1000` = 1 CNY) per gift unit or for a SuperChat.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub price_milli_yuan: Option<i64>,
    /// Guard tier (`1` Governor, `2` Admiral, `3` Captain), when applicable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guard_level: Option<u32>,
    /// Platform-specific extras captured during ingestion or XML parsing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub raw_extras: Option<serde_json::Value>,
}

impl DanmakuMessage {
    /// Validate and create a chat message for storage and realtime delivery.
    pub fn new(
        room_id: Uuid,
        live_session_id: Option<Uuid>,
        platform_message_id: Option<String>,
        username: Option<String>,
        content: String,
        received_at: DateTime<Utc>,
    ) -> Result<Self, DomainError> {
        Self::new_event(
            room_id,
            live_session_id,
            platform_message_id,
            username,
            content,
            received_at,
            DanmakuKind::Chat,
        )
    }

    /// Validate and create a message of any category.
    pub fn new_event(
        room_id: Uuid,
        live_session_id: Option<Uuid>,
        platform_message_id: Option<String>,
        username: Option<String>,
        content: String,
        received_at: DateTime<Utc>,
        kind: DanmakuKind,
    ) -> Result<Self, DomainError> {
        let content = clean_text("content", content, MAX_CONTENT_CHARS)?;
        let content = match content {
            Some(content) => content,
            None if requires_content(kind) => {
                return Err(DomainError::Empty { field: "content" });
            }
            None => String::new(),
        };
        let username = clean_optional("username", username, MAX_USERNAME_CHARS)?;
        let platform_message_id = clean_optional(
            "platform_message_id",
            platform_message_id,
            MAX_PLATFORM_MESSAGE_ID_CHARS,
        )?;
        Ok(Self {
            id: Uuid::now_v7(),
            room_id,
            live_session_id,
            platform_message_id,
            username,
            content,
            received_at,
            kind,
            sender_id: None,
            gift_name: None,
            gift_count: None,
            price_milli_yuan: None,
            guard_level: None,
            raw_extras: None,
        })
    }

    /// Set the platform sender identifier or hash.
    pub fn with_sender_id(mut self, sender_id: Option<String>) -> Result<Self, DomainError> {
        self.sender_id = clean_optional("sender_id", sender_id, MAX_SENDER_ID_CHARS)?;
        Ok(self)
    }

    /// Set gift/guard metadata, validating count and price.
    pub fn with_gift(
        mut self,
        gift_name: Option<String>,
        gift_count: Option<u32>,
        price_milli_yuan: Option<i64>,
    ) -> Result<Self, DomainError> {
        self.gift_name = clean_optional("gift_name", gift_name, MAX_GIFT_NAME_CHARS)?;
        if gift_count == Some(0) {
            return Err(DomainError::OutOfRange {
                field: "gift_count",
                min: 1,
                max: u32::MAX,
            });
        }
        if price_milli_yuan.is_some_and(|price| price < 0) {
            return Err(DomainError::InvalidFormat {
                field: "price_milli_yuan",
                reason: "must not be negative",
            });
        }
        self.gift_count = gift_count;
        self.price_milli_yuan = price_milli_yuan;
        Ok(self)
    }

    /// Set the guard tier (`1` Governor, `2` Admiral, `3` Captain).
    pub fn with_guard_level(mut self, guard_level: Option<u32>) -> Result<Self, DomainError> {
        if guard_level == Some(0) {
            return Err(DomainError::OutOfRange {
                field: "guard_level",
                min: 1,
                max: u32::MAX,
            });
        }
        self.guard_level = guard_level;
        Ok(self)
    }

    /// Replace the message content while keeping kind-specific validation.
    pub fn with_content(mut self, content: String) -> Result<Self, DomainError> {
        let content = clean_text("content", content, MAX_CONTENT_CHARS)?;
        self.content = match content {
            Some(content) => content,
            None if requires_content(self.kind) => {
                return Err(DomainError::Empty { field: "content" });
            }
            None => String::new(),
        };
        Ok(self)
    }

    /// Attach platform-specific extras.
    pub fn with_raw_extras(mut self, raw_extras: Option<serde_json::Value>) -> Self {
        self.raw_extras = raw_extras;
        self
    }

    /// Whether this message represents a paid event.
    pub const fn is_paid(&self) -> bool {
        matches!(
            self.kind,
            DanmakuKind::Gift | DanmakuKind::SuperChat | DanmakuKind::Guard
        )
    }

    /// Stable sender key used for de-duplication and viewer statistics.
    pub fn sender_key(&self) -> Option<String> {
        if let Some(sender_id) = &self.sender_id {
            return Some(format!("id:{sender_id}"));
        }
        self.username.as_ref().map(|name| format!("name:{name}"))
    }
}

const fn requires_content(kind: DanmakuKind) -> bool {
    matches!(kind, DanmakuKind::Chat | DanmakuKind::SuperChat)
}

fn clean_optional(
    field: &'static str,
    value: Option<String>,
    max: usize,
) -> Result<Option<String>, DomainError> {
    match value {
        Some(value) => clean_text(field, value, max),
        None => Ok(None),
    }
}

fn clean_text(
    field: &'static str,
    value: String,
    max: usize,
) -> Result<Option<String>, DomainError> {
    let value = value.trim_matches('\0').trim();
    if value.is_empty() {
        return Ok(None);
    }
    if value.chars().count() > max {
        return Err(DomainError::TooLong { field, max });
    }
    Ok(Some(value.to_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    fn at() -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 1, 2, 3, 4, 5).single().unwrap()
    }

    #[test]
    fn existing_chat_constructor_and_serde_defaults_stay_compatible() {
        let room_id = Uuid::now_v7();
        let message = DanmakuMessage::new(
            room_id,
            None,
            Some("m1".to_string()),
            Some("alice".to_string()),
            "hello".to_string(),
            at(),
        )
        .unwrap();
        assert_eq!(message.kind, DanmakuKind::Chat);
        assert!(message.gift_name.is_none());

        let legacy = serde_json::json!({
            "id": message.id,
            "room_id": room_id,
            "live_session_id": null,
            "platform_message_id": "m1",
            "username": "alice",
            "content": "hello",
            "received_at": at(),
        });
        let decoded: DanmakuMessage = serde_json::from_value(legacy).unwrap();
        assert_eq!(decoded.kind, DanmakuKind::Chat);
        assert!(decoded.sender_id.is_none());
        assert!(decoded.raw_extras.is_none());
    }

    #[test]
    fn validates_event_kinds_and_metadata() {
        let room_id = Uuid::now_v7();
        assert!(
            DanmakuMessage::new_event(
                room_id,
                None,
                None,
                None,
                "   ".to_string(),
                at(),
                DanmakuKind::Chat
            )
            .is_err()
        );
        let gift = DanmakuMessage::new_event(
            room_id,
            None,
            None,
            Some("g".to_string()),
            String::new(),
            at(),
            DanmakuKind::Gift,
        )
        .unwrap()
        .with_gift(Some("Rose".to_string()), Some(1), Some(100))
        .unwrap();
        assert_eq!(gift.kind, DanmakuKind::Gift);
        assert!(gift.is_paid());
        assert!(gift.clone().with_gift(None, Some(0), None).is_err());
        assert!(gift.clone().with_gift(None, Some(1), Some(-1)).is_err());
        assert!(gift.clone().with_guard_level(Some(0)).is_err());
        assert_eq!(
            DanmakuKind::from_wire("super_chat"),
            Some(DanmakuKind::SuperChat)
        );
        assert_eq!("gift".parse::<DanmakuKind>().unwrap(), DanmakuKind::Gift);
        assert!("unknown".parse::<DanmakuKind>().is_err());
    }
}
