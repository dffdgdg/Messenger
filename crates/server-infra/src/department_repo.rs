//! PostgreSQL (`sqlx`) department repository with transactional chat and heads-chat sync.
//!
//! Fixes all legacy .NET department bugs:
//! - Multiple departments per head supported (`departments.head_id` is non-unique).
//! - Rename compares old vs new name *before* mutating, so department chats always rename.
//! - Heads-chat removal checks `EXISTS (SELECT 1 FROM departments WHERE head_id = $1)` *after*
//!   the update, eliminating the legacy inverted-exclusion bug.

use messenger_domain::error::{DomainError, DomainResult};
use messenger_domain::ids::{ChatId, DepartmentId, UserId};
use messenger_server_app::ports::{DepartmentRecord, DepartmentRepository};
use sqlx::{PgPool, Postgres, Row as _, Transaction};

use crate::db_types::map_db_err;

#[derive(Debug, Clone)]
pub struct PgDepartmentRepository {
    pool: PgPool,
}

impl PgDepartmentRepository {
    pub const fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    fn row_to_record(row: &sqlx::postgres::PgRow) -> Result<DepartmentRecord, sqlx::Error> {
        let parent: Option<i64> = row.try_get("parent_department_id")?;
        let chat: Option<i64> = row.try_get("chat_id")?;
        let head: Option<i64> = row.try_get("head_id")?;
        Ok(DepartmentRecord {
            id: DepartmentId(row.try_get("id")?),
            name: row.try_get("name")?,
            parent_department_id: parent.map(DepartmentId),
            chat_id: chat.map(ChatId),
            head_id: head.map(UserId),
            is_admin_department: row.try_get("is_admin_department")?,
        })
    }

    async fn ensure_heads_chat_in_tx(tx: &mut Transaction<'_, Postgres>) -> DomainResult<ChatId> {
        if let Some(id) = sqlx::query_scalar::<_, i64>(
            "SELECT id FROM chats WHERE type = 'department_heads' LIMIT 1",
        )
        .fetch_optional(&mut **tx)
        .await
        .map_err(map_db_err)?
        {
            return Ok(ChatId(id));
        }

        let created: i64 = sqlx::query_scalar(
            "INSERT INTO chats (type, name, show_history_for_new_members) \
             VALUES ('department_heads', 'Руководители отделов', true) RETURNING id",
        )
        .fetch_one(&mut **tx)
        .await
        .map_err(map_db_err)?;
        Ok(ChatId(created))
    }

    async fn sync_head_membership_in_tx(
        tx: &mut Transaction<'_, Postgres>,
        user_id: UserId,
    ) -> DomainResult<()> {
        let still_head: bool =
            sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM departments WHERE head_id = $1)")
                .bind(user_id.get())
                .fetch_one(&mut **tx)
                .await
                .map_err(map_db_err)?;

        if still_head {
            let heads_chat = Self::ensure_heads_chat_in_tx(tx).await?;
            sqlx::query(
                "INSERT INTO chat_members (chat_id, user_id, role) \
                 VALUES ($1, $2, 'member') ON CONFLICT (chat_id, user_id) DO NOTHING",
            )
            .bind(heads_chat.get())
            .bind(user_id.get())
            .execute(&mut **tx)
            .await
            .map_err(map_db_err)?;
        } else {
            sqlx::query(
                r"
                DELETE FROM chat_members cm
                USING chats c
                WHERE cm.chat_id = c.id
                  AND c.type = 'department_heads'
                  AND cm.user_id = $1
                ",
            )
            .bind(user_id.get())
            .execute(&mut **tx)
            .await
            .map_err(map_db_err)?;
        }
        Ok(())
    }
}

impl DepartmentRepository for PgDepartmentRepository {
    async fn list_all(&self) -> DomainResult<Vec<DepartmentRecord>> {
        let rows = sqlx::query(
            "SELECT id, name, parent_department_id, chat_id, head_id, is_admin_department FROM departments ORDER BY id ASC",
        )
        .fetch_all(&self.pool)
        .await
        .map_err(map_db_err)?;

        rows.iter()
            .map(Self::row_to_record)
            .collect::<Result<Vec<_>, _>>()
            .map_err(map_db_err)
    }

    async fn get(&self, id: DepartmentId) -> DomainResult<Option<DepartmentRecord>> {
        let row = sqlx::query(
            "SELECT id, name, parent_department_id, chat_id, head_id, is_admin_department FROM departments WHERE id = $1",
        )
        .bind(id.get())
        .fetch_optional(&self.pool)
        .await
        .map_err(map_db_err)?;

        row.as_ref()
            .map(Self::row_to_record)
            .transpose()
            .map_err(map_db_err)
    }

