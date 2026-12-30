//! Endpoint device management, employee binding, and agent ingestion models.

use std::collections::BTreeMap;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use uuid::Uuid;

use crate::error::DomainError;

/// Maximum decoded screenshot size accepted by configuration.
pub const MAX_SCREENSHOT_BYTES_LIMIT: usize = 16_777_216;
/// Maximum number of events in one agent upload batch.
pub const MAX_AGENT_EVENT_BATCH: usize = 200;
/// Maximum serialized size of one event's `details` object.
pub const MAX_EVENT_DETAILS_BYTES: usize = 16_384;

const SENSITIVE_EXTENSIONS_DEFAULT: &[&str] = &[
    "doc", "docx", "xls", "xlsx", "ppt", "pptx", "pdf", "csv", "txt", "zip", "rar", "7z", "pem",
    "key", "env", "sql",
];

/// Shared endpoint capture policy with contract defaults.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct EndpointPolicy {
    /// Whether endpoint capture is enabled.
    pub capture_enabled: bool,
    /// Whether activity tracking is enabled.
    pub activity_enabled: bool,
    /// Activity sampling interval in seconds.
    pub activity_interval_secs: u64,
    /// Whether process tracking is enabled.
    pub process_tracking_enabled: bool,
    /// Whether communication tracking is enabled.
    pub communication_tracking_enabled: bool,
    /// Whether internet tracking is enabled.
    pub internet_tracking_enabled: bool,
    /// Whether domain access policy is enabled.
    pub domain_policy_enabled: bool,
    /// Normalized blocked domain rules.
    pub blocked_domains: Vec<String>,
    /// Normalized allowed domain rules; non-empty enables allowlist mode.
    pub allowed_domains: Vec<String>,
    /// Whether screen recording is enabled.
    pub screen_recording_enabled: bool,
    /// Recording frame interval in seconds.
    pub recording_frame_interval_secs: u64,
    /// Whether DLP is enabled.
    pub dlp_enabled: bool,
    /// Whether clipboard DLP is enabled.
    pub clipboard_dlp_enabled: bool,
    /// Whether sensitive clipboard content is blocked.
    pub block_sensitive_clipboard: bool,
    /// File extensions considered sensitive.
    pub sensitive_extensions: Vec<String>,
    /// Keywords considered sensitive.
    pub sensitive_keywords: Vec<String>,
    /// Watched directories; empty uses platform defaults.
    pub watched_directories: Vec<String>,
    /// Whether remote assistance is enabled.
    pub remote_assistance_enabled: bool,
}

impl Default for EndpointPolicy {
    fn default() -> Self {
        Self {
            capture_enabled: true,
            activity_enabled: true,
            activity_interval_secs: 10,
            process_tracking_enabled: true,
            communication_tracking_enabled: true,
            internet_tracking_enabled: true,
            domain_policy_enabled: false,
            blocked_domains: Vec::new(),
            allowed_domains: Vec::new(),
            screen_recording_enabled: false,
            recording_frame_interval_secs: 10,
            dlp_enabled: true,
            clipboard_dlp_enabled: true,
            block_sensitive_clipboard: false,
            sensitive_extensions: SENSITIVE_EXTENSIONS_DEFAULT
                .iter()
                .map(|extension| (*extension).to_string())
                .collect(),
            sensitive_keywords: Vec::new(),
            watched_directories: Vec::new(),
            remote_assistance_enabled: true,
        }
    }
}

/// Partial policy patch where omitted fields keep their current values.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct EndpointPolicyPatch {
    /// Whether endpoint capture is enabled.
    pub capture_enabled: Option<bool>,
    /// Whether activity tracking is enabled.
    pub activity_enabled: Option<bool>,
    /// Activity sampling interval in seconds.
    pub activity_interval_secs: Option<u64>,
    /// Whether process tracking is enabled.
    pub process_tracking_enabled: Option<bool>,
    /// Whether communication tracking is enabled.
    pub communication_tracking_enabled: Option<bool>,
    /// Whether internet tracking is enabled.
    pub internet_tracking_enabled: Option<bool>,
    /// Whether domain access policy is enabled.
    pub domain_policy_enabled: Option<bool>,
    /// Normalized blocked domain rules.
    pub blocked_domains: Option<Vec<String>>,
    /// Normalized allowed domain rules; non-empty enables allowlist mode.
    pub allowed_domains: Option<Vec<String>>,
    /// Whether screen recording is enabled.
    pub screen_recording_enabled: Option<bool>,
    /// Recording frame interval in seconds.
    pub recording_frame_interval_secs: Option<u64>,
    /// Whether DLP is enabled.
    pub dlp_enabled: Option<bool>,
    /// Whether clipboard DLP is enabled.
    pub clipboard_dlp_enabled: Option<bool>,
    /// Whether sensitive clipboard content is blocked.
    pub block_sensitive_clipboard: Option<bool>,
    /// File extensions considered sensitive.
    pub sensitive_extensions: Option<Vec<String>>,
    /// Keywords considered sensitive.
    pub sensitive_keywords: Option<Vec<String>>,
    /// Watched directories; empty uses platform defaults.
    pub watched_directories: Option<Vec<String>>,
    /// Whether remote assistance is enabled.
    pub remote_assistance_enabled: Option<bool>,
}

impl EndpointPolicy {
    /// Validate all ranges and list contents.
    pub fn validate(&self) -> Result<(), DomainError> {
        validate_interval(
            "activity_interval_secs",
            self.activity_interval_secs,
            5,
            3_600,
        )?;
        validate_interval(
            "recording_frame_interval_secs",
            self.recording_frame_interval_secs,
            2,
            120,
        )?;
        if self.sensitive_extensions.len() > 64 {
            return Err(DomainError::InvalidFormat {
                field: "sensitive_extensions",
                reason: "must contain at most 64 entries",
            });
        }
        for extension in &self.sensitive_extensions {
            let length = extension.chars().count();
            if length == 0 {
                return Err(DomainError::Empty {
                    field: "sensitive_extensions",
                });
            }
            if length > 16 {
                return Err(DomainError::TooLong {
                    field: "sensitive_extensions",
                    max: 16,
                });
            }
            if extension.starts_with('.') || extension.chars().any(char::is_uppercase) {
                return Err(DomainError::InvalidFormat {
                    field: "sensitive_extensions",
                    reason: "entries must be lowercase and must not start with a dot",
                });
            }
        }
        if self.sensitive_keywords.len() > 64 {
            return Err(DomainError::InvalidFormat {
                field: "sensitive_keywords",
                reason: "must contain at most 64 entries",
            });
        }
        for keyword in &self.sensitive_keywords {
            let length = keyword.chars().count();
            if length == 0 {
                return Err(DomainError::Empty {
                    field: "sensitive_keywords",
                });
            }
            if length > 128 {
                return Err(DomainError::TooLong {
                    field: "sensitive_keywords",
                    max: 128,
                });
            }
        }
        if self.watched_directories.len() > 16 {
            return Err(DomainError::InvalidFormat {
                field: "watched_directories",
                reason: "must contain at most 16 entries",
            });
        }
        for directory in &self.watched_directories {
            let length = directory.chars().count();
            if length == 0 {
                return Err(DomainError::Empty {
                    field: "watched_directories",
                });
            }
            if length > 1_024 {
                return Err(DomainError::TooLong {
                    field: "watched_directories",
                    max: 1_024,
                });
            }
        }
        normalize_domain_rules("blocked_domains", &self.blocked_domains)?;
        normalize_domain_rules("allowed_domains", &self.allowed_domains)?;
        Ok(())
    }

    /// Normalize domain rule lists and validate the policy.
    pub fn normalized(mut self) -> Result<Self, DomainError> {
        self.blocked_domains = normalize_domain_rules("blocked_domains", &self.blocked_domains)?;
        self.allowed_domains = normalize_domain_rules("allowed_domains", &self.allowed_domains)?;
        self.validate()?;
        Ok(self)
    }

    /// Merge a partial patch onto a copy of this policy and validate the result.
    pub fn merged(&self, patch: &EndpointPolicyPatch) -> Result<Self, DomainError> {
        let mut merged = self.clone();
        if let Some(value) = patch.capture_enabled {
            merged.capture_enabled = value;
        }
        if let Some(value) = patch.activity_enabled {
            merged.activity_enabled = value;
        }
        if let Some(value) = patch.activity_interval_secs {
            merged.activity_interval_secs = value;
        }
        if let Some(value) = patch.process_tracking_enabled {
            merged.process_tracking_enabled = value;
        }
        if let Some(value) = patch.communication_tracking_enabled {
            merged.communication_tracking_enabled = value;
        }
        if let Some(value) = patch.internet_tracking_enabled {
            merged.internet_tracking_enabled = value;
        }
        if let Some(value) = patch.domain_policy_enabled {
            merged.domain_policy_enabled = value;
        }
        if let Some(value) = &patch.blocked_domains {
            merged.blocked_domains = value.clone();
        }
        if let Some(value) = &patch.allowed_domains {
            merged.allowed_domains = value.clone();
        }
        if let Some(value) = patch.screen_recording_enabled {
            merged.screen_recording_enabled = value;
        }
        if let Some(value) = patch.recording_frame_interval_secs {
            merged.recording_frame_interval_secs = value;
        }
        if let Some(value) = patch.dlp_enabled {
            merged.dlp_enabled = value;
        }
        if let Some(value) = patch.clipboard_dlp_enabled {
            merged.clipboard_dlp_enabled = value;
        }
        if let Some(value) = patch.block_sensitive_clipboard {
            merged.block_sensitive_clipboard = value;
        }
        if let Some(value) = &patch.sensitive_extensions {
            merged.sensitive_extensions = value.clone();
        }
        if let Some(value) = &patch.sensitive_keywords {
            merged.sensitive_keywords = value.clone();
        }
        if let Some(value) = &patch.watched_directories {
            merged.watched_directories = value.clone();
        }
        if let Some(value) = patch.remote_assistance_enabled {
            merged.remote_assistance_enabled = value;
        }
        merged.normalized()
    }
}

