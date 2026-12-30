use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Query, State};
use axum::response::IntoResponse;
use chrono::Utc;
use futures_util::{SinkExt as _, StreamExt as _};
use messenger_domain::error::DomainError;
use messenger_domain::ids::{ChatId, MessageId, UserId};
use messenger_protocol::PROTOCOL_VERSION;
use messenger_protocol::ids::UserId as ProtoUserId;
use messenger_protocol::ws::{ClientEvent, ServerEvent};
use messenger_server_app::ports::{PresenceStore as _, WsTicketStore as _};
use messenger_server_infra::redis_store::user_ws_channel;
use serde::Deserialize;
use tracing::{debug, info, warn};
use uuid::Uuid;

use crate::error::ApiError;
use crate::state::AppState;

#[derive(Debug, Deserialize)]
pub struct WsQuery {
    pub ticket: String,
}

/// Upgrades `/ws/v1` only after atomically consuming a single-use Redis ticket (`GETDEL`).
pub async fn ws_upgrade(
    State(state): State<AppState>,
    Query(query): Query<WsQuery>,
    ws: WebSocketUpgrade,
) -> Result<impl IntoResponse, ApiError> {
    let user_id = state
        .ws_tickets
        .consume_ticket(&query.ticket)
        .await?
        .ok_or_else(|| {
            ApiError(DomainError::unauthorized(
                "invalid, expired, or already used websocket ticket",
            ))
        })?;

    Ok(ws.on_upgrade(move |socket| handle_socket(socket, state, user_id)))
}

async fn send_event(
    sender: &mut futures_util::stream::SplitSink<WebSocket, Message>,
    event: &ServerEvent,
) -> bool {
    let Ok(payload) = serde_json::to_string(event) else {
        return false;
    };
    sender.send(Message::Text(payload.into())).await.is_ok()
}

async fn handle_socket(socket: WebSocket, state: AppState, user_id: UserId) {
    let conn_id = Uuid::new_v4().to_string();
    let (mut sender, mut receiver) = socket.split();

    // Subscribe to per-user Redis Pub/Sub channel before sending Hello so no events are missed.
    let mut pubsub = match state.redis_client.get_async_pubsub().await {
        Ok(ps) => ps,
        Err(err) => {
            warn!(%user_id, error = %err, "failed to open redis pubsub connection");
            return;
        }
    };
    let channel = user_ws_channel(user_id);
    if let Err(err) = pubsub.subscribe(&channel).await {
        warn!(%user_id, %channel, error = %err, "failed to subscribe to redis ws channel");
        return;
    }
    let mut pubsub_stream = pubsub.on_message();
    let _ws_guard = state.metrics.track_ws_connection();

    match state.presence.mark_connected(user_id, &conn_id).await {
        Ok(went_online) => {
            info!(user_id = %user_id, conn_id = %conn_id, went_online, "ws connected");
        }
        Err(err) => {
            warn!(user_id = %user_id, error = %err, "failed to record ws presence");
        }
    }

    let hello = ServerEvent::Hello {
        protocol_version: PROTOCOL_VERSION,
        user_id: ProtoUserId(user_id.get()),
        server_time: Utc::now(),
    };
    if !send_event(&mut sender, &hello).await {
        cleanup_presence(&state, user_id, &conn_id).await;
        return;
    }

    loop {
        tokio::select! {
            maybe_msg = pubsub_stream.next() => {
                let Some(pubsub_msg) = maybe_msg else {
                    break;
                };
                if let Ok(payload) = pubsub_msg.get_payload::<String>()
                    && sender.send(Message::Text(payload.into())).await.is_err()
                {
                    break;
                }
            }
            maybe_frame = receiver.next() => {
                let Some(Ok(frame)) = maybe_frame else {
                    break;
                };
                if !handle_client_frame(frame, &mut sender, &state, user_id, &conn_id).await {
                    break;
                }
            }
        }
    }

    cleanup_presence(&state, user_id, &conn_id).await;
}

#[expect(
    clippy::too_many_lines,
    reason = "dispatch table for all WS ClientEvent variants on a live connection"
)]
async fn handle_client_frame(
    frame: Message,
    sender: &mut futures_util::stream::SplitSink<WebSocket, Message>,
    state: &AppState,
    user_id: UserId,
    conn_id: &str,
) -> bool {
    match frame {
        Message::Text(text) => match serde_json::from_str::<ClientEvent>(&text) {
            Ok(ClientEvent::Hello { protocol_version }) => {
                if protocol_version != PROTOCOL_VERSION {
                    let err = ServerEvent::Error {
                        code: "unsupported_protocol".to_owned(),
                        message: format!("expected protocol version {PROTOCOL_VERSION}"),
                    };
                    let _ = send_event(sender, &err).await;
                    return false;
                }
                true
            }
            Ok(ClientEvent::Ping { nonce }) => {
                let _ = state.presence.touch_connection(user_id, conn_id).await;
                send_event(sender, &ServerEvent::Pong { nonce }).await
            }
            Ok(ClientEvent::Typing { chat_id, is_typing }) => {
                if let Err(err) = state
                    .messaging
                    .broadcast_typing(ChatId(chat_id.get()), user_id, is_typing)
                    .await
                {
                    let _ = send_event(
                        sender,
                        &ServerEvent::Error {
                            code: "forbidden".to_owned(),
                            message: err.to_string(),
                        },
                    )
                    .await;
                }
                true
            }
            Ok(ClientEvent::MarkRead {
                chat_id,
                last_read_message_id,
            }) => {
                if let Err(err) = state
                    .messaging
                    .mark_read(
                        ChatId(chat_id.get()),
                        user_id,
                        MessageId(last_read_message_id.get()),
                    )
                    .await
                {
                    let _ = send_event(
                        sender,
                        &ServerEvent::Error {
                            code: "mark_read_failed".to_owned(),
                            message: err.to_string(),
                        },
                    )
                    .await;
                }
                true
            }
            Ok(ClientEvent::CallMediaState {
                call_id,
                is_muted,
                is_speaking,
            }) => {
                if let Err(err) = state
                    .calls
                    .set_participant_media_state(call_id, user_id, is_muted, is_speaking)
                    .await
                {
                    debug!(user_id = %user_id, %call_id, error = %err, "call media state rejected");
                }
                true
            }
            Ok(ClientEvent::CallBoardCursor { call_id, x, y }) => {
                if let Err(err) = state
                    .calls
                    .broadcast_board_cursor(call_id, user_id, x, y)
                    .await
                {
                    debug!(user_id = %user_id, %call_id, error = %err, "call board cursor rejected");
                }
                true
            }
            Err(err) => {
                debug!(user_id = %user_id, error = %err, "invalid ws client frame");
                let _ = send_event(
                    sender,
                    &ServerEvent::Error {
                        code: "bad_frame".to_owned(),
                        message: "invalid client event payload".to_owned(),
                    },
                )
                .await;
                true
            }
        },
        Message::Ping(bytes) => {
            let _ = state.presence.touch_connection(user_id, conn_id).await;
            sender.send(Message::Pong(bytes)).await.is_ok()
        }
        Message::Close(_) => false,
        Message::Binary(_) | Message::Pong(_) => true,
    }
}

async fn cleanup_presence(state: &AppState, user_id: UserId, conn_id: &str) {
    match state.presence.mark_disconnected(user_id, conn_id).await {
        Ok(went_offline) => {
            info!(user_id = %user_id, conn_id = %conn_id, went_offline, "ws disconnected");
        }
        Err(err) => {
            warn!(user_id = %user_id, error = %err, "failed to clear ws presence");
        }
    }
}
