//! Typed REST helpers for chats and messages with SQLite cache + outbox integration.

use chrono::Utc;
use messenger_protocol::chat::{AddChatMemberRequest, ChatDto, CreateChatRequest};
use messenger_protocol::enums::ChatType;
use messenger_protocol::ids::{ChatId, MessageId, UserId};
use messenger_protocol::message::{
    EditMessageRequest, MarkReadRequest, MessageDto, MessagePageDto, ReadReceiptResponse,
    SendMessageRequest,
};
use reqwest::Method;

use crate::auth::AuthSessionManager;
use crate::cache::{LocalCache, OutboxItem, OutboxStatus};
use crate::error::ClientResult;

impl AuthSessionManager {
    pub async fn list_chats(&self) -> ClientResult<Vec<ChatDto>> {
        self.request_json(Method::GET, "/api/v1/chats", Option::<&()>::None)
            .await
    }

    pub async fn create_direct_chat(&self, peer_id: UserId) -> ClientResult<ChatDto> {
        self.request_json(
            Method::POST,
            "/api/v1/chats",
            Some(&CreateChatRequest {
                chat_type: ChatType::Direct,
                name: None,
                member_ids: vec![peer_id],
                show_history_for_new_members: true,
            }),
        )
        .await
    }

    pub async fn open_saved_chat(&self) -> ClientResult<ChatDto> {
        self.request_json(Method::POST, "/api/v1/chats/saved", Option::<&()>::None)
            .await
    }

    pub async fn create_group_chat(
        &self,
        name: String,
        member_ids: Vec<UserId>,
        show_history_for_new_members: bool,
    ) -> ClientResult<ChatDto> {
        self.request_json(
            Method::POST,
            "/api/v1/chats",
            Some(&CreateChatRequest {
                chat_type: ChatType::Group,
                name: Some(name),
                member_ids,
                show_history_for_new_members,
            }),
        )
        .await
    }

    pub async fn add_chat_member(&self, chat_id: ChatId, user_id: UserId) -> ClientResult<()> {
        let path = format!("/api/v1/chats/{chat_id}/members");
        self.send_empty_authorized(Method::POST, &path, Some(&AddChatMemberRequest { user_id }))
            .await
    }

    pub async fn list_messages(
        &self,
        chat_id: ChatId,
        before: Option<MessageId>,
        limit: u32,
    ) -> ClientResult<MessagePageDto> {
        let path = match before {
            Some(id) => format!("/api/v1/chats/{chat_id}/messages?before={id}&limit={limit}"),
            None => format!("/api/v1/chats/{chat_id}/messages?limit={limit}"),
        };
        self.request_json(Method::GET, &path, Option::<&()>::None)
            .await
    }

    pub async fn send_message(
        &self,
        chat_id: ChatId,
        client_nonce: String,
        content: String,
        reply_to_message_id: Option<MessageId>,
    ) -> ClientResult<MessageDto> {
        let path = format!("/api/v1/chats/{chat_id}/messages");
        self.request_json(
            Method::POST,
            &path,
            Some(&SendMessageRequest {
                client_nonce,
                content: Some(content),
                reply_to_message_id,
                forwarded_from_id: None,
                is_silent: false,
                upload_tokens: Vec::new(),
            }),
        )
        .await
    }

    pub async fn edit_message(
        &self,
        chat_id: ChatId,
        message_id: MessageId,
        content: String,
    ) -> ClientResult<MessageDto> {
        let path = format!("/api/v1/chats/{chat_id}/messages/{message_id}");
        self.request_json(Method::PUT, &path, Some(&EditMessageRequest { content }))
            .await
    }

    pub async fn delete_message(&self, chat_id: ChatId, message_id: MessageId) -> ClientResult<()> {
        let path = format!("/api/v1/chats/{chat_id}/messages/{message_id}");
        self.send_empty_authorized(Method::DELETE, &path, Option::<&()>::None)
            .await
    }

    pub async fn mark_read(
        &self,
        chat_id: ChatId,
        last_read_message_id: MessageId,
    ) -> ClientResult<ReadReceiptResponse> {
        let path = format!("/api/v1/chats/{chat_id}/read");
        self.request_json(
            Method::POST,
            &path,
            Some(&MarkReadRequest {
                last_read_message_id,
            }),
        )
        .await
    }

    /// Persists an optimistic outgoing message to SQLite first, then sends immediately.
    pub async fn send_message_with_outbox(
        &self,
        cache: &LocalCache,
        chat_id: ChatId,
        client_nonce: String,
        content: String,
        reply_to_message_id: Option<MessageId>,
    ) -> ClientResult<MessageDto> {
        let item = OutboxItem {
            client_nonce: client_nonce.clone(),
            chat_id,
            content: content.clone(),
            reply_to_message_id,
            created_at: Utc::now(),
            status: OutboxStatus::Pending,
        };
        cache.enqueue_outbox(&item).await?;

        match self
            .send_message(chat_id, client_nonce.clone(), content, reply_to_message_id)
            .await
        {
            Ok(msg) => {
                cache.upsert_messages(std::slice::from_ref(&msg)).await?;
                cache.remove_outbox(&client_nonce).await?;
                Ok(msg)
            }
            Err(err) => {
                let _ = cache
                    .mark_outbox_failed(&client_nonce, &err.to_string())
                    .await;
                Err(err)
            }
        }
    }

    /// Retries all queued/failed outbox messages in FIFO order.
    pub async fn flush_outbox(
        &self,
        cache: &LocalCache,
    ) -> ClientResult<Vec<(String, MessageDto)>> {
        let items = cache.list_outbox(None).await?;
        let mut sent = Vec::new();
        for item in items {
            match self
                .send_message(
                    item.chat_id,
                    item.client_nonce.clone(),
                    item.content,
                    item.reply_to_message_id,
                )
                .await
            {
                Ok(msg) => {
                    cache.upsert_messages(std::slice::from_ref(&msg)).await?;
                    cache.remove_outbox(&item.client_nonce).await?;
                    sent.push((item.client_nonce, msg));
                }
                Err(err) => {
                    let _ = cache
                        .mark_outbox_failed(&item.client_nonce, &err.to_string())
                        .await;
                }
            }
        }
        Ok(sent)
    }
}
