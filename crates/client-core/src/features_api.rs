//! Typed Slice 3 REST helpers for users, search, polls, departments, files, and avatars.

use chrono::{DateTime, Utc};
use messenger_protocol::department::DepartmentDto;
use messenger_protocol::enums::UserStatusType;
use messenger_protocol::features::{
    CreatePollRequest, CreatedPollResponse, SearchMessagesRequest, SearchResultsDto,
    VotePollRequest,
};
use messenger_protocol::file::{AvatarUpdatedResponse, PendingUploadDto};
use messenger_protocol::ids::{ChatId, MessageId, PollId, PollOptionId, UserId};
use messenger_protocol::message::{MessageDto, PollDto, SendMessageRequest};
use messenger_protocol::user::{
    SetStatusRequest, UpdateProfileRequest, UserSettingsDto, UserSummaryDto,
};
use reqwest::{Method, StatusCode, multipart};

use crate::auth::{AuthSessionManager, map_error_response, parse_json_response};
use crate::error::{ClientError, ClientResult};

fn append_audit_query_pairs(
    pairs: &mut url::form_urlencoded::Serializer<'_, url::UrlQuery<'_>>,
    filter: &messenger_protocol::user::AuditLogQueryDto,
) {
    if let Some(t) = filter
        .target_type
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        pairs.append_pair("target_type", t);
    }
    if let Some(a) = filter
        .action
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        pairs.append_pair("action", a);
    }
    if let Some(aid) = filter.actor_id {
        pairs.append_pair("actor_id", &aid.to_string());
    }
    if let Some(did) = filter.department_id {
        pairs.append_pair("department_id", &did.to_string());
    }
    if let Some(tid) = filter.target_id {
        pairs.append_pair("target_id", &tid.to_string());
    }
    if let Some(df) = filter.date_from {
        pairs.append_pair("date_from", &df.to_string());
    }
    if let Some(dt) = filter.date_to {
        pairs.append_pair("date_to", &dt.to_string());
    }
    if let Some(q) = filter
        .query
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        pairs.append_pair("query", q);
    }
}

impl AuthSessionManager {
    pub async fn list_users(
        &self,
        after_id: Option<UserId>,
        limit: u32,
    ) -> ClientResult<Vec<UserSummaryDto>> {
        let path = match after_id {
            Some(id) => format!("/api/v1/users?after_id={id}&limit={limit}"),
            None => format!("/api/v1/users?limit={limit}"),
        };
        self.request_json(Method::GET, &path, Option::<&()>::None)
            .await
    }

    pub async fn update_profile(
        &self,
        surname: Option<String>,
        name: Option<String>,
        midname: Option<String>,
    ) -> ClientResult<UserSummaryDto> {
        self.request_json(
            Method::PUT,
            "/api/v1/users/me/profile",
            Some(&UpdateProfileRequest {
                surname,
                name,
                midname,
            }),
        )
        .await
    }

    pub async fn set_status(
        &self,
        status_type: UserStatusType,
        expires_at: Option<DateTime<Utc>>,
    ) -> ClientResult<UserSummaryDto> {
        self.request_json(
            Method::POST,
            "/api/v1/users/me/status",
            Some(&SetStatusRequest {
                status_type,
                expires_at,
            }),
        )
        .await
    }

    pub async fn get_settings(&self) -> ClientResult<UserSettingsDto> {
        self.request_json(
            Method::GET,
            "/api/v1/users/me/settings",
            Option::<&()>::None,
        )
        .await
    }

    pub async fn update_settings(
        &self,
        settings: &UserSettingsDto,
    ) -> ClientResult<UserSettingsDto> {
        self.request_json(Method::PUT, "/api/v1/users/me/settings", Some(settings))
            .await
    }

    pub async fn pin_message(&self, chat_id: ChatId, message_id: MessageId) -> ClientResult<()> {
        let path = format!("/api/v1/chats/{chat_id}/messages/{message_id}/pin");
        self.send_empty_authorized(Method::POST, &path, Option::<&()>::None)
            .await
    }

    pub async fn unpin_message(&self, chat_id: ChatId, message_id: MessageId) -> ClientResult<()> {
        let path = format!("/api/v1/chats/{chat_id}/messages/{message_id}/pin");
        self.send_empty_authorized(Method::DELETE, &path, Option::<&()>::None)
            .await
    }

    pub async fn search_in_chat(
        &self,
        chat_id: ChatId,
        query: String,
        before_id: Option<MessageId>,
        limit: u32,
    ) -> ClientResult<SearchResultsDto> {
        self.search_in_chat_filtered(
            chat_id,
            SearchMessagesRequest {
                query,
                before_id,
                limit: Some(limit),
                sender_id: None,
                chat_id: None,
                group_only: None,
                date_from: None,
                date_to: None,
                content_type: None,
                sort_asc: None,
            },
        )
        .await
    }

    pub async fn search_in_chat_filtered(
        &self,
        chat_id: ChatId,
        req: SearchMessagesRequest,
    ) -> ClientResult<SearchResultsDto> {
        let path = format!("/api/v1/chats/{chat_id}/search");
        self.request_json(Method::POST, &path, Some(&req)).await
    }

    pub async fn search_global(
        &self,
        query: String,
        before_id: Option<MessageId>,
        limit: u32,
    ) -> ClientResult<SearchResultsDto> {
        self.search_global_filtered(SearchMessagesRequest {
            query,
            before_id,
            limit: Some(limit),
            sender_id: None,
            chat_id: None,
            group_only: None,
            date_from: None,
            date_to: None,
            content_type: None,
            sort_asc: None,
        })
        .await
    }

