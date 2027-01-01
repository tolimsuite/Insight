//! HTTP handlers for engine configuration profiles and direct downloads.

use std::collections::BTreeMap;

use axum::Json;
use axum::extract::{Extension, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use insight_application::engine::{
    DirectDownloadError, DirectDownloadService, EngineConfigServiceError,
};
use insight_application::targets::{DEFAULT_PAGE_SIZE, PageRequest, RoomServiceError};
use insight_domain::engine::{
    DirectDownloadJob, DirectDownloadRequest, EngineConfig, EngineConfigRecord, EngineKind,
    EngineQuery, EngineScope, Protocol,
};

use crate::http::dto::{ListRoomsQuery, ProblemDetails};
use crate::http::error::{ApiError, RequestContext};
use crate::http::extract::{ApiJson, ApiPath, ApiQuery};
use crate::http::state::AppState;

/// One persisted engine configuration profile.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct EngineConfigResponse {
    /// Profile identifier.
    pub id: Uuid,
    /// Profile name.
    pub name: String,
    /// Scope kind: global, direct_download, platform, room, template.
    pub scope_kind: String,
    /// Scope reference (platform id, room id, or template id).
    pub scope_ref: String,
    /// Validated engine configuration.
    #[schema(value_type = Object)]
    pub config: Value,
    /// Creation timestamp.
    pub created_at: DateTime<Utc>,
    /// Last update timestamp.
    pub updated_at: DateTime<Utc>,
}

impl EngineConfigResponse {
    fn from_record(record: EngineConfigRecord) -> Result<Self, ApiError> {
        let config = serde_json::to_value(&record.config).map_err(ApiError::internal)?;
        Ok(Self {
            id: record.id,
            name: record.name,
            scope_kind: record.scope.scope_kind().to_string(),
            scope_ref: record.scope.scope_ref(),
            config,
            created_at: record.created_at,
            updated_at: record.updated_at,
        })
    }
}

/// A page of engine configuration profiles.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct EngineConfigListResponse {
    /// Profiles on this page.
    pub items: Vec<EngineConfigResponse>,
    /// Whether more profiles exist.
    pub has_more: bool,
    /// One-based page number.
    pub page: u32,
    /// Page size.
    pub size: u32,
}

/// Request body to create or update an engine configuration profile.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct EngineConfigRequest {
    /// Profile name.
    pub name: String,
    /// Scope kind: global, direct_download, platform, room, template.
    pub scope_kind: String,
    /// Scope reference (platform id, room id, or template id).
    #[serde(default)]
    pub scope_ref: Option<String>,
    /// Engine configuration object.
    #[schema(value_type = Object)]
    pub config: Value,
}

impl EngineConfigRequest {
    fn into_parts(self) -> Result<(String, EngineScope, EngineConfig), ApiError> {
        let scope_ref = self.scope_ref.unwrap_or_default();
        let scope = parse_scope(&self.scope_kind, &scope_ref)
            .map_err(|detail| ApiError::bad_request("INVALID_ENGINE_SCOPE", detail))?;
        let config: EngineConfig = serde_json::from_value(self.config)
            .map_err(|error| ApiError::bad_request("INVALID_ENGINE_CONFIG", error.to_string()))?;
        config
            .validate()
            .map_err(|error| ApiError::bad_request("INVALID_ENGINE_CONFIG", error.to_string()))?;
        Ok((self.name, scope, config))
    }
}

fn parse_scope(kind: &str, reference: &str) -> Result<EngineScope, String> {
    match kind.trim().to_ascii_lowercase().as_str() {
        "global" => Ok(EngineScope::Global),
        "direct_download" | "direct-download" => Ok(EngineScope::DirectDownload),
        "platform" => {
            if reference.trim().is_empty() {
                Err("platform scope requires a platform identifier".to_string())
            } else {
                Ok(EngineScope::Platform(reference.trim().to_string()))
            }
        }
        "template" => {
            if reference.trim().is_empty() {
                Err("template scope requires a template identifier".to_string())
            } else {
                Ok(EngineScope::Template(reference.trim().to_string()))
            }
        }
        "room" => Uuid::parse_str(reference.trim())
            .map(EngineScope::Room)
            .map_err(|_| "room scope requires a room UUID".to_string()),
        other => Err(format!("unknown engine scope kind: {other}")),
    }
}

