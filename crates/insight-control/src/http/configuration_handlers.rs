//! HTTP handlers for configuration layers, templates, schedules, proxies, and accounts.

use axum::Json;
use axum::extract::{Extension, State};
use axum::http::header::LOCATION;
use axum::http::{HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use uuid::Uuid;

use insight_application::configuration::ConfigurationServiceError;
use insight_application::targets::{DEFAULT_PAGE_SIZE, PageRequest, RoomServiceError};
use insight_domain::configuration::EffectiveConfig;
use insight_domain::platform::Platform;

use crate::http::dto::{
    ConfigTemplateListResponse, ConfigTemplateRequest, ConfigTemplateResponse,
    EffectiveConfigQuery, EffectiveConfigResponse, GlobalConfigRequest, GlobalConfigResponse,
    ListRoomsQuery, PlatformAccountListResponse, PlatformAccountRequest, PlatformAccountResponse,
    PlatformConfigRequest, PlatformConfigResponse, ProblemDetails, RecordingScheduleListResponse,
    RecordingScheduleRequest, RecordingScheduleResponse, RoomConfigRequest, RoomConfigResponse,
    SavedProxyListResponse, SavedProxyRequest, SavedProxyResponse,
};
use crate::http::error::{ApiError, RequestContext};
use crate::http::extract::{ApiJson, ApiPath, ApiQuery};
use crate::http::router::API_PREFIX;
use crate::http::state::AppState;

fn paginate<T>(items: Vec<T>, query: &ListRoomsQuery) -> Result<(Vec<T>, u64, u32, u32), ApiError> {
    let page = PageRequest::new(
        query.page.unwrap_or(1),
        query.size.unwrap_or(DEFAULT_PAGE_SIZE),
    )
    .map_err(|error| ApiError::from(RoomServiceError::Invalid(error)))?;
    let total = items.len() as u64;
    let offset = usize::try_from(page.offset()).unwrap_or(usize::MAX);
    let items = items
        .into_iter()
        .skip(offset)
        .take(page.size() as usize)
        .collect();
    Ok((items, total, page.page(), page.size()))
}

fn parse_platform(value: &str) -> Result<Platform, ApiError> {
    value
        .parse::<Platform>()
        .map_err(|error| ApiError::bad_request(error.code(), error.to_string()))
}

fn invalid_configuration(error: impl ToString) -> ApiError {
    ApiError::bad_request("INVALID_CONFIGURATION", error.to_string())
}

fn template_not_found() -> ApiError {
    ApiError::from(ConfigurationServiceError::TemplateNotFound)
}

fn platform_config_not_found() -> ApiError {
    ApiError::from(ConfigurationServiceError::PlatformConfigNotFound)
}

fn room_config_not_found() -> ApiError {
    ApiError::from(ConfigurationServiceError::RoomConfigNotFound)
}

fn schedule_not_found() -> ApiError {
    ApiError::from(ConfigurationServiceError::ScheduleNotFound)
}

fn proxy_not_found() -> ApiError {
    ApiError::from(ConfigurationServiceError::ProxyNotFound)
}

fn account_not_found() -> ApiError {
    ApiError::from(ConfigurationServiceError::AccountNotFound)
}

/// Return the stored global configuration layer.
#[utoipa::path(
    get,
    path = "/config/global",
    tag = "configuration",
    security(("sessionCookie" = [])),
    responses(
        (status = 200, description = "Global configuration", body = GlobalConfigResponse),
        (status = 401, description = "Authentication required", body = ProblemDetails),
        (status = 403, description = "Administrator access required", body = ProblemDetails),
        (status = 500, description = "Internal server error", body = ProblemDetails)
    )
)]
pub async fn get_global_config(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
) -> Response {
    context.finish(
        state
            .configuration
            .get_global_config()
            .await
            .map(|config| Json(GlobalConfigResponse::from(config)).into_response())
            .map_err(ApiError::from),
    )
}

/// Validate and save the global configuration layer.
#[utoipa::path(
    put,
    path = "/config/global",
    tag = "configuration",
    request_body = GlobalConfigRequest,
    security(("sessionCookie" = [])),
    responses(
        (status = 200, description = "Global configuration saved", body = GlobalConfigResponse),
        (status = 400, description = "Invalid configuration", body = ProblemDetails),
        (status = 401, description = "Authentication required", body = ProblemDetails),
        (status = 403, description = "Administrator access required", body = ProblemDetails),
        (status = 500, description = "Internal server error", body = ProblemDetails)
    )
)]
pub async fn update_global_config(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    ApiJson(request): ApiJson<GlobalConfigRequest>,
) -> Response {
    context.finish(
        state
            .configuration
            .update_global_config(request.config.into())
            .await
            .map(|config| Json(GlobalConfigResponse::from(config)).into_response())
            .map_err(ApiError::from),
    )
}

