//! PostgreSQL (`sqlx`) implementation of [`AuthRepository`] with strict transaction safety.

use chrono::{DateTime, Utc};
use messenger_domain::error::{DomainError, DomainResult};
use messenger_domain::ids::{DepartmentId, UserId};
use messenger_server_app::ports::{
    AdminUserRepository, AuthRepository, NewRefreshToken, NewUserRecord, RefreshRotationOutcome,
    UserAuthRecord, UserProfile, UserRoles,
};
use sqlx::{PgPool, Postgres, Row, Transaction};
use uuid::Uuid;

use crate::db_types::DbUserStatusType;

#[derive(Debug, Clone)]
pub struct PgAuthRepository {
    pool: PgPool,
}

impl PgAuthRepository {
    pub const fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    #[expect(
        clippy::needless_pass_by_value,
        reason = "passed directly to Result::map_err"
    )]
    fn map_db_err(err: sqlx::Error) -> DomainError {
        tracing::error!(error = %err, "database error in PgAuthRepository");
        DomainError::internal("database operation failed")
    }

    fn row_to_profile(row: &sqlx::postgres::PgRow) -> Result<UserProfile, sqlx::Error> {
        let status: DbUserStatusType = row.try_get("status_type")?;
        let dept_id: Option<i64> = row.try_get("department_id")?;
        Ok(UserProfile {
            id: UserId(row.try_get("id")?),
            username: row.try_get("username")?,
            surname: row.try_get("surname")?,
            name: row.try_get("name")?,
            midname: row.try_get("midname")?,
            department_id: dept_id.map(DepartmentId),
            avatar_key: row.try_get("avatar_key")?,
            status_type: status.into(),
            status_expires_at: row.try_get("status_expires_at")?,
            last_online_at: row.try_get("last_online_at")?,
            is_banned: row.try_get("is_banned")?,
            role_version: row.try_get("role_version")?,
            roles: UserRoles {
                is_admin: row.try_get("is_admin")?,
                is_department_head: row.try_get("is_department_head")?,
            },
        })
    }

    async fn fetch_profile_in_tx(
        tx: &mut Transaction<'_, Postgres>,
        user_id: UserId,
    ) -> DomainResult<Option<UserProfile>> {
        let row = sqlx::query(
            r"
            SELECT
                u.id,
                u.username,
                u.surname,
                u.name,
                u.midname,
                u.department_id,
                u.avatar_key,
                CASE
                    WHEN EXISTS (SELECT 1 FROM departments ad WHERE ad.is_admin_department = true)
                    THEN COALESCE(
                        (SELECT ad.is_admin_department FROM departments ad WHERE ad.id = u.department_id),
                        false
                    )
                    ELSE u.is_admin
                END AS is_admin,
                u.is_banned,
                u.role_version,
                u.status_type,
                u.status_expires_at,
                u.last_online_at,
                EXISTS (
                    SELECT 1 FROM departments d WHERE d.head_id = u.id
                ) AS is_department_head
            FROM users u
            WHERE u.id = $1
            ",
        )
        .bind(user_id.get())
        .fetch_optional(&mut **tx)
        .await
        .map_err(Self::map_db_err)?;

        row.as_ref()
            .map(Self::row_to_profile)
            .transpose()
            .map_err(Self::map_db_err)
    }

    async fn revoke_family_in_tx(
        tx: &mut Transaction<'_, Postgres>,
        family_id: Uuid,
    ) -> DomainResult<()> {
        sqlx::query(
            r"
            UPDATE refresh_tokens
            SET revoked_at = now()
            WHERE family_id = $1 AND revoked_at IS NULL
            ",
        )
        .bind(family_id)
        .execute(&mut **tx)
        .await
        .map_err(Self::map_db_err)?;
        Ok(())
    }

    async fn revoke_all_user_tokens_in_tx(
        tx: &mut Transaction<'_, Postgres>,
        user_id: UserId,
    ) -> DomainResult<()> {
        sqlx::query(
            r"
            UPDATE refresh_tokens
            SET revoked_at = now()
            WHERE user_id = $1 AND revoked_at IS NULL
            ",
        )
        .bind(user_id.get())
        .execute(&mut **tx)
        .await
        .map_err(Self::map_db_err)?;
        Ok(())
    }
}

