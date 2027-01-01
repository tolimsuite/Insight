//! Recording schedules: weekly local-time windows, cron filters, and category filters.

use std::fmt;
use std::str::FromStr;

use chrono::{DateTime, NaiveTime, Timelike, Utc};
use jiff::Timestamp;
use jiff::tz::TimeZone;
use jiff_cron::{Schedule, TimeUnitSpec};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::ConfigurationError;

const SCHEDULE_NAME_MAX_CHARS: usize = 200;
const CATEGORY_MAX_CHARS: usize = 200;

/// Day of week used by weekly schedule windows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Weekday {
    /// Monday.
    Monday,
    /// Tuesday.
    Tuesday,
    /// Wednesday.
    Wednesday,
    /// Thursday.
    Thursday,
    /// Friday.
    Friday,
    /// Saturday.
    Saturday,
    /// Sunday.
    Sunday,
}

impl Weekday {
    /// The day before this weekday.
    pub const fn previous(self) -> Self {
        match self {
            Self::Monday => Self::Sunday,
            Self::Tuesday => Self::Monday,
            Self::Wednesday => Self::Tuesday,
            Self::Thursday => Self::Wednesday,
            Self::Friday => Self::Thursday,
            Self::Saturday => Self::Friday,
            Self::Sunday => Self::Saturday,
        }
    }

    const fn from_jiff(weekday: jiff::civil::Weekday) -> Self {
        match weekday {
            jiff::civil::Weekday::Monday => Self::Monday,
            jiff::civil::Weekday::Tuesday => Self::Tuesday,
            jiff::civil::Weekday::Wednesday => Self::Wednesday,
            jiff::civil::Weekday::Thursday => Self::Thursday,
            jiff::civil::Weekday::Friday => Self::Friday,
            jiff::civil::Weekday::Saturday => Self::Saturday,
            jiff::civil::Weekday::Sunday => Self::Sunday,
        }
    }

    /// Long English name.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Monday => "monday",
            Self::Tuesday => "tuesday",
            Self::Wednesday => "wednesday",
            Self::Thursday => "thursday",
            Self::Friday => "friday",
            Self::Saturday => "saturday",
            Self::Sunday => "sunday",
        }
    }
}

impl fmt::Display for Weekday {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

impl FromStr for Weekday {
    type Err = ConfigurationError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value.trim().to_ascii_lowercase().as_str() {
            "monday" | "mon" => Ok(Self::Monday),
            "tuesday" | "tue" => Ok(Self::Tuesday),
            "wednesday" | "wed" => Ok(Self::Wednesday),
            "thursday" | "thu" => Ok(Self::Thursday),
            "friday" | "fri" => Ok(Self::Friday),
            "saturday" | "sat" => Ok(Self::Saturday),
            "sunday" | "sun" => Ok(Self::Sunday),
            other => Err(ConfigurationError::field(
                "schedule.weekday",
                format!("unknown weekday `{other}`"),
            )),
        }
    }
}

/// A weekly local-time window. A window whose end is before its start crosses midnight
/// and belongs to the start day, so Monday 22:00-02:00 includes Tuesday 01:00.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WeeklyWindow {
    /// Days on which the window starts.
    pub days_of_week: Vec<Weekday>,
    /// Start local time (inclusive).
    pub start_time: NaiveTime,
    /// End local time (exclusive).
    pub end_time: NaiveTime,
    /// Optional IANA timezone (or `local`); omitted uses the server timezone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timezone: Option<String>,
}

impl WeeklyWindow {
    /// Build a window from already-parsed local times.
    pub fn new(
        days_of_week: Vec<Weekday>,
        start_time: NaiveTime,
        end_time: NaiveTime,
        timezone: Option<String>,
    ) -> Self {
        Self {
            days_of_week,
            start_time,
            end_time,
            timezone,
        }
    }

    /// Build a window from `HH:MM` or `HH:MM:SS` strings.
    pub fn from_hhmm(
        days_of_week: Vec<Weekday>,
        start_time: &str,
        end_time: &str,
        timezone: Option<String>,
    ) -> Result<Self, ConfigurationError> {
        let start_time = parse_local_time(start_time)?;
        let end_time = parse_local_time(end_time)?;
        let window = Self::new(days_of_week, start_time, end_time, timezone);
        window.validate()?;
        Ok(window)
    }

