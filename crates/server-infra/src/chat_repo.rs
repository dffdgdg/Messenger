//! PostgreSQL (`sqlx`) chat repository using single `LATERAL JOIN` queries and `contact_pairs`.

use std::collections::BTreeSet;

use messenger_domain::enums::{ChatRole, SystemEventType};
use messenger_domain::error::{DomainError, DomainResult};
use messenger_domain::ids::{ChatId, DirectPair, MessageId, UserId};
use messenger_server_app::ports::{
    ChatMemberAccess, ChatMemberRecord, ChatMutationResult, ChatPermissionsPatch,
    ChatPermissionsRecord, ChatRepository, ChatSummaryRecord, MessageRecord,
};
use sqlx::{PgPool, Postgres, Row as _, Transaction};

use crate::db_types::{
    DbChatRole, DbChatType, DbMessageKind, DbSystemEventType, map_db_err, try_decode_preview,
};

#[derive(Debug, Clone)]
pub struct PgChatRepository {
    pool: PgPool,
}

impl PgChatRepository {
    pub const fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    fn row_to_summary(row: &sqlx::postgres::PgRow) -> Result<ChatSummaryRecord, sqlx::Error> {
        let chat_type: DbChatType = row.try_get("type")?;
        let my_role: DbChatRole = row.try_get("my_role")?;
        let peer_user_id: Option<i64> = row.try_get("peer_user_id")?;
        let unread_count: i64 = row.try_get("unread_count")?;

        Ok(ChatSummaryRecord {
            id: ChatId(row.try_get("id")?),
            chat_type: chat_type.into(),
            name: row.try_get("name")?,
            avatar_key: row.try_get("avatar_key")?,
            show_history_for_new_members: row.try_get("show_history_for_new_members")?,
            created_at: row.try_get("created_at")?,
            last_message: try_decode_preview(row, "lm_")?,
            unread_count: u64::try_from(unread_count).unwrap_or(0),
            notifications_enabled: row.try_get("notifications_enabled")?,
            my_role: my_role.into(),
            peer_user_id: peer_user_id.map(UserId),
            permissions: ChatPermissionsRecord {
                allow_members_send: row.try_get("allow_members_send")?,
                allow_members_poll: row.try_get("allow_members_poll")?,
                allow_members_pin: row.try_get("allow_members_pin")?,
                allow_members_add: row.try_get("allow_members_add")?,
            },
            is_saved_messages: row.try_get("is_saved_messages")?,
        })
    }

    async fn insert_system_message_in_tx(
        tx: &mut Transaction<'_, Postgres>,
        chat_id: ChatId,
        initiator_id: UserId,
        target_user_id: Option<UserId>,
        event_type: DbSystemEventType,
    ) -> DomainResult<MessageRecord> {
        let row = sqlx::query(
            r"
            INSERT INTO messages (chat_id, kind, sender_id, target_user_id, system_event_type)
            VALUES ($1, 'system', $2, $3, $4)
            RETURNING id, chat_id, kind, sender_id, target_user_id, system_event_type,
                      content, is_deleted, created_at
            ",
        )
        .bind(chat_id.get())
        .bind(initiator_id.get())
        .bind(target_user_id.map(UserId::get))
        .bind(event_type)
        .fetch_one(&mut **tx)
        .await
        .map_err(map_db_err)?;

        let id = MessageId(row.try_get("id").map_err(map_db_err)?);
        let created_at = row.try_get("created_at").map_err(map_db_err)?;

        sqlx::query(
            r"
            UPDATE chats
            SET last_message_id = CASE
                    WHEN last_message_id IS NULL OR $2 >= last_message_id THEN $2
                    ELSE last_message_id
                END,
                last_message_at = GREATEST(COALESCE(last_message_at, $3), $3)
            WHERE id = $1
            ",
        )
        .bind(chat_id.get())
        .bind(id.get())
        .bind(created_at)
        .execute(&mut **tx)
        .await
        .map_err(map_db_err)?;

        let kind: DbMessageKind = row.try_get("kind").map_err(map_db_err)?;
        let sys_type: DbSystemEventType = row.try_get("system_event_type").map_err(map_db_err)?;
        Ok(MessageRecord {
            id,
            chat_id,
            kind: kind.into(),
            sender_id: row
                .try_get::<Option<i64>, _>("sender_id")
                .map_err(map_db_err)?
                .map(UserId),
            target_user_id: row
                .try_get::<Option<i64>, _>("target_user_id")
                .map_err(map_db_err)?
                .map(UserId),
            system_event_type: Some(sys_type.into()),
            content: row.try_get("content").map_err(map_db_err)?,
            reply_to: None,
            forwarded_from_id: None,
            root_forwarded_from_id: None,
            is_deleted: row.try_get("is_deleted").map_err(map_db_err)?,
            created_at,
            edited_at: None,
            pinned_at: None,
            pinned_by_user_id: None,
            is_silent: false,
            reply_count: 0,
            files: Vec::new(),
            voice: None,
            poll: None,
            reactions: Vec::new(),
        })
    }

