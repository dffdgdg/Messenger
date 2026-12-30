//! Bridges `server-app::ports::RealtimePublisher` to Redis Pub/Sub JSON frames.

use messenger_domain::error::{DomainError, DomainResult};
use messenger_domain::ids::UserId;
use messenger_server_app::ports::{RealtimeEvent, RealtimePublisher};
use messenger_server_infra::redis_store::RedisPubSubBus;

use crate::mapping::to_server_event;

#[derive(Debug, Clone)]
pub struct RedisRealtimePublisher {
    bus: RedisPubSubBus,
}

impl RedisRealtimePublisher {
    pub const fn new(bus: RedisPubSubBus) -> Self {
        Self { bus }
    }
}

impl RealtimePublisher for RedisRealtimePublisher {
    async fn publish_to_users(
        &self,
        recipients: &[UserId],
        event: &RealtimeEvent,
    ) -> DomainResult<()> {
        let wire = to_server_event(event);
        let payload = serde_json::to_string(&wire)
            .map_err(|e| DomainError::internal(format!("failed to serialize ws event: {e}")))?;
        self.bus.publish_to_users(recipients, &payload).await
    }
}