/// Resolve the effective engine configuration for optional scope inputs.
#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
#[serde(rename_all = "camelCase")]
pub struct EngineResolveQuery {
    /// Platform identifier.
    pub platform: Option<String>,
    /// Room identifier.
    pub room_id: Option<Uuid>,
    /// Template identifier.
    pub template: Option<String>,
    /// Whether this is a direct download.
    pub direct_download: Option<bool>,
}

/// Resolved engine configuration response.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ResolvedEngineConfigResponse {
    /// Resolved configuration.
    #[schema(value_type = Object)]
    pub config: Value,
}

/// List engine configuration profiles.
#[utoipa::path(
    get,
    path = "/engines/configs",
    tag = "engines",
    params(ListRoomsQuery),
    security(("sessionCookie" = [])),
    responses(
        (status = 200, description = "A page of engine configuration profiles", body = EngineConfigListResponse),
        (status = 400, description = "Invalid request", body = ProblemDetails),
        (status = 401, description = "Authentication required", body = ProblemDetails),
        (status = 403, description = "Administrator access required", body = ProblemDetails),
        (status = 500, description = "Internal server error", body = ProblemDetails)
    )
)]
pub async fn list_engine_configs(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    ApiQuery(query): ApiQuery<ListRoomsQuery>,
) -> Response {
    let page = match PageRequest::new(
        query.page.unwrap_or(1),
        query.size.unwrap_or(DEFAULT_PAGE_SIZE),
    ) {
        Ok(page) => page,
        Err(error) => return context.reject(ApiError::from(RoomServiceError::Invalid(error))),
    };
    let limit = page.size().saturating_add(1);
    let mut records = match state.engine_configs.list(limit, page.offset()).await {
        Ok(records) => records,
        Err(error) => return context.reject(ApiError::from(error)),
    };
    let has_more = records.len() > page.size() as usize;
    records.truncate(page.size() as usize);
    let items = match records
        .into_iter()
        .map(EngineConfigResponse::from_record)
        .collect()
    {
        Ok(items) => items,
        Err(error) => return context.reject(error),
    };
    Json(EngineConfigListResponse {
        items,
        has_more,
        page: page.page(),
        size: page.size(),
    })
    .into_response()
}

/// Create an engine configuration profile.
#[utoipa::path(
    post,
    path = "/engines/configs",
    tag = "engines",
    request_body = EngineConfigRequest,
    security(("sessionCookie" = [])),
    responses(
        (status = 201, description = "Profile created", body = EngineConfigResponse),
        (status = 400, description = "Invalid request", body = ProblemDetails),
        (status = 401, description = "Authentication required", body = ProblemDetails),
        (status = 403, description = "Administrator access required", body = ProblemDetails),
        (status = 409, description = "Scope already configured", body = ProblemDetails),
        (status = 500, description = "Internal server error", body = ProblemDetails)
    )
)]
pub async fn create_engine_config(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    ApiJson(request): ApiJson<EngineConfigRequest>,
) -> Response {
    let (name, scope, config) = match request.into_parts() {
        Ok(parts) => parts,
        Err(error) => return context.reject(error),
    };
    let record = match state
        .engine_configs
        .create(name, scope, config, Utc::now())
        .await
    {
        Ok(record) => record,
        Err(error) => return context.reject(ApiError::from(error)),
    };
    match EngineConfigResponse::from_record(record) {
        Ok(response) => (StatusCode::CREATED, Json(response)).into_response(),
        Err(error) => context.reject(error),
    }
}