impl AuthRepository for PgAuthRepository {
    async fn find_user_for_login(&self, username: &str) -> DomainResult<Option<UserAuthRecord>> {
        let row = sqlx::query(
            r"
            SELECT
                u.id,
                u.username,
                u.surname,
                u.name,
                u.midname,
                u.department_id,
                u.avatar_key,
                u.password_hash,
                CASE
                    WHEN EXISTS (SELECT 1 FROM departments ad WHERE ad.is_admin_department = true)
                    THEN COALESCE(
                        (SELECT ad.is_admin_department FROM departments ad WHERE ad.id = u.department_id),
                        false
                    )
                    ELSE u.is_admin
                END AS is_admin,
                u.is_banned,
                u.role_version,
                u.status_type,
                u.status_expires_at,
                u.last_online_at,
                EXISTS (
                    SELECT 1 FROM departments d WHERE d.head_id = u.id
                ) AS is_department_head
            FROM users u
            WHERE lower(u.username) = lower($1)
            ",
        )
        .bind(username)
        .fetch_optional(&self.pool)
        .await
        .map_err(Self::map_db_err)?;

        let Some(row) = row else {
            return Ok(None);
        };

        let profile = Self::row_to_profile(&row).map_err(Self::map_db_err)?;
        let password_hash: String = row.try_get("password_hash").map_err(Self::map_db_err)?;
        Ok(Some(UserAuthRecord {
            profile,
            password_hash,
        }))
    }

    async fn find_user_profile(&self, user_id: UserId) -> DomainResult<Option<UserProfile>> {
        let row = sqlx::query(
            r"
            SELECT
                u.id,
                u.username,
                u.surname,
                u.name,
                u.midname,
                u.department_id,
                u.avatar_key,
                CASE
                    WHEN EXISTS (SELECT 1 FROM departments ad WHERE ad.is_admin_department = true)
                    THEN COALESCE(
                        (SELECT ad.is_admin_department FROM departments ad WHERE ad.id = u.department_id),
                        false
                    )
                    ELSE u.is_admin
                END AS is_admin,
                u.is_banned,
                u.role_version,
                u.status_type,
                u.status_expires_at,
                u.last_online_at,
                EXISTS (
                    SELECT 1 FROM departments d WHERE d.head_id = u.id
                ) AS is_department_head
            FROM users u
            WHERE u.id = $1
            ",
        )
        .bind(user_id.get())
        .fetch_optional(&self.pool)
        .await
        .map_err(Self::map_db_err)?;

        row.as_ref()
            .map(Self::row_to_profile)
            .transpose()
            .map_err(Self::map_db_err)
    }

    async fn create_session_token(
        &self,
        user_id: UserId,
        token: &NewRefreshToken,
        max_active_sessions: usize,
    ) -> DomainResult<()> {
        let mut tx = self.pool.begin().await.map_err(Self::map_db_err)?;

        // Serialize concurrent logins for the same user so `max_active_sessions` cannot be bypassed.
        sqlx::query("SELECT id FROM users WHERE id = $1 FOR UPDATE")
            .bind(user_id.get())
            .fetch_optional(&mut *tx)
            .await
            .map_err(Self::map_db_err)?
            .ok_or_else(|| DomainError::not_found("user not found"))?;

        if max_active_sessions > 0 {
            let keep_existing = i64::try_from(max_active_sessions.saturating_sub(1))
                .map_err(|_| DomainError::validation("invalid session limit"))?;

            let excess_families: Vec<Uuid> = sqlx::query_scalar(
                r"
                SELECT family_id
                FROM refresh_tokens
                WHERE user_id = $1
                  AND used_at IS NULL
                  AND revoked_at IS NULL
                  AND expires_at > now()
                ORDER BY created_at DESC, id DESC
                OFFSET $2
                ",
            )
            .bind(user_id.get())
            .bind(keep_existing)
            .fetch_all(&mut *tx)
            .await
            .map_err(Self::map_db_err)?;

            for family_id in excess_families {
                Self::revoke_family_in_tx(&mut tx, family_id).await?;
            }
        }

        sqlx::query(
            r"
            INSERT INTO refresh_tokens (user_id, token_hash, jwt_id, family_id, expires_at)
            VALUES ($1, $2, $3, $4, $5)
            ",
        )
        .bind(user_id.get())
        .bind(token.token_hash.as_slice())
        .bind(token.jwt_id)
        .bind(token.family_id)
        .bind(token.expires_at)
        .execute(&mut *tx)
        .await
        .map_err(Self::map_db_err)?;

        tx.commit().await.map_err(Self::map_db_err)?;
        Ok(())
    }