const MAX_DOMAIN_RULES: usize = 256;
const MAX_DOMAIN_RULE_CHARS: usize = 253;

fn normalize_domain_rules(
    field: &'static str,
    rules: &[String],
) -> Result<Vec<String>, DomainError> {
    let mut normalized = Vec::with_capacity(rules.len());
    for rule in rules {
        let rule = normalize_domain_rule(field, rule)?;
        if !normalized.contains(&rule) {
            normalized.push(rule);
        }
    }
    if normalized.len() > MAX_DOMAIN_RULES {
        return Err(DomainError::InvalidFormat {
            field,
            reason: "must contain at most 256 entries",
        });
    }
    Ok(normalized)
}

fn normalize_domain_rule(field: &'static str, raw: &str) -> Result<String, DomainError> {
    let mut value = raw.trim().to_ascii_lowercase();
    if let Some(index) = value.find("://") {
        let prefix = &value[..index];
        if !prefix.contains(['/', '?', '#']) {
            value = value[index + 3..].to_string();
        }
    } else if let Some(rest) = value.strip_prefix("//") {
        value = rest.to_string();
    }
    if let Some(index) = value.find(['/', '?', '#']) {
        value.truncate(index);
    }
    if let Some((host, port)) = value.rsplit_once(':')
        && !port.is_empty()
        && port.bytes().all(|byte| byte.is_ascii_digit())
    {
        value = host.to_string();
    }
    let trimmed = value.trim().trim_matches('.');
    let (wildcard, body) = match trimmed.strip_prefix("*.") {
        Some(rest) => (true, rest.trim_matches('.')),
        None => (false, trimmed),
    };
    if body.is_empty() {
        return Err(DomainError::InvalidFormat {
            field,
            reason: "entries must be non-empty domain rules",
        });
    }
    if body.contains('*')
        || !body
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'))
    {
        return Err(DomainError::InvalidFormat {
            field,
            reason: "entries may only contain ASCII letters, digits, '-', '_', '.', and an optional leading '*.'",
        });
    }
    let rule = if wildcard {
        format!("*.{body}")
    } else {
        body.to_string()
    };
    if rule.chars().count() > MAX_DOMAIN_RULE_CHARS {
        return Err(DomainError::TooLong {
            field,
            max: MAX_DOMAIN_RULE_CHARS,
        });
    }
    Ok(rule)
}

fn validate_interval(
    field: &'static str,
    value: u64,
    min: u64,
    max: u64,
) -> Result<(), DomainError> {
    if (min..=max).contains(&value) {
        return Ok(());
    }
    Err(DomainError::OutOfRange {
        field,
        min: u32::try_from(min).unwrap_or(u32::MAX),
        max: u32::try_from(max).unwrap_or(u32::MAX),
    })
}

/// Entity status reported by an agent heartbeat.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AgentStatus {
    /// No heartbeat has been received yet.
    Unknown,
    /// The device is active.
    Active,
    /// The device is idle.
    Idle,
    /// The device is locked.
    Locked,
    /// Capture is paused.
    Paused,
}

impl AgentStatus {
    /// Stable value stored in PostgreSQL and returned by the API.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Unknown => "unknown",
            Self::Active => "active",
            Self::Idle => "idle",
            Self::Locked => "locked",
            Self::Paused => "paused",
        }
    }

    /// Parse a stored or reported status.
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "unknown" => Some(Self::Unknown),
            "active" => Some(Self::Active),
            "idle" => Some(Self::Idle),
            "locked" => Some(Self::Locked),
            "paused" => Some(Self::Paused),
            _ => None,
        }
    }
}

/// Binding kind between a device and an employee or room.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BindingKind {
    /// Device is not bound.
    Unbound,
    /// Device is bound to one employee.
    Employee,
    /// Device is bound to one room.
    Room,
}

impl BindingKind {
    /// Stable value used in JSON and SQL filters.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Unbound => "unbound",
            Self::Employee => "employee",
            Self::Room => "room",
        }
    }

    /// Parse a binding kind.
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "unbound" => Some(Self::Unbound),
            "employee" => Some(Self::Employee),
            "room" => Some(Self::Room),
            _ => None,
        }
    }
}

/// Validated binding target selected by an admin update.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BindingTarget {
    /// Clear the binding.
    Unbound,
    /// Bind to one employee.
    Employee(Uuid),
    /// Bind to one room.
    Room(Uuid),
}

impl BindingTarget {
    /// Validate the binding request shape and convert it into a target.
    pub fn from_parts(
        kind: &str,
        employee_id: Option<Uuid>,
        room_id: Option<Uuid>,
    ) -> Result<Self, DomainError> {
        match kind {
            "unbound" => {
                if employee_id.is_some() {
                    return Err(DomainError::InvalidFormat {
                        field: "employeeId",
                        reason: "must be omitted when kind is unbound",
                    });
                }
                if room_id.is_some() {
                    return Err(DomainError::InvalidFormat {
                        field: "roomId",
                        reason: "must be omitted when kind is unbound",
                    });
                }
                Ok(Self::Unbound)
            }
            "employee" => {
                if room_id.is_some() {
                    return Err(DomainError::InvalidFormat {
                        field: "roomId",
                        reason: "must be omitted when kind is employee",
                    });
                }
                let employee_id = employee_id.ok_or(DomainError::InvalidFormat {
                    field: "employeeId",
                    reason: "is required when kind is employee",
                })?;
                Ok(Self::Employee(employee_id))
            }
            "room" => {
                if employee_id.is_some() {
                    return Err(DomainError::InvalidFormat {
                        field: "employeeId",
                        reason: "must be omitted when kind is room",
                    });
                }
                let room_id = room_id.ok_or(DomainError::InvalidFormat {
                    field: "roomId",
                    reason: "is required when kind is room",
                })?;
                Ok(Self::Room(room_id))
            }
            _ => Err(DomainError::InvalidFormat {
                field: "kind",
                reason: "must be unbound, employee, or room",
            }),
        }
    }
}

/// User search query sent to the BrainID directory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DirectoryUserQuery {
    /// One-based page number.
    pub page: u32,
    /// Page size.
    pub size: u32,
    /// Optional non-empty keyword search.
    pub keyword: Option<String>,
}

/// User record returned by the BrainID directory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DirectoryUser {
    /// BrainID user identifier.
    pub brainid_user_id: String,
    /// BrainID username.
    pub username: String,
    /// BrainID full name.
    pub full_name: String,
    /// BrainID email, empty when absent.
    pub email: String,
    /// BrainID phone, empty when absent.
    pub phone: String,
    /// BrainID organization display path, empty when absent.
    pub department: String,
    /// BrainID account status, empty when absent.
    pub status: String,
}

/// One page of BrainID directory users.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DirectoryUserPage {
    /// Users on this page.
    pub items: Vec<DirectoryUser>,
    /// Total users reported by the directory.
    pub total: u64,
}

/// Errors returned by the employee directory port.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum DirectoryError {
    /// Directory origin or credentials are not configured.
    #[error("BrainID directory is not configured")]
    NotConfigured,
    /// The directory request failed with a safe, non-secret description.
    #[error("BrainID directory is unavailable: {0}")]
    Unavailable(String),
}

/// Port for reading the BrainID employee directory.
#[async_trait]
pub trait EmployeeDirectory: Send + Sync {
    /// List directory users for one page and optional keyword.
    async fn list_users(
        &self,
        query: &DirectoryUserQuery,
    ) -> Result<DirectoryUserPage, DirectoryError>;
}

/// Employee record synced from the BrainID directory and cached locally.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Employee {
    /// Employee identifier.
    pub id: Uuid,
    /// BrainID user identifier.
    pub brainid_user_id: String,
    /// Unique employee number (BrainID username).
    pub employee_number: String,
    /// Display name.
    pub name: String,
    /// Optional department.
    pub department: Option<String>,
    /// Optional email.
    pub email: Option<String>,
    /// Optional phone.
    pub phone: Option<String>,
    /// Optional BrainID account status.
    pub status: Option<String>,
    /// Creation timestamp.
    pub created_at: DateTime<Utc>,
    /// Last update timestamp.
    pub updated_at: DateTime<Utc>,
}

impl Employee {
    /// Build an employee from a BrainID directory user at `now`.
    pub fn from_directory_user(user: &DirectoryUser, now: DateTime<Utc>) -> Self {
        let username = user.username.trim();
        let full_name = user.full_name.trim();
        let name = if full_name.is_empty() {
            username
        } else {
            full_name
        };
        Self {
            id: Uuid::now_v7(),
            brainid_user_id: user.brainid_user_id.trim().to_string(),
            employee_number: username.to_string(),
            name: name.to_string(),
            department: non_empty_text(&user.department),
            email: non_empty_text(&user.email),
            phone: non_empty_text(&user.phone),
            status: non_empty_text(&user.status),
            created_at: now,
            updated_at: now,
        }
    }