/// List configuration templates.
#[utoipa::path(
    get,
    path = "/config/templates",
    tag = "configuration",
    params(ListRoomsQuery),
    security(("sessionCookie" = [])),
    responses(
        (status = 200, description = "A page of configuration templates", body = ConfigTemplateListResponse),
        (status = 400, description = "Invalid request", body = ProblemDetails),
        (status = 401, description = "Authentication required", body = ProblemDetails),
        (status = 403, description = "Administrator access required", body = ProblemDetails),
        (status = 500, description = "Internal server error", body = ProblemDetails)
    )
)]
pub async fn list_config_templates(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    ApiQuery(query): ApiQuery<ListRoomsQuery>,
) -> Response {
    let templates = match state.configuration.list_templates().await {
        Ok(templates) => templates,
        Err(error) => return context.reject(ApiError::from(error)),
    };
    let (items, total, page, size) = match paginate(templates, &query) {
        Ok(page) => page,
        Err(error) => return context.reject(error),
    };
    Json(ConfigTemplateListResponse {
        items: items
            .into_iter()
            .map(ConfigTemplateResponse::from)
            .collect(),
        total,
        page,
        size,
    })
    .into_response()
}

/// Create a configuration template.
#[utoipa::path(
    post,
    path = "/config/templates",
    tag = "configuration",
    request_body = ConfigTemplateRequest,
    security(("sessionCookie" = [])),
    responses(
        (status = 201, description = "Template created", body = ConfigTemplateResponse),
        (status = 400, description = "Invalid request", body = ProblemDetails),
        (status = 401, description = "Authentication required", body = ProblemDetails),
        (status = 403, description = "Administrator access required", body = ProblemDetails),
        (status = 409, description = "Template name already exists", body = ProblemDetails),
        (status = 500, description = "Internal server error", body = ProblemDetails)
    )
)]
pub async fn create_config_template(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    ApiJson(request): ApiJson<ConfigTemplateRequest>,
) -> Response {
    let input = match request.into_input() {
        Ok(input) => input,
        Err(detail) => return context.reject(invalid_configuration(detail)),
    };
    let template = match state.configuration.create_template(input).await {
        Ok(template) => template,
        Err(error) => return context.reject(ApiError::from(error)),
    };
    let location = format!("{API_PREFIX}/config/templates/{}", template.id);
    let mut response = (
        StatusCode::CREATED,
        Json(ConfigTemplateResponse::from(template)),
    )
        .into_response();
    response.headers_mut().insert(
        LOCATION,
        HeaderValue::from_str(&location).expect("template location is a valid header value"),
    );
    response
}

/// Return one configuration template.
#[utoipa::path(
    get,
    path = "/config/templates/{id}",
    tag = "configuration",
    params(("id" = Uuid, Path, description = "Template identifier")),
    security(("sessionCookie" = [])),
    responses(
        (status = 200, description = "A configuration template", body = ConfigTemplateResponse),
        (status = 400, description = "Invalid request", body = ProblemDetails),
        (status = 401, description = "Authentication required", body = ProblemDetails),
        (status = 403, description = "Administrator access required", body = ProblemDetails),
        (status = 404, description = "Template not found", body = ProblemDetails),
        (status = 500, description = "Internal server error", body = ProblemDetails)
    )
)]
pub async fn get_config_template(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    ApiPath(id): ApiPath<Uuid>,
) -> Response {
    context.finish(
        state
            .configuration
            .get_template(id)
            .await
            .map(|template| Json(ConfigTemplateResponse::from(template)).into_response())
            .map_err(ApiError::from),
    )
}

/// Update a configuration template.
#[utoipa::path(
    put,
    path = "/config/templates/{id}",
    tag = "configuration",
    params(("id" = Uuid, Path, description = "Template identifier")),
    request_body = ConfigTemplateRequest,
    security(("sessionCookie" = [])),
    responses(
        (status = 200, description = "Template updated", body = ConfigTemplateResponse),
        (status = 400, description = "Invalid request", body = ProblemDetails),
        (status = 401, description = "Authentication required", body = ProblemDetails),
        (status = 403, description = "Administrator access required", body = ProblemDetails),
        (status = 404, description = "Template not found", body = ProblemDetails),
        (status = 409, description = "Template name already exists", body = ProblemDetails),
        (status = 500, description = "Internal server error", body = ProblemDetails)
    )
)]
pub async fn update_config_template(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(request): ApiJson<ConfigTemplateRequest>,
) -> Response {
    let input = match request.into_input() {
        Ok(input) => input,
        Err(detail) => return context.reject(invalid_configuration(detail)),
    };
    context.finish(
        state
            .configuration
            .update_template(id, input)
            .await
            .map(|template| Json(ConfigTemplateResponse::from(template)).into_response())
            .map_err(ApiError::from),
    )
}

