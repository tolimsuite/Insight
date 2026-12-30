//! PostgreSQL persistence for endpoint devices, employees, events, screenshots, and commands.

use std::collections::BTreeMap;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use insight_domain::endpoint::{
    AgentStatus, CommandCompletion, CommandStatus, CommandType, DirectoryUser, Employee,
    EmployeeSummary, EndpointCommand, EndpointControl, EndpointDevice, EndpointDeviceFilter,
    EndpointEvent, EndpointEventFilter, EndpointEventKind, EndpointEventSeverity, EndpointPolicy,
    EndpointRepository, EndpointRepositoryError, EndpointSummary, RoomSummary, ScreenshotContent,
    ScreenshotFilter, ScreenshotKind, ScreenshotMetadata, ScreenshotRecord,
};
use serde_json::Value;
use sqlx::PgPool;
use uuid::Uuid;

/// PostgreSQL-backed endpoint repository.
#[derive(Debug, Clone)]
pub struct PostgresEndpointRepository {
    pool: PgPool,
}

macro_rules! device_select {
    () => {
        "SELECT d.id, d.device_uid, d.device_code, d.device_number, d.name, d.hostname, d.os, d.os_version, d.arch, d.agent_version, d.token_hash, d.enabled, d.status, d.local_ip, d.current_app, d.current_window, d.current_url, d.capture_enabled, d.screen_recording, d.spool_pending, d.permissions, d.policy, d.policy_revision, d.bound_employee_id, e.brainid_user_id AS employee_brainid_user_id, e.employee_number, e.name AS employee_name, e.department, e.email AS employee_email, e.phone AS employee_phone, e.status AS employee_status, d.bound_room_id, r.platform AS room_platform, r.platform_room_id, r.display_name AS room_display_name, d.enrolled_at, d.last_seen_at, d.created_at, d.updated_at FROM insight_endpoint_device d LEFT JOIN insight_employee e ON e.id = d.bound_employee_id LEFT JOIN insight_room r ON r.id = d.bound_room_id"
    };
}

macro_rules! event_select {
    () => {
        "SELECT id, device_id, event_id, kind, occurred_at, received_at, app_name, window_title, url, domain, pid, process_name, file_path, severity, summary, details FROM insight_endpoint_event"
    };
}

macro_rules! screenshot_columns {
    () => {
        "id, device_id, frame_id, kind, recording_id, captured_at, received_at, monitor, width, height, mime_type, visual_hash, byte_size"
    };
}

macro_rules! screenshot_select {
    () => {
        concat!(
            "SELECT ",
            screenshot_columns!(),
            " FROM insight_endpoint_screenshot"
        )
    };
}

macro_rules! command_select {
    () => {
        "SELECT id, device_id, command_type, payload, status, created_at, delivered_at, completed_at, result FROM insight_endpoint_command"
    };
}

macro_rules! device_filter {
    () => {
        "WHERE ($1::text IS NULL OR d.status = $1) AND ($2::text IS NULL OR ($2 = 'unbound' AND d.bound_employee_id IS NULL AND d.bound_room_id IS NULL) OR ($2 = 'employee' AND d.bound_employee_id IS NOT NULL) OR ($2 = 'room' AND d.bound_room_id IS NOT NULL)) AND ($3::text IS NULL OR strpos(lower(concat_ws(' ', d.device_code, d.device_number, d.name, d.hostname, d.current_app, e.name, e.employee_number, r.display_name, r.platform_room_id)), lower($3)) > 0)"
    };
}

#[derive(sqlx::FromRow)]
struct EmployeeRow {
    id: Uuid,
    brainid_user_id: Option<String>,
    employee_number: String,
    name: String,
    department: Option<String>,
    email: Option<String>,
    phone: Option<String>,
    status: Option<String>,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
}

impl From<EmployeeRow> for Employee {
    fn from(row: EmployeeRow) -> Self {
        Self {
            id: row.id,
            brainid_user_id: row.brainid_user_id.unwrap_or_default(),
            employee_number: row.employee_number,
            name: row.name,
            department: row.department,
            email: row.email,
            phone: row.phone,
            status: row.status,
            created_at: row.created_at,
            updated_at: row.updated_at,
        }
    }
}

#[derive(sqlx::FromRow)]
struct RoomRow {
    id: Uuid,
    platform: String,
    platform_room_id: String,
    display_name: Option<String>,
}

impl From<RoomRow> for RoomSummary {
    fn from(row: RoomRow) -> Self {
        Self {
            id: row.id,
            platform: row.platform,
            platform_room_id: row.platform_room_id,
            display_name: row.display_name,
        }
    }
}

#[derive(sqlx::FromRow)]
struct DeviceRow {
    id: Uuid,
    device_uid: String,
    device_code: String,
    device_number: Option<String>,
    name: Option<String>,
    hostname: String,
    os: String,
    os_version: String,
    arch: String,
    agent_version: String,
    token_hash: String,
    enabled: bool,
    status: String,
    local_ip: Option<String>,
    current_app: Option<String>,
    current_window: Option<String>,
    current_url: Option<String>,
    capture_enabled: bool,
    screen_recording: bool,
    spool_pending: i32,
    permissions: Value,
    policy: Value,
    policy_revision: i64,
    bound_employee_id: Option<Uuid>,
    employee_brainid_user_id: Option<String>,
    employee_number: Option<String>,
    employee_name: Option<String>,
    department: Option<String>,
    employee_email: Option<String>,
    employee_phone: Option<String>,
    employee_status: Option<String>,
    bound_room_id: Option<Uuid>,
    room_platform: Option<String>,
    platform_room_id: Option<String>,
    room_display_name: Option<String>,
    enrolled_at: DateTime<Utc>,
    last_seen_at: Option<DateTime<Utc>>,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
}

