//! HTTP handlers for notification channels, events, deliveries, and stats.

use axum::Json;
use axum::extract::{Extension, State};
use axum::http::header::LOCATION;
use axum::http::{HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use chrono::Utc;
use uuid::Uuid;

use insight_application::notification::NotificationError;
use insight_application::targets::{DEFAULT_PAGE_SIZE, PageRequest, RoomServiceError};

use crate::http::dto::{
    ListRoomsQuery, NotificationChannelListResponse, NotificationChannelRequest,
    NotificationChannelResponse, NotificationDeliveryListResponse, NotificationDeliveryQuery,
    NotificationDeliveryResponse, NotificationEventListResponse, NotificationEventResponse,
    NotificationStatsResponse, ProblemDetails,
};
use crate::http::error::{ApiError, RequestContext};
use crate::http::extract::{ApiJson, ApiPath, ApiQuery};
use crate::http::router::API_PREFIX;
use crate::http::state::AppState;

fn page_request(query: &ListRoomsQuery) -> Result<(PageRequest, u64, u32, u32), ApiError> {
    let page = PageRequest::new(
        query.page.unwrap_or(1),
        query.size.unwrap_or(DEFAULT_PAGE_SIZE),
    )
    .map_err(|error| ApiError::from(RoomServiceError::Invalid(error)))?;
    Ok((page, page.offset(), page.page(), page.size()))
}

/// List notification channels.
#[utoipa::path(
    get,
    path = "/notifications/channels",
    tag = "notifications",
    params(ListRoomsQuery),
    security(("sessionCookie" = [])),
    responses(
        (status = 200, description = "A page of notification channels", body = NotificationChannelListResponse),
        (status = 400, description = "Invalid request", body = ProblemDetails),
        (status = 401, description = "Authentication required", body = ProblemDetails),
        (status = 403, description = "Administrator access required", body = ProblemDetails),
        (status = 500, description = "Internal server error", body = ProblemDetails)
    )
)]
pub async fn list_notification_channels(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    ApiQuery(query): ApiQuery<ListRoomsQuery>,
) -> Response {
    let (page, offset, page_number, size) = match page_request(&query) {
        Ok(page) => page,
        Err(error) => return context.reject(error),
    };
    let channels = match state.notifications.list_channels().await {
        Ok(channels) => channels,
        Err(error) => return context.reject(ApiError::from(error)),
    };
    let total = channels.len() as u64;
    let offset = usize::try_from(offset).unwrap_or(usize::MAX);
    let items = channels
        .into_iter()
        .skip(offset)
        .take(page.size() as usize)
        .map(NotificationChannelResponse::from)
        .collect();
    Json(NotificationChannelListResponse {
        items,
        total,
        page: page_number,
        size,
    })
    .into_response()
}

/// Create a notification channel.
#[utoipa::path(
    post,
    path = "/notifications/channels",
    tag = "notifications",
    request_body = NotificationChannelRequest,
    security(("sessionCookie" = [])),
    responses(
        (status = 201, description = "Channel created", body = NotificationChannelResponse),
        (status = 400, description = "Invalid notification channel", body = ProblemDetails),
        (status = 401, description = "Authentication required", body = ProblemDetails),
        (status = 403, description = "Administrator access required", body = ProblemDetails),
        (status = 500, description = "Internal server error", body = ProblemDetails)
    )
)]
pub async fn create_notification_channel(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    ApiJson(request): ApiJson<NotificationChannelRequest>,
) -> Response {
    let channel = match request.into_channel(Utc::now(), None) {
        Ok(channel) => channel,
        Err(detail) => {
            return context.reject(ApiError::bad_request(
                "INVALID_NOTIFICATION_CHANNEL",
                detail,
            ));
        }
    };
    if let Err(error) = state.notifications.upsert_channel(&channel).await {
        return context.reject(ApiError::from(error));
    }
    let location = format!("{API_PREFIX}/notifications/channels/{}", channel.id);
    let mut response = (
        StatusCode::CREATED,
        Json(NotificationChannelResponse::from(channel)),
    )
        .into_response();
    response.headers_mut().insert(
        LOCATION,
        HeaderValue::from_str(&location).expect("channel location is a valid header value"),
    );
    response
}

