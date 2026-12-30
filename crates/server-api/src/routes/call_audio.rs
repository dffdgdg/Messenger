//! Authenticated low-latency binary Opus WebSocket relay for active calls.
//!
//! Frame format:
//! - Client -> Server: `[seq: u32 BE][opus_bytes (1..=1500)]`
//! - Server -> Peers:  `[sender_user_id: u64 BE][seq: u32 BE][opus_bytes]`
//!   (`sender_user_id` is always stamped server-side from the consumed Redis WS ticket).

use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Path, Query, State};
use axum::response::IntoResponse;
use futures_util::{SinkExt as _, StreamExt as _};
use messenger_domain::error::DomainError;
use messenger_domain::ids::UserId;
use messenger_server_app::ports::WsTicketStore as _;
use serde::Deserialize;
use tokio::sync::mpsc;
use tracing::{debug, info};
use uuid::Uuid;

use crate::error::ApiError;
use crate::state::AppState;

const MIN_CLIENT_FRAME_BYTES: usize = 5; // 4-byte seq + >= 1 byte Opus payload
const MAX_CLIENT_FRAME_BYTES: usize = 1504; // 4-byte seq + <= 1500 bytes Opus payload
const OUTBOUND_QUEUE_CAP: usize = 24;

#[derive(Debug, Deserialize)]
pub struct CallAudioQuery {
    pub ticket: String,
}

/// Upgrades `/ws/v1/calls/{call_id}/audio` after single-use ticket consumption and ACL check.
pub async fn ws_upgrade(
    State(state): State<AppState>,
    Path(call_id): Path<Uuid>,
    Query(query): Query<CallAudioQuery>,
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
    Ok(ws.on_upgrade(move |socket| handle_audio_socket(socket, state, call_id, user_id)))
}

async fn handle_audio_socket(socket: WebSocket, state: AppState, call_id: Uuid, user_id: UserId) {
    let conn_id = Uuid::new_v4();
    let (mut sender, mut receiver) = socket.split();
    let (tx, mut rx) = mpsc::channel::<Vec<u8>>(OUTBOUND_QUEUE_CAP);

    state.call_audio.register(call_id, user_id, conn_id, tx);
    info!(%call_id, %user_id, "call audio ws connected");

    let mut forward_buf = Vec::with_capacity(MAX_CLIENT_FRAME_BYTES + 8);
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
                        if !(MIN_CLIENT_FRAME_BYTES..=MAX_CLIENT_FRAME_BYTES).contains(&bytes.len()) {
                            continue;
                        }
                        forward_buf.clear();
                        forward_buf.extend_from_slice(&user_id.get().to_be_bytes());
                        forward_buf.extend_from_slice(&bytes);
                        state.call_audio.broadcast_except(call_id, user_id, &forward_buf);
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

    state.call_audio.unregister(call_id, user_id, conn_id);
    debug!(%call_id, %user_id, "call audio ws disconnected");

    // Grace-period cleanup for abruptly closed/crashed clients so empty calls and stale
    // screen-share presentations do not linger when a user disconnects without `leave_call`.
    let cleanup_state = state.clone();
    tokio::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_secs(12)).await;
        if cleanup_state.call_audio.has_peer(call_id, user_id) {
            return;
        }
        if matches!(
            cleanup_state
                .calls
                .leave_call_if_present(call_id, user_id)
                .await,
            Ok(true)
        ) {
            let still_screen = matches!(
                cleanup_state.calls.get_presentation(call_id, user_id).await,
                Ok(Some(p))
                    if p.kind
                        == messenger_server_app::ports::CallPresentationKindRecord::Screen
            );
            if !still_screen {
                cleanup_state.call_screen.clear_frame(call_id);
            }
            info!(%call_id, %user_id, "cleaned up participant after audio ws disconnect");
        }
    });
}
