//! Saved proxy configurations and proxy route selection.

use std::fmt;
use std::str::FromStr;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::ConfigurationError;

const PROXY_NAME_MAX_CHARS: usize = 128;
const PROXY_HOST_MAX_CHARS: usize = 255;
const PROXY_USERNAME_MAX_CHARS: usize = 256;
const PROXY_PASSWORD_MAX_CHARS: usize = 1024;

/// Transport scheme of a saved proxy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProxyScheme {
    /// Plain HTTP proxy.
    Http,
    /// HTTPS proxy.
    Https,
    /// SOCKS5 proxy with local DNS resolution.
    Socks5,
    /// SOCKS5 proxy with remote DNS resolution.
    Socks5h,
}

impl ProxyScheme {
    /// Stable lowercase scheme name.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Http => "http",
            Self::Https => "https",
            Self::Socks5 => "socks5",
            Self::Socks5h => "socks5h",
        }
    }
}

impl fmt::Display for ProxyScheme {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

impl FromStr for ProxyScheme {
    type Err = ConfigurationError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value.trim().to_ascii_lowercase().as_str() {
            "http" => Ok(Self::Http),
            "https" => Ok(Self::Https),
            "socks5" => Ok(Self::Socks5),
            "socks5h" => Ok(Self::Socks5h),
            other => Err(ConfigurationError::field(
                "proxy.scheme",
                format!(
                    "unsupported proxy scheme `{other}`; expected http, https, socks5 or socks5h"
                ),
            )),
        }
    }
}

/// Proxy route selected for a configuration scope or account.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProxyRoute {
    /// Inherit the route from the next lower configuration layer.
    #[default]
    Inherit,
    /// Connect directly, ignoring proxy environment variables.
    Direct,
    /// Use the process environment's proxy settings.
    System,
    /// Use a saved proxy by identifier.
    Saved(Uuid),
}

impl ProxyRoute {
    /// Whether this route defers to a lower layer.
    pub const fn is_inherit(&self) -> bool {
        matches!(self, Self::Inherit)
    }

    /// Identifier of the saved proxy, when this route selects one.
    pub const fn saved_id(&self) -> Option<Uuid> {
        match self {
            Self::Saved(id) => Some(*id),
            _ => None,
        }
    }

    /// Select this route when concrete, otherwise keep `lower`.
    pub fn resolve_over(self, lower: ProxyRoute) -> ProxyRoute {
        if self.is_inherit() { lower } else { self }
    }

    /// Stable route kind used by storage columns.
    pub const fn kind(&self) -> &'static str {
        match self {
            Self::Inherit => "inherit",
            Self::Direct => "direct",
            Self::System => "system",
            Self::Saved(_) => "saved",
        }
    }

    /// Rebuild a route from its stored kind and optional proxy identifier.
    pub fn from_parts(kind: &str, proxy_id: Option<Uuid>) -> Result<Self, ConfigurationError> {
        match (kind.trim().to_ascii_lowercase().as_str(), proxy_id) {
            ("inherit", None) => Ok(Self::Inherit),
            ("direct", None) => Ok(Self::Direct),
            ("system", None) => Ok(Self::System),
            ("saved", Some(id)) if id != Uuid::nil() => Ok(Self::Saved(id)),
            ("saved", _) => Err(ConfigurationError::field(
                "proxy_route",
                "a saved proxy route requires a proxy id",
            )),
            (kind @ ("inherit" | "direct" | "system"), Some(_)) => Err(ConfigurationError::field(
                "proxy_route",
                format!("a {kind} route must not carry a proxy id"),
            )),
            (kind, _) => Err(ConfigurationError::field(
                "proxy_route",
                format!("unknown proxy route kind `{kind}`"),
            )),
        }
    }

    /// Validate the route.
    pub fn validate(&self) -> Result<(), ConfigurationError> {
        if let Self::Saved(id) = self
            && *id == Uuid::nil()
        {
            return Err(ConfigurationError::field(
                "proxy_route",
                "saved proxy id must not be nil",
            ));
        }
        Ok(())
    }
}

