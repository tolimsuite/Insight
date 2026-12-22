//! Monitored live-room model.

use chrono::{DateTime, Utc};
use uuid::Uuid;

use crate::error::DomainError;
use crate::platform::Platform;

/// Smallest accepted polling interval in seconds.
pub const MIN_POLL_INTERVAL_SECS: u32 = 1;
/// Largest accepted polling interval in seconds.
pub const MAX_POLL_INTERVAL_SECS: u32 = 86_400;

const PLATFORM_ROOM_ID_MAX_CHARS: usize = 128;
const DISPLAY_NAME_MAX_CHARS: usize = 200;
const ROOM_URL_MAX_CHARS: usize = 2048;

/// A monitored live-room target.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MonitorRoom {
    /// Stable room identifier.
    pub id: Uuid,
    /// Streaming platform.
    pub platform: Platform,
    /// Room identifier within the platform, for example a Douyin web room id.
    pub platform_room_id: String,
    /// Human-friendly room or streamer name.
    pub display_name: Option<String>,
    /// Public room URL.
    pub room_url: Option<String>,
    /// Whether the room is included in monitoring.
    pub enabled: bool,
    /// Polling interval in seconds.
    pub poll_interval_secs: u32,
    /// Creation timestamp.
    pub created_at: DateTime<Utc>,
    /// Last update timestamp.
    pub updated_at: DateTime<Utc>,
}

/// Input needed to create a monitored room.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewMonitorRoom {
    /// Streaming platform.
    pub platform: Platform,
    /// Room identifier within the platform.
    pub platform_room_id: String,
    /// Optional human-friendly name.
    pub display_name: Option<String>,
    /// Optional public room URL.
    pub room_url: Option<String>,
    /// Whether monitoring starts enabled.
    pub enabled: bool,
    /// Polling interval in seconds.
    pub poll_interval_secs: u32,
}

impl NewMonitorRoom {
    /// Create input with monitoring enabled and no optional fields.
    pub fn new(
        platform: Platform,
        platform_room_id: impl Into<String>,
        poll_interval_secs: u32,
    ) -> Self {
        Self {
            platform,
            platform_room_id: platform_room_id.into(),
            display_name: None,
            room_url: None,
            enabled: true,
            poll_interval_secs,
        }
    }

    /// Set the display name.
    pub fn with_display_name(mut self, display_name: impl Into<String>) -> Self {
        self.display_name = Some(display_name.into());
        self
    }

    /// Set the public room URL.
    pub fn with_room_url(mut self, room_url: impl Into<String>) -> Self {
        self.room_url = Some(room_url.into());
        self
    }
}

/// Input for updating the mutable fields of a monitored room.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MonitorRoomUpdate {
    /// Human-friendly room or streamer name.
    pub display_name: Option<String>,
    /// Public room URL.
    pub room_url: Option<String>,
    /// Whether the room is included in monitoring.
    pub enabled: bool,
    /// Polling interval in seconds.
    pub poll_interval_secs: u32,
}

impl MonitorRoom {
    /// Validate the input and create a new room at `now`.
    pub fn create(input: NewMonitorRoom, now: DateTime<Utc>) -> Result<Self, DomainError> {
        let platform_room_id = required_text(
            "platform_room_id",
            &input.platform_room_id,
            PLATFORM_ROOM_ID_MAX_CHARS,
        )?;
        let display_name =
            optional_text("display_name", input.display_name, DISPLAY_NAME_MAX_CHARS)?;
        let room_url = optional_url(input.room_url)?;
        validate_poll_interval(input.poll_interval_secs)?;

        Ok(Self {
            id: Uuid::now_v7(),
            platform: input.platform,
            platform_room_id,
            display_name,
            room_url,
            enabled: input.enabled,
            poll_interval_secs: input.poll_interval_secs,
            created_at: now,
            updated_at: now,
        })
    }

    /// Validate and apply changes to the mutable fields of this room.
    pub fn update(
        &mut self,
        input: MonitorRoomUpdate,
        now: DateTime<Utc>,
    ) -> Result<(), DomainError> {
        let display_name =
            optional_text("display_name", input.display_name, DISPLAY_NAME_MAX_CHARS)?;
        let room_url = optional_url(input.room_url)?;
        validate_poll_interval(input.poll_interval_secs)?;

        self.display_name = display_name;
        self.room_url = room_url;
        self.enabled = input.enabled;
        self.poll_interval_secs = input.poll_interval_secs;
        self.updated_at = now;
        Ok(())
    }
}

fn required_text(field: &'static str, value: &str, max: usize) -> Result<String, DomainError> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Err(DomainError::Empty { field });
    }
    if trimmed.chars().count() > max {
        return Err(DomainError::TooLong { field, max });
    }
    Ok(trimmed.to_owned())
}