    async fn create(
        &self,
        creator_id: UserId,
        name: &str,
        parent_department_id: Option<DepartmentId>,
        head_id: Option<UserId>,
    ) -> DomainResult<DepartmentRecord> {
        let mut tx = self.pool.begin().await.map_err(map_db_err)?;

        let chat_name = format!("Отдел {name}");
        let chat_id = ChatId(
            sqlx::query_scalar(
                "INSERT INTO chats (type, name, created_by_id, show_history_for_new_members) \
                 VALUES ('department', $1, $2, true) RETURNING id",
            )
            .bind(&chat_name)
            .bind(creator_id.get())
            .fetch_one(&mut *tx)
            .await
            .map_err(map_db_err)?,
        );

        let dept_row = sqlx::query(
            r"
            INSERT INTO departments (name, parent_department_id, chat_id, head_id)
            VALUES ($1, $2, $3, $4)
            RETURNING id, name, parent_department_id, chat_id, head_id, is_admin_department
            ",
        )
        .bind(name)
        .bind(parent_department_id.map(DepartmentId::get))
        .bind(chat_id.get())
        .bind(head_id.map(UserId::get))
        .fetch_one(&mut *tx)
        .await
        .map_err(map_db_err)?;

        if let Some(hid) = head_id {
            sqlx::query(
                "INSERT INTO chat_members (chat_id, user_id, role) \
                 VALUES ($1, $2, 'admin') ON CONFLICT (chat_id, user_id) DO NOTHING",
            )
            .bind(chat_id.get())
            .bind(hid.get())
            .execute(&mut *tx)
            .await
            .map_err(map_db_err)?;
            Self::sync_head_membership_in_tx(&mut tx, hid).await?;
        }

        let record = Self::row_to_record(&dept_row).map_err(map_db_err)?;
        tx.commit().await.map_err(map_db_err)?;
        Ok(record)
    }

    async fn update(
        &self,
        id: DepartmentId,
        name: Option<&str>,
        parent_department_id: Option<Option<DepartmentId>>,
        head_id: Option<Option<UserId>>,
    ) -> DomainResult<DepartmentRecord> {
        let mut tx = self.pool.begin().await.map_err(map_db_err)?;

        let existing = sqlx::query(
            "SELECT id, name, parent_department_id, chat_id, head_id, is_admin_department FROM departments WHERE id = $1 FOR UPDATE",
        )
        .bind(id.get())
        .fetch_optional(&mut *tx)
        .await
        .map_err(map_db_err)?
        .ok_or_else(|| DomainError::not_found("department not found"))?;
        let current = Self::row_to_record(&existing).map_err(map_db_err)?;

        let next_name = name.unwrap_or(&current.name);
        let next_parent = parent_department_id.unwrap_or(current.parent_department_id);
        let next_head = head_id.unwrap_or(current.head_id);

        let updated_row = sqlx::query(
            r"
            UPDATE departments
            SET name = $2, parent_department_id = $3, head_id = $4
            WHERE id = $1
            RETURNING id, name, parent_department_id, chat_id, head_id, is_admin_department
            ",
        )
        .bind(id.get())
        .bind(next_name)
        .bind(next_parent.map(DepartmentId::get))
        .bind(next_head.map(UserId::get))
        .fetch_one(&mut *tx)
        .await
        .map_err(map_db_err)?;

        // Compare against `current.name` (fixes legacy overwrite-before-compare bug).
        if next_name != current.name
            && let Some(cid) = current.chat_id
        {
            sqlx::query("UPDATE chats SET name = $2 WHERE id = $1")
                .bind(cid.get())
                .bind(format!("Отдел {next_name}"))
                .execute(&mut *tx)
                .await
                .map_err(map_db_err)?;
        }

        if current.head_id != next_head {
            if let Some(old_head) = current.head_id {
                Self::sync_head_membership_in_tx(&mut tx, old_head).await?;
            }
            if let Some(new_head) = next_head {
                if let Some(cid) = current.chat_id {
                    sqlx::query(
                        "INSERT INTO chat_members (chat_id, user_id, role) \
                         VALUES ($1, $2, 'admin') ON CONFLICT (chat_id, user_id) DO UPDATE SET role = 'admin'",
                    )
                    .bind(cid.get())
                    .bind(new_head.get())
                    .execute(&mut *tx)
                    .await
                    .map_err(map_db_err)?;
                }
                Self::sync_head_membership_in_tx(&mut tx, new_head).await?;
            }
        }

        let record = Self::row_to_record(&updated_row).map_err(map_db_err)?;
        tx.commit().await.map_err(map_db_err)?;
        Ok(record)
    }

