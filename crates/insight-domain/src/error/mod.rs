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
    #[error("live session end time must not be before its start time")]
    InvalidSessionEnd,
    /// An observation belongs before the session it describes.
    #[error("observation time must not be before the live session start time")]
    InvalidObservationTime,
}
