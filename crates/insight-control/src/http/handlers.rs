//! Request handlers that call application use cases.

use axum::Json;
use axum::body::{Body, Bytes};
use axum::extract::{Extension, State};
use axum::http::header::{
    ACCEPT_RANGES, CACHE_CONTROL, CONTENT_LENGTH, CONTENT_RANGE, CONTENT_TYPE, LOCATION, RANGE,
};
use axum::http::{HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Redirect, Response};
use chrono::Utc;
use tower_sessions::Session;
use uuid::Uuid;

use insight_application::analytics::{
    AnalysisBackfillRequest as AnalysisBackfillParams, VideoAnalysisError,
};
use insight_application::query::{MonitoringQueryError, RecordingQueryError};
use insight_application::targets::{DEFAULT_PAGE_SIZE, PageRequest, RoomServiceError};
use insight_domain::room::MonitorRoomUpdate;

use crate::auth::Audience;
use crate::http::dto::LiveStreamResponse;
use crate::http::dto::{
    AnalysisBackfillRequest, AnalysisBackfillResponse, AnalysisRunDetailResponse,
    AnalysisRunListResponse, AnalysisSummaryQuery, AnalysisSummaryResponse, CallbackQuery,
    CreateRoomRequest, CurrentMonitoringResponse, CurrentUserResponse, DanmakuHistoryQuery,
    DanmakuMessageListResponse, DeadLetterListResponse, DeadLetterQuery, DeadLetterResponse,
    HealthResponse, HostFaceProfileResponse, HostLiveAlertListResponse, HostLiveStatusResponse,
    InboxOperationsResponse, ListRoomsQuery, LiveSessionListResponse, LogoutResponse,
    ObjectStorageSettingsRequest, ObjectStorageSettingsResponse, OutboxOperationsResponse,
    ProblemDetails, RecordingRunListResponse, RecordingSegmentListResponse,
    RecordingSegmentResponse, ReplayDeadLettersRequest, ReplayDeadLettersResponse,
    RoomListResponse, RoomResponse, SnapshotListResponse, UpdateRoomRequest, ViewerHeatQuery,
    ViewerHeatResponse,
};
use crate::http::error::{ApiError, RequestContext};
use crate::http::extract::{ApiJson, ApiPath, ApiQuery};
use crate::http::router::API_PREFIX;
use crate::http::state::AppState;

/// Report that the HTTP process is alive.
#[utoipa::path(
    get,
    path = "/health",
    tag = "system",
    responses((status = 200, description = "Service is alive", body = HealthResponse))
)]
pub async fn health() -> Json<HealthResponse> {
    Json(HealthResponse { status: "ok" })
}

/// List rooms with one-based pagination.
#[utoipa::path(
    get,
    path = "/rooms",
    tag = "rooms",
    params(ListRoomsQuery),
    security(("sessionCookie" = [])),
    responses(
        (status = 200, description = "A page of monitored rooms", body = RoomListResponse),
        (status = 400, description = "Invalid request", body = ProblemDetails),
        (status = 401, description = "Authentication required", body = ProblemDetails),
        (status = 403, description = "Administrator access required", body = ProblemDetails),
        (status = 500, description = "Internal server error", body = ProblemDetails)
    )
)]
pub async fn list_rooms(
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
    context.finish(
        state
            .rooms
            .list_rooms(page)
            .await
            .map(|page| Json(RoomListResponse::from(page)).into_response())
            .map_err(ApiError::from),
    )
}

/// Create a monitored room.
#[utoipa::path(
    post,
    path = "/rooms",
    tag = "rooms",
    request_body = CreateRoomRequest,
    security(("sessionCookie" = [])),
    responses(
        (status = 201, description = "Room created", body = RoomResponse),
        (status = 400, description = "Invalid request", body = ProblemDetails),
        (status = 401, description = "Authentication required", body = ProblemDetails),
        (status = 403, description = "Administrator access required", body = ProblemDetails),
        (status = 409, description = "Room already exists", body = ProblemDetails),
        (status = 500, description = "Internal server error", body = ProblemDetails)
    )
)]
pub async fn create_room(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    ApiJson(request): ApiJson<CreateRoomRequest>,
) -> Response {
    let input = match request.into_input() {
        Ok(input) => input,
        Err(error) => return context.reject(ApiError::from(RoomServiceError::Invalid(error))),
    };
    let room = match state.rooms.create_room(input, Utc::now()).await {
        Ok(room) => room,
        Err(error) => return context.reject(ApiError::from(error)),
    };
    let location = format!("{API_PREFIX}/rooms/{}", room.id);
    let mut response = (StatusCode::CREATED, Json(RoomResponse::from(room))).into_response();
    response.headers_mut().insert(
        LOCATION,
        HeaderValue::from_str(&location).expect("room location is a valid header value"),
    );
    response
}

/// Read one monitored room.
#[utoipa::path(
    get,
    path = "/rooms/{id}",
    tag = "rooms",
    params(("id" = Uuid, Path, description = "Room identifier")),
    security(("sessionCookie" = [])),
    responses(
        (status = 200, description = "A monitored room", body = RoomResponse),
        (status = 400, description = "Invalid request", body = ProblemDetails),
        (status = 401, description = "Authentication required", body = ProblemDetails),
        (status = 403, description = "Administrator access required", body = ProblemDetails),
        (status = 404, description = "Room not found", body = ProblemDetails),
        (status = 500, description = "Internal server error", body = ProblemDetails)
    )
)]
pub async fn get_room(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    ApiPath(id): ApiPath<Uuid>,
) -> Response {
    context.finish(
        state
            .rooms
            .get_room(id)
            .await
            .map(|room| Json(RoomResponse::from(room)).into_response())
            .map_err(ApiError::from),
    )
}

/// Replace the mutable fields of a monitored room.
#[utoipa::path(
    put,
    path = "/rooms/{id}",
    tag = "rooms",
    params(("id" = Uuid, Path, description = "Room identifier")),
    request_body = UpdateRoomRequest,
    security(("sessionCookie" = [])),
    responses(
        (status = 200, description = "Room updated", body = RoomResponse),
        (status = 400, description = "Invalid request", body = ProblemDetails),
        (status = 401, description = "Authentication required", body = ProblemDetails),
        (status = 403, description = "Administrator access required", body = ProblemDetails),
        (status = 404, description = "Room not found", body = ProblemDetails),
        (status = 500, description = "Internal server error", body = ProblemDetails)
    )
)]
pub async fn update_room(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(request): ApiJson<UpdateRoomRequest>,
) -> Response {
    let update = MonitorRoomUpdate::from(request);
    context.finish(
        state
            .rooms
            .update_room(id, update, Utc::now())
            .await
            .map(|room| Json(RoomResponse::from(room)).into_response())
            .map_err(ApiError::from),
    )
}

