//! Authentication and authorization middleware for HTTP routes.

use std::sync::Arc;

use axum::Extension;
use axum::extract::Request;
use axum::http::{HeaderMap, header};
use axum::middleware::Next;
use axum::response::Response;
use insight_application::endpoint::{EndpointService, EndpointServiceError};
use tower_sessions::Session;
use uuid::Uuid;

use crate::auth::{AuthState, UserType};
use crate::http::error::{ApiError, context_from_request};

/// Authenticated agent device identity inserted by [`require_device`].
#[derive(Debug, Clone, Copy)]
pub struct DeviceIdentity {
    /// Authenticated device identifier.
    pub device_id: Uuid,
}

/// Allow only agent requests carrying a valid device bearer token.
pub async fn require_device(
    Extension(endpoint): Extension<Arc<EndpointService>>,
    mut request: Request,
    next: Next,
) -> Response {
    let context = context_from_request(&request);
    let Some(token) = bearer_token(request.headers()) else {
        return context.reject(ApiError::from(EndpointServiceError::InvalidDeviceToken));
    };
    match endpoint.authenticate_device(token).await {
        Ok(device) => {
            request.extensions_mut().insert(DeviceIdentity {
                device_id: device.id,
            });
            next.run(request).await
        }
        Err(error) => context.reject(ApiError::from(error)),
    }
}

fn bearer_token(headers: &HeaderMap) -> Option<&str> {
    let value = headers.get(header::AUTHORIZATION)?.to_str().ok()?;
    let (scheme, token) = value.split_once(' ')?;
    if !scheme.eq_ignore_ascii_case("Bearer") || token.is_empty() || token.contains(' ') {
        return None;
    }
    Some(token)
}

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
