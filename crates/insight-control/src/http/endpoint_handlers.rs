//! HTTP handlers for employee, endpoint device, and agent routes.

use axum::Json;
use axum::body::Body;
use axum::extract::{Extension, State};
use axum::http::header::{CACHE_CONTROL, CONTENT_LENGTH, CONTENT_TYPE, LOCATION};
use axum::http::{HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use chrono::Utc;
use uuid::Uuid;

use insight_application::endpoint::{
    DeviceListRequest, EventListRequest, PageQuery, ScreenshotListRequest,
};
use insight_domain::endpoint::{EndpointPolicyPatch, NewEndpointEvent};

use crate::http::dto::{
    AgentCommandResponse, AgentCommandResultRequest, AgentControlDeviceResponse,
    AgentControlResponse, AgentEventsRequest, AgentEventsResponse, AgentHeartbeatRequest,
    AgentHeartbeatResponse, AgentOkResponse, AgentRegistrationResponse, AgentScreenshotRequest,
    AgentScreenshotResponse, BindingRequest, BindingResponse, CommandListQuery,
    CommandListResponse, CommandResponse, CreateEndpointCommandRequest, EmployeeListQuery,
    EmployeeListResponse, EndpointDeviceListQuery, EndpointDeviceListResponse,
    EndpointDeviceResponse, EndpointEventListQuery, EndpointEventListResponse,
    EndpointPolicyResponse, EndpointSummaryResponse, ProblemDetails, RegisterAgentRequest,
    ScreenshotListQuery, ScreenshotListResponse, UpdateEndpointDeviceRequest,
    UpdateEndpointPolicyRequest,
};
use crate::http::error::{ApiError, RequestContext};
use crate::http::extract::{ApiJson, ApiPath, ApiQuery};
use crate::http::middleware::DeviceIdentity;
use crate::http::router::API_PREFIX;
use crate::http::state::AppState;

fn page_query(page: Option<u32>, size: Option<u32>) -> PageQuery {
    PageQuery { page, size }
}

/// List employees with one-based pagination and search.
#[utoipa::path(
    get,
    path = "/employees",
    tag = "employees",
    params(EmployeeListQuery),
    security(("sessionCookie" = [])),
    responses(
        (status = 200, description = "A page of employees", body = EmployeeListResponse),
        (status = 400, description = "Invalid request", body = ProblemDetails),
        (status = 401, description = "Authentication required", body = ProblemDetails),
        (status = 403, description = "Administrator access required", body = ProblemDetails),
        (status = 502, description = "BrainID directory unavailable", body = ProblemDetails),
        (status = 503, description = "BrainID directory not configured", body = ProblemDetails),
        (status = 500, description = "Internal server error", body = ProblemDetails)
    )
)]
pub async fn list_employees(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    ApiQuery(query): ApiQuery<EmployeeListQuery>,
) -> Response {
    context.finish(
        state
            .endpoint
            .list_employees(page_query(query.page, query.size), query.search)
            .await
            .map(|page| Json(EmployeeListResponse::from(page)).into_response())
            .map_err(ApiError::from),
    )
}

/// Return aggregate endpoint counts.
#[utoipa::path(
    get,
    path = "/endpoint-devices/summary",
    tag = "endpoints",
    security(("sessionCookie" = [])),
    responses(
        (status = 200, description = "Endpoint summary counts", body = EndpointSummaryResponse),
        (status = 400, description = "Invalid request", body = ProblemDetails),
        (status = 401, description = "Authentication required", body = ProblemDetails),
        (status = 403, description = "Administrator access required", body = ProblemDetails),
        (status = 500, description = "Internal server error", body = ProblemDetails)
    )
)]
pub async fn get_endpoint_summary(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
) -> Response {
    context.finish(
        state
            .endpoint
            .summary(Utc::now())
            .await
            .map(|summary| Json(EndpointSummaryResponse::from(summary)).into_response())
            .map_err(ApiError::from),
    )
}