    async fn rotate_refresh_token(
        &self,
        old_token_hash: [u8; 32],
        new_jwt_id: Uuid,
        new_token_hash: [u8; 32],
        new_expires_at: DateTime<Utc>,
    ) -> DomainResult<RefreshRotationOutcome> {
        let mut tx = self.pool.begin().await.map_err(Self::map_db_err)?;

        let row = sqlx::query(
            r"
            SELECT id, user_id, family_id, expires_at, used_at, revoked_at
            FROM refresh_tokens
            WHERE token_hash = $1
            FOR UPDATE
            ",
        )
        .bind(old_token_hash.as_slice())
        .fetch_optional(&mut *tx)
        .await
        .map_err(Self::map_db_err)?;

        let Some(row) = row else {
            return Ok(RefreshRotationOutcome::InvalidOrExpired);
        };

        let old_id: i64 = row.try_get("id").map_err(Self::map_db_err)?;
        let user_id = UserId(row.try_get("user_id").map_err(Self::map_db_err)?);
        let family_id: Uuid = row.try_get("family_id").map_err(Self::map_db_err)?;
        let expires_at: DateTime<Utc> = row.try_get("expires_at").map_err(Self::map_db_err)?;
        let used_at: Option<DateTime<Utc>> = row.try_get("used_at").map_err(Self::map_db_err)?;
        let revoked_at: Option<DateTime<Utc>> =
            row.try_get("revoked_at").map_err(Self::map_db_err)?;

        if used_at.is_some() {
            // Token reuse detected — revoke entire session family atomically.
            Self::revoke_family_in_tx(&mut tx, family_id).await?;
            tx.commit().await.map_err(Self::map_db_err)?;
            return Ok(RefreshRotationOutcome::ReuseDetected);
        }

        if revoked_at.is_some() || expires_at <= Utc::now() {
            return Ok(RefreshRotationOutcome::InvalidOrExpired);
        }

        let Some(profile) = Self::fetch_profile_in_tx(&mut tx, user_id).await? else {
            Self::revoke_family_in_tx(&mut tx, family_id).await?;
            tx.commit().await.map_err(Self::map_db_err)?;
            return Ok(RefreshRotationOutcome::InvalidOrExpired);
        };

        if profile.is_banned {
            Self::revoke_all_user_tokens_in_tx(&mut tx, user_id).await?;
            tx.commit().await.map_err(Self::map_db_err)?;
            return Ok(RefreshRotationOutcome::UserBanned);
        }

        let new_id: i64 = sqlx::query_scalar(
            r"
            INSERT INTO refresh_tokens (user_id, token_hash, jwt_id, family_id, expires_at)
            VALUES ($1, $2, $3, $4, $5)
            RETURNING id
            ",
        )
        .bind(user_id.get())
        .bind(new_token_hash.as_slice())
        .bind(new_jwt_id)
        .bind(family_id)
        .bind(new_expires_at)
        .fetch_one(&mut *tx)
        .await
        .map_err(Self::map_db_err)?;

        sqlx::query(
            r"
            UPDATE refresh_tokens
            SET used_at = now(), replaced_by_token_id = $2
            WHERE id = $1
            ",
        )
        .bind(old_id)
        .bind(new_id)
        .execute(&mut *tx)
        .await
        .map_err(Self::map_db_err)?;

        tx.commit().await.map_err(Self::map_db_err)?;
        Ok(RefreshRotationOutcome::Rotated { profile, family_id })
    }

    async fn revoke_family_by_hash(&self, token_hash: [u8; 32]) -> DomainResult<()> {
        let mut tx = self.pool.begin().await.map_err(Self::map_db_err)?;
        let family_id: Option<Uuid> =
            sqlx::query_scalar("SELECT family_id FROM refresh_tokens WHERE token_hash = $1")
                .bind(token_hash.as_slice())
                .fetch_optional(&mut *tx)
                .await
                .map_err(Self::map_db_err)?;

        if let Some(family_id) = family_id {
            Self::revoke_family_in_tx(&mut tx, family_id).await?;
        }

        tx.commit().await.map_err(Self::map_db_err)?;
        Ok(())
    }

