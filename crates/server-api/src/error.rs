use axum::Json;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use messenger_domain::error::DomainError;
use messenger_protocol::error::{ApiErrorCode, ProblemDetails};
use std::collections::BTreeMap;

/// Bridges `DomainError` directly to RFC-9457-style `ProblemDetails` JSON responses.
#[derive(Debug)]
pub struct ApiError(pub DomainError);

impl From<DomainError> for ApiError {
    fn from(err: DomainError) -> Self {
        Self(err)
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let (status, code, message) = match self.0 {
            DomainError::Validation(m) => (StatusCode::BAD_REQUEST, ApiErrorCode::Validation, m),
            DomainError::Unauthorized(m) => {
                (StatusCode::UNAUTHORIZED, ApiErrorCode::Unauthorized, m)
            }
            DomainError::Forbidden(m) => (StatusCode::FORBIDDEN, ApiErrorCode::Forbidden, m),
            DomainError::NotFound(m) => (StatusCode::NOT_FOUND, ApiErrorCode::NotFound, m),
            DomainError::Conflict(m) => (StatusCode::CONFLICT, ApiErrorCode::Conflict, m),
            DomainError::Internal(_) => (
                StatusCode::INTERNAL_SERVER_ERROR,
                ApiErrorCode::Internal,
                "internal server error".to_owned(),
            ),
        };

        let body = ProblemDetails {
            code,
            message,
            field_errors: BTreeMap::new(),
            request_id: None,
        };

        (status, Json(body)).into_response()
    }
}