/// List endpoint devices with filters, search, and pagination.
#[utoipa::path(
    get,
    path = "/endpoint-devices",
    tag = "endpoints",
    params(EndpointDeviceListQuery),
    security(("sessionCookie" = [])),
    responses(
        (status = 200, description = "A page of endpoint devices", body = EndpointDeviceListResponse),
        (status = 400, description = "Invalid request", body = ProblemDetails),
        (status = 401, description = "Authentication required", body = ProblemDetails),
        (status = 403, description = "Administrator access required", body = ProblemDetails),
        (status = 500, description = "Internal server error", body = ProblemDetails)
    )
)]
pub async fn list_endpoint_devices(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    ApiQuery(query): ApiQuery<EndpointDeviceListQuery>,
) -> Response {
    let request = DeviceListRequest {
        page: page_query(query.page, query.size),
        status: query.status,
        binding_kind: query.binding_kind,
        search: query.search,
    };
    context.finish(
        state
            .endpoint
            .list_devices(request, Utc::now())
            .await
            .map(|page| Json(EndpointDeviceListResponse::from(page)).into_response())
            .map_err(ApiError::from),
    )
}

/// Read one endpoint device.
#[utoipa::path(
    get,
    path = "/endpoint-devices/{id}",
    tag = "endpoints",
    params(("id" = Uuid, Path, description = "Endpoint device identifier")),
    security(("sessionCookie" = [])),
    responses(
        (status = 200, description = "An endpoint device", body = EndpointDeviceResponse),
        (status = 400, description = "Invalid request", body = ProblemDetails),
        (status = 401, description = "Authentication required", body = ProblemDetails),
        (status = 403, description = "Administrator access required", body = ProblemDetails),
        (status = 404, description = "Endpoint device not found", body = ProblemDetails),
        (status = 500, description = "Internal server error", body = ProblemDetails)
    )
)]
pub async fn get_endpoint_device(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    ApiPath(id): ApiPath<Uuid>,
) -> Response {
    context.finish(
        state
            .endpoint
            .get_device(id, Utc::now())
            .await
            .map(|view| Json(EndpointDeviceResponse::from(view)).into_response())
            .map_err(ApiError::from),
    )
}

/// Patch a device's display name or device number.
#[utoipa::path(
    patch,
    path = "/endpoint-devices/{id}",
    tag = "endpoints",
    params(("id" = Uuid, Path, description = "Endpoint device identifier")),
    request_body = UpdateEndpointDeviceRequest,
    security(("sessionCookie" = [])),
    responses(
        (status = 200, description = "Endpoint device updated", body = EndpointDeviceResponse),
        (status = 400, description = "Invalid device input", body = ProblemDetails),
        (status = 401, description = "Authentication required", body = ProblemDetails),
        (status = 403, description = "Administrator access required", body = ProblemDetails),
        (status = 404, description = "Endpoint device not found", body = ProblemDetails),
        (status = 409, description = "Device number already exists", body = ProblemDetails),
        (status = 500, description = "Internal server error", body = ProblemDetails)
    )
)]
pub async fn update_endpoint_device(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(request): ApiJson<UpdateEndpointDeviceRequest>,
) -> Response {
    context.finish(
        state
            .endpoint
            .update_device(id, request.into_input(), Utc::now())
            .await
            .map(|view| Json(EndpointDeviceResponse::from(view)).into_response())
            .map_err(ApiError::from),
    )
}

/// Bind a device to an employee or room, or clear its binding.
#[utoipa::path(
    put,
    path = "/endpoint-devices/{id}/binding",
    tag = "endpoints",
    params(("id" = Uuid, Path, description = "Endpoint device identifier")),
    request_body = BindingRequest,
    security(("sessionCookie" = [])),
    responses(
        (status = 200, description = "Device binding updated", body = EndpointDeviceResponse),
        (status = 400, description = "Invalid binding", body = ProblemDetails),
        (status = 401, description = "Authentication required", body = ProblemDetails),
        (status = 403, description = "Administrator access required", body = ProblemDetails),
        (status = 404, description = "Device, employee, or room not found", body = ProblemDetails),
        (status = 409, description = "Employee or room already bound", body = ProblemDetails),
        (status = 500, description = "Internal server error", body = ProblemDetails)
    )
)]
pub async fn bind_endpoint_device(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(request): ApiJson<BindingRequest>,
) -> Response {
    context.finish(
        state
            .endpoint
            .update_binding(id, request.into_input(), Utc::now())
            .await
            .map(|view| Json(EndpointDeviceResponse::from(view)).into_response())
            .map_err(ApiError::from),
    )
}