    pub async fn search_global_filtered(
        &self,
        req: SearchMessagesRequest,
    ) -> ClientResult<SearchResultsDto> {
        self.request_json(Method::POST, "/api/v1/search", Some(&req))
            .await
    }

    pub async fn create_poll(
        &self,
        chat_id: ChatId,
        req: &CreatePollRequest,
    ) -> ClientResult<CreatedPollResponse> {
        let path = format!("/api/v1/chats/{chat_id}/polls");
        self.request_json(Method::POST, &path, Some(req)).await
    }

    pub async fn get_poll(&self, poll_id: PollId) -> ClientResult<PollDto> {
        let path = format!("/api/v1/polls/{poll_id}");
        self.request_json(Method::GET, &path, Option::<&()>::None)
            .await
    }

    pub async fn vote_poll(
        &self,
        poll_id: PollId,
        option_ids: Vec<PollOptionId>,
    ) -> ClientResult<PollDto> {
        let path = format!("/api/v1/polls/{poll_id}/vote");
        self.request_json(Method::POST, &path, Some(&VotePollRequest { option_ids }))
            .await
    }

    pub async fn retract_poll_vote(&self, poll_id: PollId) -> ClientResult<PollDto> {
        let path = format!("/api/v1/polls/{poll_id}/vote");
        self.request_json(Method::DELETE, &path, Option::<&()>::None)
            .await
    }

    pub async fn close_poll(&self, poll_id: PollId) -> ClientResult<PollDto> {
        let path = format!("/api/v1/polls/{poll_id}/close");
        self.request_json(Method::POST, &path, Option::<&()>::None)
            .await
    }

    pub async fn list_departments(&self) -> ClientResult<Vec<DepartmentDto>> {
        self.request_json(Method::GET, "/api/v1/departments", Option::<&()>::None)
            .await
    }

    /// Uploads a file on the dedicated `downloads` client (no 15s total request timeout).
    pub async fn upload_file(
        &self,
        chat_id: ChatId,
        file_name: String,
        bytes: Vec<u8>,
    ) -> ClientResult<PendingUploadDto> {
        let path = format!("/api/v1/chats/{chat_id}/uploads");
        let url = self.clients().endpoint(&path)?;
        let token = self.bearer_token().await?;

        let form = multipart::Form::new().part(
            "file",
            multipart::Part::bytes(bytes.clone()).file_name(file_name.clone()),
        );
        let resp = self
            .clients()
            .downloads
            .post(url.clone())
            .bearer_auth(&token)
            .multipart(form)
            .send()
            .await
            .map_err(|e| ClientError::Network(e.to_string()))?;

        if resp.status() == StatusCode::UNAUTHORIZED {
            let refreshed = self.refresh_if_needed(&token).await?;
            let retry_form = multipart::Form::new()
                .part("file", multipart::Part::bytes(bytes).file_name(file_name));
            let retry_resp = self
                .clients()
                .downloads
                .post(url)
                .bearer_auth(&refreshed)
                .multipart(retry_form)
                .send()
                .await
                .map_err(|e| ClientError::Network(e.to_string()))?;
            return parse_json_response(retry_resp).await;
        }
        parse_json_response(resp).await
    }

    pub async fn send_message_with_attachments(
        &self,
        chat_id: ChatId,
        client_nonce: String,
        content: Option<String>,
        reply_to_message_id: Option<MessageId>,
        upload_tokens: Vec<String>,
    ) -> ClientResult<MessageDto> {
        let path = format!("/api/v1/chats/{chat_id}/messages");
        self.request_json(
            Method::POST,
            &path,
            Some(&SendMessageRequest {
                client_nonce,
                content,
                reply_to_message_id,
                forwarded_from_id: None,
                is_silent: false,
                upload_tokens,
            }),
        )
        .await
    }

    /// Downloads an authenticated attachment or avatar using the no-total-timeout client.
    pub async fn download_bytes(&self, relative_path: &str) -> ClientResult<Vec<u8>> {
        let url = self.clients().endpoint(relative_path)?;
        let token = self.bearer_token().await?;

        let resp = self
            .clients()
            .downloads
            .get(url.clone())
            .bearer_auth(&token)
            .send()
            .await
            .map_err(|e| ClientError::Network(e.to_string()))?;
        let final_resp = if resp.status() == StatusCode::UNAUTHORIZED {
            let refreshed = self.refresh_if_needed(&token).await?;
            self.clients()
                .downloads
                .get(url)
                .bearer_auth(&refreshed)
                .send()
                .await
                .map_err(|e| ClientError::Network(e.to_string()))?
        } else {
            resp
        };

        if !final_resp.status().is_success() {
            return Err(map_error_response(final_resp).await);
        }
        final_resp
            .bytes()
            .await
            .map(|b| b.to_vec())
            .map_err(|e| ClientError::Network(e.to_string()))
    }

    pub async fn transcribe_voice(&self, message_id: MessageId) -> ClientResult<String> {
        #[derive(serde::Deserialize)]
        struct TranscriptResp {
            text: String,
        }
        let path = format!("/api/v1/voice/{message_id}/transcribe");
        let resp: TranscriptResp = self
            .request_json(Method::POST, &path, Option::<&()>::None)
            .await?;
        Ok(resp.text)
    }