/// Input used to create or update a saved proxy.
#[derive(Clone, PartialEq, Eq)]
pub struct ProxyInput {
    /// Display name.
    pub name: String,
    /// Proxy transport scheme.
    pub scheme: ProxyScheme,
    /// Proxy host without scheme or path.
    pub host: String,
    /// Proxy port.
    pub port: u16,
    /// Optional username; must be paired with a password.
    pub username: Option<String>,
    /// Optional password; omitted on update keeps the stored value.
    pub password: Option<String>,
}

impl fmt::Debug for ProxyInput {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ProxyInput")
            .field("name", &self.name)
            .field("scheme", &self.scheme)
            .field("host", &self.host)
            .field("port", &self.port)
            .field("username", &self.username)
            .field("password", &self.password.as_ref().map(|_| "<redacted>"))
            .finish()
    }
}

/// A persisted outbound proxy. Password is never serialized or shown in `Debug`.
#[derive(Clone, Serialize, Deserialize)]
pub struct SavedProxy {
    /// Stable identifier.
    pub id: Uuid,
    /// Display name.
    pub name: String,
    /// Proxy transport scheme.
    pub scheme: ProxyScheme,
    /// Proxy host without scheme or path.
    pub host: String,
    /// Proxy port.
    pub port: u16,
    /// Optional username.
    #[serde(default)]
    pub username: Option<String>,
    /// Optional password; write-only through serialization.
    #[serde(default, skip_serializing)]
    pub password: Option<String>,
    /// Creation timestamp.
    pub created_at: DateTime<Utc>,
    /// Last update timestamp.
    pub updated_at: DateTime<Utc>,
}

impl fmt::Debug for SavedProxy {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("SavedProxy")
            .field("id", &self.id)
            .field("name", &self.name)
            .field("scheme", &self.scheme)
            .field("host", &self.host)
            .field("port", &self.port)
            .field("username", &self.username)
            .field("password", &self.password.as_ref().map(|_| "<redacted>"))
            .field("created_at", &self.created_at)
            .field("updated_at", &self.updated_at)
            .finish()
    }
}

impl SavedProxy {
    /// Validate and create a saved proxy.
    pub fn create(input: ProxyInput, now: DateTime<Utc>) -> Result<Self, ConfigurationError> {
        let (username, password) = resolve_new_auth(input.username, input.password)?;
        let proxy = Self {
            id: Uuid::now_v7(),
            name: input.name.trim().to_owned(),
            scheme: input.scheme,
            host: input.host.trim().to_owned(),
            port: input.port,
            username: username.map(|value| value.trim().to_owned()),
            password,
            created_at: now,
            updated_at: now,
        };
        proxy.validate()?;
        Ok(proxy)
    }

    /// Validate and apply an update. A missing password with a username keeps the stored password;
    /// omitting both username and password clears authentication.
    pub fn update(
        &mut self,
        input: ProxyInput,
        now: DateTime<Utc>,
    ) -> Result<(), ConfigurationError> {
        let (username, password) =
            resolve_update_auth(self.password.as_deref(), input.username, input.password)?;
        let candidate = Self {
            id: self.id,
            name: input.name.trim().to_owned(),
            scheme: input.scheme,
            host: input.host.trim().to_owned(),
            port: input.port,
            username: username.map(|value| value.trim().to_owned()),
            password,
            created_at: self.created_at,
            updated_at: now,
        };
        candidate.validate()?;
        *self = candidate;
        Ok(())
    }

    /// Validate all proxy fields.
    pub fn validate(&self) -> Result<(), ConfigurationError> {
        if self.name.trim().is_empty() {
            return Err(ConfigurationError::field(
                "proxy.name",
                "name must not be empty",
            ));
        }
        if self.name.chars().count() > PROXY_NAME_MAX_CHARS {
            return Err(ConfigurationError::field(
                "proxy.name",
                format!("name must be at most {PROXY_NAME_MAX_CHARS} characters"),
            ));
        }
        validate_host(&self.host)?;
        if self.port == 0 {
            return Err(ConfigurationError::field(
                "proxy.port",
                "port must be between 1 and 65535",
            ));
        }
        validate_auth(self.username.as_deref(), self.password.as_deref())?;
        Ok(())
    }