/// Update a notification channel, preserving omitted or blank secrets.
#[utoipa::path(
    put,
    path = "/notifications/channels/{id}",
    tag = "notifications",
    params(("id" = Uuid, Path, description = "Channel identifier")),
    request_body = NotificationChannelRequest,
    security(("sessionCookie" = [])),
    responses(
        (status = 200, description = "Channel updated", body = NotificationChannelResponse),
        (status = 400, description = "Invalid notification channel", body = ProblemDetails),
        (status = 401, description = "Authentication required", body = ProblemDetails),
        (status = 403, description = "Administrator access required", body = ProblemDetails),
        (status = 404, description = "Channel not found", body = ProblemDetails),
        (status = 500, description = "Internal server error", body = ProblemDetails)
    )
)]
pub async fn update_notification_channel(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(request): ApiJson<NotificationChannelRequest>,
) -> Response {
    let existing = match state.notifications.find_channel(id).await {
        Ok(Some(channel)) => channel,
        Ok(None) => return context.reject(ApiError::from(NotificationError::ChannelNotFound)),
        Err(error) => return context.reject(ApiError::from(error)),
    };
    let channel = match request.into_channel(Utc::now(), Some(&existing)) {
        Ok(channel) => channel,
        Err(detail) => {
            return context.reject(ApiError::bad_request(
                "INVALID_NOTIFICATION_CHANNEL",
                detail,
            ));
        }
    };
    context.finish(
        state
            .notifications
            .upsert_channel(&channel)
            .await
            .map(|()| Json(NotificationChannelResponse::from(channel)).into_response())
            .map_err(ApiError::from),
    )
}

/// Delete a notification channel.
#[utoipa::path(
    delete,
    path = "/notifications/channels/{id}",
    tag = "notifications",
    params(("id" = Uuid, Path, description = "Channel identifier")),
    security(("sessionCookie" = [])),
    responses(
        (status = 204, description = "Channel deleted"),
        (status = 400, description = "Invalid request", body = ProblemDetails),
        (status = 401, description = "Authentication required", body = ProblemDetails),
        (status = 403, description = "Administrator access required", body = ProblemDetails),
        (status = 404, description = "Channel not found", body = ProblemDetails),
        (status = 500, description = "Internal server error", body = ProblemDetails)
    )
)]
pub async fn delete_notification_channel(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    ApiPath(id): ApiPath<Uuid>,
) -> Response {
    match state.notifications.delete_channel(id).await {
        Ok(true) => StatusCode::NO_CONTENT.into_response(),
        Ok(false) => context.reject(ApiError::from(NotificationError::ChannelNotFound)),
        Err(error) => context.reject(ApiError::from(error)),
    }
}

/// Send a test notification directly to one channel.
#[utoipa::path(
    post,
    path = "/notifications/channels/{id}/test",
    tag = "notifications",
    params(("id" = Uuid, Path, description = "Channel identifier")),
    security(("sessionCookie" = [])),
    responses(
        (status = 200, description = "Test delivery result", body = NotificationDeliveryResponse),
        (status = 400, description = "Invalid request", body = ProblemDetails),
        (status = 401, description = "Authentication required", body = ProblemDetails),
        (status = 403, description = "Administrator access required", body = ProblemDetails),
        (status = 404, description = "Channel not found", body = ProblemDetails),
        (status = 409, description = "Channel is disabled", body = ProblemDetails),
        (status = 502, description = "Test delivery failed", body = ProblemDetails),
        (status = 500, description = "Internal server error", body = ProblemDetails)
    )
)]
pub async fn test_notification_channel(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    ApiPath(id): ApiPath<Uuid>,
) -> Response {
    context.finish(
        state
            .notifications
            .test_channel(id, Utc::now())
            .await
            .map(|attempt| Json(NotificationDeliveryResponse::from(attempt)).into_response())
            .map_err(ApiError::from),
    )
}