/// Return one engine configuration profile.
#[utoipa::path(
    get,
    path = "/engines/configs/{id}",
    tag = "engines",
    params(("id" = Uuid, Path, description = "Profile identifier")),
    security(("sessionCookie" = [])),
    responses(
        (status = 200, description = "Engine configuration profile", body = EngineConfigResponse),
        (status = 401, description = "Authentication required", body = ProblemDetails),
        (status = 403, description = "Administrator access required", body = ProblemDetails),
        (status = 404, description = "Profile not found", body = ProblemDetails),
        (status = 500, description = "Internal server error", body = ProblemDetails)
    )
)]
pub async fn get_engine_config(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    ApiPath(id): ApiPath<Uuid>,
) -> Response {
    let record = match state.engine_configs.get(id).await {
        Ok(Some(record)) => record,
        Ok(None) => return context.reject(ApiError::from(EngineConfigServiceError::NotFound)),
        Err(error) => return context.reject(ApiError::from(error)),
    };
    match EngineConfigResponse::from_record(record) {
        Ok(response) => Json(response).into_response(),
        Err(error) => context.reject(error),
    }
}

/// Update an engine configuration profile.
#[utoipa::path(
    put,
    path = "/engines/configs/{id}",
    tag = "engines",
    params(("id" = Uuid, Path, description = "Profile identifier")),
    request_body = EngineConfigRequest,
    security(("sessionCookie" = [])),
    responses(
        (status = 200, description = "Profile updated", body = EngineConfigResponse),
        (status = 400, description = "Invalid request", body = ProblemDetails),
        (status = 401, description = "Authentication required", body = ProblemDetails),
        (status = 403, description = "Administrator access required", body = ProblemDetails),
        (status = 404, description = "Profile not found", body = ProblemDetails),
        (status = 500, description = "Internal server error", body = ProblemDetails)
    )
)]
pub async fn update_engine_config(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(request): ApiJson<EngineConfigRequest>,
) -> Response {
    let (name, scope, config) = match request.into_parts() {
        Ok(parts) => parts,
        Err(error) => return context.reject(error),
    };
    let record = match state
        .engine_configs
        .update(id, name, scope, config, Utc::now())
        .await
    {
        Ok(record) => record,
        Err(error) => return context.reject(ApiError::from(error)),
    };
    match EngineConfigResponse::from_record(record) {
        Ok(response) => Json(response).into_response(),
        Err(error) => context.reject(error),
    }
}

/// Delete an engine configuration profile.
#[utoipa::path(
    delete,
    path = "/engines/configs/{id}",
    tag = "engines",
    params(("id" = Uuid, Path, description = "Profile identifier")),
    security(("sessionCookie" = [])),
    responses(
        (status = 204, description = "Profile deleted"),
        (status = 401, description = "Authentication required", body = ProblemDetails),
        (status = 403, description = "Administrator access required", body = ProblemDetails),
        (status = 404, description = "Profile not found", body = ProblemDetails),
        (status = 500, description = "Internal server error", body = ProblemDetails)
    )
)]
pub async fn delete_engine_config(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    ApiPath(id): ApiPath<Uuid>,
) -> Response {
    match state.engine_configs.delete(id).await {
        Ok(true) => StatusCode::NO_CONTENT.into_response(),
        Ok(false) => context.reject(ApiError::from(EngineConfigServiceError::NotFound)),
        Err(error) => context.reject(ApiError::from(error)),
    }
}

/// Resolve the effective engine configuration for optional scope inputs.
#[utoipa::path(
    get,
    path = "/engines/resolve",
    tag = "engines",
    params(EngineResolveQuery),
    security(("sessionCookie" = [])),
    responses(
        (status = 200, description = "Resolved engine configuration", body = ResolvedEngineConfigResponse),
        (status = 400, description = "Invalid request", body = ProblemDetails),
        (status = 401, description = "Authentication required", body = ProblemDetails),
        (status = 403, description = "Administrator access required", body = ProblemDetails),
        (status = 500, description = "Internal server error", body = ProblemDetails)
    )
)]
pub async fn resolve_engine_config(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    ApiQuery(query): ApiQuery<EngineResolveQuery>,
) -> Response {
    let query = EngineQuery {
        platform: query.platform,
        room_id: query.room_id,
        template: query.template,
        direct_download: query.direct_download.unwrap_or(false),
    };
    match state.engine_configs.resolve(&query).await {
        Ok(config) => match serde_json::to_value(&config) {
            Ok(value) => Json(ResolvedEngineConfigResponse { config: value }).into_response(),
            Err(error) => context.reject(ApiError::internal(error)),
        },
        Err(error) => context.reject(ApiError::from(error)),
    }
}