    async fn member_ids_in_tx(
        tx: &mut Transaction<'_, Postgres>,
        chat_id: ChatId,
    ) -> DomainResult<Vec<UserId>> {
        let ids: Vec<i64> = sqlx::query_scalar(
            "SELECT user_id FROM chat_members WHERE chat_id = $1 ORDER BY user_id",
        )
        .bind(chat_id.get())
        .fetch_all(&mut **tx)
        .await
        .map_err(map_db_err)?;
        Ok(ids.into_iter().map(UserId).collect())
    }
}

const CHAT_SUMMARY_QUERY: &str = r"
SELECT
    c.id,
    c.type,
    c.name,
    c.avatar_key,
    c.show_history_for_new_members,
    c.allow_members_send,
    c.allow_members_poll,
    c.allow_members_pin,
    c.allow_members_add,
    c.is_saved_messages,
    c.created_at,
    cm.notifications_enabled,
    cm.role AS my_role,
    peer.user_id AS peer_user_id,
    COALESCE(unread.cnt, 0) AS unread_count,
    lm.id AS lm_id,
    lm.kind AS lm_kind,
    lm.sender_id AS lm_sender_id,
    lm.target_user_id AS lm_target_user_id,
    lm.system_event_type AS lm_event_type,
    lm.content AS lm_content,
    lm.is_deleted AS lm_is_deleted,
    lm.created_at AS lm_created_at,
    lm.file_count AS lm_file_count,
    lm.has_voice AS lm_has_voice,
    lm.has_poll AS lm_has_poll
FROM chat_members cm
JOIN chats c ON c.id = cm.chat_id
LEFT JOIN LATERAL (
    SELECT cm2.user_id
    FROM chat_members cm2
    WHERE c.type = 'direct' AND cm2.chat_id = c.id AND cm2.user_id <> cm.user_id
    LIMIT 1
) peer ON true
LEFT JOIN LATERAL (
    SELECT
        m.id,
        m.kind,
        m.sender_id,
        m.target_user_id,
        m.system_event_type,
        m.content,
        m.is_deleted,
        m.created_at,
        (SELECT count(*)::int4 FROM message_files mf WHERE mf.message_id = m.id) AS file_count,
        EXISTS (SELECT 1 FROM voice_messages vm WHERE vm.message_id = m.id) AS has_voice,
        EXISTS (SELECT 1 FROM polls p WHERE p.message_id = m.id) AS has_poll
    FROM messages m
    WHERE m.chat_id = c.id
      AND m.is_deleted = false
      AND (c.show_history_for_new_members OR m.created_at >= cm.joined_at)
    ORDER BY m.id DESC
    LIMIT 1
) lm ON true
LEFT JOIN LATERAL (
    SELECT count(*)::bigint AS cnt
    FROM messages m
    WHERE m.chat_id = c.id
      AND m.is_deleted = false
      AND m.id > COALESCE(cm.last_read_message_id, 0)
      AND m.sender_id IS DISTINCT FROM cm.user_id
      AND (c.show_history_for_new_members OR m.created_at >= cm.joined_at)
) unread ON true
WHERE cm.user_id = $1
";