/// List logged notification events, newest first.
#[utoipa::path(
    get,
    path = "/notifications/events",
    tag = "notifications",
    params(ListRoomsQuery),
    security(("sessionCookie" = [])),
    responses(
        (status = 200, description = "A page of notification events", body = NotificationEventListResponse),
        (status = 400, description = "Invalid request", body = ProblemDetails),
        (status = 401, description = "Authentication required", body = ProblemDetails),
        (status = 403, description = "Administrator access required", body = ProblemDetails),
        (status = 500, description = "Internal server error", body = ProblemDetails)
    )
)]
pub async fn list_notification_events(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    ApiQuery(query): ApiQuery<ListRoomsQuery>,
) -> Response {
    let (page, offset, page_number, size) = match page_request(&query) {
        Ok(page) => page,
        Err(error) => return context.reject(error),
    };
    let limit = page.size() + 1;
    let mut events = match state.notifications.list_events(limit, offset).await {
        Ok(events) => events,
        Err(error) => return context.reject(ApiError::from(error)),
    };
    let has_more = events.len() > page.size() as usize;
    events.truncate(page.size() as usize);
    Json(NotificationEventListResponse {
        items: events
            .into_iter()
            .map(NotificationEventResponse::from)
            .collect(),
        page: page_number,
        size,
        has_more,
    })
    .into_response()
}

/// Return one logged notification event.
#[utoipa::path(
    get,
    path = "/notifications/events/{id}",
    tag = "notifications",
    params(("id" = Uuid, Path, description = "Notification event identifier")),
    security(("sessionCookie" = [])),
    responses(
        (status = 200, description = "A notification event", body = NotificationEventResponse),
        (status = 400, description = "Invalid request", body = ProblemDetails),
        (status = 401, description = "Authentication required", body = ProblemDetails),
        (status = 403, description = "Administrator access required", body = ProblemDetails),
        (status = 404, description = "Event not found", body = ProblemDetails),
        (status = 500, description = "Internal server error", body = ProblemDetails)
    )
)]
pub async fn get_notification_event(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    ApiPath(id): ApiPath<Uuid>,
) -> Response {
    match state.notifications.find_event(id).await {
        Ok(Some(event)) => Json(NotificationEventResponse::from(event)).into_response(),
        Ok(None) => context.reject(ApiError::notification_event_not_found()),
        Err(error) => context.reject(ApiError::from(error)),
    }
}

/// List notification delivery attempts, newest first.
#[utoipa::path(
    get,
    path = "/notifications/deliveries",
    tag = "notifications",
    params(NotificationDeliveryQuery),
    security(("sessionCookie" = [])),
    responses(
        (status = 200, description = "A page of notification deliveries", body = NotificationDeliveryListResponse),
        (status = 400, description = "Invalid request", body = ProblemDetails),
        (status = 401, description = "Authentication required", body = ProblemDetails),
        (status = 403, description = "Administrator access required", body = ProblemDetails),
        (status = 500, description = "Internal server error", body = ProblemDetails)
    )
)]
pub async fn list_notification_deliveries(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    ApiQuery(query): ApiQuery<NotificationDeliveryQuery>,
) -> Response {
    let page_query = ListRoomsQuery {
        page: query.page,
        size: query.size,
    };
    let (page, offset, page_number, size) = match page_request(&page_query) {
        Ok(page) => page,
        Err(error) => return context.reject(error),
    };
    let limit = page.size() + 1;
    let mut deliveries = match state
        .notifications
        .list_deliveries(query.event_id, limit, offset)
        .await
    {
        Ok(deliveries) => deliveries,
        Err(error) => return context.reject(ApiError::from(error)),
    };
    let has_more = deliveries.len() > page.size() as usize;
    deliveries.truncate(page.size() as usize);
    Json(NotificationDeliveryListResponse {
        items: deliveries
            .into_iter()
            .map(NotificationDeliveryResponse::from)
            .collect(),
        page: page_number,
        size,
        has_more,
    })
    .into_response()
}

/// Return aggregate notification counters.
#[utoipa::path(
    get,
    path = "/notifications/stats",
    tag = "notifications",
    security(("sessionCookie" = [])),
    responses(
        (status = 200, description = "Notification counters", body = NotificationStatsResponse),
        (status = 401, description = "Authentication required", body = ProblemDetails),
        (status = 403, description = "Administrator access required", body = ProblemDetails),
        (status = 500, description = "Internal server error", body = ProblemDetails)
    )
)]
pub async fn get_notification_stats(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
) -> Response {
    context.finish(
        state
            .notifications
            .stats()
            .await
            .map(|stats| Json(NotificationStatsResponse::from(stats)).into_response())
            .map_err(ApiError::from),
    )
}
