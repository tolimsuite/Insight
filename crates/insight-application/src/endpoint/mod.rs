//! Endpoint device management, employee binding, and agent ingestion use cases.

use std::sync::Arc;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use chrono::{DateTime, Duration, Utc};
use insight_domain::endpoint::{
    AgentHeartbeat, AgentRegistration, BindingKind, BindingTarget, CommandCompletion,
    DirectoryError, DirectoryUserQuery, Employee, EmployeeDirectory, EndpointCommand,
    EndpointControl, EndpointDevice, EndpointDeviceFilter, EndpointEvent, EndpointEventFilter,
    EndpointEventKind, EndpointPolicyPatch, EndpointRepository, EndpointRepositoryError,
    EndpointSummary, MAX_AGENT_EVENT_BATCH, NewEndpointEvent, ScreenshotContent, ScreenshotFilter,
    ScreenshotKind, ScreenshotMetadata, ScreenshotRecord, ScreenshotUpload,
    validate_command_result,
};
use insight_shared::config::EndpointSettings;
use insight_shared::crypto::{constant_time_eq, sha256_hex};
use serde_json::Value;
use thiserror::Error;
use uuid::Uuid;

/// Default page size for endpoint, employee, screenshot, and command listings.
pub const DEFAULT_PAGE_SIZE: u32 = 20;
/// Largest page size for endpoint, employee, screenshot, and command listings.
pub const MAX_PAGE_SIZE: u32 = 100;
/// Default page size for endpoint event listings.
pub const DEFAULT_EVENT_PAGE_SIZE: u32 = 50;
/// Largest page size for endpoint event listings.
pub const MAX_EVENT_PAGE_SIZE: u32 = 200;

const REGISTRATION_ATTEMPTS: usize = 5;

/// One-based pagination query before defaults and bounds are applied.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PageQuery {
    /// Requested page number.
    pub page: Option<u32>,
    /// Requested page size.
    pub size: Option<u32>,
}

/// One page of endpoint-owned resources.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EndpointPage<T> {
    /// Items on this page.
    pub items: Vec<T>,
    /// Total matching items.
    pub total: u64,
    /// One-based page number.
    pub page: u32,
    /// Page size.
    pub size: u32,
}

/// Device state plus the computed online flag.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EndpointDeviceView {
    /// Device state.
    pub device: EndpointDevice,
    /// Whether the device heartbeated within the configured offline window.
    pub online: bool,
}

/// Registration request including the enrollment token.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegisterAgentInput {
    /// Shared enrollment token.
    pub enrollment_token: String,
    /// Registration fields reported by the agent.
    pub registration: AgentRegistration,
}

/// Successful registration with the one-time plaintext device token.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegisteredAgent {
    /// Persisted device state.
    pub device: EndpointDevice,
    /// Plaintext device token returned once to the agent.
    pub device_token: String,
    /// Server time at registration.
    pub server_time: DateTime<Utc>,
}

/// Device list query.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DeviceListRequest {
    /// Pagination.
    pub page: PageQuery,
    /// Exact device status filter.
    pub status: Option<String>,
    /// Binding kind filter value.
    pub binding_kind: Option<String>,
    /// Case-insensitive substring search.
    pub search: Option<String>,
}

/// Event list query.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EventListRequest {
    /// Pagination.
    pub page: PageQuery,
    /// Event kind filter value.
    pub kind: Option<String>,
    /// Inclusive lower occurrence bound.
    pub from: Option<DateTime<Utc>>,
    /// Exclusive upper occurrence bound.
    pub to: Option<DateTime<Utc>>,
}

/// Screenshot list query.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ScreenshotListRequest {
    /// Pagination.
    pub page: PageQuery,
    /// Screenshot kind filter value.
    pub kind: Option<String>,
    /// Recording identifier filter.
    pub recording_id: Option<String>,
}

/// Optional profile patch where `None` keeps and `Some(None)` clears.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UpdateDeviceProfileInput {
    /// Optional display name patch.
    pub name: Option<Option<String>>,
    /// Optional device number patch.
    pub device_number: Option<Option<String>>,
}

/// Binding update request shape before validation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BindingUpdateInput {
    /// Binding kind value.
    pub kind: String,
    /// Target employee identifier.
    pub employee_id: Option<Uuid>,
    /// Target room identifier.
    pub room_id: Option<Uuid>,
}

