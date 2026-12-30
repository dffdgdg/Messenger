//! Authentication use-cases with atomic refresh rotation, reuse detection, and single-use WS tickets.

use std::sync::Arc;

use chrono::{DateTime, Duration, Utc};
use messenger_domain::error::{DomainError, DomainResult};
use messenger_domain::ids::UserId;
use messenger_domain::validation::validate_password;
use uuid::Uuid;

use crate::ports::{
    AuthRepository, NewRefreshToken, PasswordHasher, RefreshRotationOutcome, TokenIssuer,
    UserProfile, WsTicket, WsTicketStore,
};

#[derive(Debug, Clone, Copy)]
pub struct AuthConfig {
    pub refresh_ttl_days: i64,
    pub max_active_sessions: usize,
    pub ws_ticket_ttl_seconds: u64,
}

impl Default for AuthConfig {
    fn default() -> Self {
        Self {
            refresh_ttl_days: 30,
            max_active_sessions: 5,
            ws_ticket_ttl_seconds: 30,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthSessionResult {
    pub access_token: String,
    pub access_expires_at: DateTime<Utc>,
    pub refresh_token: String,
    pub refresh_expires_at: DateTime<Utc>,
    pub user: UserProfile,
}

#[derive(Debug, Clone)]
pub struct AuthService<R, H, T, W> {
    repo: Arc<R>,
    hasher: Arc<H>,
    tokens: Arc<T>,
    ws_tickets: Arc<W>,
    config: AuthConfig,
}

impl<R, H, T, W> AuthService<R, H, T, W>
where
    R: AuthRepository,
    H: PasswordHasher,
    T: TokenIssuer,
    W: WsTicketStore,
{
    pub fn new(
        repo: Arc<R>,
        hasher: Arc<H>,
        tokens: Arc<T>,
        ws_tickets: Arc<W>,
        config: AuthConfig,
    ) -> Self {
        Self {
            repo,
            hasher,
            tokens,
            ws_tickets,
            config,
        }
    }

    pub async fn login(&self, username: &str, password: &str) -> DomainResult<AuthSessionResult> {
        let trimmed = username.trim();
        if trimmed.is_empty() || password.is_empty() {
            return Err(DomainError::validation(
                "username and password are required",
            ));
        }

        let Some(record) = self.repo.find_user_for_login(trimmed).await? else {
            self.hasher.verify_dummy(password.to_owned()).await?;
            return Err(DomainError::unauthorized("invalid username or password"));
        };

        let valid = self
            .hasher
            .verify_password(password.to_owned(), record.password_hash)
            .await?;
        if !valid {
            return Err(DomainError::unauthorized("invalid username or password"));
        }

        if record.profile.is_banned {
            return Err(DomainError::forbidden("account is banned"));
        }

        let (access_token, jwt_id, access_expires_at) = self.tokens.issue_access_token(
            record.profile.id,
            record.profile.role_version,
            record.profile.roles,
        )?;
        let (refresh_token, token_hash) = self.tokens.generate_refresh_token();
        let refresh_expires_at = Utc::now() + Duration::days(self.config.refresh_ttl_days);

        let new_token = NewRefreshToken {
            token_hash,
            jwt_id,
            family_id: Uuid::new_v4(),
            expires_at: refresh_expires_at,
        };
        self.repo
            .create_session_token(
                record.profile.id,
                &new_token,
                self.config.max_active_sessions,
            )
            .await?;

        Ok(AuthSessionResult {
            access_token,
            access_expires_at,
            refresh_token,
            refresh_expires_at,
            user: record.profile,
        })
    }

    pub async fn refresh(&self, raw_refresh_token: &str) -> DomainResult<AuthSessionResult> {
        if raw_refresh_token.trim().is_empty() {
            return Err(DomainError::unauthorized("missing refresh token"));
        }

        let old_hash = self.tokens.hash_token(raw_refresh_token);
        let (new_refresh_token, new_token_hash) = self.tokens.generate_refresh_token();
        let new_jwt_id = Uuid::new_v4();
        let new_expires_at = Utc::now() + Duration::days(self.config.refresh_ttl_days);

        let outcome = self
            .repo
            .rotate_refresh_token(old_hash, new_jwt_id, new_token_hash, new_expires_at)
            .await?;

        match outcome {
            RefreshRotationOutcome::Rotated { profile, .. } => {
                // Re-issued access token always reflects fresh DB roles and role_version.
                let (access_token, _, access_expires_at) = self.tokens.issue_access_token(
                    profile.id,
                    profile.role_version,
                    profile.roles,
                )?;
                Ok(AuthSessionResult {
                    access_token,
                    access_expires_at,
                    refresh_token: new_refresh_token,
                    refresh_expires_at: new_expires_at,
                    user: profile,
                })
            }
            RefreshRotationOutcome::ReuseDetected => Err(DomainError::unauthorized(
                "refresh token reuse detected; session revoked",
            )),
            RefreshRotationOutcome::UserBanned => Err(DomainError::forbidden("account is banned")),
            RefreshRotationOutcome::InvalidOrExpired => Err(DomainError::unauthorized(
                "invalid or expired refresh token",
            )),
        }
    }

    pub async fn logout(&self, raw_refresh_token: Option<&str>) -> DomainResult<()> {
        if let Some(raw) = raw_refresh_token
            && !raw.trim().is_empty()
        {
            let hash = self.tokens.hash_token(raw);
            self.repo.revoke_family_by_hash(hash).await?;
        }
        Ok(())
    }

    pub async fn change_password(
        &self,
        user_id: UserId,
        current_password: &str,
        new_password: &str,
    ) -> DomainResult<()> {
        validate_password(new_password)?;

        let profile = self
            .repo
            .find_user_profile(user_id)
            .await?
            .ok_or_else(|| DomainError::not_found("user not found"))?;
        let record = self
            .repo
            .find_user_for_login(&profile.username)
            .await?
            .ok_or_else(|| DomainError::not_found("user not found"))?;

        let valid = self
            .hasher
            .verify_password(current_password.to_owned(), record.password_hash)
            .await?;
        if !valid {
            return Err(DomainError::unauthorized("current password is incorrect"));
        }

        let new_hash = self.hasher.hash_password(new_password.to_owned()).await?;
        self.repo
            .update_password_and_revoke_all(user_id, &new_hash)
            .await
    }

    pub async fn get_me(&self, user_id: UserId) -> DomainResult<UserProfile> {
        self.repo
            .find_user_profile(user_id)
            .await?
            .ok_or_else(|| DomainError::not_found("user not found"))
    }

    pub async fn issue_ws_ticket(&self, user_id: UserId) -> DomainResult<WsTicket> {
        self.ws_tickets
            .issue_ticket(user_id, self.config.ws_ticket_ttl_seconds)
            .await
    }

    pub async fn list_active_sessions(
        &self,
        user_id: UserId,
        raw_refresh_token: Option<&str>,
    ) -> DomainResult<(Vec<crate::ports::ActiveSessionRecord>, Option<uuid::Uuid>)> {
        let current_family = match raw_refresh_token.map(str::trim).filter(|s| !s.is_empty()) {
            Some(raw) => {
                let hash = self.tokens.hash_token(raw);
                self.repo.find_family_id_by_hash(user_id, hash).await?
            }
            None => None,
        };
        let sessions = self.repo.list_active_sessions(user_id).await?;
        Ok((sessions, current_family))
    }

    pub async fn revoke_other_sessions(
        &self,
        user_id: UserId,
        raw_refresh_token: Option<&str>,
    ) -> DomainResult<u64> {
        let raw = raw_refresh_token
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| DomainError::unauthorized("missing current refresh session"))?;
        let hash = self.tokens.hash_token(raw);
        let current_family = self
            .repo
            .find_family_id_by_hash(user_id, hash)
            .await?
            .ok_or_else(|| DomainError::unauthorized("current session not recognized"))?;
        self.repo
            .revoke_other_sessions(user_id, current_family)
            .await
    }

    pub async fn revoke_session(&self, user_id: UserId, family_id: uuid::Uuid) -> DomainResult<()> {
        let revoked = self.repo.revoke_session_family(user_id, family_id).await?;
        if !revoked {
            return Err(DomainError::not_found("session not found"));
        }
        Ok(())
    }
}
