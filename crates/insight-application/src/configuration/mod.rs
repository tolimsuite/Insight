//! Configuration management, effective configuration resolution, schedules, and account selection.

pub mod repository;
pub mod selector;
pub mod service;

pub use repository::ConfigurationRepository;
pub use selector::{AccountPoolSelection, AccountPoolSelector, ScheduleChecker};
pub use service::{ConfigurationService, ConfigurationServiceError};

#[cfg(test)]
mod tests;