    /// Apply directory fields while preserving the local id and creation time.
    pub fn apply_directory_user(&mut self, user: &DirectoryUser, now: DateTime<Utc>) {
        let username = user.username.trim();
        let full_name = user.full_name.trim();
        self.brainid_user_id = user.brainid_user_id.trim().to_string();
        self.employee_number = username.to_string();
        self.name = if full_name.is_empty() {
            username.to_string()
        } else {
            full_name.to_string()
        };
        self.department = non_empty_text(&user.department);
        self.email = non_empty_text(&user.email);
        self.phone = non_empty_text(&user.phone);
        self.status = non_empty_text(&user.status);
        self.updated_at = now;
    }
}

fn non_empty_text(value: &str) -> Option<String> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

/// Compact employee identity embedded in device bindings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EmployeeSummary {
    /// Employee identifier.
    pub id: Uuid,
    /// BrainID user identifier.
    pub brainid_user_id: String,
    /// Unique employee number.
    pub employee_number: String,
    /// Display name.
    pub name: String,
    /// Optional department.
    pub department: Option<String>,
    /// Optional email address.
    pub email: Option<String>,
    /// Optional phone number.
    pub phone: Option<String>,
    /// Optional BrainID account status.
    pub status: Option<String>,
}

impl From<&Employee> for EmployeeSummary {
    fn from(employee: &Employee) -> Self {
        Self {
            id: employee.id,
            brainid_user_id: employee.brainid_user_id.clone(),
            employee_number: employee.employee_number.clone(),
            name: employee.name.clone(),
            department: employee.department.clone(),
            email: employee.email.clone(),
            phone: employee.phone.clone(),
            status: employee.status.clone(),
        }
    }
}

/// Compact room identity embedded in device bindings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoomSummary {
    /// Room identifier.
    pub id: Uuid,
    /// Platform identifier.
    pub platform: String,
    /// Platform room identifier.
    pub platform_room_id: String,
    /// Optional display name.
    pub display_name: Option<String>,
}

/// Current device binding with optional related summaries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EndpointBinding {
    /// Binding kind.
    pub kind: BindingKind,
    /// Bound employee summary, when bound to an employee.
    pub employee: Option<EmployeeSummary>,
    /// Bound room summary, when bound to a room.
    pub room: Option<RoomSummary>,
}

/// Validated registration fields reported by an agent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentRegistration {
    /// Stable device UID.
    pub device_uid: String,
    /// Hostname.
    pub hostname: String,
    /// Operating system name.
    pub os: String,
    /// Operating system version.
    pub os_version: String,
    /// CPU architecture.
    pub arch: String,
    /// Agent version.
    pub agent_version: String,
}

impl AgentRegistration {
    /// Trim and validate registration fields.
    pub fn validated(self) -> Result<Self, DomainError> {
        let device_uid = self.device_uid.trim().to_string();
        let uid_length = device_uid.chars().count();
        if uid_length == 0 {
            return Err(DomainError::Empty {
                field: "device_uid",
            });
        }
        if !(8..=128).contains(&uid_length) {
            return Err(DomainError::InvalidFormat {
                field: "device_uid",
                reason: "must be between 8 and 128 characters",
            });
        }
        Ok(Self {
            device_uid,
            hostname: required_text("hostname", &self.hostname, 255)?,
            os: required_text("os", &self.os, 64)?,
            os_version: bounded_text("os_version", &self.os_version, 128)?,
            arch: bounded_text("arch", &self.arch, 64)?,
            agent_version: bounded_text("agent_version", &self.agent_version, 64)?,
        })
    }
}

/// Optional fields reported by an agent heartbeat.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AgentHeartbeat {
    /// Agent version.
    pub agent_version: Option<String>,
    /// Hostname.
    pub hostname: Option<String>,
    /// Operating system name.
    pub os: Option<String>,
    /// Operating system version.
    pub os_version: Option<String>,
    /// CPU architecture.
    pub arch: Option<String>,
    /// Agent status value.
    pub status: Option<String>,
    /// Local IP address.
    pub local_ip: Option<String>,
    /// Foreground application.
    pub current_app: Option<String>,
    /// Foreground window title.
    pub current_window: Option<String>,
    /// Foreground URL.
    pub current_url: Option<String>,
    /// Whether capture is enabled.
    pub capture_enabled: Option<bool>,
    /// Whether screen recording is active.
    pub screen_recording: Option<bool>,
    /// Pending spool item count.
    pub spool_pending: Option<u32>,
    /// Agent permission flags.
    pub permissions: Option<BTreeMap<String, String>>,
}

/// Registered endpoint device with its latest state and binding.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EndpointDevice {
    /// Device identifier.
    pub id: Uuid,
    /// Stable agent device UID.
    pub device_uid: String,
    /// Human-friendly short device code.
    pub device_code: String,
    /// Optional unique device number.
    pub device_number: Option<String>,
    /// Optional display name.
    pub name: Option<String>,
    /// Hostname.
    pub hostname: String,
    /// Operating system name.
    pub os: String,
    /// Operating system version.
    pub os_version: String,
    /// CPU architecture.
    pub arch: String,
    /// Agent version.
    pub agent_version: String,
    /// SHA-256 hex hash of the current device token; never returned by the API.
    pub token_hash: String,
    /// Whether the device is enabled.
    pub enabled: bool,
    /// Latest heartbeat status.
    pub status: AgentStatus,
    /// Local IP address.
    pub local_ip: Option<String>,
    /// Foreground application.
    pub current_app: Option<String>,
    /// Foreground window title.
    pub current_window: Option<String>,
    /// Foreground URL.
    pub current_url: Option<String>,
    /// Whether capture is enabled.
    pub capture_enabled: bool,
    /// Whether screen recording is active.
    pub screen_recording: bool,
    /// Pending spool item count.
    pub spool_pending: u32,
    /// Agent permission flags.
    pub permissions: BTreeMap<String, String>,
    /// Current capture policy.
    pub policy: EndpointPolicy,
    /// Policy revision incremented on every policy patch.
    pub policy_revision: i64,
    /// Bound employee summary, when bound to an employee.
    pub bound_employee: Option<EmployeeSummary>,
    /// Bound room summary, when bound to a room.
    pub bound_room: Option<RoomSummary>,
    /// Enrollment timestamp.
    pub enrolled_at: DateTime<Utc>,
    /// Last heartbeat timestamp.
    pub last_seen_at: Option<DateTime<Utc>>,
    /// Creation timestamp.
    pub created_at: DateTime<Utc>,
    /// Last update timestamp.
    pub updated_at: DateTime<Utc>,
}

impl EndpointDevice {
    /// Create a newly enrolled device with default policy and revision 1.
    pub fn new(
        device_code: String,
        token_hash: String,
        registration: &AgentRegistration,
        now: DateTime<Utc>,
    ) -> Self {
        Self {
            id: Uuid::now_v7(),
            device_uid: registration.device_uid.clone(),
            device_code,
            device_number: None,
            name: None,
            hostname: registration.hostname.clone(),
            os: registration.os.clone(),
            os_version: registration.os_version.clone(),
            arch: registration.arch.clone(),
            agent_version: registration.agent_version.clone(),
            token_hash,
            enabled: true,
            status: AgentStatus::Unknown,
            local_ip: None,
            current_app: None,
            current_window: None,
            current_url: None,
            capture_enabled: false,
            screen_recording: false,
            spool_pending: 0,
            permissions: BTreeMap::new(),
            policy: EndpointPolicy::default(),
            policy_revision: 1,
            bound_employee: None,
            bound_room: None,
            enrolled_at: now,
            last_seen_at: None,
            created_at: now,
            updated_at: now,
        }
    }

    /// Rotate the token hash and refresh registration metadata while keeping identity and bindings.
    pub fn apply_registration(
        &mut self,
        registration: &AgentRegistration,
        token_hash: String,
        now: DateTime<Utc>,
    ) {
        self.hostname = registration.hostname.clone();
        self.os = registration.os.clone();
        self.os_version = registration.os_version.clone();
        self.arch = registration.arch.clone();
        self.agent_version = registration.agent_version.clone();
        self.token_hash = token_hash;
        self.updated_at = now;
    }

