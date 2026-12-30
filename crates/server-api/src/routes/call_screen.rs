//! Authenticated binary JPEG screen-share WebSocket relay for active calls.
//!
//! Frame format:
//! - Client -> Server: `[seq: u32 BE][width: u16 BE][height: u16 BE][jpeg_bytes]` (`9..=1 MiB`)
//! - Server -> Peers:  `[presenter_user_id: u64 BE][seq: u32 BE][width: u16 BE][height: u16 BE][jpeg_bytes]`
//!   (`presenter_user_id` is always stamped server-side; only the authoritative active
//!   `CallPresentationKindRecord::Screen` presenter may publish frames.)

use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Path, Query, State};
use axum::response::IntoResponse;
use futures_util::{SinkExt as _, StreamExt as _};
use messenger_domain::error::DomainError;
use messenger_domain::ids::UserId;
use messenger_server_app::ports::{CallPresentationKindRecord, WsTicketStore as _};
use serde::Deserialize;
use tokio::sync::mpsc;
use tracing::{debug, info};
use uuid::Uuid;

use crate::error::ApiError;
use crate::state::AppState;

const MIN_SCREEN_FRAME_BYTES: usize = 9; // seq(4) + width(2) + height(2) + >= 1 byte JPEG
const MAX_SCREEN_FRAME_BYTES: usize = 1024 * 1024; // 1 MiB cap per frame
const OUTBOUND_QUEUE_CAP: usize = 2; // drop stale frames instead of building latency

#[derive(Debug, Deserialize)]
pub struct CallScreenQuery {
    pub ticket: String,
}

/// Upgrades `/ws/v1/calls/{call_id}/screen` after single-use ticket consumption and ACL check.
pub async fn ws_upgrade(
    State(state): State<AppState>,
    Path(call_id): Path<Uuid>,
    Query(query): Query<CallScreenQuery>,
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
    state.calls.verify_audio_member(call_id, user_id).await?;
    Ok(ws.on_upgrade(move |socket| handle_screen_socket(socket, state, call_id, user_id)))
}

async fn handle_screen_socket(socket: WebSocket, state: AppState, call_id: Uuid, user_id: UserId) {
    let conn_id = Uuid::new_v4();
    let (mut sender, mut receiver) = socket.split();
    let (tx, mut rx) = mpsc::channel::<Vec<u8>>(OUTBOUND_QUEUE_CAP);

    state.call_screen.register(call_id, user_id, conn_id, tx);
    info!(%call_id, %user_id, "call screen ws connected");

    // Immediately deliver the latest cached frame when joining an active Screen presentation.
    if let Ok(Some(pres)) = state.calls.get_presentation(call_id, user_id).await
        && pres.kind == CallPresentationKindRecord::Screen
        && pres.presenter_id != user_id
        && let Some((cached_presenter, cached_pkt)) = state.call_screen.get_last_frame(call_id)
        && cached_presenter == pres.presenter_id
    {
        let _ = sender.send(Message::Binary(cached_pkt.into())).await;
    }

    let mut forward_buf = Vec::with_capacity(64 * 1024);
    loop {
        tokio::select! {
            maybe_out = rx.recv() => {
                let Some(pkt) = maybe_out else {
                    break;
                };
                if sender.send(Message::Binary(pkt.into())).await.is_err() {
                    break;
                }
            }
            maybe_in = receiver.next() => {
                let Some(Ok(frame)) = maybe_in else {
                    break;
                };
                match frame {
                    Message::Binary(bytes) => {
                        if !(MIN_SCREEN_FRAME_BYTES..=MAX_SCREEN_FRAME_BYTES).contains(&bytes.len()) {
                            continue;
                        }
                        let (allowed_presenter, expires_at) = if let Some(cached) =
                            state.call_screen.cached_presenter_if_fresh(call_id)
                        {
                            cached
                        } else {
                            let fetched = match state.calls.get_presentation(call_id, user_id).await
                            {
                                Ok(Some(pres))
                                    if pres.kind == CallPresentationKindRecord::Screen =>
                                {
                                    (Some(pres.presenter_id), pres.expires_at)
                                }
                                _ => (None, None),
                            };
                            state
                                .call_screen
                                .cache_presenter(call_id, fetched.0, fetched.1);
                            fetched
                        };
                        let expired = expires_at.is_some_and(|exp| chrono::Utc::now() >= exp);
                        if allowed_presenter != Some(user_id) || expired {
                            continue;
                        }
                        forward_buf.clear();
                        forward_buf.reserve(bytes.len() + 8);
                        forward_buf.extend_from_slice(&user_id.get().to_be_bytes());
                        forward_buf.extend_from_slice(&bytes);
                        state
                            .call_screen
                            .broadcast_and_cache(call_id, user_id, &forward_buf);
                    }
                    Message::Ping(bytes) => {
                        if sender.send(Message::Pong(bytes)).await.is_err() {
                            break;
                        }
                    }
                    Message::Close(_) => break,
                    Message::Text(_) | Message::Pong(_) => {}
                }
            }
        }
    }

    state.call_screen.unregister(call_id, user_id, conn_id);
    debug!(%call_id, %user_id, "call screen ws disconnected");
}
