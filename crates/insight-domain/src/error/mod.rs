//! Domain validation errors.

use thiserror::Error;

/// An error raised when a domain invariant is violated.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum DomainError {
    /// A required text field was empty after trimming.
    #[error("field `{field}` must not be empty")]
    Empty { field: &'static str },
    /// A text field exceeded its maximum length.
    #[error("field `{field}` must be at most {max} characters")]
    TooLong { field: &'static str, max: usize },
    /// A numeric field is outside its allowed range.
    #[error("field `{field}` must be between {min} and {max}")]
    OutOfRange {
        field: &'static str,
        min: u32,
        max: u32,
    },
    /// A text field does not match its required format.
    #[error("field `{field}` has an invalid format: {reason}")]
    InvalidFormat {
        field: &'static str,
        reason: &'static str,
    },
    /// The platform is not known to this build.
    #[error("unsupported platform `{0}`; only `douyin` is supported")]
    UnsupportedPlatform(String),
    /// A live session has already been closed.
    #[error("live session has already ended")]
    SessionAlreadyEnded,
    /// A live session cannot end before it starts.
    #[error("live session end time must not be before its last live observation")]
    InvalidSessionEnd,
    /// An observation belongs before the session it describes.
    #[error("observation time must not be before the live session start time")]
    InvalidObservationTime,
    /// A snapshot refers to a live session from a different room.
    #[error("live session does not belong to this room")]
    RoomSessionMismatch,
}

impl DomainError {
    /// Stable machine-readable error code for the API contract.
    pub const fn code(&self) -> &'static str {
        match self {
            Self::Empty { .. } | Self::TooLong { .. } => "FIELD_LENGTH_INVALID",
            Self::OutOfRange { .. } => "FIELD_OUT_OF_RANGE",
            Self::InvalidFormat { .. } => "FIELD_FORMAT_INVALID",
            Self::UnsupportedPlatform(_) => "UNSUPPORTED_PLATFORM",
            Self::SessionAlreadyEnded => "LIVE_SESSION_ALREADY_ENDED",
            Self::InvalidSessionEnd => "INVALID_SESSION_END",
            Self::InvalidObservationTime | Self::RoomSessionMismatch => "INVALID_OBSERVATION",
        }
    }
}
