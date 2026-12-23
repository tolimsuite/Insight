//! Request handlers that call application use cases.

use axum::Json;
use axum::extract::{Extension, State};
use axum::http::header::LOCATION;
use axum::http::{HeaderValue, StatusCode};
use axum::response::{IntoResponse, Redirect, Response};
use chrono::Utc;
use tower_sessions::Session;
use uuid::Uuid;

use insight_application::query::MonitoringQueryError;
use insight_application::targets::{DEFAULT_PAGE_SIZE, PageRequest, RoomServiceError};
use insight_domain::room::MonitorRoomUpdate;

use crate::auth::{Audience, AuthState, SessionIdentity};
use crate::http::dto::{
    CallbackQuery, CreateRoomRequest, CurrentMonitoringResponse, CurrentUserResponse,
    HealthResponse, ListRoomsQuery, LiveSessionListResponse, ProblemDetails, RoomListResponse,
    RoomResponse, SnapshotListResponse, UpdateRoomRequest,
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
pub async fn current_user(Extension(identity): Extension<SessionIdentity>) -> Response {
    Json(CurrentUserResponse::from(identity)).into_response()
}

/// Revoke the current server-side session.
#[utoipa::path(
    post,
    path = "/auth/logout",
    tag = "auth",
    security(("sessionCookie" = [])),
    responses(
        (status = 204, description = "Session revoked"),
        (status = 401, description = "Authentication required", body = ProblemDetails),
        (status = 500, description = "Internal server error", body = ProblemDetails)
    )
)]
pub async fn logout(Extension(context): Extension<RequestContext>, session: Session) -> Response {
    match AuthState::logout(&session).await {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(error) => context.reject(ApiError::from(error)),
    }
}

/// Fallback handler for unknown API routes.
pub async fn route_not_found(Extension(context): Extension<RequestContext>) -> Response {
    context.reject(ApiError::route_not_found())
}
