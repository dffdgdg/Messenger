use axum::extract::FromRequestParts;
use axum::http::header;
use axum::http::request::Parts;
use messenger_domain::error::DomainError;
use messenger_server_app::ports::{AccessTokenClaims, TokenIssuer as _};

use crate::error::ApiError;
use crate::state::AppState;

/// Authenticated request principal extracted from `Authorization: Bearer <jwt>`.
#[derive(Debug, Clone)]
pub struct CurrentUser(pub AccessTokenClaims);

impl FromRequestParts<AppState> for CurrentUser {
    type Rejection = ApiError;

    fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> impl std::future::Future<Output = Result<Self, Self::Rejection>> + Send {
        let result = (|| {
            let header_val = parts
                .headers
                .get(header::AUTHORIZATION)
                .and_then(|v| v.to_str().ok())
                .ok_or_else(|| {
                    ApiError(DomainError::unauthorized("missing Authorization header"))
                })?;

            let token = header_val.strip_prefix("Bearer ").ok_or_else(|| {
                ApiError(DomainError::unauthorized("expected Bearer access token"))
            })?;

            let claims = state.tokens.verify_access_token(token)?;
            Ok(Self(claims))
        })();

        std::future::ready(result)
    }
}
