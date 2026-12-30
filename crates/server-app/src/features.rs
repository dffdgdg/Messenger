//! Slice 3A use-cases: user directory/status, FTS/trigram search, polls, and departments.

use std::sync::Arc;

use chrono::{DateTime, Utc};
use messenger_domain::department::{ensure_no_department_cycle, validate_poll_options};
use messenger_domain::enums::{ChatRole, UserStatusType};
use messenger_domain::error::{DomainError, DomainResult};
use messenger_domain::ids::{ChatId, DepartmentId, MessageId, PollId, PollOptionId, UserId};
use messenger_domain::permissions::Actor;
use messenger_domain::validation::{validate_chat_name, validate_message_content};

use crate::ports::{
    ChatRepository, DepartmentRecord, DepartmentRepository, PollRecord, PollRepository,
    RealtimeEvent, RealtimePublisher, SearchFilterParams, SearchPageRecord, SearchRepository,
    UserDirectoryRepository, UserProfile, UserSettingsRecord,
};

#[derive(Debug, Clone)]
pub struct UserDirectoryService<U, P> {
    users: Arc<U>,
    realtime: Arc<P>,
}

impl<U, P> UserDirectoryService<U, P>
where
    U: UserDirectoryRepository,
    P: RealtimePublisher,
{
    pub fn new(users: Arc<U>, realtime: Arc<P>) -> Self {
        Self { users, realtime }
    }

    pub async fn list_users(
        &self,
        limit: u32,
        after_id: Option<UserId>,
    ) -> DomainResult<Vec<UserProfile>> {
        self.users.list_users(limit, after_id).await
    }

    pub async fn get_user(&self, user_id: UserId) -> DomainResult<UserProfile> {
        self.users
            .get_user(user_id)
            .await?
            .ok_or_else(|| DomainError::not_found("user not found"))
    }

    pub async fn update_profile(
        &self,
        user_id: UserId,
        surname: Option<&str>,
        name: Option<&str>,
        midname: Option<&str>,
    ) -> DomainResult<UserProfile> {
        self.users
            .update_profile(user_id, surname, name, midname)
            .await
    }

    pub async fn set_status(
        &self,
        user_id: UserId,
        status_type: UserStatusType,
        expires_at: Option<DateTime<Utc>>,
    ) -> DomainResult<UserProfile> {
        if let Some(exp) = expires_at
            && exp <= Utc::now()
        {
            return Err(DomainError::validation(
                "status expiration timestamp must be in the future",
            ));
        }

        let updated = self
            .users
            .update_status(user_id, status_type, expires_at)
            .await?;

        // Notify strictly peers sharing at least one chat (fixes legacy `chat_0` and O(N^2) bugs).
        let peers = self.users.list_shared_chat_peer_ids(user_id).await?;
        if !peers.is_empty() {
            let _ = self
                .realtime
                .publish_to_users(
                    &peers,
                    &RealtimeEvent::StatusChanged {
                        user_id,
                        status_type: updated.status_type,
                        status_expires_at: updated.status_expires_at,
                    },
                )
                .await;
        }
        Ok(updated)
    }

    pub async fn get_settings(&self, user_id: UserId) -> DomainResult<UserSettingsRecord> {
        self.users.get_settings(user_id).await
    }

    pub async fn update_settings(
        &self,
        user_id: UserId,
        settings: &UserSettingsRecord,
    ) -> DomainResult<UserSettingsRecord> {
        self.users.upsert_settings(user_id, settings).await
    }

    pub async fn expire_statuses(&self) -> DomainResult<u64> {
        let reset_ids = self.users.expire_statuses().await?;
        let count = reset_ids.len() as u64;
        for uid in reset_ids {
            let peers = self.users.list_shared_chat_peer_ids(uid).await?;
            if !peers.is_empty() {
                let _ = self
                    .realtime
                    .publish_to_users(
                        &peers,
                        &RealtimeEvent::StatusChanged {
                            user_id: uid,
                            status_type: UserStatusType::Online,
                            status_expires_at: None,
                        },
                    )
                    .await;
            }
        }
        Ok(count)
    }
}

#[derive(Debug, Clone)]
pub struct SearchService<C, S> {
    chats: Arc<C>,
    search: Arc<S>,
}