    async fn update_password_and_revoke_all(
        &self,
        user_id: UserId,
        new_password_hash: &str,
    ) -> DomainResult<()> {
        let mut tx = self.pool.begin().await.map_err(Self::map_db_err)?;

        let affected = sqlx::query(
            r"
            UPDATE users
            SET password_hash = $2, role_version = role_version + 1
            WHERE id = $1
            ",
        )
        .bind(user_id.get())
        .bind(new_password_hash)
        .execute(&mut *tx)
        .await
        .map_err(Self::map_db_err)?
        .rows_affected();

        if affected == 0 {
            return Err(DomainError::not_found("user not found"));
        }

        Self::revoke_all_user_tokens_in_tx(&mut tx, user_id).await?;
        tx.commit().await.map_err(Self::map_db_err)?;
        Ok(())
    }

    async fn find_family_id_by_hash(
        &self,
        user_id: UserId,
        token_hash: [u8; 32],
    ) -> DomainResult<Option<Uuid>> {
        sqlx::query_scalar::<_, Uuid>(
            "SELECT family_id FROM refresh_tokens WHERE user_id = $1 AND token_hash = $2",
        )
        .bind(user_id.get())
        .bind(token_hash.as_slice())
        .fetch_optional(&self.pool)
        .await
        .map_err(Self::map_db_err)
    }

    async fn list_active_sessions(
        &self,
        user_id: UserId,
    ) -> DomainResult<Vec<messenger_server_app::ports::ActiveSessionRecord>> {
        let rows = sqlx::query(
            r"
            SELECT
                family_id,
                MIN(created_at) AS created_at,
                MAX(created_at) AS last_active_at,
                MAX(expires_at) AS expires_at
            FROM refresh_tokens
            WHERE user_id = $1
            GROUP BY family_id
            HAVING bool_or(used_at IS NULL AND revoked_at IS NULL AND expires_at > now())
            ORDER BY MAX(created_at) DESC
            ",
        )
        .bind(user_id.get())
        .fetch_all(&self.pool)
        .await
        .map_err(Self::map_db_err)?;

        let mut out = Vec::with_capacity(rows.len());
        for row in rows {
            out.push(messenger_server_app::ports::ActiveSessionRecord {
                family_id: row.try_get("family_id").map_err(Self::map_db_err)?,
                created_at: row.try_get("created_at").map_err(Self::map_db_err)?,
                last_active_at: row.try_get("last_active_at").map_err(Self::map_db_err)?,
                expires_at: row.try_get("expires_at").map_err(Self::map_db_err)?,
            });
        }
        Ok(out)
    }

    async fn revoke_other_sessions(
        &self,
        user_id: UserId,
        keep_family_id: Uuid,
    ) -> DomainResult<u64> {
        let rows = sqlx::query_scalar::<_, Uuid>(
            r"
            UPDATE refresh_tokens
            SET revoked_at = now()
            WHERE user_id = $1
              AND family_id <> $2
              AND revoked_at IS NULL
              AND expires_at > now()
            RETURNING family_id
            ",
        )
        .bind(user_id.get())
        .bind(keep_family_id)
        .fetch_all(&self.pool)
        .await
        .map_err(Self::map_db_err)?;

        let mut unique = std::collections::BTreeSet::new();
        for fid in rows {
            unique.insert(fid);
        }
        Ok(u64::try_from(unique.len()).unwrap_or(0))
    }

    async fn revoke_session_family(&self, user_id: UserId, family_id: Uuid) -> DomainResult<bool> {
        let affected = sqlx::query(
            r"
            UPDATE refresh_tokens
            SET revoked_at = now()
            WHERE user_id = $1
              AND family_id = $2
              AND revoked_at IS NULL
            ",
        )
        .bind(user_id.get())
        .bind(family_id)
        .execute(&self.pool)
        .await
        .map_err(Self::map_db_err)?
        .rows_affected();
        Ok(affected > 0)
    }
}