fn device_from_row(row: DeviceRow) -> Result<EndpointDevice, EndpointRepositoryError> {
    let status = AgentStatus::parse(&row.status).ok_or_else(|| {
        EndpointRepositoryError::InvalidData(format!("unknown device status `{}`", row.status))
    })?;
    let spool_pending = u32::try_from(row.spool_pending).map_err(|_| {
        EndpointRepositoryError::InvalidData("spool pending count is negative".to_string())
    })?;
    let permissions =
        serde_json::from_value::<BTreeMap<String, String>>(row.permissions).map_err(|error| {
            EndpointRepositoryError::InvalidData(format!(
                "device permissions are not a string map: {error}"
            ))
        })?;
    let policy = serde_json::from_value::<EndpointPolicy>(row.policy).map_err(|error| {
        EndpointRepositoryError::InvalidData(format!("device policy is invalid: {error}"))
    })?;
    let policy = policy.normalized().map_err(|error| {
        EndpointRepositoryError::InvalidData(format!("device policy is invalid: {error}"))
    })?;
    let bound_employee = match (
        row.bound_employee_id,
        row.employee_number,
        row.employee_name,
        row.department,
        row.employee_brainid_user_id,
        row.employee_email,
        row.employee_phone,
        row.employee_status,
    ) {
        (
            Some(id),
            Some(employee_number),
            Some(name),
            department,
            employee_brainid_user_id,
            email,
            phone,
            status,
        ) => Some(EmployeeSummary {
            id,
            brainid_user_id: employee_brainid_user_id.unwrap_or_default(),
            employee_number,
            name,
            department,
            email,
            phone,
            status,
        }),
        (None, _, _, _, _, _, _, _) => None,
        (Some(_), _, _, _, _, _, _, _) => {
            return Err(EndpointRepositoryError::InvalidData(
                "bound employee join is missing".to_string(),
            ));
        }
    };
    let bound_room = match (
        row.bound_room_id,
        row.room_platform,
        row.platform_room_id,
        row.room_display_name,
    ) {
        (Some(id), Some(platform), Some(platform_room_id), display_name) => Some(RoomSummary {
            id,
            platform,
            platform_room_id,
            display_name,
        }),
        (None, _, _, _) => None,
        (Some(_), _, _, _) => {
            return Err(EndpointRepositoryError::InvalidData(
                "bound room join is missing".to_string(),
            ));
        }
    };
    Ok(EndpointDevice {
        id: row.id,
        device_uid: row.device_uid,
        device_code: row.device_code,
        device_number: row.device_number,
        name: row.name,
        hostname: row.hostname,
        os: row.os,
        os_version: row.os_version,
        arch: row.arch,
        agent_version: row.agent_version,
        token_hash: row.token_hash,
        enabled: row.enabled,
        status,
        local_ip: row.local_ip,
        current_app: row.current_app,
        current_window: row.current_window,
        current_url: row.current_url,
        capture_enabled: row.capture_enabled,
        screen_recording: row.screen_recording,
        spool_pending,
        permissions,
        policy,
        policy_revision: row.policy_revision,
        bound_employee,
        bound_room,
        enrolled_at: row.enrolled_at,
        last_seen_at: row.last_seen_at,
        created_at: row.created_at,
        updated_at: row.updated_at,
    })
}

#[derive(sqlx::FromRow)]
struct EventRow {
    id: Uuid,
    device_id: Uuid,
    event_id: String,
    kind: String,
    occurred_at: DateTime<Utc>,
    received_at: DateTime<Utc>,
    app_name: Option<String>,
    window_title: Option<String>,
    url: Option<String>,
    domain: Option<String>,
    pid: Option<i64>,
    process_name: Option<String>,
    file_path: Option<String>,
    severity: Option<String>,
    summary: String,
    details: Value,
}

fn event_from_row(row: EventRow) -> Result<EndpointEvent, EndpointRepositoryError> {
    let kind = EndpointEventKind::parse(&row.kind).ok_or_else(|| {
        EndpointRepositoryError::InvalidData(format!("unknown event kind `{}`", row.kind))
    })?;
    let severity = match row.severity {
        None => None,
        Some(value) => Some(EndpointEventSeverity::parse(&value).ok_or_else(|| {
            EndpointRepositoryError::InvalidData(format!("unknown event severity `{value}`"))
        })?),
    };
    Ok(EndpointEvent {
        id: row.id,
        device_id: row.device_id,
        event_id: row.event_id,
        kind,
        occurred_at: row.occurred_at,
        received_at: row.received_at,
        app_name: row.app_name,
        window_title: row.window_title,
        url: row.url,
        domain: row.domain,
        pid: row.pid,
        process_name: row.process_name,
        file_path: row.file_path,
        severity,
        summary: row.summary,
        details: row.details,
    })
}