    /// Validate days, time bounds, and timezone.
    pub fn validate(&self) -> Result<(), ConfigurationError> {
        if self.days_of_week.is_empty() {
            return Err(ConfigurationError::field(
                "schedule.days_of_week",
                "a weekly window needs at least one weekday",
            ));
        }
        let mut seen = std::collections::HashSet::with_capacity(self.days_of_week.len());
        for day in &self.days_of_week {
            if !seen.insert(*day) {
                return Err(ConfigurationError::field(
                    "schedule.days_of_week",
                    "weekdays in a weekly window must be unique",
                ));
            }
        }
        if self.start_time == self.end_time {
            return Err(ConfigurationError::field(
                "schedule.window",
                "window start and end times must differ",
            ));
        }
        if let Some(timezone) = &self.timezone {
            parse_timezone(timezone)?;
        }
        Ok(())
    }

    fn matches(
        &self,
        timestamp: Timestamp,
        server_timezone: &str,
    ) -> Result<bool, ConfigurationError> {
        let timezone_name = self.timezone.as_deref().unwrap_or(server_timezone);
        let timezone = parse_timezone(timezone_name)?;
        let local = timezone.to_datetime(timestamp);
        let weekday = Weekday::from_jiff(local.weekday());
        let current_seconds = u32::from(local.hour() as u8) * 3600
            + u32::from(local.minute() as u8) * 60
            + u32::from(local.second() as u8);
        let start = self.start_time.num_seconds_from_midnight();
        let end = self.end_time.num_seconds_from_midnight();

        if start < end {
            Ok(self.days_of_week.contains(&weekday)
                && current_seconds >= start
                && current_seconds < end)
        } else {
            let starts_today = self.days_of_week.contains(&weekday) && current_seconds >= start;
            let continues_from_previous =
                self.days_of_week.contains(&weekday.previous()) && current_seconds < end;
            Ok(starts_today || continues_from_previous)
        }
    }
}

/// Parse `HH:MM` or `HH:MM:SS` into a local time.
pub fn parse_local_time(value: &str) -> Result<NaiveTime, ConfigurationError> {
    let trimmed = value.trim();
    NaiveTime::parse_from_str(trimmed, "%H:%M:%S")
        .or_else(|_| NaiveTime::parse_from_str(trimmed, "%H:%M"))
        .map_err(|_| {
            ConfigurationError::field(
                "schedule.time",
                format!("`{value}` is not a valid HH:MM or HH:MM:SS local time"),
            )
        })
}

/// Input used to create or update a recording schedule.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct RecordingScheduleInput {
    /// Display name.
    pub name: String,
    /// Whether the schedule is active.
    pub enabled: bool,
    /// Weekly local-time windows; empty disables this filter.
    pub weekly_windows: Vec<WeeklyWindow>,
    /// Optional cron expression filter.
    pub cron_expression: Option<String>,
    /// Optional IANA timezone for the cron expression; omitted uses the server timezone.
    pub cron_timezone: Option<String>,
    /// Allowed categories; empty allows any category.
    pub categories: Vec<String>,
}

impl Default for RecordingScheduleInput {
    fn default() -> Self {
        Self {
            name: String::new(),
            enabled: true,
            weekly_windows: Vec::new(),
            cron_expression: None,
            cron_timezone: None,
            categories: Vec::new(),
        }
    }
}

/// A stored recording schedule. No filters means all times and categories are allowed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecordingSchedule {
    /// Stable identifier.
    pub id: Uuid,
    /// Display name.
    pub name: String,
    /// Whether the schedule is active.
    #[serde(default = "default_enabled")]
    pub enabled: bool,
    /// Weekly local-time windows.
    #[serde(default)]
    pub weekly_windows: Vec<WeeklyWindow>,
    /// Optional cron expression filter.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cron_expression: Option<String>,
    /// Optional timezone for the cron expression.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cron_timezone: Option<String>,
    /// Allowed categories; empty allows any category.
    #[serde(default)]
    pub categories: Vec<String>,
    /// Creation timestamp.
    pub created_at: DateTime<Utc>,
    /// Last update timestamp.
    pub updated_at: DateTime<Utc>,
}

fn default_enabled() -> bool {
    true
}