/// Request body for enqueueing a direct download.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct DirectDownloadCreateRequest {
    /// Media URL.
    pub url: String,
    /// Protocol selection: auto, hls, flv, or dash.
    #[serde(default)]
    pub protocol: Option<String>,
    /// Engine selection: mesio or ffmpeg.
    #[serde(default)]
    pub engine: Option<String>,
    /// Optional inline engine configuration override.
    #[serde(default)]
    #[schema(value_type = Option<Object>)]
    pub engine_config: Option<Value>,
    /// Alternate CDN URLs.
    #[serde(default)]
    pub alternate_urls: Vec<String>,
    /// Fallback URL for expired/refused URLs.
    #[serde(default)]
    pub refresh_url: Option<String>,
    /// Streamer name for output template.
    #[serde(default)]
    pub streamer: Option<String>,
    /// Stream title for output template.
    #[serde(default)]
    pub title: Option<String>,
    /// Platform label for output template.
    #[serde(default)]
    pub platform: Option<String>,
    /// Template identifier.
    #[serde(default)]
    pub template: Option<String>,
    /// Output path template override.
    #[serde(default)]
    pub output_template: Option<String>,
    /// Extra request headers.
    #[serde(default)]
    pub headers: BTreeMap<String, String>,
    /// Cookie header override.
    #[serde(default)]
    pub cookies: Option<String>,
    /// Proxy URL override.
    #[serde(default)]
    pub proxy: Option<String>,
    /// Raw mode override.
    #[serde(default)]
    pub raw_mode: Option<bool>,
    /// Known URL expiry time.
    #[serde(default)]
    pub expires_at: Option<DateTime<Utc>>,
    /// Maximum retry attempts.
    #[serde(default)]
    pub max_retries: Option<u32>,
}

impl DirectDownloadCreateRequest {
    fn into_request(self) -> Result<DirectDownloadRequest, ApiError> {
        let protocol = match self.protocol.as_deref() {
            Some(value) => value
                .parse::<Protocol>()
                .map_err(|error| ApiError::bad_request("INVALID_PROTOCOL", error.to_string()))?,
            None => Protocol::Auto,
        };
        let engine = match self.engine.as_deref() {
            Some(value) => Some(
                value
                    .parse::<EngineKind>()
                    .map_err(|error| ApiError::bad_request("INVALID_ENGINE", error.to_string()))?,
            ),
            None => None,
        };
        let engine_config = match self.engine_config {
            Some(value) => Some(serde_json::from_value::<EngineConfig>(value).map_err(
                |error| ApiError::bad_request("INVALID_ENGINE_CONFIG", error.to_string()),
            )?),
            None => None,
        };
        Ok(DirectDownloadRequest {
            url: self.url,
            protocol,
            engine,
            engine_config,
            alternate_urls: self.alternate_urls,
            refresh_url: self.refresh_url,
            streamer: self.streamer,
            title: self.title,
            platform: self.platform,
            template: self.template,
            output_template: self.output_template,
            headers: self.headers,
            cookies: self.cookies,
            proxy: self.proxy,
            raw_mode: self.raw_mode,
            expires_at: self.expires_at,
            max_retries: self.max_retries.unwrap_or(2),
            ..DirectDownloadRequest::default()
        })
    }
}

/// A direct download job representation.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct DirectDownloadJobResponse {
    /// Job identifier.
    pub id: Uuid,
    /// Original request.
    #[schema(value_type = Object)]
    pub request: Value,
    /// Current status.
    pub status: String,
    /// Resolved protocol.
    pub resolved_protocol: Option<String>,
    /// Selected engine.
    pub engine: Option<String>,
    /// Progress snapshot.
    #[schema(value_type = Object)]
    pub progress: Value,
    /// Relative output path.
    pub output_path: Option<String>,
    /// Attempt count.
    pub attempts: u32,
    /// Stable error code.
    pub error_code: Option<String>,
    /// Failure summary.
    pub error: Option<String>,
    /// Creation time.
    pub created_at: DateTime<Utc>,
    /// Start time.
    pub started_at: Option<DateTime<Utc>>,
    /// Finish time.
    pub finished_at: Option<DateTime<Utc>>,
    /// Last update time.
    pub updated_at: DateTime<Utc>,
}