#[derive(sqlx::FromRow)]
struct ScreenshotRow {
    id: Uuid,
    device_id: Uuid,
    frame_id: String,
    kind: String,
    recording_id: Option<String>,
    captured_at: DateTime<Utc>,
    received_at: DateTime<Utc>,
    monitor: String,
    width: i32,
    height: i32,
    mime_type: String,
    visual_hash: String,
    byte_size: i32,
}

fn screenshot_from_row(row: ScreenshotRow) -> Result<ScreenshotMetadata, EndpointRepositoryError> {
    let kind = ScreenshotKind::parse(&row.kind).ok_or_else(|| {
        EndpointRepositoryError::InvalidData(format!("unknown screenshot kind `{}`", row.kind))
    })?;
    let width = u32::try_from(row.width).map_err(|_| {
        EndpointRepositoryError::InvalidData("screenshot width is negative".to_string())
    })?;
    let height = u32::try_from(row.height).map_err(|_| {
        EndpointRepositoryError::InvalidData("screenshot height is negative".to_string())
    })?;
    let byte_size = u32::try_from(row.byte_size).map_err(|_| {
        EndpointRepositoryError::InvalidData("screenshot byte size is negative".to_string())
    })?;
    Ok(ScreenshotMetadata {
        id: row.id,
        device_id: row.device_id,
        frame_id: row.frame_id,
        kind,
        recording_id: row.recording_id,
        captured_at: row.captured_at,
        received_at: row.received_at,
        monitor: row.monitor,
        width,
        height,
        mime_type: row.mime_type,
        visual_hash: row.visual_hash,
        byte_size,
    })
}

#[derive(sqlx::FromRow)]
struct CommandRow {
    id: Uuid,
    device_id: Uuid,
    command_type: String,
    payload: Value,
    status: String,
    created_at: DateTime<Utc>,
    delivered_at: Option<DateTime<Utc>>,
    completed_at: Option<DateTime<Utc>>,
    result: Option<Value>,
}

fn command_from_row(row: CommandRow) -> Result<EndpointCommand, EndpointRepositoryError> {
    let command_type = CommandType::parse(&row.command_type).ok_or_else(|| {
        EndpointRepositoryError::InvalidData(format!("unknown command type `{}`", row.command_type))
    })?;
    let status = CommandStatus::parse(&row.status).ok_or_else(|| {
        EndpointRepositoryError::InvalidData(format!("unknown command status `{}`", row.status))
    })?;
    Ok(EndpointCommand {
        id: row.id,
        device_id: row.device_id,
        command_type,
        payload: row.payload,
        status,
        created_at: row.created_at,
        delivered_at: row.delivered_at,
        completed_at: row.completed_at,
        result: row.result,
    })
}

#[derive(sqlx::FromRow)]
struct SummaryRow {
    total: i64,
    online: i64,
    dlp_alerts_last_24h: i64,
    pending_commands: i64,
}

#[derive(sqlx::FromRow)]
struct ScreenshotContentRow {
    mime_type: String,
    image_data: Vec<u8>,
}

fn unavailable(error: sqlx::Error) -> EndpointRepositoryError {
    EndpointRepositoryError::Unavailable(Box::new(error))
}

fn constraint_is(error: &sqlx::Error, name: &str) -> bool {
    match error {
        sqlx::Error::Database(database_error) => database_error.constraint() == Some(name),
        _ => false,
    }
}

fn map_device_write_error(error: sqlx::Error) -> EndpointRepositoryError {
    if constraint_is(&error, "uq_insight_endpoint_device_device_uid") {
        return EndpointRepositoryError::DeviceUidExists;
    }
    if constraint_is(&error, "uq_insight_endpoint_device_device_code") {
        return EndpointRepositoryError::DeviceCodeExists;
    }
    if constraint_is(&error, "uq_insight_endpoint_device_token_hash") {
        return EndpointRepositoryError::DeviceTokenHashExists;
    }
    if constraint_is(&error, "uq_insight_endpoint_device_device_number") {
        return EndpointRepositoryError::DeviceNumberExists;
    }
    if constraint_is(&error, "uq_insight_endpoint_device_bound_employee") {
        return EndpointRepositoryError::EmployeeAlreadyBound;
    }
    if constraint_is(&error, "uq_insight_endpoint_device_bound_room") {
        return EndpointRepositoryError::RoomAlreadyBound;
    }
    if constraint_is(&error, "ck_insight_endpoint_device_binding") {
        return EndpointRepositoryError::InvalidData(
            "device cannot be bound to both an employee and a room".to_string(),
        );
    }
    unavailable(error)
}

fn policy_json(policy: &EndpointPolicy) -> Result<Value, EndpointRepositoryError> {
    serde_json::to_value(policy).map_err(|error| {
        EndpointRepositoryError::InvalidData(format!(
            "endpoint policy could not be serialized: {error}"
        ))
    })
}

fn permissions_json(
    permissions: &BTreeMap<String, String>,
) -> Result<Value, EndpointRepositoryError> {
    serde_json::to_value(permissions).map_err(|error| {
        EndpointRepositoryError::InvalidData(format!(
            "device permissions could not be serialized: {error}"
        ))
    })
}

