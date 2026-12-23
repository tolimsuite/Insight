//! Transport-level error mapping and request correlation.

use std::error::Error as StdError;

use axum::Json;
use axum::http::{HeaderValue, Method, StatusCode, header::CONTENT_TYPE};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use insight_application::query::{MonitoringQueryError, RecordingQueryError};
use insight_application::targets::RoomServiceError;
use insight_domain::ports::RepositoryError;
use uuid::Uuid;

use crate::auth::AuthFlowError;
use crate::http::dto::ProblemDetails;

/// A transport error that is converted into an RFC 9457 response at the boundary.
#[derive(Debug)]
pub struct ApiError {
    status: StatusCode,
    code: &'static str,
    title: &'static str,
    detail: Option<String>,
    source: Option<Box<dyn StdError + Send + Sync>>,
}

impl ApiError {
    fn client(
        status: StatusCode,
        code: &'static str,
        title: &'static str,
        detail: Option<String>,
    ) -> Self {
        Self {
            status,
            code,
            title,
            detail,
            source: None,
        }
    }

    fn server(source: Box<dyn StdError + Send + Sync>) -> Self {
        Self {
            status: StatusCode::INTERNAL_SERVER_ERROR,
            code: "INTERNAL_ERROR",
            title: "Internal server error",
            detail: None,
            source: Some(source),
        }
    }

    pub(crate) fn bad_request(code: &'static str, detail: impl Into<String>) -> Self {
        Self::client(
            StatusCode::BAD_REQUEST,
            code,
            "Invalid request",
            Some(detail.into()),
        )
    }

    pub(crate) fn unauthenticated() -> Self {
        Self::client(
            StatusCode::UNAUTHORIZED,
            "AUTHENTICATION_REQUIRED",
            "Authentication required",
            Some("Sign in through BrainID OIDC to continue.".to_string()),
        )
    }

    pub(crate) fn admin_required() -> Self {
        Self::client(
            StatusCode::FORBIDDEN,
            "ADMIN_REQUIRED",
            "Administrator access required",
            Some("This operation requires the admin role.".to_string()),
        )
    }

    pub(crate) fn route_not_found() -> Self {
        Self::client(
            StatusCode::NOT_FOUND,
            "ROUTE_NOT_FOUND",
            "Route not found",
            Some("No API route matches this request.".to_string()),
        )
    }

    pub(crate) fn internal(source: impl StdError + Send + Sync + 'static) -> Self {
        Self::server(Box::new(source))
    }
}

impl From<RoomServiceError> for ApiError {
    fn from(error: RoomServiceError) -> Self {
        match error {
            RoomServiceError::Invalid(domain) => {
                let code = domain.code();
                let detail = domain.to_string();
                Self::client(
                    StatusCode::BAD_REQUEST,
                    code,
                    "Invalid room input",
                    Some(detail),
                )
            }
            RoomServiceError::NotFound => Self::client(
                StatusCode::NOT_FOUND,
                "ROOM_NOT_FOUND",
                "Room not found",
                Some("The requested room does not exist.".to_string()),
            ),
            RoomServiceError::AlreadyExists => Self::client(
                StatusCode::CONFLICT,
                "ROOM_ALREADY_EXISTS",
                "Room already exists",
                Some("A room with this platform and room identifier already exists.".to_string()),
            ),
            RoomServiceError::Repository(error) => from_repository(error),
        }
    }
}

fn from_repository(error: RepositoryError) -> ApiError {
    match &error {
        RepositoryError::AlreadyExists => ApiError::client(
            StatusCode::CONFLICT,
            "ROOM_ALREADY_EXISTS",
            "Room already exists",
            Some("A room with this platform and room identifier already exists.".to_string()),
        ),
        RepositoryError::InvalidData(_) | RepositoryError::Unavailable(_) => {
            ApiError::internal(error)
        }
        RepositoryError::LiveSessionAlreadyOpen => ApiError::client(
            StatusCode::CONFLICT,
            "LIVE_SESSION_ALREADY_OPEN",
            "Live session already open",
            Some("A live session is already open for this room.".to_string()),
        ),
    }
}

impl From<AuthFlowError> for ApiError {
    fn from(error: AuthFlowError) -> Self {
        match error {
            AuthFlowError::MissingState
            | AuthFlowError::StateMismatch
            | AuthFlowError::AudienceMismatch
            | AuthFlowError::MissingCode
            | AuthFlowError::ProviderError => Self::client(
                StatusCode::BAD_REQUEST,
                "INVALID_AUTH_CALLBACK",
                "Invalid sign-in callback",
                Some("The sign-in callback is invalid or has expired.".to_string()),
            ),
            error @ (AuthFlowError::TokenExchange(_)
            | AuthFlowError::MissingIdToken
            | AuthFlowError::InvalidIdToken(_)
            | AuthFlowError::AccessTokenMismatch) => {
                let mut api = Self::client(
                    StatusCode::UNAUTHORIZED,
                    "AUTHENTICATION_FAILED",
                    "Sign-in failed",
                    Some("Sign-in could not be completed.".to_string()),
                );
                api.source = Some(Box::new(error));
                api
            }
            AuthFlowError::Session(_) => Self::internal(error),
        }
    }
}

