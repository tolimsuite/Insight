//! Persistent scope models for global, platform, template, and room configuration layers.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::config::ConfigPatch;
use super::error::ConfigurationError;
use crate::platform::Platform;

const TEMPLATE_NAME_MAX_CHARS: usize = 200;

/// Singleton global configuration layer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GlobalConfig {
    /// Global defaults and overrides.
    pub config: ConfigPatch,
    /// Last update timestamp.
    pub updated_at: DateTime<Utc>,
}

impl GlobalConfig {
    /// Validate and build a global configuration snapshot.
    pub fn new(config: ConfigPatch, now: DateTime<Utc>) -> Result<Self, ConfigurationError> {
        config.validate()?;
        Ok(Self {
            config,
            updated_at: now,
        })
    }
}

/// Input used to create or update a configuration template.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ConfigTemplateInput {
    /// Display name.
    pub name: String,
    /// Optional platform restriction; `None` applies to every platform.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        with = "crate::configuration::platform_serde::option"
    )]
    pub platform: Option<Platform>,
    /// Template overrides layered between platform and room configuration.
    #[serde(default)]
    pub config: ConfigPatch,
}

/// Reusable configuration template assigned to rooms.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ConfigTemplate {
    /// Stable identifier.
    pub id: Uuid,
    /// Display name.
    pub name: String,
    /// Optional platform restriction; `None` applies to every platform.
    #[serde(default, with = "crate::configuration::platform_serde::option")]
    pub platform: Option<Platform>,
    /// Template configuration overrides.
    pub config: ConfigPatch,
    /// Creation timestamp.
    pub created_at: DateTime<Utc>,
    /// Last update timestamp.
    pub updated_at: DateTime<Utc>,
}

impl ConfigTemplate {
    /// Validate and create a template.
    pub fn create(
        input: ConfigTemplateInput,
        now: DateTime<Utc>,
    ) -> Result<Self, ConfigurationError> {
        let template = Self {
            id: Uuid::now_v7(),
            name: input.name.trim().to_owned(),
            platform: input.platform,
            config: input.config,
            created_at: now,
            updated_at: now,
        };
        template.validate()?;
        Ok(template)
    }

    /// Validate and apply an update.
    pub fn update(
        &mut self,
        input: ConfigTemplateInput,
        now: DateTime<Utc>,
    ) -> Result<(), ConfigurationError> {
        let candidate = Self {
            id: self.id,
            name: input.name.trim().to_owned(),
            platform: input.platform,
            config: input.config,
            created_at: self.created_at,
            updated_at: now,
        };
        candidate.validate()?;
        *self = candidate;
        Ok(())
    }

    /// Validate the name and configuration.
    pub fn validate(&self) -> Result<(), ConfigurationError> {
        if self.name.is_empty() {
            return Err(ConfigurationError::field(
                "template.name",
                "name must not be empty",
            ));
        }
        if self.name.chars().count() > TEMPLATE_NAME_MAX_CHARS {
            return Err(ConfigurationError::field(
                "template.name",
                format!("name must be at most {TEMPLATE_NAME_MAX_CHARS} characters"),
            ));
        }
        self.config.validate()?;
        Ok(())
    }
}

/// Per-platform configuration override layer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlatformConfigOverride {
    /// Platform the override applies to.
    #[serde(with = "crate::configuration::platform_serde")]
    pub platform: Platform,
    /// Platform overrides layered above global defaults.
    pub config: ConfigPatch,
    /// Last update timestamp.
    pub updated_at: DateTime<Utc>,
}

impl PlatformConfigOverride {
    /// Validate and build a platform override.
    pub fn new(
        platform: Platform,
        config: ConfigPatch,
        now: DateTime<Utc>,
    ) -> Result<Self, ConfigurationError> {
        config.validate()?;
        Ok(Self {
            platform,
            config,
            updated_at: now,
        })
    }
}

/// Per-room configuration override layer and template assignment.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RoomConfigOverride {
    /// Room the override applies to.
    pub room_id: Uuid,
    /// Optional template assigned to the room.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub template_id: Option<Uuid>,
    /// Room overrides layered above template configuration.
    pub config: ConfigPatch,
    /// Last update timestamp.
    pub updated_at: DateTime<Utc>,
}

impl RoomConfigOverride {
    /// Validate and build a room override.
    pub fn new(
        room_id: Uuid,
        template_id: Option<Uuid>,
        config: ConfigPatch,
        now: DateTime<Utc>,
    ) -> Result<Self, ConfigurationError> {
        if room_id == Uuid::nil() {
            return Err(ConfigurationError::field(
                "room_id",
                "room id must not be nil",
            ));
        }
        if template_id == Some(Uuid::nil()) {
            return Err(ConfigurationError::field(
                "template_id",
                "template id must not be nil",
            ));
        }
        config.validate()?;
        Ok(Self {
            room_id,
            template_id,
            config,
            updated_at: now,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn now() -> DateTime<Utc> {
        DateTime::from_timestamp(1_700_000_000, 0).unwrap()
    }

    #[test]
    fn template_create_update_and_serialize_platform() {
        let mut template = ConfigTemplate::create(
            ConfigTemplateInput {
                name: "  Default  ".to_string(),
                platform: Some(Platform::Douyin),
                config: ConfigPatch {
                    poll_interval_secs: Some(30),
                    ..ConfigPatch::default()
                },
            },
            now(),
        )
        .unwrap();
        assert_eq!(template.name, "Default");
        assert_eq!(template.platform, Some(Platform::Douyin));
        let serialized = serde_json::to_value(&template).unwrap();
        assert_eq!(serialized["platform"], "douyin");
        let round_trip: ConfigTemplate = serde_json::from_value(serialized).unwrap();
        assert_eq!(round_trip, template);

        template
            .update(
                ConfigTemplateInput {
                    name: "Updated".to_string(),
                    platform: None,
                    config: ConfigPatch::default(),
                },
                now(),
            )
            .unwrap();
        assert_eq!(template.name, "Updated");
        assert_eq!(template.platform, None);
    }

    #[test]
    fn rejects_empty_template_name_and_invalid_config() {
        assert!(
            ConfigTemplate::create(
                ConfigTemplateInput {
                    name: "  ".to_string(),
                    platform: None,
                    config: ConfigPatch::default(),
                },
                now(),
            )
            .is_err()
        );
        assert!(
            ConfigTemplate::create(
                ConfigTemplateInput {
                    name: "bad".to_string(),
                    platform: None,
                    config: ConfigPatch {
                        poll_interval_secs: Some(0),
                        ..ConfigPatch::default()
                    },
                },
                now(),
            )
            .is_err()
        );
    }

    #[test]
    fn room_override_rejects_nil_ids() {
        assert!(RoomConfigOverride::new(Uuid::nil(), None, ConfigPatch::default(), now()).is_err());
        assert!(
            RoomConfigOverride::new(
                Uuid::now_v7(),
                Some(Uuid::nil()),
                ConfigPatch::default(),
                now()
            )
            .is_err()
        );
    }
}
