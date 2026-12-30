//! `HS256` JWT issuer and CSPRNG refresh-token generator (zero clock skew).

use argon2::password_hash::rand_core::{OsRng, RngCore as _};
use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use chrono::{DateTime, Duration, Utc};
use jsonwebtoken::{Algorithm, DecodingKey, EncodingKey, Header, Validation, decode, encode};
use messenger_domain::error::{DomainError, DomainResult};
use messenger_domain::ids::UserId;
use messenger_server_app::ports::{AccessTokenClaims, TokenIssuer, UserRoles};
use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};
use uuid::Uuid;

use crate::security::validate_secret;

const REFRESH_TOKEN_BYTES: usize = 64;

#[derive(Debug, Serialize, Deserialize)]
struct JwtClaimsWire {
    sub: String,
    jti: String,
    iat: i64,
    exp: i64,
    rv: i32,
    adm: bool,
    hd: bool,
}

#[derive(Clone)]
pub struct JwtTokenIssuer {
    encoding_key: EncodingKey,
    decoding_key: DecodingKey,
    validation: Validation,
    access_ttl: Duration,
}

impl std::fmt::Debug for JwtTokenIssuer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("JwtTokenIssuer")
            .field("access_ttl", &self.access_ttl)
            .finish_non_exhaustive()
    }
}

impl JwtTokenIssuer {
    pub fn new(secret: &str, access_ttl_seconds: i64) -> DomainResult<Self> {
        validate_secret("JWT_SECRET", secret)?;
        if access_ttl_seconds <= 0 {
            return Err(DomainError::validation(
                "access_ttl_seconds must be positive",
            ));
        }

        let mut validation = Validation::new(Algorithm::HS256);
        validation.leeway = 0;
        validation.validate_exp = true;
        validation.required_spec_claims.insert("sub".to_owned());
        validation.required_spec_claims.insert("jti".to_owned());
        validation.required_spec_claims.insert("iat".to_owned());
        validation.required_spec_claims.insert("exp".to_owned());

        let bytes = secret.trim().as_bytes();
        Ok(Self {
            encoding_key: EncodingKey::from_secret(bytes),
            decoding_key: DecodingKey::from_secret(bytes),
            validation,
            access_ttl: Duration::seconds(access_ttl_seconds),
        })
    }
}

impl TokenIssuer for JwtTokenIssuer {
    fn issue_access_token(
        &self,
        user_id: UserId,
        role_version: i32,
        roles: UserRoles,
    ) -> DomainResult<(String, Uuid, DateTime<Utc>)> {
        let now = Utc::now();
        let expires_at = now + self.access_ttl;
        let jwt_id = Uuid::new_v4();

        let claims = JwtClaimsWire {
            sub: user_id.get().to_string(),
            jti: jwt_id.to_string(),
            iat: now.timestamp(),
            exp: expires_at.timestamp(),
            rv: role_version,
            adm: roles.is_admin,
            hd: roles.is_department_head,
        };

        let token = encode(&Header::new(Algorithm::HS256), &claims, &self.encoding_key)
            .map_err(|e| DomainError::internal(format!("failed to encode JWT: {e}")))?;

        Ok((token, jwt_id, expires_at))
    }

    fn verify_access_token(&self, token: &str) -> DomainResult<AccessTokenClaims> {
        let data = decode::<JwtClaimsWire>(token, &self.decoding_key, &self.validation)
            .map_err(|_| DomainError::unauthorized("invalid or expired access token"))?;
        let claims = data.claims;

        let user_id_raw: i64 = claims
            .sub
            .parse()
            .map_err(|_| DomainError::unauthorized("invalid subject claim"))?;
        let jwt_id = Uuid::parse_str(&claims.jti)
            .map_err(|_| DomainError::unauthorized("invalid jti claim"))?;
        let issued_at = DateTime::from_timestamp(claims.iat, 0)
            .ok_or_else(|| DomainError::unauthorized("invalid iat claim"))?;
        let expires_at = DateTime::from_timestamp(claims.exp, 0)
            .ok_or_else(|| DomainError::unauthorized("invalid exp claim"))?;

        Ok(AccessTokenClaims {
            user_id: UserId(user_id_raw),
            jwt_id,
            role_version: claims.rv,
            roles: UserRoles {
                is_admin: claims.adm,
                is_department_head: claims.hd,
            },
            issued_at,
            expires_at,
        })
    }

    fn generate_refresh_token(&self) -> (String, [u8; 32]) {
        let mut raw_bytes = [0_u8; REFRESH_TOKEN_BYTES];
        OsRng.fill_bytes(&mut raw_bytes);
        let token = URL_SAFE_NO_PAD.encode(raw_bytes);
        let hash = self.hash_token(&token);
        (token, hash)
    }

    fn hash_token(&self, raw_token: &str) -> [u8; 32] {
        let digest = Sha256::digest(raw_token.as_bytes());
        let mut out = [0_u8; 32];
        out.copy_from_slice(&digest);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jwt_roundtrip_and_refresh_hashing() -> DomainResult<()> {
        let issuer = JwtTokenIssuer::new("a1b2c3d4e5f60718293a4b5c6d7e8f90a1b2c3d4e5f60718", 900)?;
        let roles = UserRoles {
            is_admin: true,
            is_department_head: true,
        };
        let (jwt, jti, _) = issuer.issue_access_token(UserId(42), 3, roles)?;
        let claims = issuer.verify_access_token(&jwt)?;
        assert_eq!(claims.user_id, UserId(42));
        assert_eq!(claims.jwt_id, jti);
        assert_eq!(claims.role_version, 3);
        assert_eq!(claims.roles, roles);

        let (refresh, hash) = issuer.generate_refresh_token();
        assert_eq!(issuer.hash_token(&refresh), hash);
        assert_ne!(hash, [0_u8; 32]);
        Ok(())
    }
}