impl DirectDownloadJobResponse {
    fn from_job(job: DirectDownloadJob) -> Result<Self, ApiError> {
        let request = serde_json::to_value(&job.request).map_err(ApiError::internal)?;
        let progress = serde_json::to_value(&job.progress).map_err(ApiError::internal)?;
        Ok(Self {
            id: job.id,
            request,
            status: job.status.as_str().to_string(),
            resolved_protocol: job
                .resolved_protocol
                .map(|value| value.as_str().to_string()),
            engine: job.engine.map(|value| value.as_str().to_string()),
            progress,
            output_path: job.output_path,
            attempts: job.attempts,
            error_code: job.error_code,
            error: job.error,
            created_at: job.created_at,
            started_at: job.started_at,
            finished_at: job.finished_at,
            updated_at: job.updated_at,
        })
    }
}

/// A page of direct download jobs.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct DirectDownloadListResponse {
    /// Jobs on this page.
    pub items: Vec<DirectDownloadJobResponse>,
    /// Whether more jobs exist.
    pub has_more: bool,
    /// One-based page number.
    pub page: u32,
    /// Page size.
    pub size: u32,
}

fn page_offset(page: Option<u32>, size: Option<u32>) -> Result<(PageRequest, u64), ApiError> {
    let page = PageRequest::new(page.unwrap_or(1), size.unwrap_or(DEFAULT_PAGE_SIZE))
        .map_err(|error| ApiError::from(RoomServiceError::Invalid(error)))?;
    let offset = page.offset();
    Ok((page, offset))
}

/// List direct download jobs.
#[utoipa::path(
    get,
    path = "/direct-downloads",
    tag = "engines",
    params(ListRoomsQuery),
    security(("sessionCookie" = [])),
    responses(
        (status = 200, description = "A page of direct download jobs", body = DirectDownloadListResponse),
        (status = 400, description = "Invalid request", body = ProblemDetails),
        (status = 401, description = "Authentication required", body = ProblemDetails),
        (status = 403, description = "Administrator access required", body = ProblemDetails),
        (status = 500, description = "Internal server error", body = ProblemDetails)
    )
)]
pub async fn list_direct_downloads(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    ApiQuery(query): ApiQuery<ListRoomsQuery>,
) -> Response {
    let (page, offset) = match page_offset(query.page, query.size) {
        Ok(page) => page,
        Err(error) => return context.reject(error),
    };
    let limit = page.size().saturating_add(1);
    let mut jobs = match state.direct_downloads.list(limit, offset).await {
        Ok(jobs) => jobs,
        Err(error) => return context.reject(ApiError::from(error)),
    };
    let has_more = jobs.len() > page.size() as usize;
    jobs.truncate(page.size() as usize);
    let items = match jobs
        .into_iter()
        .map(DirectDownloadJobResponse::from_job)
        .collect()
    {
        Ok(items) => items,
        Err(error) => return context.reject(error),
    };
    Json(DirectDownloadListResponse {
        items,
        has_more,
        page: page.page(),
        size: page.size(),
    })
    .into_response()
}