    pub async fn upload_avatar(
        &self,
        file_name: String,
        bytes: Vec<u8>,
    ) -> ClientResult<AvatarUpdatedResponse> {
        let url = self.clients().endpoint("/api/v1/users/me/avatar")?;
        let token = self.bearer_token().await?;

        let form = multipart::Form::new().part(
            "file",
            multipart::Part::bytes(bytes.clone()).file_name(file_name.clone()),
        );
        let resp = self
            .clients()
            .downloads
            .put(url.clone())
            .bearer_auth(&token)
            .multipart(form)
            .send()
            .await
            .map_err(|e| ClientError::Network(e.to_string()))?;
        if resp.status() == StatusCode::UNAUTHORIZED {
            let refreshed = self.refresh_if_needed(&token).await?;
            let retry_form = multipart::Form::new()
                .part("file", multipart::Part::bytes(bytes).file_name(file_name));
            let retry_resp = self
                .clients()
                .downloads
                .put(url)
                .bearer_auth(&refreshed)
                .multipart(retry_form)
                .send()
                .await
                .map_err(|e| ClientError::Network(e.to_string()))?;
            return parse_json_response(retry_resp).await;
        }
        parse_json_response(resp).await
    }

    pub async fn delete_avatar(&self) -> ClientResult<()> {
        self.send_empty_authorized(
            Method::DELETE,
            "/api/v1/users/me/avatar",
            Option::<&()>::None,
        )
        .await
    }

    pub async fn download_avatar(&self, user_id: UserId) -> ClientResult<Vec<u8>> {
        self.download_bytes(&format!("/api/v1/users/{user_id}/avatar"))
            .await
    }

    pub async fn forward_message(
        &self,
        chat_id: ChatId,
        client_nonce: String,
        forwarded_from_id: MessageId,
        comment: Option<String>,
    ) -> ClientResult<MessageDto> {
        let path = format!("/api/v1/chats/{chat_id}/messages");
        self.request_json(
            Method::POST,
            &path,
            Some(&SendMessageRequest {
                client_nonce,
                content: comment,
                reply_to_message_id: None,
                forwarded_from_id: Some(forwarded_from_id),
                is_silent: false,
                upload_tokens: Vec::new(),
            }),
        )
        .await
    }

    pub async fn list_messages_after(
        &self,
        chat_id: ChatId,
        after_id: MessageId,
        limit: u32,
    ) -> ClientResult<messenger_protocol::message::MessagePageDto> {
        let path = format!("/api/v1/chats/{chat_id}/messages?after={after_id}&limit={limit}");
        self.request_json(Method::GET, &path, Option::<&()>::None)
            .await
    }

    pub async fn list_messages_around(
        &self,
        chat_id: ChatId,
        anchor_id: MessageId,
        limit: u32,
    ) -> ClientResult<messenger_protocol::message::MessagePageDto> {
        let path = format!("/api/v1/chats/{chat_id}/messages?around={anchor_id}&limit={limit}");
        self.request_json(Method::GET, &path, Option::<&()>::None)
            .await
    }

    pub async fn update_chat(
        &self,
        chat_id: ChatId,
        req: &messenger_protocol::chat::UpdateChatRequest,
    ) -> ClientResult<messenger_protocol::chat::ChatDto> {
        let path = format!("/api/v1/chats/{chat_id}");
        self.request_json(Method::PATCH, &path, Some(req)).await
    }

    pub async fn get_thread(
        &self,
        chat_id: ChatId,
        root_message_id: MessageId,
    ) -> ClientResult<messenger_protocol::message::ThreadDto> {
        let path = format!("/api/v1/chats/{chat_id}/messages/{root_message_id}/thread");
        self.request_json(Method::GET, &path, Option::<&()>::None)
            .await
    }

    pub async fn get_link_preview(
        &self,
        target_url: &str,
    ) -> ClientResult<Option<messenger_protocol::features::LinkPreviewDto>> {
        let mut parsed = url::Url::parse("http://placeholder/api/v1/link-preview")
            .map_err(|e| crate::error::ClientError::InvalidUrl(e.to_string()))?;
        parsed.query_pairs_mut().append_pair("url", target_url);
        let path = format!("{}?{}", parsed.path(), parsed.query().unwrap_or(""));
        self.request_optional_json(Method::GET, &path).await
    }

    pub async fn send_silent_message(
        &self,
        chat_id: ChatId,
        client_nonce: String,
        content: Option<String>,
        reply_to_message_id: Option<MessageId>,
        upload_tokens: Vec<String>,
    ) -> ClientResult<messenger_protocol::message::MessageDto> {
        let path = format!("/api/v1/chats/{chat_id}/messages");
        self.request_json(
            Method::POST,
            &path,
            Some(&SendMessageRequest {
                client_nonce,
                content,
                reply_to_message_id,
                forwarded_from_id: None,
                is_silent: true,
                upload_tokens,
            }),
        )
        .await
    }

    pub async fn list_scheduled_messages(
        &self,
        chat_id: ChatId,
    ) -> ClientResult<Vec<messenger_protocol::message::ScheduledMessageDto>> {
        let path = format!("/api/v1/chats/{chat_id}/scheduled");
        self.request_json(Method::GET, &path, Option::<&()>::None)
            .await
    }

    pub async fn create_scheduled_message(
        &self,
        chat_id: ChatId,
        req: &messenger_protocol::message::CreateScheduledMessageRequest,
    ) -> ClientResult<messenger_protocol::message::ScheduledMessageDto> {
        let path = format!("/api/v1/chats/{chat_id}/scheduled");
        self.request_json(Method::POST, &path, Some(req)).await
    }

    pub async fn cancel_scheduled_message(
        &self,
        chat_id: ChatId,
        scheduled_id: i64,
    ) -> ClientResult<()> {
        let path = format!("/api/v1/chats/{chat_id}/scheduled/{scheduled_id}");
        self.send_empty_authorized(Method::DELETE, &path, Option::<&()>::None)
            .await
    }

