//! Authentication and authorization middleware for HTTP routes.

use axum::extract::Request;
use axum::middleware::Next;
use axum::response::Response;
use tower_sessions::Session;

use crate::auth::{AuthState, UserType};
use crate::http::error::{ApiError, context_from_request};

/// Allow only requests with a valid server-side session.
pub async fn require_user(session: Session, mut request: Request, next: Next) -> Response {
    let context = context_from_request(&request);
    match AuthState::identity(&session).await {
        Ok(Some(identity)) => {
            request.extensions_mut().insert(identity);
            next.run(request).await
        }
        Ok(None) => context.reject(ApiError::unauthenticated()),
        Err(error) => context.reject(ApiError::from(error)),
    }
}

/// Allow only authenticated requests whose validated `user_type` is `admin`.
pub async fn require_admin(session: Session, mut request: Request, next: Next) -> Response {
    let context = context_from_request(&request);
    match AuthState::identity(&session).await {
        Ok(Some(identity)) if identity.user_type == Some(UserType::Admin) => {
            request.extensions_mut().insert(identity);
            next.run(request).await
        }
        Ok(Some(_)) => context.reject(ApiError::admin_required()),
        Ok(None) => context.reject(ApiError::unauthenticated()),
        Err(error) => context.reject(ApiError::from(error)),
    }
}