    /// Apply heartbeat fields and refresh `last_seen_at`.
    pub fn apply_heartbeat(
        &mut self,
        heartbeat: AgentHeartbeat,
        now: DateTime<Utc>,
    ) -> Result<(), DomainError> {
        let agent_version = heartbeat
            .agent_version
            .map(|value| bounded_text("agent_version", &value, 64))
            .transpose()?;
        let hostname = heartbeat
            .hostname
            .map(|value| required_text("hostname", &value, 255))
            .transpose()?;
        let os = heartbeat
            .os
            .map(|value| required_text("os", &value, 64))
            .transpose()?;
        let os_version = heartbeat
            .os_version
            .map(|value| bounded_text("os_version", &value, 128))
            .transpose()?;
        let arch = heartbeat
            .arch
            .map(|value| bounded_text("arch", &value, 64))
            .transpose()?;
        let status = heartbeat
            .status
            .map(|value| match value.trim() {
                "active" => Ok(AgentStatus::Active),
                "idle" => Ok(AgentStatus::Idle),
                "locked" => Ok(AgentStatus::Locked),
                "paused" => Ok(AgentStatus::Paused),
                _ => Err(DomainError::InvalidFormat {
                    field: "status",
                    reason: "must be active, idle, locked, or paused",
                }),
            })
            .transpose()?;
        if let Some(value) = heartbeat.spool_pending
            && value > i32::MAX as u32
        {
            return Err(DomainError::OutOfRange {
                field: "spool_pending",
                min: 0,
                max: i32::MAX as u32,
            });
        }
        let has_local_ip = heartbeat.local_ip.is_some();
        let has_current_app = heartbeat.current_app.is_some();
        let has_current_window = heartbeat.current_window.is_some();
        let has_current_url = heartbeat.current_url.is_some();
        let local_ip = optional_text("local_ip", heartbeat.local_ip, 128)?;
        let current_app = optional_text("current_app", heartbeat.current_app, 2_048)?;
        let current_window = optional_text("current_window", heartbeat.current_window, 2_048)?;
        let current_url = optional_text("current_url", heartbeat.current_url, 2_048)?;

        let mut next = self.clone();
        if let Some(value) = agent_version {
            next.agent_version = value;
        }
        if let Some(value) = hostname {
            next.hostname = value;
        }
        if let Some(value) = os {
            next.os = value;
        }
        if let Some(value) = os_version {
            next.os_version = value;
        }
        if let Some(value) = arch {
            next.arch = value;
        }
        if let Some(value) = status {
            next.status = value;
        }
        if has_local_ip {
            next.local_ip = local_ip;
        }
        if has_current_app {
            next.current_app = current_app;
        }
        if has_current_window {
            next.current_window = current_window;
        }
        if has_current_url {
            next.current_url = current_url;
        }
        if let Some(value) = heartbeat.capture_enabled {
            next.capture_enabled = value;
        }
        if let Some(value) = heartbeat.screen_recording {
            next.screen_recording = value;
        }
        if let Some(value) = heartbeat.spool_pending {
            next.spool_pending = value;
        }
        if let Some(value) = heartbeat.permissions {
            next.permissions = value;
        }
        next.last_seen_at = Some(now);
        next.updated_at = now;
        *self = next;
        Ok(())
    }

    /// Apply an optional profile patch; `None` keeps the current value and empty clears.
    pub fn apply_profile_update(
        &mut self,
        name: Option<Option<String>>,
        device_number: Option<Option<String>>,
        now: DateTime<Utc>,
    ) -> Result<(), DomainError> {
        let resolved_name = resolve_optional_field("name", &self.name, name)?;
        let resolved_number =
            resolve_optional_field("device_number", &self.device_number, device_number)?;
        self.name = resolved_name;
        self.device_number = resolved_number;
        self.updated_at = now;
        Ok(())
    }

    /// Merge a policy patch, validate it, increment the revision, and update `updated_at`.
    pub fn apply_policy(
        &mut self,
        patch: EndpointPolicyPatch,
        now: DateTime<Utc>,
    ) -> Result<(), DomainError> {
        let merged = self.policy.merged(&patch)?;
        self.policy = merged;
        self.policy_revision += 1;
        self.updated_at = now;
        Ok(())
    }

    /// Current binding derived from the bound employee or room summary.
    pub fn binding(&self) -> EndpointBinding {
        match (&self.bound_employee, &self.bound_room) {
            (Some(employee), _) => EndpointBinding {
                kind: BindingKind::Employee,
                employee: Some(employee.clone()),
                room: None,
            },
            (_, Some(room)) => EndpointBinding {
                kind: BindingKind::Room,
                employee: None,
                room: Some(room.clone()),
            },
            (None, None) => EndpointBinding {
                kind: BindingKind::Unbound,
                employee: None,
                room: None,
            },
        }
    }

    /// Whether the device has heartbeated within the configured offline window.
    pub fn is_online(&self, now: DateTime<Utc>, offline_after_secs: u64) -> bool {
        let Some(last_seen_at) = self.last_seen_at else {
            return false;
        };
        let threshold =
            chrono::Duration::seconds(i64::try_from(offline_after_secs).unwrap_or(i64::MAX));
        now.signed_duration_since(last_seen_at) <= threshold
    }
}

fn resolve_optional_field(
    field: &'static str,
    current: &Option<String>,
    update: Option<Option<String>>,
) -> Result<Option<String>, DomainError> {
    match update {
        None => Ok(current.clone()),
        Some(None) => Ok(None),
        Some(Some(value)) => {
            let trimmed = value.trim();
            if trimmed.is_empty() {
                return Ok(None);
            }
            if trimmed.chars().count() > 64 {
                return Err(DomainError::TooLong { field, max: 64 });
            }
            Ok(Some(trimmed.to_owned()))
        }
    }
}

/// Aggregate device counts shown on the endpoint summary card.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EndpointSummary {
    /// Total enrolled devices.
    pub total: u64,
    /// Devices seen within the offline threshold.
    pub online: u64,
    /// Devices not seen within the offline threshold.
    pub offline: u64,
    /// DLP events in the last 24 hours.
    pub dlp_alerts_last_24h: u64,
    /// Pending queued commands.
    pub pending_commands: u64,
}

/// Filter applied to device listings.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EndpointDeviceFilter {
    /// Exact device status filter.
    pub status: Option<String>,
    /// Binding kind filter.
    pub binding: Option<BindingKind>,
    /// Case-insensitive substring search across device, employee, and room fields.
    pub search: Option<String>,
}

/// Event kinds accepted from agents.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EndpointEventKind {
    /// Process event.
    Process,
    /// Activity event.
    Activity,
    /// Communication event.
    Communication,
    /// Network event.
    Network,
    /// File event.
    File,
    /// DLP event.
    Dlp,
    /// System event.
    System,
}

impl EndpointEventKind {
    /// Stable value stored in PostgreSQL.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Process => "process",
            Self::Activity => "activity",
            Self::Communication => "communication",
            Self::Network => "network",
            Self::File => "file",
            Self::Dlp => "dlp",
            Self::System => "system",
        }
    }

    /// Parse a stored or reported event kind.
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "process" => Some(Self::Process),
            "activity" => Some(Self::Activity),
            "communication" => Some(Self::Communication),
            "network" => Some(Self::Network),
            "file" => Some(Self::File),
            "dlp" => Some(Self::Dlp),
            "system" => Some(Self::System),
            _ => None,
        }
    }
}

/// Severity levels accepted for endpoint events.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EndpointEventSeverity {
    /// Informational.
    Info,
    /// Warning.
    Warning,
    /// High severity.
    High,
    /// Critical severity.
    Critical,
}

impl EndpointEventSeverity {
    /// Stable value stored in PostgreSQL.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Info => "info",
            Self::Warning => "warning",
            Self::High => "high",
            Self::Critical => "critical",
        }
    }

    /// Parse a stored or reported severity.
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "info" => Some(Self::Info),
            "warning" => Some(Self::Warning),
            "high" => Some(Self::High),
            "critical" => Some(Self::Critical),
            _ => None,
        }
    }
}

/// Raw event submitted by an agent before validation.
#[derive(Debug, Clone, PartialEq)]
pub struct NewEndpointEvent {
    /// Agent-generated event id.
    pub event_id: String,
    /// Event kind value.
    pub kind: String,
    /// RFC 3339 occurrence timestamp.
    pub occurred_at: String,
    /// Foreground application.
    pub app_name: Option<String>,
    /// Foreground window title.
    pub window_title: Option<String>,
    /// Foreground URL.
    pub url: Option<String>,
    /// Network domain.
    pub domain: Option<String>,
    /// Process id.
    pub pid: Option<i64>,
    /// Process name.
    pub process_name: Option<String>,
    /// File path.
    pub file_path: Option<String>,
    /// Severity value.
    pub severity: Option<String>,
    /// Short summary.
    pub summary: String,
    /// Structured details object.
    pub details: Value,
}

/// Persisted endpoint event.
#[derive(Debug, Clone, PartialEq)]
pub struct EndpointEvent {
    /// Local event identifier.
    pub id: Uuid,
    /// Owning device identifier.
    pub device_id: Uuid,
    /// Agent-generated event id.
    pub event_id: String,
    /// Event kind.
    pub kind: EndpointEventKind,
    /// When the event occurred on the device.
    pub occurred_at: DateTime<Utc>,
    /// When the server received the event.
    pub received_at: DateTime<Utc>,
    /// Foreground application.
    pub app_name: Option<String>,
    /// Foreground window title.
    pub window_title: Option<String>,
    /// Foreground URL.
    pub url: Option<String>,
    /// Network domain.
    pub domain: Option<String>,
    /// Process id.
    pub pid: Option<i64>,
    /// Process name.
    pub process_name: Option<String>,
    /// File path.
    pub file_path: Option<String>,
    /// Severity.
    pub severity: Option<EndpointEventSeverity>,
    /// Short summary.
    pub summary: String,
    /// Structured details object.
    pub details: Value,
}

