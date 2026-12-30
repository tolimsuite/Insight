use std::collections::BTreeMap;
use std::sync::Mutex;

use async_trait::async_trait;
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use chrono::{DateTime, Duration, Utc};
use insight_domain::endpoint::{
    AgentHeartbeat, AgentRegistration, BindingKind, CommandCompletion, CommandStatus,
    DirectoryError, DirectoryUser, DirectoryUserPage, DirectoryUserQuery, Employee,
    EmployeeDirectory, EmployeeSummary, EndpointCommand, EndpointControl, EndpointDevice,
    EndpointDeviceFilter, EndpointEvent, EndpointEventFilter, EndpointEventKind,
    EndpointPolicyPatch, EndpointRepository, EndpointRepositoryError, EndpointSummary,
    NewEndpointEvent, RoomSummary, ScreenshotContent, ScreenshotFilter, ScreenshotKind,
    ScreenshotMetadata, ScreenshotRecord, ScreenshotUpload,
};
use insight_shared::config::EndpointSettings;
use insight_shared::crypto::sha256_hex;
use serde_json::{Value, json};
use uuid::Uuid;

use super::*;

fn now() -> DateTime<Utc> {
    DateTime::from_timestamp(1_800_000_000, 0).expect("fixed timestamp is valid")
}

fn test_settings() -> EndpointSettings {
    EndpointSettings {
        enrollment_token: "enroll-secret".to_string(),
        max_screenshot_bytes: 1_024,
        offline_after_secs: 60,
    }
}

fn test_service() -> (EndpointService, Arc<FakeEndpointRepository>) {
    let directory = Arc::new(FakeEmployeeDirectory::default());
    let repository = Arc::new(FakeEndpointRepository::new());
    let service = EndpointService::new(repository.clone(), directory, test_settings());
    (service, repository)
}

fn test_service_with_directory(
    directory: Arc<FakeEmployeeDirectory>,
) -> (EndpointService, Arc<FakeEndpointRepository>) {
    let repository = Arc::new(FakeEndpointRepository::new());
    let service = EndpointService::new(repository.clone(), directory, test_settings());
    (service, repository)
}

fn directory_user(id: &str, username: &str, full_name: &str) -> DirectoryUser {
    DirectoryUser {
        brainid_user_id: id.to_string(),
        username: username.to_string(),
        full_name: full_name.to_string(),
        email: String::new(),
        phone: String::new(),
        department: String::new(),
        status: String::new(),
    }
}

async fn sync_employee(
    service: &EndpointService,
    directory: &FakeEmployeeDirectory,
    user: DirectoryUser,
) -> Employee {
    let brainid_user_id = user.brainid_user_id.clone();
    directory.add(user);
    service
        .list_employees(PageQuery::default(), None)
        .await
        .expect("directory listing syncs employees")
        .items
        .into_iter()
        .find(|employee| employee.brainid_user_id == brainid_user_id)
        .expect("synced employee is returned")
}

fn registration(uid: &str) -> AgentRegistration {
    AgentRegistration {
        device_uid: uid.to_string(),
        hostname: "host-1".to_string(),
        os: "macos".to_string(),
        os_version: "15.2".to_string(),
        arch: "aarch64".to_string(),
        agent_version: "0.1.0".to_string(),
    }
}

fn register_input(uid: &str) -> RegisterAgentInput {
    RegisterAgentInput {
        enrollment_token: "enroll-secret".to_string(),
        registration: registration(uid),
    }
}

async fn register_device(
    service: &EndpointService,
    uid: &str,
    at: DateTime<Utc>,
) -> RegisteredAgent {
    service
        .register_agent(register_input(uid), at)
        .await
        .expect("device registers")
}

fn base_event(event_id: &str) -> NewEndpointEvent {
    NewEndpointEvent {
        event_id: event_id.to_string(),
        kind: "process".to_string(),
        occurred_at: "2026-12-30T09:00:00Z".to_string(),
        app_name: Some("Terminal".to_string()),
        window_title: None,
        url: None,
        domain: None,
        pid: Some(42),
        process_name: None,
        file_path: None,
        severity: Some("info".to_string()),
        summary: "process started".to_string(),
        details: json!({"command": "ls"}),
    }
}

fn screenshot_upload(
    frame_id: &str,
    kind: &str,
    mime_type: &str,
    bytes: &[u8],
) -> ScreenshotUpload {
    ScreenshotUpload {
        frame_id: frame_id.to_string(),
        captured_at: "2026-12-30T09:00:00Z".to_string(),
        kind: kind.to_string(),
        recording_id: if kind == "recording_frame" {
            Some("rec-1".to_string())
        } else {
            None
        },
        monitor: "primary".to_string(),
        width: 1920,
        height: 1080,
        mime_type: mime_type.to_string(),
        visual_hash: Some("hash-1".to_string()),
        data_base64: STANDARD.encode(bytes),
    }
}

fn jpeg_bytes(extra: &[u8]) -> Vec<u8> {
    let mut bytes = vec![0xFF, 0xD8, 0xFF, 0xE0];
    bytes.extend_from_slice(extra);
    bytes
}

fn png_bytes(extra: &[u8]) -> Vec<u8> {
    let mut bytes = vec![0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A];
    bytes.extend_from_slice(extra);
    bytes
}

#[derive(Default)]
struct FakeState {
    employees: Vec<Employee>,
    rooms: Vec<RoomSummary>,
    devices: Vec<EndpointDevice>,
    events: Vec<EndpointEvent>,
    screenshots: Vec<ScreenshotRecord>,
    commands: Vec<EndpointCommand>,
}

struct FakeEndpointRepository {
    state: Mutex<FakeState>,
}

#[derive(Default)]
struct FakeEmployeeDirectoryState {
    users: Vec<DirectoryUser>,
    error: Option<DirectoryError>,
    queries: Vec<DirectoryUserQuery>,
}

#[derive(Default)]
struct FakeEmployeeDirectory {
    state: Mutex<FakeEmployeeDirectoryState>,
}

impl FakeEmployeeDirectory {
    fn add(&self, user: DirectoryUser) {
        self.state.lock().unwrap().users.push(user);
    }

    fn set_users(&self, users: Vec<DirectoryUser>) {
        self.state.lock().unwrap().users = users;
    }

    fn fail(&self, error: DirectoryError) {
        self.state.lock().unwrap().error = Some(error);
    }

    fn queries(&self) -> Vec<DirectoryUserQuery> {
        self.state.lock().unwrap().queries.clone()
    }
}

#[async_trait]
impl EmployeeDirectory for FakeEmployeeDirectory {
    async fn list_users(
        &self,
        query: &DirectoryUserQuery,
    ) -> Result<DirectoryUserPage, DirectoryError> {
        let mut state = self.state.lock().unwrap();
        state.queries.push(query.clone());
        if let Some(error) = &state.error {
            return Err(error.clone());
        }
        let keyword = query.keyword.as_deref().map(str::to_lowercase);
        let mut matching: Vec<_> = state
            .users
            .iter()
            .filter(|user| {
                let Some(keyword) = &keyword else {
                    return true;
                };
                let haystack = format!(
                    "{} {} {} {} {}",
                    user.username, user.full_name, user.email, user.phone, user.department
                )
                .to_lowercase();
                haystack.contains(keyword)
            })
            .cloned()
            .collect();
        let total = matching.len() as u64;
        let offset = usize::try_from((u64::from(query.page.max(1)) - 1) * u64::from(query.size))
            .unwrap_or(usize::MAX);
        let items = matching
            .drain(..)
            .skip(offset)
            .take(query.size as usize)
            .collect();
        Ok(DirectoryUserPage { items, total })
    }
}

impl FakeEndpointRepository {
    fn new() -> Self {
        Self {
            state: Mutex::new(FakeState::default()),
        }
    }

    fn seed_room(&self, room: RoomSummary) {
        self.state.lock().unwrap().rooms.push(room);
    }

    fn seed_screenshot(&self, record: ScreenshotRecord) {
        self.state.lock().unwrap().screenshots.push(record);
    }

    fn room(id: Uuid) -> RoomSummary {
        RoomSummary {
            id,
            platform: "douyin".to_string(),
            platform_room_id: format!("room-{id}"),
            display_name: Some("Studio".to_string()),
        }
    }

    fn device_count(&self) -> usize {
        self.state.lock().unwrap().devices.len()
    }
}

fn matches_device_filter(device: &EndpointDevice, filter: &EndpointDeviceFilter) -> bool {
    if let Some(status) = &filter.status
        && device.status.as_str() != status
    {
        return false;
    }
    if let Some(kind) = filter.binding {
        let matches_kind = match kind {
            BindingKind::Unbound => device.bound_employee.is_none() && device.bound_room.is_none(),
            BindingKind::Employee => device.bound_employee.is_some(),
            BindingKind::Room => device.bound_room.is_some(),
        };
        if !matches_kind {
            return false;
        }
    }
    if let Some(search) = &filter.search {
        let mut haystack = vec![
            device.device_code.clone(),
            device.device_number.clone().unwrap_or_default(),
            device.name.clone().unwrap_or_default(),
            device.hostname.clone(),
            device.current_app.clone().unwrap_or_default(),
        ];
        if let Some(employee) = &device.bound_employee {
            haystack.push(employee.name.clone());
            haystack.push(employee.employee_number.clone());
        }
        if let Some(room) = &device.bound_room {
            haystack.push(room.display_name.clone().unwrap_or_default());
            haystack.push(room.platform_room_id.clone());
        }
        let haystack = haystack.join(" ").to_lowercase();
        if !haystack.contains(&search.to_lowercase()) {
            return false;
        }
    }
    true
}

fn matches_event_filter(event: &EndpointEvent, filter: &EndpointEventFilter) -> bool {
    if let Some(kind) = filter.kind
        && event.kind != kind
    {
        return false;
    }
    if let Some(from) = filter.from
        && event.occurred_at < from
    {
        return false;
    }
    if let Some(to) = filter.to
        && event.occurred_at >= to
    {
        return false;
    }
    true
}

fn matches_screenshot_filter(screenshot: &ScreenshotMetadata, filter: &ScreenshotFilter) -> bool {
    if let Some(kind) = filter.kind
        && screenshot.kind != kind
    {
        return false;
    }
    if let Some(recording_id) = &filter.recording_id
        && screenshot.recording_id.as_deref() != Some(recording_id.as_str())
    {
        return false;
    }
    true
}