    pub async fn send_scheduled_now(
        &self,
        chat_id: ChatId,
        scheduled_id: i64,
    ) -> ClientResult<messenger_protocol::message::MessageDto> {
        let path = format!("/api/v1/chats/{chat_id}/scheduled/{scheduled_id}/send-now");
        self.request_json(Method::POST, &path, Option::<&()>::None)
            .await
    }

    pub async fn delete_chat(&self, chat_id: ChatId) -> ClientResult<()> {
        let path = format!("/api/v1/chats/{chat_id}");
        self.send_empty_authorized(Method::DELETE, &path, Option::<&()>::None)
            .await
    }

    pub async fn set_chat_notifications(&self, chat_id: ChatId, enabled: bool) -> ClientResult<()> {
        let path = format!("/api/v1/chats/{chat_id}/notifications");
        self.send_empty_authorized(
            Method::PUT,
            &path,
            Some(&messenger_protocol::chat::SetChatNotificationsRequest { enabled }),
        )
        .await
    }

    pub async fn set_chat_member_role(
        &self,
        chat_id: ChatId,
        user_id: UserId,
        role: messenger_protocol::enums::ChatRole,
    ) -> ClientResult<()> {
        let path = format!("/api/v1/chats/{chat_id}/members/{user_id}/role");
        self.send_empty_authorized(
            Method::PUT,
            &path,
            Some(&messenger_protocol::chat::SetChatMemberRoleRequest { role }),
        )
        .await
    }

    pub async fn list_chat_members(
        &self,
        chat_id: ChatId,
    ) -> ClientResult<Vec<messenger_protocol::chat::ChatMemberDto>> {
        let path = format!("/api/v1/chats/{chat_id}/members");
        self.request_json(Method::GET, &path, Option::<&()>::None)
            .await
    }

    pub async fn remove_chat_member(&self, chat_id: ChatId, user_id: UserId) -> ClientResult<()> {
        let path = format!("/api/v1/chats/{chat_id}/members/{user_id}");
        self.send_empty_authorized(Method::DELETE, &path, Option::<&()>::None)
            .await
    }

    pub async fn get_chat_counts(
        &self,
        chat_id: ChatId,
    ) -> ClientResult<messenger_protocol::chat::ChatCountsDto> {
        let path = format!("/api/v1/chats/{chat_id}/counts");
        self.request_json(Method::GET, &path, Option::<&()>::None)
            .await
    }

    pub async fn list_pinned_messages(&self, chat_id: ChatId) -> ClientResult<Vec<MessageDto>> {
        let path = format!("/api/v1/chats/{chat_id}/pinned");
        self.request_json(Method::GET, &path, Option::<&()>::None)
            .await
    }

    pub async fn list_chat_files(
        &self,
        chat_id: ChatId,
        before_id: Option<MessageId>,
        limit: u32,
    ) -> ClientResult<Vec<messenger_protocol::message::MessageFileDto>> {
        let path = match before_id {
            Some(id) => format!("/api/v1/chats/{chat_id}/files?before_id={id}&limit={limit}"),
            None => format!("/api/v1/chats/{chat_id}/files?limit={limit}"),
        };
        self.request_json(Method::GET, &path, Option::<&()>::None)
            .await
    }

    pub async fn list_chat_polls(
        &self,
        chat_id: ChatId,
        before_id: Option<MessageId>,
        limit: u32,
    ) -> ClientResult<Vec<MessageDto>> {
        let path = match before_id {
            Some(id) => format!("/api/v1/chats/{chat_id}/polls?before_id={id}&limit={limit}"),
            None => format!("/api/v1/chats/{chat_id}/polls?limit={limit}"),
        };
        self.request_json(Method::GET, &path, Option::<&()>::None)
            .await
    }

    pub async fn upload_chat_avatar(
        &self,
        chat_id: ChatId,
        file_name: String,
        bytes: Vec<u8>,
    ) -> ClientResult<AvatarUpdatedResponse> {
        let url = self
            .clients()
            .endpoint(&format!("/api/v1/chats/{chat_id}/avatar"))?;
        let token = self.bearer_token().await?;
        let form = multipart::Form::new().part(
            "file",
            multipart::Part::bytes(bytes.clone()).file_name(file_name.clone()),
        );
        let resp = self
            .clients()
            .downloads
            .put(url.clone())
            .bearer_auth(&token)
            .multipart(form)
            .send()
            .await
            .map_err(|e| ClientError::Network(e.to_string()))?;
        if resp.status() == StatusCode::UNAUTHORIZED {
            let refreshed = self.refresh_if_needed(&token).await?;
            let retry_form = multipart::Form::new()
                .part("file", multipart::Part::bytes(bytes).file_name(file_name));
            let retry_resp = self
                .clients()
                .downloads
                .put(url)
                .bearer_auth(&refreshed)
                .multipart(retry_form)
                .send()
                .await
                .map_err(|e| ClientError::Network(e.to_string()))?;
            return parse_json_response(retry_resp).await;
        }
        parse_json_response(resp).await
    }

    pub async fn admin_create_user(
        &self,
        req: &messenger_protocol::user::AdminCreateUserRequest,
    ) -> ClientResult<UserSummaryDto> {
        self.request_json(Method::POST, "/api/v1/admin/users", Some(req))
            .await
    }

    pub async fn admin_set_banned(
        &self,
        user_id: UserId,
        banned: bool,
    ) -> ClientResult<UserSummaryDto> {
        let suffix = if banned { "ban" } else { "unban" };
        let path = format!("/api/v1/admin/users/{user_id}/{suffix}");
        self.request_json(Method::POST, &path, Option::<&()>::None)
            .await
    }