/// Delete a configuration template.
#[utoipa::path(
    delete,
    path = "/config/templates/{id}",
    tag = "configuration",
    params(("id" = Uuid, Path, description = "Template identifier")),
    security(("sessionCookie" = [])),
    responses(
        (status = 204, description = "Template deleted"),
        (status = 400, description = "Invalid request", body = ProblemDetails),
        (status = 401, description = "Authentication required", body = ProblemDetails),
        (status = 403, description = "Administrator access required", body = ProblemDetails),
        (status = 404, description = "Template not found", body = ProblemDetails),
        (status = 500, description = "Internal server error", body = ProblemDetails)
    )
)]
pub async fn delete_config_template(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    ApiPath(id): ApiPath<Uuid>,
) -> Response {
    match state.configuration.delete_template(id).await {
        Ok(true) => StatusCode::NO_CONTENT.into_response(),
        Ok(false) => context.reject(template_not_found()),
        Err(error) => context.reject(ApiError::from(error)),
    }
}

/// Return one platform configuration override.
#[utoipa::path(
    get,
    path = "/config/platforms/{platform}",
    tag = "configuration",
    params(("platform" = String, Path, description = "Platform identifier")),
    security(("sessionCookie" = [])),
    responses(
        (status = 200, description = "Platform configuration override", body = PlatformConfigResponse),
        (status = 400, description = "Invalid request", body = ProblemDetails),
        (status = 401, description = "Authentication required", body = ProblemDetails),
        (status = 403, description = "Administrator access required", body = ProblemDetails),
        (status = 404, description = "Platform configuration not found", body = ProblemDetails),
        (status = 500, description = "Internal server error", body = ProblemDetails)
    )
)]
pub async fn get_platform_config(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    ApiPath(platform): ApiPath<String>,
) -> Response {
    let platform = match parse_platform(&platform) {
        Ok(platform) => platform,
        Err(error) => return context.reject(error),
    };
    match state.configuration.get_platform_config(platform).await {
        Ok(Some(config)) => Json(PlatformConfigResponse::from(config)).into_response(),
        Ok(None) => context.reject(platform_config_not_found()),
        Err(error) => context.reject(ApiError::from(error)),
    }
}

/// Validate and upsert a platform configuration override.
#[utoipa::path(
    put,
    path = "/config/platforms/{platform}",
    tag = "configuration",
    params(("platform" = String, Path, description = "Platform identifier")),
    request_body = PlatformConfigRequest,
    security(("sessionCookie" = [])),
    responses(
        (status = 200, description = "Platform configuration saved", body = PlatformConfigResponse),
        (status = 400, description = "Invalid request", body = ProblemDetails),
        (status = 401, description = "Authentication required", body = ProblemDetails),
        (status = 403, description = "Administrator access required", body = ProblemDetails),
        (status = 500, description = "Internal server error", body = ProblemDetails)
    )
)]
pub async fn update_platform_config(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    ApiPath(platform): ApiPath<String>,
    ApiJson(request): ApiJson<PlatformConfigRequest>,
) -> Response {
    let platform = match parse_platform(&platform) {
        Ok(platform) => platform,
        Err(error) => return context.reject(error),
    };
    context.finish(
        state
            .configuration
            .upsert_platform_config(platform, request.config.into())
            .await
            .map(|config| Json(PlatformConfigResponse::from(config)).into_response())
            .map_err(ApiError::from),
    )
}

/// Delete a platform configuration override.
#[utoipa::path(
    delete,
    path = "/config/platforms/{platform}",
    tag = "configuration",
    params(("platform" = String, Path, description = "Platform identifier")),
    security(("sessionCookie" = [])),
    responses(
        (status = 204, description = "Platform configuration deleted"),
        (status = 400, description = "Invalid request", body = ProblemDetails),
        (status = 401, description = "Authentication required", body = ProblemDetails),
        (status = 403, description = "Administrator access required", body = ProblemDetails),
        (status = 404, description = "Platform configuration not found", body = ProblemDetails),
        (status = 500, description = "Internal server error", body = ProblemDetails)
    )
)]
pub async fn delete_platform_config(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    ApiPath(platform): ApiPath<String>,
) -> Response {
    let platform = match parse_platform(&platform) {
        Ok(platform) => platform,
        Err(error) => return context.reject(error),
    };
    match state.configuration.delete_platform_config(platform).await {
        Ok(true) => StatusCode::NO_CONTENT.into_response(),
        Ok(false) => context.reject(platform_config_not_found()),
        Err(error) => context.reject(ApiError::from(error)),
    }
}

