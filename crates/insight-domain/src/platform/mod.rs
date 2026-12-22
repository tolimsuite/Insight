//! Live-stream platform selection.

use std::fmt;
use std::str::FromStr;

use crate::error::DomainError;

/// The streaming platforms supported by Insight.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Platform {
    /// Douyin live rooms.
    Douyin,
}

impl Platform {
    /// Stable identifier stored in the database and API DTOs.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Douyin => "douyin",
        }
    }
}

impl fmt::Display for Platform {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

impl FromStr for Platform {
    type Err = DomainError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        let trimmed = value.trim();
        if trimmed.is_empty() {
            return Err(DomainError::Empty { field: "platform" });
        }
        if trimmed.eq_ignore_ascii_case("douyin") {
            return Ok(Self::Douyin);
        }
        Err(DomainError::UnsupportedPlatform(trimmed.to_string()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn supports_only_douyin_for_now() {
        assert_eq!("douyin".parse::<Platform>(), Ok(Platform::Douyin));
        assert_eq!(Platform::Douyin.as_str(), "douyin");
    }

    #[test]
    fn rejects_unsupported_platforms() {
        let error = "kuaishou"
            .parse::<Platform>()
            .expect_err("kuaishou is not supported");
        assert_eq!(
            error,
            DomainError::UnsupportedPlatform("kuaishou".to_string())
        );
    }
}