/// Delete a monitored room.
#[utoipa::path(
    delete,
    path = "/rooms/{id}",
    tag = "rooms",
    params(("id" = Uuid, Path, description = "Room identifier")),
    security(("sessionCookie" = [])),
    responses(
        (status = 204, description = "Room deleted"),
        (status = 400, description = "Invalid request", body = ProblemDetails),
        (status = 401, description = "Authentication required", body = ProblemDetails),
        (status = 403, description = "Administrator access required", body = ProblemDetails),
        (status = 404, description = "Room not found", body = ProblemDetails),
        (status = 500, description = "Internal server error", body = ProblemDetails)
    )
)]
pub async fn delete_room(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    ApiPath(id): ApiPath<Uuid>,
) -> Response {
    match state.rooms.delete_room(id).await {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(error) => context.reject(ApiError::from(error)),
    }
}

/// Return the latest known live status and viewer count for a room.
#[utoipa::path(
    get,
    path = "/rooms/{id}/live-status",
    tag = "monitoring",
    params(("id" = Uuid, Path, description = "Room identifier")),
    security(("sessionCookie" = [])),
    responses(
        (status = 200, description = "Latest room monitoring state", body = CurrentMonitoringResponse),
        (status = 400, description = "Invalid request", body = ProblemDetails),
        (status = 401, description = "Authentication required", body = ProblemDetails),
        (status = 403, description = "Administrator access required", body = ProblemDetails),
        (status = 404, description = "Room not found", body = ProblemDetails),
        (status = 500, description = "Internal server error", body = ProblemDetails)
    )
)]
pub async fn get_current_room_status(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    ApiPath(id): ApiPath<Uuid>,
) -> Response {
    context.finish(
        state
            .monitoring
            .current_status(id)
            .await
            .map(|status| Json(CurrentMonitoringResponse::from(status)).into_response())
            .map_err(ApiError::from),
    )
}

/// Resolve a temporary playback URL for the room's current live stream.
#[utoipa::path(
    get,
    path = "/rooms/{id}/live-stream",
    tag = "monitoring",
    params(("id" = Uuid, Path, description = "Room identifier")),
    security(("sessionCookie" = [])),
    responses(
        (status = 200, description = "A temporary live stream URL", body = LiveStreamResponse),
        (status = 400, description = "Invalid request", body = ProblemDetails),
        (status = 401, description = "Authentication required", body = ProblemDetails),
        (status = 403, description = "Administrator access required", body = ProblemDetails),
        (status = 404, description = "Room not found", body = ProblemDetails),
        (status = 409, description = "The room is not live or has no playable stream", body = ProblemDetails),
        (status = 502, description = "The platform stream URL lookup failed", body = ProblemDetails),
        (status = 500, description = "Internal server error", body = ProblemDetails)
    )
)]
pub async fn get_room_live_stream(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    ApiPath(id): ApiPath<Uuid>,
) -> Response {
    context.finish(
        state
            .live_stream
            .current_stream_url(id)
            .await
            .map(|url| {
                let mut response = Json(LiveStreamResponse { url }).into_response();
                response
                    .headers_mut()
                    .insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
                response
            })
            .map_err(ApiError::from),
    )
}

/// List recorded status snapshots for a room, newest first.
#[utoipa::path(
    get,
    path = "/rooms/{id}/snapshots",
    tag = "monitoring",
    params(
        ("id" = Uuid, Path, description = "Room identifier"),
        ListRoomsQuery
    ),
    security(("sessionCookie" = [])),
    responses(
        (status = 200, description = "A page of room snapshots", body = SnapshotListResponse),
        (status = 400, description = "Invalid request", body = ProblemDetails),
        (status = 401, description = "Authentication required", body = ProblemDetails),
        (status = 403, description = "Administrator access required", body = ProblemDetails),
        (status = 404, description = "Room not found", body = ProblemDetails),
        (status = 500, description = "Internal server error", body = ProblemDetails)
    )
)]
pub async fn list_room_snapshots(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    ApiPath(id): ApiPath<Uuid>,
    ApiQuery(query): ApiQuery<ListRoomsQuery>,
) -> Response {
    let page = match PageRequest::new(
        query.page.unwrap_or(1),
        query.size.unwrap_or(DEFAULT_PAGE_SIZE),
    ) {
        Ok(page) => page,
        Err(error) => {
            return context.reject(ApiError::from(MonitoringQueryError::Invalid(error)));
        }
    };
    context.finish(
        state
            .monitoring
            .list_snapshots(id, page)
            .await
            .map(|page| Json(SnapshotListResponse::from(page)).into_response())
            .map_err(ApiError::from),
    )
}

/// Aggregate room viewer counts into UTC minutes and host-present windows.
#[utoipa::path(
    get,
    path = "/rooms/{id}/viewer-heat",
    tag = "monitoring",
    params(
        ("id" = Uuid, Path, description = "Room identifier"),
        ViewerHeatQuery
    ),
    security(("sessionCookie" = [])),
    responses(
        (status = 200, description = "Viewer heat for the requested range", body = ViewerHeatResponse),
        (status = 400, description = "Invalid time range", body = ProblemDetails),
        (status = 401, description = "Authentication required", body = ProblemDetails),
        (status = 403, description = "Administrator access required", body = ProblemDetails),
        (status = 404, description = "Room not found", body = ProblemDetails),
        (status = 500, description = "Internal server error", body = ProblemDetails)
    )
)]
pub async fn get_room_viewer_heat(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    ApiPath(id): ApiPath<Uuid>,
    ApiQuery(query): ApiQuery<ViewerHeatQuery>,
) -> Response {
    context.finish(
        state
            .monitoring
            .viewer_heat(id, query.from, query.to)
            .await
            .map(|heat| {
                Json(ViewerHeatResponse::new(id, query.from, query.to, heat)).into_response()
            })
            .map_err(ApiError::from),
    )
}