#[async_trait]
impl EndpointRepository for FakeEndpointRepository {
    async fn upsert_directory_users(
        &self,
        users: &[DirectoryUser],
        at: DateTime<Utc>,
    ) -> Result<Vec<Employee>, EndpointRepositoryError> {
        let mut state = self.state.lock().unwrap();
        let mut synced = Vec::with_capacity(users.len());
        for user in users {
            let brainid_user_id = user.brainid_user_id.trim();
            if let Some(existing) = state
                .employees
                .iter_mut()
                .find(|employee| employee.brainid_user_id == brainid_user_id)
            {
                existing.apply_directory_user(user, at);
                synced.push(existing.clone());
            } else {
                let employee = Employee::from_directory_user(user, at);
                state.employees.push(employee.clone());
                synced.push(employee);
            }
        }
        Ok(synced)
    }

    async fn find_employee(&self, id: Uuid) -> Result<Option<Employee>, EndpointRepositoryError> {
        Ok(self
            .state
            .lock()
            .unwrap()
            .employees
            .iter()
            .find(|employee| employee.id == id)
            .cloned())
    }

    async fn find_room_summary(
        &self,
        id: Uuid,
    ) -> Result<Option<RoomSummary>, EndpointRepositoryError> {
        Ok(self
            .state
            .lock()
            .unwrap()
            .rooms
            .iter()
            .find(|room| room.id == id)
            .cloned())
    }

    async fn find_device_by_id(
        &self,
        id: Uuid,
    ) -> Result<Option<EndpointDevice>, EndpointRepositoryError> {
        Ok(self
            .state
            .lock()
            .unwrap()
            .devices
            .iter()
            .find(|device| device.id == id)
            .cloned())
    }

    async fn find_device_by_uid(
        &self,
        device_uid: &str,
    ) -> Result<Option<EndpointDevice>, EndpointRepositoryError> {
        Ok(self
            .state
            .lock()
            .unwrap()
            .devices
            .iter()
            .find(|device| device.device_uid == device_uid)
            .cloned())
    }

    async fn find_device_by_token_hash(
        &self,
        token_hash: &str,
    ) -> Result<Option<EndpointDevice>, EndpointRepositoryError> {
        Ok(self
            .state
            .lock()
            .unwrap()
            .devices
            .iter()
            .find(|device| device.token_hash == token_hash)
            .cloned())
    }

    async fn insert_device(&self, device: &EndpointDevice) -> Result<(), EndpointRepositoryError> {
        let mut state = self.state.lock().unwrap();
        if state
            .devices
            .iter()
            .any(|stored| stored.device_uid == device.device_uid)
        {
            return Err(EndpointRepositoryError::DeviceUidExists);
        }
        if state
            .devices
            .iter()
            .any(|stored| stored.device_code == device.device_code)
        {
            return Err(EndpointRepositoryError::DeviceCodeExists);
        }
        if state
            .devices
            .iter()
            .any(|stored| stored.token_hash == device.token_hash)
        {
            return Err(EndpointRepositoryError::DeviceTokenHashExists);
        }
        if device.bound_employee.is_some() && device.bound_room.is_some() {
            return Err(EndpointRepositoryError::InvalidData(
                "device cannot bind both employee and room".to_string(),
            ));
        }
        state.devices.push(device.clone());
        Ok(())
    }

    async fn update_device_registration(
        &self,
        device: &EndpointDevice,
    ) -> Result<bool, EndpointRepositoryError> {
        let mut state = self.state.lock().unwrap();
        if state
            .devices
            .iter()
            .any(|stored| stored.id != device.id && stored.token_hash == device.token_hash)
        {
            return Err(EndpointRepositoryError::DeviceTokenHashExists);
        }
        let Some(stored) = state
            .devices
            .iter_mut()
            .find(|stored| stored.id == device.id)
        else {
            return Ok(false);
        };
        stored.hostname = device.hostname.clone();
        stored.os = device.os.clone();
        stored.os_version = device.os_version.clone();
        stored.arch = device.arch.clone();
        stored.agent_version = device.agent_version.clone();
        stored.token_hash = device.token_hash.clone();
        stored.updated_at = device.updated_at;
        Ok(true)
    }

    async fn update_device_heartbeat(
        &self,
        device: &EndpointDevice,
    ) -> Result<bool, EndpointRepositoryError> {
        let mut state = self.state.lock().unwrap();
        let Some(stored) = state
            .devices
            .iter_mut()
            .find(|stored| stored.id == device.id)
        else {
            return Ok(false);
        };
        stored.agent_version = device.agent_version.clone();
        stored.hostname = device.hostname.clone();
        stored.os = device.os.clone();
        stored.os_version = device.os_version.clone();
        stored.arch = device.arch.clone();
        stored.status = device.status;
        stored.local_ip = device.local_ip.clone();
        stored.current_app = device.current_app.clone();
        stored.current_window = device.current_window.clone();
        stored.current_url = device.current_url.clone();
        stored.capture_enabled = device.capture_enabled;
        stored.screen_recording = device.screen_recording;
        stored.spool_pending = device.spool_pending;
        stored.permissions = device.permissions.clone();
        stored.last_seen_at = device.last_seen_at;
        stored.updated_at = device.updated_at;
        Ok(true)
    }

    async fn update_device_profile(
        &self,
        id: Uuid,
        name: Option<&str>,
        device_number: Option<&str>,
        at: DateTime<Utc>,
    ) -> Result<bool, EndpointRepositoryError> {
        let mut state = self.state.lock().unwrap();
        if let Some(device_number) = device_number
            && state.devices.iter().any(|stored| {
                stored.id != id && stored.device_number.as_deref() == Some(device_number)
            })
        {
            return Err(EndpointRepositoryError::DeviceNumberExists);
        }
        let Some(stored) = state.devices.iter_mut().find(|stored| stored.id == id) else {
            return Ok(false);
        };
        stored.name = name.map(str::to_string);
        stored.device_number = device_number.map(str::to_string);
        stored.updated_at = at;
        Ok(true)
    }

    async fn update_device_binding(
        &self,
        id: Uuid,
        employee_id: Option<Uuid>,
        room_id: Option<Uuid>,
        at: DateTime<Utc>,
    ) -> Result<bool, EndpointRepositoryError> {
        let mut state = self.state.lock().unwrap();
        if employee_id.is_some() && room_id.is_some() {
            return Err(EndpointRepositoryError::InvalidData(
                "device cannot bind both employee and room".to_string(),
            ));
        }
        if let Some(employee_id) = employee_id
            && state.devices.iter().any(|device| {
                device.id != id
                    && device
                        .bound_employee
                        .as_ref()
                        .is_some_and(|employee| employee.id == employee_id)
            })
        {
            return Err(EndpointRepositoryError::EmployeeAlreadyBound);
        }
        if let Some(room_id) = room_id
            && state.devices.iter().any(|device| {
                device.id != id
                    && device
                        .bound_room
                        .as_ref()
                        .is_some_and(|room| room.id == room_id)
            })
        {
            return Err(EndpointRepositoryError::RoomAlreadyBound);
        }
        let employee_summary = match employee_id {
            None => None,
            Some(employee_id) => Some(
                state
                    .employees
                    .iter()
                    .find(|employee| employee.id == employee_id)
                    .map(EmployeeSummary::from)
                    .ok_or_else(|| {
                        EndpointRepositoryError::InvalidData("employee disappeared".to_string())
                    })?,
            ),
        };
        let room_summary = match room_id {
            None => None,
            Some(room_id) => Some(
                state
                    .rooms
                    .iter()
                    .find(|room| room.id == room_id)
                    .cloned()
                    .ok_or_else(|| {
                        EndpointRepositoryError::InvalidData("room disappeared".to_string())
                    })?,
            ),
        };
        let Some(stored) = state.devices.iter_mut().find(|device| device.id == id) else {
            return Ok(false);
        };
        stored.bound_employee = employee_summary;
        stored.bound_room = room_summary;
        stored.updated_at = at;
        Ok(true)
    }

    async fn update_device_policy(
        &self,
        device: &EndpointDevice,
    ) -> Result<bool, EndpointRepositoryError> {
        let mut state = self.state.lock().unwrap();
        let Some(stored) = state
            .devices
            .iter_mut()
            .find(|stored| stored.id == device.id)
        else {
            return Ok(false);
        };
        stored.policy = device.policy.clone();
        stored.policy_revision = device.policy_revision;
        stored.updated_at = device.updated_at;
        Ok(true)
    }

    async fn list_devices(
        &self,
        filter: &EndpointDeviceFilter,
        limit: u32,
        offset: u64,
    ) -> Result<Vec<EndpointDevice>, EndpointRepositoryError> {
        let state = self.state.lock().unwrap();
        let mut items: Vec<_> = state
            .devices
            .iter()
            .filter(|device| matches_device_filter(device, filter))
            .cloned()
            .collect();
        items.sort_by(|left, right| {
            right
                .created_at
                .cmp(&left.created_at)
                .then_with(|| right.id.cmp(&left.id))
        });
        Ok(items
            .into_iter()
            .skip(offset as usize)
            .take(limit as usize)
            .collect())
    }

    async fn count_devices(
        &self,
        filter: &EndpointDeviceFilter,
    ) -> Result<u64, EndpointRepositoryError> {
        let state = self.state.lock().unwrap();
        Ok(state
            .devices
            .iter()
            .filter(|device| matches_device_filter(device, filter))
            .count() as u64)
    }

    async fn device_summary(
        &self,
        online_since: DateTime<Utc>,
        dlp_since: DateTime<Utc>,
    ) -> Result<EndpointSummary, EndpointRepositoryError> {
        let state = self.state.lock().unwrap();
        let total = state.devices.len() as u64;
        let online = state
            .devices
            .iter()
            .filter(|device| device.last_seen_at.is_some_and(|at| at >= online_since))
            .count() as u64;
        let dlp_alerts_last_24h = state
            .events
            .iter()
            .filter(|event| event.kind == EndpointEventKind::Dlp && event.occurred_at >= dlp_since)
            .count() as u64;
        let pending_commands = state
            .commands
            .iter()
            .filter(|command| command.status == CommandStatus::Pending)
            .count() as u64;
        Ok(EndpointSummary {
            total,
            online,
            offline: total - online,
            dlp_alerts_last_24h,
            pending_commands,
        })
    }

    async fn insert_events(
        &self,
        events: &[EndpointEvent],
    ) -> Result<u64, EndpointRepositoryError> {
        let mut state = self.state.lock().unwrap();
        let mut accepted = 0;
        for event in events {
            if state.events.iter().any(|stored| {
                stored.device_id == event.device_id && stored.event_id == event.event_id
            }) {
                continue;
            }
            state.events.push(event.clone());
            accepted += 1;
        }
        Ok(accepted)
    }

