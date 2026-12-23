//! Live-room danmaku messages collected from platform streams.

use chrono::{DateTime, Utc};
use uuid::Uuid;

use crate::error::DomainError;

const MAX_CONTENT_CHARS: usize = 2_000;
const MAX_USERNAME_CHARS: usize = 200;
const MAX_PLATFORM_MESSAGE_ID_CHARS: usize = 128;

/// One chat message observed in a live room.
#[derive(Debug, Clone, PartialEq, Eq)]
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
}

impl DanmakuMessage {
    /// Validate and create a message for storage and realtime delivery.
    pub fn new(
        room_id: Uuid,
        live_session_id: Option<Uuid>,
        platform_message_id: Option<String>,
        username: Option<String>,
        content: String,
        received_at: DateTime<Utc>,
    ) -> Result<Self, DomainError> {
        let content = clean_text("content", content)?;
        let Some(content) = content else {
            return Err(DomainError::Empty { field: "content" });
        };
        let username = match username {
            Some(username) => clean_text("username", username)?,
            None => None,
        };
        let platform_message_id = match platform_message_id {
            Some(id) => clean_text("platform_message_id", id)?,
            None => None,
        };
        Ok(Self {
            id: Uuid::now_v7(),
            room_id,
            live_session_id,
            platform_message_id,
            username,
            content,
            received_at,
        })
    }
}

fn clean_text(field: &'static str, value: String) -> Result<Option<String>, DomainError> {
    let value = value.trim_matches('\0').trim();
    if value.is_empty() {
        return Ok(None);
    }
    let max = match field {
        "content" => MAX_CONTENT_CHARS,
        "username" => MAX_USERNAME_CHARS,
        _ => MAX_PLATFORM_MESSAGE_ID_CHARS,
    };
    if value.chars().count() > max {
        return Err(DomainError::TooLong { field, max });
    }
    Ok(Some(value.to_owned()))
}