/// Event batch ingestion counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IngestResult {
    /// Newly inserted events.
    pub accepted: u64,
    /// Events skipped as duplicates.
    pub duplicates: u64,
}

/// Screenshot upload outcome with idempotency flag.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScreenshotUploadResult {
    /// Stored metadata.
    pub metadata: ScreenshotMetadata,
    /// Whether a new row was created.
    pub created: bool,
}

/// Errors returned by endpoint management and ingestion use cases.
#[derive(Debug, Error)]
pub enum EndpointServiceError {
    /// Registration is disabled because no enrollment token is configured.
    #[error("endpoint enrollment is disabled")]
    EnrollmentDisabled,
    /// The enrollment token did not match the configured token.
    #[error("invalid enrollment token")]
    InvalidEnrollmentToken,
    /// The device token is unknown or malformed.
    #[error("invalid device token")]
    InvalidDeviceToken,
    /// Registration input failed validation.
    #[error("invalid agent registration: {0}")]
    InvalidRegistration(String),
    /// Heartbeat input failed validation.
    #[error("invalid heartbeat: {0}")]
    InvalidHeartbeat(String),
    /// Binding request shape is invalid.
    #[error("invalid binding: {0}")]
    InvalidBinding(String),
    /// The target employee is already bound to another device.
    #[error("employee is already bound to another device")]
    EmployeeAlreadyBound,
    /// The target room is already bound to another device.
    #[error("room is already bound to another device")]
    RoomAlreadyBound,
    /// A device number is already in use.
    #[error("a device with this device number already exists")]
    DeviceNumberAlreadyExists,
    /// The requested employee does not exist.
    #[error("employee not found")]
    EmployeeNotFound,
    /// The requested room does not exist.
    #[error("room not found")]
    RoomNotFound,
    /// The requested endpoint device does not exist.
    #[error("endpoint device not found")]
    EndpointDeviceNotFound,
    /// The requested screenshot does not exist for this device.
    #[error("screenshot not found")]
    ScreenshotNotFound,
    /// The requested command does not belong to this device.
    #[error("command not found")]
    CommandNotFound,
    /// The requested command already has a terminal result.
    #[error("command already completed")]
    CommandAlreadyCompleted,
    /// BrainID directory origin or credentials are not configured.
    #[error("BrainID employee directory is not configured")]
    DirectoryNotConfigured,
    /// BrainID directory request failed safely.
    #[error("BrainID employee directory is unavailable: {0}")]
    DirectoryUnavailable(String),
    /// Device profile input failed validation.
    #[error("invalid device input: {0}")]
    InvalidDevice(String),
    /// Policy patch failed validation.
    #[error("invalid endpoint policy: {0}")]
    InvalidPolicy(String),
    /// Command type, payload, or result failed validation.
    #[error("invalid command: {0}")]
    InvalidCommand(String),
    /// Agent event batch failed validation.
    #[error("invalid agent events: {0}")]
    InvalidAgentEvents(String),
    /// Agent screenshot failed validation.
    #[error("invalid agent screenshot: {0}")]
    InvalidAgentScreenshot(String),
    /// Decoded screenshot exceeds the configured maximum size.
    #[error("screenshot exceeds the configured maximum size")]
    ScreenshotTooLarge,
    /// Query parameters are invalid.
    #[error("invalid query parameters: {0}")]
    InvalidQuery(String),
    /// The repository failed unexpectedly.
    #[error(transparent)]
    Repository(#[from] EndpointRepositoryError),
}

/// Use cases for admin endpoint management and agent ingestion.
#[derive(Clone)]
pub struct EndpointService {
    repository: Arc<dyn EndpointRepository>,
    directory: Arc<dyn EmployeeDirectory>,
    settings: EndpointSettings,
}

struct PageBounds {
    page: u32,
    size: u32,
    offset: u64,
}

impl EndpointService {
    /// Create a service backed by the repository, directory, and server settings.
    pub fn new(
        repository: Arc<dyn EndpointRepository>,
        directory: Arc<dyn EmployeeDirectory>,
        settings: EndpointSettings,
    ) -> Self {
        Self {
            repository,
            directory,
            settings,
        }
    }