    async fn assign_user(&self, dept_id: DepartmentId, user_id: UserId) -> DomainResult<()> {
        let mut tx = self.pool.begin().await.map_err(map_db_err)?;
        let chat_id: Option<(Option<i64>, bool)> =
            sqlx::query_as("SELECT chat_id, is_admin_department FROM departments WHERE id = $1")
                .bind(dept_id.get())
                .fetch_optional(&mut *tx)
                .await
                .map_err(map_db_err)?;
        let Some((chat_id, target_is_admin)) = chat_id else {
            return Err(DomainError::not_found("department not found"));
        };

        let affected = sqlx::query(
            r"
            UPDATE users
            SET department_id = $2,
                is_admin = CASE
                    WHEN EXISTS (SELECT 1 FROM departments ad WHERE ad.is_admin_department = true)
                    THEN $3
                    ELSE is_admin
                END,
                role_version = CASE
                    WHEN EXISTS (SELECT 1 FROM departments ad WHERE ad.is_admin_department = true)
                     AND is_admin IS DISTINCT FROM $3
                    THEN role_version + 1
                    ELSE role_version
                END
            WHERE id = $1
            ",
        )
        .bind(user_id.get())
        .bind(dept_id.get())
        .bind(target_is_admin)
        .execute(&mut *tx)
        .await
        .map_err(map_db_err)?
        .rows_affected();
        if affected == 0 {
            return Err(DomainError::not_found("user not found"));
        }

        if let Some(cid) = chat_id {
            sqlx::query(
                "INSERT INTO chat_members (chat_id, user_id, role) \
                 VALUES ($1, $2, 'member') ON CONFLICT (chat_id, user_id) DO NOTHING",
            )
            .bind(cid)
            .bind(user_id.get())
            .execute(&mut *tx)
            .await
            .map_err(map_db_err)?;
        }

        tx.commit().await.map_err(map_db_err)?;
        Ok(())
    }

    async fn remove_user(&self, dept_id: DepartmentId, user_id: UserId) -> DomainResult<()> {
        let mut tx = self.pool.begin().await.map_err(map_db_err)?;
        let chat_id: Option<Option<i64>> =
            sqlx::query_scalar("SELECT chat_id FROM departments WHERE id = $1")
                .bind(dept_id.get())
                .fetch_optional(&mut *tx)
                .await
                .map_err(map_db_err)?;
        let Some(chat_id) = chat_id else {
            return Err(DomainError::not_found("department not found"));
        };

        sqlx::query(
            r"
            UPDATE users
            SET department_id = NULL,
                is_admin = CASE
                    WHEN EXISTS (SELECT 1 FROM departments ad WHERE ad.is_admin_department = true)
                    THEN false
                    ELSE is_admin
                END,
                role_version = CASE
                    WHEN EXISTS (SELECT 1 FROM departments ad WHERE ad.is_admin_department = true)
                     AND is_admin = true
                    THEN role_version + 1
                    ELSE role_version
                END
            WHERE id = $1 AND department_id = $2
            ",
        )
        .bind(user_id.get())
        .bind(dept_id.get())
        .execute(&mut *tx)
        .await
        .map_err(map_db_err)?;

        if let Some(cid) = chat_id {
            sqlx::query("DELETE FROM chat_members WHERE chat_id = $1 AND user_id = $2")
                .bind(cid)
                .bind(user_id.get())
                .execute(&mut *tx)
                .await
                .map_err(map_db_err)?;
        }

        tx.commit().await.map_err(map_db_err)?;
        Ok(())
    }

    async fn delete(&self, dept_id: DepartmentId) -> DomainResult<()> {
        let mut tx = self.pool.begin().await.map_err(map_db_err)?;
        let row = sqlx::query("DELETE FROM departments WHERE id = $1 RETURNING head_id")
            .bind(dept_id.get())
            .fetch_optional(&mut *tx)
            .await
            .map_err(map_db_err)?
            .ok_or_else(|| DomainError::not_found("department not found"))?;
        let old_head: Option<i64> = row.try_get("head_id").map_err(map_db_err)?;
        if let Some(hid) = old_head {
            Self::sync_head_membership_in_tx(&mut tx, UserId(hid)).await?;
        }
        tx.commit().await.map_err(map_db_err)?;
        Ok(())
    }
}