impl EndpointEvent {
    /// Validate an agent event and assign its local identifier and receive time.
    pub fn create(
        device_id: Uuid,
        input: NewEndpointEvent,
        now: DateTime<Utc>,
    ) -> Result<Self, DomainError> {
        let event_id = required_text("event_id", &input.event_id, 128)?;
        let kind =
            EndpointEventKind::parse(input.kind.trim()).ok_or(DomainError::InvalidFormat {
                field: "kind",
                reason: "must be process, activity, communication, network, file, dlp, or system",
            })?;
        let occurred_at = DateTime::parse_from_rfc3339(input.occurred_at.trim())
            .map_err(|_| DomainError::InvalidFormat {
                field: "occurred_at",
                reason: "must be an RFC 3339 timestamp",
            })?
            .with_timezone(&Utc);
        let app_name = optional_text("app_name", input.app_name, 1_024)?;
        let window_title = optional_text("window_title", input.window_title, 1_024)?;
        let url = optional_text("url", input.url, 1_024)?;
        let domain = optional_text("domain", input.domain, 255)?;
        let process_name = optional_text("process_name", input.process_name, 256)?;
        let file_path = optional_text("file_path", input.file_path, 2_048)?;
        let severity = match input.severity {
            None => None,
            Some(value) => Some(EndpointEventSeverity::parse(value.trim()).ok_or(
                DomainError::InvalidFormat {
                    field: "severity",
                    reason: "must be info, warning, high, or critical",
                },
            )?),
        };
        let summary = required_text("summary", &input.summary, 512)?;
        let details = match input.details {
            Value::Object(map) => Value::Object(map),
            _ => {
                return Err(DomainError::InvalidFormat {
                    field: "details",
                    reason: "must be a JSON object",
                });
            }
        };
        let serialized = serde_json::to_vec(&details).map_err(|_| DomainError::InvalidFormat {
            field: "details",
            reason: "must be a serializable JSON object",
        })?;
        if serialized.len() > MAX_EVENT_DETAILS_BYTES {
            return Err(DomainError::TooLong {
                field: "details",
                max: MAX_EVENT_DETAILS_BYTES,
            });
        }
        Ok(Self {
            id: Uuid::now_v7(),
            device_id,
            event_id,
            kind,
            occurred_at,
            received_at: now,
            app_name,
            window_title,
            url,
            domain,
            pid: input.pid,
            process_name,
            file_path,
            severity,
            summary,
            details,
        })
    }
}

/// Event query filters.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EndpointEventFilter {
    /// Restrict to one kind.
    pub kind: Option<EndpointEventKind>,
    /// Inclusive lower occurrence bound.
    pub from: Option<DateTime<Utc>>,
    /// Exclusive upper occurrence bound.
    pub to: Option<DateTime<Utc>>,
}

/// Commands that can be queued for a device.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommandType {
    /// Legacy snapshot command stored by older versions; new creation is rejected.
    CaptureSnapshot,
    /// Show a message on the device.
    Message,
    /// Start screen recording.
    StartRecording,
    /// Stop screen recording.
    StopRecording,
}

impl CommandType {
    /// Stable value stored in PostgreSQL and returned by the API.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::CaptureSnapshot => "capture_snapshot",
            Self::Message => "message",
            Self::StartRecording => "start_recording",
            Self::StopRecording => "stop_recording",
        }
    }

    /// Parse a command type value.
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "capture_snapshot" => Some(Self::CaptureSnapshot),
            "message" => Some(Self::Message),
            "start_recording" => Some(Self::StartRecording),
            "stop_recording" => Some(Self::StopRecording),
            _ => None,
        }
    }
}

/// Command lifecycle status.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommandStatus {
    /// Queued and not delivered.
    Pending,
    /// Delivered to the agent on control poll.
    Delivered,
    /// Completed successfully.
    Succeeded,
    /// Completed with failure.
    Failed,
}

impl CommandStatus {
    /// Stable value stored in PostgreSQL and returned by the API.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Delivered => "delivered",
            Self::Succeeded => "succeeded",
            Self::Failed => "failed",
        }
    }

    /// Parse a stored command status.
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "pending" => Some(Self::Pending),
            "delivered" => Some(Self::Delivered),
            "succeeded" => Some(Self::Succeeded),
            "failed" => Some(Self::Failed),
            _ => None,
        }
    }

    /// Whether the command has a terminal result.
    pub const fn is_completed(self) -> bool {
        matches!(self, Self::Succeeded | Self::Failed)
    }
}

/// Persisted command queued for a device.
#[derive(Debug, Clone, PartialEq)]
pub struct EndpointCommand {
    /// Command identifier.
    pub id: Uuid,
    /// Owning device identifier.
    pub device_id: Uuid,
    /// Command type.
    pub command_type: CommandType,
    /// Validated payload object.
    pub payload: Value,
    /// Lifecycle status.
    pub status: CommandStatus,
    /// Creation timestamp.
    pub created_at: DateTime<Utc>,
    /// Delivery timestamp.
    pub delivered_at: Option<DateTime<Utc>>,
    /// Completion timestamp.
    pub completed_at: Option<DateTime<Utc>>,
    /// Agent-provided result object.
    pub result: Option<Value>,
}

/// Validated command payload.
#[derive(Debug, Clone, PartialEq)]
pub struct ValidatedCommandPayload {
    /// Parsed command type.
    pub command_type: CommandType,
    /// Canonical payload object.
    pub payload: Value,
}

impl EndpointCommand {
    /// Validate a command type and payload and create a pending command.
    pub fn create(
        device_id: Uuid,
        command_type: &str,
        payload: Option<Value>,
        now: DateTime<Utc>,
    ) -> Result<Self, DomainError> {
        let validated = validate_command_payload(command_type, payload)?;
        Ok(Self {
            id: Uuid::now_v7(),
            device_id,
            command_type: validated.command_type,
            payload: validated.payload,
            status: CommandStatus::Pending,
            created_at: now,
            delivered_at: None,
            completed_at: None,
            result: None,
        })
    }
}

/// Validate a command type and its payload object.
pub fn validate_command_payload(
    command_type: &str,
    payload: Option<Value>,
) -> Result<ValidatedCommandPayload, DomainError> {
    let command_type =
        CommandType::parse(command_type.trim()).ok_or(DomainError::InvalidFormat {
            field: "command_type",
            reason: "must be message, start_recording, or stop_recording",
        })?;
    if command_type == CommandType::CaptureSnapshot {
        return Err(DomainError::InvalidFormat {
            field: "command_type",
            reason: "must be message, start_recording, or stop_recording",
        });
    }
    let map = match payload {
        None => Map::new(),
        Some(Value::Object(map)) => map,
        Some(_) => {
            return Err(DomainError::InvalidFormat {
                field: "payload",
                reason: "must be a JSON object",
            });
        }
    };
    let payload = match command_type {
        CommandType::Message => {
            if map.len() != 1 || !map.contains_key("text") {
                return Err(DomainError::InvalidFormat {
                    field: "payload",
                    reason: "message payload must contain only a text string",
                });
            }
            let text =
                map.get("text")
                    .and_then(Value::as_str)
                    .ok_or(DomainError::InvalidFormat {
                        field: "payload",
                        reason: "message payload text must be a string",
                    })?;
            let length = text.chars().count();
            if !(1..=1_000).contains(&length) {
                return Err(DomainError::OutOfRange {
                    field: "payload.text",
                    min: 1,
                    max: 1_000,
                });
            }
            json!({ "text": text })
        }
        _ => {
            if !map.is_empty() {
                return Err(DomainError::InvalidFormat {
                    field: "payload",
                    reason: "payload must be an empty object for this command type",
                });
            }
            json!({})
        }
    };
    Ok(ValidatedCommandPayload {
        command_type,
        payload,
    })
}

/// Validated command result submission.
#[derive(Debug, Clone, PartialEq)]
pub struct ValidatedCommandResult {
    /// Terminal command status.
    pub status: CommandStatus,
    /// Optional result object.
    pub result: Option<Value>,
}

/// Validate an agent command result submission.
pub fn validate_command_result(
    status: &str,
    result: Option<Value>,
) -> Result<ValidatedCommandResult, DomainError> {
    let status = match status.trim() {
        "succeeded" => CommandStatus::Succeeded,
        "failed" => CommandStatus::Failed,
        _ => {
            return Err(DomainError::InvalidFormat {
                field: "status",
                reason: "must be succeeded or failed",
            });
        }
    };
    let result = match result {
        None => None,
        Some(Value::Object(map)) => Some(Value::Object(map)),
        Some(_) => {
            return Err(DomainError::InvalidFormat {
                field: "result",
                reason: "must be a JSON object",
            });
        }
    };
    Ok(ValidatedCommandResult { status, result })
}

/// Outcome of completing a command.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommandCompletion {
    /// Command was updated to a terminal result.
    Completed,
    /// Command does not exist for this device.
    NotFound,
    /// Command already has a terminal result.
    AlreadyCompleted,
}

/// Device and newly delivered commands returned by a control poll.
#[derive(Debug, Clone, PartialEq)]
pub struct EndpointControl {
    /// Current device state.
    pub device: EndpointDevice,
    /// Commands marked delivered by this poll.
    pub commands: Vec<EndpointCommand>,
}

/// Screenshot kinds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScreenshotKind {
    /// Legacy snapshot row; new uploads are rejected.
    Snapshot,
    /// Recording frame accepted from agents.
    RecordingFrame,
}

impl ScreenshotKind {
    /// Stable value stored in PostgreSQL.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Snapshot => "snapshot",
            Self::RecordingFrame => "recording_frame",
        }
    }

    /// Parse a stored or reported screenshot kind.
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "snapshot" => Some(Self::Snapshot),
            "recording_frame" => Some(Self::RecordingFrame),
            _ => None,
        }
    }
}

/// Raw screenshot upload submitted by an agent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScreenshotUpload {
    /// Agent-generated frame id.
    pub frame_id: String,
    /// RFC 3339 capture timestamp.
    pub captured_at: String,
    /// Screenshot kind value.
    pub kind: String,
    /// Recording identifier for recording frames.
    pub recording_id: Option<String>,
    /// Monitor name.
    pub monitor: String,
    /// Image width in pixels.
    pub width: i64,
    /// Image height in pixels.
    pub height: i64,
    /// MIME type value.
    pub mime_type: String,
    /// Optional visual hash.
    pub visual_hash: Option<String>,
    /// Base64-encoded image bytes.
    pub data_base64: String,
}