    /// Register a new device or rotate the token of an existing device UID.
    pub async fn register_agent(
        &self,
        input: RegisterAgentInput,
        now: DateTime<Utc>,
    ) -> Result<RegisteredAgent, EndpointServiceError> {
        if self.settings.enrollment_token.trim().is_empty() {
            return Err(EndpointServiceError::EnrollmentDisabled);
        }
        if !constant_time_eq(
            input.enrollment_token.as_bytes(),
            self.settings.enrollment_token.as_bytes(),
        ) {
            return Err(EndpointServiceError::InvalidEnrollmentToken);
        }
        let registration = input
            .registration
            .validated()
            .map_err(|error| EndpointServiceError::InvalidRegistration(error.to_string()))?;

        for _ in 0..REGISTRATION_ATTEMPTS {
            if let Some(mut device) = self
                .repository
                .find_device_by_uid(&registration.device_uid)
                .await
                .map_err(map_repository_error)?
            {
                let device_token = generate_device_token();
                let token_hash = sha256_hex(device_token.as_bytes());
                device.apply_registration(&registration, token_hash, now);
                match self.repository.update_device_registration(&device).await {
                    Ok(true) => {
                        return Ok(RegisteredAgent {
                            device,
                            device_token,
                            server_time: now,
                        });
                    }
                    Ok(false) | Err(EndpointRepositoryError::DeviceTokenHashExists) => continue,
                    Err(error) => return Err(map_repository_error(error)),
                }
            } else {
                let device_token = generate_device_token();
                let token_hash = sha256_hex(device_token.as_bytes());
                let device_code = generate_device_code();
                let device = EndpointDevice::new(device_code, token_hash, &registration, now);
                match self.repository.insert_device(&device).await {
                    Ok(()) => {
                        return Ok(RegisteredAgent {
                            device,
                            device_token,
                            server_time: now,
                        });
                    }
                    Err(EndpointRepositoryError::DeviceCodeExists)
                    | Err(EndpointRepositoryError::DeviceTokenHashExists)
                    | Err(EndpointRepositoryError::DeviceUidExists) => continue,
                    Err(error) => return Err(map_repository_error(error)),
                }
            }
        }
        Err(EndpointServiceError::Repository(
            EndpointRepositoryError::InvalidData(
                "could not allocate a unique device code or token".to_string(),
            ),
        ))
    }

    /// Authenticate a device bearer token and return its device.
    pub async fn authenticate_device(
        &self,
        token: &str,
    ) -> Result<EndpointDevice, EndpointServiceError> {
        if !is_device_token_shape(token) {
            return Err(EndpointServiceError::InvalidDeviceToken);
        }
        let token_hash = sha256_hex(token.as_bytes());
        let device = self
            .repository
            .find_device_by_token_hash(&token_hash)
            .await
            .map_err(map_repository_error)?
            .ok_or(EndpointServiceError::InvalidDeviceToken)?;
        if !constant_time_eq(token_hash.as_bytes(), device.token_hash.as_bytes()) {
            return Err(EndpointServiceError::InvalidDeviceToken);
        }
        Ok(device)
    }

    /// Apply a heartbeat and set `last_seen_at` to `now`.
    pub async fn heartbeat(
        &self,
        device_id: Uuid,
        heartbeat: AgentHeartbeat,
        now: DateTime<Utc>,
    ) -> Result<DateTime<Utc>, EndpointServiceError> {
        let mut device = self.get_device_state(device_id).await?;
        device
            .apply_heartbeat(heartbeat, now)
            .map_err(|error| EndpointServiceError::InvalidHeartbeat(error.to_string()))?;
        let updated = self
            .repository
            .update_device_heartbeat(&device)
            .await
            .map_err(map_repository_error)?;
        if !updated {
            return Err(EndpointServiceError::EndpointDeviceNotFound);
        }
        Ok(now)
    }

    /// Mark pending commands delivered and return the device with those commands.
    pub async fn poll_control(
        &self,
        device_id: Uuid,
        now: DateTime<Utc>,
    ) -> Result<EndpointControl, EndpointServiceError> {
        self.repository
            .poll_control(device_id, now)
            .await
            .map_err(map_repository_error)?
            .ok_or(EndpointServiceError::EndpointDeviceNotFound)
    }