    pub async fn admin_set_role(
        &self,
        user_id: UserId,
        is_admin: bool,
    ) -> ClientResult<UserSummaryDto> {
        let path = format!("/api/v1/admin/users/{user_id}/role");
        self.request_json(
            Method::PUT,
            &path,
            Some(&messenger_protocol::user::AdminSetRoleRequest { is_admin }),
        )
        .await
    }

    pub async fn admin_reset_password(
        &self,
        user_id: UserId,
        new_password: String,
    ) -> ClientResult<()> {
        let path = format!("/api/v1/admin/users/{user_id}/reset-password");
        self.send_empty_authorized(
            Method::POST,
            &path,
            Some(&messenger_protocol::user::AdminResetPasswordRequest { new_password }),
        )
        .await
    }

    pub async fn admin_update_user(
        &self,
        user_id: UserId,
        req: &messenger_protocol::user::AdminUpdateUserRequest,
    ) -> ClientResult<UserSummaryDto> {
        let path = format!("/api/v1/admin/users/{user_id}");
        self.request_json(Method::PATCH, &path, Some(req)).await
    }

    pub async fn list_audit_logs(
        &self,
        target_type: Option<&str>,
        before_id: Option<i64>,
        limit: u32,
    ) -> ClientResult<messenger_protocol::user::AuditLogPageDto> {
        self.list_audit_logs_filtered(
            &messenger_protocol::user::AuditLogQueryDto {
                target_type: target_type
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_owned),
                ..Default::default()
            },
            before_id,
            limit,
        )
        .await
    }

    pub async fn list_audit_logs_filtered(
        &self,
        filter: &messenger_protocol::user::AuditLogQueryDto,
        before_id: Option<i64>,
        limit: u32,
    ) -> ClientResult<messenger_protocol::user::AuditLogPageDto> {
        let mut parsed = url::Url::parse("http://placeholder/api/v1/admin/audit-logs")
            .map_err(|e| crate::error::ClientError::InvalidUrl(e.to_string()))?;
        {
            let mut pairs = parsed.query_pairs_mut();
            pairs.append_pair("limit", &limit.clamp(1, 100).to_string());
            if let Some(bid) = before_id {
                pairs.append_pair("before_id", &bid.to_string());
            }
            append_audit_query_pairs(&mut pairs, filter);
        }
        let path = format!("{}?{}", parsed.path(), parsed.query().unwrap_or(""));
        self.request_json(Method::GET, &path, Option::<&()>::None)
            .await
    }

    pub async fn export_audit_logs(
        &self,
        format: &str,
        target_type: Option<&str>,
    ) -> ClientResult<Vec<u8>> {
        self.export_audit_logs_filtered(
            format,
            &messenger_protocol::user::AuditLogQueryDto {
                target_type: target_type
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_owned),
                ..Default::default()
            },
        )
        .await
    }

    pub async fn export_audit_logs_filtered(
        &self,
        format: &str,
        filter: &messenger_protocol::user::AuditLogQueryDto,
    ) -> ClientResult<Vec<u8>> {
        let mut parsed = url::Url::parse("http://placeholder/api/v1/admin/audit-logs/export")
            .map_err(|e| crate::error::ClientError::InvalidUrl(e.to_string()))?;
        {
            let mut pairs = parsed.query_pairs_mut();
            pairs.append_pair("format", format);
            append_audit_query_pairs(&mut pairs, filter);
        }
        let path = format!("{}?{}", parsed.path(), parsed.query().unwrap_or(""));
        self.download_bytes(&path).await
    }

    pub async fn create_department(
        &self,
        req: &messenger_protocol::department::CreateDepartmentRequest,
    ) -> ClientResult<DepartmentDto> {
        self.request_json(Method::POST, "/api/v1/departments", Some(req))
            .await
    }

    pub async fn update_department(
        &self,
        dept_id: messenger_protocol::ids::DepartmentId,
        req: &messenger_protocol::department::UpdateDepartmentRequest,
    ) -> ClientResult<DepartmentDto> {
        let path = format!("/api/v1/departments/{dept_id}");
        self.request_json(Method::PATCH, &path, Some(req)).await
    }

    pub async fn delete_department(
        &self,
        dept_id: messenger_protocol::ids::DepartmentId,
    ) -> ClientResult<()> {
        let path = format!("/api/v1/departments/{dept_id}");
        self.send_empty_authorized(Method::DELETE, &path, Option::<&()>::None)
            .await
    }

    pub async fn assign_department_member(
        &self,
        dept_id: messenger_protocol::ids::DepartmentId,
        user_id: UserId,
    ) -> ClientResult<()> {
        let path = format!("/api/v1/departments/{dept_id}/members");
        self.send_empty_authorized(
            Method::POST,
            &path,
            Some(&messenger_protocol::department::AssignDepartmentMemberRequest { user_id }),
        )
        .await
    }

    pub async fn remove_department_member(
        &self,
        dept_id: messenger_protocol::ids::DepartmentId,
        user_id: UserId,
    ) -> ClientResult<()> {
        let path = format!("/api/v1/departments/{dept_id}/members/{user_id}");
        self.send_empty_authorized(Method::DELETE, &path, Option::<&()>::None)
            .await
    }

    pub async fn send_voice_message(
        &self,
        chat_id: ChatId,
        ogg_bytes: Vec<u8>,
        duration_ms: u32,
        waveform: &[u8],
        reply_to_message_id: Option<MessageId>,
    ) -> ClientResult<MessageDto> {
        let url = self
            .clients()
            .endpoint(&format!("/api/v1/chats/{chat_id}/voice"))?;
        let token = self.bearer_token().await?;
        let waveform_json = serde_json::to_string(waveform)
            .map_err(|e| ClientError::Serialization(e.to_string()))?;

        let build_form = |bytes: Vec<u8>, wf: String| {
            let mut form = multipart::Form::new()
                .text("duration_ms", duration_ms.to_string())
                .text("waveform", wf)
                .part(
                    "file",
                    multipart::Part::bytes(bytes).file_name("voice.ogg".to_owned()),
                );
            if let Some(rid) = reply_to_message_id {
                form = form.text("reply_to_message_id", rid.to_string());
            }
            form
        };

        let resp = self
            .clients()
            .downloads
            .post(url.clone())
            .bearer_auth(&token)
            .multipart(build_form(ogg_bytes.clone(), waveform_json.clone()))
            .send()
            .await
            .map_err(|e| ClientError::Network(e.to_string()))?;
        if resp.status() == StatusCode::UNAUTHORIZED {
            let refreshed = self.refresh_if_needed(&token).await?;
            let retry_resp = self
                .clients()
                .downloads
                .post(url)
                .bearer_auth(&refreshed)
                .multipart(build_form(ogg_bytes, waveform_json))
                .send()
                .await
                .map_err(|e| ClientError::Network(e.to_string()))?;
            return parse_json_response(retry_resp).await;
        }
        parse_json_response(resp).await
    }

    pub async fn list_chat_voices(
        &self,
        chat_id: ChatId,
        before_id: Option<MessageId>,
        limit: u32,
    ) -> ClientResult<Vec<MessageDto>> {
        let path = match before_id {
            Some(id) => format!("/api/v1/chats/{chat_id}/voices?before_id={id}&limit={limit}"),
            None => format!("/api/v1/chats/{chat_id}/voices?limit={limit}"),
        };
        self.request_json(Method::GET, &path, Option::<&()>::None)
            .await
    }

    pub async fn download_voice(&self, message_id: MessageId) -> ClientResult<Vec<u8>> {
        self.download_bytes(&format!("/api/v1/voice/{message_id}"))
            .await
    }

    pub async fn start_call(
        &self,
        chat_id: ChatId,
    ) -> ClientResult<messenger_protocol::call::CallJoinCredentialsDto> {
        let path = format!("/api/v1/chats/{chat_id}/calls");
        self.request_json(Method::POST, &path, Option::<&()>::None)
            .await
    }

    pub async fn get_active_call(
        &self,
        chat_id: ChatId,
    ) -> ClientResult<Option<messenger_protocol::call::CallStateDto>> {
        let path = format!("/api/v1/chats/{chat_id}/calls/active");
        self.request_json(Method::GET, &path, Option::<&()>::None)
            .await
    }

    pub async fn join_call(
        &self,
        call_id: uuid::Uuid,
    ) -> ClientResult<messenger_protocol::call::CallJoinCredentialsDto> {
        let path = format!("/api/v1/calls/{call_id}/join");
        self.request_json(Method::POST, &path, Option::<&()>::None)
            .await
    }

    pub async fn leave_call(&self, call_id: uuid::Uuid) -> ClientResult<()> {
        let path = format!("/api/v1/calls/{call_id}/leave");
        self.send_empty_authorized(Method::POST, &path, Option::<&()>::None)
            .await
    }

    pub async fn end_call(&self, call_id: uuid::Uuid) -> ClientResult<()> {
        let path = format!("/api/v1/calls/{call_id}/end");
        self.send_empty_authorized(Method::POST, &path, Option::<&()>::None)
            .await
    }

    pub async fn list_call_history(
        &self,
        filter: messenger_protocol::call::CallHistoryFilter,
        limit: u32,
        before: Option<chrono::DateTime<chrono::Utc>>,
    ) -> ClientResult<Vec<messenger_protocol::call::CallHistoryItemDto>> {
        let mut parsed = url::Url::parse("http://placeholder/api/v1/calls/history")
            .map_err(|e| crate::error::ClientError::InvalidUrl(e.to_string()))?;
        {
            let mut pairs = parsed.query_pairs_mut();
            pairs.append_pair("filter", filter.as_query_param());
            pairs.append_pair("limit", &limit.clamp(1, 200).to_string());
            if let Some(ts) = before {
                pairs.append_pair("before", &ts.to_rfc3339());
            }
        }
        let path = format!("{}?{}", parsed.path(), parsed.query().unwrap_or(""));
        self.request_json(Method::GET, &path, Option::<&()>::None)
            .await
    }

    pub async fn list_call_chat_messages(
        &self,
        call_id: uuid::Uuid,
    ) -> ClientResult<Vec<messenger_protocol::call::CallChatMessageDto>> {
        let path = format!("/api/v1/calls/{call_id}/chat");
        self.request_json(Method::GET, &path, Option::<&()>::None)
            .await
    }

    pub async fn send_call_chat_message(
        &self,
        call_id: uuid::Uuid,
        content: String,
    ) -> ClientResult<messenger_protocol::call::CallChatMessageDto> {
        let path = format!("/api/v1/calls/{call_id}/chat");
        self.request_json(
            Method::POST,
            &path,
            Some(&messenger_protocol::call::SendCallChatMessageRequest { content }),
        )
        .await
    }

    pub async fn list_call_board(
        &self,
        call_id: uuid::Uuid,
    ) -> ClientResult<Vec<messenger_protocol::call::BoardElementDto>> {
        let path = format!("/api/v1/calls/{call_id}/board");
        self.request_json(Method::GET, &path, Option::<&()>::None)
            .await
    }

    pub async fn apply_call_board_op(
        &self,
        call_id: uuid::Uuid,
        op: &messenger_protocol::call::BoardOpDto,
    ) -> ClientResult<()> {
        let path = format!("/api/v1/calls/{call_id}/board/op");
        self.send_empty_authorized(Method::POST, &path, Some(op))
            .await
    }

    pub async fn get_call_presentation(
        &self,
        call_id: uuid::Uuid,
    ) -> ClientResult<Option<messenger_protocol::call::CallPresentationDto>> {
        let path = format!("/api/v1/calls/{call_id}/presentation");
        self.request_json(Method::GET, &path, Option::<&()>::None)
            .await
    }

    pub async fn set_call_presentation(
        &self,
        call_id: uuid::Uuid,
        kind: messenger_protocol::call::CallPresentationKind,
        force: bool,
        max_duration_secs: Option<u32>,
    ) -> ClientResult<messenger_protocol::call::CallPresentationDto> {
        let path = format!("/api/v1/calls/{call_id}/presentation");
        self.request_json(
            Method::PUT,
            &path,
            Some(&messenger_protocol::call::SetCallPresentationRequest {
                kind,
                force,
                max_duration_secs,
            }),
        )
        .await
    }

    pub async fn send_call_activity_action(
        &self,
        call_id: uuid::Uuid,
        action: &messenger_protocol::call::CallActivityAction,
    ) -> ClientResult<messenger_protocol::call::CallPresentationDto> {
        let path = format!("/api/v1/calls/{call_id}/presentation/action");
        self.request_json(Method::POST, &path, Some(action)).await
    }

    pub async fn stop_call_presentation(&self, call_id: uuid::Uuid) -> ClientResult<()> {
        let path = format!("/api/v1/calls/{call_id}/presentation");
        self.send_empty_authorized(Method::DELETE, &path, Option::<&()>::None)
            .await
    }

    pub async fn kick_call_participant(
        &self,
        call_id: uuid::Uuid,
        target_user_id: UserId,
    ) -> ClientResult<()> {
        let path = format!("/api/v1/calls/{call_id}/kick/{target_user_id}");
        self.send_empty_authorized(Method::POST, &path, Option::<&()>::None)
            .await
    }

    pub async fn toggle_message_reaction(
        &self,
        chat_id: ChatId,
        message_id: MessageId,
        emoji: String,
    ) -> ClientResult<Vec<messenger_protocol::message::MessageReactionDto>> {
        let path = format!("/api/v1/chats/{chat_id}/messages/{message_id}/reactions");
        self.request_json(
            Method::POST,
            &path,
            Some(&messenger_protocol::message::ToggleReactionRequest { emoji }),
        )
        .await
    }

    pub async fn get_workspace_state(
        &self,
    ) -> ClientResult<messenger_protocol::user::WorkspaceStateDto> {
        self.request_json(
            Method::GET,
            "/api/v1/users/me/workspace-state",
            Option::<&()>::None,
        )
        .await
    }

    pub async fn replace_folders(
        &self,
        folders: Vec<messenger_protocol::user::ChatFolderDto>,
    ) -> ClientResult<Vec<messenger_protocol::user::ChatFolderDto>> {
        self.request_json(
            Method::PUT,
            "/api/v1/users/me/folders",
            Some(&messenger_protocol::user::ReplaceFoldersRequest { folders }),
        )
        .await
    }

    pub async fn update_user_chat_state(
        &self,
        chat_id: ChatId,
        req: &messenger_protocol::user::UpdateUserChatStateRequest,
    ) -> ClientResult<()> {
        let path = format!("/api/v1/users/me/chats/{chat_id}/state");
        self.send_empty_authorized(Method::PUT, &path, Some(req))
            .await
    }

    pub async fn list_kanban_cards(
        &self,
        dept_id: messenger_protocol::ids::DepartmentId,
    ) -> ClientResult<Vec<messenger_protocol::kanban::KanbanCardDto>> {
        self.list_kanban_cards_filtered(dept_id, false).await
    }

    pub async fn list_kanban_cards_filtered(
        &self,
        dept_id: messenger_protocol::ids::DepartmentId,
        include_archived: bool,
    ) -> ClientResult<Vec<messenger_protocol::kanban::KanbanCardDto>> {
        let path = if include_archived {
            format!("/api/v1/departments/{dept_id}/kanban?include_archived=true")
        } else {
            format!("/api/v1/departments/{dept_id}/kanban")
        };
        self.request_json(Method::GET, &path, Option::<&()>::None)
            .await
    }

    pub async fn get_kanban_card_details(
        &self,
        dept_id: messenger_protocol::ids::DepartmentId,
        card_id: messenger_protocol::ids::KanbanCardId,
    ) -> ClientResult<messenger_protocol::kanban::KanbanCardDetailsDto> {
        let path = format!("/api/v1/departments/{dept_id}/kanban/{card_id}/details");
        self.request_json(Method::GET, &path, Option::<&()>::None)
            .await
    }

    pub async fn get_kanban_settings(
        &self,
        dept_id: messenger_protocol::ids::DepartmentId,
    ) -> ClientResult<messenger_protocol::kanban::KanbanBoardSettingsDto> {
        let path = format!("/api/v1/departments/{dept_id}/kanban/settings");
        self.request_json(Method::GET, &path, Option::<&()>::None)
            .await
    }

    pub async fn update_kanban_settings(
        &self,
        dept_id: messenger_protocol::ids::DepartmentId,
        req: &messenger_protocol::kanban::UpdateKanbanBoardSettingsRequest,
    ) -> ClientResult<messenger_protocol::kanban::KanbanBoardSettingsDto> {
        let path = format!("/api/v1/departments/{dept_id}/kanban/settings");
        self.request_json(Method::PUT, &path, Some(req)).await
    }

    pub async fn export_kanban_board(
        &self,
        dept_id: messenger_protocol::ids::DepartmentId,
        format: &str,
        include_archived: bool,
    ) -> ClientResult<Vec<u8>> {
        let path = format!(
            "/api/v1/departments/{dept_id}/kanban/export?format={format}&include_archived={include_archived}"
        );
        self.download_bytes(&path).await
    }

    pub async fn create_kanban_card(
        &self,
        dept_id: messenger_protocol::ids::DepartmentId,
        req: &messenger_protocol::kanban::CreateKanbanCardRequest,
    ) -> ClientResult<messenger_protocol::kanban::KanbanCardDto> {
        let path = format!("/api/v1/departments/{dept_id}/kanban");
        self.request_json(Method::POST, &path, Some(req)).await
    }

    pub async fn update_kanban_card(
        &self,
        dept_id: messenger_protocol::ids::DepartmentId,
        card_id: messenger_protocol::ids::KanbanCardId,
        req: &messenger_protocol::kanban::UpdateKanbanCardRequest,
    ) -> ClientResult<messenger_protocol::kanban::KanbanCardDto> {
        let path = format!("/api/v1/departments/{dept_id}/kanban/{card_id}");
        self.request_json(Method::PATCH, &path, Some(req)).await
    }

    pub async fn move_kanban_card(
        &self,
        dept_id: messenger_protocol::ids::DepartmentId,
        card_id: messenger_protocol::ids::KanbanCardId,
        req: &messenger_protocol::kanban::MoveKanbanCardRequest,
    ) -> ClientResult<messenger_protocol::kanban::KanbanCardDto> {
        let path = format!("/api/v1/departments/{dept_id}/kanban/{card_id}/move");
        self.request_json(Method::POST, &path, Some(req)).await
    }

    pub async fn archive_kanban_card(
        &self,
        dept_id: messenger_protocol::ids::DepartmentId,
        card_id: messenger_protocol::ids::KanbanCardId,
        archived: bool,
    ) -> ClientResult<messenger_protocol::kanban::KanbanCardDto> {
        let path = format!("/api/v1/departments/{dept_id}/kanban/{card_id}/archive");
        self.request_json(
            Method::POST,
            &path,
            Some(&messenger_protocol::kanban::ArchiveKanbanCardRequest { archived }),
        )
        .await
    }

    pub async fn delete_kanban_card(
        &self,
        dept_id: messenger_protocol::ids::DepartmentId,
        card_id: messenger_protocol::ids::KanbanCardId,
    ) -> ClientResult<()> {
        let path = format!("/api/v1/departments/{dept_id}/kanban/{card_id}");
        self.send_empty_authorized(Method::DELETE, &path, Option::<&()>::None)
            .await
    }

    pub async fn add_kanban_checklist_item(
        &self,
        dept_id: messenger_protocol::ids::DepartmentId,
        card_id: messenger_protocol::ids::KanbanCardId,
        text: String,
    ) -> ClientResult<messenger_protocol::kanban::KanbanChecklistItemDto> {
        let path = format!("/api/v1/departments/{dept_id}/kanban/{card_id}/checklist");
        self.request_json(
            Method::POST,
            &path,
            Some(&messenger_protocol::kanban::CreateChecklistItemRequest { text }),
        )
        .await
    }

    pub async fn update_kanban_checklist_item(
        &self,
        dept_id: messenger_protocol::ids::DepartmentId,
        card_id: messenger_protocol::ids::KanbanCardId,
        item_id: i64,
        req: &messenger_protocol::kanban::UpdateChecklistItemRequest,
    ) -> ClientResult<messenger_protocol::kanban::KanbanChecklistItemDto> {
        let path = format!("/api/v1/departments/{dept_id}/kanban/{card_id}/checklist/{item_id}");
        self.request_json(Method::PATCH, &path, Some(req)).await
    }

    pub async fn delete_kanban_checklist_item(
        &self,
        dept_id: messenger_protocol::ids::DepartmentId,
        card_id: messenger_protocol::ids::KanbanCardId,
        item_id: i64,
    ) -> ClientResult<()> {
        let path = format!("/api/v1/departments/{dept_id}/kanban/{card_id}/checklist/{item_id}");
        self.send_empty_authorized(Method::DELETE, &path, Option::<&()>::None)
            .await
    }

    pub async fn add_kanban_comment(
        &self,
        dept_id: messenger_protocol::ids::DepartmentId,
        card_id: messenger_protocol::ids::KanbanCardId,
        body: String,
    ) -> ClientResult<messenger_protocol::kanban::KanbanCommentDto> {
        let path = format!("/api/v1/departments/{dept_id}/kanban/{card_id}/comments");
        self.request_json(
            Method::POST,
            &path,
            Some(&messenger_protocol::kanban::CreateKanbanCommentRequest { body }),
        )
        .await
    }

    pub async fn delete_kanban_comment(
        &self,
        dept_id: messenger_protocol::ids::DepartmentId,
        card_id: messenger_protocol::ids::KanbanCardId,
        comment_id: i64,
    ) -> ClientResult<()> {
        let path = format!("/api/v1/departments/{dept_id}/kanban/{card_id}/comments/{comment_id}");
        self.send_empty_authorized(Method::DELETE, &path, Option::<&()>::None)
            .await
    }
}