/// Screenshot upload with validated metadata before decoding.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidatedScreenshotUpload {
    /// Agent-generated frame id.
    pub frame_id: String,
    /// Parsed capture timestamp.
    pub captured_at: DateTime<Utc>,
    /// Parsed screenshot kind.
    pub kind: ScreenshotKind,
    /// Recording identifier for recording frames.
    pub recording_id: Option<String>,
    /// Monitor name.
    pub monitor: String,
    /// Image width in pixels.
    pub width: u32,
    /// Image height in pixels.
    pub height: u32,
    /// MIME type value.
    pub mime_type: String,
    /// Normalized visual hash.
    pub visual_hash: String,
    /// Base64-encoded image bytes.
    pub data_base64: String,
}

impl ScreenshotUpload {
    /// Validate metadata ranges, lengths, and timestamp format.
    pub fn validate(self) -> Result<ValidatedScreenshotUpload, DomainError> {
        let frame_id = required_text("frame_id", &self.frame_id, 128)?;
        let captured_at = DateTime::parse_from_rfc3339(self.captured_at.trim())
            .map_err(|_| DomainError::InvalidFormat {
                field: "captured_at",
                reason: "must be an RFC 3339 timestamp",
            })?
            .with_timezone(&Utc);
        let kind = ScreenshotKind::parse(self.kind.trim()).ok_or(DomainError::InvalidFormat {
            field: "kind",
            reason: "must be recording_frame",
        })?;
        if kind != ScreenshotKind::RecordingFrame {
            return Err(DomainError::InvalidFormat {
                field: "kind",
                reason: "must be recording_frame",
            });
        }
        let recording_id = Some(required_text(
            "recording_id",
            self.recording_id.as_deref().unwrap_or_default(),
            128,
        )?);
        if self.monitor.chars().count() > 64 {
            return Err(DomainError::TooLong {
                field: "monitor",
                max: 64,
            });
        }
        if !(1..=16_384).contains(&self.width) {
            return Err(DomainError::OutOfRange {
                field: "width",
                min: 1,
                max: 16_384,
            });
        }
        if !(1..=16_384).contains(&self.height) {
            return Err(DomainError::OutOfRange {
                field: "height",
                min: 1,
                max: 16_384,
            });
        }
        let mime_type = self.mime_type.trim().to_string();
        if mime_type != "image/jpeg" && mime_type != "image/png" {
            return Err(DomainError::InvalidFormat {
                field: "mime_type",
                reason: "must be image/jpeg or image/png",
            });
        }
        let visual_hash = self
            .visual_hash
            .map(|value| bounded_text("visual_hash", &value, 128))
            .transpose()?
            .unwrap_or_default();
        if self.data_base64.trim().is_empty() {
            return Err(DomainError::InvalidFormat {
                field: "data_base64",
                reason: "must not be empty",
            });
        }
        Ok(ValidatedScreenshotUpload {
            frame_id,
            captured_at,
            kind,
            recording_id,
            monitor: self.monitor,
            width: u32::try_from(self.width).expect("validated screenshot width fits u32"),
            height: u32::try_from(self.height).expect("validated screenshot height fits u32"),
            mime_type,
            visual_hash,
            data_base64: self.data_base64,
        })
    }
}

/// Screenshot metadata without image bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScreenshotMetadata {
    /// Screenshot identifier.
    pub id: Uuid,
    /// Owning device identifier.
    pub device_id: Uuid,
    /// Agent-generated frame id.
    pub frame_id: String,
    /// Screenshot kind.
    pub kind: ScreenshotKind,
    /// Recording identifier for recording frames.
    pub recording_id: Option<String>,
    /// Capture timestamp.
    pub captured_at: DateTime<Utc>,
    /// Server receive timestamp.
    pub received_at: DateTime<Utc>,
    /// Monitor name.
    pub monitor: String,
    /// Image width in pixels.
    pub width: u32,
    /// Image height in pixels.
    pub height: u32,
    /// Stored MIME type.
    pub mime_type: String,
    /// Visual hash.
    pub visual_hash: String,
    /// Decoded byte size.
    pub byte_size: u32,
}

/// New screenshot row including image bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScreenshotRecord {
    /// Screenshot metadata.
    pub metadata: ScreenshotMetadata,
    /// Decoded image bytes.
    pub image_data: Vec<u8>,
}

/// Screenshot bytes served by the admin content endpoint.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScreenshotContent {
    /// Stored MIME type.
    pub mime_type: String,
    /// Stored image bytes.
    pub bytes: Vec<u8>,
}

/// Screenshot query filters.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ScreenshotFilter {
    /// Restrict to one screenshot kind.
    pub kind: Option<ScreenshotKind>,
    /// Restrict to one recording identifier.
    pub recording_id: Option<String>,
}

/// Endpoint repository operation failures.
#[derive(Debug, thiserror::Error)]
pub enum EndpointRepositoryError {
    /// A device number is already in use.
    #[error("device number already exists")]
    DeviceNumberExists,
    /// A device UID is already registered.
    #[error("device uid already exists")]
    DeviceUidExists,
    /// A generated device code is already in use.
    #[error("device code already exists")]
    DeviceCodeExists,
    /// A device token hash is already in use.
    #[error("device token hash already exists")]
    DeviceTokenHashExists,
    /// The employee is already bound to another device.
    #[error("employee is already bound to another device")]
    EmployeeAlreadyBound,
    /// The room is already bound to another device.
    #[error("room is already bound to another device")]
    RoomAlreadyBound,
    /// A stored row cannot be converted back into a valid domain value.
    #[error("stored endpoint data is invalid: {0}")]
    InvalidData(String),
    /// The repository could not complete the operation.
    #[error("endpoint repository operation failed")]
    Unavailable(#[source] Box<dyn std::error::Error + Send + Sync>),
}

/// Persistence port for employees, endpoint devices, events, screenshots, and commands.
#[async_trait]
pub trait EndpointRepository: Send + Sync {
    /// Upsert directory users by `brainid_user_id`, preserving local ids and returning input order.
    async fn upsert_directory_users(
        &self,
        users: &[DirectoryUser],
        now: DateTime<Utc>,
    ) -> Result<Vec<Employee>, EndpointRepositoryError>;
    /// Find an employee by identifier.
    async fn find_employee(&self, id: Uuid) -> Result<Option<Employee>, EndpointRepositoryError>;
    /// Find the compact summary of a room for binding validation.
    async fn find_room_summary(
        &self,
        id: Uuid,
    ) -> Result<Option<RoomSummary>, EndpointRepositoryError>;

    /// Find a device by identifier.
    async fn find_device_by_id(
        &self,
        id: Uuid,
    ) -> Result<Option<EndpointDevice>, EndpointRepositoryError>;
    /// Find a device by stable device UID.
    async fn find_device_by_uid(
        &self,
        device_uid: &str,
    ) -> Result<Option<EndpointDevice>, EndpointRepositoryError>;
    /// Find a device by SHA-256 token hash.
    async fn find_device_by_token_hash(
        &self,
        token_hash: &str,
    ) -> Result<Option<EndpointDevice>, EndpointRepositoryError>;
    /// Insert a newly enrolled device.
    async fn insert_device(&self, device: &EndpointDevice) -> Result<(), EndpointRepositoryError>;
    /// Update host metadata, agent version, and token hash.
    async fn update_device_registration(
        &self,
        device: &EndpointDevice,
    ) -> Result<bool, EndpointRepositoryError>;
    /// Update heartbeat-owned fields and last-seen timestamps.
    async fn update_device_heartbeat(
        &self,
        device: &EndpointDevice,
    ) -> Result<bool, EndpointRepositoryError>;
    /// Update admin-editable profile fields.
    async fn update_device_profile(
        &self,
        id: Uuid,
        name: Option<&str>,
        device_number: Option<&str>,
        now: DateTime<Utc>,
    ) -> Result<bool, EndpointRepositoryError>;
    /// Update the one-to-one binding of a device.
    async fn update_device_binding(
        &self,
        id: Uuid,
        employee_id: Option<Uuid>,
        room_id: Option<Uuid>,
        now: DateTime<Utc>,
    ) -> Result<bool, EndpointRepositoryError>;
    /// Persist policy JSON, revision, and update time.
    async fn update_device_policy(
        &self,
        device: &EndpointDevice,
    ) -> Result<bool, EndpointRepositoryError>;
    /// List devices matching filters, newest first.
    async fn list_devices(
        &self,
        filter: &EndpointDeviceFilter,
        limit: u32,
        offset: u64,
    ) -> Result<Vec<EndpointDevice>, EndpointRepositoryError>;
    /// Count devices matching filters.
    async fn count_devices(
        &self,
        filter: &EndpointDeviceFilter,
    ) -> Result<u64, EndpointRepositoryError>;
    /// Aggregate summary counts for the given online and DLP thresholds.
    async fn device_summary(
        &self,
        online_since: DateTime<Utc>,
        dlp_since: DateTime<Utc>,
    ) -> Result<EndpointSummary, EndpointRepositoryError>;

    /// Insert a batch of events, ignoring duplicate `(device_id, event_id)` rows.
    /// Returns the number of newly inserted events.
    async fn insert_events(&self, events: &[EndpointEvent])
    -> Result<u64, EndpointRepositoryError>;
    /// List events for one device matching filters, newest first.
    async fn list_events(
        &self,
        device_id: Uuid,
        filter: &EndpointEventFilter,
        limit: u32,
        offset: u64,
    ) -> Result<Vec<EndpointEvent>, EndpointRepositoryError>;
    /// Count events for one device matching filters.
    async fn count_events(
        &self,
        device_id: Uuid,
        filter: &EndpointEventFilter,
    ) -> Result<u64, EndpointRepositoryError>;

