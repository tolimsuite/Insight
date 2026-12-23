//! WebSocket session and realtime push handling.

use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Extension, State};
use axum::response::Response;
use insight_domain::danmaku::DanmakuMessage;
use tokio::sync::broadcast;
use uuid::Uuid;

use crate::http::dto::{DanmakuMessageResponse, ProblemDetails};
use crate::http::error::{ApiError, RequestContext};
use crate::http::extract::ApiPath;
use crate::http::state::AppState;

/// Upgrade an authenticated admin request to a room's realtime danmaku stream.
#[utoipa::path(
    get,
    path = "/rooms/{id}/danmaku",
    tag = "monitoring",
    params(("id" = Uuid, Path, description = "Room identifier")),
    security(("sessionCookie" = [])),
    responses(
        (status = 101, description = "WebSocket upgrade; text messages are DanmakuMessageResponse JSON objects"),
        (status = 400, description = "Invalid request", body = ProblemDetails),
        (status = 401, description = "Authentication required", body = ProblemDetails),
        (status = 403, description = "Administrator access required", body = ProblemDetails),
        (status = 404, description = "Room not found", body = ProblemDetails),
        (status = 500, description = "Internal server error", body = ProblemDetails)
    )
)]
pub async fn stream_danmaku(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    ApiPath(id): ApiPath<Uuid>,
    upgrade: WebSocketUpgrade,
) -> Response {
    if let Err(error) = state.rooms.get_room(id).await {
        return context.reject(ApiError::from(error));
    }
    let receiver = state.danmaku_hub.subscribe();
    upgrade.on_upgrade(move |socket| stream_room_messages(socket, id, receiver))
}

async fn stream_room_messages(
    mut socket: WebSocket,
    room_id: Uuid,
    mut receiver: broadcast::Receiver<DanmakuMessage>,
) {
    loop {
        tokio::select! {
            event = receiver.recv() => match event {
                Ok(message) if message.room_id == room_id => {
                    let payload = DanmakuMessageResponse::from(message);
                    let Ok(text) = serde_json::to_string(&payload) else {
                        continue;
                    };
                    if socket.send(Message::Text(text.into())).await.is_err() {
                        break;
                    }
                }
                Ok(_) => {}
                Err(broadcast::error::RecvError::Lagged(skipped)) => {
                    tracing::warn!(%room_id, skipped, "danmaku WebSocket subscriber lagged");
                }
                Err(broadcast::error::RecvError::Closed) => break,
            },
            incoming = socket.recv() => match incoming {
                Some(Ok(Message::Close(_))) | None => break,
                Some(Ok(Message::Ping(payload))) => {
                    if socket.send(Message::Pong(payload)).await.is_err() {
                        break;
                    }
                }
                Some(Ok(_)) => {}
                Some(Err(_)) => break,
            },
        }
    }
}