    /// `scheme://host:port` without credentials.
    pub fn display_url(&self) -> String {
        if self.host.contains(':') && !self.host.starts_with('[') {
            format!("{}://[{}]:{}", self.scheme, self.host, self.port)
        } else {
            format!("{}://{}:{}", self.scheme, self.host, self.port)
        }
    }
}

fn resolve_new_auth(
    username: Option<String>,
    password: Option<String>,
) -> Result<(Option<String>, Option<String>), ConfigurationError> {
    match (username, password) {
        (None, None) => Ok((None, None)),
        (Some(username), Some(password)) => Ok((Some(username), Some(password))),
        (Some(_), None) => Err(ConfigurationError::field(
            "proxy.password",
            "a password is required when a username is configured",
        )),
        (None, Some(_)) => Err(ConfigurationError::field(
            "proxy.username",
            "a username is required when a password is configured",
        )),
    }
}

fn resolve_update_auth(
    existing_password: Option<&str>,
    username: Option<String>,
    password: Option<String>,
) -> Result<(Option<String>, Option<String>), ConfigurationError> {
    match (username, password) {
        (None, None) => Ok((None, None)),
        (Some(username), Some(password)) => Ok((Some(username), Some(password))),
        (Some(username), None) => match existing_password {
            Some(password) => Ok((Some(username), Some(password.to_owned()))),
            None => Err(ConfigurationError::field(
                "proxy.password",
                "a password is required when a username is configured",
            )),
        },
        (None, Some(_)) => Err(ConfigurationError::field(
            "proxy.username",
            "a username is required when a password is configured",
        )),
    }
}

fn validate_host(host: &str) -> Result<(), ConfigurationError> {
    let trimmed = host.trim();
    if trimmed.is_empty() {
        return Err(ConfigurationError::field(
            "proxy.host",
            "host must not be empty",
        ));
    }
    if trimmed.chars().count() > PROXY_HOST_MAX_CHARS {
        return Err(ConfigurationError::field(
            "proxy.host",
            format!("host must be at most {PROXY_HOST_MAX_CHARS} characters"),
        ));
    }
    if trimmed.contains("://") {
        return Err(ConfigurationError::field(
            "proxy.host",
            "host must not include a scheme",
        ));
    }
    if trimmed
        .chars()
        .any(|character| character.is_whitespace() || character.is_control())
    {
        return Err(ConfigurationError::field(
            "proxy.host",
            "host must not contain whitespace or control characters",
        ));
    }
    if trimmed
        .chars()
        .any(|character| matches!(character, '/' | '?' | '#' | '@'))
    {
        return Err(ConfigurationError::field(
            "proxy.host",
            "host must not contain a path, query, fragment or credentials",
        ));
    }
    let bracketed = trimmed.starts_with('[') || trimmed.ends_with(']');
    if bracketed && !(trimmed.starts_with('[') && trimmed.ends_with(']')) {
        return Err(ConfigurationError::field(
            "proxy.host",
            "IPv6 hosts must be wrapped in matching brackets",
        ));
    }
    Ok(())
}