/// Merge a partial policy patch into a device policy.
#[utoipa::path(
    patch,
    path = "/endpoint-devices/{id}/policy",
    tag = "endpoints",
    params(("id" = Uuid, Path, description = "Endpoint device identifier")),
    request_body = UpdateEndpointPolicyRequest,
    security(("sessionCookie" = [])),
    responses(
        (status = 200, description = "Endpoint policy updated", body = EndpointDeviceResponse),
        (status = 400, description = "Invalid policy", body = ProblemDetails),
        (status = 401, description = "Authentication required", body = ProblemDetails),
        (status = 403, description = "Administrator access required", body = ProblemDetails),
        (status = 404, description = "Endpoint device not found", body = ProblemDetails),
        (status = 500, description = "Internal server error", body = ProblemDetails)
    )
)]
pub async fn update_endpoint_policy(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(request): ApiJson<UpdateEndpointPolicyRequest>,
) -> Response {
    let patch = EndpointPolicyPatch::from(request);
    context.finish(
        state
            .endpoint
            .update_policy(id, patch, Utc::now())
            .await
            .map(|view| Json(EndpointDeviceResponse::from(view)).into_response())
            .map_err(ApiError::from),
    )
}

/// List endpoint events with kind, time, and pagination filters.
#[utoipa::path(
    get,
    path = "/endpoint-devices/{id}/events",
    tag = "endpoints",
    params(
        ("id" = Uuid, Path, description = "Endpoint device identifier"),
        EndpointEventListQuery
    ),
    security(("sessionCookie" = [])),
    responses(
        (status = 200, description = "A page of endpoint events", body = EndpointEventListResponse),
        (status = 400, description = "Invalid request", body = ProblemDetails),
        (status = 401, description = "Authentication required", body = ProblemDetails),
        (status = 403, description = "Administrator access required", body = ProblemDetails),
        (status = 404, description = "Endpoint device not found", body = ProblemDetails),
        (status = 500, description = "Internal server error", body = ProblemDetails)
    )
)]
pub async fn list_endpoint_events(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    ApiPath(id): ApiPath<Uuid>,
    ApiQuery(query): ApiQuery<EndpointEventListQuery>,
) -> Response {
    let request = EventListRequest {
        page: page_query(query.page, query.size),
        kind: query.kind,
        from: query.from,
        to: query.to,
    };
    context.finish(
        state
            .endpoint
            .list_events(id, request)
            .await
            .map(|page| Json(EndpointEventListResponse::from(page)).into_response())
            .map_err(ApiError::from),
    )
}

/// List screenshot metadata for a device.
#[utoipa::path(
    get,
    path = "/endpoint-devices/{id}/screenshots",
    tag = "endpoints",
    params(
        ("id" = Uuid, Path, description = "Endpoint device identifier"),
        ScreenshotListQuery
    ),
    security(("sessionCookie" = [])),
    responses(
        (status = 200, description = "A page of screenshot metadata", body = ScreenshotListResponse),
        (status = 400, description = "Invalid request", body = ProblemDetails),
        (status = 401, description = "Authentication required", body = ProblemDetails),
        (status = 403, description = "Administrator access required", body = ProblemDetails),
        (status = 404, description = "Endpoint device not found", body = ProblemDetails),
        (status = 500, description = "Internal server error", body = ProblemDetails)
    )
)]
pub async fn list_endpoint_screenshots(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    ApiPath(id): ApiPath<Uuid>,
    ApiQuery(query): ApiQuery<ScreenshotListQuery>,
) -> Response {
    let request = ScreenshotListRequest {
        page: page_query(query.page, query.size),
        kind: query.kind,
        recording_id: query.recording_id,
    };
    context.finish(
        state
            .endpoint
            .list_screenshots(id, request)
            .await
            .map(|page| Json(ScreenshotListResponse::from(page)).into_response())
            .map_err(ApiError::from),
    )
}

