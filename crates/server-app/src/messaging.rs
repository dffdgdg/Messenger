//! Chat and messaging use-cases enforcing strict membership, forwarding, and role invariants.

use std::sync::Arc;

use chrono::Utc;
use messenger_domain::enums::{ChatRole, ChatType};
use messenger_domain::error::{DomainError, DomainResult};
use messenger_domain::file::MAX_ATTACHMENTS_PER_MESSAGE;
use messenger_domain::ids::{ChatId, DirectPair, MessageId, UserId};
use messenger_domain::permissions::{
    Actor, ensure_can_add_member, ensure_can_delete_message, ensure_can_edit_message,
    ensure_can_pin_message, ensure_can_remove_member,
};
use messenger_domain::validation::{validate_chat_name, validate_message_content};

use crate::ports::{
    ChatCountsRecord, ChatMemberAccess, ChatMemberRecord, ChatRepository, ChatSummaryRecord,
    HistoryQuery, MessageFileRecord, MessagePageRecord, MessageRecord, MessageRepository,
    NewUserMessage, ReadReceiptRecord, RealtimeEvent, RealtimePublisher,
};

#[derive(Debug, Clone)]
pub struct MessagingService<C, M, P> {
    chats: Arc<C>,
    messages: Arc<M>,
    realtime: Arc<P>,
}

