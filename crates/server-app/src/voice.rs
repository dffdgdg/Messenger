//! Voice-message use-cases enforcing chat membership, metadata bounds, and ACL streaming.

use std::sync::Arc;

use messenger_domain::error::{DomainError, DomainResult};
use messenger_domain::ids::{ChatId, MessageId, UserId};
use messenger_domain::voice::validate_voice_metadata;

use crate::ports::{
    ChatRepository, MessageRecord, NewVoiceMessage, RealtimeEvent, RealtimePublisher,
    VoiceDownloadRecord, VoiceRepository,
};

#[derive(Debug, Clone)]
pub struct VoiceService<C, V, P> {
    chats: Arc<C>,
    voices: Arc<V>,
    realtime: Arc<P>,
}

impl<C, V, P> VoiceService<C, V, P>
where
    C: ChatRepository,
    V: VoiceRepository,
    P: RealtimePublisher,
{
    pub fn new(chats: Arc<C>, voices: Arc<V>, realtime: Arc<P>) -> Self {
        Self {
            chats,
            voices,
            realtime,
        }
    }

    pub async fn ensure_can_upload(&self, chat_id: ChatId, user_id: UserId) -> DomainResult<()> {
        let access = self
            .chats
            .get_member_access(chat_id, user_id)
            .await?
            .ok_or_else(|| DomainError::forbidden("not a member of this chat"))?;
        if !access.can_send() {
            return Err(DomainError::forbidden(
                "only chat admins or owners may send voice messages in this chat",
            ));
        }
        Ok(())
    }

    pub async fn create_voice_message(
        &self,
        voice: &NewVoiceMessage,
    ) -> DomainResult<MessageRecord> {
        self.ensure_can_upload(voice.chat_id, voice.sender_id)
            .await?;
        validate_voice_metadata(voice.duration_ms, &voice.waveform)?;

        let msg = self.voices.create_voice_message(voice).await?;
        let members = self.chats.list_member_ids(voice.chat_id).await?;
        if !members.is_empty() {
            let _ = self
                .realtime
                .publish_to_users(
                    &members,
                    &RealtimeEvent::MessageCreated {
                        message: Box::new(msg.clone()),
                        client_nonce: None,
                    },
                )
                .await;
        }
        Ok(msg)
    }

    pub async fn authorize_download(
        &self,
        message_id: MessageId,
        viewer_id: UserId,
    ) -> DomainResult<VoiceDownloadRecord> {
        self.voices
            .get_voice_for_viewer(message_id, viewer_id)
            .await?
            .ok_or_else(|| DomainError::not_found("voice message not found"))
    }

    pub async fn list_chat_voices(
        &self,
        chat_id: ChatId,
        viewer_id: UserId,
        before_id: Option<MessageId>,
        limit: u32,
    ) -> DomainResult<Vec<MessageRecord>> {
        let access = self
            .chats
            .get_member_access(chat_id, viewer_id)
            .await?
            .ok_or_else(|| DomainError::forbidden("not a member of this chat"))?;
        self.voices
            .list_chat_voices(chat_id, access.history_cutoff(), before_id, limit)
            .await
    }
}