impl From<MonitoringQueryError> for ApiError {
    fn from(error: MonitoringQueryError) -> Self {
        match error {
            MonitoringQueryError::Invalid(domain) => Self::client(
                StatusCode::BAD_REQUEST,
                domain.code(),
                "Invalid monitoring query",
                Some(domain.to_string()),
            ),
            MonitoringQueryError::RoomNotFound => Self::client(
                StatusCode::NOT_FOUND,
                "ROOM_NOT_FOUND",
                "Room not found",
                Some("The requested room does not exist.".to_string()),
            ),
            MonitoringQueryError::Repository(error) => from_repository(error),
        }
    }
}

impl From<RecordingQueryError> for ApiError {
    fn from(error: RecordingQueryError) -> Self {
        match error {
            RecordingQueryError::Invalid(domain) => Self::client(
                StatusCode::BAD_REQUEST,
                domain.code(),
                "Invalid recording query",
                Some(domain.to_string()),
            ),
            RecordingQueryError::RoomNotFound => Self::client(
                StatusCode::NOT_FOUND,
                "ROOM_NOT_FOUND",
                "Room not found",
                Some("The requested room does not exist.".to_string()),
            ),
            RecordingQueryError::RunNotFound => Self::client(
                StatusCode::NOT_FOUND,
                "RECORDING_RUN_NOT_FOUND",
                "Recording run not found",
                Some("The requested recording run does not exist for this room.".to_string()),
            ),
            RecordingQueryError::SegmentNotFound => Self::client(
                StatusCode::NOT_FOUND,
                "RECORDING_SEGMENT_NOT_FOUND",
                "Recording segment not found",
                Some("The requested recording segment does not exist for this room.".to_string()),
            ),
            RecordingQueryError::SegmentContentNotFound => Self::client(
                StatusCode::NOT_FOUND,
                "RECORDING_SEGMENT_CONTENT_NOT_FOUND",
                "Recording segment content not found",
                Some("The stored content for this segment is missing.".to_string()),
            ),
            RecordingQueryError::SegmentNotReady => Self::client(
                StatusCode::CONFLICT,
                "RECORDING_SEGMENT_NOT_READY",
                "Recording segment is not ready",
                Some("The segment has not been uploaded successfully yet.".to_string()),
            ),
            RecordingQueryError::SegmentNotRetryable => Self::client(
                StatusCode::CONFLICT,
                "RECORDING_SEGMENT_NOT_RETRYABLE",
                "Recording segment is not retryable",
                Some("Only failed recording segments can be retried manually.".to_string()),
            ),
            RecordingQueryError::Repository(error) => from_repository(error),
            RecordingQueryError::Storage(error) => Self::internal(error),
            RecordingQueryError::Recording(error) => Self::internal(error),
        }
    }
}

/// Per-request context used for correlation and boundary logging.
#[derive(Clone, Debug)]
pub struct RequestContext {
    trace_id: String,
    method: Method,
    path: String,
}

impl RequestContext {
    /// Create a new context with a fresh trace identifier.
    pub fn new(method: Method, path: String) -> Self {
        Self {
            trace_id: Uuid::now_v7().to_string(),
            method,
            path,
        }
    }

    /// Turn a handler result into a response, logging and mapping an error once.
    pub fn finish<T: IntoResponse>(&self, result: Result<T, ApiError>) -> Response {
        match result {
            Ok(value) => value.into_response(),
            Err(error) => self.reject(error),
        }
    }

    /// Convert an API error into an RFC 9457 response.
    pub fn reject(&self, error: ApiError) -> Response {
        if error.status.is_server_error() {
            tracing::error!(
                trace_id = %self.trace_id,
                method = %self.method.as_str(),
                path = %self.path,
                code = error.code,
                error = ?error.source,
                "request failed"
            );
        } else {
            tracing::info!(
                trace_id = %self.trace_id,
                method = %self.method.as_str(),
                path = %self.path,
                code = error.code,
                "request rejected"
            );
        }

        let problem = ProblemDetails {
            type_uri: "about:blank".to_string(),
            title: error.title.to_string(),
            status: error.status.as_u16(),
            detail: error.detail,
            code: error.code.to_string(),
            trace_id: self.trace_id.clone(),
        };
        let mut response = (error.status, Json(problem)).into_response();
        response.headers_mut().insert(
            CONTENT_TYPE,
            HeaderValue::from_static("application/problem+json"),
        );
        response
    }
}

/// Attach a request context and return its trace id on every response.
pub async fn attach_request_context(mut request: axum::extract::Request, next: Next) -> Response {
    let context = RequestContext::new(request.method().clone(), request.uri().path().to_owned());
    request.extensions_mut().insert(context.clone());
    let mut response = next.run(request).await;
    if let Ok(value) = HeaderValue::from_str(&context.trace_id) {
        response.headers_mut().insert("x-request-id", value);
    }
    response
}

pub(crate) fn context_from_request(request: &axum::extract::Request) -> RequestContext {
    request
        .extensions()
        .get::<RequestContext>()
        .cloned()
        .unwrap_or_else(|| {
            RequestContext::new(request.method().clone(), request.uri().path().to_owned())
        })
}

pub(crate) fn context_from_parts(parts: &axum::http::request::Parts) -> RequestContext {
    parts
        .extensions
        .get::<RequestContext>()
        .cloned()
        .unwrap_or_else(|| RequestContext::new(parts.method.clone(), parts.uri.path().to_owned()))
}