    /// Insert a screenshot unless `(device_id, frame_id)` already exists.
    /// Returns the stored metadata and whether the row was created.
    async fn insert_screenshot_if_absent(
        &self,
        screenshot: &ScreenshotRecord,
    ) -> Result<(ScreenshotMetadata, bool), EndpointRepositoryError>;
    /// List screenshot metadata for one device matching filters, newest first.
    async fn list_screenshots(
        &self,
        device_id: Uuid,
        filter: &ScreenshotFilter,
        limit: u32,
        offset: u64,
    ) -> Result<Vec<ScreenshotMetadata>, EndpointRepositoryError>;
    /// Count screenshots for one device matching filters.
    async fn count_screenshots(
        &self,
        device_id: Uuid,
        filter: &ScreenshotFilter,
    ) -> Result<u64, EndpointRepositoryError>;
    /// Fetch stored screenshot bytes when the screenshot belongs to the device.
    async fn find_screenshot_content(
        &self,
        device_id: Uuid,
        screenshot_id: Uuid,
    ) -> Result<Option<ScreenshotContent>, EndpointRepositoryError>;

    /// Insert a queued command.
    async fn insert_command(
        &self,
        command: &EndpointCommand,
    ) -> Result<(), EndpointRepositoryError>;
    /// List commands for one device, newest first.
    async fn list_commands(
        &self,
        device_id: Uuid,
        limit: u32,
        offset: u64,
    ) -> Result<Vec<EndpointCommand>, EndpointRepositoryError>;
    /// Count commands for one device.
    async fn count_commands(&self, device_id: Uuid) -> Result<u64, EndpointRepositoryError>;
    /// Complete a pending or delivered command.
    async fn complete_command(
        &self,
        device_id: Uuid,
        command_id: Uuid,
        status: CommandStatus,
        result: Option<&Value>,
        now: DateTime<Utc>,
    ) -> Result<CommandCompletion, EndpointRepositoryError>;
    /// Mark all pending commands delivered and return the device and delivered commands.
    async fn poll_control(
        &self,
        device_id: Uuid,
        now: DateTime<Utc>,
    ) -> Result<Option<EndpointControl>, EndpointRepositoryError>;
}

fn required_text(field: &'static str, value: &str, max: usize) -> Result<String, DomainError> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Err(DomainError::Empty { field });
    }
    if trimmed.chars().count() > max {
        return Err(DomainError::TooLong { field, max });
    }
    Ok(trimmed.to_owned())
}

fn bounded_text(field: &'static str, value: &str, max: usize) -> Result<String, DomainError> {
    let trimmed = value.trim();
    if trimmed.chars().count() > max {
        return Err(DomainError::TooLong { field, max });
    }
    Ok(trimmed.to_owned())
}