    async fn list_events(
        &self,
        device_id: Uuid,
        filter: &EndpointEventFilter,
        limit: u32,
        offset: u64,
    ) -> Result<Vec<EndpointEvent>, EndpointRepositoryError> {
        let state = self.state.lock().unwrap();
        let mut items: Vec<_> = state
            .events
            .iter()
            .filter(|event| event.device_id == device_id && matches_event_filter(event, filter))
            .cloned()
            .collect();
        items.sort_by(|left, right| {
            right
                .occurred_at
                .cmp(&left.occurred_at)
                .then_with(|| right.id.cmp(&left.id))
        });
        Ok(items
            .into_iter()
            .skip(offset as usize)
            .take(limit as usize)
            .collect())
    }

    async fn count_events(
        &self,
        device_id: Uuid,
        filter: &EndpointEventFilter,
    ) -> Result<u64, EndpointRepositoryError> {
        let state = self.state.lock().unwrap();
        Ok(state
            .events
            .iter()
            .filter(|event| event.device_id == device_id && matches_event_filter(event, filter))
            .count() as u64)
    }

    async fn insert_screenshot_if_absent(
        &self,
        screenshot: &ScreenshotRecord,
    ) -> Result<(ScreenshotMetadata, bool), EndpointRepositoryError> {
        let mut state = self.state.lock().unwrap();
        if let Some(existing) = state.screenshots.iter().find(|stored| {
            stored.metadata.device_id == screenshot.metadata.device_id
                && stored.metadata.frame_id == screenshot.metadata.frame_id
        }) {
            return Ok((existing.metadata.clone(), false));
        }
        state.screenshots.push(screenshot.clone());
        Ok((screenshot.metadata.clone(), true))
    }

    async fn list_screenshots(
        &self,
        device_id: Uuid,
        filter: &ScreenshotFilter,
        limit: u32,
        offset: u64,
    ) -> Result<Vec<ScreenshotMetadata>, EndpointRepositoryError> {
        let state = self.state.lock().unwrap();
        let mut items: Vec<_> = state
            .screenshots
            .iter()
            .filter(|stored| {
                stored.metadata.device_id == device_id
                    && matches_screenshot_filter(&stored.metadata, filter)
            })
            .map(|stored| stored.metadata.clone())
            .collect();
        items.sort_by(|left, right| {
            right
                .captured_at
                .cmp(&left.captured_at)
                .then_with(|| right.id.cmp(&left.id))
        });
        Ok(items
            .into_iter()
            .skip(offset as usize)
            .take(limit as usize)
            .collect())
    }

    async fn count_screenshots(
        &self,
        device_id: Uuid,
        filter: &ScreenshotFilter,
    ) -> Result<u64, EndpointRepositoryError> {
        let state = self.state.lock().unwrap();
        Ok(state
            .screenshots
            .iter()
            .filter(|stored| {
                stored.metadata.device_id == device_id
                    && matches_screenshot_filter(&stored.metadata, filter)
            })
            .count() as u64)
    }

    async fn find_screenshot_content(
        &self,
        device_id: Uuid,
        screenshot_id: Uuid,
    ) -> Result<Option<ScreenshotContent>, EndpointRepositoryError> {
        let state = self.state.lock().unwrap();
        Ok(state
            .screenshots
            .iter()
            .find(|stored| {
                stored.metadata.device_id == device_id && stored.metadata.id == screenshot_id
            })
            .map(|stored| ScreenshotContent {
                mime_type: stored.metadata.mime_type.clone(),
                bytes: stored.image_data.clone(),
            }))
    }

    async fn insert_command(
        &self,
        command: &EndpointCommand,
    ) -> Result<(), EndpointRepositoryError> {
        self.state.lock().unwrap().commands.push(command.clone());
        Ok(())
    }

    async fn list_commands(
        &self,
        device_id: Uuid,
        limit: u32,
        offset: u64,
    ) -> Result<Vec<EndpointCommand>, EndpointRepositoryError> {
        let state = self.state.lock().unwrap();
        let mut items: Vec<_> = state
            .commands
            .iter()
            .filter(|command| command.device_id == device_id)
            .cloned()
            .collect();
        items.sort_by(|left, right| {
            right
                .created_at
                .cmp(&left.created_at)
                .then_with(|| right.id.cmp(&left.id))
        });
        Ok(items
            .into_iter()
            .skip(offset as usize)
            .take(limit as usize)
            .collect())
    }

    async fn count_commands(&self, device_id: Uuid) -> Result<u64, EndpointRepositoryError> {
        Ok(self
            .state
            .lock()
            .unwrap()
            .commands
            .iter()
            .filter(|command| command.device_id == device_id)
            .count() as u64)
    }

    async fn complete_command(
        &self,
        device_id: Uuid,
        command_id: Uuid,
        status: CommandStatus,
        result: Option<&Value>,
        at: DateTime<Utc>,
    ) -> Result<CommandCompletion, EndpointRepositoryError> {
        let mut state = self.state.lock().unwrap();
        let Some(command) = state
            .commands
            .iter_mut()
            .find(|command| command.device_id == device_id && command.id == command_id)
        else {
            return Ok(CommandCompletion::NotFound);
        };
        if command.status.is_completed() {
            return Ok(CommandCompletion::AlreadyCompleted);
        }
        command.status = status;
        command.result = result.cloned();
        command.completed_at = Some(at);
        Ok(CommandCompletion::Completed)
    }

    async fn poll_control(
        &self,
        device_id: Uuid,
        at: DateTime<Utc>,
    ) -> Result<Option<EndpointControl>, EndpointRepositoryError> {
        let mut state = self.state.lock().unwrap();
        let Some(device) = state
            .devices
            .iter()
            .find(|device| device.id == device_id)
            .cloned()
        else {
            return Ok(None);
        };
        let mut delivered = Vec::new();
        for command in &mut state.commands {
            if command.device_id == device_id && command.status == CommandStatus::Pending {
                command.status = CommandStatus::Delivered;
                command.delivered_at = Some(at);
                delivered.push(command.clone());
            }
        }
        delivered.sort_by(|left, right| {
            left.created_at
                .cmp(&right.created_at)
                .then_with(|| left.id.cmp(&right.id))
        });
        Ok(Some(EndpointControl {
            device,
            commands: delivered,
        }))
    }
}

#[tokio::test]
async fn register_rejects_disabled_wrong_token_and_invalid_fields() {
    let repository = Arc::new(FakeEndpointRepository::new());
    let disabled = EndpointService::new(
        repository.clone(),
        Arc::new(FakeEmployeeDirectory::default()),
        EndpointSettings {
            enrollment_token: String::new(),
            ..test_settings()
        },
    );
    assert!(matches!(
        disabled
            .register_agent(register_input("device-uid-0001"), now())
            .await,
        Err(EndpointServiceError::EnrollmentDisabled)
    ));

    let (service, repository) = test_service();
    let mut wrong = register_input("device-uid-0001");
    wrong.enrollment_token = "wrong".to_string();
    assert!(matches!(
        service.register_agent(wrong, now()).await,
        Err(EndpointServiceError::InvalidEnrollmentToken)
    ));
    let mut short_uid = register_input("short");
    short_uid.registration.device_uid = "short".to_string();
    assert!(matches!(
        service.register_agent(short_uid, now()).await,
        Err(EndpointServiceError::InvalidRegistration(_))
    ));
    assert_eq!(repository.device_count(), 0);
}

#[tokio::test]
async fn register_creates_device_with_hashed_token_and_defaults() {
    let (service, _repository) = test_service();
    let registered = register_device(&service, "device-uid-0001", now()).await;

    assert!(registered.device.device_code.starts_with("SB-"));
    assert_eq!(registered.device.device_code.len(), 9);
    assert!(
        registered.device.device_code[3..]
            .chars()
            .all(|character| character.is_ascii_uppercase() || character.is_ascii_digit())
    );
    assert_eq!(registered.device_token.len(), 64);
    assert!(
        registered
            .device_token
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    );
    assert_eq!(
        registered.device.token_hash,
        sha256_hex(registered.device_token.as_bytes())
    );
    assert_ne!(registered.device.token_hash, registered.device_token);
    assert_eq!(
        registered.device.policy,
        insight_domain::endpoint::EndpointPolicy::default()
    );
    assert_eq!(registered.device.policy_revision, 1);
    assert_eq!(registered.device.binding().kind, BindingKind::Unbound);
    assert_eq!(registered.device.status.as_str(), "unknown");
    assert_eq!(registered.server_time, now());
    assert_eq!(registered.device.last_seen_at, None);
    assert_eq!(registered.device.device_number, None);

    let authenticated = service
        .authenticate_device(&registered.device_token)
        .await
        .expect("token authenticates");
    assert_eq!(authenticated.id, registered.device.id);
    assert!(matches!(
        service.authenticate_device("not-a-token").await,
        Err(EndpointServiceError::InvalidDeviceToken)
    ));
    let wrong = "a".repeat(64);
    assert!(matches!(
        service.authenticate_device(&wrong).await,
        Err(EndpointServiceError::InvalidDeviceToken)
    ));
}