impl AdminUserRepository for PgAuthRepository {
    async fn create_user(&self, new_user: &NewUserRecord) -> DomainResult<UserProfile> {
        let mut tx = self.pool.begin().await.map_err(Self::map_db_err)?;
        let id: i64 = sqlx::query_scalar(
            r"
            INSERT INTO users (
                username, password_hash, surname, name, midname, department_id, is_admin
            )
            VALUES ($1, $2, $3, $4, $5, $6, $7)
            RETURNING id
            ",
        )
        .bind(&new_user.username)
        .bind(&new_user.password_hash)
        .bind(new_user.surname.as_deref())
        .bind(new_user.name.as_deref())
        .bind(new_user.midname.as_deref())
        .bind(new_user.department_id.map(DepartmentId::get))
        .bind(new_user.is_admin)
        .fetch_one(&mut *tx)
        .await
        .map_err(|err| {
            if let sqlx::Error::Database(ref db) = err
                && db.code().as_deref() == Some("23505")
            {
                return DomainError::conflict("username is already taken");
            }
            Self::map_db_err(err)
        })?;

        if let Some(dept_id) = new_user.department_id {
            let dept_chat: Option<Option<i64>> =
                sqlx::query_scalar("SELECT chat_id FROM departments WHERE id = $1")
                    .bind(dept_id.get())
                    .fetch_optional(&mut *tx)
                    .await
                    .map_err(Self::map_db_err)?;
            if let Some(Some(cid)) = dept_chat {
                sqlx::query(
                    "INSERT INTO chat_members (chat_id, user_id, role) \
                     VALUES ($1, $2, 'member') ON CONFLICT (chat_id, user_id) DO NOTHING",
                )
                .bind(cid)
                .bind(id)
                .execute(&mut *tx)
                .await
                .map_err(Self::map_db_err)?;
            }
        }

        let profile = Self::fetch_profile_in_tx(&mut tx, UserId(id))
            .await?
            .ok_or_else(|| DomainError::internal("created user disappeared"))?;
        tx.commit().await.map_err(Self::map_db_err)?;
        Ok(profile)
    }

    async fn set_banned_and_revoke(
        &self,
        user_id: UserId,
        is_banned: bool,
    ) -> DomainResult<UserProfile> {
        let mut tx = self.pool.begin().await.map_err(Self::map_db_err)?;
        let affected = sqlx::query(
            "UPDATE users SET is_banned = $2, role_version = role_version + 1 WHERE id = $1",
        )
        .bind(user_id.get())
        .bind(is_banned)
        .execute(&mut *tx)
        .await
        .map_err(Self::map_db_err)?
        .rows_affected();
        if affected == 0 {
            return Err(DomainError::not_found("user not found"));
        }
        if is_banned {
            Self::revoke_all_user_tokens_in_tx(&mut tx, user_id).await?;
        }
        let profile = Self::fetch_profile_in_tx(&mut tx, user_id)
            .await?
            .ok_or_else(|| DomainError::internal("user disappeared"))?;
        tx.commit().await.map_err(Self::map_db_err)?;
        Ok(profile)
    }

    async fn set_admin_and_bump_role(
        &self,
        user_id: UserId,
        is_admin: bool,
    ) -> DomainResult<UserProfile> {
        let mut tx = self.pool.begin().await.map_err(Self::map_db_err)?;
        let affected = sqlx::query(
            "UPDATE users SET is_admin = $2, role_version = role_version + 1 WHERE id = $1",
        )
        .bind(user_id.get())
        .bind(is_admin)
        .execute(&mut *tx)
        .await
        .map_err(Self::map_db_err)?
        .rows_affected();
        if affected == 0 {
            return Err(DomainError::not_found("user not found"));
        }
        let profile = Self::fetch_profile_in_tx(&mut tx, user_id)
            .await?
            .ok_or_else(|| DomainError::internal("user disappeared"))?;
        tx.commit().await.map_err(Self::map_db_err)?;
        Ok(profile)
    }