    /// Record a command result, rejecting missing or already completed commands.
    pub async fn report_command_result(
        &self,
        device_id: Uuid,
        command_id: Uuid,
        status: &str,
        result: Option<Value>,
        now: DateTime<Utc>,
    ) -> Result<(), EndpointServiceError> {
        let validated = validate_command_result(status, result)
            .map_err(|error| EndpointServiceError::InvalidCommand(error.to_string()))?;
        let outcome = self
            .repository
            .complete_command(
                device_id,
                command_id,
                validated.status,
                validated.result.as_ref(),
                now,
            )
            .await
            .map_err(map_repository_error)?;
        match outcome {
            CommandCompletion::Completed => Ok(()),
            CommandCompletion::NotFound => Err(EndpointServiceError::CommandNotFound),
            CommandCompletion::AlreadyCompleted => {
                Err(EndpointServiceError::CommandAlreadyCompleted)
            }
        }
    }

    /// Validate and insert an agent event batch, counting duplicates.
    pub async fn ingest_events(
        &self,
        device_id: Uuid,
        events: Vec<NewEndpointEvent>,
        now: DateTime<Utc>,
    ) -> Result<IngestResult, EndpointServiceError> {
        if events.is_empty() || events.len() > MAX_AGENT_EVENT_BATCH {
            return Err(EndpointServiceError::InvalidAgentEvents(format!(
                "events must contain between 1 and {MAX_AGENT_EVENT_BATCH} items"
            )));
        }
        let total = events.len() as u64;
        let mut validated = Vec::with_capacity(events.len());
        for event in events {
            validated.push(
                EndpointEvent::create(device_id, event, now)
                    .map_err(|error| EndpointServiceError::InvalidAgentEvents(error.to_string()))?,
            );
        }
        let accepted = self
            .repository
            .insert_events(&validated)
            .await
            .map_err(map_repository_error)?;
        Ok(IngestResult {
            accepted,
            duplicates: total - accepted,
        })
    }

    /// Validate, decode, and idempotently store a screenshot frame.
    pub async fn upload_screenshot(
        &self,
        device_id: Uuid,
        upload: ScreenshotUpload,
        now: DateTime<Utc>,
    ) -> Result<ScreenshotUploadResult, EndpointServiceError> {
        let validated = upload
            .validate()
            .map_err(|error| EndpointServiceError::InvalidAgentScreenshot(error.to_string()))?;
        let decoded = STANDARD
            .decode(validated.data_base64.as_bytes())
            .map_err(|_| {
                EndpointServiceError::InvalidAgentScreenshot(
                    "dataBase64 is not valid base64".to_string(),
                )
            })?;
        if decoded.is_empty() {
            return Err(EndpointServiceError::InvalidAgentScreenshot(
                "decoded image data must not be empty".to_string(),
            ));
        }
        if decoded.len() > self.settings.max_screenshot_bytes {
            return Err(EndpointServiceError::ScreenshotTooLarge);
        }
        if !matches_image_magic(&validated.mime_type, &decoded) {
            return Err(EndpointServiceError::InvalidAgentScreenshot(format!(
                "image bytes do not match {}",
                validated.mime_type
            )));
        }
        let byte_size =
            u32::try_from(decoded.len()).map_err(|_| EndpointServiceError::ScreenshotTooLarge)?;
        let metadata = ScreenshotMetadata {
            id: Uuid::now_v7(),
            device_id,
            frame_id: validated.frame_id,
            kind: validated.kind,
            recording_id: validated.recording_id,
            captured_at: validated.captured_at,
            received_at: now,
            monitor: validated.monitor,
            width: validated.width,
            height: validated.height,
            mime_type: validated.mime_type,
            visual_hash: validated.visual_hash,
            byte_size,
        };
        let record = ScreenshotRecord {
            metadata,
            image_data: decoded,
        };
        let (metadata, created) = self
            .repository
            .insert_screenshot_if_absent(&record)
            .await
            .map_err(map_repository_error)?;
        Ok(ScreenshotUploadResult { metadata, created })
    }

    /// List employees from the BrainID directory and cache them locally.
    pub async fn list_employees(
        &self,
        page: PageQuery,
        search: Option<String>,
    ) -> Result<EndpointPage<Employee>, EndpointServiceError> {
        let bounds = page_bounds(page, DEFAULT_PAGE_SIZE, MAX_PAGE_SIZE)?;
        let keyword = normalize_filter(search);
        let directory_page = self
            .directory
            .list_users(&DirectoryUserQuery {
                page: bounds.page,
                size: bounds.size,
                keyword,
            })
            .await
            .map_err(map_directory_error)?;
        let items = if directory_page.items.is_empty() {
            Vec::new()
        } else {
            self.repository
                .upsert_directory_users(&directory_page.items, Utc::now())
                .await
                .map_err(map_repository_error)?
        };
        Ok(EndpointPage {
            items,
            total: directory_page.total,
            page: bounds.page,
            size: bounds.size,
        })
    }