impl RecordingSchedule {
    /// Validate and create a schedule.
    pub fn create(
        input: RecordingScheduleInput,
        now: DateTime<Utc>,
    ) -> Result<Self, ConfigurationError> {
        let normalized = normalize_input(input)?;
        let schedule = Self {
            id: Uuid::now_v7(),
            name: normalized.name,
            enabled: normalized.enabled,
            weekly_windows: normalized.weekly_windows,
            cron_expression: normalized.cron_expression,
            cron_timezone: normalized.cron_timezone,
            categories: normalized.categories,
            created_at: now,
            updated_at: now,
        };
        schedule.validate()?;
        Ok(schedule)
    }

    /// Validate and apply an update.
    pub fn update(
        &mut self,
        input: RecordingScheduleInput,
        now: DateTime<Utc>,
    ) -> Result<(), ConfigurationError> {
        let normalized = normalize_input(input)?;
        let candidate = Self {
            id: self.id,
            name: normalized.name,
            enabled: normalized.enabled,
            weekly_windows: normalized.weekly_windows,
            cron_expression: normalized.cron_expression,
            cron_timezone: normalized.cron_timezone,
            categories: normalized.categories,
            created_at: self.created_at,
            updated_at: now,
        };
        candidate.validate()?;
        *self = candidate;
        Ok(())
    }

    /// Validate name, weekly windows, cron expression, timezone, and categories.
    pub fn validate(&self) -> Result<(), ConfigurationError> {
        if self.name.trim().is_empty() {
            return Err(ConfigurationError::field(
                "schedule.name",
                "name must not be empty",
            ));
        }
        if self.name.chars().count() > SCHEDULE_NAME_MAX_CHARS {
            return Err(ConfigurationError::field(
                "schedule.name",
                format!("name must be at most {SCHEDULE_NAME_MAX_CHARS} characters"),
            ));
        }
        for window in &self.weekly_windows {
            window.validate()?;
        }
        if let Some(expression) = &self.cron_expression {
            validate_cron_expression(expression)?;
        }
        if let Some(timezone) = &self.cron_timezone {
            parse_timezone(timezone)?;
        }
        for category in &self.categories {
            if category.trim().is_empty() {
                return Err(ConfigurationError::field(
                    "schedule.categories",
                    "category names must not be empty",
                ));
            }
            if category.chars().count() > CATEGORY_MAX_CHARS {
                return Err(ConfigurationError::field(
                    "schedule.categories",
                    format!("category names must be at most {CATEGORY_MAX_CHARS} characters"),
                ));
            }
        }
        Ok(())
    }

    /// Whether recording is allowed at `now_utc`. Invalid input evaluates to `false`.
    pub fn is_allowed(
        &self,
        now_utc: DateTime<Utc>,
        live_category: Option<&str>,
        server_timezone: &str,
    ) -> bool {
        self.try_is_allowed(now_utc, live_category, server_timezone)
            .unwrap_or(false)
    }

    /// Checked form of [`Self::is_allowed`] that reports invalid timezones or cron expressions.
    pub fn try_is_allowed(
        &self,
        now_utc: DateTime<Utc>,
        live_category: Option<&str>,
        server_timezone: &str,
    ) -> Result<bool, ConfigurationError> {
        if !self.enabled {
            return Ok(false);
        }
        let has_filters = !self.weekly_windows.is_empty()
            || self.cron_expression.is_some()
            || !self.categories.is_empty();
        if !has_filters {
            return Ok(true);
        }

        let timestamp = chrono_to_jiff(now_utc)?;

        if !self.weekly_windows.is_empty() {
            let mut matched = false;
            for window in &self.weekly_windows {
                if window.matches(timestamp, server_timezone)? {
                    matched = true;
                    break;
                }
            }
            if !matched {
                return Ok(false);
            }
        }

        if let Some(expression) = &self.cron_expression {
            let timezone_name = self.cron_timezone.as_deref().unwrap_or(server_timezone);
            if !cron_matches_minute(expression, timezone_name, timestamp)? {
                return Ok(false);
            }
        }

        if !self.categories.is_empty() {
            let Some(live_category) = live_category else {
                return Ok(false);
            };
            let matched = self
                .categories
                .iter()
                .any(|allowed| allowed.trim().eq_ignore_ascii_case(live_category.trim()));
            if !matched {
                return Ok(false);
            }
        }

        Ok(true)
    }
}

