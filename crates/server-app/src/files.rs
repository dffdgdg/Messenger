//! File upload quota, attachment download ACL, avatar replacement, and outbox orchestration.

use std::sync::Arc;

use messenger_domain::error::{DomainError, DomainResult};
use messenger_domain::ids::{ChatId, FileId, UserId};

use crate::ports::{ChatRepository, FileDownloadRecord, FileRepository, PendingUploadRecord};

#[derive(Debug, Clone, Copy)]
pub struct UploadLimits {
    pub max_file_bytes: u64,
    pub max_avatar_bytes: u64,
    pub max_pending_bytes_per_user: u64,
    pub max_pending_bytes_global: u64,
    pub pending_ttl_seconds: i64,
}

impl Default for UploadLimits {
    fn default() -> Self {
        Self {
            max_file_bytes: 100 * 1024 * 1024,
            max_avatar_bytes: 10 * 1024 * 1024,
            max_pending_bytes_per_user: 250 * 1024 * 1024,
            max_pending_bytes_global: 2 * 1024 * 1024 * 1024,
            pending_ttl_seconds: 3600,
        }
    }
}

#[derive(Debug, Clone)]
pub struct FileService<C, F> {
    chats: Arc<C>,
    files: Arc<F>,
    limits: UploadLimits,
}

impl<C, F> FileService<C, F>
where
    C: ChatRepository,
    F: FileRepository,
{
    pub fn new(chats: Arc<C>, files: Arc<F>, limits: UploadLimits) -> Self {
        Self {
            chats,
            files,
            limits,
        }
    }

    pub const fn limits(&self) -> UploadLimits {
        self.limits
    }

    pub async fn ensure_upload_allowed(
        &self,
        chat_id: ChatId,
        user_id: UserId,
    ) -> DomainResult<()> {
        let _ = self
            .chats
            .get_member_access(chat_id, user_id)
            .await?
            .ok_or_else(|| DomainError::forbidden("not a member of this chat"))?;
        let usage = self.files.get_pending_usage(user_id).await?;
        if usage.user_bytes >= self.limits.max_pending_bytes_per_user {
            return Err(DomainError::validation(
                "per-user pending upload quota exceeded",
            ));
        }
        if usage.global_bytes >= self.limits.max_pending_bytes_global {
            return Err(DomainError::validation(
                "global pending upload quota exceeded",
            ));
        }
        Ok(())
    }

    pub async fn register_pending_upload(&self, record: &PendingUploadRecord) -> DomainResult<()> {
        let usage = self.files.get_pending_usage(record.user_id).await?;
        if usage.user_bytes.saturating_add(record.size_bytes)
            > self.limits.max_pending_bytes_per_user
        {
            return Err(DomainError::validation(
                "per-user pending upload quota exceeded",
            ));
        }
        if usage.global_bytes.saturating_add(record.size_bytes)
            > self.limits.max_pending_bytes_global
        {
            return Err(DomainError::validation(
                "global pending upload quota exceeded",
            ));
        }
        self.files.insert_pending_upload(record).await
    }

    pub async fn authorize_download(
        &self,
        file_id: FileId,
        viewer_id: UserId,
    ) -> DomainResult<FileDownloadRecord> {
        self.files
            .get_file_for_viewer(file_id, viewer_id)
            .await?
            .ok_or_else(|| DomainError::not_found("file not found"))
    }

    pub async fn swap_user_avatar(
        &self,
        user_id: UserId,
        new_key: Option<&str>,
    ) -> DomainResult<()> {
        let found = self.files.swap_user_avatar(user_id, new_key).await?;
        if !found {
            return Err(DomainError::not_found("user not found"));
        }
        Ok(())
    }

    pub async fn get_user_avatar_key(&self, user_id: UserId) -> DomainResult<Option<String>> {
        self.files.get_user_avatar_key(user_id).await
    }
}