    /// Return aggregate endpoint counts.
    pub async fn summary(
        &self,
        now: DateTime<Utc>,
    ) -> Result<EndpointSummary, EndpointServiceError> {
        let offline_after = i64::try_from(self.settings.offline_after_secs).unwrap_or(i64::MAX);
        let online_since = now - Duration::seconds(offline_after);
        let dlp_since = now - Duration::hours(24);
        self.repository
            .device_summary(online_since, dlp_since)
            .await
            .map_err(map_repository_error)
    }

    /// List devices with status, binding, and search filters.
    pub async fn list_devices(
        &self,
        request: DeviceListRequest,
        now: DateTime<Utc>,
    ) -> Result<EndpointPage<EndpointDeviceView>, EndpointServiceError> {
        let bounds = page_bounds(request.page, DEFAULT_PAGE_SIZE, MAX_PAGE_SIZE)?;
        let status = normalize_filter(request.status);
        let search = normalize_filter(request.search);
        let binding = match normalize_filter(request.binding_kind) {
            None => None,
            Some(value) => Some(BindingKind::parse(&value).ok_or_else(|| {
                EndpointServiceError::InvalidQuery(
                    "bindingKind must be unbound, employee, or room".to_string(),
                )
            })?),
        };
        let filter = EndpointDeviceFilter {
            status,
            binding,
            search,
        };
        let devices = self
            .repository
            .list_devices(&filter, bounds.size, bounds.offset)
            .await
            .map_err(map_repository_error)?;
        let total = self
            .repository
            .count_devices(&filter)
            .await
            .map_err(map_repository_error)?;
        let items = devices
            .into_iter()
            .map(|device| self.device_view(device, now))
            .collect();
        Ok(EndpointPage {
            items,
            total,
            page: bounds.page,
            size: bounds.size,
        })
    }

    /// Read one device with its computed online flag.
    pub async fn get_device(
        &self,
        id: Uuid,
        now: DateTime<Utc>,
    ) -> Result<EndpointDeviceView, EndpointServiceError> {
        let device = self.get_device_state(id).await?;
        Ok(self.device_view(device, now))
    }

    /// Patch display name and/or device number.
    pub async fn update_device(
        &self,
        id: Uuid,
        input: UpdateDeviceProfileInput,
        now: DateTime<Utc>,
    ) -> Result<EndpointDeviceView, EndpointServiceError> {
        let mut device = self.get_device_state(id).await?;
        device
            .apply_profile_update(input.name, input.device_number, now)
            .map_err(|error| EndpointServiceError::InvalidDevice(error.to_string()))?;
        let updated = self
            .repository
            .update_device_profile(
                id,
                device.name.as_deref(),
                device.device_number.as_deref(),
                now,
            )
            .await
            .map_err(map_repository_error)?;
        if !updated {
            return Err(EndpointServiceError::EndpointDeviceNotFound);
        }
        Ok(self.device_view(device, now))
    }

    /// Update the one-to-one employee or room binding of a device.
    pub async fn update_binding(
        &self,
        id: Uuid,
        input: BindingUpdateInput,
        now: DateTime<Utc>,
    ) -> Result<EndpointDeviceView, EndpointServiceError> {
        let device = self.get_device_state(id).await?;
        let target = BindingTarget::from_parts(&input.kind, input.employee_id, input.room_id)
            .map_err(|error| EndpointServiceError::InvalidBinding(error.to_string()))?;
        let (employee_id, room_id) = match target {
            BindingTarget::Unbound => (None, None),
            BindingTarget::Employee(employee_id) => {
                if self
                    .repository
                    .find_employee(employee_id)
                    .await
                    .map_err(map_repository_error)?
                    .is_none()
                {
                    return Err(EndpointServiceError::EmployeeNotFound);
                }
                (Some(employee_id), None)
            }
            BindingTarget::Room(room_id) => {
                if self
                    .repository
                    .find_room_summary(room_id)
                    .await
                    .map_err(map_repository_error)?
                    .is_none()
                {
                    return Err(EndpointServiceError::RoomNotFound);
                }
                (None, Some(room_id))
            }
        };
        let updated = self
            .repository
            .update_device_binding(device.id, employee_id, room_id, now)
            .await
            .map_err(map_repository_error)?;
        if !updated {
            return Err(EndpointServiceError::EndpointDeviceNotFound);
        }
        let reloaded = self.get_device_state(device.id).await?;
        Ok(self.device_view(reloaded, now))
    }