impl ChatRepository for PgChatRepository {
    async fn list_user_chats(&self, user_id: UserId) -> DomainResult<Vec<ChatSummaryRecord>> {
        let sql = format!(
            "{CHAT_SUMMARY_QUERY} ORDER BY COALESCE(lm.created_at, c.created_at) DESC, c.id DESC"
        );
        let rows = sqlx::query(&sql)
            .bind(user_id.get())
            .fetch_all(&self.pool)
            .await
            .map_err(map_db_err)?;

        rows.iter()
            .map(Self::row_to_summary)
            .collect::<Result<Vec<_>, _>>()
            .map_err(map_db_err)
    }

    async fn get_chat_for_user(
        &self,
        chat_id: ChatId,
        user_id: UserId,
    ) -> DomainResult<Option<ChatSummaryRecord>> {
        let sql = format!("{CHAT_SUMMARY_QUERY} AND cm.chat_id = $2");
        let row = sqlx::query(&sql)
            .bind(user_id.get())
            .bind(chat_id.get())
            .fetch_optional(&self.pool)
            .await
            .map_err(map_db_err)?;

        row.as_ref()
            .map(Self::row_to_summary)
            .transpose()
            .map_err(map_db_err)
    }

    async fn get_member_access(
        &self,
        chat_id: ChatId,
        user_id: UserId,
    ) -> DomainResult<Option<ChatMemberAccess>> {
        let row = sqlx::query(
            r"
            SELECT c.id, c.type, c.show_history_for_new_members,
                   c.allow_members_send, c.allow_members_poll,
                   c.allow_members_pin, c.allow_members_add,
                   c.is_saved_messages,
                   cm.role, cm.joined_at
            FROM chat_members cm
            JOIN chats c ON c.id = cm.chat_id
            WHERE cm.chat_id = $1 AND cm.user_id = $2
            ",
        )
        .bind(chat_id.get())
        .bind(user_id.get())
        .fetch_optional(&self.pool)
        .await
        .map_err(map_db_err)?;

        let Some(row) = row else {
            return Ok(None);
        };
        let chat_type: DbChatType = row.try_get("type").map_err(map_db_err)?;
        let my_role: DbChatRole = row.try_get("role").map_err(map_db_err)?;
        Ok(Some(ChatMemberAccess {
            chat_id: ChatId(row.try_get("id").map_err(map_db_err)?),
            chat_type: chat_type.into(),
            show_history_for_new_members: row
                .try_get("show_history_for_new_members")
                .map_err(map_db_err)?,
            my_role: my_role.into(),
            joined_at: row.try_get("joined_at").map_err(map_db_err)?,
            permissions: ChatPermissionsRecord {
                allow_members_send: row.try_get("allow_members_send").map_err(map_db_err)?,
                allow_members_poll: row.try_get("allow_members_poll").map_err(map_db_err)?,
                allow_members_pin: row.try_get("allow_members_pin").map_err(map_db_err)?,
                allow_members_add: row.try_get("allow_members_add").map_err(map_db_err)?,
            },
            is_saved_messages: row.try_get("is_saved_messages").map_err(map_db_err)?,
        }))
    }