/// List live sessions recorded for a room, newest first.
#[utoipa::path(
    get,
    path = "/rooms/{id}/live-sessions",
    tag = "monitoring",
    params(
        ("id" = Uuid, Path, description = "Room identifier"),
        ListRoomsQuery
    ),
    security(("sessionCookie" = [])),
    responses(
        (status = 200, description = "A page of live sessions", body = LiveSessionListResponse),
        (status = 400, description = "Invalid request", body = ProblemDetails),
        (status = 401, description = "Authentication required", body = ProblemDetails),
        (status = 403, description = "Administrator access required", body = ProblemDetails),
        (status = 404, description = "Room not found", body = ProblemDetails),
        (status = 500, description = "Internal server error", body = ProblemDetails)
    )
)]
pub async fn list_room_live_sessions(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    ApiPath(id): ApiPath<Uuid>,
    ApiQuery(query): ApiQuery<ListRoomsQuery>,
) -> Response {
    let page = match PageRequest::new(
        query.page.unwrap_or(1),
        query.size.unwrap_or(DEFAULT_PAGE_SIZE),
    ) {
        Ok(page) => page,
        Err(error) => {
            return context.reject(ApiError::from(MonitoringQueryError::Invalid(error)));
        }
    };
    context.finish(
        state
            .monitoring
            .list_sessions(id, page)
            .await
            .map(|page| Json(LiveSessionListResponse::from(page)).into_response())
            .map_err(ApiError::from),
    )
}

/// List recording runs for a room, newest first.
#[utoipa::path(
    get,
    path = "/rooms/{id}/recording-runs",
    tag = "recordings",
    params(
        ("id" = Uuid, Path, description = "Room identifier"),
        ListRoomsQuery
    ),
    security(("sessionCookie" = [])),
    responses(
        (status = 200, description = "A page of recording runs", body = RecordingRunListResponse),
        (status = 400, description = "Invalid request", body = ProblemDetails),
        (status = 401, description = "Authentication required", body = ProblemDetails),
        (status = 403, description = "Administrator access required", body = ProblemDetails),
        (status = 404, description = "Room not found", body = ProblemDetails),
        (status = 500, description = "Internal server error", body = ProblemDetails)
    )
)]
pub async fn list_room_recording_runs(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    ApiPath(id): ApiPath<Uuid>,
    ApiQuery(query): ApiQuery<ListRoomsQuery>,
) -> Response {
    let page = match PageRequest::new(
        query.page.unwrap_or(1),
        query.size.unwrap_or(DEFAULT_PAGE_SIZE),
    ) {
        Ok(page) => page,
        Err(error) => return context.reject(ApiError::from(RecordingQueryError::Invalid(error))),
    };
    context.finish(
        state
            .recording
            .list_runs(id, page)
            .await
            .map(|page| Json(RecordingRunListResponse::from(page)).into_response())
            .map_err(ApiError::from),
    )
}

/// List finalized segments of one recording run in playback order.
#[utoipa::path(
    get,
    path = "/rooms/{id}/recording-runs/{run_id}/segments",
    tag = "recordings",
    params(
        ("id" = Uuid, Path, description = "Room identifier"),
        ("run_id" = Uuid, Path, description = "Recording run identifier"),
        ListRoomsQuery
    ),
    security(("sessionCookie" = [])),
    responses(
        (status = 200, description = "A page of recording segments in playback order", body = RecordingSegmentListResponse),
        (status = 400, description = "Invalid request", body = ProblemDetails),
        (status = 401, description = "Authentication required", body = ProblemDetails),
        (status = 403, description = "Administrator access required", body = ProblemDetails),
        (status = 404, description = "Room or recording run not found", body = ProblemDetails),
        (status = 500, description = "Internal server error", body = ProblemDetails)
    )
)]
pub async fn list_recording_run_segments(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    ApiPath((id, run_id)): ApiPath<(Uuid, Uuid)>,
    ApiQuery(query): ApiQuery<ListRoomsQuery>,
) -> Response {
    let page = match PageRequest::new(
        query.page.unwrap_or(1),
        query.size.unwrap_or(DEFAULT_PAGE_SIZE),
    ) {
        Ok(page) => page,
        Err(error) => return context.reject(ApiError::from(RecordingQueryError::Invalid(error))),
    };
    context.finish(
        state
            .recording
            .list_segments(id, run_id, page)
            .await
            .map(|page| Json(RecordingSegmentListResponse::from_page(id, page)).into_response())
            .map_err(ApiError::from),
    )
}

/// Read bytes of a ready recording segment, with optional single-range support.
#[utoipa::path(
    get,
    path = "/rooms/{id}/recording-segments/{segment_id}/content",
    tag = "recordings",
    params(
        ("id" = Uuid, Path, description = "Room identifier"),
        ("segment_id" = Uuid, Path, description = "Recording segment identifier")
    ),
    security(("sessionCookie" = [])),
    responses(
        (status = 200, description = "The complete segment bytes"),
        (status = 206, description = "The requested byte range of the segment"),
        (status = 400, description = "Invalid request", body = ProblemDetails),
        (status = 401, description = "Authentication required", body = ProblemDetails),
        (status = 403, description = "Administrator access required", body = ProblemDetails),
        (status = 404, description = "Room, segment, or stored content not found", body = ProblemDetails),
        (status = 409, description = "Segment is not ready for playback", body = ProblemDetails),
        (status = 416, description = "Requested range is not satisfiable"),
        (status = 500, description = "Internal server error", body = ProblemDetails)
    )
)]
pub async fn get_recording_segment_content(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    ApiPath((id, segment_id)): ApiPath<(Uuid, Uuid)>,
    headers: HeaderMap,
) -> Response {
    let content = match state.recording.load_segment_content(id, segment_id).await {
        Ok(content) => content,
        Err(error) => return context.reject(ApiError::from(error)),
    };
    let length = content.bytes.len();
    let range = match parse_byte_range(headers.get(RANGE), length) {
        Ok(range) => range,
        Err(()) => {
            let mut response = Response::new(Body::empty());
            *response.status_mut() = StatusCode::RANGE_NOT_SATISFIABLE;
            response.headers_mut().insert(
                CONTENT_RANGE,
                HeaderValue::from_str(&format!("bytes */{length}"))
                    .expect("content range is a valid header value"),
            );
            response
                .headers_mut()
                .insert(ACCEPT_RANGES, HeaderValue::from_static("bytes"));
            return response;
        }
    };
    let (status, body, content_range) = match range {
        Some((start, end)) => (
            StatusCode::PARTIAL_CONTENT,
            content.bytes[start..=end].to_vec(),
            Some(format!("bytes {start}-{end}/{length}")),
        ),
        None => (StatusCode::OK, content.bytes, None),
    };
    let content_type = HeaderValue::from_str(&content.segment.content_type)
        .unwrap_or_else(|_| HeaderValue::from_static("application/octet-stream"));
    let body_length = body.len();
    let mut response = Response::new(Body::from(body));
    *response.status_mut() = status;
    let headers = response.headers_mut();
    headers.insert(CONTENT_TYPE, content_type);
    headers.insert(ACCEPT_RANGES, HeaderValue::from_static("bytes"));
    headers.insert(
        "x-content-type-options",
        HeaderValue::from_static("nosniff"),
    );
    headers.insert(
        CONTENT_LENGTH,
        HeaderValue::from_str(&body_length.to_string())
            .expect("content length is a valid header value"),
    );
    if let Some(value) = content_range {
        headers.insert(
            CONTENT_RANGE,
            HeaderValue::from_str(&value).expect("content range is a valid header value"),
        );
    }
    response
}