    /// Merge, validate, and persist a partial policy patch.
    pub async fn update_policy(
        &self,
        id: Uuid,
        patch: EndpointPolicyPatch,
        now: DateTime<Utc>,
    ) -> Result<EndpointDeviceView, EndpointServiceError> {
        let mut device = self.get_device_state(id).await?;
        device
            .apply_policy(patch, now)
            .map_err(|error| EndpointServiceError::InvalidPolicy(error.to_string()))?;
        let updated = self
            .repository
            .update_device_policy(&device)
            .await
            .map_err(map_repository_error)?;
        if !updated {
            return Err(EndpointServiceError::EndpointDeviceNotFound);
        }
        Ok(self.device_view(device, now))
    }

    /// List events for a device with kind, time, and pagination filters.
    pub async fn list_events(
        &self,
        device_id: Uuid,
        request: EventListRequest,
    ) -> Result<EndpointPage<EndpointEvent>, EndpointServiceError> {
        self.ensure_device_exists(device_id).await?;
        let bounds = page_bounds(request.page, DEFAULT_EVENT_PAGE_SIZE, MAX_EVENT_PAGE_SIZE)?;
        let kind = match normalize_filter(request.kind) {
            None => None,
            Some(value) => Some(EndpointEventKind::parse(&value).ok_or_else(|| {
                EndpointServiceError::InvalidQuery(
                    "kind must be process, activity, communication, network, file, dlp, or system"
                        .to_string(),
                )
            })?),
        };
        let filter = EndpointEventFilter {
            kind,
            from: request.from,
            to: request.to,
        };
        let items = self
            .repository
            .list_events(device_id, &filter, bounds.size, bounds.offset)
            .await
            .map_err(map_repository_error)?;
        let total = self
            .repository
            .count_events(device_id, &filter)
            .await
            .map_err(map_repository_error)?;
        Ok(EndpointPage {
            items,
            total,
            page: bounds.page,
            size: bounds.size,
        })
    }

    /// List screenshot metadata for a device with kind and recording filters.
    pub async fn list_screenshots(
        &self,
        device_id: Uuid,
        request: ScreenshotListRequest,
    ) -> Result<EndpointPage<ScreenshotMetadata>, EndpointServiceError> {
        self.ensure_device_exists(device_id).await?;
        let bounds = page_bounds(request.page, DEFAULT_PAGE_SIZE, MAX_PAGE_SIZE)?;
        let kind = match normalize_filter(request.kind) {
            None => None,
            Some(value) => Some(ScreenshotKind::parse(&value).ok_or_else(|| {
                EndpointServiceError::InvalidQuery(
                    "kind must be snapshot or recording_frame".to_string(),
                )
            })?),
        };
        let filter = ScreenshotFilter {
            kind,
            recording_id: normalize_filter(request.recording_id),
        };
        let items = self
            .repository
            .list_screenshots(device_id, &filter, bounds.size, bounds.offset)
            .await
            .map_err(map_repository_error)?;
        let total = self
            .repository
            .count_screenshots(device_id, &filter)
            .await
            .map_err(map_repository_error)?;
        Ok(EndpointPage {
            items,
            total,
            page: bounds.page,
            size: bounds.size,
        })
    }

    /// Return stored screenshot bytes when the screenshot belongs to the device.
    pub async fn screenshot_content(
        &self,
        device_id: Uuid,
        screenshot_id: Uuid,
    ) -> Result<ScreenshotContent, EndpointServiceError> {
        self.repository
            .find_screenshot_content(device_id, screenshot_id)
            .await
            .map_err(map_repository_error)?
            .ok_or(EndpointServiceError::ScreenshotNotFound)
    }

    /// Validate and queue a command for a device.
    pub async fn create_command(
        &self,
        device_id: Uuid,
        command_type: &str,
        payload: Option<Value>,
        now: DateTime<Utc>,
    ) -> Result<EndpointCommand, EndpointServiceError> {
        self.ensure_device_exists(device_id).await?;
        let command = EndpointCommand::create(device_id, command_type, payload, now)
            .map_err(|error| EndpointServiceError::InvalidCommand(error.to_string()))?;
        self.repository
            .insert_command(&command)
            .await
            .map_err(map_repository_error)?;
        Ok(command)
    }