impl<C, S> SearchService<C, S>
where
    C: ChatRepository,
    S: SearchRepository,
{
    pub fn new(chats: Arc<C>, search: Arc<S>) -> Self {
        Self { chats, search }
    }

    pub async fn search_in_chat(
        &self,
        chat_id: ChatId,
        user_id: UserId,
        query: &str,
        filters: &SearchFilterParams,
        before_id: Option<MessageId>,
        limit: u32,
    ) -> DomainResult<SearchPageRecord> {
        let trimmed = query.trim();
        if trimmed.is_empty() && !filters.has_active_filter() {
            return Err(DomainError::validation(
                "search query or filter must be provided",
            ));
        }
        let access = self
            .chats
            .get_member_access(chat_id, user_id)
            .await?
            .ok_or_else(|| DomainError::forbidden("not a member of this chat"))?;

        self.search
            .search_in_chat(
                chat_id,
                user_id,
                access.history_cutoff(),
                trimmed,
                filters,
                before_id,
                limit,
            )
            .await
    }

    pub async fn search_global(
        &self,
        user_id: UserId,
        query: &str,
        filters: &SearchFilterParams,
        before_id: Option<MessageId>,
        limit: u32,
    ) -> DomainResult<SearchPageRecord> {
        let trimmed = query.trim();
        if trimmed.is_empty() && !filters.has_active_filter() {
            return Err(DomainError::validation(
                "search query or filter must be provided",
            ));
        }
        self.search
            .search_global(user_id, trimmed, filters, before_id, limit)
            .await
    }
}

#[derive(Debug, Clone)]
pub struct PollService<C, P, R> {
    chats: Arc<C>,
    polls: Arc<P>,
    realtime: Arc<R>,
}

impl<C, P, R> PollService<C, P, R>
where
    C: ChatRepository,
    P: PollRepository,
    R: RealtimePublisher,
{
    pub fn new(chats: Arc<C>, polls: Arc<P>, realtime: Arc<R>) -> Self {
        Self {
            chats,
            polls,
            realtime,
        }
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "poll creation parameters mirror validated domain inputs"
    )]
    pub async fn create_poll(
        &self,
        chat_id: ChatId,
        sender_id: UserId,
        question: &str,
        raw_options: &[String],
        is_anonymous: bool,
        allows_multiple_answers: bool,
        closes_at: Option<DateTime<Utc>>,
    ) -> DomainResult<(MessageId, PollRecord)> {
        let access = self
            .chats
            .get_member_access(chat_id, sender_id)
            .await?
            .ok_or_else(|| DomainError::forbidden("not a member of this chat"))?;
        if !access.can_poll() {
            return Err(DomainError::forbidden(
                "only chat admins or owners may create polls in this chat",
            ));
        }
        let clean_question = validate_message_content(question)?;
        let options = validate_poll_options(raw_options)?;

        let (message_id, poll) = self
            .polls
            .create_poll(
                chat_id,
                sender_id,
                clean_question,
                &options,
                is_anonymous,
                allows_multiple_answers,
                closes_at,
            )
            .await?;

        let members = self.chats.list_member_ids(chat_id).await?;
        let _ = self
            .realtime
            .publish_to_users(
                &members,
                &RealtimeEvent::PollUpdated {
                    chat_id,
                    message_id,
                },
            )
            .await;
        Ok((message_id, poll))
    }

    pub async fn get_poll(&self, poll_id: PollId, viewer_id: UserId) -> DomainResult<PollRecord> {
        let (chat_id, _message_id) = self
            .polls
            .get_poll_location(poll_id)
            .await?
            .ok_or_else(|| DomainError::not_found("poll not found"))?;
        let _ = self
            .chats
            .get_member_access(chat_id, viewer_id)
            .await?
            .ok_or_else(|| DomainError::forbidden("not a member of this chat"))?;

        self.polls
            .get_poll(poll_id, viewer_id)
            .await?
            .ok_or_else(|| DomainError::not_found("poll not found"))
    }

    pub async fn vote(
        &self,
        poll_id: PollId,
        voter_id: UserId,
        option_ids: &[PollOptionId],
    ) -> DomainResult<PollRecord> {
        let (chat_id, message_id) = self
            .polls
            .get_poll_location(poll_id)
            .await?
            .ok_or_else(|| DomainError::not_found("poll not found"))?;
        let _ = self
            .chats
            .get_member_access(chat_id, voter_id)
            .await?
            .ok_or_else(|| DomainError::forbidden("not a member of this chat"))?;

        let updated = self
            .polls
            .vote_atomic(poll_id, voter_id, option_ids)
            .await?;
        let members = self.chats.list_member_ids(chat_id).await?;
        // Broadcast only the poll coordinates (never another user's `my_option_ids`).
        let _ = self
            .realtime
            .publish_to_users(
                &members,
                &RealtimeEvent::PollUpdated {
                    chat_id,
                    message_id,
                },
            )
            .await;
        Ok(updated)
    }

    pub async fn retract_vote(
        &self,
        poll_id: PollId,
        voter_id: UserId,
    ) -> DomainResult<PollRecord> {
        let (chat_id, message_id) = self
            .polls
            .get_poll_location(poll_id)
            .await?
            .ok_or_else(|| DomainError::not_found("poll not found"))?;
        let _ = self
            .chats
            .get_member_access(chat_id, voter_id)
            .await?
            .ok_or_else(|| DomainError::forbidden("not a member of this chat"))?;

        let updated = self.polls.retract_vote_atomic(poll_id, voter_id).await?;
        let members = self.chats.list_member_ids(chat_id).await?;
        let _ = self
            .realtime
            .publish_to_users(
                &members,
                &RealtimeEvent::PollUpdated {
                    chat_id,
                    message_id,
                },
            )
            .await;
        Ok(updated)
    }

    pub async fn close_poll(&self, poll_id: PollId, actor: &Actor) -> DomainResult<PollRecord> {
        let (chat_id, message_id) = self
            .polls
            .get_poll_location(poll_id)
            .await?
            .ok_or_else(|| DomainError::not_found("poll not found"))?;
        let access = self
            .chats
            .get_member_access(chat_id, actor.user_id)
            .await?
            .ok_or_else(|| DomainError::forbidden("not a member of this chat"))?;

        if !actor.is_admin && !matches!(access.my_role, ChatRole::Admin | ChatRole::Owner) {
            return Err(DomainError::forbidden(
                "only chat admins or owners may close a poll",
            ));
        }

        let updated = self.polls.close_poll(poll_id, actor.user_id).await?;
        let members = self.chats.list_member_ids(chat_id).await?;
        let _ = self
            .realtime
            .publish_to_users(
                &members,
                &RealtimeEvent::PollUpdated {
                    chat_id,
                    message_id,
                },
            )
            .await;
        Ok(updated)
    }
}