#[tokio::test]
async fn register_existing_device_rotates_token_and_keeps_identity_policy_and_binding() {
    let directory = Arc::new(FakeEmployeeDirectory::default());
    let (service, _repository) = test_service_with_directory(directory.clone());
    let first = register_device(&service, "device-uid-0001", now()).await;
    let employee = sync_employee(
        &service,
        &directory,
        DirectoryUser {
            email: "ada@example.test".to_string(),
            department: "Eng".to_string(),
            status: "active".to_string(),
            ..directory_user("brainid-1", "E-001", "Ada")
        },
    )
    .await;
    service
        .update_binding(
            first.device.id,
            BindingUpdateInput {
                kind: "employee".to_string(),
                employee_id: Some(employee.id),
                room_id: None,
            },
            now(),
        )
        .await
        .unwrap();
    service
        .update_policy(
            first.device.id,
            EndpointPolicyPatch {
                capture_enabled: Some(false),
                ..EndpointPolicyPatch::default()
            },
            now(),
        )
        .await
        .unwrap();
    let _ = service
        .update_device(
            first.device.id,
            UpdateDeviceProfileInput {
                name: Some(Some("Desk".to_string())),
                device_number: Some(Some("D-1".to_string())),
            },
            now(),
        )
        .await
        .unwrap();

    let mut second_input = register_input("device-uid-0001");
    second_input.registration.hostname = "host-renamed".to_string();
    second_input.registration.os_version = "15.3".to_string();
    second_input.registration.agent_version = "0.2.0".to_string();
    let second = service
        .register_agent(second_input, now() + Duration::seconds(10))
        .await
        .expect("existing device rotates token");

    assert_eq!(second.device.id, first.device.id);
    assert_eq!(second.device.device_code, first.device.device_code);
    assert_eq!(second.device.name.as_deref(), Some("Desk"));
    assert_eq!(second.device.device_number.as_deref(), Some("D-1"));
    assert_eq!(second.device.hostname, "host-renamed");
    assert_eq!(second.device.os_version, "15.3");
    assert_eq!(second.device.agent_version, "0.2.0");
    assert_eq!(second.device.binding().kind, BindingKind::Employee);
    let binding = second.device.binding().employee.unwrap();
    assert_eq!(binding.brainid_user_id, "brainid-1");
    assert_eq!(binding.employee_number, "E-001");
    assert_eq!(binding.department.as_deref(), Some("Eng"));
    assert_eq!(binding.email.as_deref(), Some("ada@example.test"));
    assert_eq!(binding.status.as_deref(), Some("active"));
    assert!(!second.device.policy.capture_enabled);
    assert_eq!(second.device.policy_revision, 2);
    assert_eq!(second.device.updated_at, now() + Duration::seconds(10));
    assert_eq!(second.device.last_seen_at, None);
    assert_ne!(second.device_token, first.device_token);
    assert_ne!(second.device.token_hash, first.device.token_hash);
    assert!(matches!(
        service.authenticate_device(&first.device_token).await,
        Err(EndpointServiceError::InvalidDeviceToken)
    ));
    assert_eq!(
        service
            .authenticate_device(&second.device_token)
            .await
            .unwrap()
            .id,
        first.device.id
    );
}

#[tokio::test]
async fn heartbeat_updates_fields_and_online_state() {
    let (service, _repository) = test_service();
    let registered = register_device(&service, "device-uid-0001", now()).await;
    let device_id = registered.device.id;

    let offline = service.get_device(device_id, now()).await.unwrap();
    assert!(!offline.online);

    let mut permissions = BTreeMap::new();
    permissions.insert("screen".to_string(), "granted".to_string());
    let server_time = service
        .heartbeat(
            device_id,
            AgentHeartbeat {
                agent_version: Some("0.2.0".to_string()),
                hostname: Some("host-2".to_string()),
                os: Some("macos".to_string()),
                os_version: Some("15.4".to_string()),
                arch: Some("arm64".to_string()),
                status: Some("active".to_string()),
                local_ip: Some("10.0.0.5".to_string()),
                current_app: Some("Terminal".to_string()),
                current_window: Some("zsh".to_string()),
                current_url: Some("https://example.test".to_string()),
                capture_enabled: Some(true),
                screen_recording: Some(true),
                spool_pending: Some(3),
                permissions: Some(permissions.clone()),
            },
            now(),
        )
        .await
        .unwrap();
    assert_eq!(server_time, now());

    let view = service
        .get_device(device_id, now() + Duration::seconds(60))
        .await
        .unwrap();
    assert!(view.online);
    let device = view.device;
    assert_eq!(device.status.as_str(), "active");
    assert_eq!(device.hostname, "host-2");
    assert_eq!(device.agent_version, "0.2.0");
    assert_eq!(device.local_ip.as_deref(), Some("10.0.0.5"));
    assert_eq!(device.current_app.as_deref(), Some("Terminal"));
    assert_eq!(device.current_window.as_deref(), Some("zsh"));
    assert_eq!(device.current_url.as_deref(), Some("https://example.test"));
    assert!(device.capture_enabled);
    assert!(device.screen_recording);
    assert_eq!(device.spool_pending, 3);
    assert_eq!(device.permissions, permissions);
    assert_eq!(device.last_seen_at, Some(now()));
    assert_eq!(device.updated_at, now());

    let stale = service
        .get_device(device_id, now() + Duration::seconds(61))
        .await
        .unwrap();
    assert!(!stale.online);

    service
        .heartbeat(
            device_id,
            AgentHeartbeat {
                status: Some("idle".to_string()),
                ..AgentHeartbeat::default()
            },
            now() + Duration::seconds(5),
        )
        .await
        .unwrap();
    let after = service
        .get_device(device_id, now() + Duration::seconds(5))
        .await
        .unwrap()
        .device;
    assert_eq!(after.status.as_str(), "idle");
    assert_eq!(after.local_ip.as_deref(), Some("10.0.0.5"));
    assert_eq!(after.current_app.as_deref(), Some("Terminal"));
    assert_eq!(after.last_seen_at, Some(now() + Duration::seconds(5)));

    for invalid_status in ["sleeping", "unknown"] {
        assert!(matches!(
            service
                .heartbeat(
                    device_id,
                    AgentHeartbeat {
                        status: Some(invalid_status.to_string()),
                        ..AgentHeartbeat::default()
                    },
                    now(),
                )
                .await,
            Err(EndpointServiceError::InvalidHeartbeat(_))
        ));
    }
    assert!(matches!(
        service
            .heartbeat(Uuid::now_v7(), AgentHeartbeat::default(), now())
            .await,
        Err(EndpointServiceError::EndpointDeviceNotFound)
    ));
}

#[tokio::test]
async fn control_poll_delivers_pending_commands_once() {
    let (service, _repository) = test_service();
    let registered = register_device(&service, "device-uid-0001", now()).await;
    let device_id = registered.device.id;
    let recording = service
        .create_command(device_id, "start_recording", Some(json!({})), now())
        .await
        .unwrap();
    let message = service
        .create_command(
            device_id,
            "message",
            Some(json!({"text": "hello"})),
            now() + Duration::seconds(1),
        )
        .await
        .unwrap();
    assert_eq!(recording.status, CommandStatus::Pending);
    assert_eq!(message.payload, json!({"text": "hello"}));

    let polled = service
        .poll_control(device_id, now() + Duration::seconds(2))
        .await
        .unwrap();
    assert_eq!(polled.device.id, device_id);
    assert_eq!(polled.device.binding().kind, BindingKind::Unbound);
    assert_eq!(polled.device.policy_revision, 1);
    assert_eq!(polled.commands.len(), 2);
    assert_eq!(polled.commands[0].id, recording.id);
    assert_eq!(polled.commands[1].id, message.id);
    assert_eq!(polled.commands[0].status, CommandStatus::Delivered);
    assert_eq!(
        polled.commands[0].delivered_at,
        Some(now() + Duration::seconds(2))
    );

    let second_poll = service
        .poll_control(device_id, now() + Duration::seconds(3))
        .await
        .unwrap();
    assert!(second_poll.commands.is_empty());

    let page = service
        .list_commands(device_id, PageQuery::default())
        .await
        .unwrap();
    assert_eq!(page.total, 2);
    assert_eq!(page.page, 1);
    assert_eq!(page.size, 20);
    assert_eq!(page.items[0].id, message.id);
    assert_eq!(page.items[1].id, recording.id);
    assert_eq!(page.items[0].status, CommandStatus::Delivered);
    assert_eq!(
        page.items[0].delivered_at,
        Some(now() + Duration::seconds(2))
    );
    assert_eq!(page.items[0].completed_at, None);

    assert!(matches!(
        service.poll_control(Uuid::now_v7(), now()).await,
        Err(EndpointServiceError::EndpointDeviceNotFound)
    ));
}

#[tokio::test]
async fn command_result_checks_ownership_and_completed_state_and_validates() {
    let (service, _repository) = test_service();
    let first = register_device(&service, "device-uid-0001", now()).await;
    let second = register_device(&service, "device-uid-0002", now()).await;
    let command = service
        .create_command(first.device.id, "stop_recording", None, now())
        .await
        .unwrap();

    assert!(matches!(
        service
            .report_command_result(
                second.device.id,
                command.id,
                "succeeded",
                Some(json!({"ok": true})),
                now() + Duration::seconds(1),
            )
            .await,
        Err(EndpointServiceError::CommandNotFound)
    ));
    assert!(matches!(
        service
            .report_command_result(
                first.device.id,
                command.id,
                "pending",
                None,
                now() + Duration::seconds(1),
            )
            .await,
        Err(EndpointServiceError::InvalidCommand(_))
    ));
    assert!(matches!(
        service
            .report_command_result(
                first.device.id,
                command.id,
                "succeeded",
                Some(json!("not-an-object")),
                now() + Duration::seconds(1),
            )
            .await,
        Err(EndpointServiceError::InvalidCommand(_))
    ));

    service
        .report_command_result(
            first.device.id,
            command.id,
            "succeeded",
            Some(json!({"ok": true})),
            now() + Duration::seconds(2),
        )
        .await
        .unwrap();
    let page = service
        .list_commands(first.device.id, PageQuery::default())
        .await
        .unwrap();
    assert_eq!(page.items[0].status, CommandStatus::Succeeded);
    assert_eq!(
        page.items[0].completed_at,
        Some(now() + Duration::seconds(2))
    );
    assert_eq!(page.items[0].result, Some(json!({"ok": true})));

    assert!(matches!(
        service
            .report_command_result(
                first.device.id,
                command.id,
                "failed",
                None,
                now() + Duration::seconds(3),
            )
            .await,
        Err(EndpointServiceError::CommandAlreadyCompleted)
    ));

    let second_command = service
        .create_command(first.device.id, "stop_recording", Some(json!({})), now())
        .await
        .unwrap();
    let mut invalid_payload = service
        .create_command(
            first.device.id,
            "start_recording",
            Some(json!({"x": 1})),
            now(),
        )
        .await;
    assert!(matches!(
        invalid_payload,
        Err(EndpointServiceError::InvalidCommand(_))
    ));
    invalid_payload = service
        .create_command(first.device.id, "message", Some(json!({"text": ""})), now())
        .await;
    assert!(matches!(
        invalid_payload,
        Err(EndpointServiceError::InvalidCommand(_))
    ));
    assert!(matches!(
        service
            .create_command(first.device.id, "capture_snapshot", None, now())
            .await,
        Err(EndpointServiceError::InvalidCommand(_))
    ));
    assert!(matches!(
        service
            .create_command(Uuid::now_v7(), "start_recording", None, now())
            .await,
        Err(EndpointServiceError::EndpointDeviceNotFound)
    ));

    service
        .report_command_result(
            first.device.id,
            second_command.id,
            "failed",
            None,
            now() + Duration::seconds(4),
        )
        .await
        .unwrap();
    let page = service
        .list_commands(first.device.id, PageQuery::default())
        .await
        .unwrap();
    let failed = page
        .items
        .iter()
        .find(|item| item.id == second_command.id)
        .unwrap();
    assert_eq!(failed.status, CommandStatus::Failed);
    assert_eq!(failed.result, None);
}

