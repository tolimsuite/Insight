//! Application configuration loaded from files and environment variables.

use std::net::SocketAddr;

use serde::Deserialize;

/// Top-level application settings.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// HTTP server settings.
    pub http: HttpSettings,
}

/// HTTP server settings.
#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct HttpSettings {
    /// Local address the HTTP server binds to.
    pub bind: SocketAddr,
}

impl Default for HttpSettings {
    fn default() -> Self {
        Self {
            bind: SocketAddr::from(([127, 0, 0, 1], 8080)),
        }
    }
}

/// Errors returned while loading application settings.
#[derive(Debug, thiserror::Error)]
pub enum SettingsError {
    /// The layered configuration could not be built or deserialized.
    #[error("failed to load settings: {0}")]
    Config(#[from] config::ConfigError),
}

impl Settings {
    /// Load settings from `config/default.toml` and `INSIGHT_*` environment variables.
    pub fn load() -> Result<Self, SettingsError> {
        let _ = dotenvy::dotenv();
        let config = config::Config::builder()
            .add_source(config::File::with_name("config/default").required(false))
            .add_source(
                config::Environment::with_prefix("INSIGHT")
                    .prefix_separator("_")
                    .separator("__"),
            )
            .build()?;

        Ok(config.try_deserialize()?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_settings_bind_to_localhost() {
        let settings = Settings::default();
        assert_eq!(settings.http.bind.to_string(), "127.0.0.1:8080");
    }

    #[test]
    fn settings_deserialize_from_config() -> Result<(), config::ConfigError> {
        let config = config::Config::builder()
            .set_override("http.bind", "0.0.0.0:9000")?
            .build()?;

        let settings: Settings = config.try_deserialize()?;
        assert_eq!(settings.http.bind.to_string(), "0.0.0.0:9000");
        Ok(())
    }
}