/// Retry uploading a failed segment from its retained local spool file.
#[utoipa::path(
    post,
    path = "/rooms/{id}/recording-segments/{segment_id}/retry",
    tag = "recordings",
    params(
        ("id" = Uuid, Path, description = "Room identifier"),
        ("segment_id" = Uuid, Path, description = "Recording segment identifier")
    ),
    security(("sessionCookie" = [])),
    responses(
        (status = 200, description = "The segment metadata after a successful retry", body = RecordingSegmentResponse),
        (status = 400, description = "Invalid request", body = ProblemDetails),
        (status = 401, description = "Authentication required", body = ProblemDetails),
        (status = 403, description = "Administrator access required", body = ProblemDetails),
        (status = 404, description = "Room or segment not found", body = ProblemDetails),
        (status = 409, description = "Segment is not retryable", body = ProblemDetails),
        (status = 500, description = "Internal server error", body = ProblemDetails)
    )
)]
pub async fn retry_recording_segment(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    ApiPath((id, segment_id)): ApiPath<(Uuid, Uuid)>,
) -> Response {
    context.finish(
        state
            .recording
            .retry_segment(id, segment_id)
            .await
            .map(|segment| {
                Json(RecordingSegmentResponse::from_segment(id, segment)).into_response()
            })
            .map_err(ApiError::from),
    )
}

/// List stored danmaku history for a room, newest first.
#[utoipa::path(
    get,
    path = "/rooms/{id}/danmaku/messages",
    tag = "danmaku",
    params(
        ("id" = Uuid, Path, description = "Room identifier"),
        DanmakuHistoryQuery
    ),
    security(("sessionCookie" = [])),
    responses(
        (status = 200, description = "A page of stored danmaku messages", body = DanmakuMessageListResponse),
        (status = 400, description = "Invalid request", body = ProblemDetails),
        (status = 401, description = "Authentication required", body = ProblemDetails),
        (status = 403, description = "Administrator access required", body = ProblemDetails),
        (status = 404, description = "Room not found", body = ProblemDetails),
        (status = 500, description = "Internal server error", body = ProblemDetails)
    )
)]
pub async fn list_room_danmaku_messages(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    ApiPath(id): ApiPath<Uuid>,
    ApiQuery(query): ApiQuery<DanmakuHistoryQuery>,
) -> Response {
    let page = match PageRequest::new(
        query.page.unwrap_or(1),
        query.size.unwrap_or(DEFAULT_PAGE_SIZE),
    ) {
        Ok(page) => page,
        Err(error) => {
            return context.reject(ApiError::from(MonitoringQueryError::Invalid(error)));
        }
    };
    context.finish(
        state
            .danmaku_queries
            .list_messages(id, query.live_session_id, page)
            .await
            .map(|page| Json(DanmakuMessageListResponse::from(page)).into_response())
            .map_err(ApiError::from),
    )
}

/// Analyze one ready recording segment offline and persist its detections.
#[utoipa::path(
    post,
    path = "/rooms/{id}/recording-segments/{segment_id}/analyze",
    tag = "analytics",
    params(
        ("id" = Uuid, Path, description = "Room identifier"),
        ("segment_id" = Uuid, Path, description = "Recording segment identifier")
    ),
    security(("sessionCookie" = [])),
    responses(
        (status = 200, description = "Offline analysis result and detections", body = AnalysisRunDetailResponse),
        (status = 400, description = "Invalid request", body = ProblemDetails),
        (status = 401, description = "Authentication required", body = ProblemDetails),
        (status = 403, description = "Administrator access required", body = ProblemDetails),
        (status = 404, description = "Room or segment not found", body = ProblemDetails),
        (status = 409, description = "Segment not ready or host profile model mismatch", body = ProblemDetails),
        (status = 500, description = "Internal analysis or model error", body = ProblemDetails),
        (status = 503, description = "Analytics is disabled or unavailable", body = ProblemDetails)
    )
)]
pub async fn analyze_recording_segment(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    ApiPath((id, segment_id)): ApiPath<(Uuid, Uuid)>,
) -> Response {
    let Some(analytics) = state.analytics.as_deref() else {
        return context.reject(ApiError::analytics_disabled());
    };
    context.finish(
        analytics
            .analyze_segment(id, segment_id)
            .await
            .map(|detail| Json(AnalysisRunDetailResponse::from(detail)).into_response())
            .map_err(ApiError::from),
    )
}

/// List offline analysis runs for a room, newest first.
#[utoipa::path(
    get,
    path = "/rooms/{id}/analysis-runs",
    tag = "analytics",
    params(
        ("id" = Uuid, Path, description = "Room identifier"),
        ListRoomsQuery
    ),
    security(("sessionCookie" = [])),
    responses(
        (status = 200, description = "A page of analysis runs", body = AnalysisRunListResponse),
        (status = 400, description = "Invalid request", body = ProblemDetails),
        (status = 401, description = "Authentication required", body = ProblemDetails),
        (status = 403, description = "Administrator access required", body = ProblemDetails),
        (status = 404, description = "Room not found", body = ProblemDetails),
        (status = 500, description = "Internal server error", body = ProblemDetails),
        (status = 503, description = "Analytics is disabled or unavailable", body = ProblemDetails)
    )
)]
pub async fn list_analysis_runs(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    ApiPath(id): ApiPath<Uuid>,
    ApiQuery(query): ApiQuery<ListRoomsQuery>,
) -> Response {
    let Some(analytics) = state.analytics.as_deref() else {
        return context.reject(ApiError::analytics_disabled());
    };
    let page = match PageRequest::new(
        query.page.unwrap_or(1),
        query.size.unwrap_or(DEFAULT_PAGE_SIZE),
    ) {
        Ok(page) => page,
        Err(error) => {
            return context.reject(ApiError::from(VideoAnalysisError::Invalid(error)));
        }
    };
    context.finish(
        analytics
            .list_analyses(id, page)
            .await
            .map(|page| Json(AnalysisRunListResponse::from(page)).into_response())
            .map_err(ApiError::from),
    )
}