#[tokio::test]
async fn event_batch_validates_limits_and_deduplicates() {
    let (service, _repository) = test_service();
    let registered = register_device(&service, "device-uid-0001", now()).await;
    let device_id = registered.device.id;

    assert!(matches!(
        service.ingest_events(device_id, Vec::new(), now()).await,
        Err(EndpointServiceError::InvalidAgentEvents(_))
    ));
    let too_many: Vec<_> = (0..201)
        .map(|index| base_event(&format!("event-{index}")))
        .collect();
    assert!(matches!(
        service.ingest_events(device_id, too_many, now()).await,
        Err(EndpointServiceError::InvalidAgentEvents(_))
    ));

    let mut invalid = base_event("bad");
    invalid.summary = " ".to_string();
    assert!(matches!(
        service.ingest_events(device_id, vec![invalid], now()).await,
        Err(EndpointServiceError::InvalidAgentEvents(_))
    ));
    let mut invalid = base_event("bad-kind");
    invalid.kind = "unknown".to_string();
    assert!(matches!(
        service.ingest_events(device_id, vec![invalid], now()).await,
        Err(EndpointServiceError::InvalidAgentEvents(_))
    ));
    let mut invalid = base_event("bad-time");
    invalid.occurred_at = "not-rfc3339".to_string();
    assert!(matches!(
        service.ingest_events(device_id, vec![invalid], now()).await,
        Err(EndpointServiceError::InvalidAgentEvents(_))
    ));
    let mut invalid = base_event("bad-severity");
    invalid.severity = Some("urgent".to_string());
    assert!(matches!(
        service.ingest_events(device_id, vec![invalid], now()).await,
        Err(EndpointServiceError::InvalidAgentEvents(_))
    ));
    let mut invalid = base_event("huge");
    invalid.details = json!({"blob": "x".repeat(16_384)});
    assert!(matches!(
        service.ingest_events(device_id, vec![invalid], now()).await,
        Err(EndpointServiceError::InvalidAgentEvents(_))
    ));

    let result = service
        .ingest_events(
            device_id,
            vec![base_event("event-1"), base_event("event-2")],
            now(),
        )
        .await
        .unwrap();
    assert_eq!(
        result,
        IngestResult {
            accepted: 2,
            duplicates: 0
        }
    );
    let duplicate = service
        .ingest_events(
            device_id,
            vec![base_event("event-1"), base_event("event-2")],
            now(),
        )
        .await
        .unwrap();
    assert_eq!(
        duplicate,
        IngestResult {
            accepted: 0,
            duplicates: 2
        }
    );
    let mixed = service
        .ingest_events(
            device_id,
            vec![
                base_event("event-2"),
                base_event("event-3"),
                base_event("event-3"),
            ],
            now(),
        )
        .await
        .unwrap();
    assert_eq!(
        mixed,
        IngestResult {
            accepted: 1,
            duplicates: 2
        }
    );

    let batch: Vec<_> = (0..200)
        .map(|index| base_event(&format!("batch-{index}")))
        .collect();
    let accepted = service
        .ingest_events(device_id, batch, now())
        .await
        .unwrap();
    assert_eq!(accepted.accepted, 200);
    assert_eq!(accepted.duplicates, 0);
}

#[tokio::test]
async fn screenshot_upload_validates_base64_size_magic_and_is_idempotent() {
    let (service, _repository) = test_service();
    let registered = register_device(&service, "device-uid-0001", now()).await;
    let device_id = registered.device.id;

    let jpeg = jpeg_bytes(&[1, 2, 3, 4, 5, 6, 7, 8]);
    let first = service
        .upload_screenshot(
            device_id,
            screenshot_upload("frame-1", "recording_frame", "image/jpeg", &jpeg),
            now(),
        )
        .await
        .unwrap();
    assert!(first.created);
    assert_eq!(first.metadata.device_id, device_id);
    assert_eq!(first.metadata.frame_id, "frame-1");
    assert_eq!(first.metadata.kind, ScreenshotKind::RecordingFrame);
    assert_eq!(first.metadata.recording_id.as_deref(), Some("rec-1"));
    assert_eq!(first.metadata.byte_size, jpeg.len() as u32);
    assert_eq!(first.metadata.received_at, now());
    assert_eq!(first.metadata.visual_hash, "hash-1");

    let mut snapshot = screenshot_upload("frame-snapshot", "snapshot", "image/jpeg", &jpeg);
    snapshot.recording_id = None;
    assert!(matches!(
        service.upload_screenshot(device_id, snapshot, now()).await,
        Err(EndpointServiceError::InvalidAgentScreenshot(_))
    ));
    let mut missing_recording =
        screenshot_upload("frame-missing", "recording_frame", "image/jpeg", &jpeg);
    missing_recording.recording_id = None;
    assert!(matches!(
        service
            .upload_screenshot(device_id, missing_recording, now())
            .await,
        Err(EndpointServiceError::InvalidAgentScreenshot(_))
    ));
    let mut blank_recording =
        screenshot_upload("frame-blank", "recording_frame", "image/jpeg", &jpeg);
    blank_recording.recording_id = Some(" ".to_string());
    assert!(matches!(
        service
            .upload_screenshot(device_id, blank_recording, now())
            .await,
        Err(EndpointServiceError::InvalidAgentScreenshot(_))
    ));

    let other_jpeg = jpeg_bytes(&[9, 9, 9]);
    let duplicate = service
        .upload_screenshot(
            device_id,
            screenshot_upload("frame-1", "recording_frame", "image/jpeg", &other_jpeg),
            now() + Duration::seconds(5),
        )
        .await
        .unwrap();
    assert!(!duplicate.created);
    assert_eq!(duplicate.metadata.id, first.metadata.id);
    assert_eq!(duplicate.metadata.byte_size, jpeg.len() as u32);
    let content = service
        .screenshot_content(device_id, first.metadata.id)
        .await
        .unwrap();
    assert_eq!(content.mime_type, "image/jpeg");
    assert_eq!(content.bytes, jpeg);

    let png = png_bytes(&[7, 8, 9]);
    let png_result = service
        .upload_screenshot(
            device_id,
            ScreenshotUpload {
                frame_id: "frame-2".to_string(),
                captured_at: "2026-12-30T09:00:00Z".to_string(),
                kind: "recording_frame".to_string(),
                recording_id: Some("rec-9".to_string()),
                monitor: "secondary".to_string(),
                width: 800,
                height: 600,
                mime_type: "image/png".to_string(),
                visual_hash: None,
                data_base64: STANDARD.encode(&png),
            },
            now(),
        )
        .await
        .unwrap();
    assert!(png_result.created);
    assert_eq!(png_result.metadata.kind, ScreenshotKind::RecordingFrame);
    assert_eq!(png_result.metadata.recording_id.as_deref(), Some("rec-9"));
    assert_eq!(png_result.metadata.visual_hash, "");

    let mut invalid = screenshot_upload("frame-3", "recording_frame", "image/jpeg", &jpeg);
    invalid.data_base64 = "not base64!!".to_string();
    assert!(matches!(
        service.upload_screenshot(device_id, invalid, now()).await,
        Err(EndpointServiceError::InvalidAgentScreenshot(_))
    ));

    let mut invalid = screenshot_upload("frame-3", "recording_frame", "image/jpeg", &jpeg);
    invalid.data_base64 = "====".to_string();
    assert!(matches!(
        service.upload_screenshot(device_id, invalid, now()).await,
        Err(EndpointServiceError::InvalidAgentScreenshot(_))
    ));

    let mut invalid = screenshot_upload("frame-3", "recording_frame", "image/jpeg", &[1, 2, 3]);
    assert!(matches!(
        service
            .upload_screenshot(device_id, invalid.clone(), now())
            .await,
        Err(EndpointServiceError::InvalidAgentScreenshot(_))
    ));
    invalid = screenshot_upload("frame-3", "recording_frame", "image/png", &jpeg);
    assert!(matches!(
        service.upload_screenshot(device_id, invalid, now()).await,
        Err(EndpointServiceError::InvalidAgentScreenshot(_))
    ));

    let large = jpeg_bytes(&vec![0_u8; 1_024]);
    assert!(matches!(
        service
            .upload_screenshot(
                device_id,
                screenshot_upload("frame-large", "recording_frame", "image/jpeg", &large),
                now(),
            )
            .await,
        Err(EndpointServiceError::ScreenshotTooLarge)
    ));

    let mut invalid = screenshot_upload("frame-meta", "recording_frame", "image/jpeg", &jpeg);
    invalid.width = 0;
    assert!(matches!(
        service.upload_screenshot(device_id, invalid, now()).await,
        Err(EndpointServiceError::InvalidAgentScreenshot(_))
    ));
    let mut invalid = screenshot_upload("frame-meta", "bad-kind", "image/jpeg", &jpeg);
    invalid.kind = "video".to_string();
    assert!(matches!(
        service.upload_screenshot(device_id, invalid, now()).await,
        Err(EndpointServiceError::InvalidAgentScreenshot(_))
    ));
    let mut invalid = screenshot_upload("", "recording_frame", "image/jpeg", &jpeg);
    invalid.frame_id = String::new();
    assert!(matches!(
        service.upload_screenshot(device_id, invalid, now()).await,
        Err(EndpointServiceError::InvalidAgentScreenshot(_))
    ));
    let mut invalid = screenshot_upload("frame-meta", "recording_frame", "image/jpeg", &jpeg);
    invalid.monitor = "m".repeat(65);
    assert!(matches!(
        service.upload_screenshot(device_id, invalid, now()).await,
        Err(EndpointServiceError::InvalidAgentScreenshot(_))
    ));
    let mut invalid = screenshot_upload("frame-meta", "recording_frame", "image/jpeg", &jpeg);
    invalid.captured_at = "yesterday".to_string();
    assert!(matches!(
        service.upload_screenshot(device_id, invalid, now()).await,
        Err(EndpointServiceError::InvalidAgentScreenshot(_))
    ));
}