    async fn get_or_create_saved_chat(&self, user_id: UserId) -> DomainResult<ChatId> {
        let mut tx = self.pool.begin().await.map_err(map_db_err)?;
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
            .bind(format!("saved_chat:{}", user_id.get()))
            .execute(&mut *tx)
            .await
            .map_err(map_db_err)?;

        if let Some(existing) = sqlx::query_scalar::<_, i64>(
            "SELECT id FROM chats WHERE created_by_id = $1 AND is_saved_messages = TRUE LIMIT 1",
        )
        .bind(user_id.get())
        .fetch_optional(&mut *tx)
        .await
        .map_err(map_db_err)?
        {
            tx.commit().await.map_err(map_db_err)?;
            return Ok(ChatId(existing));
        }

        let chat_id = ChatId(
            sqlx::query_scalar(
                "INSERT INTO chats (type, name, created_by_id, show_history_for_new_members, is_saved_messages) \
                 VALUES ('group', 'Избранное', $1, true, true) RETURNING id",
            )
            .bind(user_id.get())
            .fetch_one(&mut *tx)
            .await
            .map_err(map_db_err)?,
        );
        sqlx::query("INSERT INTO chat_members (chat_id, user_id, role) VALUES ($1, $2, 'owner')")
            .bind(chat_id.get())
            .bind(user_id.get())
            .execute(&mut *tx)
            .await
            .map_err(map_db_err)?;
        tx.commit().await.map_err(map_db_err)?;
        Ok(chat_id)
    }

    async fn get_or_create_direct_chat(
        &self,
        creator_id: UserId,
        pair: DirectPair,
    ) -> DomainResult<(ChatId, bool)> {
        let mut tx = self.pool.begin().await.map_err(map_db_err)?;

        // Serialize concurrent direct-chat creation for the exact ordered user pair.
        let lock_key_a = i32::try_from(pair.low().get() & 0x7fff_ffff).unwrap_or(0);
        let lock_key_b = i32::try_from(pair.high().get() & 0x7fff_ffff).unwrap_or(0);
        sqlx::query("SELECT pg_advisory_xact_lock($1, $2)")
            .bind(lock_key_a)
            .bind(lock_key_b)
            .execute(&mut *tx)
            .await
            .map_err(map_db_err)?;

        if let Some(existing) = sqlx::query_scalar::<_, i64>(
            "SELECT chat_id FROM contact_pairs WHERE user_low = $1 AND user_high = $2",
        )
        .bind(pair.low().get())
        .bind(pair.high().get())
        .fetch_optional(&mut *tx)
        .await
        .map_err(map_db_err)?
        {
            tx.commit().await.map_err(map_db_err)?;
            return Ok((ChatId(existing), false));
        }

        let peer_id = if pair.low() == creator_id {
            pair.high()
        } else {
            pair.low()
        };
        let peer_exists: bool =
            sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM users WHERE id = $1)")
                .bind(peer_id.get())
                .fetch_one(&mut *tx)
                .await
                .map_err(map_db_err)?;
        if !peer_exists {
            return Err(DomainError::not_found("target user not found"));
        }

        let chat_id = ChatId(
            sqlx::query_scalar(
                "INSERT INTO chats (type, created_by_id, show_history_for_new_members) \
                 VALUES ('direct', $1, true) RETURNING id",
            )
            .bind(creator_id.get())
            .fetch_one(&mut *tx)
            .await
            .map_err(map_db_err)?,
        );

        sqlx::query("INSERT INTO contact_pairs (user_low, user_high, chat_id) VALUES ($1, $2, $3)")
            .bind(pair.low().get())
            .bind(pair.high().get())
            .bind(chat_id.get())
            .execute(&mut *tx)
            .await
            .map_err(map_db_err)?;

        sqlx::query(
            r"
            INSERT INTO chat_members (chat_id, user_id, role)
            VALUES ($1, $2, 'owner'), ($1, $3, 'member')
            ",
        )
        .bind(chat_id.get())
        .bind(creator_id.get())
        .bind(peer_id.get())
        .execute(&mut *tx)
        .await
        .map_err(map_db_err)?;