fn to_i64_offset(offset: u64) -> Result<i64, EndpointRepositoryError> {
    i64::try_from(offset).map_err(|_| {
        EndpointRepositoryError::InvalidData("pagination offset is out of range".to_string())
    })
}

fn to_u64_count(count: i64) -> Result<u64, EndpointRepositoryError> {
    u64::try_from(count).map_err(|_| {
        EndpointRepositoryError::InvalidData("count is negative or out of range".to_string())
    })
}

fn to_i32(value: u32, field: &str) -> Result<i32, EndpointRepositoryError> {
    i32::try_from(value).map_err(|_| {
        EndpointRepositoryError::InvalidData(format!("{field} exceeds the database range"))
    })
}

impl PostgresEndpointRepository {
    /// Create an endpoint repository backed by the supplied pool.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl EndpointRepository for PostgresEndpointRepository {
    async fn upsert_directory_users(
        &self,
        users: &[DirectoryUser],
        now: DateTime<Utc>,
    ) -> Result<Vec<Employee>, EndpointRepositoryError> {
        if users.is_empty() {
            return Ok(Vec::new());
        }
        let mut transaction = self.pool.begin().await.map_err(unavailable)?;
        let mut synced = Vec::with_capacity(users.len());
        for user in users {
            let employee = Employee::from_directory_user(user, now);
            let row = sqlx::query_as::<_, EmployeeRow>(
                "INSERT INTO insight_employee (id, brainid_user_id, employee_number, name, department, email, phone, status, created_at, updated_at) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10) ON CONFLICT (brainid_user_id) DO UPDATE SET employee_number = EXCLUDED.employee_number, name = EXCLUDED.name, department = EXCLUDED.department, email = EXCLUDED.email, phone = EXCLUDED.phone, status = EXCLUDED.status, updated_at = EXCLUDED.updated_at RETURNING id, brainid_user_id, employee_number, name, department, email, phone, status, created_at, updated_at",
            )
            .bind(employee.id)
            .bind(&employee.brainid_user_id)
            .bind(&employee.employee_number)
            .bind(&employee.name)
            .bind(&employee.department)
            .bind(&employee.email)
            .bind(&employee.phone)
            .bind(&employee.status)
            .bind(employee.created_at)
            .bind(employee.updated_at)
            .fetch_one(&mut *transaction)
            .await
            .map_err(unavailable)?;
            synced.push(Employee::from(row));
        }
        transaction.commit().await.map_err(unavailable)?;
        Ok(synced)
    }