#[tokio::test]
async fn admin_lists_events_and_screenshots_with_filters_and_content_checks() {
    let (service, repository) = test_service();
    let first = register_device(&service, "device-uid-0001", now()).await;
    let second = register_device(&service, "device-uid-0002", now()).await;
    let device_id = first.device.id;
    let base = now() - Duration::hours(3);

    let mut dlp = base_event("dlp-1");
    dlp.kind = "dlp".to_string();
    dlp.severity = Some("high".to_string());
    dlp.occurred_at = (base + Duration::minutes(10)).to_rfc3339();
    dlp.details = json!({"rule": "ext"});
    let mut process = base_event("proc-1");
    process.kind = "process".to_string();
    process.severity = None;
    process.occurred_at = (base + Duration::minutes(20)).to_rfc3339();
    let mut network = base_event("net-1");
    network.kind = "network".to_string();
    network.occurred_at = (base + Duration::minutes(30)).to_rfc3339();

    service
        .ingest_events(device_id, vec![process, dlp, network], now())
        .await
        .unwrap();

    let all = service
        .list_events(
            device_id,
            EventListRequest {
                page: PageQuery::default(),
                ..EventListRequest::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(all.total, 3);
    assert_eq!(all.page, 1);
    assert_eq!(all.size, 50);
    assert_eq!(
        all.items
            .iter()
            .map(|event| event.event_id.as_str())
            .collect::<Vec<_>>(),
        vec!["net-1", "proc-1", "dlp-1"]
    );
    assert_eq!(all.items[1].severity, None);
    assert_eq!(
        all.items[2].severity,
        Some(insight_domain::endpoint::EndpointEventSeverity::High)
    );
    assert_eq!(all.items[2].details, json!({"rule": "ext"}));

    let dlp_only = service
        .list_events(
            device_id,
            EventListRequest {
                kind: Some("dlp".to_string()),
                ..EventListRequest::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(dlp_only.total, 1);
    assert_eq!(dlp_only.items[0].event_id, "dlp-1");

    let range = service
        .list_events(
            device_id,
            EventListRequest {
                from: Some(base + Duration::minutes(15)),
                to: Some(base + Duration::minutes(30)),
                ..EventListRequest::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(range.total, 1);
    assert_eq!(range.items[0].event_id, "proc-1");

    let page = service
        .list_events(
            device_id,
            EventListRequest {
                page: PageQuery {
                    page: Some(2),
                    size: Some(2),
                },
                ..EventListRequest::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(page.total, 3);
    assert_eq!(page.items.len(), 1);
    assert_eq!(page.items[0].event_id, "dlp-1");

    assert!(matches!(
        service
            .list_events(
                device_id,
                EventListRequest {
                    kind: Some("unknown".to_string()),
                    ..EventListRequest::default()
                },
            )
            .await,
        Err(EndpointServiceError::InvalidQuery(_))
    ));
    assert!(matches!(
        service
            .list_events(
                device_id,
                EventListRequest {
                    page: PageQuery {
                        page: Some(0),
                        size: None
                    },
                    ..EventListRequest::default()
                },
            )
            .await,
        Err(EndpointServiceError::InvalidQuery(_))
    ));
    assert!(matches!(
        service
            .list_events(
                device_id,
                EventListRequest {
                    page: PageQuery {
                        page: Some(1),
                        size: Some(201)
                    },
                    ..EventListRequest::default()
                },
            )
            .await,
        Err(EndpointServiceError::InvalidQuery(_))
    ));
    assert!(matches!(
        service
            .list_events(Uuid::now_v7(), EventListRequest::default())
            .await,
        Err(EndpointServiceError::EndpointDeviceNotFound)
    ));

    let legacy_snapshot = ScreenshotMetadata {
        id: Uuid::now_v7(),
        device_id,
        frame_id: "s-1".to_string(),
        kind: ScreenshotKind::Snapshot,
        recording_id: None,
        captured_at: base + Duration::minutes(1),
        received_at: base + Duration::minutes(1),
        monitor: "primary".to_string(),
        width: 1920,
        height: 1080,
        mime_type: "image/jpeg".to_string(),
        visual_hash: "legacy".to_string(),
        byte_size: 7,
    };
    repository.seed_screenshot(ScreenshotRecord {
        metadata: legacy_snapshot,
        image_data: jpeg_bytes(b"s-1"),
    });
    let shots = [
        (
            "s-2",
            "recording_frame",
            Some("rec-1"),
            base + Duration::minutes(2),
        ),
        (
            "s-3",
            "recording_frame",
            Some("rec-2"),
            base + Duration::minutes(3),
        ),
    ];
    let mut uploaded = Vec::new();
    for (frame_id, kind, recording_id, captured_at) in shots {
        let mut upload = screenshot_upload(
            frame_id,
            kind,
            "image/jpeg",
            &jpeg_bytes(frame_id.as_bytes()),
        );
        upload.recording_id = recording_id.map(str::to_string);
        upload.captured_at = captured_at.to_rfc3339();
        let result = service
            .upload_screenshot(device_id, upload, now())
            .await
            .unwrap();
        uploaded.push(result.metadata);
    }
    let listing = service
        .list_screenshots(
            device_id,
            ScreenshotListRequest {
                page: PageQuery::default(),
                ..ScreenshotListRequest::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(listing.total, 3);
    assert_eq!(listing.size, 20);
    assert_eq!(
        listing
            .items
            .iter()
            .map(|item| item.frame_id.as_str())
            .collect::<Vec<_>>(),
        vec!["s-3", "s-2", "s-1"]
    );
    let recording = service
        .list_screenshots(
            device_id,
            ScreenshotListRequest {
                recording_id: Some("rec-1".to_string()),
                ..ScreenshotListRequest::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(recording.total, 1);
    assert_eq!(recording.items[0].frame_id, "s-2");
    let kind_filtered = service
        .list_screenshots(
            device_id,
            ScreenshotListRequest {
                kind: Some("snapshot".to_string()),
                ..ScreenshotListRequest::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(kind_filtered.total, 1);
    assert_eq!(kind_filtered.items[0].frame_id, "s-1");
    assert!(matches!(
        service
            .list_screenshots(
                device_id,
                ScreenshotListRequest {
                    kind: Some("other".to_string()),
                    ..ScreenshotListRequest::default()
                },
            )
            .await,
        Err(EndpointServiceError::InvalidQuery(_))
    ));
    assert!(matches!(
        service
            .list_screenshots(
                device_id,
                ScreenshotListRequest {
                    page: PageQuery {
                        page: Some(1),
                        size: Some(101)
                    },
                    ..ScreenshotListRequest::default()
                },
            )
            .await,
        Err(EndpointServiceError::InvalidQuery(_))
    ));
    assert!(matches!(
        service
            .list_screenshots(Uuid::now_v7(), ScreenshotListRequest::default())
            .await,
        Err(EndpointServiceError::EndpointDeviceNotFound)
    ));

    let content = service
        .screenshot_content(device_id, uploaded[0].id)
        .await
        .unwrap();
    assert_eq!(content.mime_type, "image/jpeg");
    assert!(content.bytes.starts_with(&[0xFF, 0xD8, 0xFF]));
    assert!(matches!(
        service
            .screenshot_content(second.device.id, uploaded[0].id)
            .await,
        Err(EndpointServiceError::ScreenshotNotFound)
    ));
    assert!(matches!(
        service.screenshot_content(device_id, Uuid::now_v7()).await,
        Err(EndpointServiceError::ScreenshotNotFound)
    ));
}

#[tokio::test]
async fn employees_come_from_directory_sync_with_search_paging_and_preserved_ids() {
    let directory = Arc::new(FakeEmployeeDirectory::default());
    let (service, _repository) = test_service_with_directory(directory.clone());
    directory.set_users(vec![
        DirectoryUser {
            brainid_user_id: "u-1".to_string(),
            username: " E-001 ".to_string(),
            full_name: " Ada Lovelace ".to_string(),
            email: " ada@example.test ".to_string(),
            phone: String::new(),
            department: " Engineering ".to_string(),
            status: " active ".to_string(),
        },
        DirectoryUser {
            brainid_user_id: "u-2".to_string(),
            username: "E-002".to_string(),
            full_name: " ".to_string(),
            email: " ".to_string(),
            phone: " 555 ".to_string(),
            department: "  ".to_string(),
            status: " disabled ".to_string(),
        },
    ]);

    let listed = service
        .list_employees(PageQuery::default(), None)
        .await
        .unwrap();
    assert_eq!(listed.total, 2);
    assert_eq!(listed.page, 1);
    assert_eq!(listed.size, 20);
    assert_eq!(listed.items.len(), 2);
    let first = &listed.items[0];
    assert_eq!(first.brainid_user_id, "u-1");
    assert_eq!(first.employee_number, "E-001");
    assert_eq!(first.name, "Ada Lovelace");
    assert_eq!(first.department.as_deref(), Some("Engineering"));
    assert_eq!(first.email.as_deref(), Some("ada@example.test"));
    assert_eq!(first.phone, None);
    assert_eq!(first.status.as_deref(), Some("active"));
    let second = &listed.items[1];
    assert_eq!(second.brainid_user_id, "u-2");
    assert_eq!(second.employee_number, "E-002");
    assert_eq!(second.name, "E-002");
    assert_eq!(second.department, None);
    assert_eq!(second.email, None);
    assert_eq!(second.phone.as_deref(), Some("555"));
    assert_eq!(second.status.as_deref(), Some("disabled"));
    let original_first_id = first.id;
    let original_created_at = first.created_at;

    directory.set_users(vec![
        DirectoryUser {
            brainid_user_id: "u-1".to_string(),
            username: "E-001".to_string(),
            full_name: "Ada Byron".to_string(),
            email: String::new(),
            phone: " 777 ".to_string(),
            department: " Core ".to_string(),
            status: " active ".to_string(),
        },
        directory_user("u-2", "E-002", "Grace Hopper"),
    ]);
    let updated = service
        .list_employees(PageQuery::default(), None)
        .await
        .unwrap();
    assert_eq!(updated.items[0].id, original_first_id);
    assert_eq!(updated.items[0].created_at, original_created_at);
    assert_eq!(updated.items[0].name, "Ada Byron");
    assert_eq!(updated.items[0].email, None);
    assert_eq!(updated.items[0].phone.as_deref(), Some("777"));
    assert_eq!(updated.items[0].department.as_deref(), Some("Core"));

    let search = service
        .list_employees(PageQuery::default(), Some("  grace  ".to_string()))
        .await
        .unwrap();
    assert_eq!(search.total, 1);
    assert_eq!(search.items[0].brainid_user_id, "u-2");
    assert_eq!(search.items[0].name, "Grace Hopper");
    let queries = directory.queries();
    assert_eq!(queries.last().unwrap().keyword.as_deref(), Some("grace"));

    let paged = service
        .list_employees(
            PageQuery {
                page: Some(2),
                size: Some(1),
            },
            None,
        )
        .await
        .unwrap();
    assert_eq!(paged.total, 2);
    assert_eq!(paged.page, 2);
    assert_eq!(paged.size, 1);
    assert_eq!(paged.items.len(), 1);
    assert_eq!(paged.items[0].brainid_user_id, "u-2");
    let queries = directory.queries();
    assert_eq!(queries.last().unwrap().page, 2);
    assert_eq!(queries.last().unwrap().size, 1);
    assert_eq!(queries.last().unwrap().keyword, None);
    assert!(matches!(
        service
            .list_employees(
                PageQuery {
                    page: Some(1),
                    size: Some(101)
                },
                None
            )
            .await,
        Err(EndpointServiceError::InvalidQuery(_))
    ));
    assert!(matches!(
        service
            .list_employees(
                PageQuery {
                    page: Some(0),
                    size: None
                },
                None
            )
            .await,
        Err(EndpointServiceError::InvalidQuery(_))
    ));

    let registered = register_device(&service, "device-uid-0001", now()).await;
    service
        .update_binding(
            registered.device.id,
            BindingUpdateInput {
                kind: "employee".to_string(),
                employee_id: Some(original_first_id),
                room_id: None,
            },
            now(),
        )
        .await
        .unwrap();
    let bound = service
        .get_device(registered.device.id, now())
        .await
        .unwrap()
        .device;
    assert_eq!(bound.binding().kind, BindingKind::Employee);
    assert_eq!(bound.binding().employee.unwrap().employee_number, "E-001");
}

#[tokio::test]
async fn employee_list_maps_directory_configuration_and_provider_errors() {
    let directory = Arc::new(FakeEmployeeDirectory::default());
    let (service, _repository) = test_service_with_directory(directory.clone());
    directory.fail(DirectoryError::NotConfigured);
    assert!(matches!(
        service.list_employees(PageQuery::default(), None).await,
        Err(EndpointServiceError::DirectoryNotConfigured)
    ));
    directory.fail(DirectoryError::Unavailable(
        "BrainID user list error code 10006: insufficient scope".to_string(),
    ));
    match service.list_employees(PageQuery::default(), None).await {
        Err(EndpointServiceError::DirectoryUnavailable(detail)) => {
            assert_eq!(
                detail,
                "BrainID user list error code 10006: insufficient scope"
            );
        }
        other => panic!("expected directory unavailable error, got {other:?}"),
    }
}

#[tokio::test]
async fn device_profile_patch_list_filters_and_search() {
    let directory = Arc::new(FakeEmployeeDirectory::default());
    let (service, repository) = test_service_with_directory(directory.clone());
    let first = register_device(&service, "device-uid-0001", now()).await;
    let second = register_device(&service, "device-uid-0002", now() + Duration::seconds(1)).await;
    let employee = sync_employee(
        &service,
        &directory,
        DirectoryUser {
            department: "Eng".to_string(),
            ..directory_user("brainid-1", "E-001", "Ada")
        },
    )
    .await;
    let room_id = Uuid::now_v7();
    repository.seed_room(FakeEndpointRepository::room(room_id));

    service
        .update_binding(
            first.device.id,
            BindingUpdateInput {
                kind: "employee".to_string(),
                employee_id: Some(employee.id),
                room_id: None,
            },
            now(),
        )
        .await
        .unwrap();
    service
        .update_binding(
            second.device.id,
            BindingUpdateInput {
                kind: "room".to_string(),
                employee_id: None,
                room_id: Some(room_id),
            },
            now(),
        )
        .await
        .unwrap();

    let patched = service
        .update_device(
            first.device.id,
            UpdateDeviceProfileInput {
                name: Some(Some(" Desk 1 ".to_string())),
                device_number: Some(Some(" D-001 ".to_string())),
            },
            now() + Duration::seconds(2),
        )
        .await
        .unwrap()
        .device;
    assert_eq!(patched.name.as_deref(), Some("Desk 1"));
    assert_eq!(patched.device_number.as_deref(), Some("D-001"));

    let renamed = service
        .update_device(
            first.device.id,
            UpdateDeviceProfileInput {
                name: Some(Some("Desk 2".to_string())),
                device_number: None,
            },
            now() + Duration::seconds(3),
        )
        .await
        .unwrap()
        .device;
    assert_eq!(renamed.name.as_deref(), Some("Desk 2"));
    assert_eq!(renamed.device_number.as_deref(), Some("D-001"));

    let updated_number = service
        .update_device(
            first.device.id,
            UpdateDeviceProfileInput {
                name: None,
                device_number: Some(Some(" D-002 ".to_string())),
            },
            now() + Duration::seconds(4),
        )
        .await
        .unwrap()
        .device;
    assert_eq!(updated_number.name.as_deref(), Some("Desk 2"));
    assert_eq!(updated_number.device_number.as_deref(), Some("D-002"));

    assert!(matches!(
        service
            .update_device(
                second.device.id,
                UpdateDeviceProfileInput {
                    name: None,
                    device_number: Some(Some("D-002".to_string())),
                },
                now(),
            )
            .await,
        Err(EndpointServiceError::DeviceNumberAlreadyExists)
    ));
    assert!(matches!(
        service
            .update_device(
                first.device.id,
                UpdateDeviceProfileInput {
                    name: Some(Some("n".repeat(65))),
                    device_number: None,
                },
                now(),
            )
            .await,
        Err(EndpointServiceError::InvalidDevice(_))
    ));
    assert!(matches!(
        service
            .update_device(Uuid::now_v7(), UpdateDeviceProfileInput::default(), now())
            .await,
        Err(EndpointServiceError::EndpointDeviceNotFound)
    ));

    let cleared = service
        .update_device(
            first.device.id,
            UpdateDeviceProfileInput {
                name: Some(None),
                device_number: Some(Some("   ".to_string())),
            },
            now() + Duration::seconds(5),
        )
        .await
        .unwrap()
        .device;
    assert_eq!(cleared.name, None);
    assert_eq!(cleared.device_number, None);

    service
        .update_device(
            first.device.id,
            UpdateDeviceProfileInput {
                name: Some(Some("Reception Desk".to_string())),
                device_number: Some(Some("D-100".to_string())),
            },
            now(),
        )
        .await
        .unwrap();
    service
        .heartbeat(
            first.device.id,
            AgentHeartbeat {
                status: Some("active".to_string()),
                current_app: Some("Terminal".to_string()),
                ..AgentHeartbeat::default()
            },
            now(),
        )
        .await
        .unwrap();
    service
        .heartbeat(
            second.device.id,
            AgentHeartbeat {
                status: Some("locked".to_string()),
                ..AgentHeartbeat::default()
            },
            now(),
        )
        .await
        .unwrap();

    let all = service
        .list_devices(DeviceListRequest::default(), now())
        .await
        .unwrap();
    assert_eq!(all.total, 2);
    assert_eq!(all.items[0].device.id, second.device.id);
    assert!(all.items.iter().all(|view| view.online));

    let active = service
        .list_devices(
            DeviceListRequest {
                status: Some("active".to_string()),
                ..DeviceListRequest::default()
            },
            now(),
        )
        .await
        .unwrap();
    assert_eq!(active.total, 1);
    assert_eq!(active.items[0].device.id, first.device.id);

    let by_employee = service
        .list_devices(
            DeviceListRequest {
                binding_kind: Some("employee".to_string()),
                ..DeviceListRequest::default()
            },
            now(),
        )
        .await
        .unwrap();
    assert_eq!(by_employee.total, 1);
    assert_eq!(
        by_employee.items[0].device.binding().kind,
        BindingKind::Employee
    );

    let by_room = service
        .list_devices(
            DeviceListRequest {
                binding_kind: Some("room".to_string()),
                ..DeviceListRequest::default()
            },
            now(),
        )
        .await
        .unwrap();
    assert_eq!(by_room.total, 1);
    assert_eq!(by_room.items[0].device.binding().kind, BindingKind::Room);

    let unbound = service
        .list_devices(
            DeviceListRequest {
                binding_kind: Some("unbound".to_string()),
                ..DeviceListRequest::default()
            },
            now(),
        )
        .await
        .unwrap();
    assert_eq!(unbound.total, 0);

    for term in [
        "reception",
        "d-100",
        "ada",
        "e-001",
        "terminal",
        first.device.device_code.as_str(),
    ] {
        let found = service
            .list_devices(
                DeviceListRequest {
                    search: Some(term.to_string()),
                    ..DeviceListRequest::default()
                },
                now(),
            )
            .await
            .unwrap();
        assert_eq!(found.total, 1, "search term {term} finds one device");
        assert_eq!(found.items[0].device.id, first.device.id);
    }
    let room_search = service
        .list_devices(
            DeviceListRequest {
                search: Some("studio".to_string()),
                ..DeviceListRequest::default()
            },
            now(),
        )
        .await
        .unwrap();
    assert_eq!(room_search.total, 1);
    assert_eq!(room_search.items[0].device.id, second.device.id);

    let paged = service
        .list_devices(
            DeviceListRequest {
                page: PageQuery {
                    page: Some(2),
                    size: Some(1),
                },
                ..DeviceListRequest::default()
            },
            now(),
        )
        .await
        .unwrap();
    assert_eq!(paged.total, 2);
    assert_eq!(paged.items.len(), 1);
    assert_eq!(paged.items[0].device.id, first.device.id);

    assert!(matches!(
        service
            .list_devices(
                DeviceListRequest {
                    binding_kind: Some("other".to_string()),
                    ..DeviceListRequest::default()
                },
                now(),
            )
            .await,
        Err(EndpointServiceError::InvalidQuery(_))
    ));
    assert!(matches!(
        service
            .list_devices(
                DeviceListRequest {
                    page: PageQuery {
                        page: Some(1),
                        size: Some(101)
                    },
                    ..DeviceListRequest::default()
                },
                now(),
            )
            .await,
        Err(EndpointServiceError::InvalidQuery(_))
    ));
}

#[tokio::test]
async fn policy_patch_merges_partially_validates_and_increments_revision() {
    let (service, _repository) = test_service();
    let registered = register_device(&service, "device-uid-0001", now()).await;
    let device_id = registered.device.id;

    let first = service
        .update_policy(
            device_id,
            EndpointPolicyPatch {
                capture_enabled: Some(false),
                sensitive_keywords: Some(vec!["secret".to_string()]),
                domain_policy_enabled: Some(true),
                blocked_domains: Some(vec![
                    " HTTPS://Example.COM:8080/path ".to_string(),
                    "example.com".to_string(),
                    "*.Sub.Example.com".to_string(),
                ]),
                allowed_domains: Some(vec![" API.Example.com ".to_string()]),
                ..EndpointPolicyPatch::default()
            },
            now() + Duration::seconds(1),
        )
        .await
        .unwrap()
        .device;
    assert_eq!(first.policy_revision, 2);
    assert!(!first.policy.capture_enabled);
    assert_eq!(first.policy.sensitive_keywords, vec!["secret"]);
    assert!(first.policy.domain_policy_enabled);
    assert_eq!(
        first.policy.blocked_domains,
        vec!["example.com", "*.sub.example.com"]
    );
    assert_eq!(first.policy.allowed_domains, vec!["api.example.com"]);
    assert_eq!(first.updated_at, now() + Duration::seconds(1));

    let second = service
        .update_policy(
            device_id,
            EndpointPolicyPatch {
                activity_interval_secs: Some(30),
                ..EndpointPolicyPatch::default()
            },
            now() + Duration::seconds(2),
        )
        .await
        .unwrap()
        .device;
    assert_eq!(second.policy_revision, 3);
    assert!(!second.policy.capture_enabled);
    assert_eq!(second.policy.activity_interval_secs, 30);
    assert_eq!(second.policy.sensitive_keywords, vec!["secret"]);
    assert_eq!(
        second.policy.blocked_domains,
        vec!["example.com", "*.sub.example.com"]
    );

    assert!(matches!(
        service
            .update_policy(
                device_id,
                EndpointPolicyPatch {
                    activity_interval_secs: Some(1),
                    ..EndpointPolicyPatch::default()
                },
                now(),
            )
            .await,
        Err(EndpointServiceError::InvalidPolicy(_))
    ));
    assert!(matches!(
        service
            .update_policy(
                device_id,
                EndpointPolicyPatch {
                    sensitive_extensions: Some(vec![".env".to_string()]),
                    ..EndpointPolicyPatch::default()
                },
                now(),
            )
            .await,
        Err(EndpointServiceError::InvalidPolicy(_))
    ));
    assert!(matches!(
        service
            .update_policy(
                device_id,
                EndpointPolicyPatch {
                    blocked_domains: Some(vec!["bad domain".to_string()]),
                    ..EndpointPolicyPatch::default()
                },
                now(),
            )
            .await,
        Err(EndpointServiceError::InvalidPolicy(_))
    ));
    let unchanged = service.get_device(device_id, now()).await.unwrap().device;
    assert_eq!(unchanged.policy_revision, 3);
    assert_eq!(unchanged.policy.activity_interval_secs, 30);

    assert!(matches!(
        service
            .update_policy(Uuid::now_v7(), EndpointPolicyPatch::default(), now())
            .await,
        Err(EndpointServiceError::EndpointDeviceNotFound)
    ));
}

#[tokio::test]
async fn binding_enforces_one_to_one_existence_and_valid_shape() {
    let directory = Arc::new(FakeEmployeeDirectory::default());
    let (service, repository) = test_service_with_directory(directory.clone());
    let first = register_device(&service, "device-uid-0001", now()).await;
    let second = register_device(&service, "device-uid-0002", now()).await;
    let employee_one = sync_employee(
        &service,
        &directory,
        directory_user("brainid-1", "E-001", "Ada"),
    )
    .await;
    let employee_two = sync_employee(
        &service,
        &directory,
        directory_user("brainid-2", "E-002", "Grace"),
    )
    .await;
    let room_one = Uuid::now_v7();
    let room_two = Uuid::now_v7();
    repository.seed_room(FakeEndpointRepository::room(room_one));
    repository.seed_room(FakeEndpointRepository::room(room_two));

    let bound = service
        .update_binding(
            first.device.id,
            BindingUpdateInput {
                kind: "employee".to_string(),
                employee_id: Some(employee_one.id),
                room_id: None,
            },
            now(),
        )
        .await
        .unwrap()
        .device;
    let binding = bound.binding();
    assert_eq!(binding.kind, BindingKind::Employee);
    let summary = binding.employee.unwrap();
    assert_eq!(summary.id, employee_one.id);
    assert_eq!(summary.brainid_user_id, "brainid-1");
    assert_eq!(summary.employee_number, "E-001");
    assert_eq!(summary.name, "Ada");
    assert_eq!(summary.department, None);
    assert_eq!(summary.email, None);
    assert_eq!(summary.phone, None);
    assert_eq!(summary.status, None);
    assert!(binding.room.is_none());

    assert!(matches!(
        service
            .update_binding(
                second.device.id,
                BindingUpdateInput {
                    kind: "employee".to_string(),
                    employee_id: Some(employee_one.id),
                    room_id: None,
                },
                now(),
            )
            .await,
        Err(EndpointServiceError::EmployeeAlreadyBound)
    ));

    let room_bound = service
        .update_binding(
            second.device.id,
            BindingUpdateInput {
                kind: "room".to_string(),
                employee_id: None,
                room_id: Some(room_one),
            },
            now(),
        )
        .await
        .unwrap()
        .device;
    let binding = room_bound.binding();
    assert_eq!(binding.kind, BindingKind::Room);
    let room = binding.room.unwrap();
    assert_eq!(room.id, room_one);
    assert_eq!(room.platform, "douyin");
    assert_eq!(room.display_name.as_deref(), Some("Studio"));

    assert!(matches!(
        service
            .update_binding(
                first.device.id,
                BindingUpdateInput {
                    kind: "room".to_string(),
                    employee_id: None,
                    room_id: Some(room_one),
                },
                now(),
            )
            .await,
        Err(EndpointServiceError::RoomAlreadyBound)
    ));

    service
        .update_binding(
            first.device.id,
            BindingUpdateInput {
                kind: "room".to_string(),
                employee_id: None,
                room_id: Some(room_two),
            },
            now(),
        )
        .await
        .unwrap();
    let freed_employee = service
        .update_binding(
            second.device.id,
            BindingUpdateInput {
                kind: "employee".to_string(),
                employee_id: Some(employee_one.id),
                room_id: None,
            },
            now(),
        )
        .await
        .unwrap()
        .device;
    assert_eq!(freed_employee.binding().kind, BindingKind::Employee);
    assert_eq!(
        freed_employee.binding().employee.unwrap().id,
        employee_one.id
    );
    assert!(freed_employee.bound_room.is_none());

    let cleared = service
        .update_binding(
            first.device.id,
            BindingUpdateInput {
                kind: "unbound".to_string(),
                employee_id: None,
                room_id: None,
            },
            now(),
        )
        .await
        .unwrap()
        .device;
    assert_eq!(cleared.binding().kind, BindingKind::Unbound);
    assert!(cleared.bound_room.is_none());

    assert!(matches!(
        service
            .update_binding(
                first.device.id,
                BindingUpdateInput {
                    kind: "employee".to_string(),
                    employee_id: Some(employee_two.id),
                    room_id: None,
                },
                now(),
            )
            .await
            .map(|view| view.device.binding().employee.unwrap().id),
        Ok(id) if id == employee_two.id
    ));
    assert!(matches!(
        service
            .update_binding(
                first.device.id,
                BindingUpdateInput {
                    kind: "employee".to_string(),
                    employee_id: Some(Uuid::now_v7()),
                    room_id: None,
                },
                now(),
            )
            .await,
        Err(EndpointServiceError::EmployeeNotFound)
    ));
    assert!(matches!(
        service
            .update_binding(
                first.device.id,
                BindingUpdateInput {
                    kind: "room".to_string(),
                    employee_id: None,
                    room_id: Some(Uuid::now_v7()),
                },
                now(),
            )
            .await,
        Err(EndpointServiceError::RoomNotFound)
    ));
    for input in [
        BindingUpdateInput {
            kind: "employee".to_string(),
            employee_id: None,
            room_id: None,
        },
        BindingUpdateInput {
            kind: "employee".to_string(),
            employee_id: Some(employee_two.id),
            room_id: Some(room_one),
        },
        BindingUpdateInput {
            kind: "room".to_string(),
            employee_id: Some(employee_two.id),
            room_id: Some(room_one),
        },
        BindingUpdateInput {
            kind: "room".to_string(),
            employee_id: None,
            room_id: None,
        },
        BindingUpdateInput {
            kind: "unbound".to_string(),
            employee_id: Some(employee_two.id),
            room_id: None,
        },
        BindingUpdateInput {
            kind: "unbound".to_string(),
            employee_id: None,
            room_id: Some(room_one),
        },
        BindingUpdateInput {
            kind: "other".to_string(),
            employee_id: None,
            room_id: None,
        },
    ] {
        assert!(matches!(
            service.update_binding(first.device.id, input, now()).await,
            Err(EndpointServiceError::InvalidBinding(_))
        ));
    }
    assert!(matches!(
        service
            .update_binding(
                Uuid::now_v7(),
                BindingUpdateInput {
                    kind: "unbound".to_string(),
                    employee_id: None,
                    room_id: None,
                },
                now(),
            )
            .await,
        Err(EndpointServiceError::EndpointDeviceNotFound)
    ));
}

#[tokio::test]
async fn summary_counts_online_offline_dlp_and_pending_commands() {
    let (service, _repository) = test_service();
    let first = register_device(&service, "device-uid-0001", now()).await;
    let second = register_device(&service, "device-uid-0002", now()).await;
    let _third = register_device(&service, "device-uid-0003", now()).await;

    service
        .heartbeat(first.device.id, AgentHeartbeat::default(), now())
        .await
        .unwrap();
    service
        .heartbeat(
            second.device.id,
            AgentHeartbeat::default(),
            now() - Duration::seconds(61),
        )
        .await
        .unwrap();

    let mut dlp_recent = base_event("dlp-recent");
    dlp_recent.kind = "dlp".to_string();
    dlp_recent.occurred_at = (now() - Duration::hours(1)).to_rfc3339();
    let mut dlp_old = base_event("dlp-old");
    dlp_old.kind = "dlp".to_string();
    dlp_old.occurred_at = (now() - Duration::hours(25)).to_rfc3339();
    let mut process = base_event("process");
    process.kind = "process".to_string();
    process.occurred_at = (now() - Duration::minutes(1)).to_rfc3339();
    service
        .ingest_events(first.device.id, vec![dlp_recent, dlp_old, process], now())
        .await
        .unwrap();

    service
        .create_command(first.device.id, "start_recording", None, now())
        .await
        .unwrap();
    service
        .create_command(first.device.id, "start_recording", None, now())
        .await
        .unwrap();
    service
        .create_command(second.device.id, "start_recording", None, now())
        .await
        .unwrap();
    service.poll_control(second.device.id, now()).await.unwrap();

    let summary = service.summary(now()).await.unwrap();
    assert_eq!(
        summary,
        EndpointSummary {
            total: 3,
            online: 1,
            offline: 2,
            dlp_alerts_last_24h: 1,
            pending_commands: 2,
        }
    );
}