/// Read one analysis run with all of its detections.
#[utoipa::path(
    get,
    path = "/rooms/{id}/analysis-runs/{analysis_id}",
    tag = "analytics",
    params(
        ("id" = Uuid, Path, description = "Room identifier"),
        ("analysis_id" = Uuid, Path, description = "Analysis run identifier")
    ),
    security(("sessionCookie" = [])),
    responses(
        (status = 200, description = "Analysis run and detections", body = AnalysisRunDetailResponse),
        (status = 400, description = "Invalid request", body = ProblemDetails),
        (status = 401, description = "Authentication required", body = ProblemDetails),
        (status = 403, description = "Administrator access required", body = ProblemDetails),
        (status = 404, description = "Room or analysis run not found", body = ProblemDetails),
        (status = 500, description = "Internal server error", body = ProblemDetails),
        (status = 503, description = "Analytics is disabled or unavailable", body = ProblemDetails)
    )
)]
pub async fn get_analysis_run(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    ApiPath((id, analysis_id)): ApiPath<(Uuid, Uuid)>,
) -> Response {
    let Some(analytics) = state.analytics.as_deref() else {
        return context.reject(ApiError::analytics_disabled());
    };
    context.finish(
        analytics
            .get_analysis(id, analysis_id)
            .await
            .map(|detail| Json(AnalysisRunDetailResponse::from(detail)).into_response())
            .map_err(ApiError::from),
    )
}

/// Read non-biometric metadata about a room's enrolled host face.
#[utoipa::path(
    get,
    path = "/rooms/{id}/host-face",
    tag = "analytics",
    params(("id" = Uuid, Path, description = "Room identifier")),
    security(("sessionCookie" = [])),
    responses(
        (status = 200, description = "Whether and how a host face is enrolled", body = HostFaceProfileResponse),
        (status = 400, description = "Invalid request", body = ProblemDetails),
        (status = 401, description = "Authentication required", body = ProblemDetails),
        (status = 403, description = "Administrator access required", body = ProblemDetails),
        (status = 404, description = "Room not found", body = ProblemDetails),
        (status = 500, description = "Internal server error", body = ProblemDetails),
        (status = 503, description = "Analytics is disabled or unavailable", body = ProblemDetails)
    )
)]
pub async fn get_host_face_profile(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    ApiPath(id): ApiPath<Uuid>,
) -> Response {
    let Some(analytics) = state.analytics.as_deref() else {
        return context.reject(ApiError::analytics_disabled());
    };
    context.finish(
        analytics
            .get_host_face(id)
            .await
            .map(|profile| Json(HostFaceProfileResponse::from(profile)).into_response())
            .map_err(ApiError::from),
    )
}

/// Enroll or replace a room host's reference face from a JPEG or PNG image.
#[utoipa::path(
    put,
    path = "/rooms/{id}/host-face",
    tag = "analytics",
    params(("id" = Uuid, Path, description = "Room identifier")),
    request_body(content = Vec<u8>, content_type = "image/jpeg"),
    security(("sessionCookie" = [])),
    responses(
        (status = 200, description = "Host reference face enrolled", body = HostFaceProfileResponse),
        (status = 400, description = "Invalid request or undecodable host image", body = ProblemDetails),
        (status = 401, description = "Authentication required", body = ProblemDetails),
        (status = 403, description = "Administrator access required", body = ProblemDetails),
        (status = 404, description = "Room not found", body = ProblemDetails),
        (status = 415, description = "Upload a JPEG or PNG image", body = ProblemDetails),
        (status = 422, description = "No face was detected", body = ProblemDetails),
        (status = 500, description = "Internal analysis or model error", body = ProblemDetails),
        (status = 503, description = "Analytics is disabled or unavailable", body = ProblemDetails)
    )
)]
pub async fn enroll_host_face(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    ApiPath(id): ApiPath<Uuid>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let Some(analytics) = state.analytics.as_deref() else {
        return context.reject(ApiError::analytics_disabled());
    };
    let supported = headers
        .get(CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .map(|value| value.split(';').next().unwrap_or("").trim())
        .is_some_and(|value| {
            value.eq_ignore_ascii_case("image/jpeg") || value.eq_ignore_ascii_case("image/png")
        });
    if !supported {
        return context.reject(ApiError::unsupported_media_type(
            "Upload a JPEG or PNG reference image with its image Content-Type.",
        ));
    }
    context.finish(
        analytics
            .enroll_host_face(id, &body)
            .await
            .map(|profile| Json(HostFaceProfileResponse::from(Some(profile))).into_response())
            .map_err(ApiError::from),
    )
}

/// Remove a room's enrolled host face. Deleting an absent profile is a no-op.
#[utoipa::path(
    delete,
    path = "/rooms/{id}/host-face",
    tag = "analytics",
    params(("id" = Uuid, Path, description = "Room identifier")),
    security(("sessionCookie" = [])),
    responses(
        (status = 204, description = "Host reference face removed or already absent"),
        (status = 400, description = "Invalid request", body = ProblemDetails),
        (status = 401, description = "Authentication required", body = ProblemDetails),
        (status = 403, description = "Administrator access required", body = ProblemDetails),
        (status = 404, description = "Room not found", body = ProblemDetails),
        (status = 500, description = "Internal server error", body = ProblemDetails),
        (status = 503, description = "Analytics is disabled or unavailable", body = ProblemDetails)
    )
)]
pub async fn delete_host_face(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    ApiPath(id): ApiPath<Uuid>,
) -> Response {
    let Some(analytics) = state.analytics.as_deref() else {
        return context.reject(ApiError::analytics_disabled());
    };
    match analytics.delete_host_face(id).await {
        Ok(_) => StatusCode::NO_CONTENT.into_response(),
        Err(error) => context.reject(ApiError::from(error)),
    }
}

fn parse_byte_range(
    header: Option<&HeaderValue>,
    length: usize,
) -> Result<Option<(usize, usize)>, ()> {
    let Some(header) = header else {
        return Ok(None);
    };
    let value = header.to_str().map_err(|_| ())?;
    let spec = value.strip_prefix("bytes=").ok_or(())?;
    if spec.contains(',') {
        return Err(());
    }
    let (start, end) = spec.split_once('-').ok_or(())?;
    if start.is_empty() {
        let suffix = end.parse::<usize>().map_err(|_| ())?;
        if suffix == 0 || length == 0 {
            return Err(());
        }
        return Ok(Some((length.saturating_sub(suffix), length - 1)));
    }
    let start = start.parse::<usize>().map_err(|_| ())?;
    if start >= length {
        return Err(());
    }
    let end = if end.is_empty() {
        length - 1
    } else {
        end.parse::<usize>().map_err(|_| ())?.min(length - 1)
    };
    if end < start {
        return Err(());
    }
    Ok(Some((start, end)))
}