/// Read one stored screenshot image.
#[utoipa::path(
    get,
    path = "/endpoint-devices/{id}/screenshots/{screenshotId}/content",
    tag = "endpoints",
    params(
        ("id" = Uuid, Path, description = "Endpoint device identifier"),
        ("screenshotId" = Uuid, Path, description = "Screenshot identifier")
    ),
    security(("sessionCookie" = [])),
    responses(
        (status = 200, description = "The stored screenshot image bytes"),
        (status = 400, description = "Invalid request", body = ProblemDetails),
        (status = 401, description = "Authentication required", body = ProblemDetails),
        (status = 403, description = "Administrator access required", body = ProblemDetails),
        (status = 404, description = "Screenshot not found", body = ProblemDetails),
        (status = 500, description = "Internal server error", body = ProblemDetails)
    )
)]
pub async fn get_endpoint_screenshot_content(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    ApiPath((id, screenshot_id)): ApiPath<(Uuid, Uuid)>,
) -> Response {
    let content = match state.endpoint.screenshot_content(id, screenshot_id).await {
        Ok(content) => content,
        Err(error) => return context.reject(ApiError::from(error)),
    };
    let content_type = HeaderValue::from_str(&content.mime_type)
        .unwrap_or_else(|_| HeaderValue::from_static("application/octet-stream"));
    let body_length = content.bytes.len();
    let mut response = Response::new(Body::from(content.bytes));
    *response.status_mut() = StatusCode::OK;
    let headers = response.headers_mut();
    headers.insert(CONTENT_TYPE, content_type);
    headers.insert(CACHE_CONTROL, HeaderValue::from_static("private, no-store"));
    headers.insert(
        "x-content-type-options",
        HeaderValue::from_static("nosniff"),
    );
    headers.insert(
        CONTENT_LENGTH,
        HeaderValue::from_str(&body_length.to_string())
            .expect("content length is a valid header value"),
    );
    response
}

/// Queue a command for a device.
#[utoipa::path(
    post,
    path = "/endpoint-devices/{id}/commands",
    tag = "endpoints",
    params(("id" = Uuid, Path, description = "Endpoint device identifier")),
    request_body = CreateEndpointCommandRequest,
    security(("sessionCookie" = [])),
    responses(
        (status = 201, description = "Command queued", body = CommandResponse),
        (status = 400, description = "Invalid command", body = ProblemDetails),
        (status = 401, description = "Authentication required", body = ProblemDetails),
        (status = 403, description = "Administrator access required", body = ProblemDetails),
        (status = 404, description = "Endpoint device not found", body = ProblemDetails),
        (status = 500, description = "Internal server error", body = ProblemDetails)
    )
)]
pub async fn create_endpoint_command(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(request): ApiJson<CreateEndpointCommandRequest>,
) -> Response {
    let command = match state
        .endpoint
        .create_command(id, &request.command_type, request.payload, Utc::now())
        .await
    {
        Ok(command) => command,
        Err(error) => return context.reject(ApiError::from(error)),
    };
    let location = format!("{API_PREFIX}/endpoint-devices/{id}/commands/{}", command.id);
    let mut response = (StatusCode::CREATED, Json(CommandResponse::from(command))).into_response();
    response.headers_mut().insert(
        LOCATION,
        HeaderValue::from_str(&location).expect("command location is a valid header value"),
    );
    response
}