impl<C, M, P> MessagingService<C, M, P>
where
    C: ChatRepository,
    M: MessageRepository,
    P: RealtimePublisher,
{
    pub fn new(chats: Arc<C>, messages: Arc<M>, realtime: Arc<P>) -> Self {
        Self {
            chats,
            messages,
            realtime,
        }
    }

    pub async fn list_user_chats(&self, user_id: UserId) -> DomainResult<Vec<ChatSummaryRecord>> {
        self.chats.list_user_chats(user_id).await
    }

    pub async fn get_chat_for_user(
        &self,
        chat_id: ChatId,
        user_id: UserId,
    ) -> DomainResult<ChatSummaryRecord> {
        self.chats
            .get_chat_for_user(chat_id, user_id)
            .await?
            .ok_or_else(|| DomainError::forbidden("not a member of this chat"))
    }

    pub async fn create_chat(
        &self,
        creator_id: UserId,
        chat_type: ChatType,
        name: Option<&str>,
        member_ids: &[UserId],
        show_history_for_new_members: bool,
    ) -> DomainResult<ChatSummaryRecord> {
        match chat_type {
            ChatType::Direct => {
                let Some(&peer_id) = member_ids.iter().find(|&&id| id != creator_id) else {
                    return Err(DomainError::validation(
                        "direct chat requires exactly one other user_id",
                    ));
                };
                if member_ids
                    .iter()
                    .any(|&id| id != creator_id && id != peer_id)
                {
                    return Err(DomainError::validation(
                        "direct chat cannot have more than two participants",
                    ));
                }
                let pair = DirectPair::try_new(creator_id, peer_id).ok_or_else(|| {
                    DomainError::validation("cannot create direct chat with self")
                })?;
                let (chat_id, _) = self
                    .chats
                    .get_or_create_direct_chat(creator_id, pair)
                    .await?;
                self.get_chat_for_user(chat_id, creator_id).await
            }
            ChatType::Group => {
                let validated_name = validate_chat_name(name.unwrap_or_default())?;
                let mutation = self
                    .chats
                    .create_group_chat(
                        creator_id,
                        validated_name,
                        member_ids,
                        show_history_for_new_members,
                    )
                    .await?;
                if let Some(sys_msg) = mutation.system_message {
                    self.publish_best_effort(
                        &mutation.member_ids,
                        &RealtimeEvent::MessageCreated {
                            message: Box::new(sys_msg),
                            client_nonce: None,
                        },
                    )
                    .await;
                }
                self.get_chat_for_user(mutation.chat_id, creator_id).await
            }
            ChatType::Department | ChatType::DepartmentHeads => Err(DomainError::validation(
                "department chats are managed through department administration",
            )),
        }
    }

    pub async fn list_members(
        &self,
        chat_id: ChatId,
        actor_id: UserId,
    ) -> DomainResult<Vec<ChatMemberRecord>> {
        let _ = self.require_member(chat_id, actor_id).await?;
        self.chats.list_members(chat_id).await
    }

    pub async fn open_saved_chat(&self, user_id: UserId) -> DomainResult<ChatSummaryRecord> {
        let chat_id = self.chats.get_or_create_saved_chat(user_id).await?;
        self.get_chat_for_user(chat_id, user_id).await
    }

    pub async fn add_member(
        &self,
        actor: &Actor,
        chat_id: ChatId,
        target_user_id: UserId,
    ) -> DomainResult<()> {
        let access = self.chats.get_member_access(chat_id, actor.user_id).await?;
        let (chat_type, actor_role, allow_add, is_saved) = match access {
            Some(a) => (
                a.chat_type,
                Some(a.my_role),
                a.permissions.allow_members_add,
                a.is_saved_messages,
            ),
            None if actor.is_admin => {
                return Err(DomainError::forbidden(
                    "admin must inspect chat via dedicated admin endpoint",
                ));
            }
            None => return Err(DomainError::forbidden("not a member of this chat")),
        };
        if is_saved {
            return Err(DomainError::validation(
                "cannot add members to Saved Messages",
            ));
        }
        if chat_type == ChatType::Direct || !allow_add {
            ensure_can_add_member(actor, chat_type, actor_role)?;
        }

        let mutation = self
            .chats
            .add_member(chat_id, actor.user_id, target_user_id)
            .await?;
        if let Some(sys_msg) = mutation.system_message {
            self.publish_best_effort(
                &mutation.member_ids,
                &RealtimeEvent::MessageCreated {
                    message: Box::new(sys_msg),
                    client_nonce: None,
                },
            )
            .await;
        }
        Ok(())
    }

    pub async fn remove_member(
        &self,
        actor: &Actor,
        chat_id: ChatId,
        target_user_id: UserId,
    ) -> DomainResult<()> {
        let access = self.require_member(chat_id, actor.user_id).await?;
        if access.is_saved_messages {
            return Err(DomainError::validation(
                "cannot leave or remove members from Saved Messages",
            ));
        }
        let members = self.chats.list_members(chat_id).await?;
        let target = members
            .iter()
            .find(|m| m.user_id == target_user_id)
            .ok_or_else(|| DomainError::not_found("target user is not a member of this chat"))?;

        ensure_can_remove_member(
            actor,
            access.chat_type,
            Some(access.my_role),
            target_user_id,
            target.role,
        )?;

        let is_self_leave = actor.user_id == target_user_id;
        let mutation = self
            .chats
            .remove_member(chat_id, actor.user_id, target_user_id, is_self_leave)
            .await?;

        self.publish_best_effort(&[target_user_id], &RealtimeEvent::ChatRemoved { chat_id })
            .await;
        if let Some(sys_msg) = mutation.system_message {
            self.publish_best_effort(
                &mutation.member_ids,
                &RealtimeEvent::MessageCreated {
                    message: Box::new(sys_msg),
                    client_nonce: None,
                },
            )
            .await;
        }
        Ok(())
    }

    pub async fn delete_group_chat(&self, actor: &Actor, chat_id: ChatId) -> DomainResult<()> {
        let access = self
            .chats
            .get_member_access(chat_id, actor.user_id)
            .await?
            .ok_or_else(|| DomainError::forbidden("not a member of this chat"))?;
        if access.chat_type != ChatType::Group || access.is_saved_messages {
            return Err(DomainError::validation(
                "only user-created group chats can be deleted",
            ));
        }
        if access.my_role != ChatRole::Owner && !actor.is_admin {
            return Err(DomainError::forbidden(
                "only the group owner or an admin may delete this group",
            ));
        }
        let member_ids = self.chats.delete_group_chat(chat_id).await?;
        self.publish_best_effort(&member_ids, &RealtimeEvent::ChatRemoved { chat_id })
            .await;
        Ok(())
    }

    pub async fn get_thread(
        &self,
        chat_id: ChatId,
        user_id: UserId,
        root_message_id: MessageId,
        limit: u32,
    ) -> DomainResult<(MessageRecord, Vec<MessageRecord>)> {
        let access = self.require_member(chat_id, user_id).await?;
        self.messages
            .list_thread(
                chat_id,
                user_id,
                access.history_cutoff(),
                root_message_id,
                limit,
            )
            .await?
            .ok_or_else(|| DomainError::not_found("thread root message not found"))
    }

    pub async fn list_messages(
        &self,
        chat_id: ChatId,
        user_id: UserId,
        query: HistoryQuery,
    ) -> DomainResult<MessagePageRecord> {
        let access = self.require_member(chat_id, user_id).await?;
        self.messages
            .list_messages(chat_id, user_id, access.history_cutoff(), query)
            .await
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "message send inputs map directly to validated domain fields"
    )]
    pub async fn send_message(
        &self,
        chat_id: ChatId,
        sender_id: UserId,
        client_nonce: String,
        content: Option<&str>,
        reply_to_message_id: Option<MessageId>,
        forwarded_from_id: Option<MessageId>,
        upload_token_hashes: Vec<[u8; 32]>,
    ) -> DomainResult<MessageRecord> {
        self.send_message_with_silent(
            chat_id,
            sender_id,
            client_nonce,
            content,
            reply_to_message_id,
            forwarded_from_id,
            false,
            upload_token_hashes,
        )
        .await
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "message send inputs map directly to validated domain fields including silent delivery"
    )]
    pub async fn send_message_with_silent(
        &self,
        chat_id: ChatId,
        sender_id: UserId,
        client_nonce: String,
        content: Option<&str>,
        reply_to_message_id: Option<MessageId>,
        forwarded_from_id: Option<MessageId>,
        is_silent: bool,
        mut upload_token_hashes: Vec<[u8; 32]>,
    ) -> DomainResult<MessageRecord> {
        let access = self.require_member(chat_id, sender_id).await?;
        if !access.can_send() {
            return Err(DomainError::forbidden(
                "only chat admins or owners may send messages in this chat",
            ));
        }

        upload_token_hashes.sort_unstable();
        upload_token_hashes.dedup();
        if upload_token_hashes.len() > MAX_ATTACHMENTS_PER_MESSAGE {
            return Err(DomainError::validation(format!(
                "too many attachments (max {MAX_ATTACHMENTS_PER_MESSAGE})"
            )));
        }

        let clean_content = match content {
            Some(raw) => Some(validate_message_content(raw)?.to_owned()),
            None => None,
        };
        if clean_content.is_none() && forwarded_from_id.is_none() && upload_token_hashes.is_empty()
        {
            return Err(DomainError::validation(
                "message must contain text, attachments, or a forwarded message",
            ));
        }

        let record = self
            .messages
            .send_user_message(&NewUserMessage {
                chat_id,
                sender_id,
                content: clean_content,
                reply_to_message_id,
                forwarded_from_id,
                is_silent,
                upload_token_hashes,
            })
            .await?;

        let member_ids = self.chats.list_member_ids(chat_id).await?;
        self.publish_best_effort(
            &member_ids,
            &RealtimeEvent::MessageCreated {
                message: Box::new(record.clone()),
                client_nonce: if client_nonce.trim().is_empty() {
                    None
                } else {
                    Some(client_nonce)
                },
            },
        )
        .await;

        Ok(record)
    }

    pub async fn edit_message(
        &self,
        chat_id: ChatId,
        message_id: MessageId,
        actor_id: UserId,
        content: &str,
    ) -> DomainResult<MessageRecord> {
        let _ = self.require_member(chat_id, actor_id).await?;
        let clean = validate_message_content(content)?;

        let (sender_id, is_deleted) = self
            .messages
            .find_message_chat_and_sender(chat_id, message_id)
            .await?
            .ok_or_else(|| DomainError::not_found("message not found"))?;
        if is_deleted {
            return Err(DomainError::conflict("cannot edit a deleted message"));
        }
        ensure_can_edit_message(actor_id, sender_id)?;

        let updated = self
            .messages
            .edit_message(chat_id, message_id, clean)
            .await?
            .ok_or_else(|| DomainError::not_found("message not found"))?;

        let member_ids = self.chats.list_member_ids(chat_id).await?;
        self.publish_best_effort(
            &member_ids,
            &RealtimeEvent::MessageUpdated {
                message: Box::new(updated.clone()),
            },
        )
        .await;
        Ok(updated)
    }

    pub async fn delete_message(
        &self,
        actor: &Actor,
        chat_id: ChatId,
        message_id: MessageId,
    ) -> DomainResult<()> {
        let access = self.require_member(chat_id, actor.user_id).await?;
        let (sender_id, is_deleted) = self
            .messages
            .find_message_chat_and_sender(chat_id, message_id)
            .await?
            .ok_or_else(|| DomainError::not_found("message not found"))?;
        if is_deleted {
            return Ok(());
        }
        ensure_can_delete_message(actor, access.my_role, sender_id)?;

        if self
            .messages
            .soft_delete_message(chat_id, message_id)
            .await?
        {
            let member_ids = self.chats.list_member_ids(chat_id).await?;
            self.publish_best_effort(
                &member_ids,
                &RealtimeEvent::MessageDeleted {
                    chat_id,
                    message_id,
                },
            )
            .await;
        }
        Ok(())
    }

    pub async fn set_pinned(
        &self,
        actor: &Actor,
        chat_id: ChatId,
        message_id: MessageId,
        pinned: bool,
    ) -> DomainResult<()> {
        let access = self.require_member(chat_id, actor.user_id).await?;
        if !access.permissions.allow_members_pin {
            ensure_can_pin_message(actor, access.my_role)?;
        }

        let pinned_at = self
            .messages
            .set_pinned(chat_id, message_id, actor.user_id, pinned)
            .await?;

        let member_ids = self.chats.list_member_ids(chat_id).await?;
        let event = if pinned {
            RealtimeEvent::MessagePinned {
                chat_id,
                message_id,
                pinned_by_user_id: actor.user_id,
                pinned_at: pinned_at.unwrap_or_else(Utc::now),
            }
        } else {
            RealtimeEvent::MessageUnpinned {
                chat_id,
                message_id,
            }
        };
        self.publish_best_effort(&member_ids, &event).await;
        Ok(())
    }

    pub async fn toggle_reaction(
        &self,
        chat_id: ChatId,
        message_id: MessageId,
        user_id: UserId,
        emoji: &str,
    ) -> DomainResult<Vec<crate::ports::MessageReactionRecord>> {
        let _ = self.require_member(chat_id, user_id).await?;
        let trimmed = emoji.trim();
        let char_len = trimmed.chars().count();
        if char_len == 0 || char_len > 16 {
            return Err(DomainError::validation(
                "reaction emoji must be between 1 and 16 characters",
            ));
        }
        let reactions = self
            .messages
            .toggle_reaction(chat_id, message_id, user_id, trimmed)
            .await?
            .ok_or_else(|| DomainError::not_found("message not found or deleted"))?;

        let member_ids = self.chats.list_member_ids(chat_id).await?;
        self.publish_best_effort(
            &member_ids,
            &RealtimeEvent::MessageReactionsUpdated {
                chat_id,
                message_id,
                reactions: reactions.clone(),
            },
        )
        .await;
        Ok(reactions)
    }

    pub async fn mark_read(
        &self,
        chat_id: ChatId,
        user_id: UserId,
        last_read_message_id: MessageId,
    ) -> DomainResult<ReadReceiptRecord> {
        let access = self.require_member(chat_id, user_id).await?;
        let receipt = self
            .messages
            .mark_read(
                chat_id,
                user_id,
                last_read_message_id,
                access.history_cutoff(),
            )
            .await?
            .ok_or_else(|| DomainError::not_found("message not found in this chat"))?;

        let member_ids = self.chats.list_member_ids(chat_id).await?;
        self.publish_best_effort(
            &member_ids,
            &RealtimeEvent::ReadPointerUpdated {
                receipt: receipt.clone(),
            },
        )
        .await;
        Ok(receipt)
    }

    pub async fn broadcast_typing(
        &self,
        chat_id: ChatId,
        user_id: UserId,
        is_typing: bool,
    ) -> DomainResult<()> {
        // Strictly enforces chat membership (fixes legacy SignalR typing injection IDOR).
        let _ = self.require_member(chat_id, user_id).await?;
        let member_ids: Vec<UserId> = self
            .chats
            .list_member_ids(chat_id)
            .await?
            .into_iter()
            .filter(|&id| id != user_id)
            .collect();
        self.publish_best_effort(
            &member_ids,
            &RealtimeEvent::UserTyping {
                chat_id,
                user_id,
                is_typing,
            },
        )
        .await;
        Ok(())
    }

    pub async fn get_chat_counts(
        &self,
        chat_id: ChatId,
        user_id: UserId,
    ) -> DomainResult<ChatCountsRecord> {
        let access = self.require_member(chat_id, user_id).await?;
        self.messages
            .get_chat_counts(chat_id, access.history_cutoff())
            .await
    }

    pub async fn update_chat(
        &self,
        actor: &Actor,
        chat_id: ChatId,
        name: Option<&str>,
        show_history_for_new_members: Option<bool>,
        permissions: crate::ports::ChatPermissionsPatch,
    ) -> DomainResult<ChatSummaryRecord> {
        let access = self.require_member(chat_id, actor.user_id).await?;
        if access.chat_type == ChatType::Direct {
            return Err(DomainError::validation("direct chats cannot be modified"));
        }
        if !actor.is_admin && !matches!(access.my_role, ChatRole::Owner | ChatRole::Admin) {
            return Err(DomainError::forbidden("chat admin privileges required"));
        }
        let clean_name = match name {
            Some(raw) => Some(validate_chat_name(raw)?),
            None => None,
        };
        let updated = self
            .chats
            .update_chat(
                chat_id,
                clean_name,
                show_history_for_new_members,
                permissions,
            )
            .await?;
        if !updated {
            return Err(DomainError::not_found("chat not found"));
        }
        let summary = self.get_chat_for_user(chat_id, actor.user_id).await?;
        let permissions_changed = permissions.allow_members_send.is_some()
            || permissions.allow_members_poll.is_some()
            || permissions.allow_members_pin.is_some()
            || permissions.allow_members_add.is_some();
        if permissions_changed {
            let member_ids = self.chats.list_member_ids(chat_id).await?;
            self.publish_best_effort(
                &member_ids,
                &RealtimeEvent::ChatPermissionsUpdated {
                    chat_id,
                    permissions: summary.permissions,
                },
            )
            .await;
        }
        Ok(summary)
    }

    /// Updates notification mute preference strictly for an existing member (fixes legacy IDOR).
    pub async fn set_chat_notifications(
        &self,
        chat_id: ChatId,
        user_id: UserId,
        enabled: bool,
    ) -> DomainResult<()> {
        let _ = self.require_member(chat_id, user_id).await?;
        let updated = self
            .chats
            .set_notifications_enabled(chat_id, user_id, enabled)
            .await?;
        if !updated {
            return Err(DomainError::forbidden("not a member of this chat"));
        }
        Ok(())
    }

    pub async fn set_member_role(
        &self,
        actor: &Actor,
        chat_id: ChatId,
        target_user_id: UserId,
        role: ChatRole,
    ) -> DomainResult<()> {
        let access = self.require_member(chat_id, actor.user_id).await?;
        if access.chat_type == ChatType::Direct {
            return Err(DomainError::validation(
                "roles do not apply to direct chats",
            ));
        }
        if !actor.is_admin && access.my_role != ChatRole::Owner {
            return Err(DomainError::forbidden(
                "only the chat owner or global admin can change member roles",
            ));
        }
        if role == ChatRole::Owner {
            return Err(DomainError::validation(
                "cannot assign owner role via this endpoint",
            ));
        }
        let mutation = self
            .chats
            .set_member_role(chat_id, actor.user_id, target_user_id, role)
            .await?
            .ok_or_else(|| DomainError::not_found("target user is not a member of this chat"))?;
        if let Some(sys_msg) = mutation.system_message {
            self.publish_best_effort(
                &mutation.member_ids,
                &RealtimeEvent::MessageCreated {
                    message: Box::new(sys_msg),
                    client_nonce: None,
                },
            )
            .await;
        }
        Ok(())
    }

    pub async fn ensure_can_manage_chat_avatar(
        &self,
        actor: &Actor,
        chat_id: ChatId,
    ) -> DomainResult<()> {
        let access = self.require_member(chat_id, actor.user_id).await?;
        if access.chat_type == ChatType::Direct {
            return Err(DomainError::validation("direct chats do not have avatars"));
        }
        if !actor.is_admin && !matches!(access.my_role, ChatRole::Owner | ChatRole::Admin) {
            return Err(DomainError::forbidden("chat admin privileges required"));
        }
        Ok(())
    }

    pub async fn swap_chat_avatar(
        &self,
        actor: &Actor,
        chat_id: ChatId,
        new_key: Option<&str>,
    ) -> DomainResult<()> {
        self.ensure_can_manage_chat_avatar(actor, chat_id).await?;
        let mutation = self
            .chats
            .swap_chat_avatar(chat_id, actor.user_id, new_key)
            .await?
            .ok_or_else(|| DomainError::not_found("chat not found"))?;
        if let Some(sys_msg) = mutation.system_message {
            self.publish_best_effort(
                &mutation.member_ids,
                &RealtimeEvent::MessageCreated {
                    message: Box::new(sys_msg),
                    client_nonce: None,
                },
            )
            .await;
        }
        Ok(())
    }

    pub async fn get_chat_avatar_key(
        &self,
        chat_id: ChatId,
        viewer_id: UserId,
    ) -> DomainResult<Option<String>> {
        let _ = self.require_member(chat_id, viewer_id).await?;
        self.chats.get_chat_avatar_key(chat_id).await
    }

    pub async fn list_pinned_messages(
        &self,
        chat_id: ChatId,
        user_id: UserId,
    ) -> DomainResult<Vec<MessageRecord>> {
        let access = self.require_member(chat_id, user_id).await?;
        self.messages
            .list_pinned_messages(chat_id, user_id, access.history_cutoff())
            .await
    }

    pub async fn list_chat_files(
        &self,
        chat_id: ChatId,
        user_id: UserId,
        before_id: Option<MessageId>,
        limit: u32,
    ) -> DomainResult<Vec<MessageFileRecord>> {
        let access = self.require_member(chat_id, user_id).await?;
        self.messages
            .list_chat_files(chat_id, access.history_cutoff(), before_id, limit)
            .await
    }

    pub async fn list_chat_polls(
        &self,
        chat_id: ChatId,
        user_id: UserId,
        before_id: Option<MessageId>,
        limit: u32,
    ) -> DomainResult<Vec<MessageRecord>> {
        let access = self.require_member(chat_id, user_id).await?;
        self.messages
            .list_chat_polls(chat_id, user_id, access.history_cutoff(), before_id, limit)
            .await
    }

    async fn require_member(
        &self,
        chat_id: ChatId,
        user_id: UserId,
    ) -> DomainResult<ChatMemberAccess> {
        self.chats
            .get_member_access(chat_id, user_id)
            .await?
            .ok_or_else(|| DomainError::forbidden("not a member of this chat"))
    }

    async fn publish_best_effort(&self, recipients: &[UserId], event: &RealtimeEvent) {
        if recipients.is_empty() {
            return;
        }
        let _ = self.realtime.publish_to_users(recipients, event).await;
    }
}