/// Start a BrainID OIDC authorization-code flow.
#[utoipa::path(
    get,
    path = "/auth/login/{audience}",
    tag = "auth",
    params(("audience" = String, Path, description = "Sign-in audience: user or admin")),
    responses(
        (status = 303, description = "Redirect to the BrainID authorization endpoint"),
        (status = 400, description = "Invalid request", body = ProblemDetails),
        (status = 500, description = "Internal server error", body = ProblemDetails)
    )
)]
pub async fn start_login(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    ApiPath(audience): ApiPath<String>,
    session: Session,
) -> Response {
    let Some(audience) = Audience::parse(&audience) else {
        return context.reject(ApiError::bad_request(
            "INVALID_AUDIENCE",
            "The audience must be either `user` or `admin`.",
        ));
    };
    match state.auth.begin_login(&session, audience).await {
        Ok(url) => Redirect::to(&url).into_response(),
        Err(error) => context.reject(ApiError::from(error)),
    }
}

/// Complete a BrainID OIDC authorization-code flow.
#[utoipa::path(
    get,
    path = "/auth/callback/{audience}",
    tag = "auth",
    params(
        ("audience" = String, Path, description = "Sign-in audience: user or admin"),
        CallbackQuery
    ),
    responses(
        (status = 200, description = "Signed-in identity", body = CurrentUserResponse),
        (status = 400, description = "Invalid sign-in callback", body = ProblemDetails),
        (status = 401, description = "Sign-in failed", body = ProblemDetails),
        (status = 500, description = "Internal server error", body = ProblemDetails)
    )
)]
pub async fn complete_login(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    ApiPath(audience): ApiPath<String>,
    ApiQuery(query): ApiQuery<CallbackQuery>,
    session: Session,
) -> Response {
    let Some(audience) = Audience::parse(&audience) else {
        return context.reject(ApiError::bad_request(
            "INVALID_AUDIENCE",
            "The audience must be either `user` or `admin`.",
        ));
    };
    let result = state
        .auth
        .finish_login(
            &session,
            audience,
            query.code,
            query.state,
            query.error.is_some(),
        )
        .await;
    context.finish(
        result
            .map(|identity| Json(CurrentUserResponse::from(identity)).into_response())
            .map_err(ApiError::from),
    )
}

/// Return the identity stored in the current server-side session.
#[utoipa::path(
    get,
    path = "/auth/me",
    tag = "auth",
    security(("sessionCookie" = [])),
    responses(
        (status = 200, description = "Current session identity", body = CurrentUserResponse),
        (status = 401, description = "Authentication required", body = ProblemDetails),
        (status = 500, description = "Internal server error", body = ProblemDetails)
    )
)]
pub async fn current_user(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    session: Session,
) -> Response {
    match state.auth.revalidate_session(&session).await {
        Ok(Some(identity)) => Json(CurrentUserResponse::from(identity)).into_response(),
        Ok(None) => context.reject(ApiError::unauthenticated()),
        Err(error) => context.reject(ApiError::from(error)),
    }
}

/// Revoke the current server-side session.
#[utoipa::path(
    post,
    path = "/auth/logout",
    tag = "auth",
    security(("sessionCookie" = [])),
    responses(
        (status = 200, description = "Session revoked", body = LogoutResponse),
        (status = 401, description = "Authentication required", body = ProblemDetails),
        (status = 500, description = "Internal server error", body = ProblemDetails)
    )
)]
pub async fn logout(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    headers: HeaderMap,
    session: Session,
) -> Response {
    let request_host = headers
        .get(axum::http::header::HOST)
        .and_then(|value| value.to_str().ok());
    match state.auth.logout(&session, request_host).await {
        Ok(logout_url) => Json(LogoutResponse { logout_url }).into_response(),
        Err(error) => context.reject(ApiError::from(error)),
    }
}

/// Accept a signed BrainID logout notification and revoke linked Insight sessions.
#[utoipa::path(
    post,
    path = "/auth/logout-notification",
    tag = "auth",
    request_body(content = String, content_type = "application/jwt"),
    responses(
        (status = 204, description = "Logout notification processed"),
        (status = 400, description = "Invalid logout notification", body = ProblemDetails),
        (status = 415, description = "The logout notification must be sent as application/jwt", body = ProblemDetails),
        (status = 500, description = "Internal server error", body = ProblemDetails)
    )
)]
pub async fn receive_logout_notification(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let supported = headers
        .get(CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .map(|value| value.split(';').next().unwrap_or("").trim())
        .is_some_and(|value| value.eq_ignore_ascii_case("application/jwt"));
    if !supported {
        return context.reject(ApiError::unsupported_media_type(
            "Send the BrainID logout notification as application/jwt.",
        ));
    }
    let Ok(token) = std::str::from_utf8(&body) else {
        return context.reject(ApiError::bad_request(
            "INVALID_LOGOUT_NOTIFICATION",
            "The logout notification is not valid UTF-8.",
        ));
    };
    match state.auth.accept_logout_notification(token).await {
        Ok(_) => StatusCode::NO_CONTENT.into_response(),
        Err(error) => context.reject(ApiError::from(error)),
    }
}

/// Fallback handler for unknown API routes.
pub async fn route_not_found(Extension(context): Extension<RequestContext>) -> Response {
    context.reject(ApiError::route_not_found())
}

/// Read outbox delivery-state counts and a page of recent rows.
#[utoipa::path(
    get,
    path = "/operations/outbox",
    tag = "operations",
    params(ListRoomsQuery),
    security(("sessionCookie" = [])),
    responses(
        (status = 200, description = "Outbox backlog and recent rows", body = OutboxOperationsResponse),
        (status = 400, description = "Invalid request", body = ProblemDetails),
        (status = 401, description = "Authentication required", body = ProblemDetails),
        (status = 403, description = "Administrator access required", body = ProblemDetails),
        (status = 500, description = "Internal server error", body = ProblemDetails),
        (status = 503, description = "Event operations unavailable", body = ProblemDetails)
    )
)]
pub async fn get_outbox_operations(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    ApiQuery(query): ApiQuery<ListRoomsQuery>,
) -> Response {
    let Some(operations) = state.operations.as_ref() else {
        return context.reject(ApiError::event_operations_unavailable());
    };
    let page = match PageRequest::new(
        query.page.unwrap_or(1),
        query.size.unwrap_or(DEFAULT_PAGE_SIZE),
    ) {
        Ok(page) => page,
        Err(error) => {
            return context.reject(ApiError::bad_request(error.code(), error.to_string()));
        }
    };
    let result = operations
        .outbox(page, Utc::now())
        .await
        .map(|(stats, data)| {
            Json(OutboxOperationsResponse::from_parts(stats, data)).into_response()
        })
        .map_err(ApiError::from);
    context.finish(result)
}

