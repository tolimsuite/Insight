//! HTTP route definitions.

use axum::{Router, routing::get};
use tower_http::trace::TraceLayer;

use crate::http::handlers::health;

/// Every business route lives below this prefix.
pub const API_PREFIX: &str = "/apis/insight.tolim.cn/v1";

/// Build the HTTP application router.
pub fn router() -> Router {
    Router::new()
        .nest(API_PREFIX, api_routes())
        .layer(TraceLayer::new_for_http())
}

fn api_routes() -> Router {
    Router::new().route("/health", get(health))
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::{Body, to_bytes};
    use axum::http::{Request, StatusCode};
    use tower::ServiceExt;

    #[tokio::test]
    async fn health_is_mounted_under_the_api_prefix() {
        let request = Request::builder()
            .uri(format!("{API_PREFIX}/health"))
            .body(Body::empty())
            .expect("valid HTTP request");
        let response = router().oneshot(request).await.expect("router responds");
        assert_eq!(response.status(), StatusCode::OK);

        let body = to_bytes(response.into_body(), usize::MAX)
            .await
            .expect("response body is readable");
        let payload: serde_json::Value =
            serde_json::from_slice(&body).expect("response is valid JSON");
        assert_eq!(payload["status"], "ok");
    }

    #[tokio::test]
    async fn health_is_not_served_without_the_prefix() {
        let request = Request::builder()
            .uri("/health")
            .body(Body::empty())
            .expect("valid HTTP request");
        let response = router().oneshot(request).await.expect("router responds");
        assert_eq!(response.status(), StatusCode::NOT_FOUND);
    }
}
