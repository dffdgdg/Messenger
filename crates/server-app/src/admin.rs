//! Admin-only user provisioning, ban/unban, role management, and password resets.

use std::sync::Arc;

use messenger_domain::error::{DomainError, DomainResult};
use messenger_domain::ids::{DepartmentId, UserId};
use messenger_domain::permissions::Actor;
use messenger_domain::validation::validate_username;

use crate::ports::{
    AdminUserRepository, AuthRepository, NewUserRecord, PasswordHasher, UserProfile,
};

const MIN_PASSWORD_LEN: usize = 8;

#[derive(Debug, Clone)]
pub struct CreateUserInput<'a> {
    pub username: &'a str,
    pub password: &'a str,
    pub surname: Option<&'a str>,
    pub name: Option<&'a str>,
    pub midname: Option<&'a str>,
    pub department_id: Option<DepartmentId>,
    pub is_admin: bool,
}

#[derive(Debug, Clone)]
pub struct AdminUserService<A, R, H> {
    admin_repo: Arc<A>,
    auth_repo: Arc<R>,
    hasher: Arc<H>,
}

impl<A, R, H> AdminUserService<A, R, H>
where
    A: AdminUserRepository,
    R: AuthRepository,
    H: PasswordHasher,
{
    pub fn new(admin_repo: Arc<A>, auth_repo: Arc<R>, hasher: Arc<H>) -> Self {
        Self {
            admin_repo,
            auth_repo,
            hasher,
        }
    }

    pub async fn create_user(
        &self,
        actor: &Actor,
        input: CreateUserInput<'_>,
    ) -> DomainResult<UserProfile> {
        ensure_admin(actor)?;
        let username = validate_username(input.username)?;
        if input.password.len() < MIN_PASSWORD_LEN {
            return Err(DomainError::validation(format!(
                "password must be at least {MIN_PASSWORD_LEN} characters"
            )));
        }
        let password_hash = self.hasher.hash_password(input.password.to_owned()).await?;
        self.admin_repo
            .create_user(&NewUserRecord {
                username: username.to_owned(),
                password_hash,
                surname: clean_opt(input.surname),
                name: clean_opt(input.name),
                midname: clean_opt(input.midname),
                department_id: input.department_id,
                is_admin: input.is_admin,
            })
            .await
    }

    pub async fn set_banned(
        &self,
        actor: &Actor,
        target_user_id: UserId,
        is_banned: bool,
    ) -> DomainResult<UserProfile> {
        ensure_admin(actor)?;
        if is_banned && actor.user_id == target_user_id {
            return Err(DomainError::validation(
                "administrators cannot ban themselves",
            ));
        }
        self.admin_repo
            .set_banned_and_revoke(target_user_id, is_banned)
            .await
    }

    pub async fn set_admin(
        &self,
        actor: &Actor,
        target_user_id: UserId,
        is_admin: bool,
    ) -> DomainResult<UserProfile> {
        ensure_admin(actor)?;
        if !is_admin && actor.user_id == target_user_id {
            return Err(DomainError::validation(
                "administrators cannot remove their own admin role",
            ));
        }
        self.admin_repo
            .set_admin_and_bump_role(target_user_id, is_admin)
            .await
    }

    pub async fn reset_password(
        &self,
        actor: &Actor,
        target_user_id: UserId,
        new_password: &str,
    ) -> DomainResult<()> {
        ensure_admin(actor)?;
        if new_password.len() < MIN_PASSWORD_LEN {
            return Err(DomainError::validation(format!(
                "password must be at least {MIN_PASSWORD_LEN} characters"
            )));
        }
        let hash = self.hasher.hash_password(new_password.to_owned()).await?;
        self.auth_repo
            .update_password_and_revoke_all(target_user_id, &hash)
            .await
    }

    pub async fn update_user(
        &self,
        actor: &Actor,
        target_user_id: UserId,
        surname: Option<&str>,
        name: Option<&str>,
        midname: Option<&str>,
        department_id: Option<Option<DepartmentId>>,
    ) -> DomainResult<UserProfile> {
        ensure_admin(actor)?;
        self.admin_repo
            .update_user(
                target_user_id,
                surname.map(str::trim),
                name.map(str::trim),
                midname.map(str::trim),
                department_id,
            )
            .await
    }
}

fn ensure_admin(actor: &Actor) -> DomainResult<()> {
    if actor.is_admin {
        Ok(())
    } else {
        Err(DomainError::forbidden("administrator privileges required"))
    }
}

fn clean_opt(raw: Option<&str>) -> Option<String> {
    raw.map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}