    #[expect(
        clippy::too_many_lines,
        reason = "transactional profile edit, department transfer, chat sync, and admin-role sync"
    )]
    async fn update_user(
        &self,
        user_id: UserId,
        surname: Option<&str>,
        name: Option<&str>,
        midname: Option<&str>,
        department_id: Option<Option<DepartmentId>>,
    ) -> DomainResult<UserProfile> {
        let mut tx = self.pool.begin().await.map_err(Self::map_db_err)?;
        let old_dept_opt: Option<Option<i64>> =
            sqlx::query_scalar("SELECT department_id FROM users WHERE id = $1 FOR UPDATE")
                .bind(user_id.get())
                .fetch_optional(&mut *tx)
                .await
                .map_err(Self::map_db_err)?;
        let Some(old_dept_id) = old_dept_opt else {
            return Err(DomainError::not_found("user not found"));
        };

        let clean_s = surname.filter(|s| !s.is_empty());
        let clean_n = name.filter(|s| !s.is_empty());
        let clean_m = midname.filter(|s| !s.is_empty());

        if let Some(next_dept) = department_id {
            let next_id = next_dept.map(DepartmentId::get);
            let target_is_admin: bool = if let Some(did) = next_id {
                sqlx::query_scalar::<_, bool>(
                    "SELECT is_admin_department FROM departments WHERE id = $1",
                )
                .bind(did)
                .fetch_optional(&mut *tx)
                .await
                .map_err(Self::map_db_err)?
                .ok_or_else(|| DomainError::not_found("department not found"))?
            } else {
                false
            };

            sqlx::query(
                r"
                UPDATE users
                SET surname = $2,
                    name = $3,
                    midname = $4,
                    department_id = $5,
                    is_admin = CASE
                        WHEN EXISTS (SELECT 1 FROM departments ad WHERE ad.is_admin_department = true)
                        THEN $6
                        ELSE is_admin
                    END,
                    role_version = CASE
                        WHEN EXISTS (SELECT 1 FROM departments ad WHERE ad.is_admin_department = true)
                         AND is_admin IS DISTINCT FROM $6
                        THEN role_version + 1
                        ELSE role_version
                    END
                WHERE id = $1
                ",
            )
            .bind(user_id.get())
            .bind(clean_s)
            .bind(clean_n)
            .bind(clean_m)
            .bind(next_id)
            .bind(target_is_admin)
            .execute(&mut *tx)
            .await
            .map_err(Self::map_db_err)?;

            if old_dept_id != next_id {
                if let Some(old_did) = old_dept_id
                    && let Some(Some(old_cid)) = sqlx::query_scalar::<_, Option<i64>>(
                        "SELECT chat_id FROM departments WHERE id = $1",
                    )
                    .bind(old_did)
                    .fetch_optional(&mut *tx)
                    .await
                    .map_err(Self::map_db_err)?
                {
                    sqlx::query("DELETE FROM chat_members WHERE chat_id = $1 AND user_id = $2")
                        .bind(old_cid)
                        .bind(user_id.get())
                        .execute(&mut *tx)
                        .await
                        .map_err(Self::map_db_err)?;
                }
                if let Some(new_did) = next_id
                    && let Some(Some(new_cid)) = sqlx::query_scalar::<_, Option<i64>>(
                        "SELECT chat_id FROM departments WHERE id = $1",
                    )
                    .bind(new_did)
                    .fetch_optional(&mut *tx)
                    .await
                    .map_err(Self::map_db_err)?
                {
                    sqlx::query(
                        "INSERT INTO chat_members (chat_id, user_id, role) \
                         VALUES ($1, $2, 'member') ON CONFLICT (chat_id, user_id) DO NOTHING",
                    )
                    .bind(new_cid)
                    .bind(user_id.get())
                    .execute(&mut *tx)
                    .await
                    .map_err(Self::map_db_err)?;
                }
            }
        } else {
            sqlx::query("UPDATE users SET surname = $2, name = $3, midname = $4 WHERE id = $1")
                .bind(user_id.get())
                .bind(clean_s)
                .bind(clean_n)
                .bind(clean_m)
                .execute(&mut *tx)
                .await
                .map_err(Self::map_db_err)?;
        }

        let profile = Self::fetch_profile_in_tx(&mut tx, user_id)
            .await?
            .ok_or_else(|| DomainError::internal("user disappeared"))?;
        tx.commit().await.map_err(Self::map_db_err)?;
        Ok(profile)
    }
}