fn validate_auth(username: Option<&str>, password: Option<&str>) -> Result<(), ConfigurationError> {
    match (username, password) {
        (None, None) => Ok(()),
        (Some(username), Some(password)) => {
            if username.trim().is_empty() {
                return Err(ConfigurationError::field(
                    "proxy.username",
                    "username must not be empty",
                ));
            }
            if username.chars().count() > PROXY_USERNAME_MAX_CHARS {
                return Err(ConfigurationError::field(
                    "proxy.username",
                    format!("username must be at most {PROXY_USERNAME_MAX_CHARS} characters"),
                ));
            }
            if password.chars().count() > PROXY_PASSWORD_MAX_CHARS {
                return Err(ConfigurationError::field(
                    "proxy.password",
                    format!("password must be at most {PROXY_PASSWORD_MAX_CHARS} characters"),
                ));
            }
            if username
                .chars()
                .chain(password.chars())
                .any(char::is_control)
            {
                return Err(ConfigurationError::field(
                    "proxy.credentials",
                    "proxy credentials must not contain control characters",
                ));
            }
            Ok(())
        }
        (Some(_), None) => Err(ConfigurationError::field(
            "proxy.password",
            "a password is required when a username is configured",
        )),
        (None, Some(_)) => Err(ConfigurationError::field(
            "proxy.username",
            "a username is required when a password is configured",
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input() -> ProxyInput {
        ProxyInput {
            name: " Tokyo ".to_string(),
            scheme: ProxyScheme::Socks5h,
            host: " proxy.example ".to_string(),
            port: 1080,
            username: Some("alice".to_string()),
            password: Some("super-secret".to_string()),
        }
    }

    #[test]
    fn debug_and_serialization_redact_password() {
        let now = DateTime::from_timestamp(1_700_000_000, 0).unwrap();
        let proxy = SavedProxy::create(input(), now).unwrap();
        assert_eq!(proxy.name, "Tokyo");
        assert_eq!(proxy.host, "proxy.example");
        let debug = format!("{proxy:?}");
        assert!(debug.contains("<redacted>"));
        assert!(!debug.contains("super-secret"));
        let serialized = serde_json::to_value(&proxy).unwrap();
        assert!(serialized.get("password").is_none());
        assert_eq!(serialized["scheme"], "socks5h");
        assert_eq!(proxy.display_url(), "socks5h://proxy.example:1080");
    }

    #[test]
    fn update_keeps_password_when_omitted_and_can_clear_auth() {
        let now = DateTime::from_timestamp(1_700_000_000, 0).unwrap();
        let mut proxy = SavedProxy::create(input(), now).unwrap();
        proxy
            .update(
                ProxyInput {
                    name: "Tokyo 2".to_string(),
                    scheme: ProxyScheme::Http,
                    host: "proxy2.example".to_string(),
                    port: 8080,
                    username: Some("alice".to_string()),
                    password: None,
                },
                now,
            )
            .unwrap();
        assert_eq!(proxy.password.as_deref(), Some("super-secret"));
        assert_eq!(proxy.name, "Tokyo 2");

        proxy
            .update(
                ProxyInput {
                    name: "Tokyo 2".to_string(),
                    scheme: ProxyScheme::Http,
                    host: "proxy2.example".to_string(),
                    port: 8080,
                    username: None,
                    password: None,
                },
                now,
            )
            .unwrap();
        assert_eq!(proxy.username, None);
        assert_eq!(proxy.password, None);
    }

    #[test]
    fn rejects_invalid_proxy_fields() {
        let now = DateTime::from_timestamp(1_700_000_000, 0).unwrap();
        let mut invalid = input();
        invalid.host = "http://proxy.example/path".to_string();
        assert!(SavedProxy::create(invalid, now).is_err());

        let mut invalid = input();
        invalid.username = Some("alice".to_string());
        invalid.password = None;
        assert!(SavedProxy::create(invalid, now).is_err());

        let mut invalid = input();
        invalid.port = 0;
        assert!(SavedProxy::create(invalid, now).is_err());
    }

    #[test]
    fn routes_resolve_inheritance_and_validate_saved_ids() {
        let id = Uuid::now_v7();
        let saved = ProxyRoute::Saved(id);
        assert_eq!(ProxyRoute::Inherit.resolve_over(saved.clone()), saved);
        assert_eq!(
            ProxyRoute::Direct.resolve_over(saved.clone()),
            ProxyRoute::Direct
        );
        assert!(saved.validate().is_ok());
        assert!(ProxyRoute::Saved(Uuid::nil()).validate().is_err());
        assert_eq!(
            ProxyRoute::from_parts("saved", Some(id)).unwrap(),
            ProxyRoute::Saved(id)
        );
        assert!(ProxyRoute::from_parts("saved", None).is_err());
        assert!(ProxyRoute::from_parts("direct", Some(id)).is_err());
    }
}