/// Enqueue a direct download job.
#[utoipa::path(
    post,
    path = "/direct-downloads",
    tag = "engines",
    request_body = DirectDownloadCreateRequest,
    security(("sessionCookie" = [])),
    responses(
        (status = 201, description = "Download queued", body = DirectDownloadJobResponse),
        (status = 400, description = "Invalid request", body = ProblemDetails),
        (status = 401, description = "Authentication required", body = ProblemDetails),
        (status = 403, description = "Administrator access required", body = ProblemDetails),
        (status = 503, description = "Output root unavailable", body = ProblemDetails),
        (status = 500, description = "Internal server error", body = ProblemDetails)
    )
)]
pub async fn create_direct_download(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    ApiJson(request): ApiJson<DirectDownloadCreateRequest>,
) -> Response {
    let request = match request.into_request() {
        Ok(request) => request,
        Err(error) => return context.reject(error),
    };
    let job = match state.direct_downloads.enqueue(request).await {
        Ok(job) => job,
        Err(error) => return context.reject(ApiError::from(error)),
    };
    match DirectDownloadJobResponse::from_job(job) {
        Ok(response) => (StatusCode::CREATED, Json(response)).into_response(),
        Err(error) => context.reject(error),
    }
}

/// Return one direct download job.
#[utoipa::path(
    get,
    path = "/direct-downloads/{id}",
    tag = "engines",
    params(("id" = Uuid, Path, description = "Job identifier")),
    security(("sessionCookie" = [])),
    responses(
        (status = 200, description = "Direct download job", body = DirectDownloadJobResponse),
        (status = 401, description = "Authentication required", body = ProblemDetails),
        (status = 403, description = "Administrator access required", body = ProblemDetails),
        (status = 404, description = "Job not found", body = ProblemDetails),
        (status = 500, description = "Internal server error", body = ProblemDetails)
    )
)]
pub async fn get_direct_download(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    ApiPath(id): ApiPath<Uuid>,
) -> Response {
    let job = match state.direct_downloads.get(id).await {
        Ok(Some(job)) => job,
        Ok(None) => return context.reject(ApiError::from(DirectDownloadError::NotFound)),
        Err(error) => return context.reject(ApiError::from(error)),
    };
    match DirectDownloadJobResponse::from_job(job) {
        Ok(response) => Json(response).into_response(),
        Err(error) => context.reject(error),
    }
}

/// Cancel a direct download job.
#[utoipa::path(
    post,
    path = "/direct-downloads/{id}/cancel",
    tag = "engines",
    params(("id" = Uuid, Path, description = "Job identifier")),
    security(("sessionCookie" = [])),
    responses(
        (status = 200, description = "Direct download job", body = DirectDownloadJobResponse),
        (status = 401, description = "Authentication required", body = ProblemDetails),
        (status = 403, description = "Administrator access required", body = ProblemDetails),
        (status = 404, description = "Job not found", body = ProblemDetails),
        (status = 500, description = "Internal server error", body = ProblemDetails)
    )
)]
pub async fn cancel_direct_download(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    ApiPath(id): ApiPath<Uuid>,
) -> Response {
    let job = match state.direct_downloads.cancel(id).await {
        Ok(job) => job,
        Err(error) => return context.reject(ApiError::from(error)),
    };
    match DirectDownloadJobResponse::from_job(job) {
        Ok(response) => Json(response).into_response(),
        Err(error) => context.reject(error),
    }
}

/// Requeue a terminal direct download job.
#[utoipa::path(
    post,
    path = "/direct-downloads/{id}/retry",
    tag = "engines",
    params(("id" = Uuid, Path, description = "Job identifier")),
    security(("sessionCookie" = [])),
    responses(
        (status = 200, description = "Direct download job", body = DirectDownloadJobResponse),
        (status = 401, description = "Authentication required", body = ProblemDetails),
        (status = 403, description = "Administrator access required", body = ProblemDetails),
        (status = 404, description = "Job not found", body = ProblemDetails),
        (status = 500, description = "Internal server error", body = ProblemDetails)
    )
)]
pub async fn retry_direct_download(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    ApiPath(id): ApiPath<Uuid>,
) -> Response {
    let job = match state.direct_downloads.retry_job(id).await {
        Ok(job) => job,
        Err(error) => return context.reject(ApiError::from(error)),
    };
    match DirectDownloadJobResponse::from_job(job) {
        Ok(response) => Json(response).into_response(),
        Err(error) => context.reject(error),
    }
}

// Keep the service type imported for callers that share AppState construction.
#[allow(dead_code)]
fn _assert_direct_download_service_type(_: &DirectDownloadService) {}