/// Return one room configuration override.
#[utoipa::path(
    get,
    path = "/config/rooms/{roomId}",
    tag = "configuration",
    params(("roomId" = Uuid, Path, description = "Room identifier")),
    security(("sessionCookie" = [])),
    responses(
        (status = 200, description = "Room configuration override", body = RoomConfigResponse),
        (status = 400, description = "Invalid request", body = ProblemDetails),
        (status = 401, description = "Authentication required", body = ProblemDetails),
        (status = 403, description = "Administrator access required", body = ProblemDetails),
        (status = 404, description = "Room configuration not found", body = ProblemDetails),
        (status = 500, description = "Internal server error", body = ProblemDetails)
    )
)]
pub async fn get_room_config(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    ApiPath(room_id): ApiPath<Uuid>,
) -> Response {
    match state.configuration.get_room_config(room_id).await {
        Ok(Some(config)) => Json(RoomConfigResponse::from(config)).into_response(),
        Ok(None) => context.reject(room_config_not_found()),
        Err(error) => context.reject(ApiError::from(error)),
    }
}

/// Validate and upsert a room configuration override and template assignment.
#[utoipa::path(
    put,
    path = "/config/rooms/{roomId}",
    tag = "configuration",
    params(("roomId" = Uuid, Path, description = "Room identifier")),
    request_body = RoomConfigRequest,
    security(("sessionCookie" = [])),
    responses(
        (status = 200, description = "Room configuration saved", body = RoomConfigResponse),
        (status = 400, description = "Invalid request", body = ProblemDetails),
        (status = 401, description = "Authentication required", body = ProblemDetails),
        (status = 403, description = "Administrator access required", body = ProblemDetails),
        (status = 404, description = "Template not found", body = ProblemDetails),
        (status = 500, description = "Internal server error", body = ProblemDetails)
    )
)]
pub async fn update_room_config(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    ApiPath(room_id): ApiPath<Uuid>,
    ApiJson(request): ApiJson<RoomConfigRequest>,
) -> Response {
    context.finish(
        state
            .configuration
            .upsert_room_config(room_id, request.template_id, request.config.into())
            .await
            .map(|config| Json(RoomConfigResponse::from(config)).into_response())
            .map_err(ApiError::from),
    )
}

/// Delete a room configuration override.
#[utoipa::path(
    delete,
    path = "/config/rooms/{roomId}",
    tag = "configuration",
    params(("roomId" = Uuid, Path, description = "Room identifier")),
    security(("sessionCookie" = [])),
    responses(
        (status = 204, description = "Room configuration deleted"),
        (status = 400, description = "Invalid request", body = ProblemDetails),
        (status = 401, description = "Authentication required", body = ProblemDetails),
        (status = 403, description = "Administrator access required", body = ProblemDetails),
        (status = 404, description = "Room configuration not found", body = ProblemDetails),
        (status = 500, description = "Internal server error", body = ProblemDetails)
    )
)]
pub async fn delete_room_config(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    ApiPath(room_id): ApiPath<Uuid>,
) -> Response {
    match state.configuration.delete_room_config(room_id).await {
        Ok(true) => StatusCode::NO_CONTENT.into_response(),
        Ok(false) => context.reject(room_config_not_found()),
        Err(error) => context.reject(ApiError::from(error)),
    }
}

/// List recording schedules.
#[utoipa::path(
    get,
    path = "/config/schedules",
    tag = "configuration",
    params(ListRoomsQuery),
    security(("sessionCookie" = [])),
    responses(
        (status = 200, description = "A page of recording schedules", body = RecordingScheduleListResponse),
        (status = 400, description = "Invalid request", body = ProblemDetails),
        (status = 401, description = "Authentication required", body = ProblemDetails),
        (status = 403, description = "Administrator access required", body = ProblemDetails),
        (status = 500, description = "Internal server error", body = ProblemDetails)
    )
)]
pub async fn list_schedules(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    ApiQuery(query): ApiQuery<ListRoomsQuery>,
) -> Response {
    let schedules = match state.configuration.list_schedules().await {
        Ok(schedules) => schedules,
        Err(error) => return context.reject(ApiError::from(error)),
    };
    let (items, total, page, size) = match paginate(schedules, &query) {
        Ok(page) => page,
        Err(error) => return context.reject(error),
    };
    Json(RecordingScheduleListResponse {
        items: items
            .into_iter()
            .map(RecordingScheduleResponse::from)
            .collect(),
        total,
        page,
        size,
    })
    .into_response()
}