/// Read inbox completion-state counts and a page of recent rows.
#[utoipa::path(
    get,
    path = "/operations/inbox",
    tag = "operations",
    params(ListRoomsQuery),
    security(("sessionCookie" = [])),
    responses(
        (status = 200, description = "Inbox state and recent rows", body = InboxOperationsResponse),
        (status = 400, description = "Invalid request", body = ProblemDetails),
        (status = 401, description = "Authentication required", body = ProblemDetails),
        (status = 403, description = "Administrator access required", body = ProblemDetails),
        (status = 500, description = "Internal server error", body = ProblemDetails),
        (status = 503, description = "Event operations unavailable", body = ProblemDetails)
    )
)]
pub async fn get_inbox_operations(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    ApiQuery(query): ApiQuery<ListRoomsQuery>,
) -> Response {
    let Some(operations) = state.operations.as_ref() else {
        return context.reject(ApiError::event_operations_unavailable());
    };
    let page = match PageRequest::new(
        query.page.unwrap_or(1),
        query.size.unwrap_or(DEFAULT_PAGE_SIZE),
    ) {
        Ok(page) => page,
        Err(error) => {
            return context.reject(ApiError::bad_request(error.code(), error.to_string()));
        }
    };
    let result = operations
        .inbox(page)
        .await
        .map(|(stats, data)| Json(InboxOperationsResponse::from_parts(stats, data)).into_response())
        .map_err(ApiError::from);
    context.finish(result)
}

/// Inspect the bounded dead-letter tail without removing messages.
#[utoipa::path(
    get,
    path = "/operations/dead-letters",
    tag = "operations",
    params(DeadLetterQuery),
    security(("sessionCookie" = [])),
    responses(
        (status = 200, description = "Inspected dead letters retained in the DLQ", body = DeadLetterListResponse),
        (status = 401, description = "Authentication required", body = ProblemDetails),
        (status = 403, description = "Administrator access required", body = ProblemDetails),
        (status = 500, description = "Internal server error", body = ProblemDetails),
        (status = 503, description = "Event broker unavailable", body = ProblemDetails)
    )
)]
pub async fn list_dead_letters(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    ApiQuery(query): ApiQuery<DeadLetterQuery>,
) -> Response {
    let Some(operations) = state.operations.as_ref() else {
        return context.reject(ApiError::event_operations_unavailable());
    };
    let limit = dead_letter_limit(query.limit);
    let result = operations
        .dead_letters(limit)
        .await
        .map(|views| {
            let items: Vec<DeadLetterResponse> = views.into_iter().map(Into::into).collect();
            let count = items.len() as u32;
            Json(DeadLetterListResponse { items, count }).into_response()
        })
        .map_err(ApiError::from);
    context.finish(result)
}

/// Replay up to a bounded number of valid dead letters through confirmed publishing.
#[utoipa::path(
    post,
    path = "/operations/dead-letters/replay",
    tag = "operations",
    request_body = ReplayDeadLettersRequest,
    security(("sessionCookie" = [])),
    responses(
        (status = 200, description = "Dead-letter replay result", body = ReplayDeadLettersResponse),
        (status = 400, description = "Invalid request", body = ProblemDetails),
        (status = 401, description = "Authentication required", body = ProblemDetails),
        (status = 403, description = "Administrator access required", body = ProblemDetails),
        (status = 500, description = "Internal server error", body = ProblemDetails),
        (status = 503, description = "Event broker unavailable", body = ProblemDetails)
    )
)]
pub async fn replay_dead_letters(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    ApiJson(request): ApiJson<ReplayDeadLettersRequest>,
) -> Response {
    let Some(operations) = state.operations.as_ref() else {
        return context.reject(ApiError::event_operations_unavailable());
    };
    let limit = dead_letter_limit(request.limit);
    let result = operations
        .replay_dead_letters(limit)
        .await
        .map(|report| Json(ReplayDeadLettersResponse::from(report)).into_response())
        .map_err(ApiError::from);
    context.finish(result)
}

fn dead_letter_limit(limit: Option<u16>) -> u16 {
    limit.unwrap_or(20).clamp(1, 100)
}

/// Analyze up to a bounded number of ready segments for a room within a time range.
#[utoipa::path(
    post,
    path = "/rooms/{id}/analysis-backfills",
    tag = "analytics",
    params(("id" = Uuid, Path, description = "Room identifier")),
    request_body = AnalysisBackfillRequest,
    security(("sessionCookie" = [])),
    responses(
        (status = 200, description = "Bounded analysis backfill result", body = AnalysisBackfillResponse),
        (status = 400, description = "Invalid time range or limit", body = ProblemDetails),
        (status = 401, description = "Authentication required", body = ProblemDetails),
        (status = 403, description = "Administrator access required", body = ProblemDetails),
        (status = 404, description = "Room not found", body = ProblemDetails),
        (status = 500, description = "Internal server error", body = ProblemDetails),
        (status = 503, description = "Analytics is disabled or unavailable", body = ProblemDetails)
    )
)]
pub async fn backfill_room_analysis(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(request): ApiJson<AnalysisBackfillRequest>,
) -> Response {
    let Some(analytics) = state.analytics.as_deref() else {
        return context.reject(ApiError::analytics_disabled());
    };
    let request = AnalysisBackfillParams {
        from: request.from,
        to: request.to,
        retry_failed: request.retry_failed,
        limit: request.limit.unwrap_or(20),
    };
    context.finish(
        analytics
            .backfill_room(id, request)
            .await
            .map(|report| Json(AnalysisBackfillResponse::from(report)).into_response())
            .map_err(ApiError::from),
    )
}

/// Aggregate latest analysis states into time buckets as host-live evidence.
#[utoipa::path(
    get,
    path = "/rooms/{id}/analysis-summary",
    tag = "analytics",
    params(
        ("id" = Uuid, Path, description = "Room identifier"),
        AnalysisSummaryQuery
    ),
    security(("sessionCookie" = [])),
    responses(
        (status = 200, description = "Time-range analysis summary", body = AnalysisSummaryResponse),
        (status = 400, description = "Invalid time range or bucket width", body = ProblemDetails),
        (status = 401, description = "Authentication required", body = ProblemDetails),
        (status = 403, description = "Administrator access required", body = ProblemDetails),
        (status = 404, description = "Room not found", body = ProblemDetails),
        (status = 500, description = "Internal server error", body = ProblemDetails),
        (status = 503, description = "Analytics is disabled or unavailable", body = ProblemDetails)
    )
)]
pub async fn get_analysis_summary(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    ApiPath(id): ApiPath<Uuid>,
    ApiQuery(query): ApiQuery<AnalysisSummaryQuery>,
) -> Response {
    let Some(analytics) = state.analytics.as_deref() else {
        return context.reject(ApiError::analytics_disabled());
    };
    context.finish(
        analytics
            .summarize_room(id, query.from, query.to, query.bucket_secs.unwrap_or(3_600))
            .await
            .map(|summary| Json(AnalysisSummaryResponse::from(summary)).into_response())
            .map_err(ApiError::from),
    )
}

