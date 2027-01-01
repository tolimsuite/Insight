//! Serde helpers for the platform identifier used in configuration models.

use serde::{Deserialize, Deserializer, Serializer};

use crate::platform::Platform;

/// Serialize a [`Platform`] as its stable lowercase identifier.
pub fn serialize<S>(platform: &Platform, serializer: S) -> Result<S::Ok, S::Error>
where
    S: Serializer,
{
    serializer.serialize_str(platform.as_str())
}

/// Deserialize a [`Platform`] from its stable identifier.
pub fn deserialize<'de, D>(deserializer: D) -> Result<Platform, D::Error>
where
    D: Deserializer<'de>,
{
    let value = String::deserialize(deserializer)?;
    value.parse::<Platform>().map_err(serde::de::Error::custom)
}

/// Serde helpers for an optional platform value.
pub mod option {
    use super::*;

    /// Serialize an optional platform as a string or null.
    pub fn serialize<S>(platform: &Option<Platform>, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        match platform {
            Some(platform) => serializer.serialize_some(&platform.as_str()),
            None => serializer.serialize_none(),
        }
    }

    /// Deserialize an optional platform from a string or null.
    pub fn deserialize<'de, D>(deserializer: D) -> Result<Option<Platform>, D::Error>
    where
        D: Deserializer<'de>,
    {
        let value = Option::<String>::deserialize(deserializer)?;
        value
            .map(|value| value.parse::<Platform>().map_err(serde::de::Error::custom))
            .transpose()
    }
}