/// Create a recording schedule.
#[utoipa::path(
    post,
    path = "/config/schedules",
    tag = "configuration",
    request_body = RecordingScheduleRequest,
    security(("sessionCookie" = [])),
    responses(
        (status = 201, description = "Schedule created", body = RecordingScheduleResponse),
        (status = 400, description = "Invalid request", body = ProblemDetails),
        (status = 401, description = "Authentication required", body = ProblemDetails),
        (status = 403, description = "Administrator access required", body = ProblemDetails),
        (status = 500, description = "Internal server error", body = ProblemDetails)
    )
)]
pub async fn create_schedule(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    ApiJson(request): ApiJson<RecordingScheduleRequest>,
) -> Response {
    let input = match request.into_input() {
        Ok(input) => input,
        Err(detail) => return context.reject(invalid_configuration(detail)),
    };
    let schedule = match state.configuration.create_schedule(input).await {
        Ok(schedule) => schedule,
        Err(error) => return context.reject(ApiError::from(error)),
    };
    let location = format!("{API_PREFIX}/config/schedules/{}", schedule.id);
    let mut response = (
        StatusCode::CREATED,
        Json(RecordingScheduleResponse::from(schedule)),
    )
        .into_response();
    response.headers_mut().insert(
        LOCATION,
        HeaderValue::from_str(&location).expect("schedule location is a valid header value"),
    );
    response
}

/// Return one recording schedule.
#[utoipa::path(
    get,
    path = "/config/schedules/{id}",
    tag = "configuration",
    params(("id" = Uuid, Path, description = "Schedule identifier")),
    security(("sessionCookie" = [])),
    responses(
        (status = 200, description = "A recording schedule", body = RecordingScheduleResponse),
        (status = 400, description = "Invalid request", body = ProblemDetails),
        (status = 401, description = "Authentication required", body = ProblemDetails),
        (status = 403, description = "Administrator access required", body = ProblemDetails),
        (status = 404, description = "Schedule not found", body = ProblemDetails),
        (status = 500, description = "Internal server error", body = ProblemDetails)
    )
)]
pub async fn get_schedule(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    ApiPath(id): ApiPath<Uuid>,
) -> Response {
    context.finish(
        state
            .configuration
            .get_schedule(id)
            .await
            .map(|schedule| Json(RecordingScheduleResponse::from(schedule)).into_response())
            .map_err(ApiError::from),
    )
}

/// Update a recording schedule.
#[utoipa::path(
    put,
    path = "/config/schedules/{id}",
    tag = "configuration",
    params(("id" = Uuid, Path, description = "Schedule identifier")),
    request_body = RecordingScheduleRequest,
    security(("sessionCookie" = [])),
    responses(
        (status = 200, description = "Schedule updated", body = RecordingScheduleResponse),
        (status = 400, description = "Invalid request", body = ProblemDetails),
        (status = 401, description = "Authentication required", body = ProblemDetails),
        (status = 403, description = "Administrator access required", body = ProblemDetails),
        (status = 404, description = "Schedule not found", body = ProblemDetails),
        (status = 500, description = "Internal server error", body = ProblemDetails)
    )
)]
pub async fn update_schedule(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(request): ApiJson<RecordingScheduleRequest>,
) -> Response {
    let input = match request.into_input() {
        Ok(input) => input,
        Err(detail) => return context.reject(invalid_configuration(detail)),
    };
    context.finish(
        state
            .configuration
            .update_schedule(id, input)
            .await
            .map(|schedule| Json(RecordingScheduleResponse::from(schedule)).into_response())
            .map_err(ApiError::from),
    )
}

/// Delete a recording schedule.
#[utoipa::path(
    delete,
    path = "/config/schedules/{id}",
    tag = "configuration",
    params(("id" = Uuid, Path, description = "Schedule identifier")),
    security(("sessionCookie" = [])),
    responses(
        (status = 204, description = "Schedule deleted"),
        (status = 400, description = "Invalid request", body = ProblemDetails),
        (status = 401, description = "Authentication required", body = ProblemDetails),
        (status = 403, description = "Administrator access required", body = ProblemDetails),
        (status = 404, description = "Schedule not found", body = ProblemDetails),
        (status = 500, description = "Internal server error", body = ProblemDetails)
    )
)]
pub async fn delete_schedule(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    ApiPath(id): ApiPath<Uuid>,
) -> Response {
    match state.configuration.delete_schedule(id).await {
        Ok(true) => StatusCode::NO_CONTENT.into_response(),
        Ok(false) => context.reject(schedule_not_found()),
        Err(error) => context.reject(ApiError::from(error)),
    }
}