/// List commands queued for a device.
#[utoipa::path(
    get,
    path = "/endpoint-devices/{id}/commands",
    tag = "endpoints",
    params(
        ("id" = Uuid, Path, description = "Endpoint device identifier"),
        CommandListQuery
    ),
    security(("sessionCookie" = [])),
    responses(
        (status = 200, description = "A page of device commands", body = CommandListResponse),
        (status = 400, description = "Invalid request", body = ProblemDetails),
        (status = 401, description = "Authentication required", body = ProblemDetails),
        (status = 403, description = "Administrator access required", body = ProblemDetails),
        (status = 404, description = "Endpoint device not found", body = ProblemDetails),
        (status = 500, description = "Internal server error", body = ProblemDetails)
    )
)]
pub async fn list_endpoint_commands(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    ApiPath(id): ApiPath<Uuid>,
    ApiQuery(query): ApiQuery<CommandListQuery>,
) -> Response {
    context.finish(
        state
            .endpoint
            .list_commands(id, page_query(query.page, query.size))
            .await
            .map(|page| Json(CommandListResponse::from(page)).into_response())
            .map_err(ApiError::from),
    )
}

/// Register a device or rotate its token using the configured enrollment token.
#[utoipa::path(
    post,
    path = "/agent/register",
    tag = "agent",
    request_body = RegisterAgentRequest,
    responses(
        (status = 200, description = "Device registered", body = AgentRegistrationResponse),
        (status = 400, description = "Invalid registration", body = ProblemDetails),
        (status = 401, description = "Invalid enrollment token", body = ProblemDetails),
        (status = 500, description = "Internal server error", body = ProblemDetails),
        (status = 503, description = "Enrollment is disabled", body = ProblemDetails)
    )
)]
pub async fn register_agent_device(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    ApiJson(request): ApiJson<RegisterAgentRequest>,
) -> Response {
    context.finish(
        state
            .endpoint
            .register_agent(request.into_input(), Utc::now())
            .await
            .map(|registered| Json(AgentRegistrationResponse::from(registered)).into_response())
            .map_err(ApiError::from),
    )
}

/// Update a device's heartbeat and last-seen state.
#[utoipa::path(
    post,
    path = "/agent/heartbeat",
    tag = "agent",
    request_body = AgentHeartbeatRequest,
    security(("deviceToken" = [])),
    responses(
        (status = 200, description = "Heartbeat accepted", body = AgentHeartbeatResponse),
        (status = 400, description = "Invalid heartbeat", body = ProblemDetails),
        (status = 401, description = "Invalid device token", body = ProblemDetails),
        (status = 404, description = "Endpoint device not found", body = ProblemDetails),
        (status = 500, description = "Internal server error", body = ProblemDetails)
    )
)]
pub async fn agent_heartbeat(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    Extension(identity): Extension<DeviceIdentity>,
    ApiJson(request): ApiJson<AgentHeartbeatRequest>,
) -> Response {
    context.finish(
        state
            .endpoint
            .heartbeat(identity.device_id, request.into(), Utc::now())
            .await
            .map(|server_time| {
                Json(AgentHeartbeatResponse {
                    ok: true,
                    server_time,
                })
                .into_response()
            })
            .map_err(ApiError::from),
    )
}

/// Fetch device state, binding, policy, and newly delivered commands.
#[utoipa::path(
    get,
    path = "/agent/control",
    tag = "agent",
    security(("deviceToken" = [])),
    responses(
        (status = 200, description = "Current control state", body = AgentControlResponse),
        (status = 401, description = "Invalid device token", body = ProblemDetails),
        (status = 404, description = "Endpoint device not found", body = ProblemDetails),
        (status = 500, description = "Internal server error", body = ProblemDetails)
    )
)]
pub async fn agent_control(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    Extension(identity): Extension<DeviceIdentity>,
) -> Response {
    let control = match state
        .endpoint
        .poll_control(identity.device_id, Utc::now())
        .await
    {
        Ok(control) => control,
        Err(error) => return context.reject(ApiError::from(error)),
    };
    let device = control.device;
    let binding = BindingResponse::from(device.binding());
    let policy = EndpointPolicyResponse::from(&device.policy);
    let response = AgentControlResponse {
        device: AgentControlDeviceResponse {
            id: device.id,
            device_code: device.device_code,
            device_number: device.device_number,
            name: device.name,
        },
        binding,
        policy,
        policy_revision: device.policy_revision,
        commands: control
            .commands
            .into_iter()
            .map(|command| AgentCommandResponse {
                id: command.id,
                command_type: command.command_type.as_str().to_string(),
                payload: command.payload,
                created_at: command.created_at,
            })
            .collect(),
    };
    Json(response).into_response()
}