fn normalize_input(
    input: RecordingScheduleInput,
) -> Result<RecordingScheduleInput, ConfigurationError> {
    let name = input.name.trim().to_owned();
    let cron_expression = input.cron_expression.map(|value| value.trim().to_owned());
    let cron_timezone = input.cron_timezone.map(|value| value.trim().to_owned());
    let categories = input
        .categories
        .into_iter()
        .map(|value| value.trim().to_owned())
        .collect::<Vec<_>>();
    let weekly_windows = input
        .weekly_windows
        .into_iter()
        .map(|mut window| {
            window.timezone = window.timezone.map(|value| value.trim().to_owned());
            window
        })
        .collect();
    Ok(RecordingScheduleInput {
        name,
        enabled: input.enabled,
        weekly_windows,
        cron_expression,
        cron_timezone,
        categories,
    })
}

fn validate_cron_expression(expression: &str) -> Result<(), ConfigurationError> {
    if expression.trim().is_empty() {
        return Err(ConfigurationError::field(
            "schedule.cron_expression",
            "cron expression must not be empty",
        ));
    }
    Schedule::from_str(expression).map_err(|error| ConfigurationError::InvalidCron {
        expression: expression.to_owned(),
        reason: error.to_string(),
    })?;
    Ok(())
}

fn parse_timezone(name: &str) -> Result<TimeZone, ConfigurationError> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err(ConfigurationError::InvalidTimezone(name.to_owned()));
    }
    if trimmed.eq_ignore_ascii_case("local") {
        return Ok(TimeZone::system());
    }
    TimeZone::get(trimmed).map_err(|_| ConfigurationError::InvalidTimezone(name.to_owned()))
}

fn chrono_to_jiff(value: DateTime<Utc>) -> Result<Timestamp, ConfigurationError> {
    Timestamp::new(value.timestamp(), value.timestamp_subsec_nanos() as i32).map_err(|_| {
        ConfigurationError::field("schedule.now", "timestamp is outside the supported range")
    })
}