/// List saved proxies.
#[utoipa::path(
    get,
    path = "/config/proxies",
    tag = "configuration",
    params(ListRoomsQuery),
    security(("sessionCookie" = [])),
    responses(
        (status = 200, description = "A page of saved proxies", body = SavedProxyListResponse),
        (status = 400, description = "Invalid request", body = ProblemDetails),
        (status = 401, description = "Authentication required", body = ProblemDetails),
        (status = 403, description = "Administrator access required", body = ProblemDetails),
        (status = 500, description = "Internal server error", body = ProblemDetails)
    )
)]
pub async fn list_proxies(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    ApiQuery(query): ApiQuery<ListRoomsQuery>,
) -> Response {
    let proxies = match state.configuration.list_proxies().await {
        Ok(proxies) => proxies,
        Err(error) => return context.reject(ApiError::from(error)),
    };
    let (items, total, page, size) = match paginate(proxies, &query) {
        Ok(page) => page,
        Err(error) => return context.reject(error),
    };
    Json(SavedProxyListResponse {
        items: items.into_iter().map(SavedProxyResponse::from).collect(),
        total,
        page,
        size,
    })
    .into_response()
}

/// Create a saved proxy.
#[utoipa::path(
    post,
    path = "/config/proxies",
    tag = "configuration",
    request_body = SavedProxyRequest,
    security(("sessionCookie" = [])),
    responses(
        (status = 201, description = "Proxy created", body = SavedProxyResponse),
        (status = 400, description = "Invalid request", body = ProblemDetails),
        (status = 401, description = "Authentication required", body = ProblemDetails),
        (status = 403, description = "Administrator access required", body = ProblemDetails),
        (status = 409, description = "Proxy name already exists", body = ProblemDetails),
        (status = 500, description = "Internal server error", body = ProblemDetails)
    )
)]
pub async fn create_proxy(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    ApiJson(request): ApiJson<SavedProxyRequest>,
) -> Response {
    let proxy = match state.configuration.create_proxy(request.into_input()).await {
        Ok(proxy) => proxy,
        Err(error) => return context.reject(ApiError::from(error)),
    };
    let location = format!("{API_PREFIX}/config/proxies/{}", proxy.id);
    let mut response = (StatusCode::CREATED, Json(SavedProxyResponse::from(proxy))).into_response();
    response.headers_mut().insert(
        LOCATION,
        HeaderValue::from_str(&location).expect("proxy location is a valid header value"),
    );
    response
}

/// Return one saved proxy.
#[utoipa::path(
    get,
    path = "/config/proxies/{id}",
    tag = "configuration",
    params(("id" = Uuid, Path, description = "Proxy identifier")),
    security(("sessionCookie" = [])),
    responses(
        (status = 200, description = "A saved proxy", body = SavedProxyResponse),
        (status = 400, description = "Invalid request", body = ProblemDetails),
        (status = 401, description = "Authentication required", body = ProblemDetails),
        (status = 403, description = "Administrator access required", body = ProblemDetails),
        (status = 404, description = "Proxy not found", body = ProblemDetails),
        (status = 500, description = "Internal server error", body = ProblemDetails)
    )
)]
pub async fn get_proxy(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    ApiPath(id): ApiPath<Uuid>,
) -> Response {
    context.finish(
        state
            .configuration
            .get_proxy(id)
            .await
            .map(|proxy| Json(SavedProxyResponse::from(proxy)).into_response())
            .map_err(ApiError::from),
    )
}

/// Update a saved proxy.
#[utoipa::path(
    put,
    path = "/config/proxies/{id}",
    tag = "configuration",
    params(("id" = Uuid, Path, description = "Proxy identifier")),
    request_body = SavedProxyRequest,
    security(("sessionCookie" = [])),
    responses(
        (status = 200, description = "Proxy updated", body = SavedProxyResponse),
        (status = 400, description = "Invalid request", body = ProblemDetails),
        (status = 401, description = "Authentication required", body = ProblemDetails),
        (status = 403, description = "Administrator access required", body = ProblemDetails),
        (status = 404, description = "Proxy not found", body = ProblemDetails),
        (status = 409, description = "Proxy name already exists", body = ProblemDetails),
        (status = 500, description = "Internal server error", body = ProblemDetails)
    )
)]
pub async fn update_proxy(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(request): ApiJson<SavedProxyRequest>,
) -> Response {
    context.finish(
        state
            .configuration
            .update_proxy(id, request.into_input())
            .await
            .map(|proxy| Json(SavedProxyResponse::from(proxy)).into_response())
            .map_err(ApiError::from),
    )
}