/// Read the latest real-time host-live state for a room.
#[utoipa::path(
    get,
    path = "/rooms/{id}/host-live",
    tag = "host-live",
    params(("id" = Uuid, Path, description = "Room identifier")),
    security(("sessionCookie" = [])),
    responses(
        (status = 200, description = "Latest host-live state", body = HostLiveStatusResponse),
        (status = 401, description = "Authentication required", body = ProblemDetails),
        (status = 403, description = "Administrator access required", body = ProblemDetails),
        (status = 404, description = "Room not found", body = ProblemDetails),
        (status = 500, description = "Internal server error", body = ProblemDetails),
        (status = 503, description = "Host-live detection is disabled", body = ProblemDetails)
    )
)]
pub async fn get_host_live_status(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    ApiPath(id): ApiPath<Uuid>,
) -> Response {
    let Some(host_live) = state.host_live.as_deref() else {
        return context.reject(ApiError::host_live_disabled());
    };
    context.finish(
        host_live
            .current_state(id)
            .await
            .map(|state| Json(HostLiveStatusResponse::from_state(id, state)).into_response())
            .map_err(ApiError::from),
    )
}

/// List host-live transition alerts for a room, newest first.
#[utoipa::path(
    get,
    path = "/rooms/{id}/host-live-alerts",
    tag = "host-live",
    params(
        ("id" = Uuid, Path, description = "Room identifier"),
        ListRoomsQuery
    ),
    security(("sessionCookie" = [])),
    responses(
        (status = 200, description = "A page of host-live alerts", body = HostLiveAlertListResponse),
        (status = 400, description = "Invalid request", body = ProblemDetails),
        (status = 401, description = "Authentication required", body = ProblemDetails),
        (status = 403, description = "Administrator access required", body = ProblemDetails),
        (status = 404, description = "Room not found", body = ProblemDetails),
        (status = 500, description = "Internal server error", body = ProblemDetails),
        (status = 503, description = "Host-live detection is disabled", body = ProblemDetails)
    )
)]
pub async fn list_host_live_alerts(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    ApiPath(id): ApiPath<Uuid>,
    ApiQuery(query): ApiQuery<ListRoomsQuery>,
) -> Response {
    let Some(host_live) = state.host_live.as_deref() else {
        return context.reject(ApiError::host_live_disabled());
    };
    let page = match PageRequest::new(
        query.page.unwrap_or(1),
        query.size.unwrap_or(DEFAULT_PAGE_SIZE),
    ) {
        Ok(page) => page,
        Err(error) => {
            return context.reject(ApiError::bad_request(error.code(), error.to_string()));
        }
    };
    context.finish(
        host_live
            .list_alerts(id, page)
            .await
            .map(|page| Json(HostLiveAlertListResponse::from(page)).into_response())
            .map_err(ApiError::from),
    )
}

/// Read the effective administrator-managed object-storage settings.
#[utoipa::path(
    get,
    path = "/settings/object-storage",
    tag = "settings",
    security(("sessionCookie" = [])),
    responses(
        (status = 200, description = "Effective object-storage settings", body = ObjectStorageSettingsResponse),
        (status = 401, description = "Authentication required", body = ProblemDetails),
        (status = 403, description = "Administrator access required", body = ProblemDetails),
        (status = 500, description = "Internal server error", body = ProblemDetails)
    )
)]
pub async fn get_object_storage_settings(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
) -> Response {
    context.finish(
        state
            .storage_settings
            .get()
            .await
            .map(|view| Json(ObjectStorageSettingsResponse::from(view)).into_response())
            .map_err(ApiError::from),
    )
}

/// Save a new immutable object-storage profile for future recording uploads.
#[utoipa::path(
    put,
    path = "/settings/object-storage",
    tag = "settings",
    request_body = ObjectStorageSettingsRequest,
    security(("sessionCookie" = [])),
    responses(
        (status = 200, description = "Saved object-storage settings", body = ObjectStorageSettingsResponse),
        (status = 400, description = "Invalid storage settings", body = ProblemDetails),
        (status = 401, description = "Authentication required", body = ProblemDetails),
        (status = 403, description = "Administrator access required", body = ProblemDetails),
        (status = 500, description = "Internal server error", body = ProblemDetails),
        (status = 503, description = "Storage credential encryption is not configured", body = ProblemDetails)
    )
)]
pub async fn update_object_storage_settings(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    ApiJson(request): ApiJson<ObjectStorageSettingsRequest>,
) -> Response {
    let input = match request.into_input() {
        Ok(input) => input,
        Err(error) => return context.reject(ApiError::from(error)),
    };
    context.finish(
        state
            .storage_settings
            .save(input)
            .await
            .map(|view| Json(ObjectStorageSettingsResponse::from(view)).into_response())
            .map_err(ApiError::from),
    )
}

/// Verify candidate storage settings with a bounded write, read, and delete probe.
#[utoipa::path(
    post,
    path = "/settings/object-storage/test",
    tag = "settings",
    request_body = ObjectStorageSettingsRequest,
    security(("sessionCookie" = [])),
    responses(
        (status = 204, description = "The storage probe succeeded"),
        (status = 400, description = "Invalid storage settings", body = ProblemDetails),
        (status = 401, description = "Authentication required", body = ProblemDetails),
        (status = 403, description = "Administrator access required", body = ProblemDetails),
        (status = 502, description = "The storage probe failed", body = ProblemDetails),
        (status = 500, description = "Internal server error", body = ProblemDetails)
    )
)]
pub async fn test_object_storage_connection(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    ApiJson(request): ApiJson<ObjectStorageSettingsRequest>,
) -> Response {
    let input = match request.into_input() {
        Ok(input) => input,
        Err(error) => return context.reject(ApiError::from(error)),
    };
    context.finish(
        state
            .storage_settings
            .test_connection(input)
            .await
            .map(|()| StatusCode::NO_CONTENT)
            .map_err(ApiError::from),
    )
}