fn optional_text(
    field: &'static str,
    value: Option<String>,
    max: usize,
) -> Result<Option<String>, DomainError> {
    let Some(value) = value else {
        return Ok(None);
    };
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    if trimmed.chars().count() > max {
        return Err(DomainError::TooLong { field, max });
    }
    Ok(Some(trimmed.to_owned()))
}

fn optional_url(value: Option<String>) -> Result<Option<String>, DomainError> {
    let Some(value) = optional_text("room_url", value, ROOM_URL_MAX_CHARS)? else {
        return Ok(None);
    };
    if !(value.starts_with("http://") || value.starts_with("https://")) {
        return Err(DomainError::InvalidFormat {
            field: "room_url",
            reason: "must be an absolute http(s) URL",
        });
    }
    Ok(Some(value))
}

fn validate_poll_interval(value: u32) -> Result<(), DomainError> {
    if (MIN_POLL_INTERVAL_SECS..=MAX_POLL_INTERVAL_SECS).contains(&value) {
        return Ok(());
    }
    Err(DomainError::OutOfRange {
        field: "poll_interval_secs",
        min: MIN_POLL_INTERVAL_SECS,
        max: MAX_POLL_INTERVAL_SECS,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn now() -> DateTime<Utc> {
        DateTime::from_timestamp(1_790_000_000, 0).expect("fixed timestamp is valid")
    }

    fn input() -> NewMonitorRoom {
        NewMonitorRoom::new(Platform::Douyin, " 123456789 ", 30)
            .with_display_name("  Example room  ")
            .with_room_url("https://live.douyin.com/123456789")
    }

    #[test]
    fn creates_a_valid_room() {
        let room = MonitorRoom::create(input(), now()).expect("input is valid");
        assert_eq!(room.platform, Platform::Douyin);
        assert_eq!(room.platform_room_id, "123456789");
        assert_eq!(room.display_name.as_deref(), Some("Example room"));
        assert_eq!(room.poll_interval_secs, 30);
        assert!(room.enabled);
        assert_eq!(room.created_at, now());
        assert_eq!(room.updated_at, now());
    }

    #[test]
    fn rejects_empty_room_identifier() {
        let input = NewMonitorRoom::new(Platform::Douyin, "   ", 30);
        let error = MonitorRoom::create(input, now()).expect_err("empty id is rejected");
        assert_eq!(
            error,
            DomainError::Empty {
                field: "platform_room_id"
            }
        );
    }

    #[test]
    fn rejects_out_of_range_poll_interval() {
        let input = NewMonitorRoom::new(Platform::Douyin, "123", 0);
        let error = MonitorRoom::create(input, now()).expect_err("zero interval is rejected");
        assert_eq!(
            error,
            DomainError::OutOfRange {
                field: "poll_interval_secs",
                min: MIN_POLL_INTERVAL_SECS,
                max: MAX_POLL_INTERVAL_SECS,
            }
        );
    }

    #[test]
    fn rejects_non_http_room_url() {
        let input =
            NewMonitorRoom::new(Platform::Douyin, "123", 30).with_room_url("live.douyin.com/123");
        let error = MonitorRoom::create(input, now()).expect_err("relative URL is rejected");
        assert_eq!(
            error,
            DomainError::InvalidFormat {
                field: "room_url",
                reason: "must be an absolute http(s) URL",
            }
        );
    }

    #[test]
    fn updates_mutable_fields_when_input_is_valid() {
        let mut room = MonitorRoom::create(input(), now()).expect("input is valid");
        let later = DateTime::from_timestamp(1_790_000_100, 0).expect("fixed timestamp is valid");

        room.update(
            MonitorRoomUpdate {
                display_name: Some(" Updated ".to_string()),
                room_url: None,
                enabled: false,
                poll_interval_secs: 60,
            },
            later,
        )
        .expect("update is valid");

        assert_eq!(room.display_name.as_deref(), Some("Updated"));
        assert_eq!(room.room_url, None);
        assert!(!room.enabled);
        assert_eq!(room.poll_interval_secs, 60);
        assert_eq!(room.updated_at, later);
    }

    #[test]
    fn leaves_room_unchanged_when_update_is_invalid() {
        let mut room = MonitorRoom::create(input(), now()).expect("input is valid");
        let original = room.clone();

        let error = room
            .update(
                MonitorRoomUpdate {
                    display_name: Some("Updated".to_string()),
                    room_url: None,
                    enabled: false,
                    poll_interval_secs: 0,
                },
                now(),
            )
            .expect_err("zero interval is rejected");

        assert_eq!(
            error,
            DomainError::OutOfRange {
                field: "poll_interval_secs",
                min: MIN_POLL_INTERVAL_SECS,
                max: MAX_POLL_INTERVAL_SECS,
            }
        );
        assert_eq!(room, original);
    }
}