        tx.commit().await.map_err(map_db_err)?;
        Ok((chat_id, true))
    }

    async fn create_group_chat(
        &self,
        creator_id: UserId,
        name: &str,
        member_ids: &[UserId],
        show_history_for_new_members: bool,
    ) -> DomainResult<ChatMutationResult> {
        let mut tx = self.pool.begin().await.map_err(map_db_err)?;

        let chat_id = ChatId(
            sqlx::query_scalar(
                "INSERT INTO chats (type, name, created_by_id, show_history_for_new_members) \
                 VALUES ('group', $1, $2, $3) RETURNING id",
            )
            .bind(name)
            .bind(creator_id.get())
            .bind(show_history_for_new_members)
            .fetch_one(&mut *tx)
            .await
            .map_err(map_db_err)?,
        );

        sqlx::query("INSERT INTO chat_members (chat_id, user_id, role) VALUES ($1, $2, 'owner')")
            .bind(chat_id.get())
            .bind(creator_id.get())
            .execute(&mut *tx)
            .await
            .map_err(map_db_err)?;

        let unique_others: Vec<i64> = member_ids
            .iter()
            .copied()
            .filter(|&id| id != creator_id)
            .collect::<BTreeSet<_>>()
            .into_iter()
            .map(UserId::get)
            .collect();

        if !unique_others.is_empty() {
            sqlx::query(
                r"
                INSERT INTO chat_members (chat_id, user_id, role)
                SELECT $1, u.id, 'member'
                FROM users u
                WHERE u.id = ANY($2)
                ON CONFLICT (chat_id, user_id) DO NOTHING
                ",
            )
            .bind(chat_id.get())
            .bind(&unique_others)
            .execute(&mut *tx)
            .await
            .map_err(map_db_err)?;
        }

        let sys_msg = Self::insert_system_message_in_tx(
            &mut tx,
            chat_id,
            creator_id,
            None,
            DbSystemEventType::ChatCreated,
        )
        .await?;
        let all_members = Self::member_ids_in_tx(&mut tx, chat_id).await?;
        tx.commit().await.map_err(map_db_err)?;

        Ok(ChatMutationResult {
            chat_id,
            system_message: Some(sys_msg),
            member_ids: all_members,
        })
    }

    async fn list_members(&self, chat_id: ChatId) -> DomainResult<Vec<ChatMemberRecord>> {
        let rows = sqlx::query(
            r"
            SELECT user_id, role, joined_at, last_read_message_id, last_read_at
            FROM chat_members
            WHERE chat_id = $1
            ORDER BY joined_at ASC, user_id ASC
            ",
        )
        .bind(chat_id.get())
        .fetch_all(&self.pool)
        .await
        .map_err(map_db_err)?;

        rows.into_iter()
            .map(|r| {
                let role: DbChatRole = r.try_get("role")?;
                let last_read: Option<i64> = r.try_get("last_read_message_id")?;
                Ok(ChatMemberRecord {
                    user_id: UserId(r.try_get("user_id")?),
                    role: role.into(),
                    joined_at: r.try_get("joined_at")?,
                    last_read_message_id: last_read.map(MessageId),
                    last_read_at: r.try_get("last_read_at")?,
                })
            })
            .collect::<Result<Vec<_>, sqlx::Error>>()
            .map_err(map_db_err)
    }

    async fn list_member_ids(&self, chat_id: ChatId) -> DomainResult<Vec<UserId>> {
        let ids: Vec<i64> = sqlx::query_scalar(
            "SELECT user_id FROM chat_members WHERE chat_id = $1 ORDER BY user_id",
        )
        .bind(chat_id.get())
        .fetch_all(&self.pool)
        .await
        .map_err(map_db_err)?;
        Ok(ids.into_iter().map(UserId).collect())
    }

    async fn add_member(
        &self,
        chat_id: ChatId,
        actor_id: UserId,
        target_user_id: UserId,
    ) -> DomainResult<ChatMutationResult> {
        let mut tx = self.pool.begin().await.map_err(map_db_err)?;

        let exists: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM users WHERE id = $1)")
            .bind(target_user_id.get())
            .fetch_one(&mut *tx)
            .await
            .map_err(map_db_err)?;
        if !exists {
            return Err(DomainError::not_found("target user not found"));
        }

        let inserted = sqlx::query(
            r"
            INSERT INTO chat_members (chat_id, user_id, role)
            VALUES ($1, $2, 'member')
            ON CONFLICT (chat_id, user_id) DO NOTHING
            ",
        )
        .bind(chat_id.get())
        .bind(target_user_id.get())
        .execute(&mut *tx)
        .await
        .map_err(map_db_err)?
        .rows_affected();

        let sys_msg = if inserted > 0 {
            Some(
                Self::insert_system_message_in_tx(
                    &mut tx,
                    chat_id,
                    actor_id,
                    Some(target_user_id),
                    DbSystemEventType::MemberAdded,
                )
                .await?,
            )
        } else {
            None
        };

        let all_members = Self::member_ids_in_tx(&mut tx, chat_id).await?;
        tx.commit().await.map_err(map_db_err)?;

        Ok(ChatMutationResult {
            chat_id,
            system_message: sys_msg,
            member_ids: all_members,
        })
    }

    async fn remove_member(
        &self,
        chat_id: ChatId,
        actor_id: UserId,
        target_user_id: UserId,
        is_self_leave: bool,
    ) -> DomainResult<ChatMutationResult> {
        let mut tx = self.pool.begin().await.map_err(map_db_err)?;

        let deleted = sqlx::query("DELETE FROM chat_members WHERE chat_id = $1 AND user_id = $2")
            .bind(chat_id.get())
            .bind(target_user_id.get())
            .execute(&mut *tx)
            .await
            .map_err(map_db_err)?
            .rows_affected();

        let sys_msg = if deleted > 0 {
            let ev = if is_self_leave {
                DbSystemEventType::MemberLeft
            } else {
                DbSystemEventType::MemberRemoved
            };
            Some(
                Self::insert_system_message_in_tx(
                    &mut tx,
                    chat_id,
                    actor_id,
                    Some(target_user_id),
                    ev,
                )
                .await?,
            )
        } else {
            None
        };

        let remaining = Self::member_ids_in_tx(&mut tx, chat_id).await?;
        tx.commit().await.map_err(map_db_err)?;

        Ok(ChatMutationResult {
            chat_id,
            system_message: sys_msg,
            member_ids: remaining,
        })
    }

    async fn update_chat(
        &self,
        chat_id: ChatId,
        name: Option<&str>,
        show_history_for_new_members: Option<bool>,
        permissions: ChatPermissionsPatch,
    ) -> DomainResult<bool> {
        let affected = sqlx::query(
            r"
            UPDATE chats
            SET name = COALESCE($2, name),
                show_history_for_new_members = COALESCE($3, show_history_for_new_members),
                allow_members_send = COALESCE($4, allow_members_send),
                allow_members_poll = COALESCE($5, allow_members_poll),
                allow_members_pin  = COALESCE($6, allow_members_pin),
                allow_members_add  = COALESCE($7, allow_members_add)
            WHERE id = $1
            ",
        )
        .bind(chat_id.get())
        .bind(name)
        .bind(show_history_for_new_members)
        .bind(permissions.allow_members_send)
        .bind(permissions.allow_members_poll)
        .bind(permissions.allow_members_pin)
        .bind(permissions.allow_members_add)
        .execute(&self.pool)
        .await
        .map_err(map_db_err)?
        .rows_affected();
        Ok(affected > 0)
    }

    async fn set_notifications_enabled(
        &self,
        chat_id: ChatId,
        user_id: UserId,
        enabled: bool,
    ) -> DomainResult<bool> {
        let affected = sqlx::query(
            "UPDATE chat_members SET notifications_enabled = $3 WHERE chat_id = $1 AND user_id = $2",
        )
        .bind(chat_id.get())
        .bind(user_id.get())
        .bind(enabled)
        .execute(&self.pool)
        .await
        .map_err(map_db_err)?
        .rows_affected();
        Ok(affected > 0)
    }

    async fn set_member_role(
        &self,
        chat_id: ChatId,
        actor_id: UserId,
        target_user_id: UserId,
        role: ChatRole,
    ) -> DomainResult<Option<ChatMutationResult>> {
        let mut tx = self.pool.begin().await.map_err(map_db_err)?;
        let db_role = match role {
            ChatRole::Member => DbChatRole::Member,
            ChatRole::Admin => DbChatRole::Admin,
            ChatRole::Owner => DbChatRole::Owner,
        };
        let affected = sqlx::query(
            "UPDATE chat_members SET role = $3 WHERE chat_id = $1 AND user_id = $2 AND role <> 'owner'",
        )
        .bind(chat_id.get())
        .bind(target_user_id.get())
        .bind(db_role)
        .execute(&mut *tx)
        .await
        .map_err(map_db_err)?
        .rows_affected();
        if affected == 0 {
            return Ok(None);
        }

        let sys_msg = Self::insert_system_message_in_tx(
            &mut tx,
            chat_id,
            actor_id,
            Some(target_user_id),
            DbSystemEventType::RoleChanged,
        )
        .await?;
        let member_ids = Self::member_ids_in_tx(&mut tx, chat_id).await?;
        tx.commit().await.map_err(map_db_err)?;
        Ok(Some(ChatMutationResult {
            chat_id,
            system_message: Some(sys_msg),
            member_ids,
        }))
    }

    async fn swap_chat_avatar(
        &self,
        chat_id: ChatId,
        actor_id: UserId,
        new_key: Option<&str>,
    ) -> DomainResult<Option<ChatMutationResult>> {
        let mut tx = self.pool.begin().await.map_err(map_db_err)?;
        let row = sqlx::query("SELECT avatar_key FROM chats WHERE id = $1 FOR UPDATE")
            .bind(chat_id.get())
            .fetch_optional(&mut *tx)
            .await
            .map_err(map_db_err)?;
        let Some(row) = row else {
            return Ok(None);
        };
        let old_key: Option<String> = row.try_get("avatar_key").map_err(map_db_err)?;

        sqlx::query("UPDATE chats SET avatar_key = $2 WHERE id = $1")
            .bind(chat_id.get())
            .bind(new_key)
            .execute(&mut *tx)
            .await
            .map_err(map_db_err)?;

        if let Some(prev) = old_key
            && new_key != Some(prev.as_str())
        {
            sqlx::query("INSERT INTO file_deletion_outbox (storage_key) VALUES ($1)")
                .bind(prev)
                .execute(&mut *tx)
                .await
                .map_err(map_db_err)?;
        }

        let sys_msg = Self::insert_system_message_in_tx(
            &mut tx,
            chat_id,
            actor_id,
            None,
            DbSystemEventType::ChatAvatarUpdated,
        )
        .await?;
        let member_ids = Self::member_ids_in_tx(&mut tx, chat_id).await?;
        tx.commit().await.map_err(map_db_err)?;
        Ok(Some(ChatMutationResult {
            chat_id,
            system_message: Some(sys_msg),
            member_ids,
        }))
    }

    async fn get_chat_avatar_key(&self, chat_id: ChatId) -> DomainResult<Option<String>> {
        let key: Option<Option<String>> =
            sqlx::query_scalar("SELECT avatar_key FROM chats WHERE id = $1")
                .bind(chat_id.get())
                .fetch_optional(&self.pool)
                .await
                .map_err(map_db_err)?;
        Ok(key.flatten())
    }

    async fn append_system_event(
        &self,
        chat_id: ChatId,
        actor_id: UserId,
        event: SystemEventType,
    ) -> DomainResult<ChatMutationResult> {
        let db_ev = match event {
            SystemEventType::ChatCreated => DbSystemEventType::ChatCreated,
            SystemEventType::MemberAdded => DbSystemEventType::MemberAdded,
            SystemEventType::MemberRemoved => DbSystemEventType::MemberRemoved,
            SystemEventType::MemberLeft => DbSystemEventType::MemberLeft,
            SystemEventType::RoleChanged => DbSystemEventType::RoleChanged,
            SystemEventType::CallStarted => DbSystemEventType::CallStarted,
            SystemEventType::CallEnded => DbSystemEventType::CallEnded,
            SystemEventType::MessagePinned => DbSystemEventType::MessagePinned,
            SystemEventType::MessageUnpinned => DbSystemEventType::MessageUnpinned,
            SystemEventType::ChatAvatarUpdated => DbSystemEventType::ChatAvatarUpdated,
        };
        let mut tx = self.pool.begin().await.map_err(map_db_err)?;
        let sys_msg =
            Self::insert_system_message_in_tx(&mut tx, chat_id, actor_id, None, db_ev).await?;
        let member_ids = Self::member_ids_in_tx(&mut tx, chat_id).await?;
        tx.commit().await.map_err(map_db_err)?;
        Ok(ChatMutationResult {
            chat_id,
            system_message: Some(sys_msg),
            member_ids,
        })
    }

    async fn delete_group_chat(&self, chat_id: ChatId) -> DomainResult<Vec<UserId>> {
        let mut tx = self.pool.begin().await.map_err(map_db_err)?;
        let avatar_key: Option<Option<String>> =
            sqlx::query_scalar("SELECT avatar_key FROM chats WHERE id = $1 FOR UPDATE")
                .bind(chat_id.get())
                .fetch_optional(&mut *tx)
                .await
                .map_err(map_db_err)?;
        let Some(avatar_key) = avatar_key else {
            return Err(DomainError::not_found("chat not found"));
        };

        let member_ids = Self::member_ids_in_tx(&mut tx, chat_id).await?;

        let mut keys: Vec<String> = Vec::new();
        if let Some(k) = avatar_key {
            keys.push(k);
        }
        let file_keys: Vec<String> = sqlx::query_scalar(
            r"
            SELECT mf.storage_key
            FROM message_files mf
            JOIN messages m ON m.id = mf.message_id
            WHERE m.chat_id = $1
            UNION ALL
            SELECT vm.storage_key
            FROM voice_messages vm
            JOIN messages m ON m.id = vm.message_id
            WHERE m.chat_id = $1
            ",
        )
        .bind(chat_id.get())
        .fetch_all(&mut *tx)
        .await
        .map_err(map_db_err)?;
        keys.extend(file_keys);

        for key in keys {
            sqlx::query("INSERT INTO file_deletion_outbox (storage_key) VALUES ($1)")
                .bind(key)
                .execute(&mut *tx)
                .await
                .map_err(map_db_err)?;
        }

        // Break circular pointers before deleting chat so FK cascades proceed cleanly.
        sqlx::query("UPDATE chat_members SET last_read_message_id = NULL WHERE chat_id = $1")
            .bind(chat_id.get())
            .execute(&mut *tx)
            .await
            .map_err(map_db_err)?;
        sqlx::query("UPDATE chats SET last_message_id = NULL WHERE id = $1")
            .bind(chat_id.get())
            .execute(&mut *tx)
            .await
            .map_err(map_db_err)?;
        sqlx::query("DELETE FROM chats WHERE id = $1")
            .bind(chat_id.get())
            .execute(&mut *tx)
            .await
            .map_err(map_db_err)?;

        tx.commit().await.map_err(map_db_err)?;
        Ok(member_ids)
    }
}
