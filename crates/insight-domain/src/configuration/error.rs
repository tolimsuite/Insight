//! Validation errors for configuration models.

use thiserror::Error;

/// An error raised when a configuration value violates a domain invariant.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ConfigurationError {
    /// A timezone string is not a valid IANA name.
    #[error("invalid timezone `{0}`")]
    InvalidTimezone(String),
    /// A cron expression could not be parsed.
    #[error("invalid cron expression `{expression}`: {reason}")]
    InvalidCron { expression: String, reason: String },
    /// A configuration field failed validation.
    #[error("invalid configuration field `{field}`: {reason}")]
    InvalidField { field: &'static str, reason: String },
}

impl ConfigurationError {
    /// Build a field validation error.
    pub fn field(field: &'static str, reason: impl Into<String>) -> Self {
        Self::InvalidField {
            field,
            reason: reason.into(),
        }
    }
}