/// Delete a saved proxy.
#[utoipa::path(
    delete,
    path = "/config/proxies/{id}",
    tag = "configuration",
    params(("id" = Uuid, Path, description = "Proxy identifier")),
    security(("sessionCookie" = [])),
    responses(
        (status = 204, description = "Proxy deleted"),
        (status = 400, description = "Invalid request", body = ProblemDetails),
        (status = 401, description = "Authentication required", body = ProblemDetails),
        (status = 403, description = "Administrator access required", body = ProblemDetails),
        (status = 404, description = "Proxy not found", body = ProblemDetails),
        (status = 500, description = "Internal server error", body = ProblemDetails)
    )
)]
pub async fn delete_proxy(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    ApiPath(id): ApiPath<Uuid>,
) -> Response {
    match state.configuration.delete_proxy(id).await {
        Ok(true) => StatusCode::NO_CONTENT.into_response(),
        Ok(false) => context.reject(proxy_not_found()),
        Err(error) => context.reject(ApiError::from(error)),
    }
}

/// List platform accounts.
#[utoipa::path(
    get,
    path = "/config/accounts",
    tag = "configuration",
    params(ListRoomsQuery),
    security(("sessionCookie" = [])),
    responses(
        (status = 200, description = "A page of platform accounts", body = PlatformAccountListResponse),
        (status = 400, description = "Invalid request", body = ProblemDetails),
        (status = 401, description = "Authentication required", body = ProblemDetails),
        (status = 403, description = "Administrator access required", body = ProblemDetails),
        (status = 500, description = "Internal server error", body = ProblemDetails)
    )
)]
pub async fn list_accounts(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    ApiQuery(query): ApiQuery<ListRoomsQuery>,
) -> Response {
    let accounts = match state.configuration.list_accounts().await {
        Ok(accounts) => accounts,
        Err(error) => return context.reject(ApiError::from(error)),
    };
    let (items, total, page, size) = match paginate(accounts, &query) {
        Ok(page) => page,
        Err(error) => return context.reject(error),
    };
    Json(PlatformAccountListResponse {
        items: items
            .into_iter()
            .map(PlatformAccountResponse::from)
            .collect(),
        total,
        page,
        size,
    })
    .into_response()
}

/// Create a platform account.
#[utoipa::path(
    post,
    path = "/config/accounts",
    tag = "configuration",
    request_body = PlatformAccountRequest,
    security(("sessionCookie" = [])),
    responses(
        (status = 201, description = "Account created", body = PlatformAccountResponse),
        (status = 400, description = "Invalid request", body = ProblemDetails),
        (status = 401, description = "Authentication required", body = ProblemDetails),
        (status = 403, description = "Administrator access required", body = ProblemDetails),
        (status = 500, description = "Internal server error", body = ProblemDetails)
    )
)]
pub async fn create_account(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    ApiJson(request): ApiJson<PlatformAccountRequest>,
) -> Response {
    let input = match request.into_input() {
        Ok(input) => input,
        Err(detail) => return context.reject(invalid_configuration(detail)),
    };
    let account = match state.configuration.create_account(input).await {
        Ok(account) => account,
        Err(error) => return context.reject(ApiError::from(error)),
    };
    let location = format!("{API_PREFIX}/config/accounts/{}", account.id);
    let mut response = (
        StatusCode::CREATED,
        Json(PlatformAccountResponse::from(account)),
    )
        .into_response();
    response.headers_mut().insert(
        LOCATION,
        HeaderValue::from_str(&location).expect("account location is a valid header value"),
    );
    response
}

/// Return one platform account.
#[utoipa::path(
    get,
    path = "/config/accounts/{id}",
    tag = "configuration",
    params(("id" = Uuid, Path, description = "Account identifier")),
    security(("sessionCookie" = [])),
    responses(
        (status = 200, description = "A platform account", body = PlatformAccountResponse),
        (status = 400, description = "Invalid request", body = ProblemDetails),
        (status = 401, description = "Authentication required", body = ProblemDetails),
        (status = 403, description = "Administrator access required", body = ProblemDetails),
        (status = 404, description = "Account not found", body = ProblemDetails),
        (status = 500, description = "Internal server error", body = ProblemDetails)
    )
)]
pub async fn get_account(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    ApiPath(id): ApiPath<Uuid>,
) -> Response {
    context.finish(
        state
            .configuration
            .get_account(id)
            .await
            .map(|account| Json(PlatformAccountResponse::from(account)).into_response())
            .map_err(ApiError::from),
    )
}