    async fn find_employee(&self, id: Uuid) -> Result<Option<Employee>, EndpointRepositoryError> {
        let row = sqlx::query_as::<_, EmployeeRow>(
            "SELECT id, brainid_user_id, employee_number, name, department, email, phone, status, created_at, updated_at FROM insight_employee WHERE id = $1",
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await
        .map_err(unavailable)?;
        Ok(row.map(Employee::from))
    }

    async fn find_room_summary(
        &self,
        id: Uuid,
    ) -> Result<Option<RoomSummary>, EndpointRepositoryError> {
        let row = sqlx::query_as::<_, RoomRow>(
            "SELECT id, platform, platform_room_id, display_name FROM insight_room WHERE id = $1",
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await
        .map_err(unavailable)?;
        Ok(row.map(RoomSummary::from))
    }

    async fn find_device_by_id(
        &self,
        id: Uuid,
    ) -> Result<Option<EndpointDevice>, EndpointRepositoryError> {
        let row = sqlx::query_as::<_, DeviceRow>(concat!(device_select!(), " WHERE d.id = $1"))
            .bind(id)
            .fetch_optional(&self.pool)
            .await
            .map_err(unavailable)?;
        row.map(device_from_row).transpose()
    }

    async fn find_device_by_uid(
        &self,
        device_uid: &str,
    ) -> Result<Option<EndpointDevice>, EndpointRepositoryError> {
        let row =
            sqlx::query_as::<_, DeviceRow>(concat!(device_select!(), " WHERE d.device_uid = $1"))
                .bind(device_uid)
                .fetch_optional(&self.pool)
                .await
                .map_err(unavailable)?;
        row.map(device_from_row).transpose()
    }

    async fn find_device_by_token_hash(
        &self,
        token_hash: &str,
    ) -> Result<Option<EndpointDevice>, EndpointRepositoryError> {
        let row =
            sqlx::query_as::<_, DeviceRow>(concat!(device_select!(), " WHERE d.token_hash = $1"))
                .bind(token_hash)
                .fetch_optional(&self.pool)
                .await
                .map_err(unavailable)?;
        row.map(device_from_row).transpose()
    }

    async fn insert_device(&self, device: &EndpointDevice) -> Result<(), EndpointRepositoryError> {
        let permissions = permissions_json(&device.permissions)?;
        let policy = policy_json(&device.policy)?;
        sqlx::query(
            "INSERT INTO insight_endpoint_device (id, device_uid, device_code, device_number, name, hostname, os, os_version, arch, agent_version, token_hash, enabled, status, local_ip, current_app, current_window, current_url, capture_enabled, screen_recording, spool_pending, permissions, policy, policy_revision, bound_employee_id, bound_room_id, enrolled_at, last_seen_at, created_at, updated_at) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17, $18, $19, $20, $21, $22, $23, $24, $25, $26, $27, $28, $29)",
        )
        .bind(device.id)
        .bind(&device.device_uid)
        .bind(&device.device_code)
        .bind(&device.device_number)
        .bind(&device.name)
        .bind(&device.hostname)
        .bind(&device.os)
        .bind(&device.os_version)
        .bind(&device.arch)
        .bind(&device.agent_version)
        .bind(&device.token_hash)
        .bind(device.enabled)
        .bind(device.status.as_str())
        .bind(&device.local_ip)
        .bind(&device.current_app)
        .bind(&device.current_window)
        .bind(&device.current_url)
        .bind(device.capture_enabled)
        .bind(device.screen_recording)
        .bind(to_i32(device.spool_pending, "spool_pending")?)
        .bind(permissions)
        .bind(policy)
        .bind(device.policy_revision)
        .bind(device.bound_employee.as_ref().map(|employee| employee.id))
        .bind(device.bound_room.as_ref().map(|room| room.id))
        .bind(device.enrolled_at)
        .bind(device.last_seen_at)
        .bind(device.created_at)
        .bind(device.updated_at)
        .execute(&self.pool)
        .await
        .map_err(map_device_write_error)?;
        Ok(())
    }

    async fn update_device_registration(
        &self,
        device: &EndpointDevice,
    ) -> Result<bool, EndpointRepositoryError> {
        let result = sqlx::query(
            "UPDATE insight_endpoint_device SET hostname = $2, os = $3, os_version = $4, arch = $5, agent_version = $6, token_hash = $7, updated_at = $8 WHERE id = $1",
        )
        .bind(device.id)
        .bind(&device.hostname)
        .bind(&device.os)
        .bind(&device.os_version)
        .bind(&device.arch)
        .bind(&device.agent_version)
        .bind(&device.token_hash)
        .bind(device.updated_at)
        .execute(&self.pool)
        .await
        .map_err(map_device_write_error)?;
        Ok(result.rows_affected() > 0)
    }

    async fn update_device_heartbeat(
        &self,
        device: &EndpointDevice,
    ) -> Result<bool, EndpointRepositoryError> {
        let permissions = permissions_json(&device.permissions)?;
        let result = sqlx::query(
            "UPDATE insight_endpoint_device SET agent_version = $2, hostname = $3, os = $4, os_version = $5, arch = $6, status = $7, local_ip = $8, current_app = $9, current_window = $10, current_url = $11, capture_enabled = $12, screen_recording = $13, spool_pending = $14, permissions = $15, last_seen_at = $16, updated_at = $17 WHERE id = $1",
        )
        .bind(device.id)
        .bind(&device.agent_version)
        .bind(&device.hostname)
        .bind(&device.os)
        .bind(&device.os_version)
        .bind(&device.arch)
        .bind(device.status.as_str())
        .bind(&device.local_ip)
        .bind(&device.current_app)
        .bind(&device.current_window)
        .bind(&device.current_url)
        .bind(device.capture_enabled)
        .bind(device.screen_recording)
        .bind(to_i32(device.spool_pending, "spool_pending")?)
        .bind(permissions)
        .bind(device.last_seen_at)
        .bind(device.updated_at)
        .execute(&self.pool)
        .await
        .map_err(unavailable)?;
        Ok(result.rows_affected() > 0)
    }

    async fn update_device_profile(
        &self,
        id: Uuid,
        name: Option<&str>,
        device_number: Option<&str>,
        now: DateTime<Utc>,
    ) -> Result<bool, EndpointRepositoryError> {
        let result = sqlx::query(
            "UPDATE insight_endpoint_device SET name = $2, device_number = $3, updated_at = $4 WHERE id = $1",
        )
        .bind(id)
        .bind(name)
        .bind(device_number)
        .bind(now)
        .execute(&self.pool)
        .await
        .map_err(map_device_write_error)?;
        Ok(result.rows_affected() > 0)
    }

    async fn update_device_binding(
        &self,
        id: Uuid,
        employee_id: Option<Uuid>,
        room_id: Option<Uuid>,
        now: DateTime<Utc>,
    ) -> Result<bool, EndpointRepositoryError> {
        let result = sqlx::query(
            "UPDATE insight_endpoint_device SET bound_employee_id = $2, bound_room_id = $3, updated_at = $4 WHERE id = $1",
        )
        .bind(id)
        .bind(employee_id)
        .bind(room_id)
        .bind(now)
        .execute(&self.pool)
        .await
        .map_err(map_device_write_error)?;
        Ok(result.rows_affected() > 0)
    }

    async fn update_device_policy(
        &self,
        device: &EndpointDevice,
    ) -> Result<bool, EndpointRepositoryError> {
        let policy = policy_json(&device.policy)?;
        let result = sqlx::query(
            "UPDATE insight_endpoint_device SET policy = $2, policy_revision = $3, updated_at = $4 WHERE id = $1",
        )
        .bind(device.id)
        .bind(policy)
        .bind(device.policy_revision)
        .bind(device.updated_at)
        .execute(&self.pool)
        .await
        .map_err(unavailable)?;
        Ok(result.rows_affected() > 0)
    }

    async fn list_devices(
        &self,
        filter: &EndpointDeviceFilter,
        limit: u32,
        offset: u64,
    ) -> Result<Vec<EndpointDevice>, EndpointRepositoryError> {
        let rows = sqlx::query_as::<_, DeviceRow>(concat!(
            device_select!(),
            " ",
            device_filter!(),
            " ORDER BY d.created_at DESC, d.id DESC LIMIT $4 OFFSET $5"
        ))
        .bind(filter.status.as_deref())
        .bind(filter.binding.map(|kind| kind.as_str()))
        .bind(filter.search.as_deref())
        .bind(i64::from(limit))
        .bind(to_i64_offset(offset)?)
        .fetch_all(&self.pool)
        .await
        .map_err(unavailable)?;
        rows.into_iter().map(device_from_row).collect()
    }

    async fn count_devices(
        &self,
        filter: &EndpointDeviceFilter,
    ) -> Result<u64, EndpointRepositoryError> {
        let count = sqlx::query_scalar::<_, i64>(concat!(
            "SELECT COUNT(*) FROM insight_endpoint_device d LEFT JOIN insight_employee e ON e.id = d.bound_employee_id LEFT JOIN insight_room r ON r.id = d.bound_room_id ",
            device_filter!()
        ))
            .bind(filter.status.as_deref())
            .bind(filter.binding.map(|kind| kind.as_str()))
            .bind(filter.search.as_deref())
            .fetch_one(&self.pool)
            .await
            .map_err(unavailable)?;
        to_u64_count(count)
    }

    async fn device_summary(
        &self,
        online_since: DateTime<Utc>,
        dlp_since: DateTime<Utc>,
    ) -> Result<EndpointSummary, EndpointRepositoryError> {
        let row = sqlx::query_as::<_, SummaryRow>(
            "SELECT (SELECT COUNT(*) FROM insight_endpoint_device)::bigint AS total, (SELECT COUNT(*) FROM insight_endpoint_device WHERE last_seen_at IS NOT NULL AND last_seen_at >= $1)::bigint AS online, (SELECT COUNT(*) FROM insight_endpoint_event WHERE kind = 'dlp' AND occurred_at >= $2)::bigint AS dlp_alerts_last_24h, (SELECT COUNT(*) FROM insight_endpoint_command WHERE status = 'pending')::bigint AS pending_commands",
        )
        .bind(online_since)
        .bind(dlp_since)
        .fetch_one(&self.pool)
        .await
        .map_err(unavailable)?;
        let total = to_u64_count(row.total)?;
        let online = to_u64_count(row.online)?;
        let offline = total.checked_sub(online).ok_or_else(|| {
            EndpointRepositoryError::InvalidData(
                "online device count exceeds total device count".to_string(),
            )
        })?;
        Ok(EndpointSummary {
            total,
            online,
            offline,
            dlp_alerts_last_24h: to_u64_count(row.dlp_alerts_last_24h)?,
            pending_commands: to_u64_count(row.pending_commands)?,
        })
    }

    async fn insert_events(
        &self,
        events: &[EndpointEvent],
    ) -> Result<u64, EndpointRepositoryError> {
        let mut transaction = self.pool.begin().await.map_err(unavailable)?;
        let mut accepted = 0_u64;
        for event in events {
            let result = sqlx::query(
                "INSERT INTO insight_endpoint_event (id, device_id, event_id, kind, occurred_at, received_at, app_name, window_title, url, domain, pid, process_name, file_path, severity, summary, details) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16) ON CONFLICT (device_id, event_id) DO NOTHING",
            )
            .bind(event.id)
            .bind(event.device_id)
            .bind(&event.event_id)
            .bind(event.kind.as_str())
            .bind(event.occurred_at)
            .bind(event.received_at)
            .bind(&event.app_name)
            .bind(&event.window_title)
            .bind(&event.url)
            .bind(&event.domain)
            .bind(event.pid)
            .bind(&event.process_name)
            .bind(&event.file_path)
            .bind(event.severity.map(EndpointEventSeverity::as_str))
            .bind(&event.summary)
            .bind(&event.details)
            .execute(&mut *transaction)
            .await
            .map_err(unavailable)?;
            accepted += result.rows_affected();
        }
        transaction.commit().await.map_err(unavailable)?;
        Ok(accepted)
    }

    async fn list_events(
        &self,
        device_id: Uuid,
        filter: &EndpointEventFilter,
        limit: u32,
        offset: u64,
    ) -> Result<Vec<EndpointEvent>, EndpointRepositoryError> {
        let rows = sqlx::query_as::<_, EventRow>(concat!(
            event_select!(),
            " WHERE device_id = $1 AND ($2::text IS NULL OR kind = $2) AND ($3::timestamptz IS NULL OR occurred_at >= $3) AND ($4::timestamptz IS NULL OR occurred_at < $4) ORDER BY occurred_at DESC, id DESC LIMIT $5 OFFSET $6"
        ))
            .bind(device_id)
            .bind(filter.kind.map(EndpointEventKind::as_str))
            .bind(filter.from)
            .bind(filter.to)
            .bind(i64::from(limit))
            .bind(to_i64_offset(offset)?)
            .fetch_all(&self.pool)
            .await
            .map_err(unavailable)?;
        rows.into_iter().map(event_from_row).collect()
    }

    async fn count_events(
        &self,
        device_id: Uuid,
        filter: &EndpointEventFilter,
    ) -> Result<u64, EndpointRepositoryError> {
        let count = sqlx::query_scalar::<_, i64>(
            "SELECT COUNT(*) FROM insight_endpoint_event WHERE device_id = $1 AND ($2::text IS NULL OR kind = $2) AND ($3::timestamptz IS NULL OR occurred_at >= $3) AND ($4::timestamptz IS NULL OR occurred_at < $4)",
        )
        .bind(device_id)
        .bind(filter.kind.map(EndpointEventKind::as_str))
        .bind(filter.from)
        .bind(filter.to)
        .fetch_one(&self.pool)
        .await
        .map_err(unavailable)?;
        to_u64_count(count)
    }

    async fn insert_screenshot_if_absent(
        &self,
        screenshot: &ScreenshotRecord,
    ) -> Result<(ScreenshotMetadata, bool), EndpointRepositoryError> {
        let width = to_i32(screenshot.metadata.width, "screenshot width")?;
        let height = to_i32(screenshot.metadata.height, "screenshot height")?;
        let byte_size = to_i32(screenshot.metadata.byte_size, "screenshot byte size")?;
        let mut transaction = self.pool.begin().await.map_err(unavailable)?;
        let inserted = sqlx::query_as::<_, ScreenshotRow>(concat!(
            "INSERT INTO insight_endpoint_screenshot (id, device_id, frame_id, kind, recording_id, captured_at, received_at, monitor, width, height, mime_type, visual_hash, byte_size, image_data) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14) ON CONFLICT (device_id, frame_id) DO NOTHING RETURNING ",
            screenshot_columns!()
        ))
            .bind(screenshot.metadata.id)
            .bind(screenshot.metadata.device_id)
            .bind(&screenshot.metadata.frame_id)
            .bind(screenshot.metadata.kind.as_str())
            .bind(&screenshot.metadata.recording_id)
            .bind(screenshot.metadata.captured_at)
            .bind(screenshot.metadata.received_at)
            .bind(&screenshot.metadata.monitor)
            .bind(width)
            .bind(height)
            .bind(&screenshot.metadata.mime_type)
            .bind(&screenshot.metadata.visual_hash)
            .bind(byte_size)
            .bind(&screenshot.image_data)
            .fetch_optional(&mut *transaction)
            .await
            .map_err(unavailable)?;
        if let Some(row) = inserted {
            transaction.commit().await.map_err(unavailable)?;
            return Ok((screenshot_from_row(row)?, true));
        }
        let existing = sqlx::query_as::<_, ScreenshotRow>(concat!(
            screenshot_select!(),
            " WHERE device_id = $1 AND frame_id = $2"
        ))
        .bind(screenshot.metadata.device_id)
        .bind(&screenshot.metadata.frame_id)
        .fetch_optional(&mut *transaction)
        .await
        .map_err(unavailable)?
        .ok_or_else(|| {
            EndpointRepositoryError::InvalidData(
                "screenshot conflict row could not be read".to_string(),
            )
        })?;
        transaction.commit().await.map_err(unavailable)?;
        Ok((screenshot_from_row(existing)?, false))
    }

    async fn list_screenshots(
        &self,
        device_id: Uuid,
        filter: &ScreenshotFilter,
        limit: u32,
        offset: u64,
    ) -> Result<Vec<ScreenshotMetadata>, EndpointRepositoryError> {
        let rows = sqlx::query_as::<_, ScreenshotRow>(concat!(
            screenshot_select!(),
            " WHERE device_id = $1 AND ($2::text IS NULL OR kind = $2) AND ($3::text IS NULL OR recording_id = $3) ORDER BY captured_at DESC, id DESC LIMIT $4 OFFSET $5"
        ))
            .bind(device_id)
            .bind(filter.kind.map(ScreenshotKind::as_str))
            .bind(filter.recording_id.as_deref())
            .bind(i64::from(limit))
            .bind(to_i64_offset(offset)?)
            .fetch_all(&self.pool)
            .await
            .map_err(unavailable)?;
        rows.into_iter().map(screenshot_from_row).collect()
    }

    async fn count_screenshots(
        &self,
        device_id: Uuid,
        filter: &ScreenshotFilter,
    ) -> Result<u64, EndpointRepositoryError> {
        let count = sqlx::query_scalar::<_, i64>(
            "SELECT COUNT(*) FROM insight_endpoint_screenshot WHERE device_id = $1 AND ($2::text IS NULL OR kind = $2) AND ($3::text IS NULL OR recording_id = $3)",
        )
        .bind(device_id)
        .bind(filter.kind.map(ScreenshotKind::as_str))
        .bind(filter.recording_id.as_deref())
        .fetch_one(&self.pool)
        .await
        .map_err(unavailable)?;
        to_u64_count(count)
    }

    async fn find_screenshot_content(
        &self,
        device_id: Uuid,
        screenshot_id: Uuid,
    ) -> Result<Option<ScreenshotContent>, EndpointRepositoryError> {
        let row = sqlx::query_as::<_, ScreenshotContentRow>(
            "SELECT mime_type, image_data FROM insight_endpoint_screenshot WHERE device_id = $1 AND id = $2",
        )
        .bind(device_id)
        .bind(screenshot_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(unavailable)?;
        Ok(row.map(|row| ScreenshotContent {
            mime_type: row.mime_type,
            bytes: row.image_data,
        }))
    }

    async fn insert_command(
        &self,
        command: &EndpointCommand,
    ) -> Result<(), EndpointRepositoryError> {
        sqlx::query(
            "INSERT INTO insight_endpoint_command (id, device_id, command_type, payload, status, created_at, delivered_at, completed_at, result) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
        )
        .bind(command.id)
        .bind(command.device_id)
        .bind(command.command_type.as_str())
        .bind(&command.payload)
        .bind(command.status.as_str())
        .bind(command.created_at)
        .bind(command.delivered_at)
        .bind(command.completed_at)
        .bind(&command.result)
        .execute(&self.pool)
        .await
        .map_err(unavailable)?;
        Ok(())
    }

    async fn list_commands(
        &self,
        device_id: Uuid,
        limit: u32,
        offset: u64,
    ) -> Result<Vec<EndpointCommand>, EndpointRepositoryError> {
        let rows = sqlx::query_as::<_, CommandRow>(concat!(
            command_select!(),
            " WHERE device_id = $1 ORDER BY created_at DESC, id DESC LIMIT $2 OFFSET $3"
        ))
        .bind(device_id)
        .bind(i64::from(limit))
        .bind(to_i64_offset(offset)?)
        .fetch_all(&self.pool)
        .await
        .map_err(unavailable)?;
        rows.into_iter().map(command_from_row).collect()
    }

    async fn count_commands(&self, device_id: Uuid) -> Result<u64, EndpointRepositoryError> {
        let count = sqlx::query_scalar::<_, i64>(
            "SELECT COUNT(*) FROM insight_endpoint_command WHERE device_id = $1",
        )
        .bind(device_id)
        .fetch_one(&self.pool)
        .await
        .map_err(unavailable)?;
        to_u64_count(count)
    }

    async fn complete_command(
        &self,
        device_id: Uuid,
        command_id: Uuid,
        status: CommandStatus,
        result: Option<&Value>,
        now: DateTime<Utc>,
    ) -> Result<CommandCompletion, EndpointRepositoryError> {
        let updated = sqlx::query(
            "UPDATE insight_endpoint_command SET status = $3, result = $4, completed_at = $5 WHERE id = $1 AND device_id = $2 AND status IN ('pending', 'delivered')",
        )
        .bind(command_id)
        .bind(device_id)
        .bind(status.as_str())
        .bind(result)
        .bind(now)
        .execute(&self.pool)
        .await
        .map_err(unavailable)?;
        if updated.rows_affected() > 0 {
            return Ok(CommandCompletion::Completed);
        }
        let existing = sqlx::query_scalar::<_, String>(
            "SELECT status FROM insight_endpoint_command WHERE id = $1 AND device_id = $2",
        )
        .bind(command_id)
        .bind(device_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(unavailable)?;
        match existing {
            None => Ok(CommandCompletion::NotFound),
            Some(value) => match CommandStatus::parse(&value) {
                Some(CommandStatus::Succeeded | CommandStatus::Failed) => {
                    Ok(CommandCompletion::AlreadyCompleted)
                }
                Some(_) => Err(EndpointRepositoryError::InvalidData(format!(
                    "command status `{value}` did not accept completion"
                ))),
                None => Err(EndpointRepositoryError::InvalidData(format!(
                    "unknown command status `{value}`"
                ))),
            },
        }
    }

    async fn poll_control(
        &self,
        device_id: Uuid,
        now: DateTime<Utc>,
    ) -> Result<Option<EndpointControl>, EndpointRepositoryError> {
        let mut transaction = self.pool.begin().await.map_err(unavailable)?;
        let device_row =
            sqlx::query_as::<_, DeviceRow>(concat!(device_select!(), " WHERE d.id = $1"))
                .bind(device_id)
                .fetch_optional(&mut *transaction)
                .await
                .map_err(unavailable)?;
        let Some(device_row) = device_row else {
            transaction.commit().await.map_err(unavailable)?;
            return Ok(None);
        };
        let device = device_from_row(device_row)?;
        let command_rows = sqlx::query_as::<_, CommandRow>(
            "WITH pending AS (SELECT id FROM insight_endpoint_command WHERE device_id = $1 AND status = 'pending' ORDER BY created_at ASC, id ASC FOR UPDATE) UPDATE insight_endpoint_command AS c SET status = 'delivered', delivered_at = $2 FROM pending WHERE c.id = pending.id RETURNING c.id, c.device_id, c.command_type, c.payload, c.status, c.created_at, c.delivered_at, c.completed_at, c.result",
        )
        .bind(device_id)
        .bind(now)
        .fetch_all(&mut *transaction)
        .await
        .map_err(unavailable)?;
        let mut commands = command_rows
            .into_iter()
            .map(command_from_row)
            .collect::<Result<Vec<_>, _>>()?;
        commands.sort_by(|left, right| {
            left.created_at
                .cmp(&right.created_at)
                .then_with(|| left.id.cmp(&right.id))
        });
        transaction.commit().await.map_err(unavailable)?;
        Ok(Some(EndpointControl { device, commands }))
    }
}