fn optional_text(
    field: &'static str,
    value: Option<String>,
    max: usize,
) -> Result<Option<String>, DomainError> {
    let Some(value) = value else {
        return Ok(None);
    };
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    if trimmed.chars().count() > max {
        return Err(DomainError::TooLong { field, max });
    }
    Ok(Some(trimmed.to_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn now() -> DateTime<Utc> {
        DateTime::from_timestamp(1_800_000_000, 0).expect("fixed timestamp is valid")
    }

    fn registration() -> AgentRegistration {
        AgentRegistration {
            device_uid: "device-uid-0001".to_string(),
            hostname: "host-1".to_string(),
            os: "macos".to_string(),
            os_version: "15.2".to_string(),
            arch: "aarch64".to_string(),
            agent_version: "0.1.0".to_string(),
        }
    }

    #[test]
    fn policy_defaults_match_the_contract() {
        let policy = EndpointPolicy::default();
        assert!(policy.capture_enabled);
        assert_eq!(policy.activity_interval_secs, 10);
        assert!(!policy.domain_policy_enabled);
        assert!(policy.blocked_domains.is_empty());
        assert!(policy.allowed_domains.is_empty());
        assert!(!policy.screen_recording_enabled);
        assert_eq!(policy.recording_frame_interval_secs, 10);
        assert!(policy.dlp_enabled);
        assert!(!policy.block_sensitive_clipboard);
        let default_extensions: Vec<String> = SENSITIVE_EXTENSIONS_DEFAULT
            .iter()
            .map(|extension| (*extension).to_string())
            .collect();
        assert_eq!(policy.sensitive_extensions, default_extensions);
        assert!(policy.sensitive_keywords.is_empty());
        assert!(policy.watched_directories.is_empty());
        assert!(policy.remote_assistance_enabled);

        let parsed: EndpointPolicy =
            serde_json::from_str("{}").expect("empty policy uses defaults");
        assert_eq!(parsed, policy);
        let partial: EndpointPolicy = serde_json::from_str(
            r#"{"captureEnabled":false,"activityIntervalSecs":30,"domainPolicyEnabled":true,"blockedDomains":["example.com"],"allowedDomains":["*.internal.example"]}"#,
        )
        .expect("partial policy fields parse");
        assert!(!partial.capture_enabled);
        assert_eq!(partial.activity_interval_secs, 30);
        assert!(partial.domain_policy_enabled);
        assert_eq!(partial.blocked_domains, vec!["example.com"]);
        assert_eq!(partial.allowed_domains, vec!["*.internal.example"]);
        let serialized = serde_json::to_value(&partial).unwrap();
        assert!(serialized.get("screenSnapshotsEnabled").is_none());
        assert!(serialized.get("snapshotIntervalSecs").is_none());
    }

    #[test]
    fn domain_rules_normalize_dedupe_and_reject_invalid_entries() {
        let policy = EndpointPolicy::default();
        let merged = policy
            .merged(&EndpointPolicyPatch {
                domain_policy_enabled: Some(true),
                blocked_domains: Some(vec![
                    "  HTTPS://Example.COM:8080/path?x=1 ".to_string(),
                    "example.com".to_string(),
                    ".Foo.Example.".to_string(),
                    "*.Sub.Example.COM.".to_string(),
                    "*.sub.example.com".to_string(),
                ]),
                allowed_domains: Some(vec![" API.Example.com ".to_string()]),
                ..EndpointPolicyPatch::default()
            })
            .expect("rules normalize");
        assert!(merged.domain_policy_enabled);
        assert_eq!(
            merged.blocked_domains,
            vec!["example.com", "foo.example", "*.sub.example.com"]
        );
        assert_eq!(merged.allowed_domains, vec!["api.example.com"]);

        for invalid in [
            "",
            " ",
            "*",
            "*.",
            "*example.com",
            "foo*bar.com",
            "bad domain.com",
            "https://",
            "exa:mple.com",
            "user:pass@example.com",
        ] {
            let error = policy.merged(&EndpointPolicyPatch {
                blocked_domains: Some(vec![invalid.to_string()]),
                ..EndpointPolicyPatch::default()
            });
            assert!(error.is_err(), "invalid rule {invalid:?} must be rejected");
        }
        let too_long = "a".repeat(254);
        assert!(
            policy
                .merged(&EndpointPolicyPatch {
                    allowed_domains: Some(vec![too_long]),
                    ..EndpointPolicyPatch::default()
                })
                .is_err()
        );
        let too_many: Vec<String> = (0..257).map(|index| format!("d{index}.example")).collect();
        assert!(
            policy
                .merged(&EndpointPolicyPatch {
                    blocked_domains: Some(too_many),
                    ..EndpointPolicyPatch::default()
                })
                .is_err()
        );
        let duplicate_many: Vec<String> = (0..300).map(|_| "example.com".to_string()).collect();
        let deduped = policy
            .merged(&EndpointPolicyPatch {
                blocked_domains: Some(duplicate_many),
                ..EndpointPolicyPatch::default()
            })
            .expect("dedupe keeps the list under the limit");
        assert_eq!(deduped.blocked_domains, vec!["example.com"]);
    }

    #[test]
    fn policy_validation_rejects_out_of_range_and_invalid_lists() {
        assert!(
            EndpointPolicy {
                activity_interval_secs: 4,
                ..EndpointPolicy::default()
            }
            .validate()
            .is_err()
        );
        assert!(
            EndpointPolicy {
                activity_interval_secs: 3_601,
                ..EndpointPolicy::default()
            }
            .validate()
            .is_err()
        );

        for extensions in [
            vec![".env".to_string()],
            vec!["ENV".to_string()],
            vec!["a".repeat(17)],
            (0..65).map(|_| "env".to_string()).collect(),
        ] {
            assert!(
                EndpointPolicy {
                    sensitive_extensions: extensions,
                    ..EndpointPolicy::default()
                }
                .validate()
                .is_err()
            );
        }

        for keywords in [
            vec!["".to_string()],
            vec!["k".repeat(129)],
            (0..65).map(|_| "secret".to_string()).collect(),
        ] {
            assert!(
                EndpointPolicy {
                    sensitive_keywords: keywords,
                    ..EndpointPolicy::default()
                }
                .validate()
                .is_err()
            );
        }

        for directories in [
            vec!["d".repeat(1_025)],
            (0..17).map(|_| "/tmp".to_string()).collect(),
        ] {
            assert!(
                EndpointPolicy {
                    watched_directories: directories,
                    ..EndpointPolicy::default()
                }
                .validate()
                .is_err()
            );
        }
        assert!(
            EndpointPolicy {
                watched_directories: vec!["/tmp".to_string()],
                ..EndpointPolicy::default()
            }
            .validate()
            .is_ok()
        );
    }

    #[test]
    fn policy_patch_merges_omitted_fields_and_leaves_policy_on_error() {
        let policy = EndpointPolicy::default();
        let patch = EndpointPolicyPatch {
            capture_enabled: Some(false),
            sensitive_keywords: Some(vec!["secret".to_string()]),
            ..EndpointPolicyPatch::default()
        };
        let merged = policy.merged(&patch).expect("patch is valid");
        assert!(!merged.capture_enabled);
        assert_eq!(merged.sensitive_keywords, vec!["secret"]);
        assert_eq!(merged.recording_frame_interval_secs, 10);
        assert!(!merged.domain_policy_enabled);
        assert_eq!(policy, EndpointPolicy::default());

        let invalid = EndpointPolicyPatch {
            recording_frame_interval_secs: Some(1),
            ..EndpointPolicyPatch::default()
        };
        assert!(policy.merged(&invalid).is_err());
    }

    #[test]
    fn binding_target_requires_exact_shape() {
        let id = Uuid::now_v7();
        assert_eq!(
            BindingTarget::from_parts("unbound", None, None).unwrap(),
            BindingTarget::Unbound
        );
        assert!(BindingTarget::from_parts("unbound", Some(id), None).is_err());
        assert_eq!(
            BindingTarget::from_parts("employee", Some(id), None).unwrap(),
            BindingTarget::Employee(id)
        );
        assert!(BindingTarget::from_parts("employee", None, None).is_err());
        assert!(BindingTarget::from_parts("employee", Some(id), Some(id)).is_err());
        assert_eq!(
            BindingTarget::from_parts("room", None, Some(id)).unwrap(),
            BindingTarget::Room(id)
        );
        assert!(BindingTarget::from_parts("room", Some(id), Some(id)).is_err());
        assert!(BindingTarget::from_parts("other", None, None).is_err());
    }

    #[test]
    fn employee_mapping_from_directory_user_trims_and_falls_back() {
        let user = DirectoryUser {
            brainid_user_id: " u-1 ".to_string(),
            username: " ada ".to_string(),
            full_name: "   ".to_string(),
            email: " ada@example.test ".to_string(),
            phone: "  ".to_string(),
            department: " Eng / Core ".to_string(),
            status: " active ".to_string(),
        };
        let mut employee = Employee::from_directory_user(&user, now());
        assert_eq!(employee.brainid_user_id, "u-1");
        assert_eq!(employee.employee_number, "ada");
        assert_eq!(employee.name, "ada");
        assert_eq!(employee.email.as_deref(), Some("ada@example.test"));
        assert_eq!(employee.phone, None);
        assert_eq!(employee.department.as_deref(), Some("Eng / Core"));
        assert_eq!(employee.status.as_deref(), Some("active"));
        assert_eq!(employee.created_at, now());
        assert_eq!(employee.updated_at, now());

        let id = employee.id;
        let created_at = employee.created_at;
        let updated = DirectoryUser {
            brainid_user_id: "u-1".to_string(),
            username: "ada".to_string(),
            full_name: " Ada Lovelace ".to_string(),
            email: String::new(),
            phone: " 555 ".to_string(),
            department: String::new(),
            status: " disabled ".to_string(),
        };
        employee.apply_directory_user(&updated, now() + chrono::Duration::seconds(5));
        assert_eq!(employee.id, id);
        assert_eq!(employee.created_at, created_at);
        assert_eq!(employee.name, "Ada Lovelace");
        assert_eq!(employee.email, None);
        assert_eq!(employee.phone.as_deref(), Some("555"));
        assert_eq!(employee.department, None);
        assert_eq!(employee.status.as_deref(), Some("disabled"));
        assert_eq!(employee.updated_at, now() + chrono::Duration::seconds(5));
    }

    #[test]
    fn device_new_defaults_and_binding_and_online_helpers() {
        let registration = registration().validated().unwrap();
        let mut device = EndpointDevice::new(
            "SB-ABCDEF".to_string(),
            "hash".to_string(),
            &registration,
            now(),
        );
        assert_eq!(device.policy, EndpointPolicy::default());
        assert_eq!(device.policy_revision, 1);
        assert_eq!(device.status, AgentStatus::Unknown);
        assert_eq!(device.binding().kind, BindingKind::Unbound);
        assert!(!device.is_online(now(), 60));
        assert!(!device.is_online(now() + chrono::Duration::seconds(1), 60));

        device.last_seen_at = Some(now());
        assert!(device.is_online(now(), 60));
        assert!(device.is_online(now() + chrono::Duration::seconds(60), 60));
        assert!(!device.is_online(now() + chrono::Duration::seconds(61), 60));

        device.policy_revision = 1;
        device
            .apply_policy(
                EndpointPolicyPatch {
                    capture_enabled: Some(false),
                    ..EndpointPolicyPatch::default()
                },
                now() + chrono::Duration::seconds(5),
            )
            .unwrap();
        assert_eq!(device.policy_revision, 2);
        assert!(!device.policy.capture_enabled);
        let previous = device.clone();
        assert!(
            device
                .apply_policy(
                    EndpointPolicyPatch {
                        activity_interval_secs: Some(1),
                        ..EndpointPolicyPatch::default()
                    },
                    now(),
                )
                .is_err()
        );
        assert_eq!(device, previous);
    }

    #[test]
    fn command_payload_and_result_validation() {
        let device_id = Uuid::now_v7();
        assert_eq!(
            CommandType::parse("capture_snapshot"),
            Some(CommandType::CaptureSnapshot)
        );
        assert!(
            EndpointCommand::create(device_id, "capture_snapshot", None, now()).is_err(),
            "legacy snapshot command creation is rejected"
        );
        let message =
            EndpointCommand::create(device_id, "message", Some(json!({"text": "hello"})), now())
                .expect("valid");
        assert_eq!(message.payload, json!({"text": "hello"}));
        assert!(
            EndpointCommand::create(device_id, "message", Some(json!({"text": ""})), now())
                .is_err()
        );
        assert!(
            EndpointCommand::create(
                device_id,
                "message",
                Some(json!({"text": "x".repeat(1001)})),
                now(),
            )
            .is_err()
        );
        assert!(
            EndpointCommand::create(
                device_id,
                "message",
                Some(json!({"text": "ok", "extra": true})),
                now(),
            )
            .is_err()
        );
        assert!(EndpointCommand::create(device_id, "unknown", None, now()).is_err());

        let result = validate_command_result("succeeded", Some(json!({"done": true}))).unwrap();
        assert_eq!(result.status, CommandStatus::Succeeded);
        assert!(validate_command_result("pending", None).is_err());
        assert!(validate_command_result("failed", Some(json!("text"))).is_err());
    }

    #[test]
    fn event_and_screenshot_validation_reject_invalid_inputs() {
        let device_id = Uuid::now_v7();
        let base = NewEndpointEvent {
            event_id: "event-1".to_string(),
            kind: "process".to_string(),
            occurred_at: "2026-12-30T09:00:00Z".to_string(),
            app_name: None,
            window_title: None,
            url: None,
            domain: None,
            pid: Some(42),
            process_name: None,
            file_path: None,
            severity: Some("info".to_string()),
            summary: "started".to_string(),
            details: json!({"k": "v"}),
        };
        let event = EndpointEvent::create(device_id, base.clone(), now()).expect("event is valid");
        assert_eq!(event.kind, EndpointEventKind::Process);
        assert_eq!(event.severity, Some(EndpointEventSeverity::Info));
        assert_eq!(event.received_at, now());

        let mut bad = base.clone();
        bad.kind = "unknown".to_string();
        assert!(EndpointEvent::create(device_id, bad, now()).is_err());
        let mut bad = base.clone();
        bad.occurred_at = "not-a-date".to_string();
        assert!(EndpointEvent::create(device_id, bad, now()).is_err());
        let mut bad = base.clone();
        bad.details = json!({"blob": "x".repeat(MAX_EVENT_DETAILS_BYTES)});
        assert!(EndpointEvent::create(device_id, bad, now()).is_err());
        let mut bad = base;
        bad.details = json!(["array"]);
        assert!(EndpointEvent::create(device_id, bad, now()).is_err());

        assert_eq!(
            ScreenshotKind::parse("snapshot"),
            Some(ScreenshotKind::Snapshot)
        );
        let upload = ScreenshotUpload {
            frame_id: "frame-1".to_string(),
            captured_at: "2026-12-30T09:00:00Z".to_string(),
            kind: "recording_frame".to_string(),
            recording_id: Some("rec-1".to_string()),
            monitor: "primary".to_string(),
            width: 1920,
            height: 1080,
            mime_type: "image/jpeg".to_string(),
            visual_hash: Some("abc".to_string()),
            data_base64: "AAAA".to_string(),
        };
        let validated = upload.clone().validate().expect("upload is valid");
        assert_eq!(validated.kind, ScreenshotKind::RecordingFrame);
        assert_eq!(validated.recording_id.as_deref(), Some("rec-1"));
        let mut bad = upload.clone();
        bad.kind = "snapshot".to_string();
        assert!(bad.validate().is_err());
        let mut bad = upload.clone();
        bad.recording_id = None;
        assert!(bad.validate().is_err());
        let mut bad = upload.clone();
        bad.recording_id = Some(" ".to_string());
        assert!(bad.validate().is_err());
        let mut bad = upload.clone();
        bad.mime_type = "image/webp".to_string();
        assert!(bad.validate().is_err());
        let mut bad = upload.clone();
        bad.width = 0;
        assert!(bad.validate().is_err());
        let mut bad = upload.clone();
        bad.height = 16_385;
        assert!(bad.validate().is_err());
        let mut bad = upload;
        bad.data_base64 = " ".to_string();
        assert!(bad.validate().is_err());
    }
}