#[derive(Debug, Clone)]
pub struct DepartmentService<D> {
    depts: Arc<D>,
}

impl<D: DepartmentRepository> DepartmentService<D> {
    pub fn new(depts: Arc<D>) -> Self {
        Self { depts }
    }

    pub async fn list_departments(&self) -> DomainResult<Vec<DepartmentRecord>> {
        self.depts.list_all().await
    }

    pub async fn get_department(&self, id: DepartmentId) -> DomainResult<DepartmentRecord> {
        self.depts
            .get(id)
            .await?
            .ok_or_else(|| DomainError::not_found("department not found"))
    }

    pub async fn create_department(
        &self,
        actor: &Actor,
        name: &str,
        parent_department_id: Option<DepartmentId>,
        head_id: Option<UserId>,
    ) -> DomainResult<DepartmentRecord> {
        if !actor.is_admin {
            return Err(DomainError::forbidden("only admins may create departments"));
        }
        let clean_name = validate_chat_name(name)?;
        self.depts
            .create(actor.user_id, clean_name, parent_department_id, head_id)
            .await
    }

    pub async fn update_department(
        &self,
        actor: &Actor,
        dept_id: DepartmentId,
        name: Option<&str>,
        parent_department_id: Option<Option<DepartmentId>>,
        head_id: Option<Option<UserId>>,
    ) -> DomainResult<DepartmentRecord> {
        if !actor.is_admin {
            return Err(DomainError::forbidden("only admins may update departments"));
        }

        let clean_name = match name {
            Some(raw) => Some(validate_chat_name(raw)?),
            None => None,
        };

        if let Some(new_parent) = parent_department_id {
            let all = self.depts.list_all().await?;
            let parent_map = all
                .into_iter()
                .map(|d| (d.id, d.parent_department_id))
                .collect();
            ensure_no_department_cycle(dept_id, new_parent, &parent_map)?;
        }

        self.depts
            .update(dept_id, clean_name, parent_department_id, head_id)
            .await
    }

    pub async fn assign_member(
        &self,
        actor: &Actor,
        dept_id: DepartmentId,
        target_user_id: UserId,
    ) -> DomainResult<()> {
        if !actor.is_admin {
            return Err(DomainError::forbidden(
                "only admins may assign department members",
            ));
        }
        self.depts.assign_user(dept_id, target_user_id).await
    }

    pub async fn remove_member(
        &self,
        actor: &Actor,
        dept_id: DepartmentId,
        target_user_id: UserId,
    ) -> DomainResult<()> {
        if !actor.is_admin {
            return Err(DomainError::forbidden(
                "only admins may remove department members",
            ));
        }
        self.depts.remove_user(dept_id, target_user_id).await
    }

    pub async fn delete_department(
        &self,
        actor: &Actor,
        dept_id: DepartmentId,
    ) -> DomainResult<()> {
        if !actor.is_admin {
            return Err(DomainError::forbidden("only admins may delete departments"));
        }
        self.depts.delete(dept_id).await
    }
}