fn cron_matches_minute(
    expression: &str,
    timezone_name: &str,
    timestamp: Timestamp,
) -> Result<bool, ConfigurationError> {
    let schedule =
        Schedule::from_str(expression).map_err(|error| ConfigurationError::InvalidCron {
            expression: expression.to_owned(),
            reason: error.to_string(),
        })?;
    let timezone = parse_timezone(timezone_name)?;
    let local = timezone.to_datetime(timestamp);
    Ok(schedule.minutes().includes(local.minute() as u32)
        && schedule.hours().includes(local.hour() as u32)
        && schedule.days_of_month().includes(local.day() as u32)
        && schedule.months().includes(local.month() as u32)
        && schedule
            .days_of_week()
            .includes(local.weekday().to_sunday_one_offset() as u32)
        && schedule.years().includes(local.year() as u32))
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    fn utc(year: i32, month: u32, day: u32, hour: u32, minute: u32, second: u32) -> DateTime<Utc> {
        Utc.with_ymd_and_hms(year, month, day, hour, minute, second)
            .single()
            .unwrap()
    }

    fn make_schedule(input: RecordingScheduleInput) -> RecordingSchedule {
        RecordingSchedule::create(input, utc(2024, 1, 1, 0, 0, 0)).unwrap()
    }

    #[test]
    fn no_filters_allows_everything() {
        let schedule = make_schedule(RecordingScheduleInput {
            name: "always".to_string(),
            ..RecordingScheduleInput::default()
        });
        assert!(schedule.is_allowed(utc(2024, 12, 2, 12, 0, 0), None, "UTC"));
        assert!(schedule.is_allowed(utc(2024, 12, 2, 12, 0, 0), Some("game"), "UTC"));
    }

    #[test]
    fn disabled_schedule_never_allows() {
        let schedule = make_schedule(RecordingScheduleInput {
            name: "disabled".to_string(),
            enabled: false,
            ..RecordingScheduleInput::default()
        });
        assert!(!schedule.is_allowed(utc(2024, 12, 2, 12, 0, 0), None, "UTC"));
    }

    #[test]
    fn weekly_window_matches_days_and_crosses_midnight() {
        let window = WeeklyWindow::from_hhmm(
            vec![Weekday::Monday],
            "22:00",
            "02:00",
            Some("UTC".to_string()),
        )
        .unwrap();
        let schedule = make_schedule(RecordingScheduleInput {
            name: "night".to_string(),
            weekly_windows: vec![window],
            ..RecordingScheduleInput::default()
        });

        // 2024-12-02 is a Monday, 2024-12-03 is a Tuesday.
        assert!(schedule.is_allowed(utc(2024, 12, 2, 22, 0, 0), None, "UTC"));
        assert!(schedule.is_allowed(utc(2024, 12, 2, 23, 59, 59), None, "UTC"));
        assert!(schedule.is_allowed(utc(2024, 12, 3, 1, 30, 0), None, "UTC"));
        assert!(!schedule.is_allowed(utc(2024, 12, 3, 2, 0, 0), None, "UTC"));
        assert!(!schedule.is_allowed(utc(2024, 12, 2, 21, 59, 59), None, "UTC"));
        // Tuesday evening is not part of a Monday window.
        assert!(!schedule.is_allowed(utc(2024, 12, 3, 22, 30, 0), None, "UTC"));
    }

    #[test]
    fn weekly_window_uses_window_timezone_or_server_timezone() {
        let window = WeeklyWindow::from_hhmm(
            vec![Weekday::Monday],
            "20:00",
            "23:00",
            Some("Asia/Shanghai".to_string()),
        )
        .unwrap();
        let schedule = make_schedule(RecordingScheduleInput {
            name: "shanghai evening".to_string(),
            weekly_windows: vec![window],
            ..RecordingScheduleInput::default()
        });
        // Monday 12:30 UTC is Monday 20:30 in Asia/Shanghai.
        assert!(schedule.is_allowed(utc(2024, 12, 2, 12, 30, 0), None, "UTC"));
        assert!(!schedule.is_allowed(utc(2024, 12, 2, 16, 0, 0), None, "UTC"));

        let server_window =
            WeeklyWindow::from_hhmm(vec![Weekday::Monday], "20:00", "23:00", None).unwrap();
        let server_schedule = make_schedule(RecordingScheduleInput {
            name: "server timezone".to_string(),
            weekly_windows: vec![server_window],
            ..RecordingScheduleInput::default()
        });
        assert!(server_schedule.is_allowed(utc(2024, 12, 2, 12, 30, 0), None, "Asia/Shanghai"));
        assert!(!server_schedule.is_allowed(utc(2024, 12, 2, 13, 0, 0), None, "UTC"));
    }

    #[test]
    fn cron_filter_matches_expected_minute_and_timezone() {
        let schedule = make_schedule(RecordingScheduleInput {
            name: "saturday".to_string(),
            cron_expression: Some("0 0 20 * * Sat".to_string()),
            cron_timezone: Some("UTC".to_string()),
            ..RecordingScheduleInput::default()
        });
        // 2024-12-07 was a Saturday.
        assert!(schedule.is_allowed(utc(2024, 12, 7, 20, 0, 10), None, "UTC"));
        assert!(!schedule.is_allowed(utc(2024, 12, 7, 20, 1, 0), None, "UTC"));
        assert!(!schedule.is_allowed(utc(2024, 12, 8, 20, 0, 10), None, "UTC"));

        let local = make_schedule(RecordingScheduleInput {
            name: "cron shanghai".to_string(),
            cron_expression: Some("0 0 4 * * *".to_string()),
            cron_timezone: Some("Asia/Shanghai".to_string()),
            ..RecordingScheduleInput::default()
        });
        // 20:00 UTC is 04:00 the next day in Asia/Shanghai.
        assert!(local.is_allowed(utc(2024, 12, 7, 20, 0, 10), None, "UTC"));
        // Falls back to the server timezone when cron_timezone is omitted.
        let server = make_schedule(RecordingScheduleInput {
            name: "cron server".to_string(),
            cron_expression: Some("0 0 4 * * *".to_string()),
            ..RecordingScheduleInput::default()
        });
        assert!(server.is_allowed(utc(2024, 12, 7, 20, 0, 10), None, "Asia/Shanghai"));
        assert!(!server.is_allowed(utc(2024, 12, 7, 20, 0, 10), None, "UTC"));
    }

    #[test]
    fn category_filter_is_case_insensitive_and_combines_with_other_filters() {
        let schedule = make_schedule(RecordingScheduleInput {
            name: "category".to_string(),
            categories: vec!["Gaming".to_string()],
            ..RecordingScheduleInput::default()
        });
        assert!(schedule.is_allowed(utc(2024, 12, 2, 12, 0, 0), Some("gaming"), "UTC"));
        assert!(!schedule.is_allowed(utc(2024, 12, 2, 12, 0, 0), Some("talk"), "UTC"));
        assert!(!schedule.is_allowed(utc(2024, 12, 2, 12, 0, 0), None, "UTC"));

        let combined = make_schedule(RecordingScheduleInput {
            name: "combined".to_string(),
            weekly_windows: vec![
                WeeklyWindow::from_hhmm(vec![Weekday::Monday], "18:00", "22:00", None).unwrap(),
            ],
            cron_expression: Some("0 0 20 * * *".to_string()),
            categories: vec!["gaming".to_string()],
            ..RecordingScheduleInput::default()
        });
        // 2024-12-02 Monday: matches weekly window and cron at 20:00, but category wrong.
        assert!(!combined.is_allowed(utc(2024, 12, 2, 20, 0, 0), Some("talk"), "UTC"));
        assert!(combined.is_allowed(utc(2024, 12, 2, 20, 0, 0), Some("Gaming"), "UTC"));
        assert!(!combined.is_allowed(utc(2024, 12, 2, 19, 0, 0), Some("gaming"), "UTC"));
    }

    #[test]
    fn validates_timezone_windows_and_cron() {
        let now = utc(2024, 1, 1, 0, 0, 0);
        let invalid_timezone = RecordingScheduleInput {
            name: "bad".to_string(),
            weekly_windows: vec![WeeklyWindow::new(
                vec![Weekday::Monday],
                NaiveTime::from_hms_opt(10, 0, 0).unwrap(),
                NaiveTime::from_hms_opt(12, 0, 0).unwrap(),
                Some("Mars/Olympus".to_string()),
            )],
            ..RecordingScheduleInput::default()
        };
        assert!(RecordingSchedule::create(invalid_timezone, now).is_err());

        let invalid_window = WeeklyWindow::new(
            vec![],
            NaiveTime::from_hms_opt(10, 0, 0).unwrap(),
            NaiveTime::from_hms_opt(12, 0, 0).unwrap(),
            None,
        );
        assert!(invalid_window.validate().is_err());

        let same_time = WeeklyWindow::new(
            vec![Weekday::Monday],
            NaiveTime::from_hms_opt(10, 0, 0).unwrap(),
            NaiveTime::from_hms_opt(10, 0, 0).unwrap(),
            None,
        );
        assert!(same_time.validate().is_err());

        let invalid_cron = RecordingScheduleInput {
            name: "bad cron".to_string(),
            cron_expression: Some("not a cron".to_string()),
            ..RecordingScheduleInput::default()
        };
        assert!(RecordingSchedule::create(invalid_cron, now).is_err());

        let invalid_cron_tz = RecordingScheduleInput {
            name: "bad cron tz".to_string(),
            cron_expression: Some("0 0 20 * * *".to_string()),
            cron_timezone: Some("Invalid/Zone".to_string()),
            ..RecordingScheduleInput::default()
        };
        assert!(RecordingSchedule::create(invalid_cron_tz, now).is_err());
    }

    #[test]
    fn invalid_server_timezone_fails_checked_evaluation() {
        let schedule = make_schedule(RecordingScheduleInput {
            name: "always".to_string(),
            ..RecordingScheduleInput::default()
        });
        // No filters do not need to resolve a timezone.
        assert!(schedule.is_allowed(utc(2024, 12, 2, 12, 0, 0), None, "invalid"));
        let filtered = make_schedule(RecordingScheduleInput {
            name: "window".to_string(),
            weekly_windows: vec![
                WeeklyWindow::from_hhmm(vec![Weekday::Monday], "10:00", "12:00", None).unwrap(),
            ],
            ..RecordingScheduleInput::default()
        });
        assert!(
            filtered
                .try_is_allowed(utc(2024, 12, 2, 10, 30, 0), None, "Not/AZone")
                .is_err()
        );
        assert!(!filtered.is_allowed(utc(2024, 12, 2, 10, 30, 0), None, "Not/AZone"));
    }
}