    /// List commands for a device, newest first.
    pub async fn list_commands(
        &self,
        device_id: Uuid,
        page: PageQuery,
    ) -> Result<EndpointPage<EndpointCommand>, EndpointServiceError> {
        self.ensure_device_exists(device_id).await?;
        let bounds = page_bounds(page, DEFAULT_PAGE_SIZE, MAX_PAGE_SIZE)?;
        let items = self
            .repository
            .list_commands(device_id, bounds.size, bounds.offset)
            .await
            .map_err(map_repository_error)?;
        let total = self
            .repository
            .count_commands(device_id)
            .await
            .map_err(map_repository_error)?;
        Ok(EndpointPage {
            items,
            total,
            page: bounds.page,
            size: bounds.size,
        })
    }

    async fn get_device_state(&self, id: Uuid) -> Result<EndpointDevice, EndpointServiceError> {
        self.repository
            .find_device_by_id(id)
            .await
            .map_err(map_repository_error)?
            .ok_or(EndpointServiceError::EndpointDeviceNotFound)
    }

    async fn ensure_device_exists(&self, id: Uuid) -> Result<(), EndpointServiceError> {
        if self
            .repository
            .find_device_by_id(id)
            .await
            .map_err(map_repository_error)?
            .is_none()
        {
            return Err(EndpointServiceError::EndpointDeviceNotFound);
        }
        Ok(())
    }

    fn device_view(&self, device: EndpointDevice, now: DateTime<Utc>) -> EndpointDeviceView {
        let online = device.is_online(now, self.settings.offline_after_secs);
        EndpointDeviceView { device, online }
    }
}

fn page_bounds(
    query: PageQuery,
    default_size: u32,
    max_size: u32,
) -> Result<PageBounds, EndpointServiceError> {
    let page = query.page.unwrap_or(1);
    if page == 0 {
        return Err(EndpointServiceError::InvalidQuery(
            "page must be greater than zero".to_string(),
        ));
    }
    let size = query.size.unwrap_or(default_size);
    if size == 0 || size > max_size {
        return Err(EndpointServiceError::InvalidQuery(format!(
            "size must be between 1 and {max_size}"
        )));
    }
    let offset = u64::from(page - 1) * u64::from(size);
    Ok(PageBounds { page, size, offset })
}

fn normalize_filter(value: Option<String>) -> Option<String> {
    value.and_then(|value| {
        let trimmed = value.trim();
        if trimmed.is_empty() {
            None
        } else {
            Some(trimmed.to_string())
        }
    })
}

fn map_repository_error(error: EndpointRepositoryError) -> EndpointServiceError {
    match error {
        EndpointRepositoryError::DeviceNumberExists => {
            EndpointServiceError::DeviceNumberAlreadyExists
        }
        EndpointRepositoryError::EmployeeAlreadyBound => EndpointServiceError::EmployeeAlreadyBound,
        EndpointRepositoryError::RoomAlreadyBound => EndpointServiceError::RoomAlreadyBound,
        other => EndpointServiceError::Repository(other),
    }
}

fn map_directory_error(error: DirectoryError) -> EndpointServiceError {
    match error {
        DirectoryError::NotConfigured => EndpointServiceError::DirectoryNotConfigured,
        DirectoryError::Unavailable(detail) => EndpointServiceError::DirectoryUnavailable(detail),
    }
}

fn generate_device_token() -> String {
    let first = Uuid::new_v4().simple().to_string();
    let second = Uuid::new_v4().simple().to_string();
    format!("{first}{second}")
}

fn generate_device_code() -> String {
    let bytes = Uuid::new_v4().into_bytes();
    format!("SB-{:02X}{:02X}{:02X}", bytes[0], bytes[1], bytes[2])
}

fn is_device_token_shape(token: &str) -> bool {
    token.len() == 64
        && token
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

fn matches_image_magic(mime_type: &str, bytes: &[u8]) -> bool {
    match mime_type {
        "image/jpeg" => bytes.starts_with(&[0xFF, 0xD8, 0xFF]),
        "image/png" => bytes.starts_with(&[0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A]),
        _ => false,
    }
}

#[cfg(test)]
mod tests;
