//! Extractors that convert framework rejections into the shared API error envelope.

use axum::Json;
use axum::extract::{FromRequest, FromRequestParts, Path, Query, Request};
use axum::http::request::Parts;
use axum::response::Response;
use serde::de::DeserializeOwned;

use crate::http::error::{ApiError, context_from_parts, context_from_request};

/// JSON body extractor with an RFC 9457 rejection response.
pub struct ApiJson<T>(pub T);

impl<S, T> FromRequest<S> for ApiJson<T>
where
    S: Send + Sync,
    T: DeserializeOwned + Send,
{
    type Rejection = Response;

    async fn from_request(req: Request, state: &S) -> Result<Self, Self::Rejection> {
        let context = context_from_request(&req);
        Json::<T>::from_request(req, state)
            .await
            .map(|Json(value)| Self(value))
            .map_err(|_| {
                context.reject(ApiError::bad_request(
                    "INVALID_JSON_BODY",
                    "The JSON request body is invalid.",
                ))
            })
    }
}

/// Query-string extractor with an RFC 9457 rejection response.
pub struct ApiQuery<T>(pub T);

impl<S, T> FromRequestParts<S> for ApiQuery<T>
where
    S: Send + Sync,
    T: DeserializeOwned + Send,
{
    type Rejection = Response;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        let context = context_from_parts(parts);
        Query::<T>::from_request_parts(parts, state)
            .await
            .map(|Query(value)| Self(value))
            .map_err(|_| {
                context.reject(ApiError::bad_request(
                    "INVALID_QUERY_PARAMETERS",
                    "The query parameters are invalid.",
                ))
            })
    }
}

/// Path-parameter extractor with an RFC 9457 rejection response.
pub struct ApiPath<T>(pub T);

impl<S, T> FromRequestParts<S> for ApiPath<T>
where
    S: Send + Sync,
    T: DeserializeOwned + Send,
{
    type Rejection = Response;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        let context = context_from_parts(parts);
        Path::<T>::from_request_parts(parts, state)
            .await
            .map(|Path(value)| Self(value))
            .map_err(|_| {
                context.reject(ApiError::bad_request(
                    "INVALID_PATH_PARAMETER",
                    "The path parameter is invalid.",
                ))
            })
    }
}