/// Update a platform account.
#[utoipa::path(
    put,
    path = "/config/accounts/{id}",
    tag = "configuration",
    params(("id" = Uuid, Path, description = "Account identifier")),
    request_body = PlatformAccountRequest,
    security(("sessionCookie" = [])),
    responses(
        (status = 200, description = "Account updated", body = PlatformAccountResponse),
        (status = 400, description = "Invalid request", body = ProblemDetails),
        (status = 401, description = "Authentication required", body = ProblemDetails),
        (status = 403, description = "Administrator access required", body = ProblemDetails),
        (status = 404, description = "Account not found", body = ProblemDetails),
        (status = 500, description = "Internal server error", body = ProblemDetails)
    )
)]
pub async fn update_account(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(request): ApiJson<PlatformAccountRequest>,
) -> Response {
    let input = match request.into_input() {
        Ok(input) => input,
        Err(detail) => return context.reject(invalid_configuration(detail)),
    };
    context.finish(
        state
            .configuration
            .update_account(id, input)
            .await
            .map(|account| Json(PlatformAccountResponse::from(account)).into_response())
            .map_err(ApiError::from),
    )
}

/// Delete a platform account.
#[utoipa::path(
    delete,
    path = "/config/accounts/{id}",
    tag = "configuration",
    params(("id" = Uuid, Path, description = "Account identifier")),
    security(("sessionCookie" = [])),
    responses(
        (status = 204, description = "Account deleted"),
        (status = 400, description = "Invalid request", body = ProblemDetails),
        (status = 401, description = "Authentication required", body = ProblemDetails),
        (status = 403, description = "Administrator access required", body = ProblemDetails),
        (status = 404, description = "Account not found", body = ProblemDetails),
        (status = 500, description = "Internal server error", body = ProblemDetails)
    )
)]
pub async fn delete_account(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    ApiPath(id): ApiPath<Uuid>,
) -> Response {
    match state.configuration.delete_account(id).await {
        Ok(true) => StatusCode::NO_CONTENT.into_response(),
        Ok(false) => context.reject(account_not_found()),
        Err(error) => context.reject(ApiError::from(error)),
    }
}

/// Resolve the effective configuration for a room or platform scope.
#[utoipa::path(
    get,
    path = "/config/effective",
    tag = "configuration",
    params(EffectiveConfigQuery),
    security(("sessionCookie" = [])),
    responses(
        (status = 200, description = "Resolved effective configuration", body = EffectiveConfigResponse),
        (status = 400, description = "Invalid request", body = ProblemDetails),
        (status = 401, description = "Authentication required", body = ProblemDetails),
        (status = 403, description = "Administrator access required", body = ProblemDetails),
        (status = 404, description = "Template not found", body = ProblemDetails),
        (status = 500, description = "Internal server error", body = ProblemDetails)
    )
)]
pub async fn get_effective_config(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    ApiQuery(query): ApiQuery<EffectiveConfigQuery>,
) -> Response {
    let platform = match query.platform {
        Some(value) => match parse_platform(&value) {
            Ok(platform) => platform,
            Err(error) => return context.reject(error),
        },
        None => Platform::Douyin,
    };
    let global = match state.configuration.get_global_config().await {
        Ok(global) => global.config,
        Err(error) => return context.reject(ApiError::from(error)),
    };
    let platform_config = match state.configuration.get_platform_config(platform).await {
        Ok(config) => config.map(|config| config.config),
        Err(error) => return context.reject(ApiError::from(error)),
    };
    let room_config = match query.room_id {
        Some(room_id) => match state.configuration.get_room_config(room_id).await {
            Ok(config) => config,
            Err(error) => return context.reject(ApiError::from(error)),
        },
        None => None,
    };
    let room_template_id = room_config.as_ref().and_then(|config| config.template_id);
    let room_patch = room_config.map(|config| config.config);
    let template_id = query.template_id.or(room_template_id);
    let template_config = match template_id {
        Some(template_id) => {
            let template = match state.configuration.get_template(template_id).await {
                Ok(template) => template,
                Err(error) => return context.reject(ApiError::from(error)),
            };
            if let Some(template_platform) = template.platform
                && template_platform != platform
            {
                return context.reject(ApiError::from(
                    ConfigurationServiceError::TemplatePlatformMismatch {
                        template_id,
                        template_platform,
                        platform,
                    },
                ));
            }
            Some(template.config)
        }
        None => None,
    };
    match EffectiveConfig::resolve_for_room(
        &global,
        platform_config.as_ref(),
        template_config.as_ref(),
        room_patch.as_ref(),
        template_id,
    ) {
        Ok(effective) => Json(EffectiveConfigResponse::from(effective)).into_response(),
        Err(error) => context.reject(ApiError::from(ConfigurationServiceError::Validation(error))),
    }
}
