//! HTTP handlers for danmaku XML export, ASS conversion, and statistics.

use axum::Json;
use axum::body::Body;
use axum::extract::{Extension, State};
use axum::http::StatusCode;
use axum::http::header::{CACHE_CONTROL, CONTENT_DISPOSITION, CONTENT_TYPE};
use axum::response::{IntoResponse, Response};
use chrono::Utc;
use uuid::Uuid;

use insight_application::danmaku::{
    convert_messages_to_ass, convert_xml_to_ass, export_messages_to_xml,
};

use crate::http::dto::{
    DanmakuAssRequest, DanmakuAssResponse, DanmakuExportQuery, DanmakuStatisticsQuery,
    DanmakuStatisticsResponse, ProblemDetails,
};
use crate::http::error::{ApiError, RequestContext};
use crate::http::extract::{ApiJson, ApiPath, ApiQuery};
use crate::http::state::AppState;

/// Export stored danmaku messages for a room or live session as Bilibili-compatible XML.
#[utoipa::path(
    get,
    path = "/rooms/{id}/danmaku/export",
    tag = "danmaku",
    params(
        ("id" = Uuid, Path, description = "Room identifier"),
        DanmakuExportQuery
    ),
    security(("sessionCookie" = [])),
    responses(
        (status = 200, description = "Bilibili-compatible danmaku XML"),
        (status = 400, description = "Invalid request", body = ProblemDetails),
        (status = 401, description = "Authentication required", body = ProblemDetails),
        (status = 403, description = "Administrator access required", body = ProblemDetails),
        (status = 404, description = "Room not found", body = ProblemDetails),
        (status = 500, description = "Internal server error", body = ProblemDetails)
    )
)]
pub async fn export_room_danmaku(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    ApiPath(id): ApiPath<Uuid>,
    ApiQuery(query): ApiQuery<DanmakuExportQuery>,
) -> Response {
    if let Err(error) = state.rooms.get_room(id).await {
        return context.reject(ApiError::from(error));
    }
    let messages = match state
        .danmaku_export
        .load_messages(id, query.live_session_id)
        .await
    {
        Ok(messages) => messages,
        Err(error) => return context.reject(ApiError::from(error)),
    };
    let origin = query
        .origin
        .or_else(|| messages.iter().map(|message| message.received_at).min())
        .unwrap_or_else(Utc::now);
    let xml = export_messages_to_xml(&messages, origin);
    let filename = format!("room-{id}-danmaku.xml");
    match Response::builder()
        .status(StatusCode::OK)
        .header(CONTENT_TYPE, "application/xml; charset=utf-8")
        .header(
            CONTENT_DISPOSITION,
            format!("attachment; filename=\"{filename}\""),
        )
        .header(CACHE_CONTROL, "no-store")
        .body(Body::from(xml))
    {
        Ok(response) => response,
        Err(error) => context.reject(ApiError::internal(error)),
    }
}

/// Convert stored or provided danmaku XML to an ASS subtitle document.
#[utoipa::path(
    post,
    path = "/rooms/{id}/danmaku/ass",
    tag = "danmaku",
    params(("id" = Uuid, Path, description = "Room identifier")),
    request_body = DanmakuAssRequest,
    security(("sessionCookie" = [])),
    responses(
        (status = 200, description = "Converted ASS subtitle", body = DanmakuAssResponse),
        (status = 400, description = "Invalid danmaku or ASS configuration", body = ProblemDetails),
        (status = 401, description = "Authentication required", body = ProblemDetails),
        (status = 403, description = "Administrator access required", body = ProblemDetails),
        (status = 404, description = "Room not found", body = ProblemDetails),
        (status = 500, description = "Internal server error", body = ProblemDetails)
    )
)]
pub async fn convert_room_danmaku_to_ass(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(request): ApiJson<DanmakuAssRequest>,
) -> Response {
    if let Err(error) = state.rooms.get_room(id).await {
        return context.reject(ApiError::from(error));
    }
    let options = match request.options.clone().into_options() {
        Ok(options) => options,
        Err(detail) => {
            return context.reject(ApiError::bad_request("INVALID_DANMAKU_ASS_CONFIG", detail));
        }
    };
    let result = if let Some(xml) = request.xml.as_deref() {
        convert_xml_to_ass(xml, &options)
    } else {
        let messages = match state
            .danmaku_export
            .load_messages(id, request.live_session_id)
            .await
        {
            Ok(messages) => messages,
            Err(error) => return context.reject(ApiError::from(error)),
        };
        let origin = request
            .origin
            .or_else(|| messages.iter().map(|message| message.received_at).min())
            .unwrap_or_else(Utc::now);
        convert_messages_to_ass(&messages, origin, &options)
    };
    context.finish(
        result
            .map(|content| {
                Json(DanmakuAssResponse {
                    format: "ass".to_string(),
                    content,
                })
                .into_response()
            })
            .map_err(ApiError::from),
    )
}

/// Compute danmaku statistics for a room or live session.
#[utoipa::path(
    get,
    path = "/rooms/{id}/danmaku/statistics",
    tag = "danmaku",
    params(
        ("id" = Uuid, Path, description = "Room identifier"),
        DanmakuStatisticsQuery
    ),
    security(("sessionCookie" = [])),
    responses(
        (status = 200, description = "Computed danmaku statistics", body = DanmakuStatisticsResponse),
        (status = 400, description = "Invalid request", body = ProblemDetails),
        (status = 401, description = "Authentication required", body = ProblemDetails),
        (status = 403, description = "Administrator access required", body = ProblemDetails),
        (status = 404, description = "Room not found", body = ProblemDetails),
        (status = 500, description = "Internal server error", body = ProblemDetails)
    )
)]
pub async fn get_room_danmaku_statistics(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    ApiPath(id): ApiPath<Uuid>,
    ApiQuery(query): ApiQuery<DanmakuStatisticsQuery>,
) -> Response {
    if let Err(error) = state.rooms.get_room(id).await {
        return context.reject(ApiError::from(error));
    }
    let live_session_id = query.live_session_id;
    let options = query.into_options();
    context.finish(
        state
            .danmaku_statistics
            .statistics(id, live_session_id, &options)
            .await
            .map(|statistics| Json(DanmakuStatisticsResponse::from(statistics)).into_response())
            .map_err(ApiError::from),
    )
}