/// Report the result of a delivered command.
#[utoipa::path(
    post,
    path = "/agent/commands/{id}/result",
    tag = "agent",
    params(("id" = Uuid, Path, description = "Command identifier")),
    request_body = AgentCommandResultRequest,
    security(("deviceToken" = [])),
    responses(
        (status = 200, description = "Command result recorded", body = AgentOkResponse),
        (status = 400, description = "Invalid command result", body = ProblemDetails),
        (status = 401, description = "Invalid device token", body = ProblemDetails),
        (status = 404, description = "Command not found", body = ProblemDetails),
        (status = 409, description = "Command already completed", body = ProblemDetails),
        (status = 500, description = "Internal server error", body = ProblemDetails)
    )
)]
pub async fn agent_report_command_result(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    Extension(identity): Extension<DeviceIdentity>,
    ApiPath(command_id): ApiPath<Uuid>,
    ApiJson(request): ApiJson<AgentCommandResultRequest>,
) -> Response {
    context.finish(
        state
            .endpoint
            .report_command_result(
                identity.device_id,
                command_id,
                &request.status,
                request.result,
                Utc::now(),
            )
            .await
            .map(|()| Json(AgentOkResponse { ok: true }).into_response())
            .map_err(ApiError::from),
    )
}

/// Ingest a batch of endpoint events.
#[utoipa::path(
    post,
    path = "/agent/events",
    tag = "agent",
    request_body = AgentEventsRequest,
    security(("deviceToken" = [])),
    responses(
        (status = 200, description = "Events ingested", body = AgentEventsResponse),
        (status = 400, description = "Invalid event batch", body = ProblemDetails),
        (status = 401, description = "Invalid device token", body = ProblemDetails),
        (status = 500, description = "Internal server error", body = ProblemDetails)
    )
)]
pub async fn agent_upload_events(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    Extension(identity): Extension<DeviceIdentity>,
    ApiJson(request): ApiJson<AgentEventsRequest>,
) -> Response {
    let events = request
        .events
        .into_iter()
        .map(NewEndpointEvent::from)
        .collect();
    context.finish(
        state
            .endpoint
            .ingest_events(identity.device_id, events, Utc::now())
            .await
            .map(|result| {
                Json(AgentEventsResponse {
                    accepted: result.accepted,
                    duplicates: result.duplicates,
                })
                .into_response()
            })
            .map_err(ApiError::from),
    )
}

/// Upload one screenshot frame.
#[utoipa::path(
    post,
    path = "/agent/screenshots",
    tag = "agent",
    request_body = AgentScreenshotRequest,
    security(("deviceToken" = [])),
    responses(
        (status = 200, description = "Existing screenshot frame returned", body = AgentScreenshotResponse),
        (status = 201, description = "Screenshot stored", body = AgentScreenshotResponse),
        (status = 400, description = "Invalid screenshot", body = ProblemDetails),
        (status = 401, description = "Invalid device token", body = ProblemDetails),
        (status = 413, description = "Screenshot too large", body = ProblemDetails),
        (status = 500, description = "Internal server error", body = ProblemDetails)
    )
)]
pub async fn agent_upload_screenshot(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    Extension(identity): Extension<DeviceIdentity>,
    ApiJson(request): ApiJson<AgentScreenshotRequest>,
) -> Response {
    match state
        .endpoint
        .upload_screenshot(identity.device_id, request.into(), Utc::now())
        .await
    {
        Ok(result) => {
            let status = if result.created {
                StatusCode::CREATED
            } else {
                StatusCode::OK
            };
            (status, Json(AgentScreenshotResponse::from(result))).into_response()
        }
        Err(error) => context.reject(ApiError::from(error)),
    }
}
